//! AES-128-GCM as NIST SP 800-38D writes it: the AEAD of
//! TLS_AES_128_GCM_SHA256, the suite RFC 8446 §9.1 makes mandatory.
//!
//! Two halves that share a key: counter mode for secrecy, and GHASH over the
//! additional data, the ciphertext and both their lengths for authenticity. The
//! lengths go into the tag, so a message cannot be cut short or extended into
//! another message that verifies.
//!
//! `open` returns the plaintext only when the tag matches, and the comparison is
//! constant time: an early return on the first differing byte tells an attacker
//! how much of a forged tag was right.

use super::aes;
use crate::Error;

/// The key, nonce and tag sizes of this suite. The nonce is 96 bits because that
/// is the length RFC 8446 §5.3 constructs, and GCM's own construction for it is
/// the one that needs no hashing step.
pub const KEY: usize = 16;
pub const NONCE: usize = 12;
pub const TAG: usize = 16;

/// The largest plaintext one call will take. SP 800-38D caps a message at 2^39-256
/// bits; the transport's own record cap is far below that, and a length that would
/// wrap the counter is refused rather than wrapped.
const MAX: usize = 1 << 32;

fn too_long(len: usize) -> Option<Error> {
    if len > MAX {
        Some(Error::Crypto {
            what: "gcm".into(),
            detail: format!("{} bytes is more than one nonce can carry", len),
        })
    } else {
        None
    }
}

/// GHASH's multiplication in GF(2^128), bit by bit, with SP 800-38D §6.3's
/// reduction: the field is the one x^128 + x^7 + x^2 + x + 1 makes, and the shift
/// that overflows brings 0xe1 back in at the top. Bit by bit is slow and it is the
/// version that can be read against the document; a table would be faster and
/// harder to check.
fn multiply(x: &[u8; 16], y: &[u8; 16]) -> [u8; 16] {
    let mut z = [0u8; 16];
    let mut v = *y;
    for bit in 0..128 {
        let set = x.get(bit / 8).map(|byte| (byte >> (7 - (bit % 8))) & 1).unwrap_or(0);
        if set == 1 {
            for (slot, byte) in z.iter_mut().zip(v.iter()) {
                *slot ^= *byte;
            }
        }
        let carry = v.get(15).map(|byte| byte & 1).unwrap_or(0);
        let mut shifted = [0u8; 16];
        for at in 0..16 {
            let here = v.get(at).copied().unwrap_or(0) >> 1;
            let from_above = if at > 0 { (v.get(at - 1).copied().unwrap_or(0) & 1) << 7 } else { 0 };
            if let Some(slot) = shifted.get_mut(at) {
                *slot = here | from_above;
            }
        }
        v = shifted;
        if carry == 1 {
            if let Some(top) = v.first_mut() {
                *top ^= 0xe1;
            }
        }
    }
    z
}

/// GHASH over whole sixteen-byte blocks, with a short final block padded with
/// zeros, which is how the document defines it for data that is not a multiple of
/// the block size.
fn ghash(h: &[u8; 16], data: &[u8]) -> [u8; 16] {
    let mut y = [0u8; 16];
    for block in data.chunks(16) {
        let mut padded = [0u8; 16];
        if let Some(dst) = padded.get_mut(..block.len()) {
            dst.copy_from_slice(block);
        }
        for (slot, byte) in y.iter_mut().zip(padded.iter()) {
            *slot ^= *byte;
        }
        y = multiply(&y, h);
    }
    y
}

/// The counter mode: the plaintext XORed with the encrypted counter blocks, with
/// the counter starting at J0 + 1 and incrementing in the low thirty-two bits.
fn counter_mode(aes: &aes::Aes128, j0: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
    let mut counter = *j0;
    let mut out = Vec::with_capacity(plaintext.len());
    for block in plaintext.chunks(16) {
        // inc32: only the last four bytes move, and they wrap within themselves.
        let low = u32::from_be_bytes([counter[12], counter[13], counter[14], counter[15]]).wrapping_add(1);
        counter[12..16].copy_from_slice(&low.to_be_bytes());
        let stream = aes.encrypt(&counter);
        for (at, byte) in block.iter().enumerate() {
            out.push(byte ^ stream.get(at).copied().unwrap_or(0));
        }
    }
    out
}

/// J0 for a 96-bit nonce: the nonce, then a one. SP 800-38D §7.1's other case,
/// a nonce that is not 96 bits, needs GHASH here and is not one this suite uses.
fn j0(nonce: &[u8; NONCE]) -> [u8; 16] {
    let mut out = [0u8; 16];
    if let Some(dst) = out.get_mut(..NONCE) {
        dst.copy_from_slice(nonce);
    }
    if let Some(last) = out.last_mut() {
        *last = 1;
    }
    out
}

/// The bytes GHASH authenticates: the additional data, the ciphertext, and the two
/// lengths in bits, each padded to a block boundary.
fn authenticated(aad: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(aad.len() + ciphertext.len() + 48);
    for part in [aad, ciphertext] {
        data.extend_from_slice(part);
        let rem = part.len() % 16;
        if rem != 0 {
            data.extend_from_slice(&[0u8; 16][..16 - rem]);
        }
    }
    data.extend_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    data.extend_from_slice(&((ciphertext.len() as u64) * 8).to_be_bytes());
    data
}

/// The tag: GHASH of everything, masked with the encryption of J0.
fn tag(aes: &aes::Aes128, h: &[u8; 16], j0: &[u8; 16], aad: &[u8], ciphertext: &[u8]) -> [u8; TAG] {
    let summed = ghash(h, &authenticated(aad, ciphertext));
    let mask = aes.encrypt(j0);
    let mut out = [0u8; TAG];
    for (slot, (a, b)) in out.iter_mut().zip(summed.iter().zip(mask.iter())) {
        *slot = a ^ b;
    }
    out
}

/// The ciphertext followed by the sixteen-byte tag.
pub fn seal(key: &[u8; KEY], nonce: &[u8; NONCE], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, Error> {
    if let Some(e) = too_long(plaintext.len()) {
        return Err(e);
    }
    let aes = aes::Aes128::new(key);
    let h = aes.encrypt(&[0u8; 16]);
    let j0 = j0(nonce);
    let mut out = counter_mode(&aes, &j0, plaintext);
    let tag = tag(&aes, &h, &j0, aad, &out);
    out.extend_from_slice(&tag);
    Ok(out)
}

/// The plaintext, or a refusal naming which of the three things did not match.
pub fn open(key: &[u8; KEY], nonce: &[u8; NONCE], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Error> {
    let split = match sealed.len().checked_sub(TAG) {
        Some(n) => n,
        None => {
            return Err(Error::Crypto {
                what: "gcm open".into(),
                detail: format!("{} bytes is shorter than the {} byte tag, so nothing was sealed here", sealed.len(), TAG),
            });
        }
    };
    let (ciphertext, sent) = sealed.split_at(split);
    let aes = aes::Aes128::new(key);
    let h = aes.encrypt(&[0u8; 16]);
    let j0 = j0(nonce);
    let expected = tag(&aes, &h, &j0, aad, ciphertext);
    let mut difference = 0u8;
    for (a, b) in expected.iter().zip(sent.iter()) {
        difference |= a ^ b;
    }
    if difference != 0 {
        return Err(Error::Crypto {
            what: "gcm open".into(),
            detail: "the tag does not match: the ciphertext, the additional data or the key is not the one that sealed it"
                .into(),
        });
    }
    Ok(counter_mode(&aes, &j0, ciphertext))
}
