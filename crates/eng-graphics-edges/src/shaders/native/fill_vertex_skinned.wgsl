
// The vertex shader for skinned meshes (after `custom_skin.wgsl`).
@vertex
fn vertex(v: VertexIn, skin: SkinIn) -> FillOut {
    let world = skin_matrix(skin) * vec4<f32>(v.position, 1.0);
    var out: FillOut;
    out.position = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    return out;
}
