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
    /// Padding where no pad can go. A quantum that ended on a byte boundary owes
    /// none, and one with a single character in it cannot be padded into anything;
    /// the number is the bits left in the quantum when the pad arrived.
    PaddingPosition(u32),
    /// Padding that does not match what the body owes: more pads than the leftover
    /// bits need, or fewer.
    Padding { given: usize, owed: usize },
    /// Bits left over that do not fill a byte, so the body is not a whole number of
    /// quanta.
    Leftover(u32),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Alphabet(c) => write!(f, "0x{:02x} is not a base64 character", c),
            Error::AfterPadding(c) => write!(f, "0x{:02x} after the padding", c),
            Error::PaddingPosition(bits) => write!(
                f,
                "padding where a pad cannot go: {} bits were left in the quantum, and a pad follows only two or four",
                bits
            ),
            Error::Padding { given, owed } => {
                write!(f, "{} padding characters, and the body owed {}", given, owed)
            }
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
    // The bits left in the quantum when the first pad arrived, which is the whole
    // story of how much padding this body owes: four bits owe two pads, two bits owe
    // one, and anything else is a pad in a place where no pad can go. None until a
    // pad shows up.
    let mut owed: Option<u32> = None;
    for c in s.bytes() {
        match c {
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            b'=' => {
                if owed.is_none() {
                    // A complete quantum owes nothing, so a pad after it is padding a
                    // body that is already whole; and one character in a quantum is
                    // six bits, which no number of pads turns into bytes.
                    if bits != 2 && bits != 4 {
                        return Err(Error::PaddingPosition(bits));
                    }
                    owed = Some(bits);
                }
                padding += 1;
                // The count is checked as it grows, so that a body with too many pads
                // is refused where the extra one is and not after the whole input.
                if padding as u32 > owed.unwrap_or(0) / 2 {
                    return Err(Error::Padding { given: padding, owed: owed.unwrap_or(0) as usize / 2 });
                }
                continue;
            }
            _ => {}
        }
        if owed.is_some() {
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
    // Too few pads: a body that owed two and got one leaves four bits that do not
    // fill a byte, and the leftover check below would refuse it as if the input had
    // simply stopped. It is padding that was cut short, and it says so.
    if let Some(owed) = owed {
        let owed = (owed / 2) as usize;
        if padding != owed {
            return Err(Error::Padding { given: padding, owed });
        }
    }
    if bits >= 6 {
        return Err(Error::Leftover(bits));
    }
    Ok(out)
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    /// Padding is a promise about the bits that were left, and the decoder now holds
    /// the input to it. Every line is a body a lenient decoder takes: the refusals
    /// name the variant, because a decoder that refuses for the wrong reason is a
    /// decoder that will one day accept for the wrong reason.
    #[test]
    fn padding_must_match_the_bits_the_quantum_was_left_with() {
        let cases: &[(&str, Result<&[u8], Error>)] = &[
            // A pad after a whole quantum, or with nothing at all to pad.
            ("TWFu=", Err(Error::PaddingPosition(0))),
            ("=", Err(Error::PaddingPosition(0))),
            ("====", Err(Error::PaddingPosition(0))),
            // One character in the quantum is six bits, and no pad makes it bytes.
            ("T=", Err(Error::PaddingPosition(6))),
            // More pads than the body owed.
            ("TQ===", Err(Error::Padding { given: 3, owed: 2 })),
            ("TWE==", Err(Error::Padding { given: 2, owed: 1 })),
            // Fewer pads than the body owed.
            ("TQ=", Err(Error::Padding { given: 1, owed: 2 })),
            ("TWE", Ok(b"Ma")),
            // The four that were right before, and stay right.
            ("TQ==", Ok(b"M")),
            ("TWE=", Ok(b"Ma")),
            ("TQ", Ok(b"M")),
            ("TWFu", Ok(b"Man")),
        ];
        for (input, want) in cases {
            let got = decode(input);
            match (want, &got) {
                (Ok(bytes), Ok(out)) => assert_eq!(out.as_slice(), *bytes, "decoding {:?}", input),
                (Err(want), Err(got)) => assert_eq!(got, want, "refusing {:?}", input),
                _ => panic!("{:?}: wanted {:?}, got {:?}", input, want, got),
            }
        }
    }

    /// Whitespace is skipped wherever it falls, which is deliberate: PEM wraps at 64
    /// columns and a key that came through a mail client carries more of it than
    /// that. The check is here so that tightening padding cannot quietly take the
    /// leniency with it.
    #[test]
    fn whitespace_between_characters_is_still_read() {
        assert_eq!(decode("TW Fu\r\n").ok().as_deref(), Some(&b"Man"[..]));
        assert_eq!(decode("TQ = =").ok().as_deref(), Some(&b"M"[..]));
    }

    #[test]
    fn what_the_encoder_writes_the_decoder_reads_back() {
        for len in 0..=8usize {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let encoded = encode(&bytes);
            assert_eq!(decode(&encoded).ok().as_deref(), Some(bytes.as_slice()), "len {}", len);
        }
    }
}
