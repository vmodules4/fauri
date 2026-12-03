// Fill with its contour for the native renderer (port of ../contour.wgsl; `contour_color` is
// the same).

struct ContourMaterial {
    color: vec4<f32>,
    line_color: vec4<f32>,
    line: vec4<f32>,
};

@group(2) @binding(0) var<uniform> material: ContourMaterial;

struct ContourOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

fn contour_color(world: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, viewport_height: f32) -> vec4<f32> {
    let facing = dot(normalize(normal), normalize(eye - world));
    let width = max(material.line.z, material.line.x * viewport_height / material.line.y);
    let step = fwidth(facing);
    // Up to the rim floor (on a coarse mesh the interpolated normals still face the eyes
    // somewhat where the surface ends), but one to 2.5 line widths wide on the screen.
    let on_line = facing < clamp(material.line.w, width * step, 2.5 * width * step);
    return vec4<f32>(select(material.color.rgb, material.line_color.rgb, on_line), 1.0);
}

// Each eye draws its own contour, where the surface ends for it (as a screen-space edge pass
// would: a contour judged from between the eyes lies inside one eye's outline and behind the
// other's, and the two eyes see different lines).
@fragment
fn fragment(in: ContourOut, @builtin(view_index) view: u32) -> @location(0) vec4<f32> {
    return contour_color(in.world, in.normal, frame.eye[view].xyz, frame.viewport.y);
}

fn contour_out(model: mat4x4<f32>, v: VertexIn) -> ContourOut {
    let world = model * vec4<f32>(v.position, 1.0);
    var out: ContourOut;
    out.position = frame.view_proj[v.view] * world;
    out.world = world.xyz;
    out.normal = cofactor(model) * v.normal;
    return out;
}
