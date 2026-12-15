//! The seated mode's part of the viewer layer: seating the pointer camera at the
//! [`ViewerSeat`], and the one hand a flat screen has.
//!
//! There are no tracked hands on a flat screen. Its single right [`ViewerHand`] stands for the
//! seated player's pointing: along the view, from the eyes, while the close look (the focus) is
//! held - at what the centre of the screen is on, as the mouse pointer does then.

use bevy::prelude::*;
use fauri_input_core::{Handedness, ViewerHand, ViewerSeat};

use super::SeatedLook;
use crate::PointerCamera;

/// The flat screen's hand.
#[derive(Component)]
pub(super) struct SeatedHand;

pub(super) fn spawn_hand(mut commands: Commands) {
    commands.spawn((Name::new("Seated hand"), SeatedHand, ViewerHand::new(Handedness::Right)));
}

/// A changed seat gives the pointer camera a fresh seated look there, turned toward the seat's
/// `look_at`; no seat takes the seated look away. Only a change does anything, so an
/// application that never sets a seat keeps its own `SeatedLook`.
pub(super) fn seat(mut commands: Commands, seat: Res<ViewerSeat>, cameras: Query<Entity, With<PointerCamera>>) {
    if !seat.is_changed() || (seat.is_added() && seat.0.is_none()) {
        return;
    }
    for camera in &cameras {
        match seat.0 {
            Some(at) => {
                let mut look = SeatedLook::new(at.eye);
                if let Some(point) = at.look_at {
                    look.look_at(point);
                }
                commands.entity(camera).insert(look);
            }
            None => {
                commands.entity(camera).remove::<SeatedLook>();
            }
        }
    }
}

/// The hand points along the view from the eyes while a seated camera is focused.
pub(super) fn point(cameras: Query<(&SeatedLook, &Transform), With<PointerCamera>>, mut hands: Query<&mut ViewerHand, With<SeatedHand>>) {
    let pointing = cameras.iter().find(|(look, _)| look.focused).map(|(_, view)| Ray3d::new(view.translation, view.forward()));
    for mut hand in &mut hands {
        let pointed = ViewerHand { pointing, ..*hand };
        hand.set_if_neq(pointed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fauri_input_core::{LookAngles, SeatAt};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ViewerSeat>().add_systems(Startup, spawn_hand).add_systems(Update, (seat, point).chain());
        app.world_mut().spawn(PointerCamera);
        app.update();
        app
    }

    fn camera(app: &mut App) -> Option<SeatedLook> {
        app.world_mut().query_filtered::<Option<&SeatedLook>, With<PointerCamera>>().single(app.world()).unwrap().cloned()
    }

    #[test]
    fn a_seat_request_seats_the_camera_and_none_lets_it_go() {
        let mut app = app();
        assert!(camera(&mut app).is_none(), "no seat, no seated look");
        let eye = Transform::from_xyz(1.0, 1.2, 0.0);
        app.world_mut().resource_mut::<ViewerSeat>().0 = Some(SeatAt { eye, look_at: Some(Vec3::new(2.0, 1.2, -1.0)) });
        app.update();
        let look = camera(&mut app).expect("seated");
        assert_eq!(look.seat, eye);
        assert!((look.angles.yaw - 45.0).abs() < 1e-3 && look.angles.pitch.abs() < 1e-3, "{:?}", look.angles);
        // Turned away, then seated again with the same seat: the view turns back.
        app.world_mut().query::<&mut SeatedLook>().single_mut(app.world_mut()).unwrap().angles = LookAngles::new(-90.0, 0.0);
        app.world_mut().resource_mut::<ViewerSeat>().set_changed();
        app.update();
        assert!((camera(&mut app).unwrap().angles.yaw - 45.0).abs() < 1e-3);
        app.world_mut().resource_mut::<ViewerSeat>().0 = None;
        app.update();
        assert!(camera(&mut app).is_none());
    }

    #[test]
    fn the_hand_points_along_the_view_while_focused() {
        let mut app = app();
        let view = Transform::from_xyz(0.0, 1.0, 0.0).looking_to(Vec3::X, Vec3::Y);
        let mut look = SeatedLook::new(view);
        look.focused = true;
        let camera = app.world_mut().query_filtered::<Entity, With<PointerCamera>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(camera).insert((look, view));
        app.update();
        let hand = *app.world_mut().query::<&ViewerHand>().single(app.world()).unwrap();
        let ray = hand.pointing.expect("pointing in focus");
        assert!(ray.origin == view.translation && ray.direction.distance(Vec3::X) < 1e-6 && hand.hand == Handedness::Right);
        app.world_mut().get_mut::<SeatedLook>(camera).unwrap().focused = false;
        app.update();
        assert!(app.world_mut().query::<&ViewerHand>().single(app.world()).unwrap().pointing.is_none());
    }
}
