//! A material's nodes as the add-on writes them (`engine_export/nodes.py`): the nodes that
//! reach the surface, by name, each with its kind (Blender's `node.type`), its settings and
//! its inputs by socket identifier (by socket name for a node group) - a value, or the node
//! and output it is linked from.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
pub struct Graph {
    /// Back faces are not drawn.
    #[serde(default)]
    pub cull: bool,
    /// The node and output plugged into the material's surface.
    pub surface: (String, String),
    pub nodes: BTreeMap<String, Node>,
}

#[derive(Deserialize)]
pub struct Node {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub muted: bool,
    /// A muted node's outputs, each with the input Blender passes through to it (its
    /// `internal_links`); an output not here gives nothing (zero, black).
    #[serde(default)]
    pub through: BTreeMap<String, String>,
    /// The node's own settings: `operation`, `blend_type`, `image`, `group`, `value`...
    #[serde(default)]
    pub set: Map<String, Value>,
    #[serde(rename = "in", default)]
    pub inputs: BTreeMap<String, Input>,
}

#[derive(Deserialize)]
pub struct Input {
    /// A number, or a list of numbers (a colour, a vector); nothing for a shader socket.
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub from: Option<(String, String)>,
}

impl Node {
    /// A setting that is a word (`operation`), or nothing.
    pub fn text(&self, key: &str) -> &str {
        self.set.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn flag(&self, key: &str) -> bool {
        self.set.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
}

/// The numbers of a value: one, or a list's.
pub fn numbers(value: &Value) -> Vec<f64> {
    match value {
        Value::Array(list) => list.iter().filter_map(Value::as_f64).collect(),
        one => one.as_f64().into_iter().collect(),
    }
}

/// A number as the shader spells it (as the `f32` it is there); a negative one in brackets, so
/// it can follow an operator.
pub fn number(value: f64) -> String {
    let text = format!("{:?}", value as f32);
    if value < 0.0 { format!("({text})") } else { text }
}

pub fn vector(values: &[f64]) -> String {
    let at = |index: usize| number(values.get(index).copied().unwrap_or(0.0));
    format!("vec3<f32>({}, {}, {})", at(0), at(1), at(2))
}
