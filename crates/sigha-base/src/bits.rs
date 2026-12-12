//! One bit reader for every format that packs fields below a byte.
//!
//! Two orders exist in the wild and both are here:
//! - `Msb`: the first bit of the stream is the top bit of the first byte, and
//!   the first bit read is the top bit of the value (jpeg, ccitt, jbig2, mp3,
//!   aac, mpeg4, h264/hevc headers, flac).
//! - `Lsb`: the first bit of the stream is the bottom bit of the first byte,
//!   and the first bit read is the bottom bit of the value (webp lossless,
//!   vorbis, deflate).
//!
//! Every read either returns the value or refuses with the position it
//! stopped at. A refused read does not move the cursor. Nothing here indexes
//! a slice directly.

use crate::refusal::{Refusal, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOrder {
    Msb,
    Lsb,
}

#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    buf: &'a [u8],
    /// Position in bits from the start of `buf`.
    bit: usize,
    order: BitOrder,
}

impl<'a> BitReader<'a> {
    pub fn new(buf: &'a [u8], order: BitOrder) -> Self {
        BitReader { buf, bit: 0, order }
    }

    pub fn msb(buf: &'a [u8]) -> Self {
        Self::new(buf, BitOrder::Msb)
    }

    pub fn lsb(buf: &'a [u8]) -> Self {
        Self::new(buf, BitOrder::Lsb)
    }

    pub fn bit_position(&self) -> usize {
        self.bit
    }

    pub fn bits_left(&self) -> usize {
        self.buf.len().saturating_mul(8).saturating_sub(self.bit)
    }

    /// Bytes fully consumed, plus one if a byte is half read.
    pub fn byte_position(&self) -> usize {
        self.bit.div_ceil(8)
    }

    pub fn is_aligned(&self) -> bool {
        self.bit.is_multiple_of(8)
    }

    /// Skip to the next byte boundary. No-op when already aligned.
    pub fn align(&mut self) -> Res<()> {
        let to = self.byte_position().saturating_mul(8);
        if to > self.buf.len().saturating_mul(8) {
            return Err(Refusal::from("bit reader: align past end"));
        }
        self.bit = to;
        Ok(())
    }

    fn bit_at(&self, i: usize) -> Option<u32> {
        let byte = self.buf.get(i / 8).copied()?;
        let sh = match self.order {
            BitOrder::Msb => 7 - (i % 8),
            BitOrder::Lsb => i % 8,
        };
        Some(u32::from((byte >> sh) & 1))
    }

    fn peek_wide(&self, n: u32) -> Res<u64> {
        if n > 64 {
            return Err(Refusal::from("bit reader: more than 64 bits asked at once"));
        }
        let n = n as usize;
        if self.bits_left() < n {
            return Err(Refusal::from(format!(
                "bit reader past end: wanted {n} bits at bit {} of {}",
                self.bit,
                self.buf.len().saturating_mul(8)
            )));
        }
        let mut v: u64 = 0;
        for k in 0..n {
            let b = self
                .bit_at(self.bit + k)
                .ok_or_else(|| Refusal::from("bit reader: short read"))?;
            match self.order {
                BitOrder::Msb => v = (v << 1) | u64::from(b),
                BitOrder::Lsb => v |= u64::from(b) << k,
            }
        }
        Ok(v)
    }

    /// Next `n` bits (0..=32) without moving.
    pub fn peek_bits(&self, n: u32) -> Res<u32> {
        if n > 32 {
            return Err(Refusal::from("bit reader: more than 32 bits asked at once"));
        }
        Ok(self.peek_wide(n)? as u32)
    }

    /// Read `n` bits (0..=32).
    pub fn read_bits(&mut self, n: u32) -> Res<u32> {
        let v = self.peek_bits(n)?;
        self.bit += n as usize;
        Ok(v)
    }

    /// Read `n` bits (0..=64).
    pub fn read_bits64(&mut self, n: u32) -> Res<u64> {
        let v = self.peek_wide(n)?;
        self.bit += n as usize;
        Ok(v)
    }

    pub fn read_bit(&mut self) -> Res<bool> {
        Ok(self.read_bits(1)? == 1)
    }

    pub fn skip_bits(&mut self, n: usize) -> Res<()> {
        if n > self.bits_left() {
            return Err(Refusal::from(format!(
                "bit reader past end: skip {n} bits at bit {}",
                self.bit
            )));
        }
        self.bit += n;
        Ok(())
    }

    /// Unsigned Exp-Golomb, ue(v): zeros, a one, then that many bits.
    /// Refuses more than 31 leading zeros (the value would not fit u32).
    pub fn read_ue(&mut self) -> Res<u32> {
        let start = self.bit;
        let mut zeros: u32 = 0;
        loop {
            match self.read_bit() {
                Ok(true) => break,
                Ok(false) => {
                    zeros += 1;
                    if zeros > 31 {
                        self.bit = start;
                        return Err(Refusal::from("bit reader: exp-golomb code longer than 32 bits"));
                    }
                }
                Err(e) => {
                    self.bit = start;
                    return Err(e);
                }
            }
        }
        match self.read_bits(zeros) {
            Ok(tail) => Ok(((1u64 << zeros) - 1 + u64::from(tail)) as u32),
            Err(e) => {
                self.bit = start;
                Err(e)
            }
        }
    }

    /// Signed Exp-Golomb, se(v): 1, -1, 2, -2, ...
    pub fn read_se(&mut self) -> Res<i32> {
        let start = self.bit;
        let k = self.read_ue()?;
        if k == u32::MAX {
            self.bit = start;
            return Err(Refusal::from("bit reader: signed exp-golomb out of range"));
        }
        let m = i64::from(k.div_ceil(2));
        let v = if !k.is_multiple_of(2) { m } else { -m };
        Ok(v as i32)
    }
}
