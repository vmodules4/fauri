//! The room's own framing. Every frame starts with a kind byte; only `DATA` carries the game's
//! bytes (after the kind byte, unchanged).

use fauri_codec::{Malformed, Reader, Writer};

use crate::{Refusal, Slot};

const HELLO: u8 = 1;
const WELCOME: u8 = 2;
const REFUSED: u8 = 3;
const JOINED: u8 = 4;
const LEFT: u8 = 5;
const DATA: u8 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Frame {
    /// Guest -> host, first frame: the game's protocol tag and version.
    Hello { tag: String, version: u16 },
    /// Host -> new guest: its slot and everyone present (itself included).
    Welcome { slot: Slot, present: Vec<Slot> },
    Refused(Refusal),
    Joined(Slot),
    Left(Slot),
    Data(Vec<u8>),
}

pub(crate) fn data(bytes: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(bytes.len() + 1);
    frame.push(DATA);
    frame.extend_from_slice(bytes);
    frame
}

impl Frame {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        match self {
            Frame::Hello { tag, version } => {
                writer.u8(HELLO);
                writer.str(tag);
                writer.u16(*version);
            }
            Frame::Welcome { slot, present } => {
                writer.u8(WELCOME);
                writer.u8(*slot);
                writer.list(present, |writer, slot| writer.u8(*slot));
            }
            Frame::Refused(refusal) => {
                writer.u8(REFUSED);
                match *refusal {
                    Refusal::WrongGame => writer.u8(0),
                    Refusal::WrongVersion { host, guest } => {
                        writer.u8(1);
                        writer.u16(host);
                        writer.u16(guest);
                    }
                    Refusal::Full { max } => {
                        writer.u8(2);
                        writer.u8(max);
                    }
                    Refusal::Malformed => writer.u8(3),
                }
            }
            Frame::Joined(slot) => {
                writer.u8(JOINED);
                writer.u8(*slot);
            }
            Frame::Left(slot) => {
                writer.u8(LEFT);
                writer.u8(*slot);
            }
            Frame::Data(bytes) => return data(bytes),
        }
        writer.0
    }

    pub(crate) fn decode(frame: &[u8]) -> Result<Self, Malformed> {
        let mut reader = Reader(frame);
        let decoded = match reader.u8()? {
            HELLO => Frame::Hello { tag: reader.str()?, version: reader.u16()? },
            WELCOME => Frame::Welcome { slot: reader.u8()?, present: reader.list(|reader| reader.u8())? },
            REFUSED => Frame::Refused(match reader.u8()? {
                0 => Refusal::WrongGame,
                1 => Refusal::WrongVersion { host: reader.u16()?, guest: reader.u16()? },
                2 => Refusal::Full { max: reader.u8()? },
                3 => Refusal::Malformed,
                _ => return Err(Malformed),
            }),
            JOINED => Frame::Joined(reader.u8()?),
            LEFT => Frame::Left(reader.u8()?),
            DATA => return Ok(Frame::Data(reader.0.to_vec())),
            _ => return Err(Malformed),
        };
        if reader.0.is_empty() { Ok(decoded) } else { Err(Malformed) }
    }
}
