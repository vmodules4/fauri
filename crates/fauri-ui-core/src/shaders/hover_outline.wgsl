// Port of Linework Lite "Free Outline" pass 4, NORMAL VECTOR (CLIP SPACE), for both renderers:
// the vertex is moved along the clip-space normal by a fixed number of pixels, so the outline
// keeps its on-screen width at any distance. Drawn with front faces culled (see highlight.rs).

#import fauri

struct HoverOutline {
    color: vec4<f32>,
    width: f32,
    _padding: vec3<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: HoverOutline;

@vertex
fn vertex(v: fauri::VertexIn) -> fauri::VertexOut {
    var out = fauri::standard_vertex(v);
    // The normal as a direction in clip space.
    let normal_clip = (fauri::world_to_clip(v, out.world + out.normal) - out.clip).xy;
    if dot(normal_clip, normal_clip) > 1e-12 {
        let offset = normalize(normal_clip) / fauri::viewport_size() * out.clip.w * material.width * 2.0;
        out.clip = vec4(out.clip.xy + offset, out.clip.zw);
    }
    return out;
}

@fragment
fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> {
    return material.color;
}
