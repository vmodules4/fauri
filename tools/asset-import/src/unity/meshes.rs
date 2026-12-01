//! Meshes that scenes reference (`MeshFilter.m_Mesh`, `MeshCollider.m_Mesh`) -> `.glb` files,
//! one per submesh.
//!
//! FBX: Unity's importer writes no name table into these `.meta` files (`fileIdsGeneration: 2`
//! hashes the ids), so an id cannot be looked up. It is resolved by elimination instead: an
//! FBX must hold exactly one mesh, and every reference to that FBX must use one and the same
//! id. When the `.meta` does carry `internalIDToNameTable` entries, the id is looked up there.
//! Anything else fails the import. The geometry goes through the FBX converter (`model.rs`);
//! submesh `i` is the `i`-th material slot that has triangles.
//!
//! Built-in meshes (`unity default resources`) are generated (`builtin.rs`).
//!
//! Skinned meshes (`SkinnedMeshRenderer.m_Mesh`) go through the skinned converter (`skin.rs`):
//! the same geometry plus joints, weights and inverse bind matrices; one FBX, one skinned mesh.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use super::builtin;
use super::project::{Project, file_key};
use super::value::{BUILTIN_GUID, ObjectRef};
use super::yaml::Value;
use crate::model;

/// A mesh asset: the asset path of each submesh's primitive.
#[derive(Debug, Clone)]
pub struct MeshAsset {
    pub submeshes: Vec<String>,
}

struct Fbx {
    mesh: MeshAsset,
    ids: BTreeSet<i64>,
    /// Ids the `.meta` names, with the mesh they name.
    table: HashMap<i64, String>,
    mesh_name: String,
}

/// A skinned mesh asset: per submesh its `.glb` file; the bone names in joint order.
#[derive(Debug, Clone)]
pub struct SkinnedAsset {
    pub files: Vec<String>,
    pub joints: Vec<String>,
}

impl SkinnedAsset {
    pub fn primitive(&self, submesh: usize) -> String {
        primitive(&self.files[submesh])
    }
}

pub struct Meshes<'a> {
    project: &'a Project,
    assets: PathBuf,
    generator: String,
    fbx: HashMap<String, Fbx>,
    skinned: HashMap<String, SkinnedAsset>,
    builtin: HashMap<i64, MeshAsset>,
    /// Manifest lines of everything written.
    pub manifest: String,
}

/// A mesh primitive's asset path.
fn primitive(file: &str) -> String {
    format!("{file}#Mesh0/Primitive0")
}

impl<'a> Meshes<'a> {
    pub fn new(project: &'a Project, assets: &Path, generator: &str) -> Self {
        Self { project, assets: assets.to_path_buf(), generator: generator.to_owned(), fbx: HashMap::new(), skinned: HashMap::new(), builtin: HashMap::new(), manifest: String::new() }
    }

    pub fn resolve(&mut self, reference: &ObjectRef) -> Result<MeshAsset, String> {
        let guid = reference.guid.clone().ok_or("mesh reference without a GUID")?;
        if guid == BUILTIN_GUID {
            return self.builtin(reference.file_id);
        }
        if !self.fbx.contains_key(&guid) {
            let fbx = self.convert(&guid)?;
            self.fbx.insert(guid.clone(), fbx);
        }
        let fbx = self.fbx.get_mut(&guid).unwrap();
        if !fbx.table.is_empty() && fbx.table.get(&reference.file_id).is_none_or(|name| *name != fbx.mesh_name) {
            return Err(format!("{}: mesh id {} is not in its name table", self.project.path(&guid).unwrap_or(&guid), reference.file_id));
        }
        fbx.ids.insert(reference.file_id);
        if fbx.ids.len() > 1 {
            return Err(format!("{}: one mesh, referenced by several ids {:?}", self.project.path(&guid).unwrap_or(&guid), fbx.ids));
        }
        Ok(fbx.mesh.clone())
    }

    /// The skinned mesh a `SkinnedMeshRenderer` names (its FBX holds this one mesh).
    pub fn resolve_skinned(&mut self, reference: &ObjectRef) -> Result<SkinnedAsset, String> {
        let guid = reference.guid.clone().ok_or("mesh reference without a GUID")?;
        if let Some(done) = self.skinned.get(&guid) {
            return Ok(done.clone());
        }
        let (source, scale, folder) = self.source(&guid)?;
        let out = self.assets.join("models").join(&folder);
        let skinned = crate::skin::convert(&self.project.abs(&source), &out, scale, &self.generator).map_err(|error| format!("{source}: {error}"))?;
        self.manifest.push_str(&format!("
[{folder}]  <- {source}  (x{scale}, skinned)
{}", skinned.lines));
        let files = skinned.files.iter().map(|file| format!("models/{folder}/{file}")).collect();
        let asset = SkinnedAsset { files, joints: skinned.joints };
        self.skinned.insert(guid, asset.clone());
        Ok(asset)
    }

    /// An FBX's project path, its import scale and a free folder under `models/`.
    fn source(&self, guid: &str) -> Result<(String, f32, String), String> {
        let source = self.project.path(guid).ok_or_else(|| format!("mesh file {guid} not in the project"))?.to_owned();
        if !source.to_ascii_lowercase().ends_with(".fbx") {
            return Err(format!("{source}: only FBX meshes are converted"));
        }
        let meta = self.project.meta(&source)?;
        let importer = meta.get("ModelImporter").cloned().unwrap_or(Value::Null);
        // Unity scales the vertices by `globalScale` and, with `useFileScale`, by the file's
        // unit (a centimetre file: 0.01).
        let global = importer.path("meshes.globalScale").and_then(Value::f32).unwrap_or(1.0);
        let use_file_scale = importer.path("meshes.useFileScale").and_then(Value::i64).unwrap_or(1) != 0;
        let unit = check_geometry_transform(&self.project.abs(&source))?;
        let scale = global * if use_file_scale { unit } else { 1.0 };
        let mut folder = file_key(&source);
        let taken = |folder: &str| {
            let prefix = format!("models/{folder}/");
            self.fbx.values().any(|other| other.mesh.submeshes.iter().any(|s| s.starts_with(&prefix)))
                || self.skinned.values().any(|other| other.files.iter().any(|s| s.starts_with(&prefix)))
        };
        if taken(&folder) {
            folder = format!("{folder}_{}", &guid[..8]);
        }
        Ok((source, scale, folder))
    }

    fn builtin(&mut self, file_id: i64) -> Result<MeshAsset, String> {
        if let Some(mesh) = self.builtin.get(&file_id) {
            return Ok(mesh.clone());
        }
        let name = builtin::name(file_id).ok_or_else(|| format!("built-in mesh {file_id} is not one the importer generates"))?;
        let file = format!("models/builtin/{name}.glb");
        let path = self.assets.join(&file);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let mesh = builtin::build(name);
        fs::write(&path, mesh.to_glb(&self.generator)).map_err(|e| e.to_string())?;
        self.manifest.push_str(&format!("\n[builtin/{name}]  <- unity default resources {file_id}\n{name}.glb tris={}\n", mesh.triangle_count()));
        let asset = MeshAsset { submeshes: vec![primitive(&file)] };
        self.builtin.insert(file_id, asset.clone());
        Ok(asset)
    }

    fn convert(&mut self, guid: &str) -> Result<Fbx, String> {
        let (source, scale, folder) = self.source(guid)?;
        let meta = self.project.meta(&source)?;
        let importer = meta.get("ModelImporter").cloned().unwrap_or(Value::Null);
        let out = self.assets.join("models").join(&folder);
        let (lines, parts) = model::convert_parts(&self.project.abs(&source), &out, scale, &self.generator).map_err(|error| format!("{source}: {error}"))?;
        let nodes: BTreeSet<&str> = parts.iter().map(|part| part.node.as_str()).collect();
        if nodes.len() != 1 {
            return Err(format!("{source}: {} mesh nodes {nodes:?}; a mesh id cannot be resolved", nodes.len()));
        }
        self.manifest.push_str(&format!("\n[{folder}]  <- {source}  (x{scale})\n{lines}"));
        let mut table = HashMap::new();
        for entry in importer.get("internalIDToNameTable").map(Value::seq).unwrap_or_default() {
            let id = entry.get("first").and_then(|first| first.entries().first().and_then(|(_, id)| id.i64()));
            if let (Some(id), Some(name)) = (id, entry.get("second").and_then(Value::str)) {
                table.insert(id, name.to_owned());
            }
        }
        let mesh_name = parts[0].node.clone();
        let submeshes = parts.iter().map(|part| primitive(&format!("models/{folder}/{}", part.file))).collect();
        Ok(Fbx { mesh: MeshAsset { submeshes }, ids: BTreeSet::new(), table, mesh_name })
    }
}

/// Unity bakes a node's geometric transform (pivot offsets) into its mesh; the converter does
/// not, so a file that has one is refused rather than converted wrong. Returns the file's unit
/// in metres.
fn check_geometry_transform(path: &Path) -> Result<f32, String> {
    let scene = ufbx::load_file(path.to_str().unwrap(), ufbx::LoadOpts::default()).map_err(|error| format!("{error:?}"))?;
    for node in scene.nodes.iter().filter(|node| node.mesh.is_some()) {
        let m = &node.geometry_to_node;
        let identity = [
            (m.m00, 1.0), (m.m01, 0.0), (m.m02, 0.0), (m.m03, 0.0),
            (m.m10, 0.0), (m.m11, 1.0), (m.m12, 0.0), (m.m13, 0.0),
            (m.m20, 0.0), (m.m21, 0.0), (m.m22, 1.0), (m.m23, 0.0),
        ];
        if identity.iter().any(|(value, expected)| (value - expected).abs() > 1e-5) {
            return Err(format!("{}: node {} has a geometric transform", path.display(), node.element.name));
        }
    }
    Ok(if scene.settings.unit_meters > 0.0 { scene.settings.unit_meters as f32 } else { 1.0 })
}
