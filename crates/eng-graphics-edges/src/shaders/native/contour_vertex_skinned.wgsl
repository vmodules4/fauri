
// The vertex shader for skinned meshes (after `custom_skin.wgsl`).
@vertex
fn vertex(v: VertexIn, skin: SkinIn) -> ContourOut {
    return contour_out(skin_matrix(skin), v);
}
