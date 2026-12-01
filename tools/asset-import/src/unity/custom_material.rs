//! Materials of custom shaders -> the game's own material type, as a Jackdaw asset file
//! (`// jackdaw asset <type>` + one named struct), built field by field from the import list's
//! [`ShaderMap`]. The engine never sees the type: the file is text, and the game registers
//! the type and its loader (`eng_scene::SceneMaterialApp`).

use jackdaw_bsn::{BsnField, BsnPatch, BsnStructData, BsnStructFields, BsnValue, SceneBsnAst, emit_scene, with_asset_header};

use super::material::{UnityMaterial, linear_color};
use super::textures::Textures;
use crate::config_unity::{Property, ShaderMap};

/// The file's text.
pub fn write(unity: &UnityMaterial, map: &ShaderMap, textures: &mut Textures) -> Result<String, String> {
    let mut fields = Vec::new();
    for field in &map.fields {
        let value = match &field.from {
            Property::Texture(name) => match unity.texture(name) {
                Some(slot) => Some(BsnValue::String(textures.convert(slot.guid.as_deref().unwrap())?)),
                None => None,
            },
            Property::Float(name) => unity.floats.get(name).map(|v| BsnValue::Float(*v as f64)),
            Property::Color(name) => unity.colors.get(name).map(|c| {
                let [r, g, b, a] = linear_color(*c);
                structure("bevy_color::linear_rgba::LinearRgba", &[("red", r), ("green", g), ("blue", b), ("alpha", a)])
            }),
            Property::Vector(name) => unity.colors.get(name).map(|c| structure("glam::Vec4", &[("x", c[0]), ("y", c[1]), ("z", c[2]), ("w", c[3])])),
            Property::Direction(name) => unity.colors.get(name).map(|c| structure("glam::Vec3", &[("x", c[0]), ("y", c[1]), ("z", -c[2])])),
        };
        // Unity stores vectors among the colours (`{r, g, b, a}`); a property the material does
        // not save keeps the type's default.
        if let Some(value) = value {
            fields.push(BsnField { name: field.field.clone(), value });
        }
    }
    let mut ast = SceneBsnAst::default();
    let name = super::project::file_key(&unity.source);
    let node = ast.create_entity_node(vec![
        BsnPatch::Name(name),
        BsnPatch::Struct(BsnStructData { type_path: map.material.clone(), fields: BsnStructFields(fields) }),
    ]);
    ast.add_to_roots(node);
    Ok(with_asset_header(&map.material, &emit_scene(&ast)))
}

fn structure(type_path: &str, values: &[(&str, f32)]) -> BsnValue {
    let fields = values.iter().map(|(name, value)| BsnField { name: (*name).to_owned(), value: BsnValue::Float(*value as f64) }).collect();
    BsnValue::Struct(BsnStructData { type_path: type_path.to_owned(), fields: BsnStructFields(fields) })
}
