// Sample of the shader API: texture slot 0 times a colour, unlit, the standard vertex.

#import eng

struct Material {
    color: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;

@vertex
fn vertex(v: eng::VertexIn) -> eng::VertexOut {
    return eng::standard_vertex(v);
}

@fragment
fn fragment(in: eng::VertexOut) -> @location(0) vec4<f32> {
    return textureSample(eng::texture0, eng::sampler0, in.uv) * material.color;
}
