// The vertex shader of skinned `StandardMaterial` draws (appended to `standard.wgsl`): the
// joint matrices are bound as the custom materials' are (`custom_skin.wgsl`), group 2 binding 1.

@group(2) @binding(1) var<uniform> joints: array<mat4x4<f32>, 32>;

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
    @builtin(view_index) view: u32,
) -> VertexOut {
    // The joints are world matrices: the entity's own transform is not used (as in Bevy).
    let model = joints[joint_indices.x] * joint_weights.x
        + joints[joint_indices.y] * joint_weights.y
        + joints[joint_indices.z] * joint_weights.z
        + joints[joint_indices.w] * joint_weights.w;
    let m = mat3x3(model[0].xyz, model[1].xyz, model[2].xyz);
    let cofactor = mat3x3(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1]));
    return finish_vertex(model * vec4(position, 1.0), cofactor * normal, uv, view);
}
