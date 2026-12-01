//! Reading parsed YAML values the way Unity writes them: numbers, vectors (`{x, y, z}`),
//! colours (`{r, g, b, a}`), object references (`{fileID, guid, type}`).

use super::yaml::Value;

/// A reference to an object: `fileID` in the file named by `guid` (this file when absent).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    pub file_id: i64,
    pub guid: Option<String>,
}

impl ObjectRef {
    pub fn is_null(&self) -> bool {
        self.file_id == 0 && self.guid.is_none()
    }
}

/// GUID of Unity's built-in resources (`Library/unity default resources`).
pub const BUILTIN_GUID: &str = "0000000000000000e000000000000000";

static EMPTY: Vec<Value> = Vec::new();

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// Follows a dotted path (`m_Shadows.m_Type`).
    pub fn path(&self, path: &str) -> Option<&Value> {
        path.split('.').try_fold(self, |value, key| value.get(key))
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Scalar(text) => Some(text),
            _ => None,
        }
    }

    pub fn f32(&self) -> Option<f32> {
        self.str().and_then(|text| text.parse().ok())
    }

    pub fn i64(&self) -> Option<i64> {
        self.str().and_then(|text| text.parse().ok())
    }

    /// The items of a sequence (none for anything else).
    pub fn seq(&self) -> &[Value] {
        match self {
            Value::Seq(items) => items,
            _ => &EMPTY,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Map(entries) => entries,
            _ => &[],
        }
    }

    fn field(&self, key: &str, default: f32) -> f32 {
        self.get(key).and_then(Value::f32).unwrap_or(default)
    }

    pub fn vec2(&self) -> [f32; 2] {
        [self.field("x", 0.0), self.field("y", 0.0)]
    }

    pub fn vec3(&self) -> [f32; 3] {
        [self.field("x", 0.0), self.field("y", 0.0), self.field("z", 0.0)]
    }

    /// `{x, y, z, w}` with w defaulting to 1 (a rotation).
    pub fn quat(&self) -> [f32; 4] {
        [self.field("x", 0.0), self.field("y", 0.0), self.field("z", 0.0), self.field("w", 1.0)]
    }

    pub fn color(&self) -> [f32; 4] {
        [self.field("r", 0.0), self.field("g", 0.0), self.field("b", 0.0), self.field("a", 1.0)]
    }

    pub fn object_ref(&self) -> Option<ObjectRef> {
        let file_id = self.get("fileID")?.i64()?;
        let guid = self.get("guid").and_then(Value::str).map(str::to_owned);
        Some(ObjectRef { file_id, guid })
    }
}

/// `m_GameObject: {fileID: n}` and the like, as a local file id (0 when absent).
pub fn local_ref(body: &Value, key: &str) -> i64 {
    body.get(key).and_then(Value::object_ref).map(|r| r.file_id).unwrap_or(0)
}

pub fn flag(body: &Value, key: &str, default: bool) -> bool {
    body.get(key).and_then(Value::i64).map(|value| value != 0).unwrap_or(default)
}
