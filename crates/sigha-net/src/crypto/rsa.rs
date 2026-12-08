//! RSASSA-PKCS1-v1_5 and RSASSA-PSS verification (RFC 8017 sections 8.2 and
//! 8.1), on the modular arithmetic in [`super::bignum`].
//!
//! Verification is one public operation and a check of what comes out. The
//! signature is raised to the public exponent, which gives back the encoded
//! block the signer built, and the block either has the shape the scheme defines
//! for the algorithm the caller named or it does not.
//!
//! Both schemes bind the block to a digest algorithm, and they do it in different
//! places, which is why both are here rather than one:
//!
//! In PKCS#1 v1.5 the algorithm is written into the block, in the DigestInfo, so
//! the check compares the whole DigestInfo against the canonical encoding of the
//! algorithm asked for. A signature made with SHA-384 and verified as SHA-256
//! fails there, and so does a block whose DigestInfo was written with a
//! different tag or a missing NULL: those are not the encoding of anything this
//! tree names, and accepting them would be accepting a second spelling of a
//! digest algorithm.
//!
//! In PSS the algorithm is not in the block at all. It is in the hash of the
//! message, so a good signature verified as the wrong algorithm fails at the
//! last comparison, H against H', and nothing earlier can catch it. That is the
//! negative that matters for this scheme: a signature that is genuinely valid,
//! verified with the wrong digest, must be refused.
//!
//! Nothing here is secret. The modulus, the exponent and the signature are all
//! public, so the comparisons return early and say what was wrong; constant time
//! matters for a tag under a shared key, not for a signature anyone can check.

use super::bignum::Modulus;
use super::digest::Digest;
use crate::Error;

fn bad(what: &str, detail: String) -> Error {
    Error::Crypto { what: what.into(), detail }
}

/// The largest exponent taken, in bytes. Public exponents are two or three
/// bytes in practice; this bound is here so that a certificate cannot ask for a
/// exponentiation longer than the deadline allows.
const MAX_EXPONENT: usize = 64;

#[derive(Clone, Debug)]
pub struct PublicKey {
    modulus: Modulus,
    exponent: Vec<u8>,
}

impl PublicKey {
    /// A key from its two integers as a certificate carries them: the modulus
    /// and the public exponent, big-endian, with the sign byte DER adds allowed
    /// and dropped.
    pub fn new(modulus_be: &[u8], exponent_be: &[u8]) -> Result<PublicKey, Error> {
        let modulus = Modulus::from_be(modulus_be)?;
        let mut start = 0;
        while exponent_be.get(start).copied() == Some(0) {
            start += 1;
        }
        let e = exponent_be.get(start..).unwrap_or_default();
        if e.is_empty() {
            return Err(bad("rsa exponent", "no bytes".into()));
        }
        if e.len() > MAX_EXPONENT {
            return Err(bad("rsa exponent", format!("{} bytes, more than this takes", e.len())));
        }
        if e.last().copied().unwrap_or(0) & 1 == 0 {
            return Err(bad("rsa exponent", "even, and no public exponent is".into()));
        }
        if e.len() == 1 && e.first().copied() == Some(1) {
            return Err(bad("rsa exponent", "one, which leaves every block where it was".into()));
        }
        Ok(PublicKey { modulus, exponent: e.to_vec() })
    }

    /// The key length k in bytes.
    pub fn k(&self) -> usize {
        self.modulus.bytes()
    }

    /// modBits: the bit length of the modulus.
    pub fn bits(&self) -> usize {
        self.modulus.bits()
    }

    /// RSAVP1: s^e mod n, as k bytes. This is the whole of the public operation,
    /// and the check compares its output with a block built outside the tree.
    pub fn recover(&self, sig: &[u8]) -> Result<Vec<u8>, Error> {
        if sig.len() != self.k() {
            return Err(bad(
                "rsa signature",
                format!("{} bytes where the key is {} bytes", sig.len(), self.k()),
            ));
        }
        self.modulus.pow(sig, &self.exponent)
    }

    /// RSASSA-PKCS1-v1_5-VERIFY (RFC 8017 section 8.2.2).
    pub fn verify_pkcs1_v1_5(&self, d: Digest, msg: &[u8], sig: &[u8]) -> Result<(), Error> {
        let em = self.recover(sig)?;
        // EM = 0x00 || 0x01 || PS || 0x00 || T, with PS at least eight 0xff.
        if em.first().copied() != Some(0x00) || em.get(1).copied() != Some(0x01) {
            return Err(bad("pkcs1 v1.5", "the block does not begin 00 01".into()));
        }
        let mut i = 2;
        while em.get(i).copied() == Some(0xff) {
            i += 1;
        }
        let padding = i - 2;
        if padding < 8 {
            return Err(bad(
                "pkcs1 v1.5",
                format!("{} bytes of padding where RFC 8017 wants at least eight", padding),
            ));
        }
        if em.get(i).copied() != Some(0x00) {
            return Err(bad("pkcs1 v1.5", "the padding is not followed by a zero byte".into()));
        }
        let t = em.get(i + 1..).unwrap_or_default();
        let want = d.digest_info(msg);
        if t == want.as_slice() {
            return Ok(());
        }
        // Say which algorithm the block actually names. A chain that fails here
        // is usually a signature over the right message with the wrong hash, and
        // "not the encoding of SHA-256" is a worse message than naming it.
        for other in Digest::all() {
            if other == d {
                continue;
            }
            if t == other.digest_info(msg).as_slice() {
                return Err(bad(
                    "pkcs1 v1.5",
                    format!("the block carries a {} digest where {} was asked for", other.name(), d.name()),
                ));
            }
        }
        Err(bad("pkcs1 v1.5", format!("the digest info is not the encoding of {}", d.name())))
    }

    /// RSASSA-PSS-VERIFY (RFC 8017 section 9.1.2) with MGF1 over the same hash.
    pub fn verify_pss(&self, d: Digest, msg: &[u8], sig: &[u8], salt_len: usize) -> Result<(), Error> {
        let em_bits = self.bits() - 1;
        let em_len = em_bits.div_ceil(8);
        let k = self.k();
        let full = self.recover(sig)?;
        // I2OSP(m, emLen): when emLen is shorter than k, the difference is
        // leading zero bytes or the value was out of range.
        if k > em_len {
            let lead = full.get(..k - em_len).unwrap_or_default();
            if lead.iter().any(|b| *b != 0) {
                return Err(bad("pss", "the recovered value does not fit emLen".into()));
            }
        }
        let em = full.get(k - em_len..).unwrap_or_default();
        let h_len = d.len();
        if em_len < h_len + salt_len + 2 {
            return Err(bad(
                "pss",
                format!("emLen {} cannot hold {} and a {} byte salt", em_len, d.name(), salt_len),
            ));
        }
        if em.last().copied() != Some(0xbc) {
            return Err(bad("pss", "the block does not end in 0xbc".into()));
        }
        let db_len = em_len - h_len - 1;
        let masked_db = em.get(..db_len).unwrap_or_default();
        let h = em.get(db_len..em_len - 1).unwrap_or_default();
        let top_bits = 8 * em_len - em_bits;
        if top_bits > 0 {
            let mask = 0xffu8 << (8 - top_bits);
            if masked_db.first().copied().unwrap_or(0) & mask != 0 {
                return Err(bad("pss", format!("the top {} bits of maskedDB are not zero", top_bits)));
            }
        }
        let mask = mgf1(d, h, db_len);
        let mut db = vec![0u8; db_len];
        for (i, slot) in db.iter_mut().enumerate() {
            *slot = masked_db.get(i).copied().unwrap_or(0) ^ mask.get(i).copied().unwrap_or(0);
        }
        if top_bits > 0 {
            let clear = 0xffu8 >> top_bits;
            if let Some(first) = db.first_mut() {
                *first &= clear;
            }
        }
        // DB = PS || 0x01 || salt, with PS of zeros.
        let ps_len = db_len - salt_len - 1;
        if db.get(..ps_len).unwrap_or_default().iter().any(|b| *b != 0) {
            return Err(bad("pss", "the padding before the salt is not zero".into()));
        }
        if db.get(ps_len).copied() != Some(0x01) {
            return Err(bad("pss", "the separator before the salt is not 0x01".into()));
        }
        let salt = db.get(ps_len + 1..).unwrap_or_default();
        let mut m_prime = Vec::with_capacity(8 + h_len + salt_len);
        m_prime.extend_from_slice(&[0u8; 8]);
        m_prime.extend_from_slice(&d.hash(msg));
        m_prime.extend_from_slice(salt);
        let h_prime = d.hash(&m_prime);
        if h_prime.as_slice() != h {
            return Err(bad(
                "pss",
                format!("the hash of the message and salt is not the one the block carries, asked as {}", d.name()),
            ));
        }
        Ok(())
    }
}

/// MGF1 (RFC 8017 appendix B.2.1): the hash of the seed and a counter, repeated
/// and cut to length.
fn mgf1(d: Digest, seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + d.len());
    let mut counter: u32 = 0;
    while out.len() < len {
        let mut input = Vec::with_capacity(seed.len() + 4);
        input.extend_from_slice(seed);
        input.extend_from_slice(&counter.to_be_bytes());
        out.extend_from_slice(&d.hash(&input));
        counter = counter.wrapping_add(1);
    }
    out.truncate(len);
    out
}
