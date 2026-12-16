//! The engine's boundary: it depends on nothing of the editor or a game. Fails when a manifest
//! of the engine names a path outside the engine. A game checks that the engine does not name
//! it with `fauri check-names`.

use std::path::{Path, PathBuf};

/// Every `Cargo.toml` below `folder`, build folders left out.
fn manifests(folder: &Path, found: &mut Vec<PathBuf>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        let name = item.file_name();
        if path.is_dir() && name != "target" && !name.to_string_lossy().starts_with('.') {
            manifests(&path, found);
        } else if name == "Cargo.toml" {
            found.push(path);
        }
    }
}

/// The values of `path = "..."` in a manifest.
fn paths(manifest: &str) -> Vec<&str> {
    manifest.lines().filter(|line| !line.trim_start().starts_with('#')).flat_map(|line| line.split("path").skip(1)).filter_map(|rest| rest.trim_start().strip_prefix('=')?.trim_start().strip_prefix('"')?.split('"').next()).collect()
}

#[test]
fn the_engine_depends_on_nothing_outside_it() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut found = Vec::new();
    manifests(&engine, &mut found);
    assert!(found.len() > 10, "the engine's manifests were not found below {}", engine.display());
    let mut problems = Vec::new();
    for manifest in &found {
        let text = std::fs::read_to_string(manifest).unwrap();
        for path in paths(&text) {
            let inside = manifest.parent().unwrap().join(path).canonicalize().is_ok_and(|path| path.starts_with(&engine));
            if !inside {
                problems.push(format!("{}: {path}", manifest.display()));
            }
        }
    }
    assert!(problems.is_empty(), "the engine names what is outside it:\n{}", problems.join("\n"));
}

#[test]
fn paths_are_read_from_a_manifest() {
    let manifest = "[lib]\npath = \"src/lib.rs\"\n# path = \"../no\"\nother = { path = \"../other\", version = \"1\" }\n";
    assert_eq!(paths(manifest), ["src/lib.rs", "../other"]);
}
