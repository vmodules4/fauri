// The shader API of materials for the native renderer: the `fauri` module a material shader
// imports (`#import fauri`, then `fauri::standard_vertex(v)`, `fauri::time()`...). The same names
// and signatures exist for Bevy's renderer (fauri_bevy.wgsl; a test compares the two); see
// "Shader API" in engine/README.md. Material parameters: `@group(#{MATERIAL_BIND_GROUP})
// @binding(0)`, a struct of at most 256 bytes declared by the shader.

#define_import_path fauri

struct Frame {
    view_proj: array<mat4x4<f32>, 2>,
    inverse_view_proj: array<mat4x4<f32>, 2>,
    eye: array<vec4<f32>, 2>,
    light_dir: array<vec4<f32>, 2>,
    light_color: array<vec4<f32>, 2>,
    ambient: vec4<f32>,
    // Render target size per eye (xy).
    viewport: vec4<f32>,
    prev_view_proj: array<mat4x4<f32>, 2>,
    motion_test: vec4<f32>,
    // Point lights: xyz position, w = 1 / range^2; rgb colour times intensity, w = radius.
    point_position: array<vec4<f32>, 8>,
    point_color: array<vec4<f32>, 8>,
    // x: how many.
    point_count: vec4<u32>,
    // Where the eyes look (between both).
    forward: vec4<f32>,
    // x: seconds since start (wrapped as Bevy's `globals.time`); y: the near plane (metres).
    time: vec4<f32>,
    // Each eye's right and up in the world (unit).
    right: array<vec4<f32>, 2>,
    up: array<vec4<f32>, 2>,
}

struct Draw {
    model: mat4x4<f32>,
    unused: array<vec4<f32>, 3>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
var<immediate> draw: Draw;

// Texture slots: slot i is the texture at binding 2i and its sampler at 2i + 1.
@group(1) @binding(0) var texture0: texture_2d<f32>;
@group(1) @binding(1) var sampler0: sampler;
@group(1) @binding(2) var texture1: texture_2d<f32>;
@group(1) @binding(3) var sampler1: sampler;
@group(1) @binding(4) var texture2: texture_2d<f32>;
@group(1) @binding(5) var sampler2: sampler;
@group(1) @binding(6) var texture3: texture_2d<f32>;
@group(1) @binding(7) var sampler3: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(view_index) view: u32,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

// The model matrix of the drawn object.
fn model(v: VertexIn) -> mat4x4<f32> {
    return draw.model;
}

fn world_to_clip(v: VertexIn, world: vec3<f32>) -> vec4<f32> {
    return frame.view_proj[v.view] * vec4(world, 1.0);
}

// What turns normals with `m`: its inverse transpose up to scale (right for non-uniform
// scaling too). The result is not unit length.
fn normal_matrix(m: mat4x4<f32>) -> mat3x3<f32> {
    let a = mat3x3(m[0].xyz, m[1].xyz, m[2].xyz);
    return mat3x3(cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1]));
}

// The vertex placed by `m` (the object's model matrix, or a skin's).
fn model_vertex(v: VertexIn, m: mat4x4<f32>) -> VertexOut {
    let world = m * vec4(v.position, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    out.normal = normal_matrix(m) * v.normal;
    out.uv = v.uv;
    return out;
}

fn standard_vertex(v: VertexIn) -> VertexOut {
    return model_vertex(v, draw.model);
}

#ifdef SKINNED
// A skinned mesh's joints (world matrices: the entity's own transform is not used, as in Bevy).
@group(2) @binding(1) var<uniform> joint_matrices: array<mat4x4<f32>, 32>;

// The second vertex input of a skinned mesh (`SKINNED` is defined).
struct SkinIn {
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
}

// The model matrix of a vertex skinned to `joints` with `weights`.
fn skin_model(v: VertexIn, joints: vec4<u32>, weights: vec4<f32>) -> mat4x4<f32> {
    return joint_matrices[joints.x] * weights.x
        + joint_matrices[joints.y] * weights.y
        + joint_matrices[joints.z] * weights.z
        + joint_matrices[joints.w] * weights.w;
}
#endif

// Seconds since start.
fn time() -> f32 {
    return frame.time.x;
}

fn camera_position(v: VertexIn) -> vec3<f32> {
    return frame.eye[v.view].xyz;
}

fn camera_right(v: VertexIn) -> vec3<f32> {
    return frame.right[v.view].xyz;
}

fn camera_up(v: VertexIn) -> vec3<f32> {
    return frame.up[v.view].xyz;
}

// The size of the view's render target (pixels; one eye's in a headset).
fn viewport_size() -> vec2<f32> {
    return frame.viewport.xy;
}

// The diffuse light at `world` on a surface with unit normal `n` (it multiplies the diffuse
// colour): ambient, two directional and up to eight point lights, Lambert, Bevy's units and
// range window, per pixel.
// `frag_coord` is not used here (Bevy's renderer finds the point lights' cluster by it).
fn diffuse_light(n: vec3<f32>, world: vec3<f32>, frag_coord: vec4<f32>) -> vec3<f32> {
    var light = frame.ambient.rgb;
    for (var i = 0; i < 2; i++) {
        let n_dot_l = dot(n, frame.light_dir[i].xyz);
        if frame.light_color[i].w != 0.0 && n_dot_l > 0.0 {
            light += frame.light_color[i].rgb * (n_dot_l / 3.14159265);
        }
    }
    for (var i = 0u; i < frame.point_count.x; i++) {
        let to_light = frame.point_position[i].xyz - world;
        let squared = max(dot(to_light, to_light), 0.0001);
        let factor = squared * frame.point_position[i].w;
        let window = saturate(1.0 - factor * factor);
        let n_dot_l = dot(n, to_light) * inverseSqrt(squared);
        if n_dot_l > 0.0 {
            light += frame.point_color[i].rgb * (window * window / squared * n_dot_l / 3.14159265);
        }
    }
    return light;
}

// Which view (eye) the vertex is drawn for; pass it to the fragment stage as a flat varying
// for `view_depth` and `scene_depth` there.
fn view_index(v: VertexIn) -> u32 {
    return v.view;
}

// The distance along the view direction from view `view`'s camera to `world`: the clip w
// (perspective).
fn view_depth(world: vec3<f32>, view: u32) -> f32 {
    return (frame.view_proj[view] * vec4(world, 1.0)).w;
}

#ifdef FAURI_SCENE_DEPTH
// The opaque scene's depth, a layer per view (`depth_pass`).
@group(2) @binding(2) var scene_depth_texture: texture_depth_2d_array;

// The view depth of the opaque scene behind the fragment at `frag_coord` in view `view`: the
// depth is reversed with the far plane at infinity, near / distance.
fn scene_depth(frag_coord: vec4<f32>, view: u32) -> f32 {
    let depth = textureLoad(scene_depth_texture, vec2<i32>(frag_coord.xy), i32(view), 0);
    return frame.time.y / max(depth, 1e-7);
}
#endif

// Additive output: the native renderer adds the colour times its alpha (SrcAlpha, One).
fn additive(rgb: vec3<f32>) -> vec4<f32> {
    return vec4(rgb, 1.0);
}
