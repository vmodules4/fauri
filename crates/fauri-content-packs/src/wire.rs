//! Wire protocol constants and small read/write helpers. All integers are little-endian.
//!
//! ```text
//! client: "M3PK", u8 version = 1, [u8; 32] id it has (zeros = none)
//! server: u8 status   0 = up to date, connection ends
//!                     1 = u32 manifest length, manifest bytes, [u8; 64] signature
//! client: u32 count, count * u32 index into the manifest's file list
//! server: the bytes of each requested file, in the requested order, nothing in between
//! ```

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Instant;

pub(crate) const MAGIC: [u8; 4] = *b"M3PK";
pub(crate) const PROTOCOL_VERSION: u8 = 1;
pub(crate) const HELLO_BYTES: usize = 4 + 1 + 32;
pub(crate) const STATUS_UP_TO_DATE: u8 = 0;
pub(crate) const STATUS_PACK: u8 = 1;

pub(crate) fn read_array<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0u8; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    read_array(reader).map(u32::from_le_bytes)
}

pub(crate) fn write_hello(writer: &mut impl Write, have: &[u8; 32]) -> io::Result<()> {
    let mut hello = Vec::with_capacity(HELLO_BYTES);
    hello.extend_from_slice(&MAGIC);
    hello.push(PROTOCOL_VERSION);
    hello.extend_from_slice(have);
    writer.write_all(&hello)
}

pub(crate) fn write_request(writer: &mut impl Write, indices: &[u32]) -> io::Result<()> {
    let mut request = Vec::with_capacity(4 + indices.len() * 4);
    request.extend_from_slice(&(indices.len() as u32).to_le_bytes());
    for index in indices {
        request.extend_from_slice(&index.to_le_bytes());
    }
    writer.write_all(&request)
}

/// Reads from a socket until a fixed moment. A plain read timeout restarts with every byte,
/// so a peer sending one byte at a time could hold a thread almost indefinitely.
pub(crate) struct DeadlineReader<'a> {
    pub stream: &'a TcpStream,
    pub deadline: Instant,
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buffer)
    }
}
