//! Skein's component values (glTF JSON) -> BSN text, guided by the game's type registry
//! (`registry.json` beside the import list; the game's editor writes it). Skein writes a
//! one-field tuple struct as its field (`Seat(Mute)` -> `"Mute"`) and glam vectors as arrays.

use std::path::Path;

use serde_json::{Map, Value};

/// The registry's file, beside the import list.
pub const REGISTRY: &str = "registry.json";

pub struct Types(Map<String, Value>);

impl Types {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error} (the game's editor writes it when it starts)", path.display()))?;
        Self::parse(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        match serde_json::from_str(text).map_err(|error| error.to_string())? {
            Value::Object(map) => Ok(Self(map)),
            _ => Err("not a type registry".into()),
        }
    }

    /// One component as BSN text.
    pub fn component(&self, type_path: &str, value: &Value) -> Result<String, String> {
        self.text(type_path, value).map_err(|error| format!("{type_path}: {error}"))
    }

    /// The entry of a type (`shader::<stem>` types carry their shader file).
    pub fn entry(&self, type_path: &str) -> Option<&Map<String, Value>> {
        self.0.get(type_path).and_then(Value::as_object)
    }

    fn schema(&self, type_path: &str) -> Result<&Map<String, Value>, String> {
        self.0.get(type_path).and_then(Value::as_object).ok_or_else(|| format!("type {type_path} is not in {REGISTRY} (renamed or removed in the code?)"))
    }

    /// A component kept as BSN text (`<type path>`, `<type path> { .. }`, `<type path>(..)`,
    /// or a unit variant `<enum path>::<Variant>`) must still be one of the game's types.
    pub fn known(&self, text: &str) -> Result<(), String> {
        let path = text.split(['{', '(']).next().unwrap_or(text).trim();
        let of_enum = path.rsplit_once("::").map(|(before, _)| before);
        if self.0.contains_key(path) || of_enum.is_some_and(|before| self.0.contains_key(before)) {
            return Ok(());
        }
        Err(format!("type {path} is not in {REGISTRY} (renamed or removed in the code?)"))
    }

    fn text(&self, path: &str, value: &Value) -> Result<String, String> {
        let schema = self.schema(path)?;
        match kind(schema) {
            "Value" => scalar(path, value),
            "Struct" => self.structure(path, schema, value),
            "TupleStruct" => Ok(format!("{path}({})", self.tuple(schema, value)?)),
            "Tuple" => Ok(format!("({})", self.tuple(schema, value)?)),
            "Enum" => self.variant(path, schema, value),
            "List" | "Array" | "Set" => {
                let item = type_ref(schema.get("items")).ok_or("a list without an item type")?;
                let list = value.as_array().ok_or("expected a list")?;
                Ok(format!("[{}]", self.each(list.iter().map(|v| (item, v)))?.join(", ")))
            }
            "Map" => {
                let to = type_ref(schema.get("valueType")).ok_or("a map without a value type")?;
                let object = value.as_object().ok_or("expected a map")?;
                let pairs = object.iter().map(|(key, item)| Ok(format!("({key:?}, {})", self.text(to, item)?))).collect::<Result<Vec<_>, String>>()?;
                Ok(format!("map[{}]", pairs.join(", ")))
            }
            other => Err(format!("{other} values are not converted")),
        }
    }

    fn each<'a>(&self, pairs: impl Iterator<Item = (&'a str, &'a Value)>) -> Result<Vec<String>, String> {
        pairs.map(|(path, value)| self.text(path, value)).collect()
    }

    /// A tuple's fields: Skein writes a one-field tuple as that field, others as a list.
    fn tuple(&self, schema: &Map<String, Value>, value: &Value) -> Result<String, String> {
        let items = refs(schema);
        let values: Vec<&Value> = match value {
            _ if items.len() == 1 => vec![value],
            Value::Array(list) => list.iter().collect(),
            _ => return Err("expected a list".into()),
        };
        if values.len() != items.len() {
            return Err(format!("{} values for {} fields", values.len(), items.len()));
        }
        Ok(self.each(items.iter().map(String::as_str).zip(values))?.join(", "))
    }

    fn structure(&self, path: &str, schema: &Map<String, Value>, value: &Value) -> Result<String, String> {
        let order = field_order(schema);
        let fields: Vec<(&String, &Value)> = match value {
            // glam vectors and the like, written as arrays in declaration order.
            Value::Array(list) if list.len() == order.len() => order.iter().zip(list).collect(),
            Value::Object(object) => order.iter().filter_map(|name| Some((name, object.get(name)?))).collect(),
            Value::Null => Vec::new(),
            _ => return Err(format!("expected the fields of {path}")),
        };
        if fields.is_empty() {
            return Ok(path.to_owned());
        }
        let props = schema.get("properties").and_then(Value::as_object).ok_or("fields on a type without fields")?;
        let body = fields
            .into_iter()
            .map(|(name, item)| {
                let field = type_ref(props.get(name)).ok_or(format!("no field {name}"))?;
                Ok(format!("{name}: {}", self.text(field, item)?))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(format!("{path} {{ {} }}", body.join(", ")))
    }

    fn variant(&self, path: &str, schema: &Map<String, Value>, value: &Value) -> Result<String, String> {
        let options = schema.get("oneOf").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if path.starts_with("core::option::Option<") {
            // Skein writes Some(x) as x and None as null.
            if value.is_null() {
                return Ok("core::option::Option::None".into());
            }
            let some = options.iter().filter_map(Value::as_object).find(|o| o.get("prefixItems").is_some()).ok_or("an option without a type")?;
            return Ok(format!("core::option::Option::Some({})", self.tuple(some, value)?));
        }
        match value {
            Value::String(name) => Ok(format!("{path}::{name}")),
            Value::Object(object) if object.len() == 1 => {
                let (name, data) = object.iter().next().unwrap();
                let option = options.iter().filter_map(Value::as_object).find(|o| o.get("shortPath").and_then(Value::as_str) == Some(name.as_str()));
                let option = option.ok_or(format!("no variant {name}"))?;
                let variant = format!("{path}::{name}");
                match kind(option) {
                    "Tuple" => Ok(format!("{variant}({})", self.tuple(option, data)?)),
                    _ => self.structure(&variant, option, data),
                }
            }
            _ => Err("expected a variant".into()),
        }
    }
}

fn kind(schema: &Map<String, Value>) -> &str {
    schema.get("kind").and_then(Value::as_str).unwrap_or_default()
}

/// `{"type": {"$ref": "#/$defs/<path>"}}` -> `<path>`.
fn type_ref(entry: Option<&Value>) -> Option<&str> {
    let text = entry?.get("type")?.get("$ref")?.as_str()?;
    Some(text.rsplit('/').next().unwrap_or(text))
}

fn refs(schema: &Map<String, Value>) -> Vec<String> {
    schema.get("prefixItems").and_then(Value::as_array).into_iter().flatten().filter_map(|p| type_ref(Some(p))).map(str::to_owned).collect()
}

/// Fields in declaration order: `required` keeps it; optional ones follow.
fn field_order(schema: &Map<String, Value>) -> Vec<String> {
    let mut order: Vec<String> = schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    for key in schema.get("properties").and_then(Value::as_object).into_iter().flat_map(|p| p.keys()) {
        if !order.contains(key) {
            order.push(key.clone());
        }
    }
    order
}

fn scalar(path: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::String(text) => Ok(format!("{text:?}")),
        Value::Number(number) if matches!(path, "f32" | "f64") => {
            let float = number.as_f64().unwrap_or_default();
            Ok(if float.fract() == 0.0 && float.abs() < 1e15 { format!("{float:.1}") } else { float.to_string() })
        }
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(format!("cannot write {value} as {path}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn types() -> Types {
        Types::parse(include_str!("test_types.json")).unwrap()
    }

    #[test]
    fn markers_tuples_and_vectors() {
        let types = types();
        assert_eq!(types.component("game::Marker", &json!({})).unwrap(), "game::Marker");
        assert_eq!(types.component("game::Seat", &json!("Mute")).unwrap(), "game::Seat(game::Role::Mute)");
        assert_eq!(
            types.component("game::Box", &json!({"size": [1.0, 2.0, 3.5], "trigger": true})).unwrap(),
            "game::Box { size: glam::Vec3 { x: 1.0, y: 2.0, z: 3.5 }, trigger: true }"
        );
        assert!(types.component("game::Missing", &json!({})).unwrap_err().contains("is not in registry.json"));
        assert!(types.known("game::Box { size: glam::Vec3 { x: 1.0 } }").is_ok() && types.known("game::Role::Mute").is_ok() && types.known("game::Seat(game::Role::Mute)").is_ok());
        assert!(types.known("game::Gone { a: 1 }").is_err() && types.known("game::Gone").is_err());
    }

    #[test]
    fn lists_and_options() {
        let types = types();
        assert_eq!(types.component("game::Clips", &json!({"clips": ["a.glb", "b.glb"], "next": null})).unwrap(), r#"game::Clips { clips: ["a.glb", "b.glb"], next: core::option::Option::None }"#);
        assert_eq!(types.component("game::Clips", &json!({"clips": [], "next": 2.0})).unwrap(), "game::Clips { clips: [], next: core::option::Option::Some(2.0) }");
    }
}
