//! The per-frame system that turns pointers + interactables into [`Interaction3d`] messages.

use bevy::prelude::*;

use crate::{
    InteractState, Interactable, Interaction3d, Phase, Pointer, PointerMode, PointerState, PokeContact, ViewerScale,
    hit::{Candidate, distance_to, pinch_hit, poke_hit, project_on_front, ray_hit},
};

/// Poke and pinch lengths are a real hand's (metres), in the world times [`ViewerScale`].
///
/// Poke: a surface that selects on touch releases only after retreating this far out again.
const POKE_RELEASE_MARGIN: f32 = 0.008;
/// Poke: a surface with travel releases once the finger is back above this part of it.
const POKE_RELEASE_TRAVEL: f32 = 0.5;
/// Poke: a surface that is being touched keeps the fingertip this far beyond its edges, so a
/// finger on the rim does not flicker and a drag may end a little outside.
const POKE_EDGE_MARGIN: f32 = 0.015;
/// Pinch: a target held by a pinch keeps it up to this many times the pinch's reach away.
const PINCH_HOLD: f32 = 2.0;

pub(crate) fn process_pointers(
    mut pointers: Query<(Entity, &Pointer, &mut PointerState)>,
    mut targets: Query<(Entity, &Interactable, &GlobalTransform, &mut InteractState)>,
    visibility: Query<&InheritedVisibility>,
    scale: Res<ViewerScale>,
    mut out: MessageWriter<Interaction3d>,
) {
    let scale = scale.0;
    for (_, _, _, mut state) in &mut targets {
        if *state != InteractState::default() {
            *state = InteractState::default();
        }
    }

    for (pointer_entity, pointer, mut state) in &mut pointers {
        // 1. What is the pointer over right now?
        let mut best: Option<Candidate> = None;
        let mut proximity: Option<f32> = None;
        if let Some(ray) = pointer.ray {
            for (entity, shape, transform, _) in &targets {
                // What cannot be seen (a hidden menu page, say) cannot be hit either.
                if !shape.enabled || visibility.get(entity).is_ok_and(|visible| !visible.get()) {
                    continue;
                }
                let candidate = match pointer.mode {
                    PointerMode::Ray { max_distance } => {
                        ray_hit(entity, shape, transform, ray, max_distance)
                    }
                    PointerMode::Poke { radius } => {
                        let distance = distance_to(shape, transform, ray.origin);
                        proximity = Some(proximity.map_or(distance, |nearest| nearest.min(distance)));
                        let touched = state.contact.is_some_and(|contact| contact.entity == entity);
                        let margin = if touched { POKE_EDGE_MARGIN * scale } else { 0.0 };
                        poke_hit(entity, shape, transform, ray.origin, radius, margin, scale)
                    }
                    PointerMode::Pinch { radius } => {
                        let held = state.captured == Some(entity);
                        pinch_hit(entity, shape, transform, ray.origin, if held { radius * PINCH_HOLD } else { radius })
                    }
                };
                if let Some(c) = candidate
                    && best.as_ref().is_none_or(|b| c.beats(b, pointer.mode))
                {
                    best = Some(c);
                }
            }
        }

        // 2. Is the pointer "down"?
        state.proximity = proximity;
        if let PointerMode::Poke { .. } = pointer.mode {
            state.armed = match &best {
                Some(c) if c.gap > 0.0 => Some(c.hit.entity),
                Some(c) if state.armed == Some(c.hit.entity) => state.armed,
                _ => None,
            };
        }
        // The surface the fingertip is on, having come to it from the front.
        let touch = best.as_ref().filter(|c| state.armed == Some(c.hit.entity) && c.gap <= 0.0);
        state.contact =
            touch.map(|c| PokeContact { entity: c.hit.entity, normal: c.normal, depth: -c.gap, travel: c.travel });
        let push = touch.map(|c| (c.hit.entity, (-c.gap).min(c.travel) / c.z_scale));
        let down = match pointer.mode {
            PointerMode::Ray { .. } | PointerMode::Pinch { .. } => pointer.pressed && pointer.ray.is_some(),
            PointerMode::Poke { .. } => match &best {
                Some(c) if state.down => {
                    // Negative for a surface without travel: it lets go a little above itself.
                    state.captured == Some(c.hit.entity)
                        && -c.gap >= (c.travel * POKE_RELEASE_TRAVEL).min(c.travel - POKE_RELEASE_MARGIN * scale)
                }
                Some(c) => state.armed == Some(c.hit.entity) && -c.gap >= c.travel,
                None => false,
            },
        };

        let hit = best.map(|c| c.hit);
        let message = |target: Entity, phase: Phase, world: Vec3, local: Vec3| Interaction3d {
            pointer: pointer_entity,
            target,
            phase,
            device: pointer.device,
            mode: pointer.mode,
            world,
            local,
        };

        // 3. Hover transitions (suppressed while a target has captured the pointer).
        if state.captured.is_none() {
            let old = state.hover.map(|h| h.entity);
            let new = hit.map(|h| h.entity);
            if old != new {
                if let Some(h) = state.hover {
                    out.write(message(h.entity, Phase::Leave, h.world, h.local));
                }
                if let Some(h) = hit {
                    out.write(message(h.entity, Phase::Enter, h.world, h.local));
                }
            }
        }
        state.hover = hit;

        // 4. Press / drag / release.
        match (state.down, down) {
            (false, true) => {
                if let Some(h) = hit {
                    state.captured = Some(h.entity);
                    out.write(message(h.entity, Phase::Down, h.world, h.local));
                }
            }
            (true, true) => {
                if let Some(target) = state.captured
                    && let Ok((_, shape, transform, _)) = targets.get(target)
                    && let Some(ray) = pointer.ray
                    && let Some((world, local)) = project_on_front(shape, transform, ray, pointer.mode)
                {
                    out.write(message(target, Phase::Drag, world, local));
                }
            }
            (true, false) => {
                if let Some(target) = state.captured.take() {
                    let (world, local) = hit
                        .filter(|h| h.entity == target)
                        .map(|h| (h.world, h.local))
                        .unwrap_or_default();
                    out.write(message(target, Phase::Up, world, local));
                    match hit {
                        Some(h) if h.entity == target => {
                            out.write(message(target, Phase::Click, h.world, h.local));
                        }
                        other => {
                            // Released elsewhere: the old target stops being hovered, and
                            // whatever is under the pointer now starts.
                            out.write(message(target, Phase::Leave, world, local));
                            if let Some(h) = other {
                                out.write(message(h.entity, Phase::Enter, h.world, h.local));
                            }
                        }
                    }
                }
            }
            (false, false) => {}
        }
        state.down = down;

        // 5. Visual feedback counters.
        let hovered = state.captured.or(state.hover.map(|h| h.entity));
        if let Some(entity) = hovered
            && let Ok((_, _, _, mut feedback)) = targets.get_mut(entity)
        {
            feedback.hovered += 1;
            if state.captured == Some(entity) {
                feedback.pressed += 1;
            }
        }
        if let Some((entity, push)) = push
            && let Ok((_, _, _, mut feedback)) = targets.get_mut(entity)
        {
            feedback.push = feedback.push.max(push);
        }
    }
}
