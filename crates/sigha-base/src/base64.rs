//! Base64, the standard alphabet with padding, decoded strictly.
//!
//! This lives in `base` because base64 is an encoding and not a concern of any one
//! reader: PEM keys and certificates, a data URI in a glTF file, and a test vector
//! out of RFC 4648 all arrive in it. There is one decoder in the tree and this is
//! it.
//!
//! Strict is the point. A lenient decoder accepts input that a reader will then
//! treat as bytes, and the failure shows up somewhere else entirely: a line of
//! prose inside a body, padding in the middle, or a length that leaves six bits
//! over all produce output that nobody encoded. So a character outside the alphabet
//! is refused rather than skipped, padding is accepted only at the end and at most
//! twice, and a body whose bits do not fill a whole number of bytes is refused
//! rather than rounded down. Whitespace is skipped, because PEM wraps at 64 columns
//! and a file that came through a mail client has more of it than that.
//!
//! The encoder is here too, for the checks: a decoder tested only against published
//! strings cannot tell a wrong alphabet from a wrong bit order when the encoder
//! that produced the strings is the thing under test.

/// Why a body was refused. Each variant is a shape a lenient decoder would accept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A byte that is not in the alphabet and is not whitespace or padding.
    Alphabet(u8),
    /// A base64 character after the padding started.
    AfterPadding(u8),
    /// More than two padding characters.
    Padding(usize),
    /// Bits left over that do not fill a byte, so the body is not a whole number of
    /// quanta.
    Leftover(u32),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Alphabet(c) => write!(f, "0x{:02x} is not a base64 character", c),
            Error::AfterPadding(c) => write!(f, "0x{:02x} after the padding", c),
            Error::Padding(n) => write!(f, "{} padding characters, and two is the most a quantum takes", n),
            Error::Leftover(bits) => write!(f, "{} bits left over, which is not a whole number of bytes", bits),
        }
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The six bits a base64 character stands for, or None for anything else.
fn value(c: u8) -> Option<u32> {
    let v = match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    };
    Some(u32::from(v))
}

/// Bytes to base64, with padding.
pub fn encode(d: &[u8]) -> String {
    let mut out = String::with_capacity(d.len().div_ceil(3) * 4);
    for chunk in d.chunks(3) {
        let mut acc: u32 = 0;
        for (i, b) in chunk.iter().enumerate() {
            acc |= u32::from(*b) << (16 - 8 * i);
        }
        for i in 0..4 {
            if i <= chunk.len() {
                let v = (acc >> (18 - 6 * i)) & 0x3f;
                out.push(ALPHABET.get(v as usize).copied().unwrap_or(b'A') as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Base64 to bytes, refusing everything a strict reader refuses.
pub fn decode(s: &str) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0;
    let mut padding = 0;
    for c in s.bytes() {
        match c {
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            b'=' => {
                padding += 1;
                continue;
            }
            _ => {}
        }
        if padding > 0 {
            return Err(Error::AfterPadding(c));
        }
        let v = match value(c) {
            Some(v) => v,
            None => return Err(Error::Alphabet(c)),
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    if padding > 2 {
        return Err(Error::Padding(padding));
    }
    if bits >= 6 {
        return Err(Error::Leftover(bits));
    }
    Ok(out)
}
