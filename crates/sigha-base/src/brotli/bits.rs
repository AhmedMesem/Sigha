//! Bits, least significant first, as RFC 7932 section 2 numbers them.
//!
//! Every field in a Brotli stream is written into the low bits of the next
//! byte, so a reader that assembles bits most significant first produces
//! plausible values from the wrong positions and no error anywhere. The whole
//! reason this is a separate type is that one such mistake is invisible in
//! review.

#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::BrotliError;

/// A reader over a byte slice that hands out `n` bits at a time, low bit first.
pub(crate) struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u64,
    cnt: u32,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, pos: 0, buf: 0, cnt: 0 }
    }

    /// Fill the buffer so at least `n` bits are available.
    fn fill(&mut self, n: u32) -> Result<(), BrotliError> {
        while self.cnt < n {
            let byte = *self.d.get(self.pos).ok_or(BrotliError::Truncated)?;
            self.buf |= (byte as u64) << self.cnt;
            self.cnt += 8;
            self.pos += 1;
        }
        Ok(())
    }

    /// The next `n` bits, low bit first. `n` is at most 32.
    pub(crate) fn read(&mut self, n: u32) -> Result<u32, BrotliError> {
        debug_assert!(n <= 32);
        if n == 0 {
            return Ok(0);
        }
        self.fill(n)?;
        let v = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.cnt -= n;
        Ok(v)
    }

    /// Drop the bits that do not fill a whole byte.
    pub(crate) fn align(&mut self) {
        let drop = self.cnt % 8;
        self.buf >>= drop;
        self.cnt -= drop;
    }

    /// The next `n` whole bytes. Aligns first, because a byte field never
    /// starts mid-byte.
    ///
    /// The bytes already pulled into the buffer are still in the slice, so this
    /// steps back over them rather than rebuilding them from the buffer.
    pub(crate) fn bytes(&mut self, n: usize) -> Result<&'a [u8], BrotliError> {
        self.align();
        let start = self.pos - (self.cnt / 8) as usize;
        if start + n > self.d.len() {
            return Err(BrotliError::Truncated);
        }
        self.buf = 0;
        self.cnt = 0;
        self.pos = start + n;
        Ok(&self.d[start..start + n])
    }
}
