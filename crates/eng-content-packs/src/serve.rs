//! One client connection on the serving side.

use std::fs::File;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::error::Error;
use crate::manifest::{Manifest, PackId};
use crate::path::disk_path;
use crate::wire::{self, DeadlineReader};

/// Time a client gets to send its greeting, and again to send its file request.
const REQUEST_TIME: Duration = Duration::from_secs(20);
/// Longest a single write may block before the client counts as gone.
const WRITE_TIME: Duration = Duration::from_secs(30);

/// The pack being served, loaded once when the server starts.
pub(crate) struct Hosted {
    pub dir: PathBuf,
    pub id: PackId,
    pub manifest: Manifest,
    pub manifest_bytes: Vec<u8>,
    pub signature: [u8; 64],
}

/// What a client ended up getting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Served {
    /// It already had this pack.
    UpToDate,
    /// It was sent the manifest and this many files.
    Sent { files: u32, bytes: u64 },
}

pub(crate) fn serve(stream: &TcpStream, pack: &Hosted) -> Result<Served, Error> {
    stream.set_write_timeout(Some(WRITE_TIME))?;
    let mut output = stream;

    let mut input = DeadlineReader { stream, deadline: Instant::now() + REQUEST_TIME };
    let hello: [u8; wire::HELLO_BYTES] = wire::read_array(&mut input)?;
    if hello[..4] != wire::MAGIC || hello[4] != wire::PROTOCOL_VERSION {
        return Err(Error::Protocol("unknown greeting".to_owned()));
    }
    if hello[5..] == pack.id.0 {
        output.write_all(&[wire::STATUS_UP_TO_DATE])?;
        return Ok(Served::UpToDate);
    }

    let mut announce = vec![wire::STATUS_PACK];
    announce.extend_from_slice(&(pack.manifest_bytes.len() as u32).to_le_bytes());
    announce.extend_from_slice(&pack.manifest_bytes);
    announce.extend_from_slice(&pack.signature);
    output.write_all(&announce)?;

    let indices = read_request(stream, pack.manifest.files.len())?;
    let mut bytes = 0u64;
    for &index in &indices {
        // The path comes from the server's own manifest; the client only picks an index.
        let entry = &pack.manifest.files[index];
        let file = File::open(disk_path(&pack.dir, &entry.path))?;
        let sent = io::copy(&mut file.take(entry.size), &mut output)?;
        // The client counts on exactly `size` bytes; a file that shrank cannot be patched up.
        if sent != entry.size {
            return Err(Error::BadFile { path: entry.path.clone() });
        }
        bytes += sent;
    }
    Ok(Served::Sent { files: indices.len() as u32, bytes })
}

/// The file indices a client asks for, all checked before anything is sent.
fn read_request(stream: &TcpStream, file_count: usize) -> Result<Vec<usize>, Error> {
    let mut input = DeadlineReader { stream, deadline: Instant::now() + REQUEST_TIME };
    let count = wire::read_u32(&mut input)? as usize;
    // Also what bounds the work one connection can ask for.
    if count > file_count {
        return Err(Error::Protocol(format!("{count} files requested, pack has {file_count}")));
    }
    let mut indices = Vec::with_capacity(count);
    for _ in 0..count {
        let index = wire::read_u32(&mut input)? as usize;
        if index >= file_count {
            return Err(Error::Protocol(format!("file index {index} out of range")));
        }
        indices.push(index);
    }
    Ok(indices)
}
