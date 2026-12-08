//! Bytes from the system's random source, for the two places a handshake needs
//! them: the client's ephemeral key and the values that keep a handshake from
//! being replayable.
//!
//! There is no generator written here on purpose. A handshake's secrecy rests on
//! these bytes being unpredictable, and an unpredictable byte is the one thing a
//! program cannot compute: a construction invented in this file and seeded from a
//! clock or a counter is a construction an attacker reads in the same file. So the
//! source is the operating system's, and when it cannot be read the handshake stops
//! instead of continuing with something weaker. Refusing is the only failure here
//! that is safe, which is why there is no fallback.

use crate::Error;

/// `n` bytes from the system's random source.
///
/// The read is one call and the whole length: a source that returns short is
/// refused rather than topped up from a second read, because a caller who asked
/// for 32 bytes and got 20 has a key that is not 32 bytes long, whatever the
/// buffer says.
pub fn bytes(n: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; n];
    let refused = |detail: String| Error::Crypto { what: "the system's random source".into(), detail };
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| refused(format!("cannot open /dev/urandom: {}", e)))?;
    std::io::Read::read_exact(&mut f, &mut out)
        .map_err(|e| refused(format!("/dev/urandom gave fewer than {} bytes: {}", n, e)))?;
    Ok(out)
}

/// A 32-byte value, for a key or a nonce.
pub fn thirty_two() -> Result<[u8; 32], Error> {
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes(32)?);
    Ok(out)
}
