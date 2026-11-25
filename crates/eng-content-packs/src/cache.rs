//! The local directory of installed packs: `root/<short id>/`, plus `root/broken.list` - packs
//! this device set aside (one `<id> <reason>` per line), never offered or downloaded again.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::keys::PublicKey;
use crate::manifest::PackId;
use crate::pack::Pack;
use crate::path::disk_path;

const BROKEN_LIST: &str = "broken.list";

#[derive(Clone, Debug)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// Nothing is created on disk until a pack is installed.
    pub fn new(root: impl Into<PathBuf>) -> Cache {
        Cache { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn pack_dir(&self, id: &PackId) -> PathBuf {
        self.root.join(id.short())
    }

    /// Every valid pack signed by `key` and not set aside, oldest version first. Directories
    /// that fail verification are skipped and left alone.
    pub fn installed(&self, key: &PublicKey) -> Vec<Pack> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let broken = self.broken_list();
        let mut packs: Vec<Pack> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                // `.tmp-*` is a download in progress: not worth hashing, never installed.
                if name.starts_with('.') || !entry.path().is_dir() {
                    return None;
                }
                let pack = Pack::open(&entry.path(), key).ok()?;
                // A manual copy under another name would be invisible to `find`.
                (name == pack.id().short() && !broken.contains_key(&pack.id())).then_some(pack)
            })
            .collect();
        packs.sort_by_key(|pack| (pack.manifest().version, pack.id()));
        packs
    }

    /// The installed pack with the highest manifest version.
    pub fn newest(&self, key: &PublicKey) -> Option<Pack> {
        self.installed(key).pop()
    }

    /// The newest installed pack a client of content `level` can use.
    pub fn newest_usable(&self, key: &PublicKey, level: u32) -> Option<Pack> {
        self.installed(key).into_iter().rev().find(|pack| pack.manifest().requires <= level)
    }

    /// The pack with this id, if installed, valid and not set aside.
    pub fn find(&self, id: &PackId, key: &PublicKey) -> Option<Pack> {
        if self.broken(id).is_some() {
            return None;
        }
        let pack = Pack::open(&self.pack_dir(id), key).ok()?;
        (pack.id() == *id).then_some(pack)
    }

    /// Sets a pack aside for good (its rules failed on this device): it is deleted and will
    /// not be installed again, whoever offers it.
    pub fn mark_broken(&self, id: &PackId, reason: &str) -> std::io::Result<()> {
        if self.broken(id).is_some() {
            return Ok(());
        }
        fs::create_dir_all(&self.root)?;
        let mut list = fs::read_to_string(self.root.join(BROKEN_LIST)).unwrap_or_default();
        let reason: String = reason.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
        list.push_str(&format!("{id} {reason}\n"));
        fs::write(self.root.join(BROKEN_LIST), list)?;
        let _ = fs::remove_dir_all(self.pack_dir(id));
        Ok(())
    }

    /// Why the pack was set aside, if it was.
    pub fn broken(&self, id: &PackId) -> Option<String> {
        self.broken_list().remove(id)
    }

    fn broken_list(&self) -> HashMap<PackId, String> {
        let text = fs::read_to_string(self.root.join(BROKEN_LIST)).unwrap_or_default();
        text.lines()
            .filter_map(|line| {
                let (id, reason) = line.split_once(' ').unwrap_or((line, ""));
                Some((PackId::from_hex(id)?, reason.to_owned()))
            })
            .collect()
    }

    /// Keeps the `keep` newest packs (and `active`, whatever its age) and deletes the rest:
    /// older versions, packs set aside, unfinished downloads and directories that fail
    /// verification. Returns how many directories were removed.
    pub fn prune(&self, key: &PublicKey, keep: usize, active: Option<PackId>) -> usize {
        let installed = self.installed(key);
        let kept: Vec<String> = installed
            .iter()
            .rev()
            .take(keep)
            .map(|pack| pack.id())
            .chain(active)
            .map(|id| id.short())
            .collect();
        let Ok(entries) = fs::read_dir(&self.root) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !entry.path().is_dir() || kept.contains(&name) {
                continue;
            }
            if fs::remove_dir_all(entry.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }

    /// Where each file content already present in the cache can be copied from.
    pub(crate) fn files_by_hash(&self, key: &PublicKey) -> HashMap<[u8; 32], PathBuf> {
        let mut found = HashMap::new();
        for pack in self.installed(key) {
            for entry in &pack.manifest().files {
                found.insert(entry.hash, disk_path(pack.dir(), &entry.path));
            }
        }
        found
    }
}
