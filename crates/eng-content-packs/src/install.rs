//! Second half of a fetch: fill a temporary directory, verify, move it into the cache.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::cache::Cache;
use crate::error::Error;
use crate::hash::{copy_hashed, to_hex};
use crate::keys::PublicKey;
use crate::manifest::{FileEntry, MANIFEST_NAME, Manifest, PackId, SIGNATURE_NAME};
use crate::pack::Pack;
use crate::path::disk_path;
use crate::progress::{Counted, Progress};

/// A pack the server announced; its signature is already verified.
pub(crate) struct Download<'a> {
    pub id: PackId,
    pub manifest: Manifest,
    pub manifest_bytes: &'a [u8],
    pub signature: [u8; 64],
}

/// How the missing files of a pack arrive: one stream after a request (the TCP server), or
/// one request per file (HTTP).
pub(crate) trait Files {
    /// Called once, with the indices (into the manifest's list) of the files that will be read.
    fn request(&mut self, needed: &[u32]) -> Result<(), Error>;
    /// The bytes of one requested file; read exactly `entry.size` of them.
    fn open(&mut self, entry: &FileEntry) -> Result<Box<dyn Read + '_>, Error>;
}

/// Removes the directory on drop unless the install got as far as the final rename.
struct TempDir {
    path: PathBuf,
    keep: bool,
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub(crate) fn install(
    files: &mut dyn Files,
    cache: &Cache,
    key: &PublicKey,
    download: Download<'_>,
    progress: Option<&Progress>,
) -> Result<Pack, Error> {
    let Download { id, manifest, manifest_bytes, signature } = download;
    let path = cache.root().join(format!(".tmp-{}", id.short()));
    // Left over from a process that was killed in the middle of a download.
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path)?;
    let mut temp = TempDir { path, keep: false };
    fs::write(temp.path.join(MANIFEST_NAME), manifest_bytes)?;
    fs::write(temp.path.join(SIGNATURE_NAME), to_hex(&signature))?;

    // Local copies first, so only what is really missing is requested.
    let local = cache.files_by_hash(key);
    let mut needed = Vec::new();
    for (index, entry) in manifest.files.iter().enumerate() {
        let target = disk_path(&temp.path, &entry.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let copied = local.get(&entry.hash).is_some_and(|from| copy_local(from, &target, entry));
        if !copied {
            needed.push(index as u32);
        }
    }
    if let Some(progress) = progress {
        progress.start(needed.iter().map(|&index| manifest.files[index as usize].size).sum());
    }

    files.request(&needed)?;
    for &index in &needed {
        let entry = &manifest.files[index as usize];
        let mut file = File::create(disk_path(&temp.path, &entry.path))?;
        let mut reader = Counted { inner: files.open(entry)?, progress };
        if copy_hashed(&mut reader, &mut file, entry.size)? != entry.hash {
            return Err(Error::BadFile { path: entry.path.clone() });
        }
    }

    let dir = cache.pack_dir(&id);
    // Only a directory that failed verification can be in the way: a valid one was found earlier.
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::rename(&temp.path, &dir)?;
    temp.keep = true;
    Ok(Pack::from_verified(dir, manifest, id))
}

/// Copies a file with the wanted content from another pack; hashed on the way, so a source
/// that changed since it was listed just means "download it instead".
fn copy_local(from: &Path, target: &Path, entry: &FileEntry) -> bool {
    let copy = || -> std::io::Result<[u8; 32]> {
        copy_hashed(&mut File::open(from)?, &mut File::create(target)?, entry.size)
    };
    copy().is_ok_and(|hash| hash == entry.hash)
}
