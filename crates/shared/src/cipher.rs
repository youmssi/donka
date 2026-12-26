//! Encryption at rest with key rotation (DNK-40).
//!
//! AES-256-GCM with a fresh random nonce per value, and the owning row's id as
//! associated data: a payload copied onto another row does not decrypt. New
//! values are sealed with the current key. Each value names the key it was
//! sealed with (`key_id`, the start of the key's SHA-256), so after a rotation
//! the previous keys still open the values sealed before, until they are
//! re-sealed. Losing a key still in use makes its values unreadable: keys belong
//! in the installation's secret store. Used by the decision log and by second
//! sign-in steps.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use uuid::Uuid;

const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CipherError {
    #[error("must be {KEY_BYTES} random bytes in base64 (e.g. `openssl rand -base64 32`)")]
    InvalidKey,
    #[error("the system random number generator failed")]
    Random,
    #[error("the record was sealed with key {0}, which is not configured")]
    UnknownKey(String),
    #[error("the record could not be decrypted")]
    Corrupt,
}

/// A value, sealed.
#[derive(Debug, Clone)]
pub struct Sealed {
    pub key_id: String,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

/// The current key, which seals, and the previous ones, which only open.
pub struct Cipher {
    key_id: String,
    keys: HashMap<String, Aes256Gcm>,
}

// Neither a key nor anything derived from it beyond its public id is shown.
impl std::fmt::Debug for Cipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut previous: Vec<&String> =
            self.keys.keys().filter(|id| **id != self.key_id).collect();
        previous.sort();
        f.debug_struct("Cipher")
            .field("key_id", &self.key_id)
            .field("previous", &previous)
            .finish()
    }
}

/// A key's public id and its cipher, from 32 random bytes in base64.
fn decode(key: &str) -> Result<(String, Aes256Gcm), CipherError> {
    let bytes = STANDARD
        .decode(key.trim())
        .map_err(|_| CipherError::InvalidKey)?;
    if bytes.len() != KEY_BYTES {
        return Err(CipherError::InvalidKey);
    }
    let key_id = Sha256::digest(&bytes)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((key_id, Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&bytes))))
}

impl Cipher {
    /// From the base64 value of a key setting (e.g. `DONKA_DECISION_LOG_KEY`).
    pub fn from_base64(key: &str) -> Result<Self, CipherError> {
        let (key_id, aead) = decode(key)?;
        Ok(Self {
            keys: HashMap::from([(key_id.clone(), aead)]),
            key_id,
        })
    }

    /// Adds previous keys (e.g. `DONKA_DECISION_LOG_PREVIOUS_KEYS`): they open the
    /// values sealed with them, and never seal.
    pub fn with_previous<'a>(
        mut self,
        keys: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, CipherError> {
        for key in keys {
            let (key_id, aead) = decode(key)?;
            self.keys.entry(key_id).or_insert(aead);
        }
        Ok(self)
    }

    /// The ids of the previous keys, sorted.
    pub fn previous_key_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .keys
            .keys()
            .filter(|id| **id != self.key_id)
            .cloned()
            .collect();
        ids.sort();
        ids
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    pub fn seal(&self, record: Uuid, plaintext: &[u8]) -> Result<Sealed, CipherError> {
        let mut nonce = [0u8; NONCE_BYTES];
        getrandom::fill(&mut nonce).map_err(|_| CipherError::Random)?;
        let ciphertext = self.keys[&self.key_id]
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext,
                    aad: record.as_bytes(),
                },
            )
            .map_err(|_| CipherError::Corrupt)?;
        Ok(Sealed {
            key_id: self.key_id.clone(),
            nonce: nonce.to_vec(),
            ciphertext,
        })
    }

    pub fn open(&self, record: Uuid, sealed: &Sealed) -> Result<Vec<u8>, CipherError> {
        let aead = self
            .keys
            .get(&sealed.key_id)
            .ok_or_else(|| CipherError::UnknownKey(sealed.key_id.clone()))?;
        if sealed.nonce.len() != NONCE_BYTES {
            return Err(CipherError::Corrupt);
        }
        aead.decrypt(
            Nonce::from_slice(&sealed.nonce),
            Payload {
                msg: &sealed.ciphertext,
                aad: record.as_bytes(),
            },
        )
        .map_err(|_| CipherError::Corrupt)
    }
}

#[cfg(test)]
mod tests;
