//! Assets grouped into **sets by screen**, and the **content** they are built from.
//!
//! A set ([`AssetSet`]) is a resource of handles. The application registers it together with
//! the screens that need it ([`AssetSetApp::add_asset_set`]); the screens are any state type
//! of `fauri_app_screens`. A set is loaded when a switch to one of its screens is requested - the
//! switch is held until everything in it is loaded - and dropped on entering a screen that does
//! not list it. Dropping the resource drops the last strong handles (the screen's entities are
//! despawned by then), so the engine frees the meshes, textures and sounds.
//!
//! ```text
//! app.add_asset_set::<MenuArt, Screen>(&[Screen::Title])
//!     .add_asset_set::<LevelArt, Screen>(&[Screen::Play]);
//! ```
//!
//! [`Content`] is what the sets are built from: named data tables (RON text) and, for a
//! downloaded content pack, the pack's files. The application passes its built-in tables to
//! [`Content::builtin`]; a pack replaces the tables it carries and may bring new art, which
//! [`SetLoader`] then loads from the pack instead of the application's own assets.

mod content;
mod loader;
mod sets;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use content::{Content, PACK_SOURCE};
pub use loader::SetLoader;
pub use sets::{AssetSet, AssetSetApp, AssetSetsStatus};

/// Makes downloaded content packs loadable as `pack://<pack dir>/<file>`. Call before the
/// engine's asset plugin is added (asset sources cannot be added afterwards).
///
/// Packs are plain files in every platform's storage - on Android too, where the application's
/// own assets come out of the APK instead.
pub fn register_pack_source(app: &mut App, root: &std::path::Path) {
    use bevy::asset::{
        AssetApp,
        io::{AssetSourceBuilder, file::FileAssetReader},
    };
    let root = root.to_owned();
    app.register_asset_source(PACK_SOURCE, AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(&root))));
}
