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

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    /// Which end of a byte the first bit comes from. The same codes packed
    /// from the high bit down and from the low bit up read as two different
    /// streams, and the wrong one decodes to plausible nonsense rather than to
    /// an error.
    low_first: bool,
}

impl<'a> Bits<'a> {
    fn bits(&mut self, n: u32) -> Result<u16, LzwError> {
        let mut v: u16 = 0;
        for i in 0..n {
            let byte = *self.d.get(self.pos >> 3).ok_or(LzwError::Truncated)?;
            let shift = if self.low_first { self.pos & 7 } else { 7 - (self.pos & 7) };
            let bit = ((byte >> shift) & 1) as u16;
            self.pos += 1;
            if self.low_first {
                v |= bit << i;
            } else {
                v = (v << 1) | bit;
            }
        }
        Ok(v)
    }
}

pub fn lzw_decode(data: &[u8], early_change: bool, limit: Option<usize>) -> Result<Vec<u8>, LzwError> {
    #[expect(
        clippy::disallowed_methods,
        reason = "law lzw: the plain entry point is the `_with` form with the default alphabet, so the decoder's own definition is not a fourth caller"
    )]
    let out = lzw_decode_with(data, 256, false, early_change, limit);
    out
}

/// The same decoder for a file that states its own alphabet.
///
/// A gif states the size of its index alphabet beside the picture data, so the
/// clear code, the end code and the first dictionary entry all move with it,
/// and so does the width the stream starts at. Everything else about the
/// stream is the same stream.
pub fn lzw_decode_with(
    data: &[u8],
    base: u16,
    low_first: bool,
    early_change: bool,
    limit: Option<usize>,
) -> Result<Vec<u8>, LzwError> {
    let clear = base;
    let eod = base + 1;
    let first = base + 2;
    let start_width = base.trailing_zeros() + 1;
    let mut b = Bits { d: data, pos: 0, low_first };
    let mut out: Vec<u8> = Vec::new();

    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(4096);
    let mut width: u32 = start_width;
    let mut prev: Option<Vec<u8>> = None;

    loop {
        let code = b.bits(width)?;
        if code == eod {
            return Ok(out);
        }
        if code == clear {
            entries.clear();
            width = start_width;
            prev = None;
            continue;
        }
        let entry: Vec<u8> = if code < base {
            vec![code as u8]
        } else {
            let idx = code.checked_sub(first).ok_or(LzwError::BadCode)? as usize;
            if let Some(e) = entries.get(idx) {
                e.clone()
            } else if idx == entries.len() {
                let p = prev.as_ref().ok_or(LzwError::BadCode)?;
                let mut e = p.clone();
                if let Some(&f) = p.first() {
                    e.push(f);
                }
                e
            } else {
                return Err(LzwError::BadCode);
            }
        };

        if let Some(p) = prev.as_ref()
            && entries.len() < 4096 - first as usize
        {
            let mut e = p.clone();
            if let Some(&f) = entry.first() {
                e.push(f);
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

        let next_free = entries.len() + first as usize;
        let threshold = (1usize << width) - if early_change { 1 } else { 0 };
        if next_free >= threshold && width < 12 {
            width += 1;
        }
    }
}
