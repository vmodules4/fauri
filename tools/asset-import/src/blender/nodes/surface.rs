//! The surface of a node graph - Emission, Diffuse and Transparent, mixed and added - as the
//! colour the shader returns, and the whole shader around it.
//!
//! A surface is what it adds of its own (`color`) and how much of what lies behind it it lets
//! through (`through`): Emission and Diffuse let nothing through, Transparent everything, a
//! Mix Shader mixes both, an Add Shader adds both. What comes through decides how the material
//! is drawn: nothing - opaque; everything - added to the picture; anything else - blended.
//!
//! An `Engine Billboard` group right before the output turns the mesh (a quad around its
//! pivot) to the camera: its Offset pulls it towards the camera, its Size scales it; both are
//! computed for the vertices, so they can use numbers, time and the object's location only.

use super::emit::{Gen, Res, Stage, Ty};
use super::graph::Graph;

// The first line of every generated shader: what lists the project's shaders skips those.
use eng_contract::GENERATED_SHADER as MARK;

/// A surface that adds nothing of its own.
const BLACK: &str = "vec3<f32>(0.0)";

/// How much of the background a surface lets through.
#[derive(Clone, PartialEq)]
enum Through {
    Nothing,
    All,
    Some(String),
}

impl Through {
    fn code(&self) -> String {
        match self {
            Through::Nothing => "0.0".to_owned(),
            Through::All => "1.0".to_owned(),
            Through::Some(code) => code.clone(),
        }
    }
}

struct Surface {
    color: String,
    through: Through,
}

/// How the material is blended with what lies behind it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blend {
    Opaque,
    Mixed,
    Added,
}

pub struct Built {
    pub shader: String,
    pub blend: Blend,
}

impl Gen<'_> {
    /// The surface plugged into input `id` of `name`; nothing plugged in is black.
    fn plugged(&mut self, name: &str, id: &str) -> Res<Surface> {
        match self.node(name)?.inputs.get(id).and_then(|input| input.from.clone()) {
            Some((from, _)) => self.surface(&from),
            None => Ok(Surface { color: BLACK.to_owned(), through: Through::Nothing }),
        }
    }

    fn surface(&mut self, name: &str) -> Res<Surface> {
        let node = self.node(name)?;
        if node.muted {
            // As Blender draws it: the surface passed through (a Mix or Add Shader's first),
            // or none - black.
            return match node.through.values().find(|id| id.starts_with("Shader")) {
                Some(id) => self.plugged(name, id),
                None => Ok(Surface { color: BLACK.to_owned(), through: Through::Nothing }),
            };
        }
        Ok(match node.kind.as_str() {
            "EMISSION" => {
                let (color, strength) = (self.want(name, "Color", Ty::V)?, self.want(name, "Strength", Ty::F)?);
                Surface { color: if strength == "1.0" { color } else { self.bind(format!("{color} * {strength}")) }, through: Through::Nothing }
            }
            "BSDF_DIFFUSE" => {
                let color = self.want(name, "Color", Ty::V)?;
                Surface { color: self.bind(format!("{color} * eng::diffuse_light(normalize(in.normal), in.world, in.clip)")), through: Through::Nothing }
            }
            "BSDF_TRANSPARENT" => Surface { color: BLACK.to_owned(), through: Through::All },
            "ADD_SHADER" => {
                let (a, b) = (self.plugged(name, "Shader")?, self.plugged(name, "Shader_001")?);
                let through = match (&a.through, &b.through) {
                    (Through::Nothing, other) | (other, Through::Nothing) => other.clone(),
                    (a, b) => Through::Some(self.bind(format!("{} + {}", a.code(), b.code()))),
                };
                let color = match (a.color.as_str(), b.color.as_str()) {
                    (BLACK, other) | (other, BLACK) => other.to_owned(),
                    (a, b) => self.bind(format!("{a} + {b}")),
                };
                Surface { color, through }
            }
            "MIX_SHADER" => {
                let share = self.want(name, "Fac", Ty::F)?;
                let share = self.bind(format!("saturate({share})"));
                let (a, b) = (self.plugged(name, "Shader")?, self.plugged(name, "Shader_001")?);
                let through = if a.through == b.through && !matches!(a.through, Through::Some(_)) {
                    a.through.clone()
                } else {
                    Through::Some(self.bind(format!("mix({}, {}, {share})", a.through.code(), b.through.code())))
                };
                Surface { color: self.bind(format!("mix({}, {}, {share})", a.color, b.color)), through }
            }
            "BSDF_PRINCIPLED" => return Err(self.bad(name, "is a Principled BSDF mixed with other surfaces: use it alone, or build the surface from Emission, Diffuse and Transparent")),
            _ => return Err(self.bad(name, "is not a surface that can be drawn: Emission, Diffuse BSDF, Transparent BSDF, Mix Shader and Add Shader are")),
        })
    }
}

/// The shader of `graph`, and how its material is blended.
pub fn build(graph: &Graph, make: &mut Gen) -> Res<Built> {
    let last = &graph.surface.0;
    let end = make.node(last)?;
    // A billboard block right before the output: its inputs are the vertices' business.
    let (from, billboard) = if end.kind == "GROUP" && !end.muted && end.text("group") == eng_contract::BLOCK_BILLBOARD {
        let from = end.inputs.get("Shader").and_then(|input| input.from.clone()).ok_or_else(|| make.bad(last, "has no surface plugged in"))?.0;
        let turned = make.in_vertex(|make| Ok((make.want(last, "Offset", Ty::F)?, make.want(last, "Size", Ty::F)?)))?;
        (from, Some(turned))
    } else {
        (last.clone(), None)
    };
    debug_assert!(make.stage == Stage::Fragment);
    let surface = make.surface(&from)?;
    let (blend, result) = match &surface.through {
        Through::Nothing => (Blend::Opaque, format!("    return vec4<f32>({}, 1.0);", surface.color)),
        Through::All => (Blend::Added, format!("    return eng::additive({});", surface.color)),
        // Blended as colour times alpha over the background: the colour is what the surface
        // adds, divided by its share.
        Through::Some(through) => (Blend::Mixed, format!("    let alpha = saturate(1.0 - {through});\n    return vec4<f32>({} / max(alpha, 0.0001), alpha);", surface.color)),
    };
    let mut text = format!("{MARK}: change the material in Blender, not this file.\n\n#import eng\n\nstruct Material {{\n");
    // Colours first: no gaps between the members.
    for count in [4, 1] {
        for param in make.params.iter().filter(|param| param.values.len() == count) {
            text += &format!("    {}: {},\n", param.name, if count == 4 { "vec4<f32>" } else { "f32" });
        }
    }
    if make.params.is_empty() {
        text += "    unused: f32,\n";
    }
    text += "}\n\n@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;\n\n";
    text += "struct Varyings {\n    @builtin(position) clip: vec4<f32>,\n    @location(0) world: vec3<f32>,\n    @location(1) normal: vec3<f32>,\n    @location(2) uv: vec2<f32>,\n";
    let needs = &make.needs;
    let mut extra: Vec<String> = [(needs.pivot, "@interpolate(flat) pivot: vec3<f32>"), (needs.camera_y, "camera_y: f32"), (needs.view, "@interpolate(flat) view: u32")].iter().filter(|(wanted, _)| *wanted).map(|(_, member)| (*member).to_owned()).collect();
    extra.extend(make.carried.iter().enumerate().map(|(index, (ty, _))| format!("@interpolate(flat) h{}: {}", index + 1, if *ty == Ty::F { "f32" } else { "vec3<f32>" })));
    for (location, member) in extra.iter().enumerate() {
        text += &format!("    @location({}) {member},\n", location + 3);
    }
    text += "}\n\n@vertex\nfn vertex(v: eng::VertexIn) -> Varyings {\n    let m = eng::model(v);\n    let pivot = m[3].xyz;\n    let pivot_b = vec3<f32>(pivot.x, -pivot.z, pivot.y);\n    var out: Varyings;\n";
    for line in make.lines(Stage::Vertex) {
        text += &format!("{line}\n");
    }
    match &billboard {
        None => text += "    let base = eng::standard_vertex(v);\n    out.clip = base.clip;\n    out.world = base.world;\n    out.normal = base.normal;\n    out.uv = base.uv;\n",
        Some((offset, size)) => {
            text += "    let scale = vec2<f32>(length(m[0].xyz), length(m[1].xyz));\n    let to_camera = eng::camera_position(v) - pivot;\n";
            text += "    let toward = select(vec3<f32>(0.0), normalize(to_camera), dot(to_camera, to_camera) > 1e-12);\n";
            text += &format!("    let size = {size};\n    let world = pivot + toward * {offset}\n        + eng::camera_right(v) * v.position.x * size * scale.x\n        + eng::camera_up(v) * v.position.y * size * scale.y;\n");
            text += "    out.clip = eng::world_to_clip(v, world);\n    out.world = world;\n    out.normal = toward;\n    out.uv = v.uv;\n";
        }
    }
    for (wanted, line) in [(needs.pivot, "out.pivot = pivot_b;"), (needs.camera_y, "out.camera_y = eng::camera_position(v).y;"), (needs.view, "out.view = eng::view_index(v);")] {
        if wanted {
            text += &format!("    {line}\n");
        }
    }
    for (index, (_, value)) in make.carried.iter().enumerate() {
        text += &format!("    out.h{} = {value};\n", index + 1);
    }
    text += "    return out;\n}\n\n@fragment\nfn fragment(in: Varyings) -> @location(0) vec4<f32> {\n";
    for line in make.lines(Stage::Fragment) {
        text += &format!("{line}\n");
    }
    text += &format!("{result}\n}}\n");
    Ok(Built { shader: text, blend })
}
