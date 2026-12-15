// Edge lines (edge_material.rs), for both renderers: each edge of the edge mesh is a quad of
// four vertices that this vertex shader keeps or collapses and extrudes in screen space. An
// edge vertex is laid out as a mesh vertex (`pack.rs`): its position, the other end in the
// normal, the packed faces in the UV, both ends' skins in the joints.

#import fauri

struct EdgeMaterial {
    color: vec4<f32>,
    // width (px), reference height (px), minimum width (px), depth pull (fraction)
    line: vec4<f32>,
    // centre x, centre z, radius, power
    mask_disc: vec4<f32>,
    // remap min, remap max, cutoff, enabled
    mask_shape: vec4<f32>,
    // second disc: centre x, centre z, radius, unused
    mask_second: vec4<f32>,
    // balls: height, second height, 1 for balls, inner fraction
    mask_sphere: vec4<f32>,
    // x: 1 to draw silhouettes
    options: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: EdgeMaterial;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
}

const SIDE: u32 = 4194304u;
const AT_A: u32 = 8388608u;
const BOUNDARY: u32 = 4194304u;
const CREASE: u32 = 8388608u;
const NORMAL_BITS: u32 = 4194303u;

fn unpack_normal(packed: u32) -> vec3<f32> {
    let x = f32(packed & 2047u) / 2047.0 * 2.0 - 1.0;
    let y = f32((packed >> 11u) & 2047u) / 2047.0 * 2.0 - 1.0;
    var n = vec3<f32>(x, y, 1.0 - abs(x) - abs(y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

// The two skins packed into a skinned edge vertex (`pack.rs`): this end's joints in the low
// bytes, the other end's in the high bytes; 12-bit weights, this end's below the other's.
fn own_joints(joints: vec4<u32>) -> vec4<u32> {
    return joints & vec4<u32>(255u);
}

fn other_joints(joints: vec4<u32>) -> vec4<u32> {
    return joints >> vec4<u32>(8u);
}

fn own_weights(weights: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(vec4<u32>(weights) & vec4<u32>(4095u)) / 4095.0;
}

fn other_weights(weights: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(vec4<u32>(weights) >> vec4<u32>(12u)) / 4095.0;
}

fn disc_value(xz: vec2<f32>, disc: vec4<f32>, shape: vec4<f32>) -> f32 {
    let shaped = pow(distance(xz, disc.xy) / max(disc.z, 1e-5), disc.w);
    let inside = select(0.0, 1.0, shaped <= 1.0 && disc.z >= 1e-5);
    let t = clamp((shaped - shape.x) / (shape.y - shape.x), 0.0, 1.0);
    return inside * t * t * (3.0 - 2.0 * t);
}

// The larger of the two discs' values (the second shares the first's power).
fn mask_value(xz: vec2<f32>, disc: vec4<f32>, shape: vec4<f32>, second: vec4<f32>) -> f32 {
    return max(disc_value(xz, disc, shape), disc_value(xz, vec4<f32>(second.xyz, disc.w), shape));
}

// A ball's fade at a world point: full within inner * radius of its centre, none beyond the
// radius (disc: centre x, centre z, radius).
fn ball_fade(world: vec3<f32>, disc: vec4<f32>, height: f32, inner: f32) -> f32 {
    if disc.z < 1e-5 {
        return 0.0;
    }
    let distance = length(world - vec3<f32>(disc.x, height, disc.y));
    return 1.0 - smoothstep(inner * disc.z, disc.z, distance);
}

// How strongly a world point is drawn: 1 when the mask is off, the discs' cut as 0 or 1, or
// the balls' fade (sphere: height, second height, 1 for balls, inner).
fn mask_fade(world: vec3<f32>, disc: vec4<f32>, shape: vec4<f32>, second: vec4<f32>, sphere: vec4<f32>) -> f32 {
    if shape.w < 0.5 {
        return 1.0;
    }
    if sphere.z > 0.5 {
        return max(ball_fade(world, disc, sphere.x, sphere.w), ball_fade(world, second, sphere.y, sphere.w));
    }
    return select(0.0, 1.0, mask_value(world.xz, disc, shape, second) >= shape.z);
}

// Clip position of one vertex of an edge quad, and its unpulled world position.
// `model` places this end, `other_model` the other end (both the entity's transform for an
// unskinned mesh, each end's skin for a skinned one): both ends of a quad compute the same edge.
fn edge_vertex(v: fauri::VertexIn, model: mat4x4<f32>, other_model: mat4x4<f32>) -> Varyings {
    let position = v.position;
    let other = v.normal;
    let packed = v.uv;
    let eye = fauri::camera_position(v);
    let viewport = fauri::viewport_size();
    let line = material.line;
    // Exact: these are integers below 2^24 (adding 0.5 would round odd ones above 2^23).
    let first = u32(packed.x);
    let second = u32(packed.y);
    let at_a = (first & AT_A) != 0u;
    let side = (first & SIDE) != 0u;
    let boundary = (second & BOUNDARY) != 0u;
    let crease = (second & CREASE) != 0u;
    let this_end = (model * vec4<f32>(position, 1.0)).xyz;
    let other_end = (other_model * vec4<f32>(other, 1.0)).xyz;
    let a = select(other_end, this_end, at_a);
    let b = select(this_end, other_end, at_a);
    // The faces turn with the mean of the ends' skins (the same sum at both ends).
    let turn = fauri::normal_matrix(model + other_model);
    let n1 = normalize(turn * unpack_normal(first & NORMAL_BITS));
    let n2 = normalize(turn * unpack_normal(second & NORMAL_BITS));
    let mid = 0.5 * (a + b);
    let to_eye = eye - mid;
    let front1 = dot(n1, to_eye) > 0.0;
    let front2 = dot(n2, to_eye) > 0.0;
    let silhouette = !boundary && front1 != front2 && material.options.x > 0.5;
    let keep = select(silhouette || (crease && front1 && front2), front1, boundary);

    var out: Varyings;
    out.world = this_end;
    out.position = vec4<f32>(2.0, 2.0, 0.5, 1.0);
    let pull = 1.0 - line.w;
    var ca = fauri::world_to_clip(v, eye + (a - eye) * pull);
    var cb = fauri::world_to_clip(v, eye + (b - eye) * pull);
    let near = 1e-4;
    if ca.w < near && cb.w < near {
        return out;
    }
    if ca.w < near {
        ca = mix(ca, cb, (near - ca.w) / (cb.w - ca.w));
    }
    if cb.w < near {
        cb = mix(cb, ca, (near - cb.w) / (ca.w - cb.w));
    }
    // A dropped edge collapses onto this end's point (both ends drop it together: no area).
    if !keep {
        out.position = select(cb, ca, at_a);
        return out;
    }
    let half_size = viewport * 0.5;
    let sa = ca.xy / ca.w * half_size;
    let sb = cb.xy / cb.w * half_size;
    let length_px = length(sb - sa);
    let dir = select(vec2<f32>(1.0, 0.0), (sb - sa) / length_px, length_px > 1e-6);
    let perp = vec2<f32>(-dir.y, dir.x);
    let width = max(line.z, line.x * viewport.y / line.y);
    var offset = perp * select(-0.5, 0.5, side) * width;
    if silhouette || boundary {
        // On the side away from the face toward the eye.
        let inward = select(-cross(n2, b - a), cross(n1, b - a), front1);
        let probe = fauri::world_to_clip(v, mid + normalize(inward) * 0.001 * length(to_eye));
        let centre = fauri::world_to_clip(v, mid);
        let into_face = (probe.xy / probe.w - centre.xy / centre.w) * half_size;
        let outward = select(1.0, -1.0, dot(perp, into_face) > 0.0);
        offset = perp * outward * select(0.0, width, side);
    }
    let cap = dir * (width * 0.5) * select(1.0, -1.0, at_a);
    let c = select(cb, ca, at_a);
    out.position = vec4<f32>(c.xy + (offset + cap) / half_size * c.w, c.zw);
    return out;
}

@vertex
fn vertex(
    v: fauri::VertexIn,
#ifdef SKINNED
    skin: fauri::SkinIn,
#endif
) -> Varyings {
#ifdef SKINNED
    let model = fauri::skin_model(v, own_joints(skin.joint_indices), own_weights(skin.joint_weights));
    let other_model = fauri::skin_model(v, other_joints(skin.joint_indices), other_weights(skin.joint_weights));
#else
    let model = fauri::model(v);
    let other_model = model;
#endif
    return edge_vertex(v, model, other_model);
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let fade = mask_fade(in.world, material.mask_disc, material.mask_shape, material.mask_second, material.mask_sphere);
    if fade < 1.0 / 255.0 {
        discard;
    }
    // Dimmed toward black: the lines are opaque, drawn on the Blind's black.
    return vec4<f32>(material.color.rgb * fade, material.color.a);
}
