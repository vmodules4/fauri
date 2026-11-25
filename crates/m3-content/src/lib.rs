//! Signed content packs: manifest format, verification, local cache, and blocking transports -
//! the game's own TCP server and plain HTTP(S) from any web server or CDN.
#![forbid(unsafe_code)]

mod build;
mod cache;
mod client;
mod error;
mod hash;
mod http;
mod install;
mod keys;
mod manifest;
mod pack;
mod progress;
mod path;
mod serve;
mod server;
mod source;
mod wire;

pub use build::{build, build_requiring};
pub use cache::Cache;
pub use client::{fetch, fetch_from};
pub use error::Error;
pub use keys::{PublicKey, SecretKey, keygen};
pub use manifest::{
    FileEntry, MANIFEST_NAME, MAX_FILE_BYTES, MAX_FILES, MAX_MANIFEST_BYTES, MAX_PACK_BYTES,
    Manifest, PackId, SIGNATURE_NAME,
};
pub use pack::Pack;
pub use progress::Progress;
pub use serve::Served;
pub use server::{ClientLog, Server};
pub use source::{Fetch, Source};

/// TCP port a content server listens on unless told otherwise.
pub const DEFAULT_CONTENT_PORT: u16 = 47332;
