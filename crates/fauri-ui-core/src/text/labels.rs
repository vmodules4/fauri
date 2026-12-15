//! Keeps the meshes of [`Label3d`] entities in sync with their text.

use bevy::prelude::*;

use super::{Label3d, TextMesher};

pub(crate) fn rebuild_labels(
    mut commands: Commands,
    mut mesher: ResMut<TextMesher>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut labels: Query<(Entity, &Label3d, &mut Transform, Option<&Mesh3d>, Option<&LabelOutline>), Changed<Label3d>>,
    mut retired: Local<Vec<(Handle<Mesh>, u8)>>,
) {
    // A replaced mesh is kept alive for a few frames: freeing a mesh in the very frame the
    // renderer is still uploading it trips the GPU mesh allocator.
    retired.retain_mut(|(_, frames)| {
        *frames = frames.saturating_sub(1);
        *frames > 0
    });
    for (entity, label, mut transform, old, old_outline) in &mut labels {
        if let Some(old) = old {
            retired.push((old.0.clone(), 4));
        }
        if let Some(LabelOutline(child)) = old_outline {
            commands.entity(*child).try_despawn();
            commands.entity(entity).remove::<LabelOutline>();
        }
        // Nothing to draw (empty or whitespace-only text): show no mesh at all rather than
        // an empty one, which the GPU mesh allocator rejects.
        let built = mesher.build(&label.text, label.align);
        if built.count_vertices() == 0 {
            commands.entity(entity).remove::<Mesh3d>();
            continue;
        }
        let mesh = meshes.add(built);
        let material = mesher.material(label.color, label.unlit, false, &mut materials);
        transform.scale = Vec3::new(label.size, label.size, 1.0);
        commands.entity(entity).insert((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            bevy::light::NotShadowCaster,
        ));

        if let Some((color, width)) = label.outline {
            let stroke = mesher.build_outline(&label.text, label.align, width);
            if stroke.count_vertices() > 0 {
                let material = mesher.material(color, label.unlit, true, &mut materials);
                // Just behind the glyphs (the label's own scale applies to X / Y only).
                let child = commands
                    .spawn((
                        Mesh3d(meshes.add(stroke)),
                        MeshMaterial3d(material),
                        Transform::from_xyz(0.0, 0.0, -0.0006),
                        bevy::light::NotShadowCaster,
                        ChildOf(entity),
                    ))
                    .id();
                commands.entity(entity).insert(LabelOutline(child));
            }
        }
    }
}

/// The child entity carrying a label's outline mesh.
#[derive(Component)]
pub(crate) struct LabelOutline(Entity);
