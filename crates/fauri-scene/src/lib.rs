//! Scenes, prefabs and materials authored in the Jackdaw editor, in the running app.
//!
//! The editor writes `.bsn` text: scenes (`assets/scenes`), prefabs (`assets/prefabs`, placed
//! in scenes with `IsA`) and material files (`assets/materials`). This crate reads them with
//! Jackdaw's own parser and prefab resolver, but not its runtime: everything goes through the
//! asset server (so it works from inside an APK), and nothing is linked that the app
//! does not draw (the editor runtime brings Bevy UI, text shaping, animation, basis textures).
//!
//! * [`SceneInstance`]`(handle)` on an entity spawns the scene's entities under it once the
//!   file and every prefab it instances are loaded. Components are applied by reflection, so
//!   every component a scene names must be registered (`app.register_type::<T>()`).
//! * A material file loads as a `StandardMaterial` wherever a scene names it by path; a game's
//!   own material type loads the same way once registered with
//!   [`SceneMaterialApp::add_scene_material`].
//! * [`data`]: colliders, scene lighting, camera placements and animation clip lists as plain
//!   data, as scenes
//!   converted from Unity carry them; with the `clips` feature, [`PlaySceneClip`] plays an
//!   entity's [`SceneClips`] (Bevy's glTF animation) and a [`SceneAnimator`] plays its default
//!   state on spawn, others on [`PlaySceneState`], moving on by exit times.
//! * A component the app does not know is not applied but kept as text
//!   ([`UnknownComponents`]), for tools that show any game's scenes.
//! * Hot reload, where the asset server watches the files: a changed scene or prefab file
//!   spawns its instances again (their old entities despawned, [`SceneSpawned`] says which).
//! * A [`SceneSkin`] (a skinned mesh as converted scenes carry it) becomes Bevy's
//!   `SkinnedMesh` once spawned: joints found by path, inverse bind matrices from the glTF.

#[cfg(feature = "clips")]
mod animator;
#[cfg(feature = "clips")]
mod clips;
pub mod data;
mod loader;
mod reload;
mod skin;
mod spawn;
pub mod unknown;

use bevy::prelude::*;
use bevy::reflect::{FromReflect, GetTypeRegistration};

pub use data::{
    Axis3, BoxCollider, CLIP_ROOT, CapsuleCollider, MeshCollider, SceneAnimState, SceneAnimator, SceneCamera, SceneClips, SceneLighting, SceneSkin, SceneStateExit,
    SourceId, SphereCollider,
};
/// On a prefab's instance in a scene: the prefab's file (`source`).
pub use jackdaw_prefab::IsA;
pub use skin::find as find_path;
pub use loader::SceneFile;
pub use spawn::SceneSpawned;
pub use unknown::{UnknownComponent, UnknownComponents};
#[cfg(feature = "clips")]
pub use animator::{AnimatorRun, PlaySceneState, advance as advance_animator};
#[cfg(feature = "clips")]
pub use clips::PlaySceneClip;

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
            // What scene files spell besides the app's own components. The engine registers
            // few of these itself in this build (no `reflect_auto_register`).
            .register_type::<Name>()
            .register_type::<Transform>()
            .register_type::<Visibility>()
            .register_type::<Mesh3d>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_asset_reflect::<Mesh>()
            .register_asset_reflect::<Image>()
            .register_asset_reflect::<StandardMaterial>()
            .register_type::<PointLight>()
            .register_type::<SpotLight>()
            .register_type::<DirectionalLight>()
            .register_type::<bevy::light::NotShadowCaster>()
            .register_type::<bevy::light::NotShadowReceiver>()
            .add_systems(PreUpdate, (reload::respawn_changed, spawn::spawn_scenes, skin::bind_skins).chain());
        data::register(app);
        #[cfg(feature = "clips")]
        app.add_systems(Update, (clips::play_clips, animator::start_animators, animator::run_animators).chain());
    }

    fn finish(&self, app: &mut App) {
        // Needs the asset server. `cull_mode` is not reflected, so files cannot carry it: a
        // double-sided material is taken to be meant to be seen from both sides.
        let loader = loader::MaterialFileLoader::<StandardMaterial>::new(app.world(), |material| {
            if material.double_sided {
                material.cull_mode = None;
            }
        });
        app.register_asset_loader(loader);
    }
}

/// A game's own material type, loaded from Jackdaw material files (`// jackdaw asset <type>`)
/// wherever a scene names a `MeshMaterial3d<M>` by path. Call after the engine's plugins.
pub trait SceneMaterialApp {
    fn add_scene_material<M: Material + FromReflect + TypePath + GetTypeRegistration>(&mut self) -> &mut Self;
}

impl SceneMaterialApp for App {
    fn add_scene_material<M: Material + FromReflect + TypePath + GetTypeRegistration>(&mut self) -> &mut Self {
        self.register_asset_reflect::<M>().register_type::<MeshMaterial3d<M>>();
        let loader = loader::MaterialFileLoader::<M>::new(self.world(), |_| {});
        self.register_asset_loader(loader)
    }
}

/// Spawns the scene (or prefab) file's entities as children of this entity, once loaded.
/// Despawning this entity despawns them.
#[derive(Component, Debug, Clone)]
#[require(Transform, Visibility)]
pub struct SceneInstance(pub Handle<SceneFile>);
