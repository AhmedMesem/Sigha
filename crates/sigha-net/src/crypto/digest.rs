//! The hashes a signature can name, and the encoding that names one.
//!
//! RFC 8017 section 9.2: a PKCS#1 v1.5 signature carries a DigestInfo, a DER
//! SEQUENCE holding an algorithm identifier and the hash. The verifier does not
//! read a hash out of it and compare hashes. It compares the whole DigestInfo
//! against the canonical encoding of the algorithm the caller asked for, which is
//! what binds a signature to a digest algorithm: a good signature made with
//! SHA-384 does not verify when SHA-256 is asked for, and no implementation that
//! compares only the hash bytes can tell the difference.
//!
//! The identifiers below are the DER of `SEQUENCE { OID, NULL }` for the three
//! SHA-2 hashes the tree already computes. They are written as bytes rather than
//! built by an encoder because they are constants of the standard, and the check
//! rebuilds them from scratch to prove the constants are the ones the standard
//! says.

use sigha_base::hash::sha2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    Sha256,
    Sha384,
    Sha512,
}

/// The DER of `SEQUENCE { OBJECT IDENTIFIER, NULL }` for each hash, followed by
/// the OCTET STRING header the hash itself goes in: the whole DigestInfo prefix.
const ID_SHA256: [u8; 19] = [
    0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20,
];
const ID_SHA384: [u8; 19] = [
    0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02, 0x05, 0x00, 0x04, 0x30,
];
const ID_SHA512: [u8; 19] = [
    0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03, 0x05, 0x00, 0x04, 0x40,
];

const OID_SHA256: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 2, 1];
const OID_SHA384: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 2, 2];
const OID_SHA512: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 2, 3];

impl Digest {
    pub fn name(self) -> &'static str {
        match self {
            Digest::Sha256 => "SHA-256",
            Digest::Sha384 => "SHA-384",
            Digest::Sha512 => "SHA-512",
        }
    }

    /// The hash length in bytes, hLen in RFC 8017.
    // A digest's length is a constant of the algorithm it names and is never
    // zero, so there is no empty digest for an is_empty() to report.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(self) -> usize {
        match self {
            Digest::Sha256 => 32,
            Digest::Sha384 => 48,
            Digest::Sha512 => 64,
        }
    }

    pub fn hash(self, msg: &[u8]) -> Vec<u8> {
        match self {
            Digest::Sha256 => sha2::sha256(msg).to_vec(),
            Digest::Sha384 => sha2::sha384(msg).to_vec(),
            Digest::Sha512 => sha2::sha512(msg).to_vec(),
        }
    }

    /// The object identifier, for matching an AlgorithmIdentifier that arrived
    /// in DER rather than in this enum.
    pub fn oid(self) -> &'static [u64] {
        match self {
            Digest::Sha256 => &OID_SHA256,
            Digest::Sha384 => &OID_SHA384,
            Digest::Sha512 => &OID_SHA512,
        }
    }

    /// The DER of the algorithm identifier: `SEQUENCE { OID, NULL }`.
    pub fn identifier(self) -> &'static [u8] {
        match self {
            Digest::Sha256 => ID_SHA256.get(..17).unwrap_or_default(),
            Digest::Sha384 => ID_SHA384.get(..17).unwrap_or_default(),
            Digest::Sha512 => ID_SHA512.get(..17).unwrap_or_default(),
        }
    }

    /// The DigestInfo for a message: the identifier and the OCTET STRING header,
    /// then the hash. RFC 8017 section 9.2 says this is what goes into the block.
    pub fn digest_info(self, msg: &[u8]) -> Vec<u8> {
        let mut out = match self {
            Digest::Sha256 => ID_SHA256.to_vec(),
            Digest::Sha384 => ID_SHA384.to_vec(),
            Digest::Sha512 => ID_SHA512.to_vec(),
        };
        out.extend_from_slice(&self.hash(msg));
        out
    }

    pub fn from_oid(oid: &[u64]) -> Option<Digest> {
        [Digest::Sha256, Digest::Sha384, Digest::Sha512]
            .into_iter()
            .find(|d| d.oid() == oid)
    }

    pub fn all() -> [Digest; 3] {
        [Digest::Sha256, Digest::Sha384, Digest::Sha512]
    }
}
