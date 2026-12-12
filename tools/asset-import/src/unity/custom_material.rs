//! Materials of custom shaders -> the engine's data material (`eng_material::ShaderMaterial`), as
//! a Jackdaw asset file: the shader file, the pipeline state, and the import list's
//! [`ShaderMap`] fields - texture slots (`texture0`..`texture3`) and parameters by the names of
//! the shader's parameter struct (`params: map[("name", [values])]`). No game type: the shader
//! file and the data are the material.

use jackdaw_bsn::{BsnField, BsnPatch, BsnStructData, BsnStructFields, BsnValue, SceneBsnAst, emit_scene, with_asset_header};

use super::material::{UnityMaterial, linear_color};
use super::textures::Textures;
use crate::config_unity::{Property, ShaderMap};

/// The material type every such file holds.
pub const MATERIAL: &str = "eng_material::ShaderMaterial";

/// The file's text.
pub fn write(unity: &UnityMaterial, map: &ShaderMap, textures: &mut Textures) -> Result<String, String> {
    write_with(unity, map, |guid| textures.convert(guid))
}

/// The same, `texture` converting a texture (by GUID) to its asset path.
fn write_with(unity: &UnityMaterial, map: &ShaderMap, mut texture: impl FnMut(&str) -> Result<String, String>) -> Result<String, String> {
    let mut fields = vec![BsnField { name: "shader".into(), value: BsnValue::String(map.wgsl.clone()) }];
    for (name, value) in [("blend", &map.blend), ("cull", &map.cull)] {
        if let Some(value) = value {
            fields.push(BsnField { name: name.into(), value: BsnValue::Type(value.clone()) });
        }
    }
    if let Some(write) = map.depth_write {
        fields.push(BsnField { name: "depth_write".into(), value: BsnValue::Bool(write) });
    }
    let mut params = Vec::new();
    let mut slots = Vec::new();
    for field in &map.fields {
        // Unity stores vectors among the colours (`{r, g, b, a}`); a property the material does
        // not save is left out (zero in the shader).
        let values: Option<Vec<f32>> = match &field.from {
            Property::Texture(name) => {
                if !field.field.starts_with("texture") {
                    return Err(format!("{}: a texture goes to a slot `texture0`..`texture3`, not `{}`", map.shader, field.field));
                }
                if let Some(slot) = unity.texture(name) {
                    slots.push(BsnField { name: field.field.clone(), value: BsnValue::String(texture(slot.guid.as_deref().unwrap())?) });
                }
                continue;
            }
            Property::Float(name) => unity.floats.get(name).map(|v| vec![*v]),
            Property::Color(name) => unity.colors.get(name).map(|c| linear_color(*c).to_vec()),
            Property::Vector(name) => unity.colors.get(name).map(|c| c.to_vec()),
            Property::Direction(name) => unity.colors.get(name).map(|c| vec![c[0], c[1], -c[2]]),
        };
        if let Some(values) = values {
            let list = values.iter().map(|v| BsnValue::Float(*v as f64)).collect();
            params.push((BsnValue::String(field.field.clone()), BsnValue::List(list)));
        }
    }
    fields.push(BsnField { name: "params".into(), value: BsnValue::Map(params) });
    fields.extend(slots);
    let mut ast = SceneBsnAst::default();
    let name = super::project::file_key(&unity.source);
    let node = ast.create_entity_node(vec![BsnPatch::Name(name), BsnPatch::Struct(BsnStructData { type_path: MATERIAL.into(), fields: BsnStructFields(fields) })]);
    ast.add_to_roots(node);
    Ok(with_asset_header(MATERIAL, &emit_scene(&ast)))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::config_unity::FieldMap;

    #[test]
    fn writes_a_shader_material() {
        let map: ShaderMap = ron::from_str(
            r#"(shader: "My/Glow", wgsl: "shaders/glow.wgsl", blend: Some("Add"), cull: Some("None"), depth_write: Some(false), fields: [
                (field: "strength", from: Float("_Strength")),
                (field: "up", from: Direction("_Up")),
                (field: "missing", from: Float("_Missing")),
            ])"#,
        )
        .expect("config");
        assert_eq!(map.fields[0], FieldMap { field: "strength".into(), from: Property::Float("_Strength".into()) });
        let unity = UnityMaterial {
            name: "glow".into(),
            source: "Assets/Glow.mat".into(),
            shader: "My/Glow".into(),
            keywords: Vec::new(),
            render_queue: 3000,
            textures: HashMap::new(),
            floats: HashMap::from([("_Strength".to_owned(), 2.5)]),
            colors: HashMap::from([("_Up".to_owned(), [0.0, 1.0, 0.5, 0.0])]),
        };
        let text = write_with(&unity, &map, |_| unreachable!("no textures")).expect("written");
        assert!(text.starts_with("// jackdaw asset eng_material::ShaderMaterial"), "{text}");
        // The emitter lays lists out a value a line: compare without white space.
        let compact: String = text.split_whitespace().collect();
        for part in ["shader:\"shaders/glow.wgsl\"", "blend:Add", "cull:None", "depth_write:false", "(\"strength\",[2.5,])", "(\"up\",[0.0,1.0,-0.5,])"] {
            assert!(compact.contains(part), "{part} in\n{text}");
        }
        assert!(!text.contains("missing"), "{text}");
    }
}
