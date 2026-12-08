
















#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LzwError {
    
    Truncated,
    
    BadCode,
    
    TooLarge,
}

impl std::fmt::Display for LzwError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            LzwError::Truncated => "LZW data ends early",
            LzwError::BadCode => "invalid LZW code",
            LzwError::TooLarge => "decompressed data is too large",
        };
        f.write_str(s)
    }
}

const CLEAR: u16 = 256;
const EOD: u16 = 257;
const FIRST: u16 = 258;


struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn bits(&mut self, n: u32) -> Result<u16, LzwError> {
        let mut v: u16 = 0;
        for _ in 0..n {
            let byte = *self.d.get(self.pos >> 3).ok_or(LzwError::Truncated)?;
            v = (v << 1) | (((byte >> (7 - (self.pos & 7))) & 1) as u16);
            self.pos += 1;
        }
        Ok(v)
    }
}




pub fn lzw_decode(data: &[u8], early_change: bool, limit: Option<usize>) -> Result<Vec<u8>, LzwError> {
    let mut b = Bits { d: data, pos: 0 };
    let mut out: Vec<u8> = Vec::new();
    
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(4096);
    let mut width: u32 = 9;
    let mut prev: Option<Vec<u8>> = None;

    loop {
        let code = b.bits(width)?;
        if code == EOD {
            return Ok(out);
        }
        if code == CLEAR {
            entries.clear();
            width = 9;
            prev = None;
            continue;
        }
        let entry: Vec<u8> = if code < 256 {
            vec![code as u8]
        } else {
            let idx = code.checked_sub(FIRST).ok_or(LzwError::BadCode)? as usize;
            if let Some(e) = entries.get(idx) {
                e.clone()
            } else if idx == entries.len() {
                
                let p = prev.as_ref().ok_or(LzwError::BadCode)?;
                let mut e = p.clone();
                
                if let Some(&first) = p.first() {
                    e.push(first);
                }
                e
            } else {
                return Err(LzwError::BadCode);
            }
        };

        if let Some(p) = prev.as_ref()
            && entries.len() < 4096 - FIRST as usize
        {
            let mut e = p.clone();
            if let Some(&first) = entry.first() {
                e.push(first);
            }
            entries.push(e);
        }

        if let Some(max) = limit
            && out.len().saturating_add(entry.len()) > max
        {
            return Err(LzwError::TooLarge);
        }
        out.extend_from_slice(&entry);
        prev = Some(entry);

        
        
        
        
        
        let next_free = entries.len() + FIRST as usize;
        let threshold = (1usize << width) - if early_change { 1 } else { 0 };
        if next_free >= threshold && width < 12 {
            width += 1;
        }
    }
}

