//! DEFLATE (RFC 1951) and zlib (RFC 1950) decompression.
//!
//! No dependencies, no unsafe. Every malformed stream this crate can meet ends
//! as a named [`InflateError`]: the decoder does not panic, does not hang, and
//! does not write past the caller's limit. That last one is the point of the
//! limit: a deflate stream carries no output size, so the only bound on what a
//! hostile file can make us allocate is the one the caller states.
//!
//! The [`enc`] module is a small encoder (stored blocks, and fixed-Huffman
//! blocks with greedy matching). It exists so the decoder can be driven from
//! this side too, which is what `tests/roundtrip.rs` does.
//!
//! ## There is a second DEFLATE in this tree
//!
//! `sigha_base::deflate` is a second implementation - 2,123 lines: `inflate`
//! 755, `zlib` 680, `enc` 626, `crc` 62 - and `sigha-formats` reads ZIP and PDF
//! through it, so both are live.
//!
//! The two decoders agree on everything they have been compared on: 79 inputs
//! (28 fixtures and 51 real PDF and PNG files) across four encode-then-decode
//! paths, 1,672 single-bit flips on the zlib path, and the 28 fixtures decoded
//! as streams - no differing bytes and no differing accept-or-refuse decision.
//!
//! They do not agree on compression, and that is why this crate cannot simply
//! replace the other one. On the same 1,122,747 bytes:
//!
//! | encoder | bytes out | against the input |
//! |---|---|---|
//! | `sigha_base::deflate::enc::deflate` | 875,441 | -22.0% |
//! | this crate's `enc::fixed` | 941,116 | -16.2% |
//! | this crate's `enc::stored` | 1,123,162 | +0.04% |
//!
//! Moving the decoder here is safe. Moving the writer here is a six-point
//! regression until this crate carries the other one's encoder and its zlib
//! wrapper. Anyone removing `sigha_base::deflate` as "the duplicate" has to
//! move all 2,123 lines, not the 755 in `inflate.rs`.
//!
//! One of the differences is a contract rather than a disagreement:
//! `sigha_base`'s `inflate` sniffs a zlib header and decodes it, while this
//! crate's `inflate` is raw and refuses one. Thirteen of the fixtures land in
//! exactly that gap. A move should make the choice an argument - `inflate_raw`
//! and `inflate_zlib`, or a `Format` parameter - rather than something the
//! first two bytes decide.

#![forbid(unsafe_code)]

pub mod enc;

use core::fmt;

/// Longest Huffman code DEFLATE allows.
const MAX_CODE_BITS: usize = 15;

/// Length of the length code table (codes 257..=285).
const LENGTH_CODES: usize = 29;

/// Distance codes 0..=29.
const DISTANCE_CODES: usize = 30;

const LENGTH_BASE: [u16; LENGTH_CODES] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

const LENGTH_EXTRA: [u8; LENGTH_CODES] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

const DISTANCE_BASE: [u16; DISTANCE_CODES] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

const DISTANCE_EXTRA: [u8; DISTANCE_CODES] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// The order the code-length code lengths are written in.
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// Everything that can go wrong, named once, so a test can pin which one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflateError {
    /// The stream ended in the middle of a field.
    UnexpectedEnd,
    /// BTYPE was 3, which DEFLATE leaves undefined.
    BadBlockType(u8),
    /// A stored block's LEN and its one's complement do not agree.
    StoredLengthMismatch { len: u16, nlen: u16 },
    /// A Huffman code was built from more codes than its lengths can hold.
    OverSubscribedCode,
    /// A Huffman code has room for codes it never defines, with more than one symbol in it.
    IncompleteCode,
    /// No bit sequence matches any code in the table.
    BadHuffmanCode,
    /// A code length above 15, or a symbol the code-length code cannot mean.
    BadCodeLength(u8),
    /// A repeat (16/17/18) ran past the end of the length table.
    TooManyCodeLengths,
    /// Code 16 with nothing to repeat.
    RepeatWithNoPrevious,
    /// The literal/length code never defines end-of-block (256).
    NoEndOfBlockCode,
    /// Length code 286 or 287, which DEFLATE does not define.
    BadLengthCode(u16),
    /// Distance code 30 or 31, which DEFLATE does not define.
    BadDistanceCode(u16),
    /// A match reaching further back than anything produced so far.
    DistanceTooFar { distance: usize, produced: usize },
    /// The output would pass the limit the caller set.
    LimitExceeded { limit: usize, needed: usize },
    /// zlib: the first byte does not say DEFLATE with a legal window.
    NotDeflate(u8),
    /// zlib: CINFO above 7 (window larger than 32 KiB).
    BadWindowSize(u8),
    /// zlib: (CMF << 8 | FLG) is not a multiple of 31.
    BadZlibCheck,
    /// zlib: FDICT set. We do not take preset dictionaries.
    PresetDictionary,
    /// zlib: the Adler-32 in the trailer is not the Adler-32 of the output.
    BadAdler { found: u32, want: u32 },
}

impl InflateError {
    /// The variant name, as the fixture manifest spells it.
    pub fn name(self) -> &'static str {
        match self {
            InflateError::UnexpectedEnd => "UnexpectedEnd",
            InflateError::BadBlockType(_) => "BadBlockType",
            InflateError::StoredLengthMismatch { .. } => "StoredLengthMismatch",
            InflateError::OverSubscribedCode => "OverSubscribedCode",
            InflateError::IncompleteCode => "IncompleteCode",
            InflateError::BadHuffmanCode => "BadHuffmanCode",
            InflateError::BadCodeLength(_) => "BadCodeLength",
            InflateError::TooManyCodeLengths => "TooManyCodeLengths",
            InflateError::RepeatWithNoPrevious => "RepeatWithNoPrevious",
            InflateError::NoEndOfBlockCode => "NoEndOfBlockCode",
            InflateError::BadLengthCode(_) => "BadLengthCode",
            InflateError::BadDistanceCode(_) => "BadDistanceCode",
            InflateError::DistanceTooFar { .. } => "DistanceTooFar",
            InflateError::LimitExceeded { .. } => "LimitExceeded",
            InflateError::NotDeflate(_) => "NotDeflate",
            InflateError::BadWindowSize(_) => "BadWindowSize",
            InflateError::BadZlibCheck => "BadZlibCheck",
            InflateError::PresetDictionary => "PresetDictionary",
            InflateError::BadAdler { .. } => "BadAdler",
        }
    }
}

impl fmt::Display for InflateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InflateError::UnexpectedEnd => f.write_str("the stream ended inside a field"),
            InflateError::BadBlockType(t) => write!(f, "block type {t} is not defined"),
            InflateError::StoredLengthMismatch { len, nlen } => {
                write!(f, "stored block says len {len} and nlen {nlen}, which is not its complement")
            }
            InflateError::OverSubscribedCode => f.write_str("a Huffman code is over-subscribed"),
            InflateError::IncompleteCode => f.write_str("a Huffman code is incomplete"),
            InflateError::BadHuffmanCode => f.write_str("no code matches the bits read"),
            InflateError::BadCodeLength(l) => write!(f, "code length {l} is not usable"),
            InflateError::TooManyCodeLengths => f.write_str("a repeat ran past the length table"),
            InflateError::RepeatWithNoPrevious => f.write_str("a repeat came before any length"),
            InflateError::NoEndOfBlockCode => f.write_str("the block never defines end-of-block"),
            InflateError::BadLengthCode(c) => write!(f, "length code {c} is not defined"),
            InflateError::BadDistanceCode(c) => write!(f, "distance code {c} is not defined"),
            InflateError::DistanceTooFar { distance, produced } => {
                write!(f, "match reaches {distance} bytes back with {produced} produced")
            }
            InflateError::LimitExceeded { limit, needed } => {
                write!(f, "output would reach {needed} bytes, past the limit of {limit}")
            }
            InflateError::NotDeflate(cmf) => write!(f, "first byte {cmf:#04x} does not say DEFLATE"),
            InflateError::BadWindowSize(cmf) => write!(f, "window size in {cmf:#04x} is above 32 KiB"),
            InflateError::BadZlibCheck => f.write_str("the zlib header does not check"),
            InflateError::PresetDictionary => f.write_str("the stream wants a preset dictionary"),
            InflateError::BadAdler { found, want } => {
                write!(f, "Adler-32 is {found:#010x}, the output's is {want:#010x}")
            }
        }
    }
}

impl std::error::Error for InflateError {}

/// Bits come out of a DEFLATE stream least-significant first, except Huffman
/// codes, which are packed most-significant first. Both live here; the decoder
/// below takes one bit at a time for codes.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u32,
    held: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0, buf: 0, held: 0 }
    }

    fn need(&mut self, k: u32) -> Result<(), InflateError> {
        while self.held < k {
            let byte = *self.data.get(self.pos).ok_or(InflateError::UnexpectedEnd)?;
            self.buf |= (byte as u32) << self.held;
            self.pos += 1;
            self.held += 8;
        }
        Ok(())
    }

    fn take(&mut self, k: u32) -> Result<u32, InflateError> {
        if k == 0 {
            return Ok(0);
        }
        self.need(k)?;
        let v = self.buf & ((1u32 << k) - 1);
        self.buf >>= k;
        self.held -= k;
        Ok(v)
    }

    fn take_bit(&mut self) -> Result<u32, InflateError> {
        self.take(1)
    }

    /// Drop the bits of a partly read byte, as a stored block requires.
    fn align(&mut self) {
        let drop = self.held % 8;
        self.buf >>= drop;
        self.held -= drop;
    }

    /// The offset of the next unread byte.
    fn byte_pos(&self) -> usize {
        self.pos - (self.held / 8) as usize
    }
}

/// A canonical Huffman code, decoded one bit at a time.
pub struct Huff {
    counts: [u16; MAX_CODE_BITS + 1],
    symbols: Vec<u16>,
    /// A code with one symbol of length one: every bit sequence means it.
    single: Option<u16>,
}

impl Huff {
    fn new(lengths: &[u8]) -> Result<Huff, InflateError> {
        let mut counts = [0u16; MAX_CODE_BITS + 1];
        for &l in lengths {
            sigha_guardmax::law!(limits, format, "RFC 1951 bounds a code length at 15 bits");
            if l as usize > MAX_CODE_BITS {
                return Err(InflateError::BadCodeLength(l));
            }
            if l != 0 {
                counts[l as usize] += 1;
            }
        }
        let used: usize = counts.iter().map(|&c| c as usize).sum();
        let mut left: i32 = 1;
        for &c in counts.iter().take(MAX_CODE_BITS + 1).skip(1) {
            left <<= 1;
            left -= c as i32;
            if left < 0 {
                return Err(InflateError::OverSubscribedCode);
            }
        }
        if used == 0 {
            // A block of literals only: the distance code is defined as empty
            // and never used. Legal, and decoding it is an error if it happens.
            return Ok(Huff { counts, symbols: Vec::new(), single: None });
        }
        if left > 0 && !(used == 1 && counts[1] == 1) {
            return Err(InflateError::IncompleteCode);
        }
        let mut next = [0u16; MAX_CODE_BITS + 1];
        let mut run = 0u16;
        for len in 1..=MAX_CODE_BITS {
            next[len] = run;
            run += counts[len];
        }
        let mut symbols = vec![0u16; used];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                let slot = &mut next[l as usize];
                symbols[*slot as usize] = sym as u16;
                *slot += 1;
            }
        }
        let single = if used == 1 { Some(symbols[0]) } else { None };
        Ok(Huff { counts, symbols, single })
    }

    fn decode(&self, bits: &mut Bits<'_>) -> Result<u16, InflateError> {
        if let Some(sym) = self.single {
            bits.take_bit()?;
            return Ok(sym);
        }
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=MAX_CODE_BITS {
            code |= bits.take_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                let at = (index + (code - first)) as usize;
                return self.symbols.get(at).copied().ok_or(InflateError::IncompleteCode);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(InflateError::BadHuffmanCode)
    }
}

/// The fixed code of RFC 1951 3.2.6: 288 literal/length codes and 32 distance
/// codes, five bits each. Codes 286, 287 and distance codes 30, 31 are in the
/// table and are invalid when they come up, which the block decoder says.
fn fixed_tables() -> Result<(Huff, Huff), InflateError> {
    let mut lit = [0u8; 288];
    for (sym, slot) in lit.iter_mut().enumerate() {
        *slot = match sym {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist = [5u8; 32];
    Ok((Huff::new(&lit)?, Huff::new(&dist)?))
}

fn dynamic_tables(bits: &mut Bits<'_>) -> Result<(Huff, Huff), InflateError> {
    let lit_count = bits.take(5)? as usize + 257;
    let dist_count = bits.take(5)? as usize + 1;
    let clen_count = bits.take(4)? as usize + 4;
    let mut clen = [0u8; 19];
    for &slot in CODE_LENGTH_ORDER.iter().take(clen_count) {
        clen[slot] = bits.take(3)? as u8;
    }
    let code_lengths = Huff::new(&clen)?;
    let total = lit_count + dist_count;
    let mut lens = vec![0u8; total];
    let mut i = 0;
    while i < total {
        match code_lengths.decode(bits)? {
            sym @ 0..=15 => {
                lens[i] = sym as u8;
                i += 1;
            }
            16 => {
                let prev = match i {
                    0 => return Err(InflateError::RepeatWithNoPrevious),
                    _ => lens[i - 1],
                };
                let repeat = 3 + bits.take(2)? as usize;
                if i + repeat > total {
                    return Err(InflateError::TooManyCodeLengths);
                }
                for _ in 0..repeat {
                    lens[i] = prev;
                    i += 1;
                }
            }
            sym @ (17 | 18) => {
                let repeat = if sym == 17 {
                    3 + bits.take(3)? as usize
                } else {
                    11 + bits.take(7)? as usize
                };
                if i + repeat > total {
                    return Err(InflateError::TooManyCodeLengths);
                }
                i += repeat;
            }
            other => return Err(InflateError::BadCodeLength(other as u8)),
        }
    }
    if lens.get(256).copied().unwrap_or(0) == 0 {
        return Err(InflateError::NoEndOfBlockCode);
    }
    let lit = Huff::new(&lens[..lit_count])?;
    let dist = Huff::new(&lens[lit_count..])?;
    Ok((lit, dist))
}

fn push_byte(out: &mut Vec<u8>, byte: u8, limit: usize) -> Result<(), InflateError> {
    if out.len() >= limit {
        return Err(InflateError::LimitExceeded { limit, needed: out.len() + 1 });
    }
    out.push(byte);
    Ok(())
}

fn stored_block(bits: &mut Bits<'_>, out: &mut Vec<u8>, limit: usize) -> Result<(), InflateError> {
    bits.align();
    let len = bits.take(16)? as usize;
    let nlen = bits.take(16)? as usize;
    if len != (!nlen & 0xffff) {
        return Err(InflateError::StoredLengthMismatch { len: len as u16, nlen: nlen as u16 });
    }
    if out.len() + len > limit {
        return Err(InflateError::LimitExceeded { limit, needed: out.len() + len });
    }
    let start = bits.byte_pos();
    let bytes = bits.data.get(start..start + len).ok_or(InflateError::UnexpectedEnd)?;
    out.extend_from_slice(bytes);
    bits.pos = start + len;
    bits.buf = 0;
    bits.held = 0;
    Ok(())
}

fn codes_block(
    bits: &mut Bits<'_>,
    out: &mut Vec<u8>,
    limit: usize,
    lit: &Huff,
    dist: &Huff,
) -> Result<(), InflateError> {
    loop {
        let sym = lit.decode(bits)?;
        sigha_guardmax::law!(limits, format, "RFC 1951 splits the literal/length alphabet at 256");
        if sym < 256 {
            push_byte(out, sym as u8, limit)?;
            continue;
        }
        if sym == 256 {
            return Ok(());
        }
        let index = (sym - 257) as usize;
        if index >= LENGTH_CODES {
            return Err(InflateError::BadLengthCode(sym));
        }
        let length = LENGTH_BASE[index] as usize + bits.take(LENGTH_EXTRA[index] as u32)? as usize;
        let dsym = dist.decode(bits)? as usize;
        if dsym >= DISTANCE_CODES {
            return Err(InflateError::BadDistanceCode(dsym as u16));
        }
        let distance = DISTANCE_BASE[dsym] as usize + bits.take(DISTANCE_EXTRA[dsym] as u32)? as usize;
        if distance > out.len() {
            return Err(InflateError::DistanceTooFar { distance, produced: out.len() });
        }
        if out.len() + length > limit {
            return Err(InflateError::LimitExceeded { limit, needed: out.len() + length });
        }
        // Overlapping copies are how DEFLATE encodes runs, so this has to read
        // the bytes it is writing.
        let start = out.len() - distance;
        for i in 0..length {
            let byte = out[start + i];
            out.push(byte);
        }
    }
}

/// Raw DEFLATE (no zlib wrapper), refusing to produce more than `limit` bytes.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    inflate_used(data, limit).map(|(out, _)| out)
}

/// Raw DEFLATE, returning the output and how many input bytes it took.
///
/// The count is where the stream stopped, which is what a container needs to
/// find whatever follows it.
pub fn inflate_used(data: &[u8], limit: usize) -> Result<(Vec<u8>, usize), InflateError> {
    let mut bits = Bits::new(data);
    let mut out = Vec::new();
    loop {
        let last = bits.take_bit()? == 1;
        match bits.take(2)? {
            0 => stored_block(&mut bits, &mut out, limit)?,
            1 => {
                let (lit, dist) = fixed_tables()?;
                codes_block(&mut bits, &mut out, limit, &lit, &dist)?;
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut bits)?;
                codes_block(&mut bits, &mut out, limit, &lit, &dist)?;
            }
            other => return Err(InflateError::BadBlockType(other as u8)),
        }
        if last {
            return Ok((out, bits.byte_pos()));
        }
    }
}

/// Adler-32 (RFC 1950).
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    const NMAX: usize = 5552;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in data.chunks(NMAX) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

/// zlib (RFC 1950) around raw DEFLATE, Adler-32 checked.
pub fn zlib_inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    let head = data.get(0..2).ok_or(InflateError::UnexpectedEnd)?;
    let (cmf, flg) = (head[0], head[1]);
    if cmf & 0x0f != 8 {
        return Err(InflateError::NotDeflate(cmf));
    }
    if cmf >> 4 > 7 {
        return Err(InflateError::BadWindowSize(cmf));
    }
    if !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) {
        return Err(InflateError::BadZlibCheck);
    }
    if flg & 0x20 != 0 {
        return Err(InflateError::PresetDictionary);
    }
    let body = &data[2..];
    let (out, used) = inflate_used(body, limit)?;
    let trailer = body.get(used..used + 4).ok_or(InflateError::UnexpectedEnd)?;
    let want = u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let found = adler32(&out);
    if found != want {
        return Err(InflateError::BadAdler { found, want });
    }
    Ok(out)
}

/// Whatever the first two bytes say it is: a zlib stream, or raw DEFLATE.
pub fn inflate_any(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    let looks_zlib = match data.get(0..2) {
        Some(&[cmf, flg]) => cmf & 0x0f == 8 && cmf >> 4 <= 7 && ((cmf as u16) << 8 | flg as u16).is_multiple_of(31),
        _ => false,
    };
    if looks_zlib {
        zlib_inflate(data, limit)
    } else {
        inflate(data, limit)
    }
}
