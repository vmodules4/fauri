//! The free camera: the right mouse button held turns it, WASD moves it (Q / E down / up, Shift
//! four times faster, Ctrl four times slower), the wheel moves it forward or back, or with the
//! right button held changes the speed. F frames the selection, else the open file (opening one
//! frames it at a three-quarter angle), 1-9 go to its viewpoints.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::camera::primitives::Aabb;
use bevy::prelude::*;

use crate::{Act, Selected, StartArgs, Viewpoint, open::Opened, ui::OverView};

/// Radians per pixel of mouse motion.
const TURN: f32 = 0.003;
/// Pixels of a touchpad's scroll that count as one wheel step.
const PIXELS_PER_STEP: f32 = 40.0;

#[derive(Resource)]
pub(crate) struct Fly {
    /// Metres (scene units) a second.
    pub speed: f32,
    /// The command line placed the camera: the first open file is not framed.
    placed: bool,
}

pub(crate) fn plugin(app: &mut App) {
    app.insert_resource(Fly { speed: 2.0, placed: false }).add_systems(PostStartup, place_from_args).add_systems(Update, (fly, jump, frame).chain());
}

/// A rotation of `yaw` around Y then `pitch` around X (radians), no roll.
fn look(yaw: f32, pitch: f32) -> Quat {
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0)
}

/// The camera's yaw and pitch in degrees (as `--camera` takes them).
pub(crate) fn angles(transform: &Transform) -> (f32, f32) {
    let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
    (yaw.to_degrees(), pitch.to_degrees())
}

fn place_from_args(args: Res<StartArgs>, mut fly: ResMut<Fly>, mut cameras: Query<&mut Transform, With<Camera3d>>) {
    let Some((at, yaw, pitch)) = args.0.camera else { return };
    for mut transform in &mut cameras {
        *transform = Transform::from_translation(at).with_rotation(look(yaw.to_radians(), pitch.to_radians()));
    }
    fly.placed = true;
}

#[allow(clippy::too_many_arguments)]
fn fly(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    over: Res<OverView>,
    mut fly: ResMut<Fly>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
) {
    let Some(mut transform) = cameras.iter_mut().next() else { return };
    let turning = buttons.pressed(MouseButton::Right);
    if turning && motion.delta != Vec2::ZERO {
        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        transform.rotation = look(yaw - motion.delta.x * TURN, (pitch - motion.delta.y * TURN).clamp(-1.55, 1.55));
    }
    let steps = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_STEP,
    };
    if steps != 0.0 && over.0 {
        if turning {
            fly.speed = (fly.speed * 1.25f32.powf(steps)).clamp(0.05, 500.0);
        } else {
            let forward = transform.forward();
            transform.translation += forward * steps * fly.speed * 0.2;
        }
    }
    let axis = |plus: KeyCode, minus: KeyCode| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
    let local = Vec3::new(axis(KeyCode::KeyD, KeyCode::KeyA), 0.0, axis(KeyCode::KeyS, KeyCode::KeyW));
    let lift = axis(KeyCode::KeyE, KeyCode::KeyQ);
    if local == Vec3::ZERO && lift == 0.0 {
        return;
    }
    let boost = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        4.0
    } else if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
        0.25
    } else {
        1.0
    };
    let step = fly.speed * boost * time.delta_secs();
    let along = transform.rotation * local;
    transform.translation += (along + Vec3::Y * lift) * step;
}

/// The open file's viewpoints, by label, with their world poses.
pub(crate) fn viewpoints(points: &Query<(&Viewpoint, &GlobalTransform)>) -> Vec<(String, Transform)> {
    let mut found: Vec<(String, Transform)> = points
        .iter()
        .map(|(point, global)| {
            let pose = global.mul_transform(point.eye).compute_transform();
            (point.label.clone(), Transform::from_translation(pose.translation).with_rotation(pose.rotation))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn jump(mut acts: MessageReader<Act>, points: Query<(&Viewpoint, &GlobalTransform)>, mut cameras: Query<&mut Transform, With<Camera3d>>) {
    for act in acts.read() {
        let Act::View(index) = act else { continue };
        if let Some((_, pose)) = viewpoints(&points).get(*index)
            && let Some(mut transform) = cameras.iter_mut().next()
        {
            *transform = *pose;
        }
    }
}

/// Frames the open file: on F, and once after it is opened and has bounds (the first file
/// goes to `--view` instead, when it has that viewpoint).
#[allow(clippy::too_many_arguments)]
fn frame(
    mut acts: MessageReader<Act>,
    mut opened: ResMut<Opened>,
    mut fly: ResMut<Fly>,
    mut start: ResMut<StartArgs>,
    selected: Res<Selected>,
    descendants: Query<&Children>,
    bounds: Query<(&Aabb, &GlobalTransform)>,
    points: Query<(&Viewpoint, &GlobalTransform)>,
    mut cameras: Query<(&mut Transform, &Projection), With<Camera3d>>,
) {
    // Every message read: one left unread would be read again next frame.
    let asked = acts.read().filter(|act| **act == Act::Frame).count() > 0;
    let first = opened.frame_pending && opened.spawns > 0;
    if first && fly.placed {
        (fly.placed, opened.frame_pending) = (false, false);
        return;
    }
    let (Some(root), true) = (opened.root, asked || first) else { return };
    // F frames the selection when there is one.
    let target = if asked { selected.0.unwrap_or(root) } else { root };
    let Some((min, max)) = world_bounds(std::iter::once(target).chain(descendants.iter_descendants(target)).filter_map(|entity| bounds.get(entity).ok())) else { return };
    opened.frame_pending = false;
    let Some((mut transform, projection)) = cameras.iter_mut().next() else { return };
    if let (true, Some(view)) = (first, start.0.view.take())
        && let Some((_, pose)) = viewpoints(&points).get(view)
    {
        *transform = *pose;
        return;
    }
    let fov = match projection {
        Projection::Perspective(perspective) => perspective.fov,
        _ => 60f32.to_radians(),
    };
    let (center, radius) = ((min + max) * 0.5, ((max - min).length() * 0.5).max(0.05));
    if first {
        transform.rotation = look(0.6, -0.45);
    }
    transform.translation = center - transform.forward() * radius / (fov * 0.5).sin() * 1.05;
    fly.speed = radius.max(0.2);
}

/// The world box around boxes in their entities' frames; `None` for no boxes.
fn world_bounds<'a>(boxes: impl Iterator<Item = (&'a Aabb, &'a GlobalTransform)>) -> Option<(Vec3, Vec3)> {
    let mut found: Option<(Vec3, Vec3)> = None;
    for (aabb, global) in boxes {
        let (center, half) = (Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
        for corner in 0..8 {
            let sign = Vec3::new([-1.0, 1.0][corner & 1], [-1.0, 1.0][(corner >> 1) & 1], [-1.0, 1.0][(corner >> 2) & 1]);
            let point = global.transform_point(center + half * sign);
            found = Some(found.map_or((point, point), |(min, max)| (min.min(point), max.max(point))));
        }
    }
    found
}
