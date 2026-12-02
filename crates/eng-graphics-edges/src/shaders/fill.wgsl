// Flat fill (fill_material.rs): one colour, depth written, clipped to the disc mask, with an
// optional line along the mask's cut. The functions below the bindings are the same in the
// native port (native/fill.wgsl).

#import bevy_pbr::{mesh_functions, mesh_view_bindings::view, view_transformations::position_world_to_clip}

struct FillMaterial {
    color: vec4<f32>,
    cut_color: vec4<f32>,
    // cut width (px), reference height (px), unused, unused
    cut: vec4<f32>,
    mask_disc: vec4<f32>,
    mask_shape: vec4<f32>,
    // second disc: centre x, centre z, radius, unused
    mask_second: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: FillMaterial;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
}

fn disc_value(xz: vec2<f32>, disc: vec4<f32>, shape: vec4<f32>) -> f32 {
    let shaped = pow(distance(xz, disc.xy) / max(disc.z, 1e-5), disc.w);
    let inside = select(0.0, 1.0, shaped <= 1.0 && disc.z >= 1e-5);
    let t = clamp((shaped - shape.x) / (shape.y - shape.x), 0.0, 1.0);
    return inside * t * t * (3.0 - 2.0 * t);
}

// The larger of the two discs' values (the second shares the first's power).
fn mask_value(xz: vec2<f32>, disc: vec4<f32>, shape: vec4<f32>, second: vec4<f32>) -> f32 {
    return max(disc_value(xz, disc, shape), disc_value(xz, vec4<f32>(second.xyz, disc.w), shape));
}

// The fill's colour at a world point, or alpha 0 where the mask clips it.
fn fill_color(world: vec3<f32>, viewport_height: f32) -> vec4<f32> {
    let disc = material.mask_disc;
    let shape = material.mask_shape;
    if shape.w < 0.5 {
        return vec4<f32>(material.color.rgb, 1.0);
    }
    let value = mask_value(world.xz, disc, shape, material.mask_second);
    let step = fwidth(value);
    if value < shape.z {
        return vec4<f32>(0.0);
    }
    let width = material.cut.x * viewport_height / material.cut.y;
    if width > 0.0 && value - shape.z < step * max(width, 1.0) {
        return vec4<f32>(material.cut_color.rgb, 1.0);
    }
    return vec4<f32>(material.color.rgb, 1.0);
}

@vertex
fn vertex(v: Vertex) -> Varyings {
    let model = mesh_functions::get_world_from_local(v.instance_index);
    let world = (model * vec4<f32>(v.position, 1.0)).xyz;
    var out: Varyings;
    out.position = position_world_to_clip(world);
    out.world = world;
    return out;
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let color = fill_color(in.world, view.viewport.w);
    if color.a < 0.5 {
        discard;
    }
    return color;
}
