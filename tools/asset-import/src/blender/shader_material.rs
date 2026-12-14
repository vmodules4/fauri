//! A Blender material carrying a shader component (`shader::<stem>`, the types the editor lists
//! for the project's material shaders) -> an `eng_material::ShaderMaterial` file in the form the
//! game's material files have: the shader file (from the type's `"shader"`), the pipeline state
//! where not the default, the parameters by name (alphabetical, each list on one line) and the
//! texture slots. A material made of Blender's nodes (`nodes`) is written in the same form.

use serde_json::{Map, Value};

pub const MATERIAL: &str = "eng_material::ShaderMaterial";
const SLOTS: [&str; 4] = ["texture0", "texture1", "texture2", "texture3"];
const STATE: [&str; 4] = ["blend", "cull", "depth_write", "order"];

/// The pipeline state of a material file.
pub struct State<'a> {
    pub blend: &'a str,
    pub cull: &'a str,
    pub depth_write: bool,
    pub order: f64,
}

/// The file's text for material `name`; `schema` is the shader type's entry in `types.json`.
pub fn write(name: &str, schema: &Map<String, Value>, value: &Value) -> Result<String, String> {
    let shader = schema.get("shader").and_then(Value::as_str).ok_or("a shader type without its file (fetch the registry again)")?;
    let value = value.as_object().ok_or("expected the shader's fields")?;
    let word = |key: &str, default: &'static str| value.get(key).and_then(Value::as_str).unwrap_or(default).to_owned();
    let (blend, cull) = (word("blend", "Opaque"), word("cull", "Back"));
    let state = State { blend: &blend, cull: &cull, depth_write: value.get("depth_write").and_then(Value::as_bool) != Some(false), order: value.get("order").and_then(Value::as_f64).unwrap_or(0.0) };
    let mut params: Vec<(String, Vec<f64>)> = value
        .iter()
        .filter(|(key, _)| !STATE.contains(&key.as_str()) && !SLOTS.contains(&key.as_str()))
        .map(|(key, item)| Ok((key.clone(), numbers(key, item)?)))
        .collect::<Result<_, String>>()?;
    params.sort_by(|a, b| a.0.cmp(&b.0));
    let textures: Vec<(usize, &str)> = SLOTS.iter().enumerate().filter_map(|(slot, key)| Some((slot, value.get(*key)?.as_str().filter(|path| !path.is_empty())?))).collect();
    Ok(text(name, shader, &state, &params, &textures))
}

/// A material file: the shader, the state where not the default, the parameters by name (in
/// the order given, each list on one line, as the f32 the shader reads) and the texture slots.
pub fn text(name: &str, shader: &str, state: &State, params: &[(String, Vec<f64>)], textures: &[(usize, &str)]) -> String {
    let mut out = format!("// jackdaw asset {MATERIAL}\n#{}\n{MATERIAL} {{\n    shader: {shader:?},\n", node_name(name));
    for (key, variant, default) in [("blend", state.blend, "Opaque"), ("cull", state.cull, "Back")] {
        if variant != default {
            out += &format!("    {key}: {variant},\n");
        }
    }
    if !state.depth_write {
        out += "    depth_write: false,\n";
    }
    if state.order != 0.0 {
        out += &format!("    order: {:?},\n", state.order as f32 as f64);
    }
    out += "    params: map[\n";
    for (key, list) in params {
        let list: Vec<String> = list.iter().map(|v| format!("{:?}", *v as f32 as f64)).collect();
        out += &format!("        ({key:?}, [{}]),\n", list.join(", "));
    }
    out += "    ],\n";
    for (slot, path) in textures {
        out += &format!("    texture{slot}: {path:?},\n");
    }
    out += "}\n";
    out
}

/// A node name as Jackdaw writes it: bare when an identifier, quoted otherwise.
fn node_name(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { name.to_owned() } else { format!("{name:?}") }
}

/// A parameter's numbers, as the f32 the shader reads (written as the files do: f32 widened).
fn numbers(key: &str, item: &Value) -> Result<Vec<f64>, String> {
    let list: Vec<&Value> = match item {
        Value::Array(list) => list.iter().collect(),
        one => vec![one],
    };
    list.into_iter().map(|v| v.as_f64().map(|f| f as f32 as f64).ok_or(format!("parameter {key}: {v} is not a number"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_like_the_game_files() {
        let schema = json!({"shader": "shaders/glow.wgsl"});
        let value = json!({"intensity": 0.6000000238418579, "color": [1.0, 0.5, 0.25, 1.0], "blend": "Add", "cull": "Back", "depth_write": false, "order": 0.0, "texture0": "", "texture1": "textures/t.png", "texture2": "", "texture3": ""});
        let text = write("m_glow", schema.as_object().unwrap(), &value).unwrap();
        let expected = "// jackdaw asset eng_material::ShaderMaterial\n#m_glow\neng_material::ShaderMaterial {\n    shader: \"shaders/glow.wgsl\",\n    blend: Add,\n    depth_write: false,\n    params: map[\n        (\"color\", [1.0, 0.5, 0.25, 1.0]),\n        (\"intensity\", [0.6000000238418579]),\n    ],\n    texture1: \"textures/t.png\",\n}\n";
        assert_eq!(text, expected);
    }
}
