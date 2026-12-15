// Sample of the shader API: its own vertex shader (a quad turned to the camera around its
// pivot, breathing with the time) and additive output.

#import fauri

struct Material {
    color: vec4<f32>,
    speed: f32,
    size: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;

struct Varyings {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(v: fauri::VertexIn) -> Varyings {
    let m = fauri::model(v);
    let pivot = m[3].xyz;
    let breath = 1.0 + 0.1 * sin(fauri::time() * material.speed);
    let toward = normalize(fauri::camera_position(v) - pivot);
    let world = pivot + toward * 0.05
        + fauri::camera_right(v) * v.position.x * material.size * breath
        + fauri::camera_up(v) * v.position.y * material.size * breath;
    var out: Varyings;
    out.clip = fauri::world_to_clip(v, world);
    out.uv = v.uv;
    return out;
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let halo = saturate(1.0 - length(in.uv * 2.0 - 1.0));
    return fauri::additive(material.color.rgb * halo * halo);
}
