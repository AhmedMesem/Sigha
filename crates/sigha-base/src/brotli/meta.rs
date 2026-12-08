//! The compressed part of a meta-block, written from RFC 7932 sections 4 to 10.
//!
//! Every field here is a variable width, which is the whole hazard: a width
//! read one bit off still produces a plausible block type, a plausible length
//! and a plausible distance, and the output is wrong without an error anywhere.
//! That is why this file is proved by decoding real streams from the reference
//! encoder and comparing bytes, not by agreeing with itself.

#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(dead_code)]

use super::BrotliError;
use super::bits::Bits;
use super::prefix::PrefixCode;

/// Context IDs for the UTF8 mode, RFC 7932 section 7.1.
const LUT0: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    8, 12, 16, 12, 12, 20, 12, 16, 24, 28, 12, 12, 32, 12, 36, 12, 44, 44, 44, 44, 44, 44, 44, 44,
    44, 44, 32, 32, 24, 40, 28, 12, 12, 48, 52, 52, 52, 48, 52, 52, 52, 48, 52, 52, 52, 52, 52, 48,
    52, 52, 52, 52, 52, 48, 52, 52, 52, 52, 52, 24, 12, 28, 12, 12, 12, 56, 60, 60, 60, 56, 60, 60,
    60, 56, 60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 24, 12, 28, 12, 0,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3,
];

/// The second half of the UTF8 context lookup, indexed by the second-to-last byte.
const LUT1: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1,
    1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1,
    1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
];

/// The lookup for the Signed context mode.
const LUT2: [u8; 256] = [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7,
];

/// Insert length codes: extra bits and the first length of each range.
const INS: [(u8, u32); 24] = [
    (0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (1, 6), (1, 8), (2, 10), (2, 14), (3, 18), (3, 26),
    (4, 34), (4, 50), (5, 66), (5, 98), (6, 130), (7, 194), (8, 322), (9, 578), (10, 1090), (12, 2114),
    (14, 6210), (24, 22594),
];

/// Copy length codes: extra bits and the first length of each range.
const COPY: [(u8, u32); 24] = [
    (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7), (0, 8), (0, 9), (1, 10), (1, 12), (2, 14), (2, 18),
    (3, 22), (3, 30), (4, 38), (4, 54), (5, 70), (5, 102), (6, 134), (7, 198), (8, 326), (9, 582),
    (10, 1094), (24, 2118),
];

/// Block count codes: extra bits and the first count of each range.
const BLEN: [(u8, u32); 26] = [
    (2, 1), (2, 5), (2, 9), (2, 13), (3, 17), (3, 25), (3, 33), (3, 41), (4, 49), (4, 65), (4, 81),
    (4, 97), (5, 113), (5, 145), (5, 177), (5, 209), (6, 241), (6, 305), (7, 369), (8, 497), (9, 753),
    (10, 1265), (11, 2289), (12, 4337), (13, 8433), (24, 16625),
];

/// For each 64-wide range of insert-and-copy codes, the first insert length
/// code and the first copy length code in that range.
const IC_RANGE: [(u16, u16); 11] = [
    (0, 0), (0, 8), (0, 0), (0, 8), (8, 0), (8, 8), (0, 16), (16, 0), (8, 16), (16, 8), (16, 16),
];

/// The distance deltas of the sixteen short codes, RFC 7932 section 4.
const SHORT_DELTA: [i32; 6] = [-1, 1, -2, 2, -3, 3];

/// The variable-length number used for block types and tree counts: values 1 to
/// 256, in one to eleven bits.
fn read_count(b: &mut Bits<'_>) -> Result<usize, BrotliError> {
    if b.read(1)? == 0 {
        return Ok(1);
    }
    let class = b.read(3)? as usize;
    let base = [2usize, 3, 5, 9, 17, 33, 65, 129][class];
    let extra = [0u32, 1, 2, 3, 4, 5, 6, 7][class];
    Ok(base + b.read(extra)? as usize)
}

/// One block category: its type, how many commands are left in it, and the two
/// codes that say when it changes.
struct Blocks {
    ntypes: usize,
    types: Option<PrefixCode>,
    counts: Option<PrefixCode>,
    btype: usize,
    previous: usize,
    left: u32,
}

impl Blocks {
    fn read(b: &mut Bits<'_>) -> Result<Blocks, BrotliError> {
        let ntypes = read_count(b)?;
        if ntypes == 1 {
            return Ok(Blocks { ntypes, types: None, counts: None, btype: 0, previous: 1, left: 1 << 24 });
        }
        let types = PrefixCode::read(b, ntypes + 2)?;
        let counts = PrefixCode::read(b, 26)?;
        let mut blocks = Blocks { ntypes, types: Some(types), counts: Some(counts), btype: 0, previous: 1, left: 0 };
        blocks.left = blocks.read_count(b)?;
        Ok(blocks)
    }

    fn read_count(&self, b: &mut Bits<'_>) -> Result<u32, BrotliError> {
        let code = self.counts.as_ref().ok_or(BrotliError::BadCode)?.decode(b)?;
        let (extra, base) = *BLEN.get(code as usize).ok_or(BrotliError::BadCode)?;
        Ok(base + b.read(extra as u32)?)
    }

    /// The block type of the next command, switching first when the count runs out.
    fn next(&mut self, b: &mut Bits<'_>) -> Result<usize, BrotliError> {
        if self.left == 0 {
            let code = self.types.as_ref().ok_or(BrotliError::BadCode)?.decode(b)? as usize;
            let new = match code {
                0 => self.previous,
                1 => (self.btype + 1) % self.ntypes,
                n => n - 2,
            };
            if new >= self.ntypes {
                return Err(BrotliError::BadCode);
            }
            self.previous = self.btype;
            self.btype = new;
            self.left = self.read_count(b)?;
        }
        self.left -= 1;
        Ok(self.btype)
    }
}

/// A context map: which prefix code to use for each block type and context.
fn read_context_map(b: &mut Bits<'_>, size: usize, ntrees: usize) -> Result<Vec<u8>, BrotliError> {
    let mut map = vec![0u8; size];
    if ntrees < 2 {
        return Ok(map);
    }
    // One bit says whether zero runs are used at all; when it is set, four
    // more bits hold RLEMAX minus one. A decoder that stops early here reads
    // the next field as part of this one and shifts everything after it.
    let rlemax = if b.read(1)? == 0 { 0 } else { b.read(4)? as usize + 1 };
    let code = PrefixCode::read(b, ntrees + rlemax)?;
    let mut i = 0usize;
    while i < size {
        let sym = code.decode(b)? as usize;
        if sym == 0 {
            map[i] = 0;
            i += 1;
        } else if sym <= rlemax {
            let extra = b.read(sym as u32)? as usize;
            let run = (1usize << sym) + extra;
            if i + run > size {
                return Err(BrotliError::BadCode);
            }
            i += run;
        } else {
            let value = sym - rlemax;
            if value >= ntrees {
                return Err(BrotliError::BadCode);
            }
            map[i] = value as u8;
            i += 1;
        }
    }
    if b.read(1)? == 1 {
        inverse_move_to_front(&mut map);
    }
    Ok(map)
}

/// The inverse move-to-front transform of RFC 7932 section 7.3.
fn inverse_move_to_front(v: &mut [u8]) {
    let mut mtf = [0u8; 256];
    for (i, m) in mtf.iter_mut().enumerate() {
        *m = i as u8;
    }
    for x in v.iter_mut() {
        let index = *x as usize;
        let value = mtf[index];
        *x = value;
        let mut i = index;
        while i > 0 {
            mtf[i] = mtf[i - 1];
            i -= 1;
        }
        mtf[0] = value;
    }
}

/// The context ID of the next literal, from the two bytes before it.
fn literal_context(mode: u8, p1: u8, p2: u8) -> usize {
    match mode {
        0 => (p1 & 0x3F) as usize,
        1 => (p1 >> 2) as usize,
        2 => (LUT0[p1 as usize] | LUT1[p2 as usize]) as usize,
        _ => ((LUT2[p1 as usize] << 3) | LUT2[p2 as usize]) as usize,
    }
}

/// Decode one compressed meta-block of `mlen` bytes into `out`.
pub(crate) fn compressed(
    b: &mut Bits<'_>,
    out: &mut Vec<u8>,
    mlen: usize,
    window: u32,
    limit: usize,
    ring: &mut [u32; 4],
) -> Result<(), BrotliError> {
    let mut literal_blocks = Blocks::read(b)?;
    let mut ic_blocks = Blocks::read(b)?;
    let mut dist_blocks = Blocks::read(b)?;

    let npostfix = b.read(2)? as u32;
    let ndirect = b.read(4)? << npostfix;
    let postfix_mask = (1u32 << npostfix) - 1;
    let dist_alphabet = 16 + ndirect as usize + (48usize << npostfix);

    let mut modes = vec![0u8; literal_blocks.ntypes];
    for m in modes.iter_mut() {
        *m = b.read(2)? as u8;
    }
    let ntrees_l = read_count(b)?;
    let cmap_l = read_context_map(b, 64 * literal_blocks.ntypes, ntrees_l)?;
    let ntrees_d = read_count(b)?;
    let cmap_d = read_context_map(b, 4 * dist_blocks.ntypes, ntrees_d)?;

    let mut lit_codes = Vec::with_capacity(ntrees_l);
    for _ in 0..ntrees_l {
        lit_codes.push(PrefixCode::read(b, 256)?);
    }
    let mut ic_codes = Vec::with_capacity(ic_blocks.ntypes);
    for _ in 0..ic_blocks.ntypes {
        ic_codes.push(PrefixCode::read(b, 704)?);
    }
    let mut dist_codes = Vec::with_capacity(ntrees_d);
    for _ in 0..ntrees_d {
        dist_codes.push(PrefixCode::read(b, dist_alphabet)?);
    }

    let start = out.len();
    while out.len() - start < mlen {
        let ic_type = ic_blocks.next(b)?;
        let ic_code = ic_codes.get(ic_type).ok_or(BrotliError::BadCode)?.decode(b)? as usize;
        let (insert_len, copy_len, implicit_zero) = command_lengths(b, ic_code)?;
        if out.len() - start + insert_len > mlen {
            return Err(BrotliError::BadCode);
        }
        for _ in 0..insert_len {
            let ltype = literal_blocks.next(b)?;
            let p1 = if out.is_empty() { 0 } else { out[out.len() - 1] };
            let p2 = if out.len() < 2 { 0 } else { out[out.len() - 2] };
            let cid = literal_context(modes[ltype], p1, p2);
            let tree = cmap_l[64 * ltype + cid] as usize;
            let lit = lit_codes.get(tree).ok_or(BrotliError::BadCode)?.decode(b)?;
            if lit > 255 {
                return Err(BrotliError::BadCode);
            }
            out.push(lit as u8);
            if out.len() > limit {
                return Err(BrotliError::TooLarge);
            }
        }
        if out.len() - start == mlen {
            // The copy length of the last command is ignored.
            break;
        }
        let dist = if implicit_zero {
            ring[0]
        } else {
            let dtype = dist_blocks.next(b)?;
            let cid = if copy_len > 4 { 3 } else { copy_len - 2 };
            let tree = cmap_d[4 * dtype + cid] as usize;
            let code = dist_codes.get(tree).ok_or(BrotliError::BadCode)?.decode(b)?;
            let (d, zero_symbol) = distance(code as u32, b, ndirect, npostfix, postfix_mask, ring)?;
            if !zero_symbol {
                // A real backward distance goes into the ring; a dictionary
                // reference does not, and neither does a repeat of the last one.
                if d as u32 <= max_distance(out, window) {
                    ring.rotate_right(1);
                    ring[0] = d as u32;
                }
            }
            d as u32
        };
        let max = max_distance(out, window);
        if dist == 0 || dist > max {
            // Anything further back than the window or the output so far is a
            // static dictionary reference, which this decoder does not read yet.
            return Err(BrotliError::Dictionary);
        }
        let from = out.len() - dist as usize;
        if out.len() - start + copy_len > mlen {
            return Err(BrotliError::BadCode);
        }
        for k in 0..copy_len {
            let byte = out[from + k];
            out.push(byte);
        }
        if out.len() > limit {
            return Err(BrotliError::TooLarge);
        }
    }
    Ok(())
}

/// How far back a copy may reach: the window, or everything produced so far.
fn max_distance(out: &[u8], window: u32) -> u32 {
    let produced = out.len() as u64;
    let w = window as u64;
    if produced < w { produced as u32 } else { window }
}

/// The insert length, copy length and whether the distance is an implicit zero.
fn command_lengths(b: &mut Bits<'_>, code: usize) -> Result<(usize, usize, bool), BrotliError> {
    let range = code >> 6;
    let (ins_base, copy_base) = *IC_RANGE.get(range).ok_or(BrotliError::BadCode)?;
    let ins_code = (ins_base as usize) + ((code >> 3) & 7);
    let copy_code = (copy_base as usize) + (code & 7);
    let (ins_extra, ins_first) = *INS.get(ins_code).ok_or(BrotliError::BadCode)?;
    let (copy_extra, copy_first) = *COPY.get(copy_code).ok_or(BrotliError::BadCode)?;
    let insert = ins_first + b.read(ins_extra as u32)?;
    let copy = copy_first + b.read(copy_extra as u32)?;
    Ok((insert as usize, copy as usize, range == 0))
}

/// A distance symbol to a backward distance, and whether it was the zero symbol.
fn distance(
    code: u32,
    b: &mut Bits<'_>,
    ndirect: u32,
    npostfix: u32,
    postfix_mask: u32,
    ring: &[u32; 4],
) -> Result<(i64, bool), BrotliError> {
    if code < 16 {
        let (base, delta) = match code {
            0 => return Ok((ring[0] as i64, true)),
            1 => (ring[1], 0),
            2 => (ring[2], 0),
            3 => (ring[3], 0),
            4..=9 => (ring[0], SHORT_DELTA[(code - 4) as usize]),
            _ => (ring[1], SHORT_DELTA[(code - 10) as usize]),
        };
        let d = base as i64 + delta as i64;
        if d <= 0 {
            return Err(BrotliError::BadCode);
        }
        return Ok((d, false));
    }
    if code < 16 + ndirect {
        return Ok(((code - 16 + 1) as i64, false));
    }
    let d = code - ndirect - 16;
    let nbits = 1 + (d >> (npostfix + 1));
    if nbits > 24 {
        return Err(BrotliError::BadCode);
    }
    let hcode = d >> npostfix;
    let lcode = d & postfix_mask;
    let offset = ((2 + (hcode & 1)) << nbits) - 4;
    let extra = b.read(nbits)?;
    let dist = ((offset + extra) << npostfix) as i64 + lcode as i64 + ndirect as i64 + 1;
    Ok((dist, false))
}
