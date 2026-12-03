//! Fingertip swipes across a surface, and taps on it told apart from them.
//!
//! An [`Interactable`](crate::Interactable) with a [`Swipeable`] is a surface a poke pointer (a
//! fingertip) can swipe: a fingertip that moves [`SwipeSettings::distance`] along the
//! surface's axis within [`SwipeSettings::seconds`] while touching it sends a [`Swipe3d`].
//!
//! * One swipe per touch: the finger has to leave the surface before the next (off it for
//!   less than [`SwipeSettings::gap_seconds`] it is still the same touch), and for
//!   [`SwipeSettings::back_seconds`] after a swipe none the other way on that surface (the
//!   hand going back for the next swipe is not one).
//! * Several interactables can be one surface ([`Swipeable::surface`]): a swipe goes on across
//!   them (the two pages of a book).
//! * A fingertip's tap on a swipeable surface is a [`Tap3d`], sent when the finger lets go
//!   having moved less than [`SwipeSettings::tap_slop`] along the axis, and not while or just
//!   after it swiped there (even a swipe nobody acts on): read it instead of the poke's
//!   `Interaction3d` activation, which comes on the push and may be the start of a swipe.
//! * While a fingertip is on a surface (and [`SwipeSettings::quiet_seconds`] after, or while it
//!   swipes) [`Swipes::busy`] says so: other pointers' activations of it (a pinch closing or a
//!   ray clicking mid-swipe) are best ignored then.
//!
//! Lengths are a real hand's (metres), in the world times [`ViewerScale`].

mod track;

use bevy::prelude::*;

use crate::{Interaction3d, Phase, Pointer, PointerMode, PointerState, ViewerScale};

pub use track::Track;

/// A surface fingertips swipe across: along `axis` (world) a swipe is positive.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Swipeable {
    pub axis: Vec3,
    /// The surface it is part of (its own entity when `None`): one swipe across all of them.
    pub surface: Option<Entity>,
    pub enabled: bool,
}

impl Swipeable {
    pub fn new(axis: Vec3) -> Self {
        Self { axis, surface: None, enabled: true }
    }

    /// Part of the surface `surface`.
    pub fn of(self, surface: Entity) -> Self {
        Self { surface: Some(surface), ..self }
    }
}

/// A fingertip swiped across a surface: along its axis (`positive`) or against it.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Swipe3d {
    pub pointer: Entity,
    pub surface: Entity,
    pub positive: bool,
}

/// A fingertip tapped an interactable of a swipeable surface (not a swipe).
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Tap3d {
    pub pointer: Entity,
    pub target: Entity,
}

/// What makes a swipe and a tap (lengths in real metres, times [`ViewerScale`]; seconds).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SwipeSettings {
    /// How far along the axis a fingertip moves to swipe.
    pub distance: f32,
    /// Within this long: a slow drift is not a swipe.
    pub seconds: f32,
    /// After a swipe, one the other way on the same surface waits this long.
    pub back_seconds: f32,
    /// A fingertip off the surface this briefly is still on the same touch.
    pub gap_seconds: f32,
    /// A tap moves less than this along the axis; a fingertip that moves more is swiping.
    pub tap_slop: f32,
    /// A fingertip that was swiping taps nothing for this long after.
    pub tap_after_swipe_seconds: f32,
    /// [`Swipes::busy`] this long after a fingertip leaves the surface.
    pub quiet_seconds: f32,
}

impl Default for SwipeSettings {
    fn default() -> Self {
        Self { distance: 0.06, seconds: 0.6, back_seconds: 0.8, gap_seconds: 0.3, tap_slop: 0.02, tap_after_swipe_seconds: 0.6, quiet_seconds: 0.4 }
    }
}

/// The fingertips' swipes in progress.
#[derive(Resource, Debug, Default)]
pub struct Swipes {
    now: f32,
    /// Each poke pointer's track, on the surface it is on.
    tracks: Vec<(Entity, Option<Entity>, Track)>,
    /// Surfaces with a fingertip on them, until when.
    busy: Vec<(Entity, f32)>,
    /// Each surface's last swipe: its sign and time.
    last: Vec<(Entity, bool, f32)>,
    /// Fingertips pressed on a swipeable target: where, waiting to let go.
    taps: Vec<(Entity, Entity, Vec3)>,
}

impl Swipes {
    /// Whether a fingertip is on (or swiping across, or just left) `surface`.
    pub fn busy(&self, surface: Entity) -> bool {
        self.busy.iter().any(|(busy, until)| *busy == surface && self.now < *until)
    }

    fn hold(&mut self, surface: Entity, until: f32) {
        match self.busy.iter_mut().find(|(busy, _)| *busy == surface) {
            Some((_, at)) => *at = at.max(until),
            None => self.busy.push((surface, until)),
        }
    }

    fn swiping(&self, pointer: Entity) -> bool {
        self.tracks.iter().any(|(tracked, _, track)| *tracked == pointer && track.swiping(self.now))
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn swipes(
    time: Res<Time>,
    settings: Res<SwipeSettings>,
    scale: Res<ViewerScale>,
    pointers: Query<(Entity, &Pointer, &PointerState)>,
    surfaces: Query<&Swipeable>,
    mut interactions: MessageReader<Interaction3d>,
    mut state: ResMut<Swipes>,
    mut swiped: MessageWriter<Swipe3d>,
    mut tapped: MessageWriter<Tap3d>,
) {
    let (settings, scale, now) = (*settings, scale.0, time.elapsed_secs());
    let state = &mut *state;
    state.now = now;
    state.tracks.retain(|(pointer, ..)| pointers.contains(*pointer));
    state.busy.retain(|(_, until)| now < *until);
    let swipeable = |entity: Entity| surfaces.get(entity).ok().filter(|swipeable| swipeable.enabled).map(|swipeable| (swipeable.surface.unwrap_or(entity), swipeable.axis.normalize_or_zero()));
    let tip = |pointer: Entity| pointers.get(pointer).ok().and_then(|(_, pointer, _)| pointer.ray).map(|ray| ray.origin);

    // Taps: pressed on a swipeable target, let go without moving along its axis or swiping.
    for interaction in interactions.read().filter(|interaction| matches!(interaction.mode, PointerMode::Poke { .. })) {
        match (interaction.phase, swipeable(interaction.target), tip(interaction.pointer)) {
            (Phase::Down, Some(_), Some(at)) => {
                state.taps.retain(|(pointer, ..)| *pointer != interaction.pointer);
                if !state.swiping(interaction.pointer) {
                    state.taps.push((interaction.pointer, interaction.target, at));
                }
            }
            (Phase::Up, ..) => {
                let Some(index) = state.taps.iter().position(|(pointer, ..)| *pointer == interaction.pointer) else { continue };
                let (pointer, target, from) = state.taps.swap_remove(index);
                let axis = swipeable(target).map_or(Vec3::ZERO, |(_, axis)| axis);
                let still = tip(pointer).is_some_and(|at| (at - from).dot(axis).abs() < settings.tap_slop * scale);
                if still && !state.swiping(pointer) {
                    tapped.write(Tap3d { pointer, target });
                }
            }
            _ => {}
        }
    }

    // Swipes: each fingertip on a swipeable surface, along its axis.
    for (entity, pointer, pointer_state) in &pointers {
        let PointerMode::Poke { .. } = pointer.mode else { continue };
        let on = pointer_state.contact.and_then(|contact| swipeable(contact.entity));
        let index = state.tracks.iter().position(|(tracked, ..)| *tracked == entity).unwrap_or_else(|| {
            state.tracks.push((entity, None, Track::default()));
            state.tracks.len() - 1
        });
        let (_, surface, track) = &mut state.tracks[index];
        if let Some((now_on, _)) = on
            && *surface != Some(now_on)
        {
            // Onto another surface: a new touch there.
            (*surface, *track) = (Some(now_on), Track::default());
        }
        let along = on.zip(pointer.ray).map(|((_, axis), ray)| ray.origin.dot(axis));
        let sign = track.step(along, now, &settings, scale);
        let (surface, swiping, until) = (*surface, track.swiping(now), track.swiping_until());
        let Some(surface) = surface else { continue };
        if on.is_some() {
            state.hold(surface, now + settings.quiet_seconds);
        }
        if swiping {
            state.hold(surface, until);
            state.taps.retain(|(pointer, ..)| *pointer != entity);
        }
        let Some(positive) = sign else { continue };
        if state.last.iter().any(|(last, sign, at)| *last == surface && *sign != positive && now - at < settings.back_seconds) {
            continue;
        }
        state.last.retain(|(last, ..)| *last != surface);
        state.last.push((surface, positive, now));
        swiped.write(Swipe3d { pointer: entity, surface, positive });
    }
}
