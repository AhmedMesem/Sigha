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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msb_reads_top_bit_first() -> Res<()> {
        let mut r = BitReader::msb(&[0b1010_0011, 0b1100_0000]);
        assert_eq!(r.read_bits(1)?, 1);
        assert_eq!(r.read_bits(3)?, 0b010);
        assert_eq!(r.read_bits(6)?, 0b0011_11);
        assert_eq!(r.bit_position(), 10);
        assert_eq!(r.bits_left(), 6);
        Ok(())
    }

    #[test]
    fn lsb_reads_bottom_bit_first() -> Res<()> {
        // byte 0b1010_0011: bits from the bottom are 1,1,0,0,0,1,0,1
        let mut r = BitReader::lsb(&[0b1010_0011, 0b0000_0011]);
        assert_eq!(r.read_bits(1)?, 1);
        assert_eq!(r.read_bits(3)?, 0b001); // bits 1,0,0 -> 1 + 0 + 0 as lsb-first = 0b001
        assert_eq!(r.read_bits(8)?, 0b0011_1010); // 0,1,0,1 then 1,1,0,0
        Ok(())
    }

    #[test]
    fn lsb_matches_the_deflate_rule_for_a_whole_byte_and_a_split_word() -> Res<()> {
        assert_eq!(BitReader::lsb(&[0xAB, 0xCD]).read_bits(16)?, 0xCDAB);
        assert_eq!(BitReader::msb(&[0xAB, 0xCD]).read_bits(16)?, 0xABCD);
        Ok(())
    }

    #[test]
    fn wide_reads_and_zero_width() -> Res<()> {
        let d = [0xFF, 0x00, 0xFF, 0x00, 0xAA, 0x55, 0x12, 0x34];
        assert_eq!(BitReader::msb(&d).read_bits(32)?, 0xFF00_FF00);
        assert_eq!(BitReader::msb(&d).read_bits64(64)?, 0xFF00_FF00_AA55_1234);
        let mut r = BitReader::msb(&d);
        assert_eq!(r.read_bits(0)?, 0);
        assert_eq!(r.bit_position(), 0);
        assert!(r.read_bits(33).is_err());
        assert!(r.read_bits64(65).is_err());
        Ok(())
    }

    #[test]
    fn a_short_read_is_refused_and_leaves_the_cursor() -> Res<()> {
        let mut r = BitReader::msb(&[0xF0]);
        r.read_bits(5)?;
        assert!(r.read_bits(4).is_err());
        assert_eq!(r.bit_position(), 5);
        assert_eq!(r.read_bits(3)?, 0);
        assert!(r.read_bit().is_err());
        assert!(r.skip_bits(1).is_err());
        assert!(BitReader::msb(&[]).read_bit().is_err());
        Ok(())
    }

    #[test]
    fn peek_does_not_move_and_align_goes_to_the_next_byte() -> Res<()> {
        let mut r = BitReader::msb(&[0b1100_0000, 0xEE]);
        assert_eq!(r.peek_bits(2)?, 0b11);
        assert_eq!(r.bit_position(), 0);
        r.read_bits(3)?;
        assert!(!r.is_aligned());
        assert_eq!(r.byte_position(), 1);
        r.align()?;
        assert!(r.is_aligned());
        assert_eq!(r.read_bits(8)?, 0xEE);
        r.align()?;
        assert_eq!(r.bits_left(), 0);
        Ok(())
    }

    #[test]
    fn exp_golomb_ue_matches_the_standard_table() -> Res<()> {
        // 1 -> 0 ; 010 -> 1 ; 011 -> 2 ; 00100 -> 3 ; 00101 -> 4 ; 0001000 -> 7
        let mut r = BitReader::msb(&[0b1010_0110, 0b0100_0010, 0b1000_1000]);
        assert_eq!(r.read_ue()?, 0);
        assert_eq!(r.read_ue()?, 1);
        assert_eq!(r.read_ue()?, 2);
        assert_eq!(r.read_ue()?, 3);
        assert_eq!(r.read_ue()?, 4);
        assert_eq!(r.read_ue()?, 7);
        Ok(())
    }

    #[test]
    fn exp_golomb_se_alternates_sign() -> Res<()> {
        // ue 1,2,3,4 -> se +1,-1,+2,-2 (codes 010 011 00100 00101)
        let mut r = BitReader::msb(&[0b0100_1100, 0b1000_0101]);
        assert_eq!(r.read_se()?, 1);
        assert_eq!(r.read_se()?, -1);
        assert_eq!(r.read_se()?, 2);
        assert_eq!(r.read_se()?, -2);
        Ok(())
    }

    #[test]
    fn exp_golomb_refuses_runaway_zeros_and_truncation() {
        let mut r = BitReader::msb(&[0u8; 8]);
        assert!(r.read_ue().is_err());
        assert_eq!(r.bit_position(), 0);
        let mut r = BitReader::msb(&[0b0001_0000]); // wants 3 more bits after the one, has 4
        assert!(r.read_ue().is_ok());
        let mut r = BitReader::msb(&[0b0000_0001]); // 7 zeros, one, 7 bits missing
        assert!(r.read_ue().is_err());
        assert_eq!(r.bit_position(), 0);
        // 31 zeros then a one is the largest code that fits u32
        let mut r = BitReader::msb(&[0, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF]);
        assert!(r.read_ue().is_ok());
    }

    #[test]
    fn no_prefix_of_any_stream_panics_in_either_order() {
        let data: Vec<u8> = (0u8..24).map(|i| i.wrapping_mul(37).wrapping_add(11)).collect();
        for len in 0..=data.len() {
            let cut = data.get(..len).unwrap_or(&[]);
            for order in [BitOrder::Msb, BitOrder::Lsb] {
                let mut r = BitReader::new(cut, order);
                for n in [1u32, 3, 7, 8, 13, 32] {
                    let _ = r.read_bits(n);
                    let _ = r.read_ue();
                    let _ = r.read_se();
                    let _ = r.align();
                }
                let _ = r.read_bits64(64);
            }
        }
    }
}
