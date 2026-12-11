//! The Project panel's files: the `.bsn` files under the viewer's folders of the assets folder
//! (subfolders too), as asset paths, and the rows the panel shows of them: a row per folder,
//! which folds, and its files under it.

use std::path::{Path, PathBuf};

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use crate::Act;

/// The listed files, scanned again every second (a new file shows up by itself).
#[derive(Resource)]
pub(crate) struct ViewerFiles {
    pub dir: PathBuf,
    pub folders: Vec<String>,
    pub entries: Vec<Entry>,
    pub folded: HashSet<String>,
    next_scan: f32,
}

pub(crate) fn plugin(app: &mut App, dir: PathBuf, folders: Vec<String>) {
    let entries = scan(&dir, &folders);
    app.insert_resource(ViewerFiles { dir, folders, entries, folded: HashSet::new(), next_scan: 1.0 }).add_systems(Update, (rescan, fold));
}

fn rescan(time: Res<Time<Real>>, mut files: ResMut<ViewerFiles>) {
    let now = time.elapsed_secs();
    if now < files.next_scan {
        return;
    }
    // Only a different list counts as a change (the panel is built again on a change).
    files.bypass_change_detection().next_scan = now + 1.0;
    let found = scan(&files.dir, &files.folders);
    if found != files.entries {
        files.entries = found;
    }
}

fn fold(mut acts: MessageReader<Act>, mut files: ResMut<ViewerFiles>) {
    for act in acts.read() {
        if let Act::Fold(folder) = act
            && !files.folded.remove(folder)
        {
            files.folded.insert(folder.clone());
        }
    }
}

/// A scene or prefab file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its asset path (`prefabs/manual.bsn`).
    pub path: String,
    /// The folder it is in, relative to the assets folder (`prefabs`, `prefabs/case`).
    pub folder: String,
}

/// Every `.bsn` file under `folders` of `asset_dir`: the folders in their order, in each its
/// subfolders by name, the files by name.
pub fn scan(asset_dir: &Path, folders: &[String]) -> Vec<Entry> {
    let mut found = Vec::new();
    for folder in folders {
        let mut in_folder = Vec::new();
        walk(&asset_dir.join(folder), folder, &mut in_folder);
        in_folder.sort_by(|a, b| (&a.folder, &a.path).cmp(&(&b.folder, &b.path)));
        found.extend(in_folder);
    }
    found
}

fn walk(dir: &Path, folder: &str, found: &mut Vec<Entry>) {
    let Ok(items) = std::fs::read_dir(dir) else { return };
    for item in items.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let path = item.path();
        if path.is_dir() {
            walk(&path, &format!("{folder}/{name}"), found);
        } else if name.ends_with(".bsn") {
            found.push(Entry { path: format!("{folder}/{name}"), folder: folder.to_owned() });
        }
    }
}

/// A row of the panel's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Folder { folder: String, open: bool, files: usize },
    /// `name`: the file's name without its folder and extension.
    File { path: String, name: String },
}

/// The rows of `entries` (as [`scan`] orders them), the files of `folded` folders left out.
pub fn rows(entries: &[Entry], folded: &HashSet<String>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if index == 0 || entries[index - 1].folder != entry.folder {
            let files = entries.iter().filter(|other| other.folder == entry.folder).count();
            rows.push(Row::Folder { folder: entry.folder.clone(), open: !folded.contains(&entry.folder), files });
        }
        if !folded.contains(&entry.folder) {
            let name = entry.path.rsplit('/').next().unwrap_or(&entry.path).trim_end_matches(".bsn").to_owned();
            rows.push(Row::File { path: entry.path.clone(), name });
        }
    }
    rows
}

/// The file after `current` (before it, going back), wrapping around; the first (the last)
/// when `current` is not in the list.
pub fn step(entries: &[Entry], current: Option<&str>, forward: bool) -> Option<String> {
    let count = entries.len();
    if count == 0 {
        return None;
    }
    let at = current.and_then(|current| entries.iter().position(|entry| entry.path == current));
    let next = match (at, forward) {
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    };
    Some(entries[next].path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> Entry {
        Entry { path: path.into(), folder: path.rsplit_once('/').unwrap().0.into() }
    }

    #[test]
    fn scan_finds_bsn_files_in_subfolders_too() {
        let dir = std::env::temp_dir().join(format!("eng-scene-viewer-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in ["scenes/b.bsn", "scenes/a.bsn", "prefabs/case/lid.bsn", "prefabs/x.bsn", "prefabs/notes.txt", "materials/m.bsn"] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let found = scan(&dir, &["scenes".into(), "prefabs".into()]);
        let paths: Vec<&str> = found.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, ["scenes/a.bsn", "scenes/b.bsn", "prefabs/x.bsn", "prefabs/case/lid.bsn"]);
        assert_eq!(found[3].folder, "prefabs/case");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn folded_folders_keep_their_row_only() {
        let entries = [entry("prefabs/a.bsn"), entry("prefabs/b.bsn"), entry("scenes/van.bsn")];
        let folded: HashSet<String> = ["prefabs".to_owned()].into_iter().collect();
        assert_eq!(
            rows(&entries, &folded),
            [
                Row::Folder { folder: "prefabs".into(), open: false, files: 2 },
                Row::Folder { folder: "scenes".into(), open: true, files: 1 },
                Row::File { path: "scenes/van.bsn".into(), name: "van".into() },
            ]
        );
    }

    #[test]
    fn stepping_wraps_around() {
        let entries = [entry("a/1.bsn"), entry("a/2.bsn"), entry("b/3.bsn")];
        assert_eq!(step(&entries, Some("a/2.bsn"), true).as_deref(), Some("b/3.bsn"));
        assert_eq!(step(&entries, Some("b/3.bsn"), true).as_deref(), Some("a/1.bsn"));
        assert_eq!(step(&entries, Some("a/1.bsn"), false).as_deref(), Some("b/3.bsn"));
        assert_eq!(step(&entries, None, true).as_deref(), Some("a/1.bsn"));
        assert_eq!(step(&entries, Some("gone.bsn"), false).as_deref(), Some("b/3.bsn"));
        assert_eq!(step(&[], None, true), None);
    }
}
