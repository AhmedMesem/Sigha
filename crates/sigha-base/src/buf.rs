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
