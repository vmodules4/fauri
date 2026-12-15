//! What the player sees of their own input in XR, drawn with plain shapes and Bevy's standard
//! material:
//!
//! * **Hands**: a sphere on every tracked joint. With controllers the runtime reports a hand
//!   holding them, so the same spheres are shown instead of a controller model.
//! * **Ray**: a thin beam along the ray in use, fading in and out; white while hovering, blue
//!   while selecting. It is short on purpose: the dot marks the target, not the beam.
//! * **Dot**: on the surface the ray meets, only on something interactable; it tightens with
//!   the pinch and turns blue while selecting.
//!
//! An application that wants other hands gives its own plugin to the shell
//! (`fauri_shell_xr::XrShell::visuals`) and tags its draws with [`XrHandVisual`].

use bevy::prelude::*;
use bevy_mod_xr::hands::HAND_JOINT_COUNT;
use fauri_input_xr::XrInputSystems;

mod hands;
mod rays;

/// On every draw of the player's own hands, rays and cursors, for applications that change how
/// the scene is drawn and must leave these alone.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct XrHandVisual;

/// Needs `fauri_input_xr::XrInputPlugin`.
#[derive(Default)]
pub struct XrVisualsPlugin;

impl Plugin for XrVisualsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            PostUpdate,
            (hands::place_hands, rays::place_rays).after(XrInputSystems::Shown).before(TransformSystems::Propagate),
        );
    }
}

const HAND_COLOR: Color = Color::srgb(0.82, 0.84, 0.88);
const HOVER_COLOR: Color = Color::WHITE;
const SELECT_COLOR: Color = Color::srgb(0.1, 0.45, 0.95);

#[derive(Resource)]
struct Visuals {
    joints: [[Entity; HAND_JOINT_COUNT]; 2],
    ray: [Entity; 2],
    dot: [Entity; 2],
    /// One material per hand for the ray and the dot: they change colour together.
    pointer_materials: [Handle<StandardMaterial>; 2],
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let sphere = meshes.add(Sphere::new(1.0).mesh().ico(2).expect("a valid sphere"));
    let beam = meshes.add(rays::beam_mesh());
    let disc = meshes.add(Circle::new(0.5));
    let hand_material = materials.add(StandardMaterial { base_color: HAND_COLOR, unlit: true, ..default() });
    let pointer_materials = [0, 1].map(|_| {
        materials.add(StandardMaterial {
            base_color: HOVER_COLOR,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: true,
            // The dot lies on the surface it marks.
            depth_bias: 100.0,
            ..default()
        })
    });
    let hidden = || (Visibility::Hidden, bevy::camera::visibility::NoFrustumCulling, XrHandVisual);
    let visuals = Visuals {
        joints: [0, 1].map(|_| {
            [(); HAND_JOINT_COUNT]
                .map(|_| commands.spawn((Mesh3d(sphere.clone()), MeshMaterial3d(hand_material.clone()), hidden())).id())
        }),
        ray: [0, 1].map(|i| commands.spawn((Mesh3d(beam.clone()), MeshMaterial3d(pointer_materials[i].clone()), hidden())).id()),
        dot: [0, 1].map(|i| commands.spawn((Mesh3d(disc.clone()), MeshMaterial3d(pointer_materials[i].clone()), hidden())).id()),
        pointer_materials,
    };
    commands.insert_resource(visuals);
}

/// Puts `entity` at `placed`, or hides it.
fn show(entity: Entity, placed: Option<Transform>, transforms: &mut Query<(&mut Transform, &mut Visibility)>) {
    let Ok((mut transform, mut visibility)) = transforms.get_mut(entity) else {
        return;
    };
    if let Some(placed) = placed {
        *transform = placed;
    }
    visibility.set_if_neq(if placed.is_some() { Visibility::Visible } else { Visibility::Hidden });
}
