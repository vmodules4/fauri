//! The import list a game hands to the converter (a RON file, e.g. `<game>/import.ron`).
//!
//! ```ron
//! (
//!     generator: "my-game asset-import",   // glTF `asset.generator` of every written .glb
//!     models: [ (source: "Assets/Models/Gem.fbx", name: "gem", scale: 38.0) ],
//!     copies: [ (source: "Assets/Textures/Gem.png", target: "textures/gem.png") ],
//!     skybox: Some((
//!         source: "Assets/Skybox/panorama.png", target: "textures/skybox.png",
//!         face: 1024, rotation_degrees: 196.0, vertical_offset: -0.13, saturation: 1.2,
//!     )),
//! )
//! ```
//!
//! Source paths are relative to the Unity project root, targets to the output directory.
//! Optional `unity: Some((...))`: scenes and prefabs, see `config_unity.rs`; `blender: Some((...))`:
//! `.glb` files from Blender, see `config_blender.rs`.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Import {
    /// Written as `asset.generator` into every converted `.glb`.
    pub generator: String,
    #[serde(default)]
    pub models: Vec<Model>,
    #[serde(default)]
    pub copies: Vec<Copy>,
    #[serde(default)]
    pub skybox: Option<Skybox>,
    /// Unity scenes / prefabs / clips (see `config_unity.rs`).
    #[serde(default)]
    pub unity: Option<crate::config_unity::UnityImport>,
    /// Scenes and prefabs exported from Blender (see `config_blender.rs`).
    #[serde(default)]
    pub blender: Option<crate::config_blender::BlenderImport>,
}

/// An FBX file -> `models/<name>/<node>_<slot>.glb`, one file per (mesh node, material slot).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Model {
    pub source: String,
    /// Output folder under `models/`. A name ending in `_mirror` bakes the mesh mirrored in X
    /// (winding restored), so no negative scale is needed at runtime.
    pub name: String,
    /// Unity's `globalScale` of the model importer.
    pub scale: f32,
}

/// A file copied as it is (texture, sound, font).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Copy {
    pub source: String,
    pub target: String,
}

/// A panorama -> a vertical strip of 6 cube faces (see `sky.rs`), with the values of the
/// original skybox material baked in.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Skybox {
    pub source: String,
    pub target: String,
    /// Edge of one cube face in pixels.
    pub face: u32,
    /// Rotation about Y, degrees.
    pub rotation_degrees: f32,
    /// Shift of the lookup direction along Y before sampling.
    pub vertical_offset: f32,
    /// 1 keeps the colours; above 1 saturates.
    pub saturation: f32,
}

impl Import {
    pub fn parse(text: &str) -> Result<Import, String> {
        ron::from_str(text).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_list_parses() {
        let text = r#"(
            generator: "test asset-import",
            // a comment
            models: [ (source: "Assets/A.fbx", name: "a", scale: 38.0), (source: "Assets/A.fbx", name: "a_mirror", scale: 1.0) ],
            copies: [ (source: "Assets/T.png", target: "textures/t.png") ],
            skybox: Some((source: "Assets/S.png", target: "textures/skybox.png", face: 1024,
                rotation_degrees: 196.0, vertical_offset: -0.13, saturation: 1.2)),
        )"#;
        let import = Import::parse(text).unwrap();
        assert_eq!(import.generator, "test asset-import");
        assert_eq!(import.models.len(), 2);
        assert_eq!(import.models[0], Model { source: "Assets/A.fbx".into(), name: "a".into(), scale: 38.0 });
        assert_eq!(import.copies, vec![Copy { source: "Assets/T.png".into(), target: "textures/t.png".into() }]);
        let sky = import.skybox.unwrap();
        assert_eq!((sky.face, sky.rotation_degrees, sky.vertical_offset, sky.saturation), (1024, 196.0, -0.13, 1.2));
    }

    #[test]
    fn copies_and_skybox_are_optional() {
        let import = Import::parse(r#"(generator: "g", models: [])"#).unwrap();
        assert!(import.copies.is_empty() && import.skybox.is_none());
    }
}
