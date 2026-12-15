//! The asking side: is there a newer pack, and if so, get it.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::cache::Cache;
use crate::error::Error;
use crate::install::{Files, install};
use crate::keys::PublicKey;
use crate::manifest::{FileEntry, MAX_MANIFEST_BYTES, PackId};
use crate::pack::Pack;
use crate::source::{Fetch, Offer, Source, decide};
use crate::wire;

/// Blocking. Asks `source` for its pack; `Ok(None)` when it has the one in `request.have`.
/// Otherwise returns the verified pack, downloading what the cache does not hold.
pub fn fetch_from(source: &Source, cache: &Cache, request: &Fetch) -> Result<Option<Pack>, Error> {
    match source {
        Source::Tcp(addr) => fetch_tcp(*addr, cache, request),
        Source::Http(url) => crate::http::fetch_http(url, cache, request),
    }
}

/// [`fetch_from`] a TCP server, for a client that takes any pack the key signed.
pub fn fetch(addr: SocketAddr, cache: &Cache, key: &PublicKey, have: Option<PackId>, timeout: Duration) -> Result<Option<Pack>, Error> {
    let request = Fetch { key, have, level: u32::MAX, timeout, progress: None };
    fetch_tcp(addr, cache, &request)
}

fn fetch_tcp(addr: SocketAddr, cache: &Cache, request: &Fetch) -> Result<Option<Pack>, Error> {
    let mut stream = TcpStream::connect_timeout(&addr, request.timeout)?;
    stream.set_read_timeout(Some(request.timeout))?;
    stream.set_write_timeout(Some(request.timeout))?;
    stream.set_nodelay(true)?;

    wire::write_hello(&mut stream, &request.have.map_or([0; 32], |id| id.0))?;
    match wire::read_array::<1>(&mut stream)?[0] {
        // Believed only when an id was sent: "nothing new" needs no signature, so with no
        // id to compare against it would let any server keep a client without content.
        wire::STATUS_UP_TO_DATE if request.have.is_some() => return Ok(None),
        wire::STATUS_PACK => {}
        other => return Err(Error::Protocol(format!("unexpected status {other}"))),
    }

    let length = wire::read_u32(&mut stream)? as usize;
    if length > MAX_MANIFEST_BYTES {
        return Err(Error::TooLarge("manifest"));
    }
    let mut manifest_bytes = vec![0u8; length];
    stream.read_exact(&mut manifest_bytes)?;
    let signature = wire::read_array::<64>(&mut stream)?;

    let offer = decide(cache, request, &manifest_bytes, signature);
    if !matches!(offer, Ok(Offer::Download(_))) {
        // Nothing wanted: tell the server, so it does not wait for a request that never comes.
        let _ = wire::write_request(&mut stream, &[]);
    }
    match offer? {
        Offer::UpToDate => Ok(None),
        Offer::Cached(pack) => Ok(Some(pack)),
        Offer::Download(download) => install(&mut Stream(&mut stream), cache, request.key, download, request.progress).map(Some),
    }
}

/// The TCP server sends every requested file back to back on the same connection.
struct Stream<'a>(&'a mut TcpStream);

impl Files for Stream<'_> {
    fn request(&mut self, needed: &[u32]) -> Result<(), Error> {
        wire::write_request(self.0, needed)?;
        self.0.flush()?;
        Ok(())
    }

    fn open(&mut self, _: &FileEntry) -> Result<Box<dyn Read + '_>, Error> {
        Ok(Box::new(&mut *self.0))
    }
}
