// Linework Lite "Free Outline", NORMAL VECTOR (CLIP SPACE) (port of
// assets/shaders/hover_outline.wgsl): vertices moved along the clip-space normal by a fixed
// number of pixels, drawn with front faces culled.

struct HoverOutline {
    color: vec4<f32>,
    width: f32,
    _padding: vec3<f32>,
};

@group(2) @binding(0) var<uniform> material: HoverOutline;

@vertex
fn vertex(v: VertexIn) -> VertexOut {
    var out = standard_vertex(v);
    let normal_clip = (frame.view_proj[v.view] * vec4(out.normal, 0.0)).xy;
    if dot(normal_clip, normal_clip) > 1e-12 {
        let offset = normalize(normal_clip) / frame.viewport.xy * out.clip.w * material.width * 2.0;
        out.clip = vec4(out.clip.xy + offset, out.clip.zw);
    }
    return out;
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return material.color;
}
