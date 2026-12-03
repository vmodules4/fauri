//! Edge lines from geometry, the same on a monitor, in a headset and in both renderers: no
//! screen-space pass, no depth or normal texture, nothing that differs between the eyes.
//!
//! * [`build_edge_mesh`] turns any triangle mesh into an *edge mesh*: vertices welded by
//!   position, then every edge with both ends and both face normals (a boundary: one normal
//!   and a flag), and a crease flag from the mesh's shading normals. Each edge is a quad of four
//!   vertices in the position / normal / UV layout every renderer reads (`pack`).
//! * [`EdgeMaterial`] draws an edge mesh: per edge, the vertex shader keeps a *silhouette* (one
//!   face toward the eye, one away), a *crease* between two faces toward the eye, or a
//!   *boundary* of a face toward the eye, and extrudes it into a line of a fixed pixel width
//!   (scaled with the render target's height, per eye in a headset). Lines move a little
//!   toward the eye and are depth-tested against what is drawn, so hidden edges stay hidden.
//! * [`FillMaterial`]: a flat unlit colour that writes depth, for the surfaces the lines are
//!   tested against.
//! * Both can clip to a [`DiscMask`] in world XZ (with the fill optionally lining its cut), or
//!   fade with the 3D distance from up to two balls ([`Sphere`]): lines dim, fills are cut.
//! * [`ContourMaterial`]: a fill with a line drawn per pixel where the surface turns edge-on
//!   - the unbroken outline of a smooth shape (a character), where silhouette edges zigzag
//!   and break up.
//! * [`EdgeOutline`] on a mesh entity adds the child that draws its edges; edge meshes are
//!   cached per source mesh ([`EdgeMeshes`]).
//! * Skinned meshes work too: the edge mesh carries the joints of its ends, both materials
//!   skin (a skinned variant of each native port), and the lines child shares the entity's
//!   `SkinnedMesh`.
//!
//! Each material is WGSL for Bevy's renderer (embedded) and a port for the native renderer
//! (registered by [`EdgesPlugin`]; a test compiles the ports).
//!
//! ## Against a screen-space edge pass
//!
//! A full-screen pass that runs a Roberts cross over the depth, normal and colour buffers finds
//! edges where those buffers jump. Geometric edges find the same lines differently:
//!
//! * normal jumps become *creases*, decided per edge from the mesh's shading normals with the
//!   threshold converted to an angle ([`EdgeSettings::from_normal_threshold`]: a smooth-shaded
//!   curve has no creases, a hard edge has one);
//! * depth jumps become *silhouettes* and *boundaries*: where an object ends against what is
//!   behind it. A depth pass also marks steep surfaces and two surfaces touching at different
//!   depths without a silhouette between them (an object resting in a hollow); geometry does
//!   not;
//! * there are no colour (luminance) edges: textures and lighting draw no lines;
//! * a line is one width everywhere (the pass gives one to two pixels depending on the
//!   direction), on the outer side of a silhouette and centred on a crease;
//! * where a mask cuts a fill, the pass would see a depth jump: the fill can line its cut
//!   ([`FillMaterial::cut_width_px`]).

mod build;
mod edge_material;
mod fill_material;
mod contour_material;
mod mask;
mod outline;
mod pack;

use bevy::prelude::*;
use eng_graphics_native::NativeMaterialApp;

pub use build::{Edge, find_edges, weld};
pub use edge_material::{EdgeMaterial, EdgeUniform};
pub use fill_material::{FillMaterial, FillUniform};
pub use contour_material::{ContourMaterial, ContourUniform};
pub use mask::{DiscMask, FADE_MIN, Sphere, smoothstep};
pub use outline::{EdgeLines, EdgeMeshes, EdgeOutline, EdgeSettings, HasEdgeLines};
pub use pack::{Skin, build_edge_mesh, edge_mesh, mesh_edges, mesh_skin, pack_skins, unpack_skins, pack_normal, unpack_normal};

/// Registers both materials with Bevy's renderer and the native renderer (when the app has
/// one), and the [`EdgeOutline`] systems.
pub struct EdgesPlugin;

impl Plugin for EdgesPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "shaders/edges.wgsl");
        bevy::asset::embedded_asset!(app, "shaders/fill.wgsl");
        bevy::asset::embedded_asset!(app, "shaders/contour.wgsl");
        app.add_plugins((MaterialPlugin::<EdgeMaterial>::default(), MaterialPlugin::<FillMaterial>::default(), MaterialPlugin::<ContourMaterial>::default()))
            .add_native_material(edge_material::native(false))
            .add_native_material(edge_material::native(true))
            .add_native_material(fill_material::native(false))
            .add_native_material(fill_material::native(true))
            .add_native_material(contour_material::native(false))
            .add_native_material(contour_material::native(true));
        outline::plugin(app);
    }
}

/// The joints and weights at locations 3 and 4, for a skinned mesh (Bevy's mesh pipeline then
/// defines `SKINNED` and binds the joint matrices).
pub(crate) fn skinning_attributes(layout: &bevy::mesh::MeshVertexBufferLayoutRef) -> Vec<bevy::mesh::VertexAttributeDescriptor> {
    if layout.0.contains(Mesh::ATTRIBUTE_JOINT_INDEX) && layout.0.contains(Mesh::ATTRIBUTE_JOINT_WEIGHT) {
        vec![Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(3), Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(4)]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
