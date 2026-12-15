//! Visual effects as data: every effect is an entry of a content table the application names
//! ([`FxPlugin::table`]), so a downloaded pack can change or add effects without a new build.
//!
//! An effect is a named list of elements built from a few primitives (the table format is
//! [`def`]):
//!
//! * **bursts** - particles born at once, each drawing its values from the ranges of the entry;
//! * **glows** - a sprite that scales up and fades;
//! * **flights** - a model or a sprite flying from A to B, which may shed another effect every
//!   frame (its trail), start one where it lands (its arrival) and pull ribbon trails;
//! * **sub-effects** - another entry of the table, at a size of its own.
//!
//! They are drawn as light CPU particles: one small entity per particle, materials shared by
//! texture and colour. Positions are in the local space of the entity an effect is started
//! under; x / y is its plane, +z points at the viewer.
//!
//! The application starts effects by name with [`spawn`]. What an effect shows of the thing it
//! is started for - its colour, the material of its fragments, its model - comes from
//! [`FxLooks`], which the application fills. The effect set [`FxAssets`] is an
//! `fauri_assets_core` asset set the application registers for its screens; the effect systems
//! run while it is loaded.

mod assets;
pub mod def;
mod flight;
mod glow;
mod looks;
mod params;
mod particle;
mod ribbon;
mod spawn;
mod sprite;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use self::{
    assets::FxAssets,
    flight::Flight,
    glow::Glow,
    looks::{FxLook, FxLooks},
    params::FxParams,
    particle::Particle,
    ribbon::Ribbon,
    spawn::spawn,
};

/// Reads the effect set from content table `table` and animates effects (particles, glows,
/// flights, ribbons) in `Update`, chained, while the [`FxAssets`] set is loaded. Register the
/// set for the screens that show effects:
/// `app.add_asset_set::<FxAssets, Screen>(&[Screen::Play])`.
pub struct FxPlugin {
    pub table: &'static str,
}

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(assets::FxTable(self.table.to_owned())).init_resource::<FxLooks>();
        app.add_systems(
            Update,
            (particle::particles, glow::glows, flight::flights, ribbon::ribbons).chain().run_if(resource_exists::<FxAssets>),
        );
    }
}

/// One effect to start now. Positions are in the local space of `root`.
/// An effect uses the parameters it needs and ignores the rest.
#[derive(Debug, Clone, Copy)]
pub struct FxCall {
    pub at: Vec3,
    pub to: Vec3,
    /// Duration of a flight, seconds.
    pub time: f32,
    /// Peak offset of a flight path towards the viewer.
    pub arc: f32,
    /// Size multiplier (1 = as authored).
    pub scale: f32,
    /// Code whose colour the effect takes ([`FxLook::tint`], [`FxLook::shard`]).
    pub tint: Option<u16>,
    /// Code whose model the effect shows ([`FxLook::parts`]).
    pub item: Option<u16>,
}

impl Default for FxCall {
    fn default() -> Self {
        Self { at: Vec3::ZERO, to: Vec3::ZERO, time: 0.0, arc: 0.0, scale: 1.0, tint: None, item: None }
    }
}
