
// The vertex shader for unskinned meshes.
@vertex
fn vertex(v: VertexIn) -> FillOut {
    let world = draw.model * vec4<f32>(v.position, 1.0);
    var out: FillOut;
    out.position = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    return out;
}
