//! The active content: the data tables and files of the built-in content or of a downloaded pack.
//!
//! Everything the application builds from data rather than code comes from here: tables such
//! as item lists, animation clips or effect descriptions, and - for a downloaded pack - files
//! the application reads as bytes (a script or a rules module) and any new art.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use bevy::prelude::*;
use serde::de::DeserializeOwned;

/// Asset source downloaded packs are read from: `pack://<pack dir>/<file>`.
pub const PACK_SOURCE: &str = "pack";

#[derive(Resource, Clone)]
pub struct Content(Arc<Inner>);

struct Inner {
    name: String,
    version: u32,
    /// Directory of the pack inside the pack asset source (`None` = built-in).
    dir: Option<String>,
    tables: HashMap<String, String>,
    files: HashSet<String>,
    /// Files of the pack read into memory when it was opened (see [`Content::file`]).
    bytes: HashMap<String, Arc<Vec<u8>>>,
}

impl Content {
    /// The content compiled into the application: `tables` are `(name, RON text)` pairs,
    /// `version` is what a downloaded pack must exceed to be preferred over it.
    pub fn builtin<'a>(tables: impl IntoIterator<Item = (&'a str, &'a str)>, version: u32) -> Self {
        Self(Arc::new(Inner {
            name: "built-in".into(),
            version,
            dir: None,
            tables: tables.into_iter().map(|(name, text)| (name.to_owned(), text.to_owned())).collect(),
            files: HashSet::new(),
            bytes: HashMap::new(),
        }))
    }

    /// Content of a verified pack. `dir` is its directory under the pack asset source,
    /// `files` every file it carries and `read` returns a file's bytes. The pack's tables are
    /// its files `content/<name>.ron`; tables it does not carry stay as in `base`. The files
    /// named in `keep` (when the pack has them) are read now and handed out by [`Self::file`].
    pub fn from_pack(
        base: &Content,
        name: &str,
        version: u32,
        dir: &str,
        files: &[String],
        keep: &[&str],
        read: impl Fn(&str) -> Option<Vec<u8>>,
    ) -> Self {
        let mut tables = base.0.tables.clone();
        for file in files {
            if let Some(table) = file.strip_prefix("content/").and_then(|rest| rest.strip_suffix(".ron"))
                && let Some(text) = read(file).and_then(|bytes| String::from_utf8(bytes).ok())
            {
                tables.insert(table.to_owned(), text);
            }
        }
        let bytes = keep
            .iter()
            .filter(|kept| files.iter().any(|file| file == *kept))
            .filter_map(|kept| read(kept).map(|bytes| (kept.to_string(), Arc::new(bytes))))
            .collect();
        Self(Arc::new(Inner {
            name: name.to_owned(),
            version,
            dir: Some(dir.to_owned()),
            tables,
            files: files.iter().cloned().collect(),
            bytes,
        }))
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn version(&self) -> u32 {
        self.0.version
    }

    pub fn is_builtin(&self) -> bool {
        self.0.dir.is_none()
    }

    /// Directory of the pack this content came from (its short id); `None` when built in.
    pub fn pack_dir(&self) -> Option<&str> {
        self.0.dir.as_deref()
    }

    /// The bytes of a pack file read when the pack was opened (its `keep` list). `None` for
    /// the built-in content, or when the pack does not carry the file. The same `Arc` every
    /// time, so a caller can tell whether it already processed these bytes.
    pub fn file(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        self.0.bytes.get(path).cloned()
    }

    /// Raw text of a table.
    pub fn table(&self, name: &str) -> &str {
        self.0.tables.get(name).map(String::as_str).unwrap_or_default()
    }

    /// A table parsed from RON. A broken table is reported and replaced by an empty one: a bad
    /// download must not crash the application.
    pub fn parse<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        ron::from_str(self.table(name)).unwrap_or_else(|error| {
            error!("content table {name:?} of {:?} is not valid: {error}", self.0.name);
            T::default()
        })
    }

    /// Where the engine should load an art file from: the pack if it carries the file, the
    /// application's own assets otherwise.
    pub fn asset_path(&self, path: &str) -> String {
        match &self.0.dir {
            Some(dir) if self.0.files.contains(path) => format!("{PACK_SOURCE}://{dir}/{path}"),
            _ => path.to_owned(),
        }
    }
}
