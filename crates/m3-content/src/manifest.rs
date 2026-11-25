//! The `pack.manifest` text format and the pack id derived from it.

use std::fmt::{self, Write};

use crate::error::Error;
use crate::hash::{from_hex, sha256, to_hex};
use crate::path::check_path;

pub const MANIFEST_NAME: &str = "pack.manifest";
pub const SIGNATURE_NAME: &str = "pack.sig";
pub const MAX_MANIFEST_BYTES: usize = 1 << 20;
pub const MAX_FILE_BYTES: u64 = 64 << 20;
pub const MAX_PACK_BYTES: u64 = 512 << 20;
pub const MAX_FILES: usize = 4096;

const HEADER: &str = "m3-pack 1";

/// SHA-256 of the manifest bytes: names one exact pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackId(pub [u8; 32]);

impl PackId {
    /// First 16 hex digits: the pack's directory name in a cache.
    pub fn short(&self) -> String {
        to_hex(&self.0[..8])
    }

    pub fn from_hex(text: &str) -> Option<PackId> {
        from_hex::<32>(text.trim()).map(PackId)
    }
}

impl fmt::Display for PackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&to_hex(&self.0))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub hash: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: u32,
    /// The lowest client content level that can use this pack (0: any). A client below it
    /// refuses the pack and keeps what it has - "update the game" instead of a broken match.
    /// Written as a `requires` line only when non-zero, so older packs keep their ids.
    pub requires: u32,
    pub files: Vec<FileEntry>,
}

impl Manifest {
    /// Strict: anything `to_bytes` would not have produced is rejected, so one pack has one id.
    pub fn parse(bytes: &[u8]) -> Result<Manifest, Error> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(Error::TooLarge("manifest"));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| bad("not UTF-8"))?;
        let mut lines = text.split('\n');
        if lines.next() != Some(HEADER) {
            return Err(bad("unknown header"));
        }
        let name = field(lines.next(), "name ")?.to_owned();
        let version = field(lines.next(), "version ")?.parse().map_err(|_| bad("version"))?;
        let mut requires = 0;
        let mut files = Vec::new();
        // Blank lines are skipped here and caught by the canonical comparison below.
        for line in lines.filter(|line| !line.is_empty()) {
            match line.strip_prefix("requires ") {
                Some(level) if files.is_empty() && requires == 0 => {
                    requires = level.parse().map_err(|_| bad("requires"))?;
                }
                _ => files.push(parse_file(line)?),
            }
        }
        let manifest = Manifest { name, version, requires, files };
        manifest.validate()?;
        if manifest.to_bytes() != bytes {
            return Err(bad("not in canonical form"));
        }
        Ok(manifest)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = format!("{HEADER}\nname {}\nversion {}\n", self.name, self.version);
        if self.requires > 0 {
            let _ = writeln!(text, "requires {}", self.requires);
        }
        for file in &self.files {
            let _ = writeln!(text, "file {} {} {}", to_hex(&file.hash), file.size, file.path);
        }
        text.into_bytes()
    }

    pub fn id(&self) -> PackId {
        PackId(sha256(&self.to_bytes()))
    }

    /// The entry for `path`, if listed.
    pub fn entry(&self, path: &str) -> Option<&FileEntry> {
        let index = self.files.binary_search_by(|file| file.path.as_str().cmp(path)).ok()?;
        self.files.get(index)
    }

    /// Limits, safe paths and strictly ascending order. Run by `parse` and by `build`.
    pub fn validate(&self) -> Result<(), Error> {
        if self.name.chars().any(char::is_control) {
            return Err(bad("control character in the name"));
        }
        if self.files.len() > MAX_FILES {
            return Err(Error::TooLarge("number of files"));
        }
        let mut total = 0u64;
        for (index, file) in self.files.iter().enumerate() {
            check_path(&file.path)?;
            if index > 0 && self.files[index - 1].path >= file.path {
                return Err(bad("files are not sorted by path or a path repeats"));
            }
            if file.size > MAX_FILE_BYTES {
                return Err(Error::TooLarge("file"));
            }
            total += file.size;
        }
        if total > MAX_PACK_BYTES {
            return Err(Error::TooLarge("pack"));
        }
        Ok(())
    }
}

fn bad(why: &str) -> Error {
    Error::BadManifest(why.to_owned())
}

fn field<'a>(line: Option<&'a str>, prefix: &str) -> Result<&'a str, Error> {
    line.and_then(|line| line.strip_prefix(prefix))
        .ok_or_else(|| bad(&format!("missing `{}` line", prefix.trim_end())))
}

fn parse_file(line: &str) -> Result<FileEntry, Error> {
    let mut parts = field(Some(line), "file ")?.splitn(3, ' ');
    let hash = parts.next().and_then(from_hex::<32>).ok_or_else(|| bad("file hash"))?;
    let size = parts.next().and_then(|size| size.parse().ok()).ok_or_else(|| bad("file size"))?;
    let path = parts.next().ok_or_else(|| bad("file path"))?.to_owned();
    Ok(FileEntry { path, size, hash })
}
