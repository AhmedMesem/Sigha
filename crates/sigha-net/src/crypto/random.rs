//! Bytes from the system's random source, for the two places a handshake needs
//! them: the client's ephemeral key and the values that keep a handshake from
//! being replayable.
//!
//! There is no generator written here on purpose. A handshake's secrecy rests on
//! these bytes being unpredictable, and an unpredictable byte is the one thing a
//! program cannot compute: a construction invented in this file and seeded from a
//! clock or a counter is a construction an attacker reads in the same file. So the
//! source is the operating system's - `/dev/urandom` on unix, `BCryptGenRandom`
//! with the system-preferred RNG on Windows, which is the same generator behind
//! both - and when it cannot be read the handshake stops instead of continuing
//! with something weaker. Refusing is the only failure here that is safe, which is
//! why there is no fallback.

use crate::Error;

/// `n` bytes from the system's random source.
///
/// The read is one call and the whole length: a source that returns short is
/// refused rather than topped up from a second read, because a caller who asked
/// for 32 bytes and got 20 has a key that is not 32 bytes long, whatever the
/// buffer says.
pub fn bytes(n: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; n];
    fill(&mut out)
        .map_err(|detail| Error::Crypto { what: "the system's random source".into(), detail })?;
    Ok(out)
}

/// A 32-byte value, for a key or a nonce.
pub fn thirty_two() -> Result<[u8; 32], Error> {
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes(32)?);
    Ok(out)
}

/// Two bytes, for a value that has to be unpredictable and nothing more, such as
/// a DNS query id. It is a separate entry point so that the caller which cannot
/// return an error does not have to invent one, and so that the length it wants
/// is visible where it is asked for.
pub fn two() -> Result<[u8; 2], Error> {
    let mut out = [0u8; 2];
    out.copy_from_slice(&bytes(2)?);
    Ok(out)
}

/// Fills `out` from the operating system's random source.
///
/// One arm per platform family and no generator of its own in either, so a
/// platform this tree does not know is refused by name rather than given bytes
/// from somewhere else.
#[cfg(unix)]
fn fill(out: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("cannot open /dev/urandom: {}", e))?;
    f.read_exact(out)
        .map_err(|e| format!("/dev/urandom gave fewer than {} bytes: {}", out.len(), e))
}

#[cfg(windows)]
fn fill(out: &mut [u8]) -> Result<(), String> {
    bcrypt::fill(out)
}

#[cfg(not(any(unix, windows)))]
fn fill(_out: &mut [u8]) -> Result<(), String> {
    Err("this build has no system random source for its platform, so no key was made".into())
}

/// The Windows arm: `BCryptGenRandom` with the system-preferred RNG.
///
/// This is the one place in this crate that steps outside Rust, and the reason the
/// crate denies unsafe code rather than forbidding it: the exception is granted to
/// this module by name and to nothing else. The alternative was a generator written
/// here, which the module above explains is not an alternative.
#[cfg(windows)]
#[allow(unsafe_code)]
mod bcrypt {
    /// The flag that makes the algorithm handle a null: "use the system-preferred
    /// random number generator". It is the documented way to ask for the OS CSPRNG
    /// without opening a provider of our own.
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            length: u32,
            flags: u32,
        ) -> i32;
    }

    pub fn fill(out: &mut [u8]) -> Result<(), String> {
        if out.is_empty() {
            return Ok(());
        }
        let length = u32::try_from(out.len()).map_err(|_| {
            format!("{} bytes is more than one BCryptGenRandom call takes", out.len())
        })?;
        // SAFETY: `out` is a live, uniquely borrowed slice of exactly `length` bytes and
        // the call writes nothing outside it. A null algorithm handle is what
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG asks for, and no other pointer is passed.
        let status = unsafe {
            BCryptGenRandom(
                core::ptr::null_mut(),
                out.as_mut_ptr(),
                length,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        // A failed BCryptGenRandom returns an NTSTATUS with the severity bit set, so it
        // reads as negative in the i32 it is declared as.
        if status < 0 {
            return Err(format!("BCryptGenRandom refused with NTSTATUS 0x{:08x}", status as u32));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    // No exemption here either: `unwrap`, `expect`, `panic` and indexing are
    // denied for the crate, and a test that reads the operating system's source
    // is exactly where a failure has to be visible rather than exempt.
    use super::*;

    /// The bytes a read returned. `unwrap` and `expect` are two of the four lints
    /// this crate denies, so a failed read comes back as an empty vector after an
    /// assertion that carries the reason, and the length assertion that follows
    /// says what was asked for.
    fn got<T: Default + std::fmt::Debug, E: std::fmt::Debug>(r: Result<T, E>) -> T {
        assert!(r.is_ok(), "the system's source gave nothing: {r:?}");
        r.unwrap_or_default()
    }

    // These run on every platform the suite runs on, which is the point: the arm that
    // reads the operating system's source is the arm under test, and on Windows that is
    // the BCryptGenRandom one. A test gated to unix would have passed for years while
    // the Windows handshake could not make a key at all.

    #[test]
    fn the_source_gives_back_the_length_that_was_asked_for() {
        assert_eq!(got(bytes(32)).len(), 32, "32 bytes were asked for");
        assert_eq!(got(bytes(1)).len(), 1, "1 byte was asked for");
        assert_eq!(got(bytes(0)).len(), 0, "0 bytes is a legal ask and stays empty");
        assert_eq!(got(bytes(4096)).len(), 4096, "a longer ask is one call too");
        assert_eq!(got(thirty_two()).len(), 32, "thirty_two is 32 bytes");
        assert_eq!(got(two()).len(), 2, "two is 2 bytes");
    }

    #[test]
    fn two_reads_do_not_give_the_same_bytes() {
        let a = got(bytes(32));
        let b = got(bytes(32));
        assert_ne!(a, b, "two reads of the system's source returned the same 32 bytes");
        let c = got(thirty_two());
        let d = got(thirty_two());
        assert_ne!(c, d, "two keys came out the same, which a real source does once in 2^256");
    }

    #[test]
    fn the_bytes_are_not_all_zero() {
        // A source that opens and then answers zeros is the failure that looks like
        // success: every length assertion above would still pass.
        let b = got(bytes(64));
        assert!(
            b.iter().any(|byte| *byte != 0),
            "64 bytes from the system's source were all zero"
        );
    }
}
