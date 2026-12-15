//! A Blender material made of shader nodes -> a shader of the engine's API, generated here,
//! and an `eng_material::ShaderMaterial` file that uses it. The add-on writes the nodes that
//! reach the material's surface into its extras (`eng_nodes`, `engine_export/nodes.py`) when
//! the surface is not a Principled BSDF and the material has no shader of the game's own.
//!
//! * The shader is named by what it draws (`shaders/nodes/<hash>.wgsl`): materials of the same
//!   nodes share one. Numbers typed into the nodes are constants of it (`emit`, `values`,
//!   `ops`); what does not change over a surface is computed once a vertex.
//! * The material's parameters are its Value and RGB nodes, named by their labels: changing
//!   one changes the material's file, not the shader.
//! * Its textures are the images of its Image Texture nodes, four at most; an image outside
//!   the assets folder is copied to `textures/`. One inside it is made by this source too, as
//!   it is: often the import itself put it there (a material that was a Principled BSDF), and a
//!   file no source makes any more is deleted.
//! * How it is blended follows from its surface (`surface`): opaque, blended or added.
//! * A node this cannot draw stops the import, named as its maker named it.

mod emit;
mod graph;
mod ops;
mod surface;
mod values;
#[cfg(test)]
mod tests;

use std::path::Path;

use crate::common::MaterialRef;
use crate::writer::Writer;

/// The key of a material's extras that holds its nodes.
pub use eng_contract::NODES_KEY as EXTRA;
// Where the generated shaders go, below the assets folder.
use eng_contract::NODE_SHADERS as FOLDER;

/// What a graph becomes: the shader's text, the material's state, its parameters by name and
/// its image files by slot.
pub struct Made {
    pub shader: String,
    pub blend: surface::Blend,
    pub cull: bool,
    pub params: Vec<(String, Vec<f64>)>,
    pub images: Vec<String>,
}

/// Generates the shader of the nodes in `json`.
pub fn generate(json: &str) -> Result<Made, String> {
    let graph: graph::Graph = serde_json::from_str(json).map_err(|error| format!("its nodes cannot be read ({error}): update the add-on"))?;
    let mut make = emit::Gen::new(&graph);
    let built = surface::build(&graph, &mut make)?;
    let bytes: usize = make.params.iter().map(|param| if param.values.len() == 4 { 16 } else { 4 }).sum();
    if bytes > 256 {
        return Err(format!("has {} Value and RGB nodes, more than a material's parameters hold (256 bytes: a colour takes 16, a number 4)", make.params.len()));
    }
    let mut params: Vec<(String, Vec<f64>)> = make.params.into_iter().map(|param| (param.name, param.values)).collect();
    params.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Made { shader: built.shader, blend: built.blend, cull: graph.cull, params, images: make.images })
}

/// Writes the shader and the material file of material `name`; `base`: the game's folder,
/// which the graph's images are named from.
pub fn convert(name: &str, json: &str, writer: &mut Writer, assets: &Path, base: &Path) -> Result<MaterialRef, String> {
    let made = generate(json)?;
    let shader = format!("{FOLDER}/{:016x}.wgsl", hash(&made.shader));
    writer.write(&shader, &made.shader)?;
    let textures = made.images.iter().map(|file| image(&base.join(file), assets, writer)).collect::<Result<Vec<_>, _>>()?;
    let state = super::shader_material::State {
        blend: match made.blend {
            surface::Blend::Opaque => "Opaque",
            surface::Blend::Mixed => "Blend",
            surface::Blend::Added => "Add",
        },
        cull: if made.cull { "Back" } else { "None" },
        depth_write: made.blend == surface::Blend::Opaque,
        order: 0.0,
    };
    let slots: Vec<(usize, &str)> = textures.iter().enumerate().map(|(slot, path)| (slot, path.as_str())).collect();
    let file = format!("materials/{name}.bsn");
    writer.write(&file, &super::shader_material::text(name, &shader, &state, &made.params, &slots))?;
    Ok(MaterialRef::Custom(super::shader_material::MATERIAL.into(), file))
}

/// The image as a path below the assets folder: its own when it lies there (kept as one of this
/// source's files), else a copy of it under `textures/`.
fn image(path: &Path, assets: &Path, writer: &mut Writer) -> Result<String, String> {
    let file = path.display();
    let below = |root: &Path, path: &Path| path.strip_prefix(root).ok().map(|rest| rest.to_string_lossy().replace('\\', "/"));
    if let Some(found) = below(assets, path).or_else(|| below(&assets.canonicalize().ok()?, &path.canonicalize().ok()?)) {
        writer.outputs.output(&found, true, Vec::new)?;
        return Ok(found);
    }
    let bytes = std::fs::read(path).map_err(|error| format!("image {file}: {error}"))?;
    let name = path.file_name().ok_or_else(|| format!("image {file}: not a file"))?.to_string_lossy();
    let target = format!("textures/{name}");
    writer.outputs.bytes(&target, &bytes)?;
    Ok(target)
}

/// FNV-1a: the same number on every machine and build.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}
