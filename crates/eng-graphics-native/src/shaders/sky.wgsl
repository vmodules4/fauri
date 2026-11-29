// The skybox, drawn after the opaque geometry where nothing is in front (depth still at far).

struct Frame {
    view_proj: array<mat4x4<f32>, 2>,
    inverse_view_proj: array<mat4x4<f32>, 2>,
    eye: array<vec4<f32>, 2>,
    light_dir: array<vec4<f32>, 2>,
    light_color: array<vec4<f32>, 2>,
    ambient: vec4<f32>,
    viewport: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var sky_texture: texture_cube<f32>;
@group(1) @binding(2) var sky_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // Eye to the near plane at this point: affine across the screen (the triangle has w = 1),
    // so interpolating it is exact and the fragments skip the unprojection.
    @location(0) direction: vec3<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32, @builtin(view_index) view: u32) -> VertexOut {
    // One triangle covering the screen, on the far plane (0 with reversed depth).
    let clip = vec2(f32(index & 1u), f32((index >> 1u) & 1u)) * 4.0 - vec2(1.0);
    let near = frame.inverse_view_proj[view] * vec4(clip, 1.0, 1.0);
    var out: VertexOut;
    out.clip = vec4(clip, 0.0, 1.0);
    out.direction = near.xyz / near.w - frame.eye[view].xyz;
    return out;
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    // Cube maps are left-handed (as in Bevy's skybox). The sample needs no normalisation.
    let sky = textureSample(sky_texture, sky_sampler, in.direction * vec3(1.0, 1.0, -1.0));
    return vec4(sky.rgb * frame.ambient.w, 1.0);
}
