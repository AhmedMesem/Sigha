use crate::refusal::{Refusal, Res};

#[derive(Debug, Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| Refusal::from("reader: byte count overflows usize"))?;
        let slice = self.buf.get(self.pos..end).ok_or_else(|| {
            Refusal::from(format!(
                "reader past end: wanted {n} bytes at {} of {}",
                self.pos,
                self.buf.len()
            ))
        })?;
        self.pos = end;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Res<u8> {
        let b = self.take(1)?;
        
        let v = b.first().copied().ok_or_else(|| Refusal::from("reader: empty take"))?;
        Ok(v)
    }

    pub fn read_be_u16(&mut self) -> Res<u16> {
        let b = self.take(2)?;
        let a: [u8; 2] = b
            .try_into()
            .map_err(|_| Refusal::from("reader: short be_u16"))?;
        Ok(u16::from_be_bytes(a))
    }

    pub fn read_be_u32(&mut self) -> Res<u32> {
        let b = self.take(4)?;
        let a: [u8; 4] = b
            .try_into()
            .map_err(|_| Refusal::from("reader: short be_u32"))?;
        Ok(u32::from_be_bytes(a))
    }

    pub fn read_le_u16(&mut self) -> Res<u16> {
        let b = self.take(2)?;
        let a: [u8; 2] = b
            .try_into()
            .map_err(|_| Refusal::from("reader: short le_u16"))?;
        Ok(u16::from_le_bytes(a))
    }

    pub fn read_le_u32(&mut self) -> Res<u32> {
        let b = self.take(4)?;
        let a: [u8; 4] = b
            .try_into()
            .map_err(|_| Refusal::from("reader: short le_u32"))?;
        Ok(u32::from_le_bytes(a))
    }

    pub fn read_bytes(&mut self, n: usize) -> Res<&'a [u8]> {
        self.take(n)
    }

    pub fn skip(&mut self, n: usize) -> Res<()> {
        self.take(n).map(|_| ())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    
    pub fn new() -> Self {
        Writer { buf: Vec::new() }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Writer {
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    pub fn push_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn push_be_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn push_be_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn push_le_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_le_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn extend(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }
}

/// Little-endian u16 at an absolute offset, or None when it does not fit.
pub fn le16_at(d: &[u8], at: usize) -> Option<u16> {
    let mut r = Reader::new(d);
    r.seek(at).ok()?;
    r.read_le_u16().ok()
}

/// Little-endian u32 at an absolute offset, or None when it does not fit.
pub fn le32_at(d: &[u8], at: usize) -> Option<u32> {
    let mut r = Reader::new(d);
    r.seek(at).ok()?;
    r.read_le_u32().ok()
}

/// Little-endian u64 at an absolute offset, or None when it does not fit.
pub fn le64_at(d: &[u8], at: usize) -> Option<u64> {
    let mut r = Reader::new(d);
    r.seek(at).ok()?;
    r.read_le_u64().ok()
}

/// Big-endian u16 at an absolute offset, or None when it does not fit.
pub fn be16_at(d: &[u8], at: usize) -> Option<u16> {
    let mut r = Reader::new(d);
    r.seek(at).ok()?;
    r.read_be_u16().ok()
}

/// Big-endian u32 at an absolute offset, or None when it does not fit.
pub fn be32_at(d: &[u8], at: usize) -> Option<u32> {
    let mut r = Reader::new(d);
    r.seek(at).ok()?;
    r.read_be_u32().ok()
}

pub fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

// Additions to Reader. Nothing above this line changed: every method the
// existing callers use keeps its signature and its refusal text.
impl<'a> Reader<'a> {
    fn array<const N: usize>(&mut self, what: &str) -> Res<[u8; N]> {
        let b = self.take(N)?;
        b.try_into()
            .map_err(|_| Refusal::from(format!("reader: short {what}")))
    }

    /// Next byte without moving.
    pub fn peek_u8(&self) -> Res<u8> {
        self.buf
            .get(self.pos)
            .copied()
            .ok_or_else(|| Refusal::from("reader past end: wanted 1 byte to peek"))
    }

    /// Everything not read yet, without moving.
    pub fn rest(&self) -> &'a [u8] {
        self.buf.get(self.pos..).unwrap_or(&[])
    }

    /// Move to an absolute position. Position == len is allowed (empty rest).
    pub fn seek(&mut self, pos: usize) -> Res<()> {
        if pos > self.buf.len() {
            return Err(Refusal::from(format!(
                "reader seek past end: {pos} of {}",
                self.buf.len()
            )));
        }
        self.pos = pos;
        Ok(())
    }

    /// Cut the next `n` bytes into their own Reader and move past them.
    /// The child can never read outside those `n` bytes.
    pub fn sub(&mut self, n: usize) -> Res<Reader<'a>> {
        Ok(Reader::new(self.take(n)?))
    }

    pub fn read_i8(&mut self) -> Res<i8> {
        Ok(i8::from_be_bytes(self.array::<1>("i8")?))
    }

    pub fn read_u24_be(&mut self) -> Res<u32> {
        let [a, b, c] = self.array::<3>("be_u24")?;
        Ok(u32::from_be_bytes([0, a, b, c]))
    }

    pub fn read_u24_le(&mut self) -> Res<u32> {
        let [a, b, c] = self.array::<3>("le_u24")?;
        Ok(u32::from_le_bytes([a, b, c, 0]))
    }

    pub fn read_be_u64(&mut self) -> Res<u64> {
        Ok(u64::from_be_bytes(self.array::<8>("be_u64")?))
    }

    pub fn read_le_u64(&mut self) -> Res<u64> {
        Ok(u64::from_le_bytes(self.array::<8>("le_u64")?))
    }

    pub fn read_be_i16(&mut self) -> Res<i16> {
        Ok(i16::from_be_bytes(self.array::<2>("be_i16")?))
    }

    pub fn read_le_i16(&mut self) -> Res<i16> {
        Ok(i16::from_le_bytes(self.array::<2>("le_i16")?))
    }

    pub fn read_be_i32(&mut self) -> Res<i32> {
        Ok(i32::from_be_bytes(self.array::<4>("be_i32")?))
    }

    pub fn read_le_i32(&mut self) -> Res<i32> {
        Ok(i32::from_le_bytes(self.array::<4>("le_i32")?))
    }

    pub fn read_be_i64(&mut self) -> Res<i64> {
        Ok(i64::from_be_bytes(self.array::<8>("be_i64")?))
    }

    pub fn read_le_i64(&mut self) -> Res<i64> {
        Ok(i64::from_le_bytes(self.array::<8>("le_i64")?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_reads_still_read_what_they_read() -> Res<()> {
        let mut r = Reader::new(&[1, 0, 2, 0, 0, 0, 3, 4, 0, 5, 0, 0, 0]);
        assert_eq!(r.read_u8()?, 1);
        assert_eq!(r.read_be_u16()?, 2);
        assert_eq!(r.read_be_u32()?, 3);
        assert_eq!(r.read_le_u16()?, 4);
        assert_eq!(r.read_le_u32()?, 5);
        Ok(())
    }

    #[test]
    fn a_read_past_the_end_is_refused_and_does_not_move() {
        let mut r = Reader::new(&[1, 2, 3]);
        assert!(r.read_be_u32().is_err());
        assert_eq!(r.position(), 0);
        assert!(r.read_be_u64().is_err());
        assert!(r.read_u24_be().is_ok());
        assert!(r.read_u8().is_err());
    }

    #[test]
    fn u24_and_u64_and_signed_both_orders() -> Res<()> {
        let mut r = Reader::new(&[0x01, 0x02, 0x03, 0x01, 0x02, 0x03]);
        assert_eq!(r.read_u24_be()?, 0x010203);
        assert_eq!(r.read_u24_le()?, 0x030201);
        let d = [0xFF, 0xFE, 1, 2, 3, 4, 5, 6];
        assert_eq!(Reader::new(&d).read_be_u64()?, 0xFFFE_0102_0304_0506);
        assert_eq!(Reader::new(&d).read_le_u64()?, 0x0605_0403_0201_FEFF);
        assert_eq!(Reader::new(&d).read_be_i16()?, -2);
        assert_eq!(Reader::new(&d).read_le_i16()?, -257);
        assert_eq!(Reader::new(&[0xFF, 0xFF, 0xFF, 0xFE]).read_be_i32()?, -2);
        assert_eq!(Reader::new(&[0xFE, 0xFF, 0xFF, 0xFF]).read_le_i32()?, -2);
        assert_eq!(Reader::new(&[0x80]).read_i8()?, -128);
        assert_eq!(Reader::new(&[0xFF; 8]).read_be_i64()?, -1);
        assert_eq!(Reader::new(&[0xFF; 8]).read_le_i64()?, -1);
        Ok(())
    }

    #[test]
    fn sub_cannot_read_outside_its_bytes_and_parent_moves_past_them() -> Res<()> {
        let mut r = Reader::new(&[1, 2, 3, 4, 5]);
        let mut s = r.sub(2)?;
        assert_eq!(r.position(), 2);
        assert_eq!(s.read_be_u16()?, 0x0102);
        assert!(s.read_u8().is_err());
        assert!(r.sub(4).is_err());
        assert_eq!(r.position(), 2);
        assert_eq!(r.rest(), &[3, 4, 5]);
        Ok(())
    }

    #[test]
    fn seek_peek_and_rest_stay_in_range() -> Res<()> {
        let mut r = Reader::new(&[7, 8]);
        assert_eq!(r.peek_u8()?, 7);
        assert_eq!(r.position(), 0);
        r.seek(2)?;
        assert!(r.peek_u8().is_err());
        assert!(r.rest().is_empty());
        assert!(r.seek(3).is_err());
        assert_eq!(r.position(), 2);
        r.seek(0)?;
        assert_eq!(r.read_u8()?, 7);
        Ok(())
    }

    #[test]
    fn a_huge_count_does_not_overflow() {
        let mut r = Reader::new(&[1, 2, 3]);
        r.skip(1).ok();
        assert!(r.read_bytes(usize::MAX).is_err());
        assert!(r.sub(usize::MAX).is_err());
        assert_eq!(r.position(), 1);
    }

    #[test]
    fn every_prefix_of_every_width_is_refused_not_panicked() {
        let data = [0xAAu8; 9];
        for len in 0..data.len() {
            let cut = data.get(..len).unwrap_or(&[]);
            let _ = Reader::new(cut).read_u24_be();
            let _ = Reader::new(cut).read_le_u64();
            let _ = Reader::new(cut).read_be_i64();
            let _ = Reader::new(cut).sub(len + 1);
        }
    }

    fn old_font_be16(d: &[u8], o: usize) -> Option<u16> {
        Some(u16::from_be_bytes([*d.get(o)?, *d.get(o.checked_add(1)?)?]))
    }

    fn old_cff_be32(data: &[u8], at: usize) -> Option<u32> {
        let mut v = 0u32;
        for i in 0..4 {
            v = v << 8 | u32::from(*data.get(at.checked_add(i)?)?);
        }
        Some(v)
    }

    #[test]
    fn the_shared_be_reads_match_the_two_old_copies_everywhere() {
        let data: Vec<u8> = (0u8..20).map(|i| i.wrapping_mul(53).wrapping_add(7)).collect();
        for len in 0..=data.len() {
            let d = data.get(..len).unwrap_or(&[]);
            for at in (0..=len + 6).chain([usize::MAX - 2, usize::MAX - 1, usize::MAX]) {
                assert_eq!(be16_at(d, at), old_font_be16(d, at), "be16 len {len} at {at}");
                assert_eq!(be32_at(d, at), old_cff_be32(d, at), "be32 len {len} at {at}");
            }
        }
    }

    fn old_zip_le16(b: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
    }
    fn old_zip_le32(b: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
    }
    fn old_zip_le64(b: &[u8], at: usize) -> Option<u64> {
        Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
    }

    #[test]
    fn the_shared_le_reads_match_the_old_zip_copies_everywhere() {
        let data: Vec<u8> = (0u8..24).map(|i| i.wrapping_mul(71).wrapping_add(3)).collect();
        for len in 0..=data.len() {
            let d = data.get(..len).unwrap_or(&[]);
            for at in (0..=len + 10).chain([usize::MAX - 8, usize::MAX - 1, usize::MAX]) {
                assert_eq!(le16_at(d, at), old_zip_le16(d, at), "le16 len {len} at {at}");
                assert_eq!(le32_at(d, at), old_zip_le32(d, at), "le32 len {len} at {at}");
                assert_eq!(le64_at(d, at), old_zip_le64(d, at), "le64 len {len} at {at}");
            }
        }
    }

}
