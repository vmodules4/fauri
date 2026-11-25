//! Turns a directory of files into a signed pack directory.

use std::fs;
use std::io;
use std::path::Path;

use crate::error::Error;
use crate::hash::{hash_file, to_hex};
use crate::keys::SecretKey;
use crate::manifest::{FileEntry, MANIFEST_NAME, Manifest, SIGNATURE_NAME};
use crate::pack::Pack;
use crate::path::disk_path;

/// Copies every file under `source` into `out`, writes the manifest and its signature and
/// returns the result opened and verified. `out` must be missing or empty.
pub fn build(source: &Path, out: &Path, name: &str, version: u32, key: &SecretKey) -> Result<Pack, Error> {
    build_requiring(source, out, name, version, 0, key)
}

/// [`build`] for a pack that needs at least content level `requires` from the client.
pub fn build_requiring(
    source: &Path,
    out: &Path,
    name: &str,
    version: u32,
    requires: u32,
    key: &SecretKey,
) -> Result<Pack, Error> {
    let mut paths = Vec::new();
    walk(source, "", &mut paths)?;
    paths.sort();

    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let (size, hash) = hash_file(&disk_path(source, &path))?;
        files.push(FileEntry { path, size, hash });
    }
    let manifest = Manifest { name: name.to_owned(), version, requires, files };
    // Before anything is written: a pack the receiving side would refuse is never produced.
    manifest.validate()?;

    require_empty(out)?;
    for entry in &manifest.files {
        let target = disk_path(out, &entry.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(disk_path(source, &entry.path), target)?;
    }
    let bytes = manifest.to_bytes();
    fs::write(out.join(MANIFEST_NAME), &bytes)?;
    fs::write(out.join(SIGNATURE_NAME), to_hex(&key.sign(&bytes)))?;
    // Re-hashes the copies, so a source file edited during the build is caught here.
    Pack::open(out, &key.public())
}

/// Relative forward-slash paths of all files below `dir`.
fn walk(dir: &Path, prefix: &str, paths: &mut Vec<String>) -> Result<(), Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().into_string().map_err(|name| Error::BadFile {
            path: name.to_string_lossy().into_owned(),
        })?;
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if fs::metadata(entry.path())?.is_dir() {
            walk(&entry.path(), &path, paths)?;
        } else {
            paths.push(path);
        }
    }
    Ok(())
}

fn require_empty(out: &Path) -> Result<(), Error> {
    fs::create_dir_all(out)?;
    if fs::read_dir(out)?.next().is_some() {
        let why = format!("output directory {} is not empty", out.display());
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, why).into());
    }
    Ok(())
}
