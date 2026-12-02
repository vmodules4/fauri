//! Translucent pictures stacked on a panel draw in the order of their layers, whatever the
//! view. Both renderers sort translucent draws by depth (Bevy: the view depth of the mesh's
//! centre; the native renderer: of its bounding sphere's centre). On a panel the layers are a
//! few millimetres apart while the pictures' centres are spread over the panel: as soon as
//! the panel is not square to the view - a headset's head is never still - a picture's centre
//! can be nearer than the one in front of it, the order flips from frame to frame and the
//! pictures flicker in and out like z-fighting. [`LayeredPanel`] gives every translucent
//! picture under it a `StandardMaterial::depth_bias` (which both renderers add to the sort
//! depth, not to the depth test of a translucent draw) of its layer times
//! [`LayeredPanel::bias_per_unit`]: with one layer unit worth more than the panel is wide,
//! the layers decide the order.
//!
//! A material shared by pictures on different layers takes the frontmost one's bias; opaque
//! materials (text, which writes depth) are left alone.

use bevy::{platform::collections::HashMap, prelude::*};

/// On a panel root: its translucent descendants draw in the order of their depth along the
/// root's +Z (in the root's units), `bias_per_unit` world units of sort depth per unit.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LayeredPanel {
    pub bias_per_unit: f32,
}

/// The sort bias of a picture `layer` units in front of its panel.
pub fn layer_bias(layer: f32, bias_per_unit: f32) -> f32 {
    // Rounded to a 1/64 of a unit: transform propagation must not dither the bias (and so
    // re-upload the material) every frame.
    (layer * 64.0).round() / 64.0 * bias_per_unit
}

fn translucent(mode: AlphaMode) -> bool {
    matches!(mode, AlphaMode::Blend | AlphaMode::Premultiplied | AlphaMode::Add | AlphaMode::Multiply)
}

pub(crate) fn order_layers(
    panels: Query<(Entity, &LayeredPanel, &GlobalTransform)>,
    children: Query<&Children>,
    pictures: Query<(&MeshMaterial3d<StandardMaterial>, &GlobalTransform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut wanted: HashMap<AssetId<StandardMaterial>, f32> = HashMap::default();
    for (root, panel, root_transform) in &panels {
        let local = root_transform.affine().inverse();
        for entity in children.iter_descendants(root) {
            let Ok((material, transform)) = pictures.get(entity) else { continue };
            let bias = layer_bias(local.transform_point3(transform.translation()).z, panel.bias_per_unit);
            let entry = wanted.entry(material.id()).or_insert(bias);
            *entry = entry.max(bias);
        }
    }
    for (id, bias) in wanted {
        let stale = materials.get(id).is_some_and(|material| translucent(material.alpha_mode) && material.depth_bias != bias);
        if stale && let Some(mut material) = materials.get_mut(id) {
            material.depth_bias = bias;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_order_pictures_whatever_the_tilt() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin)).init_asset::<StandardMaterial>();
        app.add_systems(PostUpdate, order_layers.after(TransformSystems::Propagate));
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let blend = |materials: &mut Assets<StandardMaterial>| materials.add(StandardMaterial { alpha_mode: AlphaMode::Blend, ..default() });
        let (back, front, text) = (blend(&mut materials), blend(&mut materials), materials.add(StandardMaterial::default()));
        // A panel 1000 units wide, turned 60 degrees: its far corner is nearer than its middle.
        let root = app.world_mut().spawn((LayeredPanel { bias_per_unit: 2.0 }, Transform::from_rotation(Quat::from_rotation_y(1.0)).with_scale(Vec3::splat(0.001)))).id();
        let spawn = |app: &mut App, material: &Handle<StandardMaterial>, at: Vec3| {
            app.world_mut().spawn((MeshMaterial3d(material.clone()), Transform::from_translation(at), ChildOf(root)));
        };
        spawn(&mut app, &back, Vec3::new(-400.0, 0.0, 0.0));
        spawn(&mut app, &front, Vec3::new(300.0, 0.0, 2.0));
        spawn(&mut app, &text, Vec3::new(300.0, 0.0, 3.0));
        app.update();
        let materials = app.world().resource::<Assets<StandardMaterial>>();
        let bias = |handle: &Handle<StandardMaterial>| materials.get(handle).unwrap().depth_bias;
        assert_eq!([bias(&back), bias(&front), bias(&text)], [0.0, 4.0, 0.0], "opaque text is left alone");
        assert_eq!(layer_bias(1.0 + 1e-4, 2.0), 2.0);
    }
}
