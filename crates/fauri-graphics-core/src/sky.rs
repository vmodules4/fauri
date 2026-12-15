//! The sky set: one cube-map texture, drawn around every 3D camera by [`EnvironmentPlugin`].
//!
//! [`EnvironmentPlugin`]: crate::EnvironmentPlugin

use bevy::prelude::*;
use fauri_assets_core::{AssetSet, SetLoader};

/// Which file the sky is: six square faces stacked into one strip. Insert it before the
/// [`SkyAssets`] set is registered.
#[derive(Resource, Debug, Clone)]
pub struct SkyTexture(pub String);

/// The sky around every screen it is registered for.
#[derive(Resource)]
pub struct SkyAssets {
    pub skybox: Handle<Image>,
}

impl AssetSet for SkyAssets {
    fn load(loader: &SetLoader, _: &mut Assets<StandardMaterial>, _: &mut Assets<Mesh>) -> Self {
        let path = &loader.resource::<SkyTexture>().expect("insert SkyTexture before registering SkyAssets").0;
        Self { skybox: loader.load(path) }
    }
}
