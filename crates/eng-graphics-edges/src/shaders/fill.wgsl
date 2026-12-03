// Flat fill (fill_material.rs): one colour, depth written, clipped to the disc mask, with an
// optional line along the mask's cut. The functions below the bindings are the same in the
// native port (native/fill.wgsl).

#import bevy_pbr::{mesh_functions, mesh_view_bindings::view, view_transformations::position_world_to_clip}
#ifdef SKINNED
#import bevy_pbr::skinning
#endif

struct FillMaterial {
    color: vec4<f32>,
    cut_color: vec4<f32>,
    // cut width (px), reference height (px), unused, unused
    cut: vec4<f32>,
    mask_disc: vec4<f32>,
    mask_shape: vec4<f32>,
    // second disc: centre x, centre z, radius, unused
    mask_second: vec4<f32>,
    // balls: height, second height, 1 for balls, inner fraction
    mask_sphere: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: FillMaterial;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
#ifdef SKINNED
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
#endif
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

// A ball's fade at a world point: full within inner * radius of its centre, none beyond the
// radius (disc: centre x, centre z, radius).
fn ball_fade(world: vec3<f32>, disc: vec4<f32>, height: f32, inner: f32) -> f32 {
    if disc.z < 1e-5 {
        return 0.0;
    }
    let distance = length(world - vec3<f32>(disc.x, height, disc.y));
    return 1.0 - smoothstep(inner * disc.z, disc.z, distance);
}

// How far inside a ball a world point is (world units; negative outside, very negative for
// a closed ball).
fn ball_inside(world: vec3<f32>, disc: vec4<f32>, height: f32) -> f32 {
    if disc.z < 1e-5 {
        return -1e9;
    }
    return disc.z - length(world - vec3<f32>(disc.x, height, disc.y));
}

// How strongly a world point is drawn: 1 when the mask is off, the discs' cut as 0 or 1, or
// the balls' fade (sphere: height, second height, 1 for balls, inner).
fn mask_fade(world: vec3<f32>, disc: vec4<f32>, shape: vec4<f32>, second: vec4<f32>, sphere: vec4<f32>) -> f32 {
    if shape.w < 0.5 {
        return 1.0;
    }
    if sphere.z > 0.5 {
        return max(ball_fade(world, disc, sphere.x, sphere.w), ball_fade(world, second, sphere.y, sphere.w));
    }
    return select(0.0, 1.0, mask_value(world.xz, disc, shape, second) >= shape.z);
}

// The fill's colour at a world point, or alpha 0 where the mask clips it.
fn fill_color(world: vec3<f32>, viewport_height: f32) -> vec4<f32> {
    let disc = material.mask_disc;
    let shape = material.mask_shape;
    if shape.w < 0.5 {
        return vec4<f32>(material.color.rgb, 1.0);
    }
    let width = material.cut.x * viewport_height / material.cut.y;
    // Balls: wherever the fade is above zero, the cut lined along the balls' surface (where it
    // meets this one: a circle on a flat surface).
    if material.mask_sphere.z > 0.5 {
        let sphere = material.mask_sphere;
        let inside = max(ball_inside(world, disc, sphere.x), ball_inside(world, material.mask_second, sphere.y));
        let step = fwidth(inside);
        let fade = mask_fade(world, disc, shape, material.mask_second, sphere);
        if fade < 1.0 / 255.0 {
            return vec4<f32>(0.0);
        }
        if width > 0.0 && inside < step * max(width, 1.0) {
            return vec4<f32>(material.cut_color.rgb, 1.0);
        }
        return vec4<f32>(material.color.rgb, 1.0);
    }
    let value = mask_value(world.xz, disc, shape, material.mask_second);
    let step = fwidth(value);
    if value < shape.z {
        return vec4<f32>(0.0);
    }
    if width > 0.0 && value - shape.z < step * max(width, 1.0) {
        return vec4<f32>(material.cut_color.rgb, 1.0);
    }
    return vec4<f32>(material.color.rgb, 1.0);
}

@vertex
fn vertex(v: Vertex) -> Varyings {
#ifdef SKINNED
    let model = skinning::skin_model(v.joint_indices, v.joint_weights, v.instance_index);
#else
    let model = mesh_functions::get_world_from_local(v.instance_index);
#endif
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
