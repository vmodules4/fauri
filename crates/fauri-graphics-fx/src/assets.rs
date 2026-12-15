//! The effect asset set: the parsed effect table and the textures / meshes it names.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use bevy::{gltf::GltfAssetLabel, prelude::*};
use fauri_assets_core::{AssetSet, SetLoader};

use crate::def::Table;

/// Shared materials of one texture, by quantised colour and blending.
pub(crate) type MaterialCache = HashMap<([u8; 4], bool), Handle<StandardMaterial>>;

/// Name of the content table effects are read from ([crate::FxPlugin::table]).
#[derive(Resource)]
pub(crate) struct FxTable(pub(crate) String);

/// The effect set: the effect table of the active content and what it names.
#[derive(Resource)]
pub struct FxAssets {
    /// Shared so that an effect can be walked while particles are being spawned.
    pub(crate) table: Arc<Table>,
    pub(crate) textures: HashMap<String, Handle<Image>>,
    pub(crate) meshes: HashMap<String, Handle<Mesh>>,
    /// Unit quad every sprite is drawn with.
    pub(crate) quad: Handle<Mesh>,
    pub(crate) materials: HashMap<String, MaterialCache>,
    pub(crate) seed: u32,
    /// Names already complained about.
    pub(crate) reported: HashSet<String>,
}

impl FxAssets {
    /// An effect set from a parsed table; 	exture and mesh load the files it names.
    pub fn new(
        table: Table,
        meshes: &mut Assets<Mesh>,
        texture: impl Fn(&str) -> Handle<Image>,
        mesh: impl Fn(&str) -> Handle<Mesh>,
    ) -> Self {
        for problem in table.problems() {
            error!("effect table: {problem}");
        }
        Self {
            textures: table.textures.iter().map(|(name, path)| (name.clone(), texture(path))).collect(),
            meshes: table.meshes.iter().map(|(name, path)| (name.clone(), mesh(path))).collect(),
            quad: meshes.add(Rectangle::new(1.0, 1.0)),
            table: Arc::new(table),
            materials: HashMap::new(),
            seed: 0x9e37_79b9,
            reported: HashSet::new(),
        }
    }

    /// The effect table.
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// Names effects asked for and the table does not have (each is reported once).
    pub fn unknown_names(&self) -> &HashSet<String> {
        &self.reported
    }
}

impl AssetSet for FxAssets {
    const FROM_CONTENT: bool = true;

    fn load(loader: &SetLoader, _: &mut Assets<StandardMaterial>, meshes: &mut Assets<Mesh>) -> Self {
        let name = &loader.resource::<FxTable>().expect("FxPlugin is added before FxAssets is loaded").0;
        let table: Table = loader.content().parse(name);
        Self::new(
            table,
            meshes,
            |path| loader.load_texture(path),
            |path| loader.load_mesh(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }, path),
        )
    }
}
