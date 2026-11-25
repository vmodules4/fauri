// Skinning for custom materials (appended after the prelude for skinned shaders).

@group(2) @binding(1) var<uniform> joints: array<mat4x4<f32>, 32>;

struct SkinIn {
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
};

fn skin_matrix(skin: SkinIn) -> mat4x4<f32> {
    return joints[skin.joint_indices.x] * skin.joint_weights.x
        + joints[skin.joint_indices.y] * skin.joint_weights.y
        + joints[skin.joint_indices.z] * skin.joint_weights.z
        + joints[skin.joint_indices.w] * skin.joint_weights.w;
}

// The joints are world matrices (the entity's own transform is not used, as in Bevy), and
// `inflate` pushes the surface out along its normal (outlines). Every pass of a skinned mesh
// goes through here, so they all produce the same depth.
fn skinned_vertex(v: VertexIn, skin: SkinIn, inflate: f32) -> VertexOut {
    let world_from_local = skin_matrix(skin);
    let normal = cofactor(world_from_local) * v.normal;
    let world = (world_from_local * vec4(v.position, 1.0)).xyz + normalize(normal) * inflate;
    var out: VertexOut;
    out.clip = frame.view_proj[v.view] * vec4(world, 1.0);
    out.world = world;
    out.normal = normal;
    out.uv = v.uv;
    return out;
}
