//! Real-geometry text: glyph outlines are tessellated into meshes, so labels live in the 3D
//! world like every other object (readable in VR at any distance, no UI canvas involved).

mod glyph;
mod labels;
mod mesher;

use bevy::prelude::*;

pub(crate) use labels::{LabelOutline, rebuild_labels};
pub use mesher::TextMesher;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
#[reflect(Default)]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// A line (or several, separated by `\n`) of mesh text in the entity's local XY plane, facing
/// +Z. `size` is the font's em height in local units. The text is vertically centred on the
/// origin (by cap height for a single line).
#[derive(Component, Debug, Clone, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Label3d {
    pub text: String,
    pub size: f32,
    pub color: Color,
    pub align: TextAlign,
    /// Emissive-looking text that ignores lighting (default) vs. lit text.
    pub unlit: bool,
    /// Outline colour and width in em (like a TextMesh Pro outline), drawn behind the glyphs.
    pub outline: Option<(Color, f32)>,
}

impl Default for Label3d {
    fn default() -> Self {
        Self::new("", 0.03, Color::WHITE)
    }
}

impl Label3d {
    pub fn new(text: impl Into<String>, size: f32, color: Color) -> Self {
        Self {
            text: text.into(),
            size,
            color,
            align: TextAlign::Center,
            unlit: true,
            outline: None,
        }
    }

    pub fn with_outline(mut self, color: Color, width: f32) -> Self {
        self.outline = Some((color, width));
        self
    }

    pub fn with_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }
}
