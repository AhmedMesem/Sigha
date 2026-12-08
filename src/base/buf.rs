






use crate::base::refusal::{Refusal, Res};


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




pub fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

