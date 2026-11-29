// StandardMaterial for the native renderer: both eyes in one draw (multiview), lit like Bevy's
// PBR with what this game uses - directional lights, a flat ambient term, emission, textures.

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
};

struct Draw {
    // Unused: the model matrix comes per instance (locations 5-8).
    unused: mat4x4<f32>,
    base_color: vec4<f32>,
    // rgb emissive; w = flags (1 unlit, 2 double sided, 4 / 8 emissive texture, 16 lit per vertex).
    emissive: vec4<f32>,
    // metallic, perceptual roughness, reflectance, alpha cutoff (0 = none).
    surface: vec4<f32>,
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

// The lighting math is in `half`: f16 where the device has it (Adreno runs f16 at twice the
// f32 rate), else f32 (`shaders::standard`). Products that can grow large stay in f32.

fn d_ggx(roughness: half, n_dot_h: half, n_x_h: vec3<half>) -> half {
    // 1 - n_dot_h^2 as |n x h|^2: no cancellation near the highlight in half precision.
    let one_minus = dot(n_x_h, n_x_h);
    let a = n_dot_h * roughness;
    let k = roughness / (one_minus + a * a);
    return k * k * (1.0 / PI);
}

// `LIGHTING` (set by the renderer): 0 is Bevy's model; 1 adds the fast Smith and Schlick terms;
// 2 also leaves the fill light (the dimmer one) without highlights: -0.3 ms a frame on the
// Quest, no visible change (its highlight is a third as bright and mostly under the main one);
// 3 also takes what varies slowly over a surface - the diffuse light and the ambient
// reflection's factors - from the vertices, leaving the highlight to the pixels.

fn v_smith_ggx(roughness: half, n_dot_v: half, n_dot_l: half) -> f32 {
    if LIGHTING >= 1u {
        // Filament's mobile approximation of the height-correlated term: no square roots.
        return 0.5 / max(f32(mix(2.0 * n_dot_l * n_dot_v, n_dot_l + n_dot_v, roughness)), 1e-6);
    }
    let a2 = roughness * roughness;
    let lambda_v = n_dot_l * sqrt((n_dot_v - a2 * n_dot_v) * n_dot_v + a2);
    let lambda_l = n_dot_v * sqrt((n_dot_l - a2 * n_dot_l) * n_dot_l + a2);
    return 0.5 / max(f32(lambda_v) + f32(lambda_l), 1e-6);
}

fn f_schlick(f0: vec3<half>, v_dot_h: half) -> vec3<half> {
    let f = 1.0 - v_dot_h;
    if LIGHTING >= 1u {
        let f2 = f * f;
        return f0 + (vec3<half>(1.0) - f0) * (f2 * f2 * f);
    }
    return f0 + (vec3<half>(1.0) - f0) * pow(f, 5.0);
}

// Split-sum approximation of the environment BRDF (as Bevy's ambient term): the reflected
// ambient light is `f0 * x + y` of it.
fn env_ab(perceptual_roughness: half, n_dot_v: half) -> vec2<half> {
    let c0 = vec4<half>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<half>(1.0, 0.0425, 1.04, -0.04);
    let r = perceptual_roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2<half>(-1.04, 1.04) * a004 + r.zw;
}

// The light a surface scatters: multiplies its diffuse colour.
fn diffuse_light(n: vec3<half>) -> vec3<f32> {
    var diffuse = frame.ambient.rgb;
    for (var i = 0; i < 2; i++) {
        let light = frame.light_color[i];
        let n_dot_l = f32(dot(n, vec3<half>(frame.light_dir[i].xyz)));
        if light.w != 0.0 && n_dot_l > 0.0 {
            diffuse += light.rgb * (n_dot_l * (1.0 / PI));
        }
    }
    return diffuse;
}

// The highlights of the lights.
fn highlights(n: vec3<half>, v: vec3<half>, n_dot_v: half, f0: vec3<half>, perceptual_roughness: half) -> vec3<f32> {
    let roughness = perceptual_roughness * perceptual_roughness;
    var specular = vec3<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        let light = frame.light_color[i];
        if light.w == 0.0 || (LIGHTING >= 2u && i == 1) {
            continue;
        }
        let l = vec3<half>(frame.light_dir[i].xyz);
        let n_dot_l = dot(n, l);
        if n_dot_l <= 0.0 {
            continue;
        }
        let h = normalize(l + v);
        let n_dot_h = max(dot(n, h), 0.0);
        let v_dot_h = max(dot(v, h), 0.0);
        let d = f32(d_ggx(roughness, n_dot_h, cross(n, h)));
        specular += d * v_smith_ggx(roughness, n_dot_v, n_dot_l) * vec3<f32>(f_schlick(f0, v_dot_h)) * light.rgb * f32(n_dot_l);
    }
    return specular;
}

struct Light {
    // Multiplies the diffuse colour of the surface.
    diffuse: vec3<f32>,
    // Added on top: the reflected ambient light and the highlights.
    specular: vec3<f32>,
}

// The light reaching a surface with normal `n`, seen from `v`.
fn lighting(n: vec3<half>, v: vec3<half>, f0: vec3<half>, perceptual_roughness: half) -> Light {
    let n_dot_v = max(dot(n, v), half(0.0001));
    let ab = env_ab(perceptual_roughness, n_dot_v);
    let reflected = vec3<f32>(f0 * ab.x + ab.y) * frame.ambient.rgb;
    return Light(diffuse_light(n), reflected + highlights(n, v, n_dot_v, f0, perceptual_roughness));
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // The model matrix, per instance: draws of one mesh and material are one instanced draw.
    @location(5) model_0: vec4<f32>,
    @location(6) model_1: vec4<f32>,
    @location(7) model_2: vec4<f32>,
    @location(8) model_3: vec4<f32>,
    @builtin(view_index) view: u32,
) -> VertexOut {
    let model = mat4x4(model_0, model_1, model_2, model_3);
    let world = model * vec4(position, 1.0);
    // Cofactor matrix: the inverse transpose up to scale, right for non-uniform scaling too.
    let m = mat3x3(model[0].xyz, model[1].xyz, model[2].xyz);
    let cofactor = mat3x3(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1]));
    var out: VertexOut;
    out.clip = frame.view_proj[view] * world;
    out.world = world.xyz;
    out.normal = cofactor * normal;
    out.uv = uv;
    // Lit per vertex: flat plates (the board), where only the highlight varies, and slowly.
    // The fragment shader is then a texture sample and a multiply-add. Non-metals only.
    let flags = u32(draw.emissive.w);
    let n = vec3<half>(normalize(out.normal));
    let v = vec3<half>(normalize(frame.eye[view].xyz - world.xyz));
    let perceptual_roughness = half(clamp(draw.surface.y, 0.089, 1.0));
    out.light = vec3(0.0);
    out.env = vec2(0.0);
    if (flags & 16u) != 0u {
        let reflectance = half(draw.surface.z);
        let lit = lighting(n, v, vec3<half>(0.16 * reflectance * reflectance), perceptual_roughness);
        out.world = lit.diffuse;
        out.normal = lit.specular;
    } else if LIGHTING >= 3u && (flags & 3u) == 0u {
        // One-sided only: which side a pixel shows is not known here.
        out.light = diffuse_light(n);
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
        let specular = reflected + highlights(n, v, max(dot(n, v), half(0.0001)), f0, perceptual_roughness);
        return vec4(diffuse_color * in.light + specular + emissive, base.a);
    }
    let lit = lighting(n, v, f0, perceptual_roughness);
    return vec4(diffuse_color * lit.diffuse + lit.specular + emissive, base.a);
}
