use crate::*;

fn counts(mesh: &Mesh) -> (usize, usize, usize) {
    let edges = mesh_edges(mesh, EdgeSettings::default().crease_cos).unwrap();
    let creases = edges.iter().filter(|edge| edge.crease).count();
    let boundaries = edges.iter().filter(|edge| edge.n2.is_none()).count();
    (edges.len(), creases, boundaries)
}

/// 24 split vertices weld to 8; the 6 face diagonals are coplanar and dropped; the 12 edges
/// are creases.
#[test]
fn a_cube_has_twelve_creases() {
    let cube = Cuboid::new(1.0, 2.0, 3.0).mesh().build();
    assert_eq!(counts(&cube), (12, 12, 0));
    let edges = mesh_edges(&cube, EdgeSettings::default().crease_cos).unwrap();
    for edge in &edges {
        // Each face's interior is on the side of n1 x (b - a): toward the face's centre.
        let inward = edge.n1.cross(edge.b - edge.a);
        let face_centre = edge.n1 * Vec3::new(0.5, 1.0, 1.5).dot(edge.n1.abs());
        assert!(inward.dot(face_centre - (edge.a + edge.b) * 0.5) > 0.0, "{edge:?}");
        assert!(edge.n1.dot(edge.n2.unwrap()).abs() < 1e-5);
    }
}

/// A smooth 16-sided cylinder: its sides have no creases (shading normals are shared), but its
/// 16 side edges stay for silhouettes; the two rings meet the caps at creases. Without caps
/// the rings are boundaries.
#[test]
fn a_cylinder_creases_at_the_caps_only() {
    let closed = Cylinder::new(0.5, 1.0).mesh().resolution(16).build();
    assert_eq!(counts(&closed), (48, 32, 0));
    let open = Cylinder::new(0.5, 1.0).mesh().resolution(16).without_caps().build();
    assert_eq!(counts(&open), (48, 0, 32));
}

#[test]
fn a_flat_plane_is_its_border() {
    let plane = Plane3d::default().mesh().size(2.0, 2.0).subdivisions(3).build();
    assert_eq!(counts(&plane), (16, 0, 16));
}

/// Coincident vertices weld whatever their order; distinct ones do not.
#[test]
fn welding_is_by_position() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::ZERO, Vec3::new(1.0, 0.0, 1e-9), Vec3::Y];
    let (ids, welded) = weld(&points);
    assert_eq!(ids, [0, 1, 0, 1, 2]);
    assert_eq!(welded.len(), 3);
}

/// A threshold of 0.25 on the Roberts cross of normals: about 20.4 degrees.
#[test]
fn the_crease_angle_follows_the_normal_threshold() {
    let angle = EdgeSettings::from_normal_threshold(0.25).crease_cos.acos().to_degrees();
    assert!((angle - 20.36).abs() < 0.01, "{angle}");
    // The detector's score at that angle is the threshold.
    let score = 2f32.sqrt() * (angle.to_radians() * 0.5).sin();
    assert!((score - 0.25).abs() < 1e-5);
}

#[test]
fn normals_survive_packing() {
    let mut worst: f32 = 1.0;
    for i in 0..500 {
        let t = i as f32 * 0.37;
        let n = Vec3::new(t.sin() * (t * 0.7).cos(), (t * 1.3).cos(), t.cos() * (t * 0.2).sin() - 0.3).normalize();
        let packed = pack_normal(n);
        assert!(packed < 1 << 22);
        worst = worst.min(unpack_normal(packed).dot(n));
    }
    for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
        worst = worst.min(unpack_normal(pack_normal(n)).dot(n));
    }
    assert!(worst > 0.9999, "worst {worst}");
}

/// The edge mesh: four vertices and two triangles per edge, flags in the UVs (exact
/// integers below 2^24).
#[test]
fn the_edge_mesh_packs_flags() {
    use bevy::mesh::VertexAttributeValues;
    let mesh = build_edge_mesh(&Cylinder::new(0.5, 1.0).mesh().resolution(16).without_caps().build(), 0.9375).unwrap();
    assert_eq!(mesh.count_vertices(), 48 * 4);
    assert_eq!(mesh.indices().unwrap().len(), 48 * 6);
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!() };
    let boundaries = uvs.iter().filter(|uv| (uv[1] as u32) & (1 << 22) != 0).count();
    assert_eq!(boundaries, 32 * 4);
    assert!(uvs.iter().all(|uv| uv[0] < 16_777_216.0 && uv[0].fract() == 0.0 && uv[1].fract() == 0.0));
    let sides = uvs.iter().filter(|uv| (uv[0] as u32) & (1 << 22) != 0).count();
    let ends_a = uvs.iter().filter(|uv| (uv[0] as u32) & (1 << 23) != 0).count();
    assert_eq!((sides, ends_a), (96, 96));
}

/// The mask against the formula written out by hand: radius 0.6, power 5, remap 1 -> 0,
/// cutoff 0.5 keeps a disc of 0.6 * 0.5^(1/5) = 0.5223 m.
#[test]
fn the_mask_follows_its_formula() {
    let mask = DiscMask { enabled: true, center: Vec2::new(2.0, -1.0), radius: 0.6, power: 5.0, remap_min: 1.0, remap_max: 0.0, cutoff: 0.5, ..default() };
    let at = |d: f32| mask.value(Vec2::new(2.0 + d, -1.0));
    let hand = |d: f32| {
        let p = (d / 0.6f32).powf(5.0);
        let t = ((p - 1.0) / (0.0 - 1.0)).clamp(0.0, 1.0);
        if p <= 1.0 { t * t * (3.0 - 2.0 * t) } else { 0.0 }
    };
    for d in [0.0, 0.1, 0.3, 0.45, 0.52, 0.53, 0.59, 0.6, 0.61, 2.0] {
        assert!((at(d) - hand(d)).abs() < 1e-6, "{d}");
    }
    assert!((at(0.3) - 0.997_16).abs() < 1e-4);
    assert!(mask.draws(Vec2::new(2.0, -0.4777)) && !mask.draws(Vec2::new(2.0, -0.4767)));
    assert!(!DiscMask { radius: 0.0, ..mask }.draws(Vec2::new(2.0, -1.0)), "radius 0 draws nothing");
    assert!(DiscMask::default().draws(Vec2::splat(100.0)), "disabled draws everything");
}

/// Two discs: a point is drawn when either draws it, each with its own centre and radius and
/// the shared shape; a second radius of 0 is no second disc.
#[test]
fn two_discs_draw_their_union() {
    let one = DiscMask { enabled: true, center: Vec2::new(0.0, 0.0), radius: 0.3, power: 5.0, remap_min: 1.0, remap_max: 0.0, cutoff: 0.5, ..default() };
    let two = DiscMask { second_center: Vec2::new(1.0, 0.0), second_radius: 0.2, ..one };
    let edge = |radius: f32| radius * 0.5f32.powf(0.2);
    for mask in [one, two] {
        assert!(mask.draws(Vec2::new(edge(0.3) - 1e-3, 0.0)) && !mask.draws(Vec2::new(-edge(0.3) - 1e-3, 0.0)));
    }
    assert!(!one.draws(Vec2::new(1.0, 0.0)), "no second disc");
    assert!(two.draws(Vec2::new(1.0, edge(0.2) - 1e-3)) && !two.draws(Vec2::new(1.0, edge(0.2) + 1e-3)));
    assert!(!two.draws(Vec2::new(0.5, 0.0)), "nothing between them");
    assert_eq!(two.value(Vec2::new(1.05, 0.0)), DiscMask { center: Vec2::new(1.0, 0.0), radius: 0.2, ..one }.value(Vec2::new(1.05, 0.0)));
    let closed = DiscMask { radius: 0.0, ..two };
    assert!(!closed.draws(Vec2::ZERO) && closed.draws(Vec2::new(1.0, 0.0)), "the second alone");
}

/// Balls fade with the 3D distance from their centres: full within `inner`, nothing beyond the
/// radius, the larger of the two; heights count.
#[test]
fn balls_fade_with_the_distance_in_3d() {
    let sphere = crate::Sphere { height: 1.0, second_height: 2.0, inner: 0.25 };
    let mask = DiscMask { enabled: true, center: Vec2::new(0.0, 0.0), radius: 0.4, second_center: Vec2::new(3.0, 0.0), second_radius: 0.2, sphere: Some(sphere), ..default() };
    assert_eq!(mask.fade(Vec3::new(0.0, 1.0, 0.0)), 1.0);
    assert_eq!(mask.fade(Vec3::new(0.0, 0.9, 0.0)), 1.0, "within a quarter of the radius");
    let half = mask.fade(Vec3::new(0.0, 1.0 - 0.25, 0.0));
    assert!(half > 0.4 && half < 0.6, "{half}");
    assert!(mask.fade(Vec3::new(0.0, 0.7, 0.0)) < mask.fade(Vec3::new(0.0, 0.8, 0.0)), "fainter further down");
    assert_eq!(mask.fade(Vec3::new(0.0, 0.6, 0.0)), 0.0, "at the radius");
    assert_eq!(mask.fade(Vec3::new(3.0, 1.0, 0.0)), 0.0, "the second ball is higher");
    assert_eq!(mask.fade(Vec3::new(3.0, 2.0, 0.0)), 1.0);
    assert_eq!(DiscMask { radius: 0.0, second_radius: 0.0, ..mask }.fade(Vec3::new(0.0, 1.0, 0.0)), 0.0, "closed");
    assert_eq!(DiscMask::default().fade(Vec3::splat(9.0)), 1.0, "disabled");
}

/// The embedded shader paths are the ones `embedded_asset!` derives.
#[test]
fn shader_paths_match_the_embedded_ones() {
    for (path, file) in [(edge_material::SHADER, "shaders/edges.wgsl"), (fill_material::SHADER, "shaders/fill.wgsl"), (contour_material::SHADER, "shaders/contour.wgsl")] {
        let registered = bevy::asset::io::embedded::_embedded_asset_path("eng_graphics_edges", "src".as_ref(), "src/lib.rs".as_ref(), file.as_ref());
        assert_eq!(path, format!("embedded://{}", registered.to_string_lossy().replace('\\', "/")));
    }
}

/// A skinned mesh's edge mesh carries, per vertex, the joints of the end it stands at.
#[test]
fn a_skinned_edge_mesh_keeps_each_ends_joints() {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(vec![[0, 0, 0, 0], [1, 0, 0, 0], [2, 0, 0, 0]]))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0f32, 0.0, 0.0, 0.0]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
    let edges = crate::build_edge_mesh(&mesh, 0.9).unwrap();
    let Some(VertexAttributeValues::Float32x3(positions)) = edges.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
    let Some(VertexAttributeValues::Uint16x4(joints)) = edges.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { panic!("no joints") };
    assert_eq!(positions.len(), 12, "three boundary edges");
    let joint_of = |p: &[f32; 3]| if p[0] == 1.0 { 1 } else if p[1] == 1.0 { 2 } else { 0 };
    let Some(VertexAttributeValues::Float32x3(others)) = edges.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!() };
    let Some(VertexAttributeValues::Float32x4(weights)) = edges.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { panic!() };
    for (((position, other), joint), weight) in positions.iter().zip(others).zip(joints).zip(weights) {
        // Vertex i of the triangle has joint i: this end's skin, then the other end's.
        let [own, far] = crate::unpack_skins(*joint, *weight);
        assert_eq!((own.0[0], far.0[0]), (joint_of(position), joint_of(other)), "{position:?}");
        assert_eq!((own.1, far.1), ([1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]));
    }
    let packed = crate::pack_skins(([3, 7, 0, 0], [0.75, 0.25, 0.0, 0.0]), ([200, 1, 2, 3], [0.5, 0.2, 0.2, 0.1]));
    let [own, far] = crate::unpack_skins(packed.0, packed.1);
    assert_eq!((own.0, far.0), ([3, 7, 0, 0], [200, 1, 2, 3]));
    assert!(own.1.iter().zip([0.75, 0.25, 0.0, 0.0]).chain(far.1.iter().zip([0.5, 0.2, 0.2, 0.1])).all(|(got, want)| (got - want).abs() < 1.0 / 4000.0));
    assert!(packed.1.iter().all(|weight| *weight < 16_777_216.0 && weight.fract() == 0.0), "exact in f32");
    let plain = crate::build_edge_mesh(&Mesh::from(Cuboid::default()), 0.9).unwrap();
    assert!(plain.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).is_none());
}

/// The native ports compile as the native renderer compiles them at start-up.
#[test]
fn native_ports_compile() {
    eng_graphics_native::validate_custom_shader(edge_material::NATIVE, false);
    eng_graphics_native::validate_custom_shader(fill_material::NATIVE, false);
    eng_graphics_native::validate_custom_shader(edge_material::NATIVE_SKINNED, true);
    eng_graphics_native::validate_custom_shader(fill_material::NATIVE_SKINNED, true);
    eng_graphics_native::validate_custom_shader(contour_material::NATIVE, false);
    eng_graphics_native::validate_custom_shader(contour_material::NATIVE_SKINNED, true);
}
