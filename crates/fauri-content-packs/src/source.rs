//! Where a pack is fetched from, what the caller wants, and the decision every transport
//! shares once a signed manifest has arrived.

use std::fmt;
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use crate::cache::Cache;
use crate::error::Error;
use crate::hash::sha256;
use crate::install::Download;
use crate::keys::PublicKey;
use crate::manifest::{Manifest, PackId};
use crate::pack::Pack;
use crate::progress::Progress;

/// A content server: this crate's own TCP server (a LAN host, `pack serve`), or a directory of
/// packs on any web server / CDN (`http(s)://host/path`, see [`crate::fetch_from`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Tcp(SocketAddr),
    Http(String),
}

impl Source {
    /// `http://...` / `https://...`, or `host[:port]` for the TCP server (`default_port` when
    /// no port is given).
    pub fn parse(text: &str, default_port: u16) -> Option<Source> {
        let text = text.trim();
        if text.starts_with("http://") || text.starts_with("https://") {
            return Some(Source::Http(text.trim_end_matches('/').to_owned()));
        }
        if let Ok(addr) = text.parse::<SocketAddr>() {
            return Some(Source::Tcp(addr));
        }
        let with_port = if text.contains(':') { text.to_owned() } else { format!("{text}:{default_port}") };
        with_port.to_socket_addrs().ok()?.next().map(Source::Tcp)
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Tcp(addr) => write!(f, "{addr}"),
            Source::Http(url) => f.write_str(url),
        }
    }
}

/// What the asking side wants from a fetch.
pub struct Fetch<'a> {
    /// Only packs signed with this key are accepted.
    pub key: &'a PublicKey,
    /// The pack we already use: if the server has the same, nothing is downloaded.
    pub have: Option<PackId>,
    /// This client's content level; packs that require more are refused.
    pub level: u32,
    /// Bounds the connect and each single read or write, not the whole download.
    pub timeout: Duration,
    pub progress: Option<&'a Progress>,
}

pub(crate) enum Offer<'a> {
    UpToDate,
    Cached(Pack),
    Download(Download<'a>),
}

/// The server announced `manifest_bytes` signed with `signature`: verify, then decide.
pub(crate) fn decide<'a>(cache: &Cache, request: &Fetch, manifest_bytes: &'a [u8], signature: [u8; 64]) -> Result<Offer<'a>, Error> {
    // Nothing from the server is acted on before this line passes.
    request.key.verify(manifest_bytes, &signature)?;
    let manifest = Manifest::parse(manifest_bytes)?;
    let id = PackId(sha256(manifest_bytes));
    if request.have == Some(id) {
        return Ok(Offer::UpToDate);
    }
    if manifest.requires > request.level {
        return Err(Error::NeedsNewerClient { requires: manifest.requires, level: request.level });
    }
    if let Some(why) = cache.broken(&id) {
        return Err(Error::Broken(why));
    }
    if let Some(pack) = cache.find(&id, request.key) {
        return Ok(Offer::Cached(pack));
    }
    Ok(Offer::Download(Download { id, manifest, manifest_bytes, signature }))
}
