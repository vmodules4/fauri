// Flat fill for the native renderer (port of ../fill.wgsl; the functions are the same).

struct FillMaterial {
    color: vec4<f32>,
    cut_color: vec4<f32>,
    cut: vec4<f32>,
    mask_disc: vec4<f32>,
    mask_shape: vec4<f32>,
    mask_second: vec4<f32>,
    mask_sphere: vec4<f32>,
};

@group(2) @binding(0) var<uniform> material: FillMaterial;

struct FillOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
};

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
    // Balls: wherever the fade is above zero, with no cut line.
    if material.mask_sphere.z > 0.5 {
        let fade = mask_fade(world, disc, shape, material.mask_second, material.mask_sphere);
        return vec4<f32>(material.color.rgb, select(0.0, 1.0, fade >= 1.0 / 255.0));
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
fn vertex(v: VertexIn) -> FillOut {
    let world = draw.model * vec4<f32>(v.position, 1.0);
    var out: FillOut;
    out.position = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    return out;
}

@fragment
fn fragment(in: FillOut) -> @location(0) vec4<f32> {
    let color = fill_color(in.world, frame.viewport.y);
    if color.a < 0.5 {
        discard;
    }
    return color;
}
