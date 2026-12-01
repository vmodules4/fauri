//! Playing an entity's [`SceneAnimator`]: every state's clip in one animation graph, bound to
//! the entity's subtree by names (as [`SceneClips`](crate::SceneClips); a descendant with its
//! own animator or clips keeps its subtree). The default state starts on spawn;
//! [`PlaySceneState`] jumps to a state (Unity's `Animator.Play`, no cross-fade); a state with
//! an exit cross-fades on by itself once its exit time has played. Looping clips repeat,
//! others hold their last pose.

use std::time::Duration;

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;

use crate::clips::bind_targets;
use crate::data::{SceneAnimator, SceneClips};

/// Plays state `state` of this entity's [`SceneAnimator`] from `at` seconds into it (real
/// time, the state's speed applies). Insert again to replay.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct PlaySceneState {
    pub state: String,
    pub at: f32,
}

/// A running [`SceneAnimator`]: the state playing and how far into its clip (clip seconds).
#[derive(Component, Debug)]
pub struct AnimatorRun {
    nodes: Vec<AnimationNodeIndex>,
    pub current: usize,
    pub clip_time: f32,
}

/// One frame of an animator's timeline: `(state, clip time)` advanced by `dt` real seconds,
/// and the exit taken (destination and cross-fade seconds), if any.
pub fn advance(animator: &SceneAnimator, current: usize, clip_time: f32, dt: f32) -> (usize, f32, Option<(usize, f32)>) {
    let Some(state) = animator.states.get(current) else { return (current, clip_time, None) };
    let clip_time = clip_time + dt * state.speed.abs();
    match state.exit {
        Some(exit) if clip_time >= exit.time * state.length && exit.to < animator.states.len() => (exit.to, 0.0, Some((exit.to, exit.duration))),
        _ => (current, clip_time, None),
    }
}

pub(crate) fn start_animators(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    animators: Query<(Entity, &SceneAnimator), Without<AnimatorRun>>,
    children: Query<&Children>,
    names: Query<&Name>,
    owners: Query<(), Or<(With<SceneAnimator>, With<SceneClips>)>>,
) {
    for (root, animator) in &animators {
        let clips = animator.states.iter().map(|state| server.load(GltfAssetLabel::Animation(0).from_asset(state.clip.clone())));
        let (graph, nodes) = AnimationGraph::from_clips(clips);
        let mut run = AnimatorRun { nodes, current: animator.default, clip_time: 0.0 };
        let (mut player, mut transitions) = (AnimationPlayer::default(), AnimationTransitions::new());
        enter(animator, &mut run, &mut player, &mut transitions, animator.default, 0.0, 0.0);
        commands.entity(root).insert((player, transitions, AnimationGraphHandle(graphs.add(graph)), run));
        bind_targets(&mut commands, root, &children, &names, &owners);
    }
}

/// Starts state `index` `at` real seconds in, cross-fading over `fade` seconds.
fn enter(animator: &SceneAnimator, run: &mut AnimatorRun, player: &mut AnimationPlayer, transitions: &mut AnimationTransitions, index: usize, at: f32, fade: f32) {
    let (Some(state), Some(&node)) = (animator.states.get(index), run.nodes.get(index)) else { return };
    let active = transitions.play(player, node, Duration::from_secs_f32(fade.max(0.0)));
    active.set_speed(state.speed);
    if state.looping {
        active.repeat();
    }
    run.current = index;
    run.clip_time = at * state.speed.abs();
    let seek = if state.looping && state.length > 0.0 { run.clip_time % state.length } else { run.clip_time.min(state.length) };
    active.seek_to(seek);
}

pub(crate) fn run_animators(
    mut commands: Commands,
    time: Res<Time>,
    mut animators: Query<(Entity, &SceneAnimator, &mut AnimatorRun, &mut AnimationPlayer, &mut AnimationTransitions, Option<&PlaySceneState>)>,
) {
    for (entity, animator, mut run, mut player, mut transitions, play) in &mut animators {
        if let Some(play) = play {
            match animator.state(&play.state) {
                Some(index) => enter(animator, &mut run, &mut player, &mut transitions, index, play.at, 0.0),
                None => warn!("{entity}: no animator state {:?}", play.state),
            }
            commands.entity(entity).remove::<PlaySceneState>();
            continue;
        }
        let (current, clip_time, exit) = advance(animator, run.current, run.clip_time, time.delta_secs());
        run.current = current;
        run.clip_time = clip_time;
        if let Some((to, fade)) = exit {
            enter(animator, &mut run, &mut player, &mut transitions, to, 0.0, fade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{SceneAnimState, SceneStateExit};

    #[test]
    fn exit_time_counts_clip_lengths() {
        let state = |name: &str, speed, exit| SceneAnimState { name: name.into(), length: 1.0 / 3.0, speed, exit, ..default() };
        let animator = SceneAnimator {
            states: vec![state("idle", 1.0, None), state("sign", 0.5, Some(SceneStateExit { to: 0, time: 5.0, duration: 0.25 }))],
            default: 0,
        };
        // Five lengths of a third of a second at half speed: 3.33 s.
        let (mut current, mut clip, mut left) = (1, 0.0, None);
        let mut seconds = 0.0f32;
        while left.is_none() {
            (current, clip, left) = advance(&animator, current, clip, 0.01);
            seconds += 0.01;
        }
        assert!((seconds - 10.0f32 / 3.0).abs() < 0.011, "{seconds}");
        assert_eq!((current, clip, left), (0, 0.0, Some((0, 0.25))));
        // A state without an exit stays.
        assert_eq!(advance(&animator, 0, 5.0, 1.0).0, 0);
    }
}
