//! A Unity material (`.mat`, class 21): its shader's name, keywords, render queue and saved
//! properties (textures with tiling, floats, colours), with a material variant's parent
//! properties filled in.

use std::collections::HashMap;

use super::project::Project;
use super::yaml::Value;

#[derive(Debug, Clone, Default)]
pub struct TextureSlot {
    pub guid: Option<String>,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct UnityMaterial {
    pub name: String,
    /// The asset path of the `.mat`.
    pub source: String,
    pub shader: String,
    pub keywords: Vec<String>,
    pub render_queue: i64,
    pub textures: HashMap<String, TextureSlot>,
    pub floats: HashMap<String, f32>,
    pub colors: HashMap<String, [f32; 4]>,
}

impl UnityMaterial {
    pub fn load(project: &Project, guid: &str) -> Result<UnityMaterial, String> {
        Self::load_depth(project, guid, 0)
    }

    fn load_depth(project: &Project, guid: &str, depth: usize) -> Result<UnityMaterial, String> {
        let path = project.path(guid).ok_or_else(|| format!("material {guid} not in the project"))?.to_owned();
        let docs = project.documents(&path)?;
        let doc = docs.iter().find(|doc| doc.class_id == 21).ok_or_else(|| format!("{path}: no Material"))?;
        let body = &doc.body;
        let mut material = match body.get("m_Parent").and_then(Value::object_ref).and_then(|r| r.guid) {
            Some(parent) if depth < 8 => Self::load_depth(project, &parent, depth + 1)?,
            _ => UnityMaterial::default(),
        };
        material.name = body.get("m_Name").and_then(Value::str).unwrap_or_default().to_owned();
        material.source = path.clone();
        if let Some(shader) = body.get("m_Shader").and_then(Value::object_ref) {
            let guid = shader.guid.unwrap_or_default();
            material.shader = project.shader_name(&guid).ok_or_else(|| format!("{path}: shader {guid} not found"))?;
        }
        if let Some(keywords) = body.get("m_ValidKeywords") {
            material.keywords = keywords.seq().iter().filter_map(Value::str).map(str::to_owned).collect();
        }
        material.render_queue = body.get("m_CustomRenderQueue").and_then(Value::i64).unwrap_or(-1);
        let saved = body.get("m_SavedProperties").cloned().unwrap_or(Value::Null);
        for (name, slot) in entries(&saved, "m_TexEnvs") {
            let texture = slot.get("m_Texture").and_then(Value::object_ref).filter(|r| !r.is_null());
            let scale = slot.get("m_Scale").map(Value::vec2).unwrap_or([1.0, 1.0]);
            let offset = slot.get("m_Offset").map(Value::vec2).unwrap_or_default();
            material.textures.insert(name, TextureSlot { guid: texture.and_then(|r| r.guid), scale, offset });
        }
        for key in ["m_Floats", "m_Ints"] {
            for (name, value) in entries(&saved, key) {
                if let Some(value) = value.f32() {
                    material.floats.insert(name, value);
                }
            }
        }
        for (name, value) in entries(&saved, "m_Colors") {
            material.colors.insert(name, value.color());
        }
        Ok(material)
    }

    pub fn float(&self, name: &str, default: f32) -> f32 {
        self.floats.get(name).copied().unwrap_or(default)
    }

    pub fn color(&self, name: &str, default: [f32; 4]) -> [f32; 4] {
        self.colors.get(name).copied().unwrap_or(default)
    }

    /// A texture slot with a texture assigned.
    pub fn texture(&self, name: &str) -> Option<&TextureSlot> {
        self.textures.get(name).filter(|slot| slot.guid.is_some())
    }

    pub fn has_keyword(&self, keyword: &str) -> bool {
        self.keywords.iter().any(|k| k == keyword)
    }
}

/// `- _Name: value` entries of a saved-properties list, or `_Name: value` of a mapping (some
/// files are written that way).
fn entries(saved: &Value, key: &str) -> Vec<(String, Value)> {
    match saved.get(key) {
        Some(Value::Map(entries)) => entries.clone(),
        Some(list) => list.seq().iter().flat_map(|item| item.entries().iter().cloned()).collect(),
        None => Vec::new(),
    }
}

/// sRGB-encoded component (Unity's colour fields) to linear; values above 1 (HDR colours)
/// follow the same curve, as Unity's `Color.linear` does.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn linear_color(c: [f32; 4]) -> [f32; 4] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), c[3]]
}
