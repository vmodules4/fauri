
// The vertex shader for unskinned meshes.
@vertex
fn vertex(v: VertexIn) -> EdgeOut {
    return edge_vertex(draw.model, draw.model, v.position, v.normal, v.uv, frame.view_proj[v.view], frame.eye[v.view].xyz, frame.viewport.xy, material.line);
}
