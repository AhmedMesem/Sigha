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
