// Fill with its contour (contour_material.rs), for both renderers.

#import fauri

struct ContourMaterial {
    color: vec4<f32>,
    line_color: vec4<f32>,
    // width (px), reference height (px), minimum width (px), unused
    line: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: ContourMaterial;

struct ContourOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // The eye this view is drawn for. Each eye of a headset draws its own contour, where the
    // surface ends for it (as a screen-space edge pass would: a contour judged from between
    // the eyes lies inside one eye's outline and behind the other's).
    @location(2) @interpolate(flat) eye: vec3<f32>,
}

// The colour at a world point with normal `normal`: the line where the surface is within the
// line's width (in pixels, through the derivative) of edge-on as seen from `eye`, else the fill.
fn contour_color(world: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, viewport_height: f32) -> vec4<f32> {
    let facing = dot(normalize(normal), normalize(eye - world));
    let width = max(material.line.z, material.line.x * viewport_height / material.line.y);
    let step = fwidth(facing);
    // Up to the rim floor (on a coarse mesh the interpolated normals still face the eyes
    // somewhat where the surface ends), but one to 2.5 line widths wide on the screen.
    let on_line = facing < clamp(material.line.w, width * step, 2.5 * width * step);
    return vec4<f32>(select(material.color.rgb, material.line_color.rgb, on_line), 1.0);
}

@vertex
fn vertex(
    v: fauri::VertexIn,
#ifdef SKINNED
    skin: fauri::SkinIn,
#endif
) -> ContourOut {
#ifdef SKINNED
    let model = fauri::skin_model(v, skin.joint_indices, skin.joint_weights);
#else
    let model = fauri::model(v);
#endif
    let placed = fauri::model_vertex(v, model);
    var out: ContourOut;
    out.position = placed.clip;
    out.world = placed.world;
    out.normal = placed.normal;
    out.eye = fauri::camera_position(v);
    return out;
}

@fragment
fn fragment(in: ContourOut) -> @location(0) vec4<f32> {
    return contour_color(in.world, in.normal, in.eye, fauri::viewport_size().y);
}
