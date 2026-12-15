//! Components a scene names that this app does not know (no type registered under that path):
//! not applied, but kept as the file spells them ([`UnknownComponents`]), so a tool that loads
//! scenes of any game (an editor without the game's code) can still show them.

use bevy::prelude::*;
use jackdaw_bsn::{BsnPatch, BsnValue};

/// The components of this entity's scene node that were not applied, in the file's order.
#[derive(Component, Debug, Clone, Default)]
pub struct UnknownComponents(pub Vec<UnknownComponent>);

#[derive(Debug, Clone, PartialEq)]
pub struct UnknownComponent {
    /// Its type path as the file names it.
    pub type_path: String,
    /// Its fields as text (`name`, `value`); a tuple's fields are named by their index.
    pub fields: Vec<(String, String)>,
}

/// What a patch of an unknown type says.
pub(crate) fn describe(patch: &BsnPatch) -> Option<UnknownComponent> {
    let (type_path, fields) = match patch {
        BsnPatch::Type(path) => (path.clone(), Vec::new()),
        BsnPatch::Struct(data) => (data.type_path.clone(), data.fields.0.iter().map(|field| (field.name.clone(), text(&field.value))).collect()),
        BsnPatch::TupleStruct(data) => (data.type_path.clone(), data.values.iter().enumerate().map(|(index, value)| (index.to_string(), text(value))).collect()),
        _ => return None,
    };
    Some(UnknownComponent { type_path, fields })
}

/// A value as short text: numbers to three decimals, type paths without their modules.
pub fn text(value: &BsnValue) -> String {
    match value {
        BsnValue::Float(number) => format!("{number:.3}"),
        BsnValue::Int(number) => number.to_string(),
        BsnValue::Bool(flag) => flag.to_string(),
        BsnValue::String(text) => format!("\"{text}\""),
        BsnValue::Type(path) => short(path).to_owned(),
        BsnValue::Struct(data) => {
            let fields: Vec<String> = data.fields.0.iter().map(|field| format!("{}: {}", field.name, text(&field.value))).collect();
            format!("{} {{ {} }}", short(&data.type_path), fields.join(", "))
        }
        BsnValue::TupleStruct(data) => format!("{}({})", short(&data.type_path), data.values.iter().map(text).collect::<Vec<_>>().join(", ")),
        BsnValue::List(values) => format!("[{}]", values.iter().map(text).collect::<Vec<_>>().join(", ")),
        BsnValue::Map(pairs) => format!("{{{}}}", pairs.iter().map(|(key, value)| format!("{}: {}", text(key), text(value))).collect::<Vec<_>>().join(", ")),
    }
}

/// A type path's last segment; an enum variant keeps its enum (`Role::Blind`).
pub fn short(path: &str) -> &str {
    let mut parts = path.rsplitn(3, "::");
    let last = parts.next().unwrap_or(path);
    match parts.next() {
        Some(before) if before.chars().next().is_some_and(char::is_uppercase) => &path[path.len() - before.len() - 2 - last.len()..],
        _ => last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_lose_their_modules() {
        assert_eq!(short("game::markers::Seat"), "Seat");
        assert_eq!(short("game::markers::Role::Blind"), "Role::Blind");
        assert_eq!(short("Plain"), "Plain");
    }

    #[test]
    fn values_read_as_the_file_spells_them() {
        let value = BsnValue::List(vec![BsnValue::Float(0.5), BsnValue::Int(3), BsnValue::Type("a::Role::Mute".into()), BsnValue::String("x".into())]);
        assert_eq!(text(&value), "[0.500, 3, Role::Mute, \"x\"]");
    }
}
