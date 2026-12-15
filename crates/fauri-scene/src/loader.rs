//! Asset loaders for `.bsn` files: scenes / prefabs as text, material files as
//! `StandardMaterial`. Both read through the asset server, never the file system directly.

use std::any::TypeId;
use std::path::Path;

use bevy::asset::{AssetLoader, LoadContext, RenderAssetUsages, io::Reader};
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use bevy::reflect::{FromReflect, TypeRegistryArc};
use jackdaw_bsn::{BsnApplyAssets, BsnValue, SceneBsnAst};

/// A scene or prefab file: its text (parsed again on every spawn - the parsed document owns a
/// `World` and cannot live in an asset) and the prefab files it instances, loaded with it.
#[derive(Asset, TypePath, Debug)]
pub struct SceneFile {
    pub(crate) text: String,
    /// The prefabs its `IsA`s name, by the key [`isa_key`] gives them.
    #[dependency]
    pub(crate) prefabs: Vec<Handle<SceneFile>>,
    pub(crate) prefab_keys: Vec<String>,
}

impl SceneFile {
    /// A scene made in code from `.bsn` text (an editor's preview): no prefab instances.
    pub fn from_text(text: impl Into<String>) -> Self {
        Self { text: text.into(), prefabs: Vec::new(), prefab_keys: Vec::new() }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BsnFileError {
    #[error("cannot read: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Parse(String),
}

/// Where an `IsA.source` points, as an asset path. Jackdaw saves sources relative to the assets
/// folder; files written before that spell them relative to their own folder (`../x`).
pub(crate) fn isa_key(source: &Path, document_dir: &Path) -> String {
    let source = source.to_string_lossy().replace('\\', "/");
    let joined = if source.starts_with("./") || source.starts_with("../") {
        format!("{}/{source}", document_dir.to_string_lossy().replace('\\', "/"))
    } else {
        source
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The `IsA` instances of a document: (node, asset key of its prefab).
pub(crate) fn instances(ast: &SceneBsnAst, document_dir: &Path) -> Vec<(Entity, String)> {
    ast.entities_with_component(jackdaw_prefab::ISA_TYPE)
        .into_iter()
        .filter_map(|node| Some((node, isa_key(&jackdaw_prefab::read_isa_source(ast, node)?, document_dir))))
        .collect()
}

async fn read_text(reader: &mut dyn Reader, path: &Path) -> Result<String, BsnFileError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    jackdaw_bsn::document_text_from_bytes(&bytes, path).map_err(|error| BsnFileError::Parse(error.to_string()))
}

#[derive(Default, TypePath)]
pub(crate) struct SceneFileLoader;

impl AssetLoader for SceneFileLoader {
    type Asset = SceneFile;
    type Settings = ();
    type Error = BsnFileError;

    async fn load(&self, reader: &mut dyn Reader, _: &Self::Settings, context: &mut LoadContext<'_>) -> Result<SceneFile, BsnFileError> {
        let path = context.path().path().to_path_buf();
        let text = read_text(reader, &path).await?;
        let ast = jackdaw_bsn::parse_bsn_text(&text).map_err(|error| BsnFileError::Parse(error.to_string()))?;
        let dir = path.parent().unwrap_or(Path::new(""));
        let mut prefab_keys: Vec<String> = instances(&ast, dir).into_iter().map(|(_, key)| key).collect();
        prefab_keys.sort();
        prefab_keys.dedup();
        let prefabs = prefab_keys.iter().map(|key| context.load::<SceneFile>(key.clone())).collect();
        Ok(SceneFile { text, prefabs, prefab_keys })
    }

    fn extensions(&self) -> &[&str] {
        &["bsn", "bsb"]
    }
}

/// Every string a value holds (for a material: its texture paths).
fn strings(value: &BsnValue) -> Vec<&str> {
    match value {
        BsnValue::String(text) => vec![text.as_str()],
        BsnValue::Struct(data) => data.fields.0.iter().flat_map(|field| strings(&field.value)).collect(),
        BsnValue::TupleStruct(data) => data.values.iter().flat_map(strings).collect(),
        BsnValue::List(values) => values.iter().flat_map(strings).collect(),
        BsnValue::Map(pairs) => pairs.iter().flat_map(|(key, value)| strings(key).into_iter().chain(strings(value))).collect(),
        _ => Vec::new(),
    }
}

/// Whether a path names an image (a material's other paths, a shader say, are not textures).
fn is_image(path: &str) -> bool {
    let extension = Path::new(path).extension().and_then(|extension| extension.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "ktx2" | "dds" | "tga" | "bmp" | "hdr" | "exr" | "webp" | "basis" | "qoi")
}

/// A Jackdaw material file (`// jackdaw asset <type path of M>`), loaded as `M`.
#[derive(TypePath)]
pub(crate) struct MaterialFileLoader<M: TypePath> {
    registry: TypeRegistryArc,
    server: AssetServer,
    /// Runs on every loaded material.
    fixup: fn(&mut M),
}

impl<M: Asset + FromReflect + TypePath> MaterialFileLoader<M> {
    pub(crate) fn new(world: &World, fixup: fn(&mut M)) -> Self {
        Self { registry: world.resource::<AppTypeRegistry>().0.clone(), server: world.resource::<AssetServer>().clone(), fixup }
    }
}

impl<M: Asset + FromReflect + TypePath> AssetLoader for MaterialFileLoader<M> {
    type Asset = M;
    type Settings = ();
    type Error = BsnFileError;

    async fn load(&self, reader: &mut dyn Reader, _: &Self::Settings, context: &mut LoadContext<'_>) -> Result<M, BsnFileError> {
        let path = context.path().path().to_path_buf();
        let text = read_text(reader, &path).await?;
        let ast = jackdaw_bsn::parse_bsn_text(&text).map_err(|error| BsnFileError::Parse(error.to_string()))?;
        let value = ast
            .roots
            .iter()
            .find_map(|&root| jackdaw_bsn::asset_value_from_root(&ast, root))
            .map(|(_, value)| value)
            .ok_or_else(|| BsnFileError::Parse("no material in the file".into()))?;
        // A material's textures are only ever drawn: requested first with their pixels kept
        // on the GPU only (a 2048x2048 texture is 16 MB more RAM otherwise); the conversion
        // below then gets the same handles.
        let textures: Vec<Handle<Image>> = strings(&value)
            .into_iter()
            .filter(|path| is_image(path))
            .map(|path| {
                self.server
                    .load_builder()
                    .with_settings(|settings: &mut ImageLoaderSettings| settings.asset_usage = RenderAssetUsages::RENDER_WORLD)
                    .load(path.to_owned())
            })
            .collect();
        let registry = self.registry.read();
        let assets = BsnApplyAssets { server: &self.server, local: None };
        let mut material = jackdaw_bsn::bsn_value_to_reflect(&value, TypeId::of::<M>(), &registry, Some(&assets))
            .and_then(|reflected| M::from_reflect(reflected.as_ref()))
            .ok_or_else(|| BsnFileError::Parse(format!("not a {}", M::type_path())))?;
        (self.fixup)(&mut material);
        drop(textures);
        Ok(material)
    }

    fn extensions(&self) -> &[&str] {
        &["bsn", "bsb"]
    }
}
