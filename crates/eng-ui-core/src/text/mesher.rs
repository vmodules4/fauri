//! The font plus caches, and building label / outline meshes from glyphs.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use lyon_tessellation::{BuffersBuilder, LineJoin, StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers};

use super::{
    TextAlign,
    glyph::{Glyph, tessellate_glyph},
};

/// How far behind its glyphs an opaque outline draws, in units of the depth buffer: on a
/// 32-bit float one, 2^-23 to 2^-22 of the depth each, so about 1e-4 of the distance in all
/// (0.15 mm at 1.5 m), well short of a panel's layer under the text.
pub const OUTLINE_DEPTH_BIAS: f32 = 512.0;

/// The UI font plus caches. Insert via [`crate::Ui3dPlugin`].
#[derive(Resource)]
pub struct TextMesher {
    font: &'static [u8],
    glyphs: HashMap<char, Glyph>,
    materials: HashMap<(u32, bool, bool), Handle<StandardMaterial>>,
    cap_height: f32,
    line_height: f32,
}

impl TextMesher {
    pub fn new(font: &'static [u8]) -> Self {
        let face = ttf_parser::Face::parse(font, 0).expect("UI font must be a valid TTF/OTF");
        let em = face.units_per_em() as f32;
        let cap_height = face
            .capital_height()
            .filter(|h| *h > 0)
            .map(|h| h as f32 / em)
            .unwrap_or(0.7);
        let line_height = (face.ascender() - face.descender() + face.line_gap()) as f32 / em;
        Self {
            font,
            glyphs: HashMap::new(),
            materials: HashMap::new(),
            cap_height,
            line_height: line_height.max(1.0),
        }
    }

    fn glyph(&mut self, ch: char) -> &Glyph {
        let font = self.font;
        self.glyphs.entry(ch).or_insert_with(|| tessellate_glyph(font, ch))
    }

    /// Width of one line of text in em units.
    pub fn line_width(&mut self, line: &str) -> f32 {
        line.chars().map(|ch| self.glyph(ch).advance).sum()
    }

    /// Builds a mesh for `text` with an em size of 1.0.
    pub fn build(&mut self, text: &str, align: TextAlign) -> Mesh {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let lines: Vec<&str> = text.split('\n').collect();
        let (cap_height, line_height) = (self.cap_height, self.line_height);
        // Baseline of the first line such that the block is vertically centred.
        let block = (lines.len() - 1) as f32 * line_height;
        let mut baseline = block * 0.5 - cap_height * 0.5;

        for line in lines {
            let width = self.line_width(line);
            let mut pen = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => -width * 0.5,
                TextAlign::Right => -width,
            };
            for ch in line.chars() {
                let glyph = self.glyph(ch);
                let base = positions.len() as u32;
                positions.extend(glyph.positions.iter().map(|p| [p[0] + pen, p[1] + baseline, 0.0]));
                indices.extend(glyph.indices.iter().map(|i| i + base));
                pen += glyph.advance;
            }
            baseline -= line_height;
        }

        let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
        let uvs = vec![[0.0, 0.0]; positions.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_indices(Indices::U32(indices))
    }

    /// Builds the outline of `text`: every glyph contour stroked `width` em wide (em size 1).
    pub fn build_outline(&mut self, text: &str, align: TextAlign, width: f32) -> Mesh {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let lines: Vec<&str> = text.split('\n').collect();
        let (cap_height, line_height) = (self.cap_height, self.line_height);
        let block = (lines.len() - 1) as f32 * line_height;
        let mut baseline = block * 0.5 - cap_height * 0.5;
        let options = StrokeOptions::default().with_line_width(width).with_line_join(LineJoin::Round).with_tolerance(0.004);

        for line in lines {
            let line_width = self.line_width(line);
            let mut pen = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => -line_width * 0.5,
                TextAlign::Right => -line_width,
            };
            for ch in line.chars() {
                let glyph = self.glyph(ch);
                let mut buffers: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
                let stroked = StrokeTessellator::new().tessellate_path(
                    &glyph.path,
                    &options,
                    &mut BuffersBuilder::new(&mut buffers, |vertex: StrokeVertex| vertex.position().to_array()),
                );
                if stroked.is_ok() {
                    let base = positions.len() as u32;
                    positions.extend(buffers.vertices.iter().map(|p| [p[0] + pen, p[1] + baseline, 0.0]));
                    indices.extend(buffers.indices.iter().map(|i| i + base));
                }
                pen += glyph.advance;
            }
            baseline -= line_height;
        }

        let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
        let uvs = vec![[0.0, 0.0]; positions.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_indices(Indices::U32(indices))
    }

    /// The material of glyphs, or of an outline (`outline`) behind them.
    pub(super) fn material(
        &mut self,
        color: Color,
        unlit: bool,
        outline: bool,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = (u32::from_le_bytes(color.to_srgba().to_u8_array()), unlit, outline);
        let opaque = color.alpha() >= 1.0;
        self.materials
            .entry(key)
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: color,
                    unlit,
                    // Glyph winding depends on the font; never cull text.
                    cull_mode: None,
                    double_sided: true,
                    alpha_mode: if opaque { AlphaMode::Opaque } else { AlphaMode::Blend },
                    perceptual_roughness: 0.6,
                    // An opaque outline sits a hair behind its glyphs; how finely a GPU resolves
                    // that gap varies (the Quest's did not, and they flickered through each
                    // other), so the depth test is biased too. (A translucent one sorts by it.)
                    depth_bias: if outline && opaque { -OUTLINE_DEPTH_BIAS } else { 0.0 },
                    ..default()
                })
            })
            .clone()
    }
}
