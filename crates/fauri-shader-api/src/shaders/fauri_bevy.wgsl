// The shader API of materials for Bevy's renderer: the `fauri` module a material shader imports
// (`#import fauri`, then `fauri::standard_vertex(v)`, `fauri::time()`...). The same names and
// signatures exist for the native renderer (fauri_native.wgsl; a test compares the two); see
// "Shader API" in engine/README.md.

#define_import_path fauri

#import bevy_pbr::{
    mesh_functions,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{globals, view},
    pbr_functions,
    pbr_types,
    view_transformations::{position_world_to_clip, position_world_to_view, depth_ndc_to_view_z},
}
#ifdef DEPTH_PREPASS
#import bevy_pbr::prepass_utils::prepass_depth
#endif
#ifdef SKINNED
#import bevy_pbr::skinning
#endif

// Texture slots: slot i is the texture at binding 2i + 1 of the material's group and its
// sampler at 2i + 2 (binding 0 holds the parameters).
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var texture0: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var sampler0: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var texture1: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var sampler1: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var texture2: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var sampler2: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(7) var texture3: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var sampler3: sampler;

// Bevy's locations; a mesh without normals or UVs gets its positions there (`api_pipeline`).
struct VertexIn {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

// The model matrix of the drawn object.
fn model(v: VertexIn) -> mat4x4<f32> {
    return mesh_functions::get_world_from_local(v.instance);
}

fn world_to_clip(v: VertexIn, world: vec3<f32>) -> vec4<f32> {
    return position_world_to_clip(world);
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
    out.clip = position_world_to_clip(world.xyz);
    out.world = world.xyz;
    out.normal = normal_matrix(m) * v.normal;
    out.uv = v.uv;
    return out;
}

// Through Bevy's mesh functions: right for mirrored objects too.
fn standard_vertex(v: VertexIn) -> VertexOut {
    let world = mesh_functions::mesh_position_local_to_world(model(v), vec4(v.position, 1.0));
    var out: VertexOut;
    out.clip = position_world_to_clip(world.xyz);
    out.world = world.xyz;
    out.normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance);
    out.uv = v.uv;
    return out;
}

#ifdef SKINNED
// The second vertex input of a skinned mesh (`SKINNED` is defined); Bevy's locations.
struct SkinIn {
    @location(6) joint_indices: vec4<u32>,
    @location(7) joint_weights: vec4<f32>,
}

// The model matrix of a vertex skinned to `joints` with `weights`.
fn skin_model(v: VertexIn, joints: vec4<u32>, weights: vec4<f32>) -> mat4x4<f32> {
    return skinning::skin_model(joints, weights, v.instance);
}
#endif

// Seconds since start.
fn time() -> f32 {
    return globals.time;
}

fn camera_position(v: VertexIn) -> vec3<f32> {
    return view.world_position;
}

fn camera_right(v: VertexIn) -> vec3<f32> {
    return view.world_from_view[0].xyz;
}

fn camera_up(v: VertexIn) -> vec3<f32> {
    return view.world_from_view[1].xyz;
}

// The size of the view's render target (pixels).
fn viewport_size() -> vec2<f32> {
    return view.viewport.zw;
}

// The diffuse light at `world` on a surface with unit normal `n`, `frag_coord` being the
// fragment's position (it finds the point lights' cluster): Bevy's lighting of a white, fully
// rough, non-metallic surface with no specular reflection - the diffuse light the native
// renderer computes too (Lambert there) - with shadows. It multiplies the diffuse colour.
fn diffuse_light(n: vec3<f32>, world: vec3<f32>, frag_coord: vec4<f32>) -> vec3<f32> {
    var input = pbr_types::pbr_input_new();
    input.frag_coord = frag_coord;
    input.world_position = vec4(world, 1.0);
    input.world_normal = n;
    input.N = n;
    input.V = pbr_functions::calculate_view(input.world_position, false);
    input.material.base_color = vec4(1.0);
    input.material.metallic = 0.0;
    input.material.perceptual_roughness = 1.0;
    input.material.reflectance = vec3(0.0);
    input.flags = MESH_FLAGS_SHADOW_RECEIVER_BIT;
    return pbr_functions::apply_pbr_lighting(input).rgb;
}

// Which view the vertex is drawn for: one here (the native renderer draws both eyes at once).
fn view_index(v: VertexIn) -> u32 {
    return 0u;
}

// The distance along the view direction from the camera to `world` (`view`: `view_index`).
fn view_depth(world: vec3<f32>, view: u32) -> f32 {
    return -position_world_to_view(world).z;
}

#ifdef DEPTH_PREPASS
// The view depth of the opaque scene behind the fragment (`FAURI_SCENE_DEPTH` is defined).
fn scene_depth(frag_coord: vec4<f32>, view: u32) -> f32 {
    return -depth_ndc_to_view_z(prepass_depth(frag_coord, 0u));
}
#endif

// Additive output: Bevy blends premultiplied colour (One, OneMinusSrcAlpha), so alpha is 0.
fn additive(rgb: vec3<f32>) -> vec4<f32> {
    return vec4(rgb, 0.0);
}
