//! AEAD_CHACHA20_POLY1305 (RFC 8439 §2.8): one key, one nonce, and the bytes
//! that come out either authenticate or do not.
//!
//! The construction is the document's: the one-time key is the first 32 bytes of
//! block zero, the ciphertext is the plaintext XORed from block one, and the tag
//! covers the additional data, the ciphertext, and both their lengths, each
//! padded to sixteen bytes. Lengths go in the tag, so a message cannot be
//! truncated or extended into another valid one.
//!
//! `open` returns the plaintext only when the tag matches. The comparison is
//! constant time, and the plaintext buffer is dropped rather than returned on
//! failure.

use super::{chacha, poly1305};
use crate::Error;

/// The nonce length, re-exported so a caller does not have to know the cipher.
pub use chacha::{KEY, NONCE};

const ZEROS: [u8; 16] = [0u8; 16];

/// Refuse a length that would make the block counter wrap, which would reuse a
/// keystream. The transport's own size cap is far below this.
fn too_long(len: usize) -> Option<Error> {
    if len / chacha::BLOCK >= u32::MAX as usize {
        Some(Error::Crypto {
            what: "aead".into(),
            detail: format!("{} bytes is more than one nonce can carry", len),
        })
    } else {
        None
    }
}

fn one_time_key(key: &[u8; KEY], nonce: &[u8; NONCE]) -> [u8; 32] {
    let block = chacha::block(key, 0, nonce);
    let mut otk = [0u8; 32];
    if let Some(first) = block.get(..32) {
        otk.copy_from_slice(first);
    }
    otk
}

/// The bytes the tag is computed over: the additional data, the ciphertext, and
/// the two lengths, each part padded to a multiple of sixteen.
fn mac_input(aad: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(aad.len() + ciphertext.len() + 48);
    for part in [aad, ciphertext] {
        input.extend_from_slice(part);
        let rem = part.len() % 16;
        if rem != 0 {
            input.extend_from_slice(ZEROS.get(..16 - rem).unwrap_or_default());
        }
    }
    input.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    input.extend_from_slice(&(ciphertext.len() as u64).to_le_bytes());
    input
}

/// The ciphertext followed by the sixteen-byte tag.
pub fn seal(key: &[u8; KEY], nonce: &[u8; NONCE], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, Error> {
    if let Some(e) = too_long(plaintext.len()) {
        return Err(e);
    }
    let otk = one_time_key(key, nonce);
    let mut out = plaintext.to_vec();
    chacha::xor(key, 1, nonce, &mut out);
    let tag = poly1305::tag(&otk, &mac_input(aad, &out));
    out.extend_from_slice(&tag);
    Ok(out)
}

/// The plaintext, or a refusal naming which of the three things did not match.
pub fn open(key: &[u8; KEY], nonce: &[u8; NONCE], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Error> {
    let split = match sealed.len().checked_sub(poly1305::TAG) {
        Some(n) => n,
        None => {
            return Err(Error::Crypto {
                what: "aead open".into(),
                detail: format!(
                    "{} bytes is shorter than the {} byte tag, so nothing was sealed here",
                    sealed.len(),
                    poly1305::TAG
                ),
            });
        }
    };
    let (ciphertext, tag) = sealed.split_at(split);
    let otk = one_time_key(key, nonce);
    if !poly1305::verify(&otk, &mac_input(aad, ciphertext), tag) {
        return Err(Error::Crypto {
            what: "aead open".into(),
            detail: "the tag does not match: the ciphertext, the additional data or the key is not the one that sealed it"
                .into(),
        });
    }
    let mut plaintext = ciphertext.to_vec();
    chacha::xor(key, 1, nonce, &mut plaintext);
    Ok(plaintext)
}
