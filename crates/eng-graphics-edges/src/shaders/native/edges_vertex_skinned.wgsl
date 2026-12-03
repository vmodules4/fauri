
// The vertex shader for skinned meshes (after `custom_skin.wgsl`): both ends' skins, packed.
@vertex
fn vertex(v: VertexIn, skin: SkinIn) -> EdgeOut {
    let model = skin_matrix(SkinIn(own_joints(skin.joint_indices), own_weights(skin.joint_weights)));
    let other_model = skin_matrix(SkinIn(other_joints(skin.joint_indices), other_weights(skin.joint_weights)));
    return edge_vertex(model, other_model, v.position, v.normal, v.uv, frame.view_proj[v.view], frame.eye[v.view].xyz, frame.viewport.xy, material.line);
}
