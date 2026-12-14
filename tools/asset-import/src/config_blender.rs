//! The `blender` section of an import list: `.glb` files exported from Blender (by
//! `editor/blender/export_glb.py`) converted to Jackdaw scenes (`.bsn`) with their meshes,
//! materials and textures. Sources are relative to the import list's folder, which also holds
//! `registry.json`, the game's component types (the game's editor writes it).
//!
//! ```ron
//! blender: Some((
//!     scenes: [
//!         // `prefab`: the file has one root, a prefab (`Prefab`, `PrefabEntityId`).
//!         (source: "art/export/manual.glb", target: "prefabs/manual.bsn", prefab: true),
//!     ],
//!     // Optional; these are the defaults.
//!     folders: [
//!         (folder: "art/scenes", target: "scenes"),
//!         (folder: "art/prefabs", target: "prefabs", prefab: true),
//!     ],
//! )),
//! ```
//!
//! `scenes` names files one by one. `folders` needs no line a file: every `.blend` below such a
//! folder is a source - `art/prefabs/props/chair.blend` is exported to
//! `art/prefabs/props/export/chair.glb` and becomes `prefabs/props/chair.bsn`. A list without
//! the section has the default folders. A file named in `scenes` is not taken twice.
//!
//! A target of this section is the Blender file's: the `unity` section leaves it alone.

use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlenderImport {
    #[serde(default)]
    pub scenes: Vec<BlenderJob>,
    #[serde(default = "default_folders")]
    pub folders: Vec<BlenderFolder>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlenderJob {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub prefab: bool,
}

/// A folder whose `.blend` files are sources, and the assets folder they become files of.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlenderFolder {
    pub folder: String,
    pub target: String,
    #[serde(default)]
    pub prefab: bool,
}

fn default_folders() -> Vec<BlenderFolder> {
    let folder = |folder: &str, target: &str, prefab| BlenderFolder { folder: folder.into(), target: target.into(), prefab };
    vec![folder("art/scenes", "scenes", false), folder("art/prefabs", "prefabs", true)]
}

impl Default for BlenderImport {
    fn default() -> Self {
        Self { scenes: Vec::new(), folders: default_folders() }
    }
}

impl BlenderImport {
    /// The named jobs, then one for each `.blend` found below the folders (by source);
    /// `base`: the import list's folder.
    pub fn jobs(&self, base: &Path) -> Vec<BlenderJob> {
        let mut found = Vec::new();
        for rule in &self.folders {
            walk(&base.join(&rule.folder), "", rule, &mut found);
        }
        found.retain(|job: &BlenderJob| !self.scenes.iter().any(|named| named.source == job.source));
        found.sort_by(|one, other| one.source.cmp(&other.source));
        self.scenes.iter().cloned().chain(found).collect()
    }
}

/// `below`: the path from the rule's folder to `dir`, with a trailing slash unless empty.
fn walk(dir: &Path, below: &str, rule: &BlenderFolder, found: &mut Vec<BlenderJob>) {
    let Ok(items) = std::fs::read_dir(dir) else { return };
    for item in items.flatten() {
        let (path, name) = (item.path(), item.file_name().to_string_lossy().into_owned());
        if path.is_dir() {
            // `export` holds the exports, not sources.
            if name != "export" && !name.starts_with('.') {
                walk(&path, &format!("{below}{name}/"), rule, found);
            }
        } else if let Some(stem) = name.strip_suffix(".blend") {
            found.push(BlenderJob { source: format!("{}/{below}export/{stem}.glb", rule.folder), target: format!("{}/{below}{stem}.bsn", rule.target), prefab: rule.prefab });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::Import;

    #[test]
    fn a_blender_section_parses() {
        let text = r#"(generator: "g", blender: Some((scenes: [(source: "art/export/a.glb", target: "prefabs/a.bsn", prefab: true), (source: "art/export/b.glb", target: "scenes/b.bsn")])))"#;
        let scenes = Import::parse(text).unwrap().blender.unwrap().scenes;
        assert_eq!(scenes.len(), 2);
        assert!(scenes[0].prefab && !scenes[1].prefab);
        assert_eq!(scenes[1].target, "scenes/b.bsn");
    }

    #[test]
    fn blend_files_below_the_folders_are_jobs_without_a_line() {
        let base = std::env::temp_dir().join(format!("asset-import-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for file in ["art/prefabs/props/chair.blend", "art/prefabs/props/export/chair.glb", "art/prefabs/lamp.blend", "art/prefabs/lamp.blend1", "art/scenes/room.blend", "art/old.blend"] {
            std::fs::create_dir_all(base.join(file).parent().unwrap()).unwrap();
            std::fs::write(base.join(file), "").unwrap();
        }
        // No section at all: the default folders; a named file is not taken twice.
        let text = r#"(generator: "g", blender: Some((scenes: [(source: "art/prefabs/export/lamp.glb", target: "prefabs/desk_lamp.bsn", prefab: true)])))"#;
        let jobs: Vec<(String, String, bool)> = Import::parse(text).unwrap().blender.unwrap().jobs(&base).into_iter().map(|job| (job.source, job.target, job.prefab)).collect();
        let job = |source: &str, target: &str, prefab| (source.to_owned(), target.to_owned(), prefab);
        assert_eq!(jobs, [job("art/prefabs/export/lamp.glb", "prefabs/desk_lamp.bsn", true), job("art/prefabs/props/export/chair.glb", "prefabs/props/chair.bsn", true), job("art/scenes/export/room.glb", "scenes/room.bsn", false)]);
        assert_eq!(super::BlenderImport::default().jobs(&base).len(), 3);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
