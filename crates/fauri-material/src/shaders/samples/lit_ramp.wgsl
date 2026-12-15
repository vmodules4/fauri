// Sample of the shader API: the colour from a ramp in texture slot 0 by how much the
// object-space normal faces a direction, lit by the scene (diffuse).

#import fauri

struct Material {
    direction: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;

struct Varyings {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) normal_os: vec3<f32>,
}

@vertex
fn vertex(v: fauri::VertexIn) -> Varyings {
    let base = fauri::standard_vertex(v);
    var out: Varyings;
    out.clip = base.clip;
    out.world = base.world;
    out.normal = base.normal;
    out.uv = base.uv;
    out.normal_os = v.normal;
    return out;
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let facing = 0.5 + 0.5 * dot(normalize(in.normal_os), normalize(material.direction.xyz));
    let albedo = textureSampleLevel(fauri::texture0, fauri::sampler0, vec2(facing, 0.5), 0.0).rgb;
    return vec4(albedo * fauri::diffuse_light(normalize(in.normal), in.world, in.clip), 1.0);
}
