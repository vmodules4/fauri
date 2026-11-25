//! Ed25519 keys as hex text, signing and verification.

use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::error::Error;
use crate::hash::{from_hex, to_hex};

/// Verifies packs. Ships with the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

/// Signs packs. Stays on the machine that builds them.
#[derive(Clone)]
pub struct SecretKey(SigningKey);

/// A fresh key pair from the operating system's random source.
///
/// # Panics
/// When the operating system cannot supply randomness.
pub fn keygen() -> (SecretKey, PublicKey) {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).expect("the operating system has no random source");
    let secret = SecretKey(SigningKey::from_bytes(&seed));
    let public = secret.public();
    (secret, public)
}

impl PublicKey {
    /// 64 hex digits; surrounding whitespace (a key file's line ending) is ignored.
    pub fn from_hex(text: &str) -> Result<PublicKey, Error> {
        let bytes = from_hex::<32>(text.trim()).ok_or(Error::BadKey)?;
        VerifyingKey::from_bytes(&bytes).map(PublicKey).map_err(|_| Error::BadKey)
    }

    pub fn to_hex(&self) -> String {
        to_hex(self.0.as_bytes())
    }

    /// `Err(BadSignature)` unless `signature` was made over `message` by the matching secret key.
    pub fn verify(&self, message: &[u8], signature: &[u8; 64]) -> Result<(), Error> {
        self.0
            .verify_strict(message, &Signature::from_bytes(signature))
            .map_err(|_| Error::BadSignature)
    }
}

impl SecretKey {
    /// 64 hex digits; surrounding whitespace (a key file's line ending) is ignored.
    pub fn from_hex(text: &str) -> Result<SecretKey, Error> {
        let bytes = from_hex::<32>(text.trim()).ok_or(Error::BadKey)?;
        Ok(SecretKey(SigningKey::from_bytes(&bytes)))
    }

    pub fn to_hex(&self) -> String {
        to_hex(&self.0.to_bytes())
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(self.0.verifying_key())
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.0.sign(message).to_bytes()
    }
}

// Not derived: a secret must not end up in a log through `{:?}`.
impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}
