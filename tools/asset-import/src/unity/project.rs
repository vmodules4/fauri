//! A Unity project on disk: assets by GUID (from every `.meta` under `Assets/` and the package
//! cache), their `.meta` import settings, and parsed YAML files.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::yaml::{self, Document, Value};

pub struct Project {
    pub root: PathBuf,
    /// GUID -> asset path relative to the root (forward slashes).
    by_guid: HashMap<String, String>,
}

impl Project {
    pub fn open(root: &Path) -> Result<Project, String> {
        let mut by_guid = HashMap::new();
        for dir in ["Assets", "Packages", "Library/PackageCache"] {
            let start = root.join(dir);
            if start.is_dir() {
                index(&start, root, &mut by_guid);
            }
        }
        if by_guid.is_empty() {
            return Err(format!("no .meta files under {}", root.display()));
        }
        Ok(Project { root: root.to_path_buf(), by_guid })
    }

    /// The asset with this GUID, relative to the project root.
    pub fn path(&self, guid: &str) -> Option<&str> {
        self.by_guid.get(guid).map(String::as_str)
    }

    pub fn abs(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// The GUID of an asset path relative to the root.
    pub fn guid_of(&self, relative: &str) -> Option<String> {
        let meta = self.meta(relative).ok()?;
        meta.get("guid").and_then(Value::str).map(str::to_owned)
    }

    /// The asset's `.meta` file, parsed.
    pub fn meta(&self, relative: &str) -> Result<Value, String> {
        let path = self.abs(&format!("{relative}.meta"));
        let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        yaml::parse_value(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// The documents of a scene / prefab / material / clip file.
    pub fn documents(&self, relative: &str) -> Result<Vec<Document>, String> {
        let path = self.abs(relative);
        let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        yaml::parse_documents(&text).map_err(|error| format!("{relative}: {error}"))
    }

    /// The name a `.shader` file declares (`Shader "Universal Render Pipeline/Lit"`).
    pub fn shader_name(&self, guid: &str) -> Option<String> {
        let path = self.path(guid)?;
        let text = fs::read_to_string(self.abs(path)).ok()?;
        let start = text.find("Shader \"")? + 8;
        let end = text[start..].find('"')? + start;
        Some(text[start..end].to_owned())
    }
}

/// Records the GUID of every `.meta` below `dir`.
fn index(dir: &Path, root: &Path, by_guid: &mut HashMap<String, String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            index(&path, root, by_guid);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("meta") {
            continue;
        }
        let Some(guid) = read_guid(&path) else { continue };
        let asset = path.with_extension("");
        let relative = asset.strip_prefix(root).unwrap_or(&asset).to_string_lossy().replace('\\', "/");
        by_guid.insert(guid, relative);
    }
}

/// The `guid:` line near the top of a `.meta` file.
fn read_guid(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines().take(4).find_map(|line| line.strip_prefix("guid: ")).map(|guid| guid.trim().to_owned())
}

/// A file name usable in asset paths and as a Jackdaw asset name: the stem, with characters
/// other than letters, digits, `-`, `_` and `.` replaced by `_`, lower case, and `m_` in front
/// when it would start with a digit.
pub fn file_key(path: &str) -> String {
    let stem = Path::new(path).file_stem().and_then(|stem| stem.to_str()).unwrap_or(path);
    let key: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c.to_ascii_lowercase() } else { '_' })
        .collect();
    if key.starts_with(|c: char| c.is_ascii_digit()) { format!("m_{key}") } else { key }
}
