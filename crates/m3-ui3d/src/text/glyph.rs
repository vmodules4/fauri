//! Glyph outlines from the font, tessellated once per character.

use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers,
    geom::point,
    path::{Path, builder::NoAttributes, path::BuilderImpl},
};

pub(super) struct Glyph {
    pub(super) positions: Vec<[f32; 2]>,
    pub(super) indices: Vec<u32>,
    pub(super) advance: f32,
    /// The outline itself, kept for stroking text outlines.
    pub(super) path: Path,
}

struct Outline {
    builder: NoAttributes<BuilderImpl>,
    open: bool,
    scale: f32,
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.open {
            self.builder.end(true);
        }
        self.builder.begin(point(x * self.scale, y * self.scale));
        self.open = true;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(point(x * self.scale, y * self.scale));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let s = self.scale;
        self.builder.quadratic_bezier_to(point(x1 * s, y1 * s), point(x * s, y * s));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let s = self.scale;
        self.builder
            .cubic_bezier_to(point(x1 * s, y1 * s), point(x2 * s, y2 * s), point(x * s, y * s));
    }
    fn close(&mut self) {
        if self.open {
            self.builder.end(true);
            self.open = false;
        }
    }
}

pub(super) fn tessellate_glyph(font: &[u8], ch: char) -> Glyph {
    let face = ttf_parser::Face::parse(font, 0).expect("validated in TextMesher::new");
    let scale = 1.0 / face.units_per_em() as f32;
    let Some(id) = face.glyph_index(ch).or_else(|| face.glyph_index('?')) else {
        return Glyph { positions: Vec::new(), indices: Vec::new(), advance: 0.5, path: Path::new() };
    };
    let advance = face.glyph_hor_advance(id).unwrap_or(0) as f32 * scale;

    let mut outline = Outline { builder: Path::builder(), open: false, scale };
    face.outline_glyph(id, &mut outline);
    if outline.open {
        outline.builder.end(true);
    }
    let path = outline.builder.build();

    let mut buffers: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let options = FillOptions::non_zero().with_tolerance(0.004);
    let result = FillTessellator::new().tessellate_path(
        &path,
        &options,
        &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex| vertex.position().to_array()),
    );
    if result.is_err() {
        buffers.vertices.clear();
        buffers.indices.clear();
    }
    Glyph { positions: buffers.vertices, indices: buffers.indices, advance, path }
}
