//! Shared by the integration tests: a scratch directory per test and a small sample pack.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use fauri_content_packs::{Pack, SecretKey, build};

/// `<temp>/fauri-content-packs-<pid>-<test name>`, removed when the test ends.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(test: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("fauri-content-packs-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn write(dir: &Path, path: &str, bytes: &[u8]) {
    let full = dir.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, bytes).unwrap();
}

/// Three files, one of them nested and larger than a copy buffer.
pub fn sample_source(dir: &Path) {
    write(dir, "rules.wasm", b"\0asm fake rules");
    write(dir, "data/gems.txt", b"ruby\nemerald\n");
    write(dir, "models/big.bin", &vec![7u8; 200_000]);
}

pub fn sample_pack(scratch: &Scratch, name: &str, version: u32, key: &SecretKey) -> Pack {
    let source = scratch.path(&format!("{name}-source"));
    sample_source(&source);
    build(&source, &scratch.path(name), "sample", version, key).unwrap()
}

/// Names of everything directly inside `dir`; empty when it does not exist.
pub fn entries(dir: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
}
