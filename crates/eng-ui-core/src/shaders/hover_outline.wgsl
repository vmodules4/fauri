// Port of Linework Lite "Free Outline" pass 4, NORMAL VECTOR (CLIP SPACE): the vertex is
// moved along the clip-space normal by a fixed number of pixels, so the outline keeps its
// on-screen width at any distance. Drawn with front faces culled (see highlight.rs).

#import bevy_pbr::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
}

struct HoverOutline {
    color: vec4<f32>,
    width: f32,
    _padding: vec3<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: HoverOutline;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    let world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    var clip = position_world_to_clip(world.xyz);
#ifdef VERTEX_NORMALS
    let normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
    let normal_clip = (view.clip_from_world * vec4<f32>(normal, 0.0)).xy;
    if dot(normal_clip, normal_clip) > 1e-12 {
        clip = vec4<f32>(clip.xy + normalize(normal_clip) / view.viewport.zw * clip.w * material.width * 2.0, clip.zw);
    }
    out.world_normal = normal;
#endif
    out.world_position = world;
    out.position = clip;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return material.color;
}
