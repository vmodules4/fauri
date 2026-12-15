//! Ribbon trails behind flying things.

use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology};

use crate::{def::RibbonDef, flight::Flight, params::FxParams};

/// A ribbon trail behind a moving entity - the counterpart of Unity's TrailRenderer.
#[derive(Component)]
pub struct Ribbon {
    head: Option<Entity>,
    /// Sampled head positions with their timestamps, oldest first.
    points: Vec<(Vec3, f32)>,
    mesh: Handle<Mesh>,
    width: f32,
    /// How long a point of the trail lives (`TrailRenderer.time`).
    life: f32,
    /// Shifts the colour gradient so stacked trails do not coincide.
    shift: f32,
}

fn ribbon_mesh(positions: Vec<[f32; 3]>, colors: Vec<[f32; 4]>, uvs: Vec<[f32; 2]>, indices: Vec<u32>) -> Mesh {
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

pub(crate) fn ribbon(commands: &mut Commands, params: &mut FxParams, root: Entity, head: Entity, at: Vec3, def: &RibbonDef) {
    let Some(material) = params.material(&def.texture, [1.0, 1.0, 1.0, 1.0], true) else {
        return;
    };
    // Starts as a zero-area quad; `ribbons` rebuilds it every frame.
    let p = at.to_array();
    let mesh = params.meshes.add(ribbon_mesh(vec![p; 4], vec![[0.0; 4]; 4], vec![[0.0, 0.0]; 4], vec![0, 1, 2, 2, 1, 3]));
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        Transform::default(),
        Ribbon { head: Some(head), points: Vec::new(), mesh, width: def.width, life: def.life, shift: def.shift },
        bevy::light::NotShadowCaster,
        // The mesh is rebuilt in place; its bounds are not worth tracking.
        bevy::camera::visibility::NoFrustumCulling,
        ChildOf(root),
    ));
}

/// Colour along a ribbon, 0 = at the head, 1 = at the tail end: a rainbow fading in, then out.
fn trail_color(u: f32) -> [f32; 4] {
    const RGB: [(f32, [f32; 3]); 7] = [
        (0.0, [0.0, 0.865, 1.0]),
        (0.144, [0.159, 1.0, 0.0]),
        (0.3, [1.0, 0.907, 0.0]),
        (0.432, [1.0, 0.0, 0.25]),
        (0.559, [0.594, 0.343, 1.0]),
        (0.647, [0.217, 0.964, 1.0]),
        (1.0, [1.0, 1.0, 1.0]),
    ];
    let mut rgb = RGB[RGB.len() - 1].1;
    for pair in RGB.windows(2) {
        if u <= pair[1].0 {
            let t = (u - pair[0].0) / (pair[1].0 - pair[0].0);
            rgb = [0, 1, 2].map(|channel| pair[0].1[channel] + (pair[1].1[channel] - pair[0].1[channel]) * t);
            break;
        }
    }
    // Alpha keys: 0 -> 1 at 0.135, 1 until 0.588, 0 at the end.
    let alpha = if u < 0.135 { u / 0.135 } else if u < 0.588 { 1.0 } else { 1.0 - (u - 0.588) / 0.412 };
    [rgb[0], rgb[1], rgb[2], alpha.clamp(0.0, 1.0)]
}

pub(crate) fn ribbons(
    mut commands: Commands,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    heads: Query<&Transform, With<Flight>>,
    mut query: Query<(Entity, &mut Ribbon)>,
) {
    let now = time.elapsed_secs();
    for (entity, mut ribbon) in &mut query {
        match ribbon.head.map(|head| heads.get(head)) {
            Some(Ok(transform)) => ribbon.points.push((transform.translation, now)),
            Some(Err(_)) => ribbon.head = None,
            None => {}
        }
        let life = ribbon.life;
        ribbon.points.retain(|(_, born)| now - born < life);
        if ribbon.points.len() < 2 {
            if ribbon.head.is_none() {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        let count = ribbon.points.len();
        let (mut positions, mut colors, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, (point, born)) in ribbon.points.iter().enumerate() {
            let previous = ribbon.points[i.saturating_sub(1)].0;
            let next = ribbon.points[(i + 1).min(count - 1)].0;
            let along = (next - previous).truncate().normalize_or_zero();
            // Width curve: full at the head, zero at the tail.
            let u = ((now - born) / life).clamp(0.0, 1.0);
            let side = Vec3::new(-along.y, along.x, 0.0) * ribbon.width * 0.5 * (1.0 - u);
            let color = trail_color((u + ribbon.shift * (1.0 - u)).fract());
            let color = [color[0], color[1], color[2], color[3] * 0.75];
            for (offset, v) in [(side, 0.0), (-side, 1.0)] {
                positions.push((*point + offset).to_array());
                colors.push(color);
                uvs.push([0.5, v]);
            }
            if i + 1 < count {
                let base = (i * 2) as u32;
                indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
            }
        }
        if let Some(mut mesh) = meshes.get_mut(&ribbon.mesh) {
            *mesh = ribbon_mesh(positions, colors, uvs, indices);
        }
    }
}
