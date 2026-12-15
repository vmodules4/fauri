//! Repeatable GPU measurements on the headset, with nobody wearing it (see `engine/tools/quest/bench-quest.ps1`).
//!
//! * `benchpose` - the view is held where a player's eyes are (the game's `ViewerSeat`, else
//!   `XrShell::eyes`), whatever way the headset lying on the desk faces.
//! * `freeze=<s>` - the game clock stops after that many seconds: a still frame to measure.
//! * `stages=a+b+...` - one rendering change at a time, 10 s each, logged as
//!   `bench: stage <n> <name>` to read next to the compositor's once-a-second `VrApi` lines:
//!   `default`, `msaa1`, `msaa2`, `nosky`, `noblend`, `notext`, `unlit`, `a2c` (translucent
//!   materials drawn with alpha-to-coverage instead of blending).

use bevy::light::Skybox;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy_mod_xr::{camera::XrCamera, session::XrTrackingRoot};
use fauri_input_core::{SeatAt, ViewerSeat};
use fauri_ui_core::Label3d;

const STAGE_SECONDS: f32 = 10.0;

pub struct BenchPlugin {
    pub pose: bool,
    /// With `pose`: where the view is held (a player's eyes).
    pub eyes: Vec3,
    /// With `pose`: the view turns about the vertical axis, degrees a second (SpaceWarp tests).
    pub spin: f32,
    /// With `pose`: the view starts turned by `.0` degrees and turns by `.1` degrees a frame,
    /// `.2` steps and back to the start (frames at known angles, to measure what SpaceWarp shows
    /// between them).
    pub spin_step: (f32, f32, u32),
    pub freeze: Option<f32>,
    pub stages: Vec<String>,
}

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        if self.pose {
            app.insert_resource(Spin(self.spin, self.spin_step, 0, self.eyes)).add_systems(PostUpdate, hold_view.before(TransformSystems::Propagate));
        }
        if let Some(seconds) = self.freeze {
            app.add_systems(Update, move |real: Res<Time<Real>>, mut time: ResMut<Time<Virtual>>| {
                if real.elapsed_secs() > seconds && !time.is_paused() {
                    info!("bench: game clock frozen");
                    time.pause();
                }
            });
        }
        if !self.stages.is_empty() {
            app.insert_resource(Stages { names: self.stages.clone(), ..default() }).add_systems(
                PostUpdate,
                run_stages.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
        }
    }
}

#[derive(Resource)]
struct Spin(f32, (f32, f32, u32), u32, Vec3);

/// Where a player's eyes are: the seat the game asks for (`ViewerSeat`, looking at its
/// `look_at`), else the tracking origin of a fresh session (see `session.rs`).
fn hold_view(
    mut spin: ResMut<Spin>,
    time: Res<Time<Real>>,
    seat: Option<Res<ViewerSeat>>,
    scale: Option<Res<fauri_input_core::ViewerScale>>,
    mut roots: Query<&mut Transform, With<XrTrackingRoot>>,
    eyes: Query<&Transform, (With<XrCamera>, Without<XrTrackingRoot>)>,
) {
    let Some(eye) = eyes.iter().next() else { return };
    // Cancel the headset's own pose: root * eye == the eye pose at the origin of the stage.
    spin.2 += 1;
    let (yaw, step, steps) = spin.1;
    let yaw = yaw + spin.0 * time.elapsed_secs() + step * (spin.2 % steps.max(1)) as f32;
    let base = match seat.and_then(|seat| seat.0) {
        Some(SeatAt { eye, look_at: Some(point) }) => Transform::from_translation(eye.translation).looking_at(point, Vec3::Y),
        Some(SeatAt { eye, look_at: None }) => eye,
        None => Transform::from_translation(spin.3),
    };
    let target = base.with_rotation(Quat::from_rotation_y(yaw.to_radians()) * base.rotation);
    let head = Transform::from_translation(eye.translation).with_rotation(eye.rotation);
    let scale = Mat4::from_scale(Vec3::splat(scale.map_or(1.0, |scale| scale.0)));
    let root = Transform::from_matrix(target.to_matrix() * scale * head.to_matrix().inverse());
    for mut transform in &mut roots {
        *transform = root;
    }
}

#[derive(Resource, Default)]
struct Stages {
    names: Vec<String>,
    started: Option<f32>,
    current: Option<usize>,
    sky: Option<Skybox>,
    hidden: Vec<Entity>,
    /// Material values changed by a stage, to put back.
    saved: HashMap<AssetId<StandardMaterial>, (bool, AlphaMode)>,
}

#[allow(clippy::too_many_arguments)]
fn run_stages(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut state: ResMut<Stages>,
    cameras: Query<(Entity, Option<&Skybox>), With<Camera3d>>,
    mut meshes: Query<(Entity, &mut Visibility, &MeshMaterial3d<StandardMaterial>, Has<Label3d>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if cameras.is_empty() {
        return;
    }
    let started = *state.started.get_or_insert(time.elapsed_secs());
    let index = ((time.elapsed_secs() - started) / STAGE_SECONDS) as usize;
    let Some(stage) = state.names.get(index).cloned() else { return };
    if state.current != Some(index) {
        state.current = Some(index);
        info!("bench: stage {index} {stage}");
        undo(&mut state, &mut meshes, &mut materials);
        let msaa = match stage.as_str() {
            "msaa1" => Msaa::Off,
            "msaa2" => Msaa::Sample2,
            _ => Msaa::Sample4,
        };
        let sky = state.sky.take();
        for (camera, current_sky) in &cameras {
            let mut camera = commands.entity(camera);
            camera.insert(msaa);
            match (stage.as_str(), current_sky, &sky) {
                ("nosky", Some(current), _) => {
                    state.sky = Some(current.clone());
                    camera.remove::<Skybox>();
                }
                (name, None, Some(sky)) if name != "nosky" => {
                    camera.insert(sky.clone());
                }
                _ => {}
            }
        }
        if state.sky.is_none() {
            state.sky = sky;
        }
    }
    // Every frame: effects keep spawning meshes and materials.
    let ids: Vec<AssetId<StandardMaterial>> = materials.ids().collect();
    for id in ids {
        let Some(material) = materials.get(id) else { continue };
        let blend = matches!(material.alpha_mode, AlphaMode::Blend | AlphaMode::Premultiplied | AlphaMode::Add);
        let change = match stage.as_str() {
            "unlit" => !material.unlit,
            "a2c" => blend,
            _ => false,
        };
        if change && let Some(mut material) = materials.get_mut(id) {
            state.saved.entry(id).or_insert((material.unlit, material.alpha_mode));
            if stage == "unlit" {
                material.unlit = true;
            } else {
                material.alpha_mode = AlphaMode::AlphaToCoverage;
            }
        }
    }
    for (entity, mut visibility, material, label) in &mut meshes {
        let blend = materials.get(&material.0).is_some_and(|material| !matches!(material.alpha_mode, AlphaMode::Opaque));
        let hide = (stage == "noblend" && blend) || (stage == "notext" && label);
        if hide && *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
            state.hidden.push(entity);
        }
    }
}

fn undo(
    state: &mut Stages,
    meshes: &mut Query<(Entity, &mut Visibility, &MeshMaterial3d<StandardMaterial>, Has<Label3d>)>,
    materials: &mut Assets<StandardMaterial>,
) {
    for entity in std::mem::take(&mut state.hidden) {
        if let Ok((_, mut visibility, _, _)) = meshes.get_mut(entity) {
            *visibility = Visibility::Inherited;
        }
    }
    for (id, (unlit, alpha_mode)) in std::mem::take(&mut state.saved) {
        if let Some(mut material) = materials.get_mut(id) {
            material.unlit = unlit;
            material.alpha_mode = alpha_mode;
        }
    }
}
