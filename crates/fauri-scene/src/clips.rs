//! Playing an entity's [`SceneClips`]: the clip file's first animation, bound to the entity's
//! subtree by names ([`CLIP_ROOT`] for the entity itself), played once and held at its last
//! pose (Unity's `ClampForever`).

use bevy::animation::{AnimatedBy, AnimationTargetId};
use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;

use crate::data::{CLIP_ROOT, SceneAnimator, SceneClips};

/// Plays clip `index` of this entity's [`SceneClips`] at `speed`. Insert again to replay.
#[derive(Component, Debug, Clone, Copy)]
pub struct PlaySceneClip {
    pub index: usize,
    pub speed: f32,
}

pub(crate) fn play_clips(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    requests: Query<(Entity, &SceneClips, &PlaySceneClip), Changed<PlaySceneClip>>,
    children: Query<&Children>,
    names: Query<&Name>,
    owners: Query<(), Or<(With<SceneAnimator>, With<SceneClips>)>>,
) {
    for (root, clips, play) in &requests {
        let Some(file) = clips.clips.get(play.index) else {
            warn!("no clip {} on {root}", play.index);
            continue;
        };
        let clip: Handle<AnimationClip> = server.load(GltfAssetLabel::Animation(0).from_asset(file.clone()));
        let (graph, node) = AnimationGraph::from_clip(clip);
        let mut player = AnimationPlayer::default();
        player.play(node).set_speed(play.speed);
        commands.entity(root).insert((player, AnimationGraphHandle(graphs.add(graph))));
        bind_targets(&mut commands, root, &children, &names, &owners);
    }
}

/// Makes `root` and every named descendant targets of `root`'s player, by their path of names
/// from it; a descendant in `owners` (one with its own clips) keeps its subtree.
pub(crate) fn bind_targets(commands: &mut Commands, root: Entity, children: &Query<&Children>, names: &Query<&Name>, owners: &Query<(), Or<(With<SceneAnimator>, With<SceneClips>)>>) {
    let mut stack = vec![(root, vec![Name::new(CLIP_ROOT)])];
    while let Some((entity, path)) = stack.pop() {
        commands.entity(entity).insert((AnimationTargetId::from_names(path.iter()), AnimatedBy(root)));
        for child in children.get(entity).into_iter().flatten() {
            let Ok(name) = names.get(*child) else { continue };
            if owners.contains(*child) {
                continue;
            }
            let mut child_path = path.clone();
            child_path.push(name.clone());
            stack.push((*child, child_path));
        }
    }
}
