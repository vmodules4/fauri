// StandardMaterial for the native renderer: both eyes in one draw (multiview), lit like Bevy's
// PBR with what the games use - directional and point lights, a flat ambient term, emission,
// textures. The lighting is in `standard_light.wgsl`, the vertex shader (instanced or skinned)
// is appended after both (`shaders::standard`).

const MAX_POINT_LIGHTS = 8;

struct Frame {
    view_proj: array<mat4x4<f32>, 2>,
    inverse_view_proj: array<mat4x4<f32>, 2>,
    eye: array<vec4<f32>, 2>,
    // Towards the light; w unused.
    light_dir: array<vec4<f32>, 2>,
    // Colour times illuminance; w = 1 if the light exists.
    light_color: array<vec4<f32>, 2>,
    // rgb ambient; w = sky brightness.
    ambient: vec4<f32>,
    // Render target size per eye (xy).
    viewport: vec4<f32>,
    // Motion vectors (the XR target's).
    prev_view_proj: array<mat4x4<f32>, 2>,
    motion_test: vec4<f32>,
    // Point lights: xyz position, w = 1 / range^2...
    point_position: array<vec4<f32>, MAX_POINT_LIGHTS>,
    // ... rgb colour times intensity (lumens / 4 pi), w = radius.
    point_color: array<vec4<f32>, MAX_POINT_LIGHTS>,
    // x: how many.
    point_count: vec4<u32>,
};

struct Draw {
    // Unused: the model matrix comes per instance (or from the joints).
    unused: mat4x4<f32>,
    base_color: vec4<f32>,
    // rgb emissive; w = flags (1 unlit, 2 double sided, 4 / 8 emissive texture, 16 lit per vertex).
    emissive: vec4<f32>,
    // metallic, perceptual roughness, reflectance, alpha cutoff (0 = none).
    surface: vec4<f32>,
    // x, y: index + 1 of the point lights with highlights on this draw (0 = none).
    lights: vec4<u32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var emissive_texture: texture_2d<f32>;
@group(1) @binding(2) var material_sampler: sampler;
var<immediate> draw: Draw;

const PI = 3.14159265;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // Lit per vertex (flag 16): the light that multiplies the surface colour instead.
    @location(0) world: vec3<f32>,
    // Lit per vertex: the light added on top (reflections, highlights) instead.
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // `LIGHTING` 3, one-sided lit draws: the diffuse light at the vertex...
    @location(3) light: vec3<f32>,
    // ... and the scale and bias of the reflected ambient light (`env_ab`).
    @location(4) env: vec2<f32>,
};

// The vertex shaders' common end: `world` and `normal` (not normalised) in the world.
fn finish_vertex(world: vec4<f32>, normal: vec3<f32>, uv: vec2<f32>, view: u32) -> VertexOut {
    var out: VertexOut;
    out.clip = frame.view_proj[view] * world;
    out.world = world.xyz;
    out.normal = normal;
    out.uv = uv;
    // Lit per vertex: flat plates (the board), where only the highlight varies, and slowly.
    // The fragment shader is then a texture sample and a multiply-add. Non-metals only.
    let flags = u32(draw.emissive.w);
    let n = vec3<half>(normalize(normal));
    let v = vec3<half>(normalize(frame.eye[view].xyz - world.xyz));
    let perceptual_roughness = half(clamp(draw.surface.y, 0.089, 1.0));
    out.light = vec3(0.0);
    out.env = vec2(0.0);
    if (flags & 16u) != 0u {
        let reflectance = half(draw.surface.z);
        let lit = lighting(n, v, vec3<half>(0.16 * reflectance * reflectance), perceptual_roughness, world.xyz);
        out.world = lit.diffuse;
        out.normal = lit.specular;
    } else if LIGHTING >= 3u && (flags & 3u) == 0u {
        // One-sided only: which side a pixel shows is not known here.
        out.light = diffuse_light(n, world.xyz);
        out.env = vec2<f32>(env_ab(perceptual_roughness, max(dot(n, v), half(0.0001))));
    }
    return out;
}

struct Samples {
    base: vec4<f32>,
    emissive: vec3<f32>,
}

// Samples come before any per-pixel branch: mip selection needs derivatives, which are
// undefined in non-uniform control flow (on the Quest's GPU the emission came out black).
// Branching on the draw's flags is uniform; the emissive texture is mostly the base texture
// (one sample) or none.
fn sample_textures(uv: vec2<f32>) -> Samples {
    let flags = u32(draw.emissive.w);
    let base = textureSample(base_texture, material_sampler, uv);
    var emissive = vec3(1.0);
    if (flags & 4u) != 0u {
        emissive = base.rgb;
    } else if (flags & 8u) == 0u {
        emissive = textureSample(emissive_texture, material_sampler, uv).rgb;
    }
    return Samples(draw.base_color * base, emissive);
}

// Opaque and translucent materials: no `discard` anywhere in the shader, so the GPU keeps
// early depth testing (and Adreno's low-resolution Z) for them.
@fragment
fn fragment(in: VertexOut, @builtin(front_facing) front: bool, @builtin(view_index) view: u32) -> @location(0) vec4<f32> {
    let samples = sample_textures(in.uv);
    return shade(in, front, view, samples.base, samples.emissive);
}

// `AlphaMode::Opaque`: alpha 1 whatever the texture has (the image's alpha is how much of the
// compositor's sky layer the pixel hides).
@fragment
fn fragment_opaque(in: VertexOut, @builtin(front_facing) front: bool, @builtin(view_index) view: u32) -> @location(0) vec4<f32> {
    let samples = sample_textures(in.uv);
    return shade(in, front, view, vec4(samples.base.rgb, 1.0), samples.emissive);
}

// `AlphaMode::Mask` only.
@fragment
fn fragment_masked(in: VertexOut, @builtin(front_facing) front: bool, @builtin(view_index) view: u32) -> @location(0) vec4<f32> {
    let samples = sample_textures(in.uv);
    if samples.base.a < draw.surface.w {
        discard;
    }
    return shade(in, front, view, vec4(samples.base.rgb, 1.0), samples.emissive);
}

fn shade(in: VertexOut, front: bool, view: u32, base: vec4<f32>, emissive_sample: vec3<f32>) -> vec4<f32> {
    let flags = u32(draw.emissive.w);
    if (flags & 1u) != 0u {
        return base;
    }
    let emissive = draw.emissive.rgb * emissive_sample;
    if (flags & 16u) != 0u {
        return vec4(base.rgb * in.world + in.normal + emissive, base.a);
    }
    var n = vec3<half>(normalize(in.normal));
    if (flags & 2u) != 0u && !front {
        n = -n;
    }
    let v = vec3<half>(normalize(frame.eye[view].xyz - in.world));
    let metallic = half(draw.surface.x);
    let reflectance = half(draw.surface.z);
    let albedo = vec3<half>(base.rgb);
    let f0 = 0.16 * reflectance * reflectance * (1.0 - metallic) + albedo * metallic;
    let perceptual_roughness = half(clamp(draw.surface.y, 0.089, 1.0));
    let diffuse_color = vec3<f32>(albedo * (1.0 - metallic));
    if LIGHTING >= 3u && (flags & 2u) == 0u {
        let reflected = vec3<f32>(f0 * half(in.env.x) + half(in.env.y)) * frame.ambient.rgb;
        let specular = reflected + highlights(n, v, max(dot(n, v), half(0.0001)), f0, perceptual_roughness, in.world);
        return vec4(diffuse_color * in.light + specular + emissive, base.a);
    }
    let lit = lighting(n, v, f0, perceptual_roughness, in.world);
    return vec4(diffuse_color * lit.diffuse + lit.specular + emissive, base.a);
}
