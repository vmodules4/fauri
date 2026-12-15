//! Shared by the integration tests: a scratch directory per test, a store configuration with a
//! fresh key and packs installed straight into a cache.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fauri_assets_core::Content;
use fauri_content_packs::{Pack, PublicKey, SecretKey, build_requiring};
use fauri_content_store::StoreConfig;

/// `<temp>/fauri-content-store-<pid>-<test name>`, removed when the test ends.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(test: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("fauri-content-store-{}-{test}", std::process::id()));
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

pub const BUILTIN_VERSION: u32 = 1;
pub const LEVEL: u32 = 1;

/// Two tables; a pack replaces `gems` and keeps `rules`.
pub fn builtin() -> Content {
    Content::builtin([("gems", "[\"ruby\"]"), ("rules", "(moves: 2)")], BUILTIN_VERSION)
}

pub fn config(key: &PublicKey, keep_packs: usize, lan_port: u16) -> StoreConfig {
    StoreConfig {
        public_key: key.to_hex(),
        level: LEVEL,
        builtin,
        keep_in_memory: &["code.wasm"],
        fetch_timeout: Duration::from_secs(10),
        keep_packs,
        lan_port,
    }
}

pub fn write(dir: &Path, path: &str, bytes: &[u8]) {
    let full = dir.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, bytes).unwrap();
}

/// Builds a pack of `version` (needing a client of `requires`) and installs it in `cache`
/// the way a download would: under its short id.
pub fn install(scratch: &Scratch, cache: &Path, version: u32, requires: u32, key: &SecretKey) -> Pack {
    let source = scratch.path(&format!("src-{version}-{requires}"));
    write(&source, "content/gems.ron", format!("[\"emerald v{version}\"]").as_bytes());
    write(&source, "code.wasm", b"\0asm fake code");
    write(&source, "models/big.bin", &vec![7u8; 50_000]);
    let built = scratch.path(&format!("built-{version}-{requires}"));
    let pack = build_requiring(&source, &built, "sample", version, requires, key).unwrap();
    fs::create_dir_all(cache).unwrap();
    let target = cache.join(pack.id().short());
    fs::rename(&built, &target).unwrap();
    Pack::open(&target, &key.public()).unwrap()
}

/// Names of everything directly inside `dir`; empty when it does not exist.
pub fn entries(dir: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}
