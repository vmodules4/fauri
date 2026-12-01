// The vertex shader of retained `StandardMaterial` draws (appended to `standard.wgsl`).

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // The model matrix, per instance: draws of one mesh and material are one instanced draw.
    @location(5) model_0: vec4<f32>,
    @location(6) model_1: vec4<f32>,
    @location(7) model_2: vec4<f32>,
    @location(8) model_3: vec4<f32>,
    @builtin(view_index) view: u32,
) -> VertexOut {
    let model = mat4x4(model_0, model_1, model_2, model_3);
    // Cofactor matrix: the inverse transpose up to scale, right for non-uniform scaling too.
    let m = mat3x3(model[0].xyz, model[1].xyz, model[2].xyz);
    let cofactor = mat3x3(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1]));
    return finish_vertex(model * vec4(position, 1.0), cofactor * normal, uv, view);
}
