//! `.glb` files exported from Blender -> Jackdaw scenes (`.bsn`), with their meshes, materials
//! and textures (list section `blender`, see `config_blender.rs`). glTF is Y up and right
//! handed like Bevy: nodes keep their transforms as they are.
//!
//! * `types`: Skein's component values -> BSN text by the game's type registry
//!   (`registry.json` beside the list); a component of a type it does not hold is an error;
//! * `mesh`: primitives -> geometry-only `.glb` files; `material`: materials and textures,
//!   `shader_material`: a material's shader component -> a `ShaderMaterial` file; `nodes`: a
//!   material made of Blender's shader nodes -> a generated shader and its material file;
//! * `node`: one node -> entities.

pub mod material;
pub mod mesh;
pub mod node;
pub mod nodes;
pub mod shader_material;
pub mod types;

use std::path::{Path, PathBuf};

use crate::config_blender::{BlenderImport, BlenderJob};
use crate::unity::import::Report;
use crate::unity::writer::Writer;

/// What one conversion needs while it walks the nodes.
pub struct Job<'a> {
    pub document: &'a gltf::Document,
    pub blob: Vec<u8>,
    pub assets: PathBuf,
    pub types: types::Types,
    pub writer: Writer,
    pub meshes: mesh::Meshes,
    pub materials: material::Materials,
    pub report: Report,
}

/// Runs the `blender` section, or only the job of source `only`; sources are relative to `base`
/// (the import list's folder). `others`: the files other sources make (`crate::outputs`).
pub fn run(config: &BlenderImport, base: &Path, assets: &Path, generator: &str, only: Option<&str>, others: Option<&Path>) -> Result<Report, String> {
    let mut report = Report::default();
    let same = |job: &&BlenderJob| only.is_none_or(|source| Path::new(source) == Path::new(&job.source));
    let all = config.jobs(base);
    let jobs: Vec<&BlenderJob> = all.iter().filter(same).collect();
    if let (Some(source), true) = (only, jobs.is_empty()) {
        return Err(format!("{source} is not in the list's `blender` section"));
    }
    for job in jobs {
        let one = convert(job, base, assets, generator, others).map_err(|error| format!("{}: {error}", job.source))?;
        report.scenes += 1;
        report.entities += one.entities;
        report.materials += one.materials;
        report.notes.extend(one.notes);
        println!("converted {} -> {}", job.source, job.target);
    }
    Ok(report)
}

fn convert(job: &BlenderJob, base: &Path, assets: &Path, generator: &str, others: Option<&Path>) -> Result<Report, String> {
    let source = base.join(&job.source);
    let bytes = std::fs::read(&source).map_err(|error| error.to_string())?;
    let gltf = gltf::Gltf::from_slice(&bytes).map_err(|error| error.to_string())?;
    let scene = gltf.default_scene().or_else(|| gltf.scenes().next()).ok_or("no scene")?;
    let types = types::Types::load(&base.join(types::REGISTRY))?;
    let mut work = Job {
        document: &gltf.document,
        blob: gltf.blob.clone().unwrap_or_default(),
        assets: assets.to_path_buf(),
        types,
        writer: Writer::new(assets),
        meshes: mesh::Meshes::new(generator),
        materials: material::Materials::new(base),
        report: Report::default(),
    };
    if let Some(others) = others {
        work.writer.outputs.others_from(others)?;
    }
    let nodes: Vec<gltf::Node> = scene.nodes().collect();
    if job.prefab && nodes.len() != 1 {
        return Err(format!("a prefab has one root, this has {}", nodes.len()));
    }
    let mut roots = Vec::new();
    for node in nodes {
        roots.push(node::spawn(&mut work, node, None)?);
    }
    if job.prefab {
        let world = work.writer.world();
        world.entity_mut(roots[0]).insert(jackdaw_prefab::Prefab);
        for (index, entity) in crate::unity::import::collect_descendants(world, roots[0]).into_iter().enumerate() {
            world.entity_mut(entity).insert(jackdaw_prefab::PrefabEntityId(index as u32 + 1));
        }
    }
    work.writer.scene(&job.target, &roots)?;
    for file in work.writer.outputs.made() {
        println!("MADE {file}");
    }
    work.report.notes.append(&mut work.materials.notes);
    Ok(work.report)
}
