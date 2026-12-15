//! Seating the headset player: a [`ViewerSeat`] moves the tracking root (`XrTrackingRoot`) so
//! that the head lands on the seat's eyes, turned about the vertical only so that it faces the
//! seat's `look_at` (or the seat's forward) - the floor stays level, nothing tilts. The player
//! keeps moving freely from there (leaning in, looking around). The root is scaled by
//! `ViewerScale`: the head's moves, the eyes' separation and the hands go into the world that
//! many times larger.
//!
//! It is done again on every write of the seat (even with the same value) and when the runtime
//! moves its reference space (`XrEventReferenceSpaceChangePending`: the system's recentre) or
//! the scale changes,
//! [`RESEAT_DELAY`] after the event, once the new space is in effect. A write before the head is
//! located (no session yet) waits for it. No seat leaves the root where it is; the shell's
//! eye-level origin (`XrShell::eyes`) is the placement before any seat.

use bevy::prelude::*;
use bevy_mod_openxr::poll_events::OxrEventIn;
use bevy_mod_xr::{
    camera::XrCamera,
    session::{XrState, XrTrackingRoot},
};
use fauri_input_core::{SeatAt, ViewerScale, ViewerSeat};

use crate::viewer::head_pose;

/// Seconds between the runtime's recentre event and seating the player again.
pub const RESEAT_DELAY: f32 = 0.3;

/// A seat to apply once the head is located, and a recentre waiting for its time.
#[derive(Resource, Default, Debug)]
pub(crate) struct Reseat {
    pending: bool,
    /// Real time at which to seat again after a recentre.
    due: Option<f32>,
}

/// The yaw (radians about +Y) that turns -Z toward `direction` seen from above.
fn yaw_toward(direction: Vec3) -> f32 {
    if direction.xz().length_squared() < 1e-12 { 0.0 } else { (-direction.x).atan2(-direction.z) }
}

/// The tracking root's pose that puts a head at `head` (tracking space) on the seat's eyes,
/// facing its `look_at` (or its forward) about the vertical only, with the tracking space
/// scaled by `scale` (world units per real metre).
pub fn root_for_seat(seat: &SeatAt, head: &Transform, scale: f32) -> Transform {
    let facing = seat.look_at.map_or(*seat.eye.forward(), |point| point - seat.eye.translation);
    let rotation = Quat::from_rotation_y(yaw_toward(facing) - yaw_toward(*head.forward()));
    Transform { translation: seat.eye.translation - rotation * (head.translation * scale), rotation, scale: Vec3::splat(scale) }
}

/// The runtime's recentre.
pub(crate) fn on_event(event: OxrEventIn, time: Res<Time<Real>>, mut reseat: ResMut<Reseat>) {
    if let openxr::Event::ReferenceSpaceChangePending(_) = *event {
        info!("reference space changes: seating again");
        reseat.due = Some(time.elapsed_secs() + RESEAT_DELAY);
    }
}

pub(crate) fn seat(
    seat: Res<ViewerSeat>,
    scale: Res<ViewerScale>,
    state: Option<Res<XrState>>,
    time: Res<Time<Real>>,
    mut reseat: ResMut<Reseat>,
    eyes: Query<(&XrCamera, &Transform), Without<XrTrackingRoot>>,
    mut root: Query<&mut Transform, With<XrTrackingRoot>>,
) {
    if (seat.is_changed() && !(seat.is_added() && seat.0.is_none())) || (scale.is_changed() && !scale.is_added()) {
        reseat.pending = true;
    }
    if reseat.due.is_some_and(|due| time.elapsed_secs() >= due) {
        reseat.due = None;
        reseat.pending = true;
    }
    let Some(at) = seat.0.filter(|_| reseat.pending) else {
        reseat.pending = false;
        return;
    };
    let mut located: Vec<(u32, Transform)> = eyes.iter().map(|(camera, transform)| (camera.0, *transform)).collect();
    located.sort_by_key(|(index, _)| *index);
    let located: Vec<Transform> = located.into_iter().map(|(_, eye)| eye).collect();
    // Not located yet: before the session runs, the cameras stand at the origin.
    let head = head_pose(&located).filter(|head| *head != Transform::IDENTITY && matches!(state.as_deref(), Some(XrState::Running)));
    let (Some(head), Ok(mut root)) = (head, root.single_mut()) else { return };
    *root = root_for_seat(&at, &head, scale.0);
    reseat.pending = false;
    info!("seated: head {} -> eyes {}, root {}", head.translation, at.eye.translation, root.translation);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_head(root: &Transform, head: &Transform) -> Transform {
        root.mul_transform(*head)
    }

    #[test]
    fn the_head_lands_on_the_seat_facing_the_target() {
        let eye = Transform::from_xyz(2.0, 1.3, -1.0).with_rotation(Quat::from_rotation_y(0.5));
        let seat = SeatAt { eye, look_at: Some(Vec3::new(3.0, 0.9, -2.0)) };
        // Standing in the room, turned and looking a little down and to the side.
        let head = Transform::from_xyz(0.4, 1.7, 0.3).with_rotation(Quat::from_euler(EulerRot::YXZ, -1.1, -0.3, 0.05));
        let root = root_for_seat(&seat, &head, 1.0);
        let placed = world_head(&root, &head);
        assert!(placed.translation.distance(eye.translation) < 1e-5, "{placed:?}");
        let facing = Vec3::new(1.0, 0.0, -1.0).normalize();
        let forward = placed.forward().with_y(0.0).normalize();
        assert!(forward.distance(facing) < 1e-4, "{forward}");
        // Yaw only: the floor stays level.
        assert!((root.rotation * Vec3::Y).distance(Vec3::Y) < 1e-6);
    }

    #[test]
    fn without_a_target_the_head_faces_the_seat_forward() {
        let eye = Transform::from_xyz(0.0, 100.0, 0.0);
        let head = Transform::from_xyz(0.0, 1.2, 0.0).with_rotation(Quat::from_rotation_y(2.0));
        let placed = world_head(&root_for_seat(&SeatAt { eye, look_at: None }, &head, 1.0), &head);
        assert!(placed.translation.distance(eye.translation) < 1e-5 && placed.forward().distance(Vec3::NEG_Z) < 1e-5);
    }

    #[test]
    fn a_scaled_root_seats_the_head_and_scales_its_moves() {
        let eye = Transform::from_xyz(2.0, 2.05, -1.0);
        let seat = SeatAt { eye, look_at: Some(Vec3::new(3.5, 0.75, -1.0)) };
        let head = Transform::from_xyz(0.4, 1.7, 0.3).with_rotation(Quat::from_rotation_y(-0.7));
        let root = root_for_seat(&seat, &head, 3.0);
        let placed = world_head(&root, &head);
        assert!(placed.translation.distance(eye.translation) < 1e-5, "{placed:?}");
        assert!((placed.scale - Vec3::splat(3.0)).length() < 1e-5);
        // Facing the target about the vertical, as unscaled.
        assert!(placed.forward().with_y(0.0).normalize().distance(Vec3::X) < 1e-4);
        // Leaning 10 cm toward the target moves the head 30 cm in the world.
        let lean = Transform::from_translation(head.translation + head.forward() * 0.1).with_rotation(head.rotation);
        let leaned = world_head(&root, &lean).translation;
        assert!((leaned.distance(eye.translation) - 0.3).abs() < 1e-4 && (leaned - eye.translation).normalize().distance(Vec3::X) < 1e-4);
        // The eyes 64 mm apart are 192 mm apart in the world.
        let (left, right) = (root.transform_point(Vec3::new(-0.032, 1.6, 0.0)), root.transform_point(Vec3::new(0.032, 1.6, 0.0)));
        assert!((left.distance(right) - 0.192).abs() < 1e-5);
    }

    #[test]
    fn a_seat_waits_for_the_head_and_none_keeps_the_root() {
        let mut app = App::new();
        app.init_resource::<ViewerSeat>().init_resource::<ViewerScale>().init_resource::<Reseat>().init_resource::<Time<Real>>().add_systems(Update, seat);
        let root = app.world_mut().spawn((XrTrackingRoot, Transform::from_xyz(5.0, 0.0, 0.0))).id();
        app.update();
        let eye = Transform::from_xyz(1.0, 1.2, 1.0);
        app.world_mut().resource_mut::<ViewerSeat>().0 = Some(SeatAt { eye, look_at: None });
        app.update();
        assert_eq!(app.world().get::<Transform>(root).unwrap().translation, Vec3::new(5.0, 0.0, 0.0), "no head yet");
        app.insert_resource(XrState::Running);
        for (index, x) in [(0, -0.03), (1, 0.03)] {
            app.world_mut().spawn((XrCamera(index), Transform::from_xyz(x, 1.6, 0.2), ChildOf(root)));
        }
        app.update();
        let placed = app.world().get::<Transform>(root).unwrap().mul_transform(Transform::from_xyz(0.0, 1.6, 0.2));
        assert!(placed.translation.distance(eye.translation) < 1e-5);
        app.world_mut().resource_mut::<ViewerSeat>().0 = None;
        app.update();
        assert!(app.world().get::<Transform>(root).unwrap().mul_transform(Transform::from_xyz(0.0, 1.6, 0.2)).translation.distance(eye.translation) < 1e-5);
    }
}
