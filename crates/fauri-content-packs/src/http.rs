//! Packs on a plain web server or CDN: no pack server needed, just files.
//!
//! ```text
//! <url>/latest                 name of the current pack directory, e.g. "v4"
//! <url>/v4/pack.manifest       a pack directory exactly as `pack build` writes it
//! <url>/v4/pack.sig
//! <url>/v4/<file path>
//! ```
//!
//! Directories are never changed once uploaded; publishing a pack is uploading its directory
//! and then rewriting `latest`. A `<url>` without `latest` is taken as a pack directory itself.
//! Everything is checked against the signed manifest, so plain `http://` is as safe as
//! `https://` for the content itself.

use std::io::Read;

use crate::cache::Cache;
use crate::error::Error;
use crate::hash::from_hex;
use crate::install::{Files, install};
use crate::manifest::{FileEntry, MANIFEST_NAME, MAX_MANIFEST_BYTES, SIGNATURE_NAME};
use crate::pack::Pack;
use crate::source::{Fetch, Offer, decide};

/// `latest` and the signature are a few bytes of text.
const SMALL_TEXT: u64 = 4096;

pub(crate) fn fetch_http(url: &str, cache: &Cache, request: &Fetch) -> Result<Option<Pack>, Error> {
    let agent = ureq::AgentBuilder::new().timeout_connect(request.timeout).timeout_read(request.timeout).build();
    let base = match get(&agent, &format!("{url}/latest"), SMALL_TEXT) {
        Ok(name) => {
            let name = String::from_utf8(name).map_err(|_| Error::Protocol("`latest` is not text".into()))?;
            let name = name.trim();
            if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
                return Err(Error::Protocol(format!("`latest` names no pack directory: {name:?}")));
            }
            format!("{url}/{name}")
        }
        Err(Error::Http(why)) if why.starts_with("404") => url.to_owned(),
        Err(error) => return Err(error),
    };

    let manifest_bytes = get(&agent, &format!("{base}/{MANIFEST_NAME}"), MAX_MANIFEST_BYTES as u64)?;
    let signature = get(&agent, &format!("{base}/{SIGNATURE_NAME}"), SMALL_TEXT)?;
    let signature = std::str::from_utf8(&signature).ok().and_then(|text| from_hex::<64>(text.trim())).ok_or(Error::BadSignature)?;

    match decide(cache, request, &manifest_bytes, signature)? {
        Offer::UpToDate => Ok(None),
        Offer::Cached(pack) => Ok(Some(pack)),
        Offer::Download(download) => install(&mut Web { agent, base }, cache, request.key, download, request.progress).map(Some),
    }
}

/// One GET per file.
struct Web {
    agent: ureq::Agent,
    base: String,
}

impl Files for Web {
    fn request(&mut self, _: &[u32]) -> Result<(), Error> {
        Ok(())
    }

    fn open(&mut self, entry: &FileEntry) -> Result<Box<dyn Read + '_>, Error> {
        // Paths in a manifest are checked to be plain `a/b/c.ext` with safe characters.
        let response = self.agent.get(&format!("{}/{}", self.base, entry.path)).call().map_err(http)?;
        Ok(Box::new(response.into_reader().take(entry.size)))
    }
}

/// A whole small response, refusing anything longer than `limit`.
fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let response = agent.get(url).call().map_err(http)?;
    let mut bytes = Vec::new();
    response.into_reader().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::TooLarge("http response"));
    }
    Ok(bytes)
}

fn http(error: ureq::Error) -> Error {
    match error {
        ureq::Error::Status(code, response) => Error::Http(format!("{code} {} ({})", response.status_text(), response.get_url())),
        ureq::Error::Transport(transport) => Error::Http(transport.to_string()),
    }
}
