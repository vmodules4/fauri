//! Runs the `unity` section of an import list: clips first (scenes name them), then each
//! scene / prefab, converting the meshes, materials and textures they use on the way, and
//! reports counts, everything skipped and why. Any reference that cannot be resolved fails
//! the import.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use eng_scene::SceneLighting;
use jackdaw_bsn::BsnPatch;

use super::graph::{UnityFile, class};
use super::material::{UnityMaterial, linear_color};
use super::meshes::Meshes;
use super::project::{Project, file_key};
use super::textures::Textures;
use super::writer::{Writer, parse_component};
use super::{anim, custom_material, gradient_sky, node, prefab, std_material};
use crate::config_unity::{SceneJob, UnityImport, When};

#[derive(Default)]
pub struct Report {
    pub scenes: usize,
    pub entities: usize,
    pub materials: usize,
    pub clips: usize,
    pub skipped: Vec<String>,
    pub notes: Vec<String>,
    /// Component types left out, with how many.
    pub ignored: BTreeMap<String, usize>,
}

#[derive(Clone)]
pub enum MaterialRef {
    Standard(Handle<StandardMaterial>),
    /// The game's material type and its file.
    Custom(String, String),
}

/// A converted clip: its glTF asset path, length in seconds and whether it loops.
#[derive(Clone, Debug)]
pub struct Clip {
    pub target: String,
    pub length: f32,
    pub looping: bool,
}

pub struct Importer<'a> {
    pub project: &'a Project,
    assets: PathBuf,
    pub config: &'a UnityImport,
    pub meshes: Meshes<'a>,
    pub textures: Textures<'a>,
    pub writer: Writer,
    materials: HashMap<String, MaterialRef>,
    material_files: Vec<String>,
    /// Converted clips by GUID of the `.anim`.
    pub clips: HashMap<String, Clip>,
    /// Patches the import list adds, by script GUID / layer / name.
    pub scripts: HashMap<String, Vec<BsnPatch>>,
    pub layers: HashMap<u32, Vec<BsnPatch>>,
    pub names: HashMap<String, Vec<BsnPatch>>,
    pub report: Report,
}

/// `owned`: targets the `blender` section writes, left alone here.
pub fn run(config: &UnityImport, project: &Project, assets: &Path, generator: &str, owned: &[String]) -> Result<(Report, String), String> {
    let mut importer = Importer {
        project,
        assets: assets.to_path_buf(),
        config,
        meshes: Meshes::new(project, assets, generator),
        textures: Textures::new(project, assets, config.max_texture_size),
        writer: Writer::new(assets),
        materials: HashMap::new(),
        material_files: Vec::new(),
        clips: HashMap::new(),
        scripts: HashMap::new(),
        layers: HashMap::new(),
        names: HashMap::new(),
        report: Report::default(),
    };
    for rule in &config.components {
        let patches = rule.insert.iter().map(|text| parse_component(text)).collect::<Result<Vec<_>, _>>()?;
        match &rule.when {
            When::Script(path) => {
                let guid = project.guid_of(path).ok_or_else(|| format!("script {path} not in the project"))?;
                importer.scripts.entry(guid).or_default().extend(patches);
            }
            When::Layer(layer) => importer.layers.entry(*layer).or_default().extend(patches),
            When::Name(name) => importer.names.entry(name.clone()).or_default().extend(patches),
        }
    }
    for job in &config.clips {
        let docs = project.documents(&job.source)?;
        let clip = docs.iter().find(|doc| doc.class_id == 74).ok_or_else(|| format!("{}: no AnimationClip", job.source))?;
        let (bytes, notes) = anim::convert(&clip.body, &file_key(&job.source), generator)?;
        let path = assets.join(&job.target);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        importer.report.notes.extend(notes);
        importer.report.clips += 1;
        let guid = project.guid_of(&job.source).ok_or_else(|| format!("{}: no GUID", job.source))?;
        let settings = |key: &str| clip.body.path(&format!("m_AnimationClipSettings.{key}")).and_then(super::yaml::Value::f32).unwrap_or(0.0);
        let length = (settings("m_StopTime") - settings("m_StartTime")).max(0.0);
        importer.clips.insert(guid, Clip { target: job.target.clone(), length, looping: settings("m_LoopTime") != 0.0 });
    }
    for job in &config.scenes {
        if owned.contains(&job.target) {
            importer.report.skipped.push(format!("{}: made in Blender (list section `blender`)", job.target));
            continue;
        }
        importer.scene(job).map_err(|error| format!("{}: {error}", job.source))?;
    }
    let manifest = std::mem::take(&mut importer.meshes.manifest);
    Ok((importer.report, manifest))
}

impl Importer<'_> {
    fn scene(&mut self, job: &SceneJob) -> Result<(), String> {
        let docs = prefab::expand(self.project, self.project.documents(&job.source)?, 0)?;
        let file = UnityFile::new(docs);
        let nodes = file.roots()?;
        if job.prefab && nodes.len() != 1 {
            return Err(format!("a prefab has one root, this has {}", nodes.len()));
        }
        let mut roots = Vec::new();
        for root in &nodes {
            if let Some(entity) = node::spawn(self, &file, root, None, job)? {
                roots.push(entity);
            }
        }
        if job.prefab {
            let root = *roots.first().ok_or("the prefab's root was left out")?;
            let world = self.writer.world();
            world.entity_mut(root).insert(jackdaw_prefab::Prefab);
            for (index, entity) in collect_descendants(world, root).into_iter().enumerate() {
                world.entity_mut(entity).insert(jackdaw_prefab::PrefabEntityId(index as u32 + 1));
            }
        } else if let Some(settings) = file.first_of(class::RENDER_SETTINGS) {
            let lighting = self.lighting(&settings.body.clone(), &job.target)?;
            roots.push(self.writer.world().spawn((Name::new("RenderSettings"), Transform::IDENTITY, Visibility::Inherited, lighting)).id());
            self.report.entities += 1;
        }
        self.writer.scene(&job.target, &roots)?;
        self.report.scenes += 1;
        Ok(())
    }

    /// Flat ambient light and the baked sky of a scene's `RenderSettings`.
    fn lighting(&mut self, settings: &super::yaml::Value, target: &str) -> Result<SceneLighting, String> {
        let mode = settings.get("m_AmbientMode").and_then(|v| v.i64()).unwrap_or(0);
        if mode != 3 {
            self.report.notes.push(format!("{target}: ambient mode {mode} approximated by its sky colour"));
        }
        let intensity = settings.get("m_AmbientIntensity").and_then(|v| v.f32()).unwrap_or(1.0);
        let [r, g, b, _] = linear_color(settings.get("m_AmbientSkyColor").map(|v| v.color()).unwrap_or([0.2; 4]));
        let mut lighting = SceneLighting { ambient: LinearRgba::rgb(r * intensity, g * intensity, b * intensity), sky: String::new(), sky_brightness: 1.0 };
        let skybox = settings.get("m_SkyboxMaterial").and_then(|v| v.object_ref()).and_then(|r| r.guid);
        if let Some(guid) = skybox {
            let material = UnityMaterial::load(self.project, &guid)?;
            match &self.config.gradient_sky {
                Some(sky) if sky.shader == material.shader => {
                    let file = format!("textures/{}_sky.png", file_key(target));
                    gradient_sky::bake(self.project, &material, sky, &self.assets.join(&file))?;
                    lighting.sky = file;
                }
                _ => self.report.notes.push(format!("{target}: skybox shader {:?} not converted", material.shader)),
            }
        }
        Ok(lighting)
    }

    /// The converted material with this GUID (converted on first use).
    pub fn material(&mut self, guid: &str) -> Result<MaterialRef, String> {
        if let Some(done) = self.materials.get(guid) {
            return Ok(done.clone());
        }
        let unity = UnityMaterial::load(self.project, guid)?;
        let mut file = format!("materials/{}.bsn", file_key(&unity.source));
        if self.material_files.contains(&file) {
            file = format!("materials/{}_{}.bsn", file_key(&unity.source), &guid[..8]);
        }
        let converted = if std_material::is_urp(&unity.shader) {
            let server = self.writer.world().resource::<AssetServer>().clone();
            let (material, warnings) = std_material::convert(&unity, &mut self.textures, &server)?;
            self.report.notes.extend(warnings);
            MaterialRef::Standard(self.writer.standard_material(&file, material)?)
        } else if let Some(map) = self.config.shaders.iter().find(|map| map.shader == unity.shader) {
            let text = custom_material::write(&unity, map, &mut self.textures)?;
            self.writer.write(&file, &text)?;
            MaterialRef::Custom(custom_material::MATERIAL.to_owned(), file.clone())
        } else {
            return Err(format!("{}: shader {:?} is neither URP Lit / Unlit nor mapped in `shaders`", unity.source, unity.shader));
        };
        self.material_files.push(file);
        self.report.materials += 1;
        self.materials.insert(guid.to_owned(), converted.clone());
        Ok(converted)
    }
}

pub(crate) fn collect_descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut stack: Vec<Entity> = world.get::<Children>(root).map(|c| c.iter().rev().collect()).unwrap_or_default();
    while let Some(entity) = stack.pop() {
        out.push(entity);
        stack.extend(world.get::<Children>(entity).map(|c| c.iter().rev().collect::<Vec<_>>()).unwrap_or_default());
    }
    out
}
