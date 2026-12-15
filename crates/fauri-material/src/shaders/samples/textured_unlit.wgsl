// Sample of the shader API: texture slot 0 times a colour, unlit, the standard vertex.

#import fauri

struct Material {
    color: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;

@vertex
fn vertex(v: fauri::VertexIn) -> fauri::VertexOut {
    return fauri::standard_vertex(v);
}

@fragment
fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> {
    return textureSample(fauri::texture0, fauri::sampler0, in.uv) * material.color;
}
