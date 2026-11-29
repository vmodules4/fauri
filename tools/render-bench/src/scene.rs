//! The scene: lit, textured spheres filling the view (vertices, draws, per-pixel lighting) and
//! translucent full-screen planes in front of them (fill rate, blending).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::Args;

#[derive(Component)]
pub struct Spin(f32);

/// A 256x256 checker.
fn checker() -> Image {
    let size = 256u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let on = ((x / 32) + (y / 32)) % 2 == 0;
            data.extend(if on { [235, 235, 235, 255] } else { [70, 90, 140, 255] });
        }
    }
    Image::new(Extent3d { width: size, height: size, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

pub fn spawn(mut commands: Commands, args: Res<Args>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let texture = images.add(checker());
    let sphere = meshes.add(Sphere::new(0.45).mesh().uv(args.segments, args.segments / 2));
    let palette: Vec<Handle<StandardMaterial>> = (0..16)
        .map(|i| {
            let hue = i as f32 * 22.5;
            materials.add(StandardMaterial {
                base_color: Color::hsl(hue, 0.6, 0.6),
                base_color_texture: (i % 2 == 0).then(|| texture.clone()),
                perceptual_roughness: 0.3 + (i % 4) as f32 * 0.15,
                metallic: if i % 3 == 0 { 0.8 } else { 0.0 },
                ..default()
            })
        })
        .collect();
    // A box of spheres in front of the camera, `count` in all.
    let side = (args.count as f32).cbrt().ceil() as i32;
    let mut placed = 0;
    'grid: for z in 0..side {
        for y in 0..side {
            for x in 0..side {
                if placed == args.count {
                    break 'grid;
                }
                let at = Vec3::new(x as f32 - (side - 1) as f32 * 0.5, y as f32 - (side - 1) as f32 * 0.5, -(z as f32) * 1.2) * Vec3::new(1.1, 1.1, 1.0);
                let mut sphere = commands.spawn((Mesh3d(sphere.clone()), MeshMaterial3d(palette[placed % palette.len()].clone()), Transform::from_translation(at)));
                // Spread evenly: every n-th sphere spins.
                if ((placed + 1) as f32 * args.moving).floor() > (placed as f32 * args.moving).floor() {
                    sphere.insert(Spin(0.3 + (placed % 7) as f32 * 0.1));
                }
                placed += 1;
            }
        }
    }
    // Translucent planes covering the view, nearest last.
    let plane = meshes.add(Rectangle::new(1.0, 1.0));
    let distance = side as f32 * 0.8 + 2.0;
    for layer in 0..args.layers {
        let material = materials.add(StandardMaterial {
            base_color: Color::hsla(layer as f32 * 37.0, 0.5, 0.6, 0.06),
            base_color_texture: Some(texture.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: layer % 2 == 1,
            ..default()
        });
        let z = distance - 1.0 - layer as f32 * 0.05;
        let width = (distance - z + 1.0) * 2.0;
        commands.spawn((
            Mesh3d(plane.clone()),
            MeshMaterial3d(material),
            Transform::from_xyz(0.0, 0.0, z).with_scale(Vec3::new(width * 1.8, width, 1.0)),
        ));
    }
    commands.spawn((DirectionalLight { illuminance: 3.0, ..default() }, Transform::from_xyz(2.0, 4.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((DirectionalLight { illuminance: 1.0, ..default() }, Transform::from_xyz(-3.0, 1.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 0.25, ..default() });
    commands.insert_resource(CameraDistance(distance));
    commands.insert_resource(BoxDepth(side as f32 * 1.2));
}

#[derive(Resource)]
pub struct CameraDistance(pub f32);

/// How deep the box of spheres goes (from z = 0 away from the camera).
#[derive(Resource)]
pub struct BoxDepth(pub f32);

/// `--orbit`: the camera circles the box of spheres, 20 degrees a second, outside it.
pub fn orbit(args: Res<crate::Args>, time: Res<Time>, distance: Res<CameraDistance>, depth: Res<BoxDepth>, mut cameras: Query<&mut Transform, With<Camera3d>>) {
    if !args.orbit {
        return;
    }
    let center = Vec3::new(0.0, 0.0, -depth.0 * 0.5);
    let radius = distance.0 + depth.0 * 0.5;
    let angle = time.elapsed_secs() * 20f32.to_radians();
    for mut transform in &mut cameras {
        *transform = Transform::from_translation(center + Vec3::new(angle.sin(), 0.0, angle.cos()) * radius).looking_at(center, Vec3::Y);
    }
}

pub fn spin(time: Res<Time>, mut spinning: Query<(&mut Transform, &Spin)>) {
    for (mut transform, spin) in &mut spinning {
        transform.rotate_y(spin.0 * time.delta_secs());
    }
}
