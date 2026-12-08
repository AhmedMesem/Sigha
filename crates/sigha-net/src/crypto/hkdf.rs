//! HKDF (RFC 5869) over the HMAC above.
//!
//! Extract takes a salt and input key material to one pseudorandom key; expand
//! turns that key and a context string into as many bytes as the caller asks
//! for, up to 255 hash lengths. That ceiling is the counter byte, and it is
//! enforced rather than wrapped: a caller asking for more would get the first
//! blocks over again, and repeating key material is the one thing a key
//! derivation function must not do quietly.

use super::hmac;
use crate::Error;

/// The length of a SHA-256 pseudorandom key.
pub const HASH_LEN: usize = 32;

/// The most bytes one pseudorandom key can expand to: 255 blocks of 32.
pub const MAX_OUT: usize = 255 * HASH_LEN;

/// The pseudorandom key for `ikm` under `salt`.
///
/// RFC 5869 §2.2: a salt that is not given is HashLen zero bytes. HMAC's own
/// key rule makes an empty key and a zero-filled one the same string, so the
/// two agree, but the document names zeros and this follows the document.
pub fn extract(salt: &[u8], ikm: &[u8]) -> [u8; HASH_LEN] {
    if salt.is_empty() {
        hmac::mac(&[0u8; HASH_LEN], ikm)
    } else {
        hmac::mac(salt, ikm)
    }
}

/// Fill `out` from `prk` and `info`.
///
/// RFC 5869 §2.3: T(i) is HMAC over the previous block, the context string and
/// the counter, and the output is the blocks in order. The counter starts at
/// one, which is why the block index is incremented before it is used.
pub fn expand(prk: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), Error> {
    if out.len() > MAX_OUT {
        return Err(Error::Crypto {
            what: "hkdf expand".into(),
            detail: format!(
                "{} bytes asked for, and {} is the most one pseudorandom key produces",
                out.len(),
                MAX_OUT
            ),
        });
    }
    let mut previous: Vec<u8> = Vec::new();
    for (index, block) in out.chunks_mut(HASH_LEN).enumerate() {
        let counter = u8::try_from(index + 1).map_err(|_| Error::Crypto {
            what: "hkdf expand".into(),
            detail: format!("block {} is past what one counter byte can name", index + 1),
        })?;
        let mut input = Vec::with_capacity(previous.len() + info.len() + 1);
        input.extend_from_slice(&previous);
        input.extend_from_slice(info);
        input.push(counter);
        let t = hmac::mac(prk, &input);
        let take = block.len();
        if let (Some(dest), Some(src)) = (block.get_mut(..take), t.get(..take)) {
            dest.copy_from_slice(src);
        }
        previous = t.to_vec();
    }
    Ok(())
}

/// Extract and then expand, which is the pair a handshake asks for.
pub fn derive(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), Error> {
    let prk = extract(salt, ikm);
    expand(&prk, info, out)
}
