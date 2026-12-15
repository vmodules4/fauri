//! The effect table as it is written in RON (the content table named by `FxPlugin::table`).

mod burst;
mod check;
mod paint;
mod range;

use std::collections::HashMap;

use serde::Deserialize;

pub use self::{
    burst::{BurstDef, Scaled, Shape},
    paint::{Paint, default_rainbow, rainbow},
    range::Range,
};

#[derive(Deserialize, Debug, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Table {
    /// Texture name -> file.
    pub textures: HashMap<String, String>,
    /// Fragment mesh name -> glTF file (its first primitive).
    pub meshes: HashMap<String, String>,
    /// The steps of [`Paint::Rainbow`].
    pub rainbow: Vec<[f32; 3]>,
    pub effects: HashMap<String, EffectDef>,
}

impl Default for Table {
    fn default() -> Self {
        Self { textures: HashMap::new(), meshes: HashMap::new(), rainbow: default_rainbow(), effects: HashMap::new() }
    }
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct EffectDef {
    /// Added to the z of `FxCall::at` when the application starts the effect, so that additive
    /// sprites are not clipped by the models around it. Not applied when another effect starts this one.
    pub front: f32,
    pub elements: Vec<Element>,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Element {
    Burst(BurstDef),
    Glow(GlowDef),
    Flight(FlightDef),
    Sub(SubDef),
}

/// A sprite that scales up (easing out) and fades.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct GlowDef {
    pub texture: String,
    pub color: Paint,
    /// Size at birth and at death.
    pub scale: (f32, f32),
    /// Which end of `scale` is multiplied by `FxCall::scale`.
    pub scaled: GlowScaled,
    pub life: f32,
    /// Three alpha keys `(time 0..1, alpha)`; the first is at time 0.
    pub alpha: [(f32, f32); 3],
}

impl Default for GlowDef {
    fn default() -> Self {
        Self {
            texture: String::new(),
            color: Paint::default(),
            scale: (1.0, 1.0),
            scaled: GlowScaled::No,
            life: 1.0,
            alpha: [(0.0, 1.0), (0.5, 1.0), (1.0, 0.0)],
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlowScaled {
    #[default]
    No,
    To,
    Both,
}

/// Something flying from `FxCall::at` to `FxCall::to` in `FxCall::time`, lifted towards the
/// viewer by `FxCall::arc` half way, and removed on arrival.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FlightDef {
    pub body: Body,
    pub scale: f32,
    /// Added to both ends of the path.
    pub offset: [f32; 3],
    /// Added to the end of the path only.
    pub land: [f32; 3],
    /// Turned about the view axis so that its +x points where it flies.
    pub face: bool,
    /// Effect started every frame where the body is (its bursts may use `back`, `back_speed`).
    pub trail: String,
    /// Effect started where the flight ends.
    pub arrival: String,
    pub ribbons: Vec<RibbonDef>,
}

impl Default for FlightDef {
    fn default() -> Self {
        Self {
            body: Body::Nothing,
            scale: 1.0,
            offset: [0.0; 3],
            land: [0.0; 3],
            face: false,
            trail: String::new(),
            arrival: String::new(),
            ribbons: Vec::new(),
        }
    }
}

#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
pub enum Body {
    #[default]
    Nothing,
    /// The model of the `FxCall::item` code (`FxLook::parts`).
    Item,
    Sprite(SpriteDef),
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SpriteDef {
    pub texture: String,
    pub color: Paint,
    pub alpha: f32,
    pub blend: bool,
}

impl Default for SpriteDef {
    fn default() -> Self {
        Self { texture: String::new(), color: Paint::default(), alpha: 1.0, blend: false }
    }
}

/// A ribbon trail behind a flight, tapering to nothing over `life` seconds.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RibbonDef {
    pub texture: String,
    pub width: f32,
    /// How long a point of the trail lives.
    pub life: f32,
    /// Shifts the colour gradient so stacked ribbons do not coincide.
    pub shift: f32,
}

impl Default for RibbonDef {
    fn default() -> Self {
        Self { texture: String::new(), width: 0.2, life: 0.25, shift: 0.0 }
    }
}

/// Another effect of the table started at the same place, with a size of its own.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SubDef {
    pub effect: String,
    /// The `FxCall::scale` it gets (not multiplied by the caller's).
    pub scale: f32,
}

impl Default for SubDef {
    fn default() -> Self {
        Self { effect: String::new(), scale: 1.0 }
    }
}
