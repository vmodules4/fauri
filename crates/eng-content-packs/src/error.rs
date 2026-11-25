//! The one error type of the crate.

use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The manifest text is malformed, not canonical or lists an unsafe path.
    BadManifest(String),
    /// The signature is missing, malformed or made by another key.
    BadSignature,
    /// A listed file is missing, has the wrong size or the wrong hash.
    BadFile { path: String },
    /// One of the size limits is exceeded; the text says which.
    TooLarge(&'static str),
    /// The peer broke the wire protocol.
    Protocol(String),
    /// A hex string does not hold a valid key.
    BadKey,
    /// The pack needs a newer client (`requires` in its manifest is above our level).
    NeedsNewerClient { requires: u32, level: u32 },
    /// This device set the pack aside earlier (its rules failed here).
    Broken(String),
    /// An HTTP request failed (status, DNS, TLS ...).
    Http(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "i/o error: {error}"),
            Error::BadManifest(why) => write!(f, "bad manifest: {why}"),
            Error::BadSignature => write!(f, "bad pack signature"),
            Error::BadFile { path } => {
                write!(f, "file `{path}` is missing or does not match the manifest")
            }
            Error::TooLarge(what) => write!(f, "too large: {what}"),
            Error::Protocol(why) => write!(f, "protocol error: {why}"),
            Error::BadKey => write!(f, "bad key"),
            Error::NeedsNewerClient { requires, level } => {
                write!(f, "the pack needs a newer game (content level {requires}, this build has {level})")
            }
            Error::Broken(why) => write!(f, "the pack was set aside on this device: {why}"),
            Error::Http(why) => write!(f, "http: {why}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}
