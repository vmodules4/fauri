// The lighting of `standard.wgsl`: Bevy's PBR terms for directional and point lights and the
// flat ambient light.
//
// The math is in `half`: f16 where the device has it (Adreno runs f16 at twice the f32 rate),
// else f32 (`shaders::standard`). Products that can grow large (light intensities, the inverse
// square of a point light) stay in f32.
//
// `LIGHTING` (set by the renderer): 0 is Bevy's model; 1 adds the fast Smith and Schlick terms;
// 2 also leaves the fill light (the dimmer directional one) without highlights: -0.3 ms a frame
// on the Quest, no visible change (its highlight is a third as bright and mostly under the main
// one); 3 also takes what varies slowly over a surface - the diffuse light and the ambient
// reflection's factors - from the vertices, leaving the highlight to the pixels.
//
// Point lights: every one adds diffuse light (Bevy's inverse square and range window); only the
// two the renderer picked for the draw (`Draw::lights`, the brightest at the object) add a
// highlight. No shadows.

fn d_ggx(roughness: half, n_dot_h: half, n_x_h: vec3<half>) -> half {
    // 1 - n_dot_h^2 as |n x h|^2: no cancellation near the highlight in half precision.
    let one_minus = dot(n_x_h, n_x_h);
    let a = n_dot_h * roughness;
    let k = roughness / (one_minus + a * a);
    return k * k * (1.0 / PI);
}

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

// Towards point light `i` from `world` (xyz, unit) and how much of its light arrives (w).
fn point_falloff(i: u32, world: vec3<f32>) -> vec4<f32> {
    let to_light = frame.point_position[i].xyz - world;
    let squared = dot(to_light, to_light);
    let factor = squared * frame.point_position[i].w;
    let window = saturate(1.0 - factor * factor);
    return vec4(to_light * inverseSqrt(max(squared, 1e-8)), window * window / max(squared, 0.0001));
}

// The light a surface at `world` scatters: multiplies its diffuse colour.
fn diffuse_light(n: vec3<half>, world: vec3<f32>) -> vec3<f32> {
    var diffuse = frame.ambient.rgb;
    for (var i = 0; i < 2; i++) {
        let light = frame.light_color[i];
        let n_dot_l = f32(dot(n, vec3<half>(frame.light_dir[i].xyz)));
        if light.w != 0.0 && n_dot_l > 0.0 {
            diffuse += light.rgb * (n_dot_l * (1.0 / PI));
        }
    }
    for (var i = 0u; i < frame.point_count.x; i++) {
        let falloff = point_falloff(i, world);
        let n_dot_l = f32(dot(n, vec3<half>(falloff.xyz)));
        if falloff.w > 0.0 && n_dot_l > 0.0 {
            diffuse += frame.point_color[i].rgb * (falloff.w * n_dot_l * (1.0 / PI));
        }
    }
    return diffuse;
}

// One light's highlight per unit of its light (times N.L), from direction `l`.
fn highlight(n: vec3<half>, v: vec3<half>, l: vec3<half>, n_dot_v: half, n_dot_l: half, f0: vec3<half>, roughness: half) -> vec3<f32> {
    let h = normalize(l + v);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);
    let d = f32(d_ggx(roughness, n_dot_h, cross(n, h)));
    return d * v_smith_ggx(roughness, n_dot_v, n_dot_l) * vec3<f32>(f_schlick(f0, v_dot_h)) * f32(n_dot_l);
}

// The highlights of the lights.
fn highlights(n: vec3<half>, v: vec3<half>, n_dot_v: half, f0: vec3<half>, perceptual_roughness: half, world: vec3<f32>) -> vec3<f32> {
    let roughness = perceptual_roughness * perceptual_roughness;
    var specular = vec3<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        let light = frame.light_color[i];
        if light.w == 0.0 || (LIGHTING >= 2u && i == 1) {
            continue;
        }
        let l = vec3<half>(frame.light_dir[i].xyz);
        let n_dot_l = dot(n, l);
        if n_dot_l > 0.0 {
            specular += highlight(n, v, l, n_dot_v, n_dot_l, f0, roughness) * light.rgb;
        }
    }
    for (var k = 0; k < 2; k++) {
        let index = draw.lights[k];
        if index == 0u {
            continue;
        }
        let i = index - 1u;
        let falloff = point_falloff(i, world);
        let l = vec3<half>(falloff.xyz);
        let n_dot_l = dot(n, l);
        if falloff.w <= 0.0 || n_dot_l <= 0.0 {
            continue;
        }
        // A sphere light widens the highlight and dims it to keep its energy (Bevy's a').
        let distance = length(frame.point_position[i].xyz - world);
        let wide = half(saturate(f32(roughness) + frame.point_color[i].w / (2.0 * distance)));
        let normalization = f32(roughness / wide);
        let energy = normalization * normalization * falloff.w;
        specular += highlight(n, v, l, n_dot_v, n_dot_l, f0, wide) * frame.point_color[i].rgb * energy;
    }
    return specular;
}

struct Light {
    // Multiplies the diffuse colour of the surface.
    diffuse: vec3<f32>,
    // Added on top: the reflected ambient light and the highlights.
    specular: vec3<f32>,
}

// The light reaching a surface at `world` with normal `n`, seen from `v`.
fn lighting(n: vec3<half>, v: vec3<half>, f0: vec3<half>, perceptual_roughness: half, world: vec3<f32>) -> Light {
    let n_dot_v = max(dot(n, v), half(0.0001));
    let ab = env_ab(perceptual_roughness, n_dot_v);
    let reflected = vec3<f32>(f0 * ab.x + ab.y) * frame.ambient.rgb;
    return Light(diffuse_light(n, world), reflected + highlights(n, v, n_dot_v, f0, perceptual_roughness, world));
}
