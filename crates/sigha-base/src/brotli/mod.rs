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

#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bits;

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
    /// A compressed meta-block, which this decoder does not read yet.
    Compressed,
    /// The meta-block would produce more bytes than the caller allowed.
    TooLarge,
}

impl std::fmt::Display for BrotliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            BrotliError::Truncated => "brotli: the stream ends inside a field",
            BrotliError::WindowBits => "brotli: the window size is not one the format defines",
            BrotliError::Reserved => "brotli: a metadata meta-block set the reserved bit",
            BrotliError::Compressed => "brotli: a compressed meta-block, which this decoder does not read",
            BrotliError::TooLarge => "brotli: the stream would produce more bytes than the caller allowed",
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
    read_window_bits(&mut b)?;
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
        let len = b.read((nibbles as u32 + 4) * 4)? as usize + 1;
        // The last meta-block of a stream has no ISUNCOMPRESSED bit and is
        // always a compressed one; an empty last meta-block was handled above.
        let uncompressed = if is_last { 0 } else { b.read(1)? };
        if uncompressed == 0 {
            return Err(BrotliError::Compressed);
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

    /// A stream for text that compressed well: 18 bytes, one compressed
    /// meta-block. It exists to prove the refusal, not the decode.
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
    fn refuses_a_compressed_meta_block() {
        assert_eq!(decode(&PACKED, 1 << 20), Err(BrotliError::Compressed));
    }

    #[test]
    fn refuses_a_metadata_block_with_the_reserved_bit_set() {
        // One byte: a window size of 21 bits, then a metadata meta-block whose
        // reserved bit is 1. Bits go in low first, so this is
        // 1 | 0 0 1 | 0 | 1 1 | 1.
        assert_eq!(decode(&[0xE9], 1 << 20), Err(BrotliError::Reserved));
    }

    #[test]
    fn refuses_to_produce_more_than_the_caller_allowed() {
        assert_eq!(decode(&STREAM, 32), Err(BrotliError::TooLarge));
    }
}
