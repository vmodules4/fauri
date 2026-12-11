//! The hub's projects: the ones found under the hub's workspace and the ones added by hand
//! (kept in the user's local app data, `eng-hub/projects.ron`), and opening one: `cargo run` of
//! its editor package - its `project.ron`'s `editor` in the project's Cargo workspace, else the
//! engine's `eng-editor-app` in the hub's own - with the output's last line as the status.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use eng_editor::{Project, project};

/// The engine's editor, for a project without its own.
const ENGINE_EDITOR: &str = "eng-editor-app";
/// How many folders below the root projects are looked for.
const DEPTH: usize = 4;

pub struct Entry {
    pub dir: PathBuf,
    /// The project file, or why it cannot be read.
    pub project: Result<Project, String>,
}

/// Where the added projects are kept.
fn list_file() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME")).map(PathBuf::from)?;
    Some(base.join("eng-hub").join("projects.ron"))
}

/// The added projects' folders.
pub fn added() -> Vec<PathBuf> {
    list_file().and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| ron::from_str::<Vec<PathBuf>>(&text).ok()).unwrap_or_default()
}

pub fn save_added(dirs: &[PathBuf]) {
    let Some(file) = list_file() else { return };
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
    if let Ok(text) = ron::ser::to_string_pretty(dirs, ron::ser::PrettyConfig::default()) {
        let _ = std::fs::write(file, text);
    }
}

/// The projects under `root` and the added ones, each once, by name.
pub fn all(root: &Path, added: &[PathBuf]) -> Vec<Entry> {
    let mut dirs: Vec<PathBuf> = project::discover(root, DEPTH);
    for dir in added {
        if !dirs.contains(dir) {
            dirs.push(dir.clone());
        }
    }
    let mut entries: Vec<Entry> = dirs.into_iter().map(|dir| Entry { project: Project::load(&dir), dir }).collect();
    entries.sort_by_key(|entry| entry.project.as_ref().map(|project| project.name.to_lowercase()).unwrap_or_default());
    entries
}

/// What a running editor says: a line of its output, or that it ended.
pub enum News {
    Line(String),
    Ended(String),
}

/// Starts the project's editor; its news come on the returned channel.
pub fn open(entry: &Entry) -> Result<Receiver<News>, String> {
    let project = entry.project.as_ref().map_err(Clone::clone)?;
    // The project's own editor is a package of its workspace; the engine's is one of the hub's.
    let (package, workspace) = match &project.editor {
        Some(package) => (package.clone(), project::workspace_of(&entry.dir).ok_or("the project is in no Cargo workspace")?),
        None => (ENGINE_EDITOR.to_owned(), project::workspace_of(Path::new(env!("CARGO_MANIFEST_DIR"))).ok_or("the hub's workspace is not on this machine")?),
    };
    let mut child = Command::new("cargo")
        .args(["run", "-p", &package, "--", "--project"])
        .arg(&entry.dir)
        .current_dir(&workspace)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    let (send, news) = channel();
    let stderr = child.stderr.take();
    std::thread::spawn(move || {
        if let Some(stderr) = stderr {
            forward(BufReader::new(stderr), &send);
        }
        let end = child.wait().map_or_else(|error| error.to_string(), |status| status.to_string());
        let _ = send.send(News::Ended(end));
    });
    Ok(news)
}

/// Cargo's and the editor's lines, without colour codes.
fn forward(reader: impl BufRead, send: &Sender<News>) {
    for line in reader.lines().map_while(Result::ok) {
        let mut clean = String::new();
        let mut escape = false;
        for character in line.chars() {
            match (escape, character) {
                (_, '\u{1b}') => escape = true,
                (true, 'm') => escape = false,
                (true, _) => {}
                (false, character) => clean.push(character),
            }
        }
        if !clean.trim().is_empty() && send.send(News::Line(clean.trim().to_owned())).is_err() {
            return;
        }
    }
}
