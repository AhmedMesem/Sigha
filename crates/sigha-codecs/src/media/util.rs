use std::fmt;

#[derive(Debug)]
pub struct MediaError(pub String);
impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
}
impl std::error::Error for MediaError {}

/// A length past a container's 32-bit size field is refused where the field is
/// written, and the sentence it was refused with is the one the caller sees.
impl From<sigha_base::size::Size32Error> for MediaError {
    fn from(e: sigha_base::size::Size32Error) -> MediaError {
        MediaError(format!("media: {e}"))
    }
}
pub type Result<T> = std::result::Result<T, MediaError>;
pub fn err<T>(s: impl Into<String>) -> Result<T> { Err(MediaError(s.into())) }

const fn crc8_table() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut k = 0;
        while k < 8 { c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 }; k += 1; }
        t[i] = c; i += 1;
    }
    t
}
const fn crc16_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut k = 0;
        while k < 8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 }; k += 1; }
        t[i] = c; i += 1;
    }
    t
}
static CRC8: [u8; 256] = crc8_table();
static CRC16: [u16; 256] = crc16_table();
pub fn crc8(d: &[u8]) -> u8 { d.iter().fold(0u8, |c, &b| CRC8[(c ^ b) as usize]) }
pub fn crc16(d: &[u8]) -> u16 { d.iter().fold(0u16, |c, &b| (c << 8) ^ CRC16[((c >> 8) as u8 ^ b) as usize]) }

pub struct Md5 { s: [u32; 4], buf: Vec<u8>, len: u64 }
const MD5_S: [u32; 64] = [7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,5,9,14,20,5,9,14,20,5,9,14,20,5,9,14,20,
    4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21];
fn md5_k() -> [u32; 64] {
    let mut k = [0u32; 64];
    for (i, slot) in k.iter_mut().enumerate() { *slot = ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32; }
    k
}
impl Md5 {
    pub fn new() -> Self { Md5 { s: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], buf: Vec::with_capacity(128), len: 0 } }
    fn block(s: &mut [u32; 4], k: &[u32; 64], b: &[u8]) {
        let mut m = [0u32; 16];
        for i in 0..16 { m[i] = u32::from_le_bytes([b[4*i], b[4*i+1], b[4*i+2], b[4*i+3]]); }
        let [mut a, mut bb, mut c, mut d] = *s;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((bb & c) | (!bb & d), i),
                1 => ((d & bb) | (!d & c), (5 * i + 1) % 16),
                2 => (bb ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (bb | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d; d = c; c = bb;
            bb = bb.wrapping_add(f2.rotate_left(MD5_S[i]));
        }
        s[0] = s[0].wrapping_add(a); s[1] = s[1].wrapping_add(bb);
        s[2] = s[2].wrapping_add(c); s[3] = s[3].wrapping_add(d);
    }
    pub fn update(&mut self, data: &[u8]) {
        self.len += data.len() as u64;
        let k = md5_k();
        self.buf.extend_from_slice(data);
        let n = self.buf.len() / 64 * 64;
        for ch in self.buf[..n].chunks(64) { Self::block(&mut self.s, &k, ch); }
        self.buf.drain(..n);
    }
    pub fn finish(mut self) -> [u8; 16] {
        let bits = self.len.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        while (self.buf.len() + pad.len()) % 64 != 56 { pad.push(0); }
        pad.extend_from_slice(&bits.to_le_bytes());
        let k = md5_k();
        self.buf.extend_from_slice(&pad);
        let buf = std::mem::take(&mut self.buf);
        for ch in buf.chunks(64) { Self::block(&mut self.s, &k, ch); }
        let mut out = [0u8; 16];
        for i in 0..4 { out[4*i..4*i+4].copy_from_slice(&self.s[i].to_le_bytes()); }
        out
    }
}

impl Default for Md5 {
    fn default() -> Self {
        Self::new()
    }
}


/// What a container told us that changes what this reader can promise about
/// the file, without stopping it from reading. The route turns these into the
/// warnings the document side already uses; the codec crates cannot name that
/// type, so the fact travels as data and is translated once, at the route.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackNote {
    /// Bytes at the end of the file, too few to make a whole packet.
    TrailingBytes(usize),
    /// Entries the container lists that this reader does not use.
    Skipped(usize),
}

/// The notes a container's own counts amount to, in the order worth telling:
/// what was left out first, then what the file is missing at the end.
pub fn container_notes(skipped: usize, trailing: usize) -> Vec<TrackNote> {
    let mut v = Vec::new();
    if skipped > 0 {
        v.push(TrackNote::Skipped(skipped));
    }
    if trailing > 0 {
        v.push(TrackNote::TrailingBytes(trailing));
    }
    v
}


pub struct BitWriter { pub out: Vec<u8>, acc: u64, n: u32 }
impl BitWriter {
    pub fn new() -> Self { BitWriter { out: Vec::new(), acc: 0, n: 0 } }
    #[inline]
    pub fn put(&mut self, v: u64, bits: u32) {
        sigha_guardmax::note(sigha_guardmax::BITWRITER_BITS, u64::from(bits));
        debug_assert!(bits <= 32 || bits <= 64);
        if bits == 0 { return; }
        if bits > 32 { self.put(v >> 32, bits - 32); self.put(v & 0xffff_ffff, 32); return; }
        let v = v & ((1u64 << bits) - 1);
        self.acc = (self.acc << bits) | v;
        self.n += bits;
        while self.n >= 8 { self.n -= 8; self.out.push((self.acc >> self.n) as u8); }
        self.acc &= (1u64 << self.n) - 1;
    }
    pub fn put_signed(&mut self, v: i64, bits: u32) { self.put(v as u64, bits) }
    pub fn unary_zeros(&mut self, q: u32) { 
        let mut q = q;
        while q >= 32 { self.put(0, 32); q -= 32; }
        self.put(1, q + 1);
    }
    pub fn align(&mut self) { if self.n > 0 { let pad = 8 - self.n; self.put(0, pad); } }
    pub fn bit_len(&self) -> usize { self.out.len() * 8 + self.n as usize }
    
    pub fn reset(&mut self) { self.out.clear(); self.acc = 0; self.n = 0; }
}

impl Default for BitWriter {
    fn default() -> Self {
        Self::new()
    }
}

const fn crc16_slice_tables() -> [[u16; 256]; 8] {
    let mut t = [[0u16; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut k = 0;
        while k < 8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 }; k += 1; }
        t[0][i] = c;
        i += 1;
    }
    let mut j = 1;
    while j < 8 {
        let mut i = 0;
        while i < 256 {
            let p = t[j - 1][i];
            t[j][i] = (p << 8) ^ t[0][(p >> 8) as usize];
            i += 1;
        }
        j += 1;
    }
    t
}
static CRC16S: [[u16; 256]; 8] = crc16_slice_tables();

pub fn crc16_8(d: &[u8]) -> u16 {
    let mut c: u16 = 0;
    let mut i = 0;
    while i + 8 <= d.len() {
        let w = u64::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3], d[i + 4], d[i + 5], d[i + 6], d[i + 7]]);
        let t = c ^ ((w >> 48) as u16);
        c = CRC16S[7][(t >> 8) as usize]
            ^ CRC16S[6][(t & 0xff) as usize]
            ^ CRC16S[5][((w >> 40) & 0xff) as usize]
            ^ CRC16S[4][((w >> 32) & 0xff) as usize]
            ^ CRC16S[3][((w >> 24) & 0xff) as usize]
            ^ CRC16S[2][((w >> 16) & 0xff) as usize]
            ^ CRC16S[1][((w >> 8) & 0xff) as usize]
            ^ CRC16S[0][(w & 0xff) as usize];
        i += 8;
    }
    while i < d.len() { c = (c << 8) ^ CRC16[((c >> 8) as u8 ^ d[i]) as usize]; i += 1; }
    c
}

#[cfg(test)]
mod container_note_tests {
    use super::*;

    #[test]
    fn a_container_with_nothing_to_report_has_no_notes() {
        assert!(container_notes(0, 0).is_empty());
    }

    #[test]
    fn what_was_left_out_is_said_before_what_the_end_is_missing() {
        let notes = container_notes(2, 40);
        assert_eq!(
            notes,
            vec![TrackNote::Skipped(2), TrackNote::TrailingBytes(40)]
        );
        assert_eq!(notes[0], TrackNote::Skipped(2));
        assert_eq!(notes[1], TrackNote::TrailingBytes(40));
    }
}
