//! The files one source makes below the assets folder. Every file a conversion writes goes
//! through here, so the caller learns which files the source makes (`made`: the session keeps
//! them in `import.lock` and deletes the ones a source no longer makes) and no source silently
//! overwrites another's: two meshes, materials or images of one name from two `.blend` files
//! would land in one file, and the last import would win.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub struct Outputs {
    assets: PathBuf,
    /// The files made so far, below the assets folder.
    made: BTreeSet<String>,
    /// The files other sources make, with the source.
    others: HashMap<String, String>,
}

impl Outputs {
    pub fn new(assets: &Path) -> Self {
        Self { assets: assets.to_path_buf(), made: BTreeSet::new(), others: HashMap::new() }
    }

    /// Writes `file` unless it holds those bytes already - or the same text but for float noise
    /// (the same material copied between `.blend` files keeps its colour a few 1e-7 apart).
    pub fn bytes(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        let same = std::fs::read(self.assets.join(file)).is_ok_and(|old| old == bytes || near(&old, bytes));
        self.output(file, same, || bytes.to_vec())
    }

    /// Makes `file` one of this source's: `same` - it holds what it should already (a mesh is
    /// compared within float noise), else it is written with `bytes`. A file another source
    /// makes differently, or one this source would make of two different things, is not
    /// overwritten: one of the two must be renamed.
    pub fn output(&mut self, file: &str, same: bool, bytes: impl FnOnce() -> Vec<u8>) -> Result<(), String> {
        let path = self.assets.join(file);
        if !same && path.exists() {
            if let Some(other) = self.others.get(file) {
                // A material both files use is one material: kept once, in the shared library.
                let shared = if file.starts_with("materials/") { format!(", or keep the material once, in {} (Blender: Engine panel, Share)", eng_contract::MATERIALS_LIBRARY) } else { String::new() };
                return Err(format!("{file} is made by {other} too, differently: rename one of the two (a mesh, material or image of the same name){shared}"));
            }
            if self.made.contains(file) {
                return Err(format!("{file} would be made of two different things of this file: rename one of them (a mesh, material or image of the same name)"));
            }
        }
        if !same {
            std::fs::create_dir_all(path.parent().expect("below the assets")).map_err(|error| error.to_string())?;
            std::fs::write(&path, bytes()).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        self.made.insert(file.to_owned());
        Ok(())
    }

    /// Reads the files other sources make: a file of lines `<file>\t<source>`.
    pub fn others_from(&mut self, list: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(list).map_err(|error| format!("{}: {error}", list.display()))?;
        self.others = text.lines().filter_map(|line| line.split_once('\t')).map(|(file, source)| (file.to_owned(), source.to_owned())).collect();
        Ok(())
    }

    /// The files this source made (written, or already as they should be).
    pub fn made(&self) -> &BTreeSet<String> {
        &self.made
    }
}

/// Two texts alike but for numbers within float noise (1e-5, relative above 1): the same
/// words and marks in the same places, each number near its counterpart.
fn near(a: &[u8], b: &[u8]) -> bool {
    let (Ok(a), Ok(b)) = (std::str::from_utf8(a), std::str::from_utf8(b)) else { return false };
    // Git on Windows checks text out with CRLF.
    let (a, b) = (a.replace('\r', ""), b.replace('\r', ""));
    let (a, b) = (a.as_str(), b.as_str());
    let mark = |c: char| c.is_whitespace() || ",(){}[]:;".contains(c);
    let marks = |text: &str| text.chars().filter(|c| mark(*c)).collect::<String>();
    if marks(a) != marks(b) {
        return false;
    }
    a.split(mark).zip(b.split(mark)).all(|(x, y)| {
        x == y || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() <= 1e-5 * x.abs().max(1.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_alike_but_for_float_noise_are_near() {
        let a = b"Srgba { red: 0.7735847234725952, alpha: 1.0 }";
        assert!(near(a, b"Srgba { red: 0.7735848426818848, alpha: 1.0 }"));
        assert!(!near(a, b"Srgba { red: 0.78, alpha: 1.0 }"));
        assert!(!near(a, b"Srgba { green: 0.7735847234725952, alpha: 1.0 }"));
        assert!(!near(b"models/a1/a1_0.glb", b"models/a1/a1_1.glb"));
        assert!(near(b"a {\r\n    red: 0.1,\r\n}\r\n", b"a {\n    red: 0.1000001,\n}\n"));
    }

    #[test]
    fn another_sources_file_is_not_overwritten_unless_the_same() {
        let dir = std::env::temp_dir().join(format!("asset-import-outputs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        std::fs::write(dir.join("textures/fire.png"), "a").unwrap();
        std::fs::write(dir.join("others.txt"), "textures/fire.png\tart/export/room.glb\n").unwrap();
        let mut outputs = Outputs::new(&dir);
        outputs.others_from(&dir.join("others.txt")).unwrap();
        // The same bytes: both make it.
        outputs.bytes("textures/fire.png", b"a").unwrap();
        let error = outputs.bytes("textures/fire.png", b"b").unwrap_err();
        assert!(error.contains("art/export/room.glb"), "{error}");
        assert_eq!(std::fs::read(dir.join("textures/fire.png")).unwrap(), b"a");
        // Its own file, made twice of different things.
        outputs.bytes("materials/x.bsn", b"1").unwrap();
        assert!(outputs.bytes("materials/x.bsn", b"2").unwrap_err().contains("two different things"));
        assert_eq!(outputs.made().iter().collect::<Vec<_>>(), ["materials/x.bsn", "textures/fire.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
