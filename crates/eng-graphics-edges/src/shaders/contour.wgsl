// Fill with its contour (contour_material.rs). `contour_color` is the same in the native port
// (native/contour.wgsl).

#import bevy_pbr::{mesh_functions, mesh_view_bindings::view}
#ifdef SKINNED
#import bevy_pbr::skinning
#endif

struct ContourMaterial {
    color: vec4<f32>,
    line_color: vec4<f32>,
    // width (px), reference height (px), minimum width (px), unused
    line: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: ContourMaterial;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
#ifdef SKINNED
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
#endif
}

struct ContourOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

fn contour_cofactor(m: mat4x4<f32>) -> mat3x3<f32> {
    let a = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    return mat3x3<f32>(cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1]));
}

// The colour at a world point with normal `normal`: the line where the surface is within the
// line's width (in pixels, through the derivative) of edge-on as seen from `eye`, else the fill.
fn contour_color(world: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, viewport_height: f32) -> vec4<f32> {
    let facing = dot(normalize(normal), normalize(eye - world));
    let width = max(material.line.z, material.line.x * viewport_height / material.line.y);
    let step = fwidth(facing);
    // Up to the rim floor (on a coarse mesh the interpolated normals still face the eyes
    // somewhat where the surface ends), but one to 2.5 line widths wide on the screen.
    let on_line = facing < clamp(material.line.w, width * step, 2.5 * width * step);
    return vec4<f32>(select(material.color.rgb, material.line_color.rgb, on_line), 1.0);
}

@vertex
fn vertex(v: Vertex) -> ContourOut {
#ifdef SKINNED
    let model = skinning::skin_model(v.joint_indices, v.joint_weights, v.instance_index);
#else
    let model = mesh_functions::get_world_from_local(v.instance_index);
#endif
    let world = model * vec4<f32>(v.position, 1.0);
    var out: ContourOut;
    out.position = view.clip_from_world * world;
    out.world = world.xyz;
    out.normal = contour_cofactor(model) * v.normal;
    return out;
}

@fragment
fn fragment(in: ContourOut) -> @location(0) vec4<f32> {
    return contour_color(in.world, in.normal, view.world_position, view.viewport.w);
}
