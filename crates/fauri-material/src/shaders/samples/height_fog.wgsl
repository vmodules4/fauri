// Sample of the shader API: a transparent plane, dense where the scene behind it lies far
// below. With the scene's depth (`FAURI_SCENE_DEPTH`) the height comes from it, without it from a
// floor height parameter. Noise from texture slot 0 scrolls with the time.

#import fauri

struct Material {
    color: vec4<f32>,
    height: f32,
    floor: f32,
    scroll: vec2<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;

struct Varyings {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) camera_y: f32,
    // The view (eye) drawn: the scene's depth is per view.
    @location(2) @interpolate(flat) view: u32,
}

@vertex
fn vertex(v: fauri::VertexIn) -> Varyings {
    let base = fauri::standard_vertex(v);
    var out: Varyings;
    out.clip = base.clip;
    out.world = base.world;
    out.camera_y = fauri::camera_position(v).y;
    out.view = fauri::view_index(v);
    return out;
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
#ifdef FAURI_SCENE_DEPTH
    // The scene point behind, on the view ray through the plane's point.
    let fog_depth = max(0.0001, fauri::view_depth(in.world, in.view));
    let scene_y = in.camera_y + (in.world.y - in.camera_y) * fauri::scene_depth(in.clip, in.view) / fog_depth;
#else
    let scene_y = material.floor;
#endif
    let density = saturate((in.world.y - scene_y) / max(0.0001, material.height));
    let noise = textureSample(fauri::texture0, fauri::sampler0, in.world.xz + fauri::time() * material.scroll).r;
    return vec4(material.color.rgb, saturate(density * noise * material.color.a));
}
