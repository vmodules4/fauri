//! Renderer benchmark: one GPU-heavy scene, drawn by Bevy's renderer or, built with the
//! `native` feature, by the native Vulkan renderer (`fauri-graphics-native`). Frames run without
//! vsync; after a warm-up the frame times are logged every 2 s and summed up at the end.
//!
//! ```text
//! render-bench [--count 8000] [--layers 24] [--segments 48] [--size 1920x1080] [--msaa 4] [--seconds 20]
//!              [--moving 1.0] [--orbit]     (share of spheres that spin; the camera circles)
//!              [--profile]                  (CPU time per schedule stage)
//!              [--light 0..3] [--f32]        (native only: lighting level, no half precision)
//! ```

mod profile;
mod scene;

use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, WgpuFeatures, WgpuSettings};
use bevy::window::{PresentMode, WindowResolution};

#[derive(Resource, Clone)]
pub struct Args {
    pub count: usize,
    pub layers: usize,
    /// Sphere detail: segments around (rings are half of it).
    pub segments: u32,
    /// Share of the spheres that spin (the rest stand still).
    pub moving: f32,
    /// The camera circles the scene.
    orbit: bool,
    size: (u32, u32),
    msaa: u32,
    seconds: f32,
    light: u32,
    f32: bool,
    profile: bool,
}

fn args() -> Args {
    let mut args = Args { count: 8000, layers: 24, segments: 48, moving: 1.0, orbit: false, size: (1920, 1080), msaa: 4, seconds: 20.0, light: 3, f32: false, profile: false };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().unwrap_or_default();
        match flag.as_str() {
            "--count" => args.count = value().parse().expect("--count"),
            "--layers" => args.layers = value().parse().expect("--layers"),
            "--moving" => args.moving = value().parse().expect("--moving"),
            "--orbit" => args.orbit = true,
            "--segments" => args.segments = value().parse().expect("--segments"),
            "--msaa" => args.msaa = value().parse().expect("--msaa"),
            "--seconds" => args.seconds = value().parse().expect("--seconds"),
            "--light" => args.light = value().parse().expect("--light"),
            "--f32" => args.f32 = true,
            "--profile" => args.profile = true,
            "--size" => {
                let size = value();
                let (w, h) = size.split_once('x').expect("--size WxH");
                args.size = (w.parse().expect("width"), h.parse().expect("height"));
            }
            other => panic!("unknown argument {other}"),
        }
    }
    args
}

const RENDERER: &str = if cfg!(feature = "native") { "native" } else { "bevy" };
/// Bevy's exposure factor is 1 at this `ev100`: lights in the same units as the native renderer.
const UNIT_EV100: f32 = -0.263_034_4;

fn main() -> AppExit {
    let args = args();
    let features = WgpuFeatures::MULTIVIEW | WgpuFeatures::SHADER_F16;
    let window = Window {
        title: format!("render-bench ({RENDERER})"),
        resolution: WindowResolution::new(args.size.0, args.size.1),
        present_mode: PresentMode::AutoNoVsync,
        ..default()
    };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() }).set(RenderPlugin {
        render_creation: WgpuSettings { backends: Some(Backends::VULKAN), features, ..default() }.into(),
        ..default()
    }));
    #[cfg(feature = "native")]
    app.add_plugins(fauri_graphics_native::NativeWindowPlugin {
        settings: fauri_graphics_native::NativeRenderSettings { samples: args.msaa, lighting: args.light, half_precision: !args.f32, near: 0.1, log_cpu_time: true, ..default() },
    });
    if args.profile {
        profile::plugin(&mut app);
    }
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(args)
        .init_resource::<Measure>()
        .add_systems(Startup, (scene::spawn, spawn_camera).chain())
        .add_systems(Update, (scene::spin, scene::orbit, measure))
        .run()
}

fn spawn_camera(mut commands: Commands, args: Res<Args>, distance: Res<scene::CameraDistance>) {
    let msaa = match args.msaa {
        1 => Msaa::Off,
        2 => Msaa::Sample2,
        8 => Msaa::Sample8,
        _ => Msaa::Sample4,
    };
    let mut camera = commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: 60f32.to_radians(), near: 0.1, ..default() }),
        Transform::from_xyz(0.0, 0.0, distance.0).looking_at(Vec3::new(0.0, 0.0, -1.0), Vec3::Y),
        Tonemapping::None,
        Exposure { ev100: UNIT_EV100 },
        bevy::light::cluster::ClusterConfig::Single,
        msaa,
    ));
    // Native: Bevy's camera only acquires and presents the window image; it sees no entity.
    #[cfg(feature = "native")]
    camera.insert((fauri_graphics_native::NativeView, Msaa::Off, bevy::camera::visibility::RenderLayers::layer(31)));
    let _ = &mut camera;
}

#[derive(Resource, Default)]
struct Measure {
    since_start: f32,
    frames: Vec<f32>,
    window: Vec<f32>,
    next_report: f32,
}

/// Seconds of warm-up (pipelines, uploads) before measuring.
const WARM_UP: f32 = 3.0;

fn measure(time: Res<Time<Real>>, args: Res<Args>, mut m: ResMut<Measure>, mut exit: MessageWriter<AppExit>) {
    let dt = time.delta_secs();
    m.since_start += dt;
    if m.since_start < WARM_UP {
        m.next_report = WARM_UP + 2.0;
        return;
    }
    m.frames.push(dt * 1000.0);
    m.window.push(dt * 1000.0);
    if m.since_start >= m.next_report {
        let mean = m.window.iter().sum::<f32>() / m.window.len() as f32;
        info!("bench {RENDERER}: {:.0} fps, {mean:.3} ms", 1000.0 / mean);
        m.window.clear();
        m.next_report += 2.0;
    }
    if m.since_start >= WARM_UP + args.seconds {
        let mut sorted = m.frames.clone();
        sorted.sort_by(f32::total_cmp);
        let mean = sorted.iter().sum::<f32>() / sorted.len() as f32;
        let at = |q: f32| sorted[((sorted.len() - 1) as f32 * q) as usize];
        info!(
            "bench {RENDERER} result: count {} layers {} {}x{} msaa {}: {} frames, mean {mean:.3} ms ({:.0} fps), median {:.3}, p99 {:.3}",
            args.count,
            args.layers,
            args.size.0,
            args.size.1,
            args.msaa,
            sorted.len(),
            1000.0 / mean,
            at(0.5),
            at(0.99)
        );
        exit.write(AppExit::Success);
    }
}
