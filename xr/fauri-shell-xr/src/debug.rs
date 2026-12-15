//! The systems the debug flags switch on (bring-up, measurements, deliberate crashes).

use bevy::prelude::*;

use crate::{Flags, bench};

/// The systems the flags switch on.
/// `eyes`: where the player's eyes are (the `benchpose` view).
pub(crate) fn add(app: &mut App, flags: &Flags, eyes: Vec3) {
    if flags.has("gizmo") {
        app.add_plugins(bevy_mod_xr::hand_debug_gizmos::HandGizmosPlugin);
    }
    if flags.has("nogame") {
        app.add_systems(Startup, debug_scene);
    }
    if flags.has("msaa1") {
        // Every camera has `Msaa` (a required component): overwrite it.
        app.add_systems(Update, |mut cameras: Query<&mut Msaa, With<Camera3d>>| {
            for mut msaa in &mut cameras {
                if *msaa != Msaa::Off {
                    *msaa = Msaa::Off;
                }
            }
        });
    }
    // Bevy's renderer: GPU-driven indirect drawing stalls the Quest 3 Adreno driver (100 ms
    // frames, then a lost device) as soon as the game's opaque meshes are on screen.
    if (cfg!(target_os = "android") && !flags.has("indirect")) || flags.has("noindirect") {
        app.add_systems(Update, |mut commands: Commands, cameras: Query<Entity, (With<Camera3d>, Without<bevy::render::view::NoIndirectDrawing>)>| {
            for camera in &cameras {
                commands.entity(camera).insert(bevy::render::view::NoIndirectDrawing);
            }
        });
    }
    // hide_blend / hide_opaque / hide_tex / hide_notex / hide_text / hide_all: drop one class of geometry.
    let hide = flags.all("hide_");
    if !hide.is_empty() {
        app.add_systems(PostUpdate, hide_meshes(hide).before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    }
    if flags.has("diag") {
        app.add_systems(Last, diagnostics);
    }
    // cputime: the main world's work per frame (after OpenXR's frame wait, up to rendering).
    if flags.has("cputime") {
        app.init_resource::<MainTime>()
            .add_systems(First, |mut time: ResMut<MainTime>| time.started = Some(std::time::Instant::now()))
            .add_systems(Last, main_time);
        crate::profile::add(app);
        // The render world's `Render` schedule, from its first set to its last.
        use bevy::render::{Render, RenderApp, RenderSystems};
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<MainTime>()
                .add_systems(Render, (|mut time: ResMut<MainTime>| time.started = Some(std::time::Instant::now())).in_set(RenderSystems::ExtractCommands))
                .add_systems(Render, render_time.in_set(RenderSystems::Cleanup));
        }
    }
    let stages: Vec<String> = flags.value::<String>("stages").map(|list| list.split('+').map(str::to_owned).collect()).unwrap_or_default();
    let freeze = flags.value("freeze");
    if flags.has("benchpose") || freeze.is_some() || !stages.is_empty() {
        app.add_plugins(bench::BenchPlugin { pose: flags.has("benchpose"), eyes, spin: flags.value("spin").unwrap_or(0.0), spin_step: (flags.value("yaw").unwrap_or(0.0), flags.value("spinstep").unwrap_or(0.0), flags.value("spinsteps").unwrap_or(1)), freeze, stages });
    }
    // panic=<seconds>: a crash on purpose (to check `crash.rs`).
    if let Some(seconds) = flags.value::<f32>("panic") {
        app.add_systems(Update, move |time: Res<Time>| assert!(time.elapsed_secs() < seconds, "panic flag: {seconds} s passed"));
    }
    // quit=<seconds>: what quitting from the application does, without anyone in the headset.
    if let Some(seconds) = flags.value::<f32>("quit") {
        app.add_systems(Update, move |time: Res<Time>, mut exit: MessageWriter<AppExit>| {
            if time.elapsed_secs() > seconds {
                exit.write(AppExit::Success);
            }
        });
    }
}

fn hide_meshes(
    hide: Vec<String>,
) -> impl FnMut(Query<(&mut Visibility, &MeshMaterial3d<StandardMaterial>, Has<fauri_ui_core::Label3d>)>, Res<Assets<StandardMaterial>>) {
    move |mut meshes, materials| {
        for (mut visibility, material, label) in &mut meshes {
            let Some(material) = materials.get(&material.0) else { continue };
            let blend = !matches!(material.alpha_mode, AlphaMode::Opaque);
            let textured = material.base_color_texture.is_some();
            let matches = |class: &str| match class {
                "blend" => blend,
                "opaque" => !blend,
                "tex" => textured,
                "notex" => !textured,
                "text" => label,
                "all" => true,
                _ => false,
            };
            if hide.iter().any(|class| matches(class)) && *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
}

#[derive(Resource, Default)]
struct MainTime {
    started: Option<std::time::Instant>,
    total: std::time::Duration,
    frames: u32,
}

/// `cputime`: average main-world time per frame, every 5 seconds.
fn main_time(mut time: ResMut<MainTime>) {
    let Some(started) = time.started.take() else { return };
    time.total += started.elapsed();
    time.frames += 1;
    if time.frames == 360 {
        info!("cputime: main world {:.2} ms per frame", time.total.as_secs_f64() * 1000.0 / 360.0);
        *time = MainTime::default();
    }
}

/// `cputime`: the render world's `Render` schedule (includes OpenXR's swapchain image wait).
fn render_time(mut time: ResMut<MainTime>) {
    let Some(started) = time.started.take() else { return };
    time.total += started.elapsed();
    time.frames += 1;
    if time.frames == 360 {
        info!("cputime: render schedule {:.2} ms per frame", time.total.as_secs_f64() * 1000.0 / 360.0);
        *time = MainTime::default();
    }
}

/// `diag`: once a second, what the headset is actually doing - frames, head pose, tracked
/// pointers and what they hover, and any non-finite transform (those can stall a tiled GPU).
fn diagnostics(
    time: Res<Time>,
    mut state: Local<(f32, u32)>,
    cameras: Query<&GlobalTransform, With<bevy_mod_xr::camera::XrCamera>>,
    pointers: Query<(&fauri_input_core::Pointer, &fauri_input_core::PointerState)>,
    transforms: Query<(Entity, &GlobalTransform, Option<&Name>)>,
) {
    state.0 += time.delta_secs();
    state.1 += 1;
    if state.0 < 1.0 {
        return;
    }
    let head = cameras.iter().next().map(|camera| camera.translation());
    let active: Vec<String> = pointers
        .iter()
        .filter(|(pointer, _)| pointer.ray.is_some())
        .map(|(pointer, state)| {
            format!("{:?}{}{}", pointer.device, if pointer.pressed { "+down" } else { "" }, if state.hover.is_some() { "+hover" } else { "" })
        })
        .collect();
    let broken: Vec<String> = transforms
        .iter()
        .filter(|(_, transform, _)| !transform.to_matrix().is_finite())
        .take(5)
        .map(|(entity, _, name)| format!("{entity}:{name:?}"))
        .collect();
    info!("diag frames={} head={head:?} pointers={active:?} entities={} non_finite={broken:?}", state.1, transforms.iter().count());
    *state = (0.0, 0);
}

/// `nogame`: one lit cube instead of the game, to tell engine problems from game problems.
fn debug_scene(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::from_length(0.2))),
        MeshMaterial3d(materials.add(Color::srgb(0.9, 0.3, 0.2))),
        Transform::from_xyz(0.0, 1.2, -0.7),
    ));
    commands.spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
}
