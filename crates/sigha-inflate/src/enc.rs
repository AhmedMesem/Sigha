//! A small DEFLATE encoder: stored blocks, and fixed-Huffman blocks with
//! greedy matching.
//!
//! This is not a compressor to ship. It is the other half of the decoder's own
//! proof: with an encoder in the crate, `tests/roundtrip.rs` can drive the
//! decoder with streams it did not get from anywhere else, at every length the
//! match and literal paths can take. The frozen fixtures cover what this
//! encoder never emits (dynamic Huffman blocks), and a one-off check against an
//! independent decoder confirmed the fixed-Huffman output is spec-shaped.

use crate::adler32;

/// How far back a match may reach (RFC 1951).
const MAX_DISTANCE: usize = 32768;

/// Longest match a length code can express.
const MAX_MATCH: usize = 258;

const HASH_BITS: u32 = 15;

struct BitW {
    out: Vec<u8>,
    buf: u64,
    held: u32,
}

impl BitW {
    fn new() -> Self {
        BitW { out: Vec::new(), buf: 0, held: 0 }
    }

    /// Write `n` bits of `v`, least-significant bit first.
    fn bits(&mut self, v: u32, n: u32) {
        sigha_guardmax::law!(limits, untestable, "no test of `sigha-inflate` reaches bits (proved by moving the limit)");
        debug_assert!(n <= 24);
        self.buf |= ((v as u64) & ((1u64 << n) - 1)) << self.held;
        self.held += n;
        while self.held >= 8 {
            self.out.push(self.buf as u8);
            self.buf >>= 8;
            self.held -= 8;
        }
    }

    /// Write a Huffman code, which goes out most-significant bit first.
    fn code(&mut self, v: u32, n: u32) {
        let mut reversed = 0u32;
        for i in 0..n {
            reversed |= ((v >> i) & 1) << (n - 1 - i);
        }
        self.bits(reversed, n);
    }

    fn align(&mut self) {
        let pad = (8 - self.held % 8) % 8;
        if pad != 0 {
            self.bits(0, pad);
        }
    }

    /// Copy bytes that are already byte-aligned.
    fn bytes(&mut self, data: &[u8]) {
        debug_assert_eq!(self.held, 0);
        self.out.extend_from_slice(data);
    }

    fn finish(mut self) -> Vec<u8> {
        self.align();
        self.out
    }
}

fn hash3(data: &[u8], at: usize) -> usize {
    let h = ((data[at] as u32) << 10) ^ ((data[at + 1] as u32) << 5) ^ (data[at + 2] as u32);
    (h & ((1 << HASH_BITS) - 1)) as usize
}

fn length_code(len: usize) -> (u16, u32, u32) {
    for index in 0..crate::LENGTH_CODES {
        let base = crate::LENGTH_BASE[index] as usize;
        let next = match index + 1 {
            n if n < crate::LENGTH_CODES => crate::LENGTH_BASE[n] as usize,
            _ => MAX_MATCH + 1,
        };
        if len >= base && len < next {
            return (
                257 + index as u16,
                (len - base) as u32,
                crate::LENGTH_EXTRA[index] as u32,
            );
        }
    }
    // Only reachable for a length outside 3..=258, which the caller prevents.
    (257, 0, 0)
}

fn distance_code(dist: usize) -> (u16, u32, u32) {
    for index in 0..crate::DISTANCE_CODES {
        let base = crate::DISTANCE_BASE[index] as usize;
        let next = match index + 1 {
            n if n < crate::DISTANCE_CODES => crate::DISTANCE_BASE[n] as usize,
            _ => MAX_DISTANCE + 1,
        };
        if dist >= base && dist < next {
            return (index as u16, (dist - base) as u32, crate::DISTANCE_EXTRA[index] as u32);
        }
    }
    (0, 0, 0)
}

fn fixed_symbol(w: &mut BitW, sym: u16) {
    match sym {
        0..=143 => w.code(0x30 + sym as u32, 8),
        144..=255 => w.code(0x190 + (sym as u32 - 144), 9),
        256..=279 => w.code(sym as u32 - 256, 7),
        _ => w.code(0xC0 + (sym as u32 - 280), 8),
    }
}

/// Raw DEFLATE made of stored blocks only. Correct by construction, and the
/// path a decoder must get right before it can trust its Huffman tables.
pub fn stored(data: &[u8]) -> Vec<u8> {
    let mut w = BitW::new();
    if data.is_empty() {
        w.bits(1, 1);
        w.bits(0, 2);
        w.align();
        w.bits(0, 16);
        w.bits(0xffff, 16);
        return w.finish();
    }
    let mut at = 0;
    loop {
        let take = (data.len() - at).min(65535);
        let last = at + take == data.len();
        w.bits(last as u32, 1);
        w.bits(0, 2);
        w.align();
        w.bits(take as u32, 16);
        w.bits(!(take as u32) & 0xffff, 16);
        w.bytes(&data[at..at + take]);
        at += take;
        if last {
            return w.finish();
        }
    }
}

/// Raw DEFLATE as one fixed-Huffman block, with greedy LZ77 matching.
pub fn fixed(data: &[u8]) -> Vec<u8> {
    let mut w = BitW::new();
    w.bits(1, 1);
    w.bits(1, 2);
    let mut head = vec![usize::MAX; 1 << HASH_BITS];
    let mut at = 0;
    while at < data.len() {
        let mut best_len = 0;
        let mut best_dist = 0;
        if at + 3 <= data.len() {
            let h = hash3(data, at);
            let candidate = head[h];
            head[h] = at;
            if candidate != usize::MAX {
                let dist = at - candidate;
                sigha_guardmax::law!(limits, format, "RFC 1951 fixes the window at 32768 bytes");
                if dist <= MAX_DISTANCE {
                    let ceiling = (data.len() - at).min(MAX_MATCH);
                    let mut len = 0;
                    while len < ceiling && data[candidate + len] == data[at + len] {
                        len += 1;
                    }
                    if len >= 3 {
                        best_len = len;
                        best_dist = dist;
                    }
                }
            }
        }
        if best_len >= 3 {
            let (sym, extra, extra_bits) = length_code(best_len);
            fixed_symbol(&mut w, sym);
            if extra_bits > 0 {
                w.bits(extra, extra_bits);
            }
            let (dsym, dextra, dbits) = distance_code(best_dist);
            w.code(dsym as u32, 5);
            if dbits > 0 {
                w.bits(dextra, dbits);
            }
            let stop = (at + best_len).min(data.len().saturating_sub(2));
            for inside in at + 1..stop {
                let h = hash3(data, inside);
                head[h] = inside;
            }
            at += best_len;
        } else {
            fixed_symbol(&mut w, data[at] as u16);
            at += 1;
        }
    }
    fixed_symbol(&mut w, 256);
    w.finish()
}

/// Wrap raw DEFLATE in a zlib header and an Adler-32 of the original bytes.
pub fn zlib_wrap(original: &[u8], deflate: &[u8]) -> Vec<u8> {
    // CM = 8, CINFO = 7 (32 KiB window), FLEVEL 0, FDICT 0, and FCHECK chosen
    // so the two-byte header is a multiple of 31.
    let cmf: u16 = 0x78;
    let mut flg: u16 = 0;
    while !(cmf << 8 | flg).is_multiple_of(31) {
        flg += 1;
    }
    let mut out = Vec::with_capacity(deflate.len() + 6);
    out.push(cmf as u8);
    out.push(flg as u8);
    out.extend_from_slice(deflate);
    out.extend_from_slice(&adler32(original).to_be_bytes());
    out
}
