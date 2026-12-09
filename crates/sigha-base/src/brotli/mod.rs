//! The Brotli stream format, written from RFC 7932.
//!
//! This is the frame around the data, not the data yet. It reads the window
//! size, walks the meta-blocks, and copies the ones the encoder left
//! uncompressed. A compressed meta-block is refused by name, so a caller
//! cannot mistake a decoder that stops early for one that finished: the refusal
//! is a different answer from a short output, and only one of them is a bug in
//! the caller.
//!
//! What the rest of the decoder will add, in order: the prefix codes and block
//! switching, the context maps, the command loop with its distance ring, and
//! the static dictionary with its transforms.

// One exception for the whole module, stated here instead of in each file:
// this is a decoder written from RFC 7932, and its readers index tables whose
// size the format itself fixes and whose bounds the stream check has already
// established. Every other module in this crate keeps the deny.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bits;
mod meta;
mod prefix;

use bits::Bits;

/// What a Brotli stream can fail at. The names are the answer; the sentences
/// exist for a log, not for a caller to match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrotliError {
    /// The stream ends in the middle of a field.
    Truncated,
    /// The window-size header names a size RFC 7932 does not define.
    WindowBits,
    /// A metadata meta-block set the bit the format reserves and requires zero.
    Reserved,
    /// A static dictionary reference, which this decoder does not read yet.
    Dictionary,
    /// The meta-block would produce more bytes than the caller allowed.
    TooLarge,
    /// A prefix code that the format cannot have written: an incomplete set of
    /// lengths, a symbol outside the alphabet, or a repeat past its end.
    BadCode,
}

impl std::fmt::Display for BrotliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            BrotliError::Truncated => "brotli: the stream ends inside a field",
            BrotliError::WindowBits => "brotli: the window size is not one the format defines",
            BrotliError::Reserved => "brotli: a metadata meta-block set the reserved bit",
            BrotliError::Dictionary => "brotli: a static dictionary reference, which this decoder does not read",
            BrotliError::TooLarge => "brotli: the stream would produce more bytes than the caller allowed",
            BrotliError::BadCode => "brotli: a prefix code the format cannot have written",
        };
        f.write_str(s)
    }
}

impl std::error::Error for BrotliError {}

/// The window size of a stream, in bits, from the header of RFC 7932 section 9.1.
///
/// The encoding is not a plain number: the first bit chooses between a fixed
/// size and a two-step table, and one of the table's entries is reserved and
/// must be refused rather than read as a size.
pub fn window_bits(d: &[u8]) -> Result<u8, BrotliError> {
    let mut b = Bits::new(d);
    read_window_bits(&mut b)
}

fn read_window_bits(b: &mut Bits<'_>) -> Result<u8, BrotliError> {
    if b.read(1)? == 0 {
        return Ok(16);
    }
    let n = b.read(3)? as u8;
    if n != 0 {
        return Ok(17 + n);
    }
    match b.read(3)? as u8 {
        0 => Ok(17),
        1 => Err(BrotliError::WindowBits),
        m => Ok(8 + m),
    }
}

/// Decode a whole Brotli stream, refusing to produce more than `limit` bytes.
///
/// `limit` is not a convenience: a meta-block declares its length up front, so
/// a stream that declares more than the caller expects is a stream that is not
/// the one the caller meant to read, and refusing it before allocating is the
/// difference between an error and a memory bill.
pub fn decode(d: &[u8], limit: usize) -> Result<Vec<u8>, BrotliError> {
    let mut b = Bits::new(d);
    let wbits = read_window_bits(&mut b)?;
    let window = 1u32 << wbits;
    // The four last distances are a property of the stream, not of a meta-block,
    // so they survive across meta-block boundaries.
    let mut ring = [4u32, 11, 15, 16];
    let mut out = Vec::new();
    loop {
        let is_last = b.read(1)? == 1;
        if is_last && b.read(1)? == 1 {
            // ISLASTEMPTY: the stream ends here, with nothing after it.
            break;
        }
        let nibbles = b.read(2)? as usize;
        if nibbles == 3 {
            // A metadata meta-block: MNIBBLES has its own meaning here.
            // A metadata meta-block carries no image data. Its reserved bit is
            // the one field in the format that a decoder must check and refuse.
            if b.read(1)? != 0 {
                return Err(BrotliError::Reserved);
            }
            let skip_bytes = b.read(2)? as usize;
            let skip = if skip_bytes == 0 { 0 } else { b.read(skip_bytes as u32 * 8)? as usize + 1 };
            b.bytes(skip)?;
            if is_last {
                break;
            }
            continue;
        }
        // MNIBBLES counts nibbles above four, so the length field is four to
        // six nibbles wide, and reading it at the wrong width shifts every
        // later bit in the stream.
        let nibble_count = nibbles as u32 + 4;
        let len = b.read(nibble_count * 4)? as usize + 1;
        if nibble_count > 4 && len >> (nibble_count as usize * 4 - 4) == 0 {
            // The top nibble of a long length is never zero: a stream that
            // writes it that way could have used a shorter field.
            return Err(BrotliError::BadCode);
        }
        // The last meta-block of a stream has no ISUNCOMPRESSED bit and is
        // always a compressed one; an empty last meta-block was handled above.
        let uncompressed = if is_last { 0 } else { b.read(1)? };
        if uncompressed == 0 {
            if out.len() + len > limit {
                return Err(BrotliError::TooLarge);
            }
            meta::compressed(&mut b, &mut out, len, window, limit, &mut ring)?;
            if is_last {
                break;
            }
            continue;
        }
        if out.len() + len > limit {
            return Err(BrotliError::TooLarge);
        }
        out.extend_from_slice(b.bytes(len)?);
        if is_last {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream a real encoder produced for incompressible data: 68 bytes,
    /// carrying 64 bytes as one uncompressed meta-block and ending with an
    /// empty last meta-block.
    const STREAM: [u8; 68] = [
        0x8B, 0x1F, 0x80, 0xDF, 0xB2, 0x90, 0xBE, 0xE6, 0x0B, 0x9A, 0x62, 0x38, 0x6F, 0x43, 0x8F, 0x4A,
        0xA1, 0x62, 0x45, 0x7F, 0x89, 0x87, 0xBE, 0xD5, 0xE2, 0x8C, 0x5C, 0x87, 0xD0, 0x5E, 0x27, 0xCD,
        0xE8, 0xAD, 0x82, 0xDA, 0xDE, 0xCD, 0x7A, 0x3D, 0xFC, 0xD5, 0x9B, 0x3D, 0x13, 0x37, 0x28, 0x4E,
        0xF1, 0x5B, 0xA1, 0x05, 0x31, 0x9E, 0xFB, 0xB5, 0x9A, 0xDE, 0x2E, 0xD0, 0x18, 0xF3, 0x3C, 0xD0,
        0xAD, 0xC1, 0x5B, 0x03,
    ];

    /// What that stream says.
    const PLAIN: [u8; 64] = [
        0xDF, 0xB2, 0x90, 0xBE, 0xE6, 0x0B, 0x9A, 0x62, 0x38, 0x6F, 0x43, 0x8F, 0x4A, 0xA1, 0x62, 0x45,
        0x7F, 0x89, 0x87, 0xBE, 0xD5, 0xE2, 0x8C, 0x5C, 0x87, 0xD0, 0x5E, 0x27, 0xCD, 0xE8, 0xAD, 0x82,
        0xDA, 0xDE, 0xCD, 0x7A, 0x3D, 0xFC, 0xD5, 0x9B, 0x3D, 0x13, 0x37, 0x28, 0x4E, 0xF1, 0x5B, 0xA1,
        0x05, 0x31, 0x9E, 0xFB, 0xB5, 0x9A, 0xDE, 0x2E, 0xD0, 0x18, 0xF3, 0x3C, 0xD0, 0xAD, 0xC1, 0x5B,
    ];

    /// A stream for English text that compressed well: 18 bytes, one
    /// compressed meta-block whose copies point into the static dictionary.
    /// It exists to prove the refusal by name, not the decode.
    const PACKED: [u8; 18] = [
        0x1B, 0xAF, 0x04, 0x00, 0x24, 0x40, 0x72, 0x90, 0x64, 0x1C, 0xCB, 0xEA, 0xF0, 0x3C, 0x9D, 0xC8,
        0x52, 0x18,
    ];

    #[test]
    fn reads_the_window_size_from_a_real_stream() {
        assert_eq!(window_bits(&STREAM), Ok(22));
    }

    #[test]
    fn decodes_an_uncompressed_meta_block() {
        assert_eq!(decode(&STREAM, 1 << 20), Ok(PLAIN.to_vec()));
    }

    #[test]
    fn refuses_a_stream_that_ends_inside_a_meta_block() {
        let short = &STREAM[..STREAM.len() - 1];
        assert_eq!(decode(short, 1 << 20), Err(BrotliError::Truncated));
    }

    #[test]
    fn refuses_a_static_dictionary_reference() {
        assert_eq!(decode(&PACKED, 1 << 20), Err(BrotliError::Dictionary));
    }

    #[test]
    fn refuses_a_metadata_block_with_the_reserved_bit_set() {
        // One byte: a window size of 21 bits, then a metadata meta-block whose
        // reserved bit is 1. Bits go in low first, so this is
        // 1 | 0 0 1 | 0 | 1 1 | 1.
        assert_eq!(decode(&[0xE9], 1 << 20), Err(BrotliError::Reserved));
    }

    // Three streams a real encoder produced from data no dictionary entry can
    // help with: byte values, not words. Each is decoded and compared byte for
    // byte with the bytes it was made from. Only the streams are fixtures; the
    // expected bytes are rebuilt here by the same rule that made them, so the
    // comparison is against the input, not against this decoder's own idea of
    // the input.
    const C4_STREAM: [u8; 15] = [
        0x1B, 0x0D, 0x00, 0x00, 0x04, 0x6E, 0x2C, 0x7C, 0x71, 0xA2, 0x4A, 0x10, 0xB0, 0x3B, 0x06,
    ];

    const C2_STREAM: [u8; 164] = [
        0x1B, 0xEF, 0x00, 0x00, 0xE4, 0xB1, 0x31, 0xED, 0xBB, 0xB1, 0x33, 0x94, 0x0B, 0xC0, 0x05, 0x00,
        0x48, 0x29, 0x85, 0xB5, 0xD6, 0xC4, 0x18, 0x43, 0xAD, 0xB5, 0xCC, 0x39, 0xC7, 0xBD, 0xF7, 0x22,
        0x84, 0x20, 0x63, 0x8C, 0x28, 0xA5, 0x84, 0x73, 0xCE, 0xA4, 0x94, 0x42, 0x6B, 0xAD, 0xAC, 0xB5,
        0xC6, 0x7B, 0xEF, 0x62, 0x8C, 0x21, 0xE7, 0x9C, 0x68, 0xAD, 0x85, 0xF7, 0xDE, 0xE4, 0x9C, 0x43,
        0xEF, 0xBD, 0xEC, 0xBD, 0xC7, 0xFF, 0xFF, 0x02, 0x00, 0xA4, 0x52, 0x0A, 0x69, 0xAD, 0xB1, 0x31,
        0x86, 0x58, 0x6B, 0xA9, 0x73, 0x8E, 0x79, 0xEF, 0x79, 0x08, 0x41, 0xC4, 0x18, 0x65, 0x4A, 0x09,
        0xE5, 0x9C, 0x71, 0x29, 0x85, 0xD4, 0x5A, 0x69, 0x6B, 0x8D, 0xF5, 0xDE, 0xF9, 0x18, 0x43, 0xCC,
        0x39, 0xE5, 0x5A, 0x0B, 0xED, 0xBD, 0xF1, 0x39, 0x87, 0xDC, 0x7B, 0xE9, 0x7B, 0x8F, 0xFD, 0xFF,
        0x39, 0x00, 0x08, 0xA5, 0x94, 0xD4, 0x5A, 0x23, 0x63, 0x0C, 0xB6, 0xD6, 0x12, 0xE7, 0x1C, 0xF5,
        0xDE, 0xB3, 0x10, 0x02, 0x8F, 0x31, 0x8A, 0x94, 0x92, 0xCC, 0x39, 0xA3, 0x52, 0x0A, 0xAE, 0xB5,
        0x92, 0xD6, 0x1A, 0x05,
    ];

    const C3_STREAM: [u8; 294] = [
        0x1B, 0x57, 0x02, 0x00, 0x8C, 0xD4, 0x48, 0x4D, 0x73, 0xBB, 0x81, 0x71, 0xBA, 0xB6, 0x46, 0xFB,
        0x22, 0x03, 0xE5, 0x81, 0x79, 0x4E, 0x0C, 0xB5, 0x22, 0x37, 0x98, 0x37, 0x90, 0x21, 0x27, 0xE2,
        0x19, 0xB7, 0x04, 0xE8, 0x84, 0x31, 0x0E, 0x58, 0xCE, 0x73, 0xF8, 0x29, 0x00, 0x08, 0x42, 0x12,
        0xE8, 0x3C, 0xA9, 0xC6, 0xEC, 0x0A, 0x26, 0xA4, 0xE7, 0x95, 0xD6, 0x34, 0x77, 0x0D, 0x8E, 0xCE,
        0x2C, 0x6F, 0x1D, 0x5E, 0xDC, 0xBF, 0xFD, 0xAA, 0x4E, 0x5C, 0x8D, 0xBB, 0xEB, 0x07, 0xA6, 0xA0,
        0x18, 0x32, 0x4B, 0xA8, 0xD0, 0xDB, 0xBC, 0x91, 0xE4, 0xEC, 0xA2, 0xCA, 0x86, 0xF6, 0xBE, 0xA1,
        0xC9, 0x85, 0xF5, 0xBD, 0xD3, 0x9B, 0xE7, 0x2F, 0xC9, 0x0C, 0xF2, 0x6E, 0x3D, 0x3D, 0xCB, 0xB4,
        0xEF, 0x7F, 0x9A, 0x9B, 0xD4, 0xD3, 0xFE, 0xF6, 0x45, 0x68, 0x18, 0x96, 0xC2, 0x16, 0x29, 0x0D,
        0x76, 0x5F, 0x34, 0x85, 0x96, 0xC8, 0xE0, 0xCB, 0xB4, 0x16, 0x77, 0x28, 0x31, 0x23, 0xBF, 0xAC,
        0xB6, 0xA5, 0x9B, 0x1B, 0x9B, 0x5D, 0xD9, 0x3E, 0xBA, 0x7C, 0xA0, 0xED, 0xE8, 0x1F, 0x9E, 0x5A,
        0xDC, 0xD8, 0x3F, 0xBB, 0x7D, 0xF9, 0x96, 0xAD, 0xB0, 0xE8, 0x37, 0xE7, 0x17, 0x48, 0x80, 0x51,
        0xB4, 0x69, 0x33, 0x1F, 0xEE, 0x3F, 0x94, 0x81, 0xE3, 0xA8, 0x1C, 0xB1, 0xCA, 0xE8, 0xF0, 0xC7,
        0x52, 0x73, 0x8A, 0xAB, 0x1A, 0x69, 0x75, 0x56, 0x4F, 0x38, 0x29, 0xB3, 0xA0, 0xBC, 0xAE, 0xB5,
        0x87, 0x1F, 0x9F, 0x5B, 0xDD, 0x39, 0xBE, 0x7A, 0xFC, 0xF8, 0xD7, 0x3D, 0xDA, 0xA5, 0xCD, 0x83,
        0xF3, 0xBB, 0xD7, 0x1F, 0xC5, 0x8E, 0xCA, 0x61, 0x7B, 0x79, 0x43, 0x24, 0x04, 0x4D, 0x62, 0x0A,
        0xE4, 0xB4, 0x8F, 0x3F, 0xC6, 0x22, 0xF0, 0x34, 0xAE, 0x44, 0x6D, 0x72, 0x06, 0xE2, 0x69, 0xB9,
        0x25, 0xD5, 0x4D, 0x9D, 0x03, 0x23, 0xD3, 0xB4, 0xC9, 0x59, 0x85, 0x15, 0xF5, 0x6D, 0xBD, 0xC2,
        0xC4, 0xFC, 0xDA, 0xEE, 0xC9, 0xF5, 0xD3, 0xA7, 0x68, 0xF8, 0x59, 0xBB, 0x1C, 0x55, 0xEB, 0x96,
        0x59, 0xDE, 0x24, 0x59, 0x85, 0x15,
    ];

    fn c4_plain() -> Vec<u8> {
        vec![1, 2, 3, 1, 2, 3, 1, 2, 3, 4, 5, 1, 2, 3]
    }

    fn c2_plain() -> Vec<u8> {
        let mut v = Vec::new();
        for i in 0..60u32 {
            let b = 65 + (i % 23) as u8;
            v.extend_from_slice(&[b, b, b, (i & 7) as u8]);
        }
        v
    }

    fn c3_plain() -> Vec<u8> {
        (0..600u32).map(|i| (i * 7 + i / 50) as u8).collect()
    }

    #[test]
    fn decodes_a_short_stream_with_simple_codes_only() {
        assert_eq!(decode(&C4_STREAM, 1 << 20), Ok(c4_plain()));
    }

    #[test]
    fn decodes_a_stream_whose_literal_code_is_complex() {
        assert_eq!(decode(&C2_STREAM, 1 << 20), Ok(c2_plain()));
    }

    #[test]
    fn decodes_a_stream_with_two_block_types_and_a_context_map() {
        assert_eq!(decode(&C3_STREAM, 1 << 20), Ok(c3_plain()));
    }

    #[test]
    fn refuses_a_compressed_meta_block_longer_than_the_caller_allowed() {
        assert_eq!(decode(&C3_STREAM, 300), Err(BrotliError::TooLarge));
    }

    #[test]
    fn refuses_to_produce_more_than_the_caller_allowed() {
        assert_eq!(decode(&STREAM, 32), Err(BrotliError::TooLarge));
    }
}
