//! Scenes, prefabs and materials authored in the Jackdaw editor, in the game.
//!
//! The editor writes `.bsn` text: scenes (`assets/scenes`), prefabs (`assets/prefabs`, placed
//! in scenes with `IsA`) and material files (`assets/materials`). This crate reads them with
//! Jackdaw's own parser and prefab resolver, but not its runtime: everything goes through the
//! asset server (so it works from inside an APK), and nothing is linked that a match-3 game
//! does not draw (the editor runtime brings Bevy UI, text shaping, animation, basis textures).
//!
//! * [`SceneInstance`]`(handle)` on an entity spawns the scene's entities under it once the
//!   file and every prefab it instances are loaded. Components are applied by reflection, so
//!   every component a scene names must be registered (`app.register_type::<T>()`).
//! * A material file loads as a `StandardMaterial` wherever a scene names it by path.

mod loader;
mod spawn;

use bevy::prelude::*;

pub use loader::SceneFile;

/// Loads `.bsn` scenes / prefabs / materials and spawns [`SceneInstance`]s.
pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        // The editor runtime (desktop `editor` feature) adds it too.
        if !app.is_plugin_added::<jackdaw_prefab::PrefabTypesPlugin>() {
            app.add_plugins(jackdaw_prefab::PrefabTypesPlugin);
        }
        app.init_asset::<SceneFile>()
            .init_asset_loader::<loader::SceneFileLoader>()
            // What scene files spell besides the game's own components. The engine registers
            // few of these itself in this build (no `reflect_auto_register`).
            .register_type::<Name>()
            .register_type::<Transform>()
            .register_type::<Visibility>()
            .register_type::<Mesh3d>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_asset_reflect::<Mesh>()
            .register_asset_reflect::<Image>()
            .register_asset_reflect::<StandardMaterial>()
            .add_systems(PreUpdate, spawn::spawn_scenes);
    }

    fn finish(&self, app: &mut App) {
        // Needs the asset server and the complete type registry.
        let loader = loader::MaterialFileLoader::from_world(app.world_mut());
        app.register_asset_loader(loader);
    }
}

/// Spawns the scene (or prefab) file's entities as children of this entity, once loaded.
/// Despawning this entity despawns them.
#[derive(Component, Debug, Clone)]
#[require(Transform, Visibility)]
pub struct SceneInstance(pub Handle<SceneFile>);
