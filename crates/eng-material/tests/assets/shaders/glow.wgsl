#import eng

struct Glow {
    color: vec4<f32>,
    speed: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Glow;

@vertex
fn vertex(v: eng::VertexIn) -> eng::VertexOut {
    return eng::standard_vertex(v);
}

@fragment
fn fragment(in: eng::VertexOut) -> @location(0) vec4<f32> {
    let noise = textureSample(eng::texture1, eng::sampler1, in.uv * material.speed * eng::time()).r;
    return eng::additive(material.color.rgb * noise);
}
