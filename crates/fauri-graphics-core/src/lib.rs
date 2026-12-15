//! Basic 3D presentation shared by applications:
//!
//! * [`MaterialDesc`] - a material as authored in Unity's Lit / SimpleLit shaders (base map +
//!   colour, metallic, smoothness, emission multiplied by the albedo), as written in a content
//!   table, turned into a Bevy `StandardMaterial`;
//! * [`Part`] / [`spawn_model`] - a model made of several mesh + material pieces, some of
//!   which may spin ([`Spin`], animated by [`spin_parts`]); [`Shadow`] - a flat shadow sprite;
//! * [`EnvironmentPlugin`] - ambient and directional lights, clear colour, exposure and the sky
//!   ([`SkyAssets`], a cube map stored as a strip of six faces) on every `Camera3d`, all values
//!   given by the application;
//! * [`Clips`] - keyframe animation clips (scale, offset, rotation) read from a content table
//!   the application names ([`ClipsPlugin`]), evaluated to a [`Pose`];
//! * [`RoomView`] - whether the player's real room is shown instead of the sky (passthrough);
//! * [`MipmapPlugin`] - mip chains for loaded textures whose sampler asks for them;
//! * [`SceneLightPlugin`] - the light a scene file brings (`fauri_scene::SceneLighting`) on the
//!   cameras: ambient, sky, exposure, MSAA and the scene's depth.

mod anim;
mod environment;
mod material;
mod mipmaps;
mod model;
mod scene_light;
mod sky;

use bevy::prelude::*;

pub use anim::{ClipData, ClipId, Clips, ClipsPlugin, Pose, refresh_clips};
pub use environment::{EnvironmentPlugin, UNIT_EXPOSURE_EV100};
pub use material::{MaterialDesc, first_mesh};
pub use mipmaps::{CpuMipChains, MipmapPlugin, mip_chain};
pub use model::{Part, Shadow, Spin, spawn_model, spin_parts};
pub use scene_light::SceneLightPlugin;
pub use sky::{SkyAssets, SkyTexture};

/// The player's room around the scene instead of the sky (a headset's passthrough). The
/// application says whether it can show it and shows it; the game offers the switch.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoomView {
    pub available: bool,
    pub on: bool,
}
