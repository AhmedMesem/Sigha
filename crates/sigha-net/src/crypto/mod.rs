//! The secure layer's primitives, written here rather than pulled in.
//!
//! Everything in this module is built on the SHA-256 that already lives in
//! `sigha-base`: nothing is imported, and no primitive arrives without a
//! published vector that says what its answer must be. The order they land in
//! is the order they depend on each other: HMAC over the hash, HKDF over HMAC,
//! then ChaCha20 and Poly1305 and the AEAD they make together, then the curve,
//! then the DER reader and the signatures a certificate is checked with, which
//! are the modular arithmetic and the two RSA schemes, then the curve P-256 and
//! the signature it makes over the same modular arithmetic, then the certificate
//! reader, then the root set it is walked against, and then the handshake that
//! uses them.
//!
//! Two rules hold across the module. A length or a key the construction cannot
//! take is refused by name, not truncated and not wrapped, because a KDF that
//! quietly repeats key material is worse than one that stops. And a comparison
//! of a tag is constant time: an early return on the first differing byte tells
//! an attacker how much of a forged tag was right.

pub mod aead;
pub mod aes;
pub mod bignum;
pub mod chacha;
pub mod curve25519;
pub mod der;
pub mod der_write;
pub mod ecdsa;
pub mod digest;
pub mod gcm;
pub mod hkdf;
pub mod hmac;
pub mod poly1305;
pub mod pem;
pub mod random;
pub mod roots;
pub mod rsa;
pub mod tls;
pub mod x509;
