//! Checking `botcito-update.json.sig` against trusted public keys. The
//! program and xtask both include this file, next to `keys.rs`, so they
//! accept exactly the same signatures (design D2, D3).

use super::keys::{self, id_hex};
use minisign_verify::{PublicKey, Signature};

/// Why a signature file was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigError {
    /// Not a minisign signature file, or too big, or too many blocks.
    Malformed(String),
    /// Every signature was made by keys that are not trusted (their ids).
    UnknownKey(Vec<String>),
    /// A signature by a trusted key does not match the data (its key id).
    Invalid(String),
}

impl std::fmt::Display for SigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SigError::Malformed(why) => write!(f, "malformed signature file: {why}"),
            SigError::UnknownKey(ids) => {
                write!(f, "signed only by unknown keys {}", ids.join(", "))
            }
            SigError::Invalid(id) => write!(f, "the signature by key {id} does not match"),
        }
    }
}

/// Checks the signature file `sig` of `data` with the `trusted` public keys
/// (base64). Returns the id of the key that signed it.
pub fn verify(data: &[u8], sig: &[u8], trusted: &[String]) -> Result<String, SigError> {
    let text = std::str::from_utf8(sig).map_err(|_| SigError::Malformed("not text".into()))?;
    let blocks = keys::signature_blocks(text).map_err(SigError::Malformed)?;
    let mut unknown = Vec::new();
    let mut invalid = None;
    for block in &blocks {
        let signature = Signature::decode(block).map_err(|e| SigError::Malformed(e.to_string()))?;
        let id = keys::signature_key_id(block).expect("checked by signature_blocks");
        let key = trusted
            .iter()
            .filter(|k| keys::public_key_id(k) == Some(id))
            .find_map(|k| PublicKey::from_base64(k).ok());
        match key {
            None => unknown.push(id_hex(&id)),
            // Only prehashed Ed25519 ("ED"): no legacy signatures.
            Some(key) => match key.verify(data, &signature, false) {
                Ok(()) => return Ok(id_hex(&id)),
                Err(_) => invalid = invalid.or(Some(id_hex(&id))),
            },
        }
    }
    Err(match invalid {
        Some(id) => SigError::Invalid(id),
        None => SigError::UnknownKey(unknown),
    })
}
