// Edge lines (edge_material.rs): each edge of the edge mesh is a quad of four vertices that this
// vertex shader keeps or collapses and extrudes in screen space. The functions below the
// bindings are the same in the native port (native/edges.wgsl).

#import bevy_pbr::{mesh_functions, mesh_view_bindings::view}
#ifdef SKINNED
#import bevy_pbr::skinning
#endif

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

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) other: vec3<f32>,
    @location(2) packed: vec2<f32>,
#ifdef SKINNED
    // Both ends' skins, packed (`pack.rs`).
    @location(3) joint_indices: vec4<u32>,
    @location(4) joint_weights: vec4<f32>,
#endif
}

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

fn edge_cofactor(m: mat4x4<f32>) -> mat3x3<f32> {
    let a = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    return mat3x3<f32>(cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1]));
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
fn edge_vertex(model: mat4x4<f32>, other_model: mat4x4<f32>, position: vec3<f32>, other: vec3<f32>, packed: vec2<f32>,
               clip_from_world: mat4x4<f32>, eye: vec3<f32>, viewport: vec2<f32>, line: vec4<f32>) -> Varyings {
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
    let cofactor = edge_cofactor(model + other_model);
    let n1 = normalize(cofactor * unpack_normal(first & NORMAL_BITS));
    let n2 = normalize(cofactor * unpack_normal(second & NORMAL_BITS));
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
    var ca = clip_from_world * vec4<f32>(eye + (a - eye) * pull, 1.0);
    var cb = clip_from_world * vec4<f32>(eye + (b - eye) * pull, 1.0);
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
        let probe = clip_from_world * vec4<f32>(mid + normalize(inward) * 0.001 * length(to_eye), 1.0);
        let centre = clip_from_world * vec4<f32>(mid, 1.0);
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
fn vertex(v: Vertex) -> Varyings {
#ifdef SKINNED
    let model = skinning::skin_model(own_joints(v.joint_indices), own_weights(v.joint_weights), v.instance_index);
    let other_model = skinning::skin_model(other_joints(v.joint_indices), other_weights(v.joint_weights), v.instance_index);
#else
    let model = mesh_functions::get_world_from_local(v.instance_index);
    let other_model = model;
#endif
    return edge_vertex(model, other_model, v.position, v.other, v.packed, view.clip_from_world, view.world_position, view.viewport.zw, material.line);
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
