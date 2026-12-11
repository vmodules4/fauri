//! A game project as the editor and the hub see it: a folder with a `project.ron`.
//!
//! ```ron
//! (
//!     name: "My Game",
//!     // The assets folder, relative to the project folder.
//!     assets: "assets",
//!     // Its folders the Project panel lists.
//!     folders: ["scenes", "prefabs"],
//!     // A package of the project's Cargo workspace that is the editor with the game's own
//!     // components and materials (it calls `eng_editor::run`); without it the engine's editor
//!     // opens the project and shows the game's components as the files spell them.
//!     editor: Some("my-game-editor"),
//! )
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The project file's name in a project folder.
pub const PROJECT_FILE: &str = "project.ron";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default = "default_assets")]
    pub assets: String,
    #[serde(default = "default_folders")]
    pub folders: Vec<String>,
    #[serde(default)]
    pub editor: Option<String>,
}

fn default_assets() -> String {
    "assets".into()
}

fn default_folders() -> Vec<String> {
    vec!["scenes".into(), "prefabs".into()]
}

impl Project {
    /// Reads `dir/project.ron`.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let file = dir.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        Self::parse(&text).map_err(|error| format!("{}: {error}", file.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|error| error.to_string())
    }

    /// The assets folder of the project in `dir`.
    pub fn asset_dir(&self, dir: &Path) -> PathBuf {
        dir.join(&self.assets)
    }
}

/// The Cargo workspace a project folder belongs to: the nearest folder at or above it with a
/// `Cargo.toml` that has a `[workspace]` section.
pub fn workspace_of(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|folder| std::fs::read_to_string(folder.join("Cargo.toml")).is_ok_and(|text| text.lines().any(|line| line.trim() == "[workspace]")))
        .map(Path::to_path_buf)
}

/// Every project folder at most `depth` folders below `root` (not in `target`, `vendor` or
/// hidden folders), by path.
pub fn discover(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(root, depth, &mut found);
    found.sort();
    found
}

fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if dir.join(PROJECT_FILE).is_file() {
        found.push(dir.to_path_buf());
    }
    if depth == 0 {
        return;
    }
    let Ok(items) = std::fs::read_dir(dir) else { return };
    for item in items.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if item.path().is_dir() && !name.starts_with('.') && !matches!(name.as_str(), "target" | "vendor" | "node_modules") {
            walk(&item.path(), depth - 1, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_file_reads_with_defaults() {
        let project = Project::parse(r#"(name: "Game", editor: Some("game-editor"))"#).unwrap();
        assert_eq!(project, Project { name: "Game".into(), assets: "assets".into(), folders: vec!["scenes".into(), "prefabs".into()], editor: Some("game-editor".into()) });
        assert!(Project::parse("(assets: \"x\")").is_err());
    }

    #[test]
    fn projects_and_their_workspace_are_found() {
        let root = std::env::temp_dir().join(format!("eng-editor-projects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["games/a", "games/b/inner", "target/c", "games/a/deep/deeper/d"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join(PROJECT_FILE), "(name: \"x\")").unwrap();
        }
        std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
        assert_eq!(discover(&root, 3), [root.join("games/a"), root.join("games/b/inner")]);
        assert_eq!(workspace_of(&root.join("games/a")), Some(root.clone()));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
