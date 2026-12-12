//! DEFLATE and zlib decompression, in the vocabulary the rest of the tree speaks.
//!
//! The decoder itself is `sigha_inflate`'s. That crate is where the frozen corpus
//! lives - streams this project did not produce, each pinned by the hash and the
//! length of what must come out - along with the refusal tests and the round trips
//! that drive it from both sides. Measured 2026-12-12 on 18235493, before this
//! file lost its own copy of the decoder: the fifteen good corpus streams decode
//! byte for byte through the crate, and the thirteen crafted ones are refused by
//! name, which is what this module's decoder had been doing without a corpus.
//!
//! What stays here is the shape the tree calls (`inflate_limited` with an
//! `Option<usize>` limit, `zlib_inflate`, `flate_decode`) and the error type the
//! rest of the tree names in its own refusals: `zip.rs` and `pdf.rs` match
//! `TooLarge` and `Truncated` by name, so those names are the contract, and the
//! crate's finer vocabulary is mapped onto them here rather than replacing them.
//! The mapping is the one place where information is lost on purpose: the crate
//! tells four different malformed blocks apart where this enum has one `BadBlock`.

use sigha_inflate::InflateError as Crate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InflateError {
    
    Truncated,
    
    BadCode,
    
    BadBlock,
    
    TooLarge,
    
    
    ZlibMethod,
    
    ZlibHeader,
    
    ZlibDict,
    
    ZlibWindow,
    
    
    ZlibChecksum,
}

impl std::fmt::Display for InflateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            InflateError::Truncated => "compressed data ends early",
            InflateError::BadCode => "invalid Huffman code",
            InflateError::BadBlock => "invalid block",
            InflateError::TooLarge => "decompressed data is too large",
            InflateError::ZlibMethod => "zlib header names a compression method that is not DEFLATE",
            InflateError::ZlibHeader => "zlib header checksum does not match its own bytes",
            InflateError::ZlibDict => "zlib stream needs a preset dictionary, and this decoder has none",
            InflateError::ZlibWindow => "zlib header names a window larger than DEFLATE defines",
            InflateError::ZlibChecksum => "zlib checksum does not match the data it decoded",
        };
        f.write_str(s)
    }
}

impl InflateError {
    pub fn message(self) -> &'static str {
        match self {
            InflateError::Truncated => "compressed data is cut short",
            InflateError::BadCode => "a Huffman code is not in its own table",
            InflateError::BadBlock => "a block header or length/distance pair is not legal",
            InflateError::TooLarge => "the output passes the limit",
            InflateError::ZlibMethod => "the zlib header names a method that is not DEFLATE",
            InflateError::ZlibHeader => "the zlib header checksum does not match its own bytes",
            InflateError::ZlibDict => "the zlib stream needs a preset dictionary",
            InflateError::ZlibWindow => "the zlib header names a window larger than DEFLATE defines",
            InflateError::ZlibChecksum => "the zlib checksum does not match the data it decoded",
        }
    }
}


/// The crate's refusal, in the names this tree's refusals use.
///
/// Lossy in one direction only, and by design: `BadBlock` is where every malformed
/// block lands, and the crate is the place to look when the question is which kind.
fn map(e: Crate) -> InflateError {
    use sigha_inflate::InflateError as C;
    match e {
        C::UnexpectedEnd => InflateError::Truncated,
        C::LimitExceeded { .. } => InflateError::TooLarge,
        C::BadHuffmanCode | C::BadCodeLength(_) | C::OverSubscribedCode | C::IncompleteCode => {
            InflateError::BadCode
        }
        C::TooManyCodeLengths
        | C::BadBlockType(_)
        | C::StoredLengthMismatch { .. }
        | C::RepeatWithNoPrevious
        | C::NoEndOfBlockCode
        | C::BadLengthCode(_)
        | C::BadDistanceCode(_)
        | C::DistanceTooFar { .. } => InflateError::BadBlock,
        C::NotDeflate(_) => InflateError::ZlibMethod,
        C::BadZlibCheck => InflateError::ZlibHeader,
        C::BadWindowSize(_) => InflateError::ZlibWindow,
        C::PresetDictionary => InflateError::ZlibDict,
        C::BadAdler { .. } => InflateError::ZlibChecksum,
    }
}

/// Raw DEFLATE, with the limit this module's callers pass.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    sigha_inflate::inflate(data, limit).map_err(map)
}

/// Raw DEFLATE, `None` for no ceiling.
pub fn inflate_limited(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    inflate_used(data, limit).map(|(out, _)| out)
}

/// Raw DEFLATE, returning the output and how many input bytes it took.
pub fn inflate_used(data: &[u8], limit: Option<usize>) -> Result<(Vec<u8>, usize), InflateError> {
    sigha_inflate::inflate_used(data, limit.unwrap_or(usize::MAX)).map_err(map)
}

/// Adler-32 (RFC 1950).
pub fn adler32(data: &[u8]) -> u32 {
    sigha_inflate::adler32(data)
}

/// A zlib stream (RFC 1950), `None` for no ceiling.
pub fn zlib_inflate(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    sigha_inflate::zlib_inflate(data, limit.unwrap_or(usize::MAX)).map_err(map)
}

/// Either wrapper: a zlib stream, or raw DEFLATE when it is not one.
pub fn flate_decode(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    match zlib_inflate(data, limit) {
        Ok(out) => Ok(out),
        Err(zlib_err) => match inflate_limited(data, limit) {
            Ok(out) => Ok(out),
            Err(_) => Err(zlib_err),
        },
    }
}

#[cfg(test)]
mod limit_tests {
    //! The ceiling that stops a decompression bomb, stood on at N and N+1.
    //!
    //! `check_limit` is called from three places, one for each way a block can
    //! grow the output: a stored block's length, one literal, and one
    //! back-reference. A test of the function alone would pass with any of the
    //! three calls deleted, so each stream here is built by hand and read
    //! through `inflate_limited`, the way a file reaches it.
    use super::*;

    /// Deflate packs Huffman codes most significant bit first and the fields
    /// around them least significant bit first, so this writes one bit at a
    /// time rather than shifting a word.
    struct Bits {
        out: Vec<u8>,
        bit: u8,
        at: u32,
    }

    impl Bits {
        fn new() -> Bits {
            Bits { out: Vec::new(), bit: 0, at: 0 }
        }

        fn bit(&mut self, one: bool) {
            if one {
                self.bit |= 1 << self.at;
            }
            self.at += 1;
            if self.at == 8 {
                self.out.push(self.bit);
                self.bit = 0;
                self.at = 0;
            }
        }

        /// A plain field: least significant bit first.
        fn field(&mut self, value: u32, width: u32) {
            for i in 0..width {
                self.bit((value >> i) & 1 == 1);
            }
        }

        /// A Huffman code: most significant bit first.
        fn code(&mut self, value: u32, width: u32) {
            for i in (0..width).rev() {
                self.bit((value >> i) & 1 == 1);
            }
        }

        fn done(mut self) -> Vec<u8> {
            if self.at > 0 {
                self.out.push(self.bit);
            }
            self.out
        }
    }

    /// The first bit of a fixed-Huffman block, and the last: final block, and
    /// the end-of-block code.
    fn open_fixed(b: &mut Bits) {
        b.bit(true);
        b.field(1, 2);
    }

    fn close(b: &mut Bits) {
        b.code(0, 7);
    }

    fn literal(b: &mut Bits, byte: u8) {
        b.code(0x30 + u32::from(byte), 8);
    }

    /// One copy of three bytes from one byte back: the shortest back-reference
    /// there is, so the block grows the output by three and nothing else.
    fn copy_three(b: &mut Bits) {
        b.code(1, 7);
        b.code(0, 5);
    }

    #[test]
    fn a_stored_block_past_the_limit_is_refused() {
        let mut data: Vec<u8> = vec![0x01, 0x0B, 0x00, 0xF4, 0xFF];
        data.extend_from_slice(b"hello world");
        let fits = inflate_limited(&data, Some(11)).expect("eleven bytes at a limit of eleven");
        assert_eq!(fits, b"hello world");
        assert!(
            matches!(inflate_limited(&data, Some(10)), Err(InflateError::TooLarge)),
            "a stored block of eleven bytes at a limit of ten was not refused"
        );
    }

    #[test]
    fn a_literal_past_the_limit_is_refused() {
        let mut b = Bits::new();
        open_fixed(&mut b);
        literal(&mut b, b'A');
        close(&mut b);
        let data = b.done();
        let fits = inflate_limited(&data, Some(1)).expect("one byte at a limit of one");
        assert_eq!(fits, b"A");
        assert!(
            matches!(inflate_limited(&data, Some(0)), Err(InflateError::TooLarge)),
            "one literal at a limit of nothing was not refused"
        );
    }

    #[test]
    fn a_back_reference_past_the_limit_is_refused() {
        let mut b = Bits::new();
        open_fixed(&mut b);
        literal(&mut b, b'A');
        copy_three(&mut b);
        close(&mut b);
        let data = b.done();
        let fits = inflate_limited(&data, Some(4)).expect("four bytes at a limit of four");
        assert_eq!(fits, b"AAAA");
        assert!(
            matches!(inflate_limited(&data, Some(3)), Err(InflateError::TooLarge)),
            "a copy of three bytes past a limit of three was not refused"
        );
    }
}
