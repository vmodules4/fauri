
// The vertex shader for unskinned meshes.
@vertex
fn vertex(v: VertexIn) -> ContourOut {
    return contour_out(draw.model, v);
}
