//! Writing Jackdaw files the way the editor saves them: the entities are spawned into a
//! headless world, reflected into a document with Jackdaw's writer, and emitted. Components
//! of the game's own types, which this tool cannot link, are added to the document as BSN
//! patches (the import list spells them), as are handles of the game's material types.

use std::any::TypeId;
use std::path::Path;

use bevy::asset::{AssetPlugin, UntypedAssetId};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use jackdaw_bsn::{BsnPatch, BsnTupleStructData, BsnValue, BsnWriterConfig, CatalogAssetRef, SceneBsnAst, append_world_to_ast, emit_scene};

use crate::outputs::Outputs;

pub struct Writer {
    app: App,
    material_files: HashMap<UntypedAssetId, String>,
    /// Patches added to an entity's node after reflection.
    extra: HashMap<Entity, Vec<BsnPatch>>,
    /// Every file written: which ones, and none over another source's.
    pub outputs: Outputs,
}

impl Writer {
    pub fn new(assets: &Path) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin { file_path: assets.to_string_lossy().into_owned(), ..default() }))
            .add_plugins(jackdaw_prefab::PrefabTypesPlugin)
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .register_asset_reflect::<Mesh>()
            .register_asset_reflect::<Image>()
            .register_asset_reflect::<StandardMaterial>()
            .register_type::<Mesh3d>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_type::<Visibility>()
            .register_type::<PointLight>()
            .register_type::<SpotLight>()
            .register_type::<DirectionalLight>()
            .register_type::<bevy::light::NotShadowCaster>()
            .register_type::<bevy::light::NotShadowReceiver>();
        eng_scene::data::register(&mut app);
        Self { app, material_files: HashMap::new(), extra: HashMap::new(), outputs: Outputs::new(assets) }
    }

    pub fn world(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn load<A: Asset>(&self, path: &str) -> Handle<A> {
        self.app.world().resource::<AssetServer>().load(path.to_owned())
    }

    /// Writes a `StandardMaterial` file (`file`: `materials/x.bsn`); scenes then name it by path.
    pub fn standard_material(&mut self, file: &str, material: StandardMaterial) -> Result<Handle<StandardMaterial>, String> {
        let world = self.app.world_mut();
        let handle = world.resource_mut::<Assets<StandardMaterial>>().add(material);
        let name = Path::new(file).file_stem().unwrap().to_string_lossy().into_owned();
        let entry = CatalogAssetRef { name, type_id: TypeId::of::<StandardMaterial>(), asset_id: handle.id().untyped() };
        let body = jackdaw_bsn::serialize_assets_to_bsn(world, &[entry]);
        self.write(file, &jackdaw_bsn::with_asset_header("bevy_pbr::pbr_material::StandardMaterial", &body))?;
        self.material_files.insert(handle.id().untyped(), file.to_owned());
        Ok(handle)
    }

    /// A patch added to `entity`'s node: a component the game registers, or a handle of the
    /// game's material `type_path` naming `file`.
    pub fn add_patch(&mut self, entity: Entity, patch: BsnPatch) {
        self.extra.entry(entity).or_default().push(patch);
    }

    pub fn add_material(&mut self, entity: Entity, type_path: &str, file: &str) {
        let patch = BsnPatch::TupleStruct(BsnTupleStructData {
            type_path: format!("bevy_pbr::mesh_material::MeshMaterial3d<{type_path}>"),
            values: vec![BsnValue::String(file.to_owned())],
        });
        self.add_patch(entity, patch);
    }

    /// Writes the trees under `roots` to `file`, then despawns them.
    pub fn scene(&mut self, file: &str, roots: &[Entity]) -> Result<(), String> {
        let world = self.app.world();
        let mut entities = roots.to_vec();
        let mut index = 0;
        while index < entities.len() {
            entities.extend(world.entity(entities[index]).get::<Children>().into_iter().flatten().copied());
            index += 1;
        }
        let mut ast = SceneBsnAst::default();
        let config = BsnWriterConfig::default().always_save("bevy_camera::visibility::Visibility");
        append_world_to_ast(&mut ast, world, &entities, Path::new(""), Some(&self.material_files), &config);
        // Jackdaw lists a node's components as Bevy's type registry holds them, which differs
        // from one build of this tool to the next: put them by type path, so a source gives
        // the same file whoever built the converter.
        for entity in &entities {
            let Some(node) = ast.ast_for(*entity) else { continue };
            let Some(list) = ast.get_patches(node) else { continue };
            let mut placed: Vec<((u8, String), Entity)> = list.0.iter().map(|&patch| (place(ast.get_patch(patch)), patch)).collect();
            placed.sort_by(|one, other| one.0.cmp(&other.0));
            if let Some(list) = ast.get_patches_mut(node) {
                list.0 = placed.into_iter().map(|(_, patch)| patch).collect();
            }
        }
        for entity in &entities {
            let Some(patches) = self.extra.remove(entity) else { continue };
            let node = ast.ast_for(*entity).ok_or("entity missing from the document")?;
            let ids: Vec<Entity> = patches.into_iter().map(|patch| ast.world.spawn(patch).id()).collect();
            let list = ast.get_patches_mut(node).ok_or("node without patches")?;
            // Before `Children`, so a node's own components stay together.
            let at = list.0.len() - usize::from(ends_with_children(&ast, node));
            let list = ast.get_patches_mut(node).unwrap();
            list.0.splice(at..at, ids);
        }
        self.write(file, &emit_scene(&ast))?;
        for root in roots {
            self.app.world_mut().entity_mut(*root).despawn();
        }
        Ok(())
    }

    /// Writes a text file below the assets folder (`crate::outputs`).
    pub fn write(&mut self, file: &str, text: &str) -> Result<(), String> {
        self.outputs.bytes(file, text.as_bytes())
    }
}

/// Where a patch goes in its node: the name, the components by type path, the children.
fn place(patch: Option<&BsnPatch>) -> (u8, String) {
    match patch {
        Some(BsnPatch::Name(_)) => (0, String::new()),
        Some(BsnPatch::Base(_)) => (1, String::new()),
        Some(BsnPatch::Type(path) | BsnPatch::Template(path, _)) => (2, path.clone()),
        Some(BsnPatch::Struct(data)) => (2, data.type_path.clone()),
        Some(BsnPatch::TupleStruct(data)) => (2, data.type_path.clone()),
        Some(BsnPatch::Children(_)) | None => (3, String::new()),
    }
}

fn ends_with_children(ast: &SceneBsnAst, node: Entity) -> bool {
    let Some(patches) = ast.get_patches(node) else { return false };
    patches.0.last().and_then(|&last| ast.get_patch(last)).is_some_and(|patch| matches!(patch, BsnPatch::Children(_)))
}

/// A component in BSN syntax (`my_game::Marker`, `my_game::Seat(my_game::Role::Left)`), parsed
/// once into a patch.
pub fn parse_component(text: &str) -> Result<BsnPatch, String> {
    let ast = jackdaw_bsn::parse_bsn_text(&format!("#rule\n{text}\n")).map_err(|error| format!("{text:?}: {error}"))?;
    let root = *ast.roots.first().ok_or_else(|| format!("{text:?}: nothing parsed"))?;
    let patches = ast.get_patches(root).ok_or_else(|| format!("{text:?}: nothing parsed"))?;
    let found: Vec<&BsnPatch> = patches.0.iter().filter_map(|&p| ast.get_patch(p)).filter(|patch| !matches!(patch, BsnPatch::Name(_))).collect();
    match found.as_slice() {
        [one] => Ok((*one).clone()),
        _ => Err(format!("{text:?}: expected one component, got {}", found.len())),
    }
}
