//! The `blender` section of an import list: `.glb` files exported from Blender (by
//! `editor/blender/export_glb.py`) converted to Jackdaw scenes (`.bsn`) with their meshes,
//! materials and textures. Sources are relative to the import list's folder; each source's
//! folder holds `types.json`, the component types Skein used (written by the same export).
//!
//! ```ron
//! blender: Some((
//!     scenes: [
//!         // `prefab`: the file has one root, a prefab (`Prefab`, `PrefabEntityId`).
//!         (source: "art/export/manual.glb", target: "prefabs/manual.bsn", prefab: true),
//!     ],
//! )),
//! ```
//!
//! A target listed here is the Blender file's: the `unity` section leaves it alone.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlenderImport {
    pub scenes: Vec<BlenderJob>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlenderJob {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub prefab: bool,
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
}
