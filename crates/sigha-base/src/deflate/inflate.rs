
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InflateError {
    
    Truncated,
    
    BadCode,
    
    BadBlock,
    
    TooLarge,
    
    ZlibShort,
    
    ZlibMethod,
    
    ZlibHeader,
    
    ZlibDict,
    
    ZlibWindow,
    
    ZlibJunk,
    
    ZlibChecksum,
}

impl std::fmt::Display for InflateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            InflateError::Truncated => "compressed data ends early",
            InflateError::BadCode => "invalid Huffman code",
            InflateError::BadBlock => "invalid block",
            InflateError::TooLarge => "decompressed data is too large",
            InflateError::ZlibShort => "zlib stream is shorter than a header and a checksum",
            InflateError::ZlibMethod => "zlib header names a compression method that is not DEFLATE",
            InflateError::ZlibHeader => "zlib header checksum does not match its own bytes",
            InflateError::ZlibDict => "zlib stream needs a preset dictionary, and this decoder has none",
            InflateError::ZlibWindow => "zlib header names a window larger than DEFLATE defines",
            InflateError::ZlibJunk => "bytes between the end of the deflate data and the checksum",
            InflateError::ZlibChecksum => "zlib checksum does not match the data it decoded",
        };
        f.write_str(s)
    }
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u64,
    cnt: u32,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Self {
        Bits { d, pos: 0, buf: 0, cnt: 0 }
    }

    #[inline]
    fn refill(&mut self) {
        
        if self.cnt <= 56
            && let Some(chunk) = self
                .d
                .get(self.pos..)
                .and_then(|t| t.get(..8))
                .and_then(|s| <[u8; 8]>::try_from(s).ok())
            {
                let chunk = u64::from_le_bytes(chunk);
                let take = ((64 - self.cnt) >> 3) as usize;
                self.buf |= chunk << self.cnt;
                // `take` is `(64 - cnt) >> 3` and this branch runs only when
                // `cnt` is at most 56, so `take` is at most 8 and the shift is
                // at most 64. The bit reader cannot return an error, and a
                // wrong count here would be a bug in this function, not a file.
                self.cnt += u32::try_from(take).expect("take is at most 8") << 3;
                self.pos += take;
                return;
            }
        while self.cnt <= 56 {
            match self.d.get(self.pos) {
                Some(&byte) => {
                    self.buf |= (byte as u64) << self.cnt;
                    self.cnt += 8;
                    self.pos += 1;
                }
                None => break,
            }
        }
    }

    #[inline]
    fn has(&mut self, n: u32) -> bool {
        if self.cnt < n {
            self.refill();
        }
        self.cnt >= n
    }

    #[inline]
    fn peek(&self, n: u32) -> u32 {
        // The mask keeps exactly `n` bits. Every caller asks for at most 32, and
        // a caller that asked for more would shift a u64 by 32 or more, so the
        // function says what it needs instead of trusting the callers.
        assert!(n <= 32, "a peek reads at most 32 bits");
        u32::try_from(self.buf & ((1u64 << n) - 1)).expect("the mask keeps at most n bits")
    }

    #[inline]
    fn skip(&mut self, n: u32) {
        self.buf >>= n;
        self.cnt -= n;
    }

    #[inline]
    fn bits(&mut self, n: u32) -> Result<u32, InflateError> {
        if n == 0 {
            return Ok(0);
        }
        if !self.has(n) {
            return Err(InflateError::Truncated);
        }
        let v = self.peek(n);
        self.skip(n);
        Ok(v)
    }

    fn align(&mut self) {
        let r = self.cnt & 7;
        self.buf >>= r;
        self.cnt -= r;
    }

    fn consumed(&self) -> usize {
        self.pos * 8 - self.cnt as usize
    }
}

const ROOT_BITS: u32 = 9;
const ROOT_SIZE: usize = 1 << ROOT_BITS;
const ROOT_MASK: u64 = (ROOT_SIZE as u64) - 1;

struct Huff {
    root: Vec<u32>,
    long: Vec<u32>,
    sub: Vec<u32>,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Table {
    CodeLengths,
    Symbols,
}

impl Huff {
    fn new(lengths: &[u8], table: Table) -> Result<Huff, InflateError> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            
            let slot = counts.get_mut(l as usize).ok_or(InflateError::BadCode)?;
            *slot += 1;
        }
        counts[0] = 0;
        let mut left: i32 = 1;
        let mut max_len = 0usize;
        for (len, &c) in counts.iter().enumerate().take(16).skip(1) {
            left <<= 1;
            left -= c as i32;
            if left < 0 {
                return Err(InflateError::BadCode);
            }
            if c > 0 {
                max_len = len;
            }
        }
        
        if left > 0 && max_len != 0 && (table == Table::CodeLengths || max_len != 1) {
            return Err(InflateError::BadCode);
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + counts[len];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] =
                    u16::try_from(sym).map_err(|_| InflateError::BadCode)?;
                offs[l as usize] += 1;
            }
        }
        
        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for len in 1..16 {
            code = (code + counts[len - 1] as u32) << 1;
            next_code[len] = code;
        }
        
        let mut root = vec![0u32; ROOT_SIZE];
        let mut long = vec![0u32; ROOT_SIZE];
        let mut sub_width = [0u8; ROOT_SIZE];
        let mut fill = |sym: u16, len: usize, rev: usize| {
            if len <= ROOT_BITS as usize {
                let step = 1usize << len;
                let mut i = rev;
                while i < ROOT_SIZE {
                    // This branch runs only when `len` is at most ROOT_BITS, and
                    // `sym` is already the table's 16-bit symbol.
                    root[i] = (u32::try_from(len).expect("len is at most ROOT_BITS") << 16)
                        | u32::from(sym);
                    i += step;
                }
            } else {
                // A code length is at most 15 and this branch is past
                // ROOT_BITS (9), so the excess is at most 6.
                let need = u8::try_from(len - ROOT_BITS as usize)
                    .expect("a code length is at most 15");
                if need > sub_width[rev & (ROOT_SIZE - 1)] {
                    sub_width[rev & (ROOT_SIZE - 1)] = need;
                }
            }
        };
        for (sym, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let len = l as usize;
            let c = next_code[len];
            next_code[len] += 1;
            fill(
                u16::try_from(sym).map_err(|_| InflateError::BadCode)?,
                len,
                usize::try_from(c.reverse_bits() >> (32 - u32::try_from(len).expect("a code length is at most 15")))
                    .expect("a reversed 32-bit code fits usize"),
            );
        }
        let mut sub: Vec<u32> = Vec::new();
        for p in 0..ROOT_SIZE {
            let w = sub_width[p] as u32;
            if w > 0 {
                long[p] = (w << 16) | u32::try_from(sub.len()).map_err(|_| InflateError::BadCode)?;
                sub.resize(sub.len() + (1usize << w), 0);
            }
        }
        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for len in 1..16 {
            code = (code + counts[len - 1] as u32) << 1;
            next_code[len] = code;
        }
        for (sym, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let len = l as usize;
            let c = next_code[len];
            next_code[len] += 1;
            let rev = usize::try_from(
                c.reverse_bits() >> (32 - u32::try_from(len).expect("a code length is at most 15")),
            )
            .expect("a reversed 32-bit code fits usize");
            if len <= ROOT_BITS as usize {
                continue;
            }
            let low = rev & (ROOT_SIZE - 1);
            let w = sub_width[low] as u32;
            let off = (long[low] & 0xffff) as usize;
            let need = u32::try_from(len).expect("a code length is at most 15") - ROOT_BITS;
            let step = 1usize << need;
            let end = off + (1usize << w);
            let mut i = off + (rev >> ROOT_BITS);
            while i < end {
                sub[i] = (u32::try_from(len).expect("a code length is at most 15") << 16)
                    | u32::try_from(sym).map_err(|_| InflateError::BadCode)?;
                i += step;
            }
        }
        Ok(Huff { root, long, sub, counts, symbols })
    }

    #[inline]
    fn decode(&self, b: &mut Bits) -> Result<u16, InflateError> {
        if b.has(ROOT_BITS) {
            
            let at = (b.buf & ROOT_MASK) as usize;
            let Some(&e) = self.root.get(at) else { return self.decode_slow(b) };
            let len = e >> 16;
            if len != 0 {
                b.skip(len);
                return Ok((e & 0xffff) as u16);
            }
            let Some(&lo) = self.long.get(at) else { return self.decode_slow(b) };
            if lo != 0 {
                let width = lo >> 16;
                if b.has(ROOT_BITS + width) {
                    let off = (lo & 0xffff) as usize;
                    let idx = ((b.buf >> ROOT_BITS) & ((1u64 << width) - 1)) as usize;
                    let Some(&e) = off.checked_add(idx).and_then(|i| self.sub.get(i)) else {
                        return self.decode_slow(b);
                    };
                    let len = e >> 16;
                    if len != 0 {
                        b.skip(len);
                        return Ok((e & 0xffff) as u16);
                    }
                }
            }
        }
        self.decode_slow(b)
    }

    fn decode_slow(&self, b: &mut Bits) -> Result<u16, InflateError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= b.bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(InflateError::BadCode)
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn fixed_tables() -> &'static (Huff, Huff) {
    static FIXED: std::sync::OnceLock<(Huff, Huff)> = std::sync::OnceLock::new();
    FIXED.get_or_init(|| {
        let mut litlen = [0u8; 288];
        for (i, l) in litlen.iter_mut().enumerate() {
            *l = match i {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }
        
        let dist = [5u8; 32];
        (
            Huff::new(&litlen, Table::Symbols).expect("fixed literal table"),
            Huff::new(&dist, Table::Symbols).expect("fixed distance table"),
        )
    })
}

pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    if is_zlib(data)
        && let Ok(out) = zlib_inflate(data, Some(limit)) {
            return Ok(out);
        }
    inflate_limited(data, Some(limit))
}

fn is_zlib(data: &[u8]) -> bool {
    match data {
        [cmf, flg, ..] => cmf & 0x0f == 8 && ((*cmf as u16) << 8 | *flg as u16).is_multiple_of(31),
        _ => false,
    }
}

impl InflateError {
    pub fn message(self) -> &'static str {
        match self {
            InflateError::Truncated => "compressed data is cut short",
            InflateError::BadCode => "a Huffman code is not in its own table",
            InflateError::BadBlock => "a block header or length/distance pair is not legal",
            InflateError::TooLarge => "the output passes the limit",
            InflateError::ZlibShort => "the zlib stream is shorter than a header and a checksum",
            InflateError::ZlibMethod => "the zlib header names a method that is not DEFLATE",
            InflateError::ZlibHeader => "the zlib header checksum does not match its own bytes",
            InflateError::ZlibDict => "the zlib stream needs a preset dictionary",
            InflateError::ZlibWindow => "the zlib header names a window larger than DEFLATE defines",
            InflateError::ZlibJunk => "there are bytes between the deflate data and the checksum",
            InflateError::ZlibChecksum => "the zlib checksum does not match the data it decoded",
        }
    }
}

pub fn inflate_limited(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    inflate_used(data, limit).map(|(out, _)| out)
}

pub fn inflate_used(data: &[u8], limit: Option<usize>) -> Result<(Vec<u8>, usize), InflateError> {
    let mut b = Bits::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.bits(1)?;
        let btype = b.bits(2)?;
        match btype {
            0 => {
                
                b.align();
                let len = b.bits(16)? as usize;
                let nlen = b.bits(16)? as usize;
                if len != (!nlen & 0xffff) {
                    return Err(InflateError::BadBlock);
                }
                check_limit(&out, len, limit)?;
                
                let mut left = len;
                while left > 0 && b.cnt >= 8 {
                    let byte = u8::try_from(b.peek(8)).map_err(|_| InflateError::BadBlock)?;
                    b.skip(8);
                    out.push(byte);
                    left -= 1;
                }
                if left > 0 {
                    let from = b.pos;
                    let to = from.checked_add(left).ok_or(InflateError::Truncated)?;
                    let bytes = data.get(from..to).ok_or(InflateError::Truncated)?;
                    out.extend_from_slice(bytes);
                    b.pos = to;
                }
            }
            1 | 2 => {
                let owned;
                let (lit, dist): &(Huff, Huff) = if btype == 1 {
                    fixed_tables()
                } else {
                    owned = dynamic_tables(&mut b)?;
                    &owned
                };
                loop {
                    let sym = lit.decode(&mut b)?;
                    if sym < 256 {
                        check_limit(&out, 1, limit)?;
                        // The branch above returns for every symbol of 256 or
                        // more, so this is a literal and fits a byte.
                        out.push(u8::try_from(sym).expect("sym < 256 is checked above"));
                        continue;
                    }
                    if sym == 256 {
                        break;
                    }
                    if sym > 285 {
                        return Err(InflateError::BadCode);
                    }
                    let i = (sym - 257) as usize;
                    let len = LEN_BASE[i] as usize + b.bits(LEN_EXTRA[i] as u32)? as usize;
                    let dsym = dist.decode(&mut b)? as usize;
                    if dsym >= 30 {
                        return Err(InflateError::BadBlock);
                    }
                    let d = DIST_BASE[dsym] as usize + b.bits(DIST_EXTRA[dsym] as u32)? as usize;
                    if d > out.len() {
                        return Err(InflateError::BadBlock);
                    }
                    check_limit(&out, len, limit)?;
                    
                    let start = out.len() - d;
                    let mut done = 0;
                    let mut step = d;
                    while done < len {
                        let piece = if step < len - done { step } else { len - done };
                        out.extend_from_within(start..start + piece);
                        done += piece;
                        step = done;
                    }
                }
            }
            _ => return Err(InflateError::BadBlock),
        }
        if last == 1 {
            return Ok((out, b.consumed().div_ceil(8)));
        }
    }
}

fn check_limit(out: &[u8], add: usize, limit: Option<usize>) -> Result<(), InflateError> {
    if let Some(max) = limit
        && out.len().saturating_add(add) > max {
            return Err(InflateError::TooLarge);
        }
    Ok(())
}

fn dynamic_tables(b: &mut Bits) -> Result<(Huff, Huff), InflateError> {
    let hlit = b.bits(5)? as usize + 257;
    let hdist = b.bits(5)? as usize + 1;
    let hclen = b.bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(InflateError::BadBlock);
    }
    let mut clen = [0u8; 19];
    for &idx in CLEN_ORDER.iter().take(hclen) {
        clen[idx] = u8::try_from(b.bits(3)?).map_err(|_| InflateError::BadBlock)?;
    }
    let clh = Huff::new(&clen, Table::CodeLengths)?;
    let mut lengths = vec![0u8; hlit + hdist];
    let mut i = 0;
    while i < lengths.len() {
        let sym = clh.decode(b)?;
        match sym {
            0..=15 => {
                lengths[i] = u8::try_from(sym).map_err(|_| InflateError::BadCode)?;
                i += 1;
            }
            16 => {
                if i == 0 {
                    return Err(InflateError::BadBlock);
                }
                let prev = lengths[i - 1];
                let rep = 3 + b.bits(2)? as usize;
                if i + rep > lengths.len() {
                    return Err(InflateError::BadBlock);
                }
                for _ in 0..rep {
                    lengths[i] = prev;
                    i += 1;
                }
            }
            17 | 18 => {
                let rep = if sym == 17 { 3 + b.bits(3)? as usize } else { 11 + b.bits(7)? as usize };
                if i + rep > lengths.len() {
                    return Err(InflateError::BadBlock);
                }
                i += rep;
            }
            _ => return Err(InflateError::BadCode),
        }
    }
    if lengths[256] == 0 {
        return Err(InflateError::BadBlock);
    }
    let lit = Huff::new(&lengths[..hlit], Table::Symbols)?;
    let dist = Huff::new(&lengths[hlit..], Table::Symbols)?;
    Ok((lit, dist))
}

#[derive(Clone, Copy, Debug)]
pub struct Adler32 {
    a: u32,
    b: u32,
}

impl Adler32 {
    
    pub const fn new() -> Self {
        Adler32 { a: 1, b: 0 }
    }

    pub fn write(&mut self, data: &[u8]) {
        const MOD: u64 = 65521;
        const RUN: usize = 4096;
        let mut a = self.a as u64;
        let mut b = self.b as u64;
        for chunk in data.chunks(RUN) {
            let mut groups = chunk.chunks_exact(16);
            for g in &mut groups {
                let mut s1: u64 = 0;
                let mut s2: u64 = 0;
                
                for (k, &byte) in g.iter().enumerate() {
                    s1 += byte as u64;
                    s2 += (16 - k as u64) * byte as u64;
                }
                b += 16 * a + s2;
                a += s1;
            }
            for &byte in groups.remainder() {
                a += byte as u64;
                b += a;
            }
            a %= MOD;
            b %= MOD;
        }
        // Both are reduced modulo 65521 a few lines above.
        self.a = u32::try_from(a).expect("a is reduced modulo 65521");
        self.b = u32::try_from(b).expect("b is reduced modulo 65521");
    }

    pub fn finish(&self) -> u32 {
        (self.b << 16) | self.a
    }
}

impl Default for Adler32 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn adler32(data: &[u8]) -> u32 {
    let mut sum = Adler32::new();
    sum.write(data);
    sum.finish()
}

pub fn zlib_inflate(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    if data.len() < 6 {
        return Err(InflateError::ZlibShort);
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0f != 8 {
        return Err(InflateError::ZlibMethod);
    }
    if !((cmf as u32) * 256 + flg as u32).is_multiple_of(31) {
        return Err(InflateError::ZlibHeader);
    }
    if flg & 0x20 != 0 {
        return Err(InflateError::ZlibDict);
    }
    
    if cmf >> 4 > 7 {
        return Err(InflateError::ZlibWindow);
    }
    let body = &data[2..data.len() - 4];
    let (out, used) = inflate_used(body, limit)?;
    
    if used != body.len() {
        return Err(InflateError::ZlibJunk);
    }
    let want = u32::from_be_bytes([data[data.len() - 4], data[data.len() - 3], data[data.len() - 2], data[data.len() - 1]]);
    if adler32(&out) != want {
        return Err(InflateError::ZlibChecksum);
    }
    Ok(out)
}

pub fn flate_decode(data: &[u8], limit: Option<usize>) -> Result<Vec<u8>, InflateError> {
    match zlib_inflate(data, limit) {
        Ok(v) => Ok(v),
        Err(zlib_err) => match inflate_limited(data, limit) {
            Ok(v) => Ok(v),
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

#[cfg(test)]
mod limits_that_the_callers_cannot_break {
    use super::*;

    /// Thirty-two bits is the widest peek, and it returns every bit of the mask.
    #[test]
    fn a_peek_reads_at_most_thirty_two_bits() {
        let mut b = Bits::new(&[0xffu8; 16]);
        b.refill();
        assert_eq!(b.peek(32), u32::MAX);
    }

    /// Past thirty-two the mask would not fit a `u32`, so it is refused by name.
    #[test]
    #[should_panic(expected = "a peek reads at most 32 bits")]
    fn a_peek_past_thirty_two_bits_is_refused() {
        let b = Bits::new(&[0xffu8; 16]);
        let _ = b.peek(33);
    }
}
