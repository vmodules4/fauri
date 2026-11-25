// Application SpaceWarp: how far each pixel moved since the previous frame, for the compositor
// to extrapolate the frames this renderer skips. Drawn at low resolution: the surfaces (opaque
// ones and blended plates), then the background, which only turns with the head.

struct Frame {
    view_proj: array<mat4x4<f32>, 2>,
    inverse_view_proj: array<mat4x4<f32>, 2>,
    eye: array<vec4<f32>, 2>,
    light_dir: array<vec4<f32>, 2>,
    light_color: array<vec4<f32>, 2>,
    ambient: vec4<f32>,
    viewport: vec4<f32>,
    // The eyes' matrices a step back in time (a fraction of a frame, see `motion.rs`).
    prev_view_proj: array<mat4x4<f32>, 2>,
    // xyz: added to every motion vector (debugging); w: frames per step.
    motion_test: vec4<f32>,
};

struct Draw {
    model: mat4x4<f32>,
    prev_model: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
var<immediate> draw: Draw;

// This pass has depth the usual way round (0 near, 1 far), unlike the rest of the renderer:
// the Quest's compositor read reversed depth (`nearZ` > `farZ`) as if the far background were
// at the near plane, and the sky rippled with every movement of the head.
fn forward_depth(clip: vec4<f32>) -> vec4<f32> {
    return vec4(clip.xy, clip.w - clip.z, clip.w);
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) now: vec4<f32>,
    @location(1) before: vec4<f32>,
};

@vertex
fn vertex(@location(0) position: vec3<f32>, @builtin(view_index) view: u32) -> VertexOut {
    var out: VertexOut;
    out.clip = forward_depth(frame.view_proj[view] * (draw.model * vec4(position, 1.0)));
    out.now = out.clip;
    out.before = forward_depth(frame.prev_view_proj[view] * (draw.prev_model * vec4(position, 1.0)));
    return out;
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) now: vec2<f32>,
    // Eye to the near plane (as in `sky.wgsl`): the direction this pixel looks in.
    @location(1) direction: vec3<f32>,
};

// The background, infinitely far: one triangle over the screen on the far plane (1), drawn where
// nothing else is. Left at zero the compositor takes it for still on the screen while the head
// turns, and the sky swims around everything in front of it.
@vertex
fn vertex_sky(@builtin(vertex_index) index: u32, @builtin(view_index) view: u32) -> SkyOut {
    let clip = vec2(f32(index & 1u), f32((index >> 1u) & 1u)) * 4.0 - vec2(1.0);
    let near = frame.inverse_view_proj[view] * vec4(clip, 1.0, 1.0);
    var out: SkyOut;
    out.clip = vec4(clip, 1.0, 1.0);
    out.now = clip;
    out.direction = near.xyz / near.w - frame.eye[view].xyz;
    return out;
}

@fragment
fn fragment_sky(in: SkyOut, @builtin(view_index) view: u32) -> @location(0) vec4<f32> {
    // Where the same direction was on the screen a frame ago (a point at infinity: w = 0).
    let before = frame.prev_view_proj[view] * vec4(in.direction, 0.0);
    return vec4(vec3(in.now - before.xy / before.w, 0.0) * frame.motion_test.w + frame.motion_test.xyz, 0.0);
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    // Normalised device coordinates now minus before (`XR_FB_space_warp`), Y up as this
    // renderer has it: measured on the Quest with `mvtest=xy` (a known vector, a still scene -
    // the extrapolated frames shift along it).
    let motion = in.now.xyz / in.now.w - in.before.xyz / in.before.w;
    return vec4(motion * frame.motion_test.w + frame.motion_test.xyz, 0.0);
}
