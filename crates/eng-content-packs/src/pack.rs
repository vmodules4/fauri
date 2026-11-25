//! A verified pack on disk.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Error;
use crate::hash::{from_hex, hash_file, sha256};
use crate::keys::PublicKey;
use crate::manifest::{MANIFEST_NAME, MAX_MANIFEST_BYTES, Manifest, PackId, SIGNATURE_NAME};
use crate::path::disk_path;

/// A pack directory whose signature and files have been checked.
#[derive(Clone, Debug)]
pub struct Pack {
    dir: PathBuf,
    manifest: Manifest,
    id: PackId,
}

impl Pack {
    /// Checks the signature, then every listed file's size and hash.
    pub fn open(dir: &Path, key: &PublicKey) -> Result<Pack, Error> {
        let (bytes, signature) = read_signed(dir)?;
        // Signature first: nothing of an unsigned manifest is interpreted.
        key.verify(&bytes, &signature)?;
        let manifest = Manifest::parse(&bytes)?;
        verify_files(dir, &manifest)?;
        Ok(Pack::from_verified(dir.to_path_buf(), manifest, PackId(sha256(&bytes))))
    }

    /// For callers that have just verified everything themselves.
    pub(crate) fn from_verified(dir: PathBuf, manifest: Manifest, id: PackId) -> Pack {
        Pack { dir, manifest, id }
    }

    pub fn id(&self) -> PackId {
        self.id
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn has(&self, path: &str) -> bool {
        self.manifest.entry(path).is_some()
    }

    /// Contents of a listed file. Checked against the manifest again, because the file
    /// may have changed on disk since `open`.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let bad = || Error::BadFile { path: path.to_owned() };
        let entry = self.manifest.entry(path).ok_or_else(bad)?;
        let bytes = fs::read(disk_path(&self.dir, path)).map_err(|_| bad())?;
        if bytes.len() as u64 != entry.size || sha256(&bytes) != entry.hash {
            return Err(bad());
        }
        Ok(bytes)
    }

    /// Location of a listed file, for loaders that want a path instead of bytes.
    pub fn path_of(&self, path: &str) -> Option<PathBuf> {
        self.manifest.entry(path).map(|entry| disk_path(&self.dir, &entry.path))
    }
}

/// Raw manifest bytes and signature of a pack directory, nothing checked yet.
pub(crate) fn read_signed(dir: &Path) -> Result<(Vec<u8>, [u8; 64]), Error> {
    let manifest_path = dir.join(MANIFEST_NAME);
    if fs::metadata(&manifest_path)?.len() > MAX_MANIFEST_BYTES as u64 {
        return Err(Error::TooLarge("manifest"));
    }
    let bytes = fs::read(manifest_path)?;
    let text = fs::read_to_string(dir.join(SIGNATURE_NAME))?;
    let signature = from_hex::<64>(text.trim()).ok_or(Error::BadSignature)?;
    Ok((bytes, signature))
}

/// Every listed file exists with the listed size and hash.
pub(crate) fn verify_files(dir: &Path, manifest: &Manifest) -> Result<(), Error> {
    for entry in &manifest.files {
        match hash_file(&disk_path(dir, &entry.path)) {
            Ok((size, hash)) if size == entry.size && hash == entry.hash => {}
            _ => return Err(Error::BadFile { path: entry.path.clone() }),
        }
    }
    Ok(())
}
