// Interface of the native renderer for materials with their own shaders (see custom.rs),
// prepended to each of them.

struct Frame {
    view_proj: array<mat4x4<f32>, 2>,
    inverse_view_proj: array<mat4x4<f32>, 2>,
    eye: array<vec4<f32>, 2>,
    light_dir: array<vec4<f32>, 2>,
    light_color: array<vec4<f32>, 2>,
    ambient: vec4<f32>,
    // Render target size per eye (xy).
    viewport: vec4<f32>,
};

struct Draw {
    model: mat4x4<f32>,
    unused: array<vec4<f32>, 3>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var material_texture: texture_2d<f32>;
@group(1) @binding(2) var material_sampler: sampler;
var<immediate> draw: Draw;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(view_index) view: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

// The inverse transpose up to scale (right for non-uniform scaling too).
fn cofactor(m: mat4x4<f32>) -> mat3x3<f32> {
    let a = mat3x3(m[0].xyz, m[1].xyz, m[2].xyz);
    return mat3x3(cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1]));
}

fn standard_vertex(v: VertexIn) -> VertexOut {
    let world = draw.model * vec4(v.position, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    out.normal = cofactor(draw.model) * v.normal;
    out.uv = v.uv;
    return out;
}
