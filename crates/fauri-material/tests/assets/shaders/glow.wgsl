#import fauri

struct Glow {
    color: vec4<f32>,
    speed: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Glow;

@vertex
fn vertex(v: fauri::VertexIn) -> fauri::VertexOut {
    return fauri::standard_vertex(v);
}

@fragment
fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> {
    let noise = textureSample(fauri::texture1, fauri::sampler1, in.uv * material.speed * fauri::time()).r;
    return fauri::additive(material.color.rgb * noise);
}
