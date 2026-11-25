//! Which relative paths a manifest may list, and where they land on disk.

use std::path::{Path, PathBuf};

use crate::error::Error;
use crate::manifest::{MANIFEST_NAME, SIGNATURE_NAME};

/// Device names Windows resolves in any directory, whatever the extension.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Accepts only paths that stay inside the pack directory on every platform: relative,
/// forward slashes, no empty / `.` / `..` component, no `:` or `\`, no control characters.
pub(crate) fn check_path(path: &str) -> Result<(), Error> {
    let bad = |why: &str| Err(Error::BadManifest(format!("path `{path}`: {why}")));
    if path == MANIFEST_NAME || path == SIGNATURE_NAME {
        return bad("reserved name");
    }
    if path.chars().any(|c| c == ':' || c == '\\' || c.is_control()) {
        return bad("forbidden character");
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return bad("empty, `.` or `..` component");
        }
        // Windows drops a trailing dot or space, so `x.` and `x` would be the same file.
        if part.ends_with('.') || part.ends_with(' ') {
            return bad("component ends with a dot or a space");
        }
        if is_device(part) {
            return bad("device name");
        }
    }
    Ok(())
}

fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).to_ascii_lowercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|rest| matches!(rest.as_bytes(), [b'1'..=b'9']))
    };
    DEVICES.contains(&stem.as_str()) || numbered("com") || numbered("lpt")
}

/// Location of a checked manifest path below `dir`.
pub(crate) fn disk_path(dir: &Path, path: &str) -> PathBuf {
    let mut full = dir.to_path_buf();
    full.extend(path.split('/'));
    full
}
