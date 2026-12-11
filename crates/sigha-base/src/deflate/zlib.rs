
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub use crate::deflate::inflate::adler32;

const WINDOW: usize = 32_768;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
/// The widest alphabet this encoder builds a code for: the literal/length table.
const MAX_SYMBOLS: usize = 286;
const HASH_BITS: u32 = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
const MAX_CHAIN: usize = 128;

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

const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

#[derive(Clone, Copy)]
enum Tok {
    Lit(u8),
    Match { len: u16, dist: u16 },
}

fn len_code(len: u16) -> (u16, u8, u16) {
    let mut i = LEN_BASE.len() - 1;
    while i > 0 && LEN_BASE[i] > len {
        i -= 1;
    }
    // `i` indexes LEN_BASE, which has 29 entries.
    (
        257 + u16::try_from(i).expect("i indexes LEN_BASE"),
        LEN_EXTRA[i],
        len - LEN_BASE[i],
    )
}

fn dist_code(dist: u16) -> (u16, u8, u16) {
    let mut i = DIST_BASE.len() - 1;
    while i > 0 && DIST_BASE[i] > dist {
        i -= 1;
    }
    // `i` indexes DIST_BASE, which has 30 entries.
    (
        u16::try_from(i).expect("i indexes DIST_BASE"),
        DIST_EXTRA[i],
        dist - DIST_BASE[i],
    )
}

struct Finder<'a> {
    data: &'a [u8],
    head: Vec<i32>,
    prev: Vec<i32>,
}

impl<'a> Finder<'a> {
    fn new(data: &'a [u8]) -> Finder<'a> {
        Finder { data, head: vec![-1; HASH_SIZE], prev: vec![-1; WINDOW] }
    }

    fn hash(&self, at: usize) -> usize {
        let a = self.data[at] as usize;
        let b = self.data[at + 1] as usize;
        let c = self.data[at + 2] as usize;
        ((a << 10) ^ (b << 5) ^ c) & (HASH_SIZE - 1)
    }

    fn insert(&mut self, at: usize) {
        if at + MIN_MATCH > self.data.len() {
            return;
        }
        let h = self.hash(at);
        self.prev[at % WINDOW] = self.head[h];
        // The table's empty sentinel is -1, so a position has to fit `i32`.
        // Past that the finder stops recording, which costs compression and
        // never correctness: the output is still a valid stream of literals.
        let Ok(pos) = i32::try_from(at) else { return };
        self.head[h] = pos;
    }

    fn find(&self, at: usize) -> (usize, usize) {
        if at + MIN_MATCH > self.data.len() {
            return (0, 0);
        }
        let max_len = (self.data.len() - at).min(MAX_MATCH);
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        let mut cand = self.head[self.hash(at)];
        let mut chain = MAX_CHAIN;
        while cand >= 0 && chain > 0 {
            let c = cand as usize;
            let dist = at - c;
            if dist == 0 || dist > WINDOW {
                break;
            }
            
            let probe = best_len.min(max_len - 1);
            if self.data[c + probe] == self.data[at + probe] {
                let mut len = 0;
                while len < max_len && self.data[c + len] == self.data[at + len] {
                    len += 1;
                }
                if len > best_len {
                    best_len = len;
                    best_dist = dist;
                    if len >= max_len {
                        break;
                    }
                }
            }
            let next = self.prev[c % WINDOW];
            if next < 0 || next as usize >= c {
                break;
            }
            cand = next;
            chain -= 1;
        }
        if best_len < MIN_MATCH {
            (0, 0)
        } else {
            (best_len, best_dist)
        }
    }
}

fn tokenize(data: &[u8]) -> Vec<Tok> {
    let mut finder = Finder::new(data);
    let mut toks = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        let (len, dist) = finder.find(at);
        if len < MIN_MATCH {
            finder.insert(at);
            toks.push(Tok::Lit(data[at]));
            at += 1;
            continue;
        }
        
        if at + 1 < data.len() {
            finder.insert(at);
            let (next_len, _) = finder.find(at + 1);
            if next_len > len {
                toks.push(Tok::Lit(data[at]));
                at += 1;
                continue;
            }
            for k in 1..len {
                finder.insert(at + k);
            }
        } else {
            for k in 0..len {
                finder.insert(at + k);
            }
        }
        toks.push(Tok::Match {
            // A match is at most MAX_MATCH and a distance at most the window,
            // both of which fit the format's 16-bit fields.
            len: u16::try_from(len).expect("a match is at most 258"),
            dist: u16::try_from(dist).expect("a distance is at most the window"),
        });
        at += len;
    }
    toks
}

fn build_lengths(freqs: &[u32], max_bits: u8) -> Vec<u8> {
    // Both bounds used to be promises the callers kept: every call passes 15 or
    // 7, and the widest alphabet is the literal table. A promise a caller keeps
    // is not a bound this function has, so it says what it needs.
    assert!(max_bits <= 15, "a code length is at most 15 bits");
    assert!(freqs.len() <= MAX_SYMBOLS, "a symbol is at most 286");
    let n = freqs.len();
    let mut lens = vec![0u8; n];
    let syms: Vec<usize> = (0..n).filter(|&s| freqs[s] > 0).collect();
    if syms.is_empty() {
        return lens;
    }
    if syms.len() == 1 {
        lens[syms[0]] = 1;
        return lens;
    }

    let mut freq: Vec<u64> = Vec::new();
    let mut left: Vec<i32> = Vec::new();
    let mut right: Vec<i32> = Vec::new();
    let mut leaf: Vec<i32> = Vec::new();
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    for &s in &syms {
        let id = freq.len();
        freq.push(freqs[s] as u64);
        left.push(-1);
        right.push(-1);
        // A symbol is an index into the alphabet, at most 286.
        leaf.push(i32::try_from(s).expect("a symbol is at most 286"));
        heap.push(Reverse((freqs[s] as u64, id)));
    }
    while heap.len() > 1 {
        let Reverse((fa, a)) = heap.pop().expect("heap");
        let Reverse((fb, b)) = heap.pop().expect("heap");
        let id = freq.len();
        freq.push(fa + fb);
        // Node ids: at most twice the alphabet, so they fit.
        left.push(i32::try_from(a).expect("a node id is at most twice the alphabet"));
        right.push(i32::try_from(b).expect("a node id is at most twice the alphabet"));
        leaf.push(-1);
        heap.push(Reverse((fa + fb, id)));
    }
    let root = heap.pop().expect("heap").0 .1;

    let mut depths = vec![0u8; n];
    let mut stack = vec![(root, 0u32)];
    while let Some((node, depth)) = stack.pop() {
        if leaf[node] >= 0 {
            depths[leaf[node] as usize] = depth.min(255) as u8;
        } else {
            stack.push((left[node] as usize, depth + 1));
            stack.push((right[node] as usize, depth + 1));
        }
    }

    let limit = max_bits as usize;
    let max_depth = depths.iter().copied().max().unwrap_or(0) as usize;
    if max_depth > limit {
        
        for &sym in &syms {
            if depths[sym] as usize > limit {
                // `limit` is the tree's maximum code length, at most 15.
                depths[sym] = u8::try_from(limit).expect("a code length is at most 15");
            }
        }
        let target = 1u64 << limit;
        let mut rounds = 0;
        loop {
            rounds += 1;
            if rounds > 10_000 {
                break;
            }
            let sum = kraft_sum(&depths, max_bits);
            if sum == target {
                break;
            }
            if sum > target {
                
                let mut pick: Option<usize> = None;
                let mut best = u32::MAX;
                for &sym in &syms {
                    let len = depths[sym] as usize;
                    if len > 0 && len < limit && freqs[sym] < best {
                        best = freqs[sym];
                        pick = Some(sym);
                    }
                }
                match pick {
                    Some(sym) => depths[sym] += 1,
                    None => break,
                }
            } else {
                
                let mut pick: Option<usize> = None;
                let mut best = 0u32;
                for &sym in &syms {
                    let len = depths[sym] as usize;
                    if len > 1 {
                        let gain = 1u64 << (limit - len);
                        if sum + gain <= target && freqs[sym] >= best {
                            best = freqs[sym];
                            pick = Some(sym);
                        }
                    }
                }
                match pick {
                    Some(sym) => depths[sym] -= 1,
                    None => break,
                }
            }
        }
        if kraft_sum(&depths, max_bits) != target {
            
            let n = syms.len();
            let mut floor = 0usize;
            while (1usize << (floor + 1)) <= n {
                floor += 1;
            }
            let long = 2 * n - (1usize << (floor + 1));
            let short = n - long;
            let mut order: Vec<usize> = syms.clone();
            order.sort_by_key(|&s| (Reverse(freqs[s]), s));
            for (i, &sym) in order.iter().enumerate() {
                // Both are bounded by the maximum code length.
                depths[sym] = if i < short {
                    u8::try_from(floor).expect("a code length is at most 15")
                } else {
                    u8::try_from(floor + 1).expect("a code length is at most 15")
                };
            }
        }
    }
    depths
}

fn kraft_sum(lens: &[u8], limit: u8) -> u64 {
    let mut sum = 0u64;
    for &len in lens {
        if len > 0 && len <= limit {
            sum += 1u64 << (limit - len);
        }
    }
    sum
}

fn codes_from_lengths(lengths: &[u8]) -> Vec<u16> {
    let mut bl_count = [0u16; 16];
    for &len in lengths {
        if len > 0 {
            bl_count[len as usize] += 1;
        }
    }
    let mut next = [0u16; 16];
    let mut code = 0u16;
    for bits in 1..16 {
        code = (code + bl_count[bits - 1]) << 1;
        next[bits] = code;
    }
    let mut out = vec![0u16; lengths.len()];
    for (sym, &len) in lengths.iter().enumerate() {
        if len > 0 {
            out[sym] = next[len as usize];
            next[len as usize] += 1;
        }
    }
    out
}

struct BitWriter {
    out: Vec<u8>,
    bits: u32,
    count: u8,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter { out: Vec::new(), bits: 0, count: 0 }
    }

    fn put(&mut self, value: u32, count: u8) {
        self.bits |= (value & ((1u32 << count) - 1)) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push((self.bits & 0xFF) as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    fn put_code(&mut self, code: u16, len: u8) {
        let mut reversed = 0u32;
        for i in 0..len {
            reversed |= (((code >> i) & 1) as u32) << (len - 1 - i);
        }
        self.put(reversed, len);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push((self.bits & 0xFF) as u8);
        }
        self.out
    }
}

fn frequencies(toks: &[Tok]) -> (Vec<u32>, Vec<u32>) {
    let mut lit = vec![0u32; 286];
    let mut dist = vec![0u32; 30];
    for tok in toks {
        match *tok {
            Tok::Lit(byte) => lit[byte as usize] += 1,
            Tok::Match { len, dist: d } => {
                lit[len_code(len).0 as usize] += 1;
                dist[dist_code(d).0 as usize] += 1;
            }
        }
    }
    lit[256] += 1; 
    (lit, dist)
}

fn rle_lengths(lengths: &[u8]) -> Vec<(u8, u8, u16)> {
    let mut out: Vec<(u8, u8, u16)> = Vec::new();
    let mut at = 0usize;
    while at < lengths.len() {
        let value = lengths[at];
        let mut run = 1usize;
        while at + run < lengths.len() && lengths[at + run] == value {
            run += 1;
        }
        if value == 0 && run >= 3 {
            let mut left = run;
            while left >= 11 {
                let take = left.min(138);
                out.push((18, 7, u16::try_from(take - 11).expect("a run of 11..=138")));
                left -= take;
            }
            if left >= 3 {
                out.push((17, 3, u16::try_from(left - 3).expect("a run of 3..=10")));
                left = 0;
            }
            for _ in 0..left {
                out.push((0, 0, 0));
            }
        } else if value != 0 && run >= 4 {
            out.push((value, 0, 0));
            let mut left = run - 1;
            while left >= 3 {
                let take = left.min(6);
                out.push((16, 2, u16::try_from(take - 3).expect("a run of 3..=6")));
                left -= take;
            }
            for _ in 0..left {
                out.push((value, 0, 0));
            }
        } else {
            for _ in 0..run {
                out.push((value, 0, 0));
            }
        }
        at += run;
    }
    out
}

struct Trees {
    lit_len: Vec<u8>,
    lit_code: Vec<u16>,
    dist_len: Vec<u8>,
    dist_code: Vec<u16>,
    header: Vec<u8>,
    header_code: Vec<u16>,
    hlit: usize,
    hdist: usize,
    hclen: usize,
    cl_rle: Vec<(u8, u8, u16)>,
}

fn build_trees(lit_freq: &[u32], dist_freq: &[u32]) -> Trees {
    let lit_len = build_lengths(lit_freq, 15);
    let dist_len = build_lengths(dist_freq, 15);

    let mut hlit = 286;
    while hlit > 257 && lit_len[hlit - 1] == 0 {
        hlit -= 1;
    }
    let mut hdist = 30;
    while hdist > 1 && dist_len[hdist - 1] == 0 {
        hdist -= 1;
    }

    let mut all: Vec<u8> = Vec::with_capacity(hlit + hdist);
    all.extend_from_slice(&lit_len[..hlit]);
    all.extend_from_slice(&dist_len[..hdist]);
    let cl_rle = rle_lengths(&all);

    let mut cl_freq = vec![0u32; 19];
    for &(symbol, _, _) in &cl_rle {
        cl_freq[symbol as usize] += 1;
    }
    let cl_len = build_lengths(&cl_freq, 7);
    let mut hclen = 19;
    while hclen > 4 && cl_len[CL_ORDER[hclen - 1]] == 0 {
        hclen -= 1;
    }

    Trees {
        lit_code: codes_from_lengths(&lit_len),
        dist_code: codes_from_lengths(&dist_len),
        header_code: codes_from_lengths(&cl_len),
        lit_len,
        dist_len,
        header: cl_len,
        hlit,
        hdist,
        hclen,
        cl_rle,
    }
}

fn data_bits(toks: &[Tok], lit_len: &[u8], dist_len: &[u8]) -> u64 {
    let mut bits = lit_len[256] as u64;
    for tok in toks {
        match *tok {
            Tok::Lit(byte) => bits += lit_len[byte as usize] as u64,
            Tok::Match { len, dist } => {
                let (lc, le, _) = len_code(len);
                let (dc, de, _) = dist_code(dist);
                bits += lit_len[lc as usize] as u64 + le as u64;
                bits += dist_len[dc as usize] as u64 + de as u64;
            }
        }
    }
    bits
}

fn header_bits(trees: &Trees) -> u64 {
    let mut bits = 5 + 5 + 4;
    bits += trees.hclen as u64 * 3;
    for &(symbol, extra, _) in &trees.cl_rle {
        bits += trees.header[symbol as usize] as u64 + extra as u64;
    }
    bits
}

fn write_tokens(
    toks: &[Tok],
    w: &mut BitWriter,
    lit_len: &[u8],
    lit_code: &[u16],
    dist_len: &[u8],
    dist_codes: &[u16],
) {
    for tok in toks {
        match *tok {
            Tok::Lit(byte) => {
                w.put_code(lit_code[byte as usize], lit_len[byte as usize]);
            }
            Tok::Match { len, dist } => {
                let (lc, le, lv) = len_code(len);
                w.put_code(lit_code[lc as usize], lit_len[lc as usize]);
                if le > 0 {
                    w.put(lv as u32, le);
                }
                let (dc, de, dv) = dist_code(dist);
                w.put_code(dist_codes[dc as usize], dist_len[dc as usize]);
                if de > 0 {
                    w.put(dv as u32, de);
                }
            }
        }
    }
    w.put_code(lit_code[256], lit_len[256]);
}

fn write_dynamic(toks: &[Tok], trees: &Trees) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(1, 1); 
    w.put(2, 2); 
    // The three counts the format states in five, five and four bits.
    w.put(u32::try_from(trees.hlit - 257).expect("hlit is 257..=286"), 5);
    w.put(u32::try_from(trees.hdist - 1).expect("hdist is 1..=30"), 5);
    w.put(u32::try_from(trees.hclen - 4).expect("hclen is 4..=19"), 4);
    for i in 0..trees.hclen {
        w.put(trees.header[CL_ORDER[i]] as u32, 3);
    }
    for &(symbol, extra, value) in &trees.cl_rle {
        w.put_code(trees.header_code[symbol as usize], trees.header[symbol as usize]);
        if extra > 0 {
            w.put(value as u32, extra);
        }
    }
    write_tokens(toks, &mut w, &trees.lit_len, &trees.lit_code, &trees.dist_len, &trees.dist_code);
    w.finish()
}

fn fixed_trees() -> Trees {
    
    let mut lit_len = vec![0u8; 288];
    for (sym, slot) in lit_len.iter_mut().enumerate() {
        *slot = match sym {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_len = vec![5u8; 30];
    Trees {
        lit_code: codes_from_lengths(&lit_len),
        dist_code: codes_from_lengths(&dist_len),
        header_code: Vec::new(),
        lit_len,
        dist_len,
        header: Vec::new(),
        hlit: 0,
        hdist: 0,
        hclen: 0,
        cl_rle: Vec::new(),
    }
}

fn write_fixed(toks: &[Tok], trees: &Trees) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(1, 1); 
    w.put(1, 2); 
    write_tokens(toks, &mut w, &trees.lit_len, &trees.lit_code, &trees.dist_len, &trees.dist_code);
    w.finish()
}

fn write_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / 65535 + 1));
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
        return out;
    }
    let mut at = 0usize;
    while at < data.len() {
        let take = (data.len() - at).min(65_535);
        let last = at + take == data.len();
        out.push(if last { 1 } else { 0 });
        // 65_535 is the loop's own bound; the stored-block length is 16 bits.
        let n = u16::try_from(take).expect("a stored block is at most 65_535 bytes");
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(!n).to_le_bytes());
        out.extend_from_slice(&data[at..at + take]);
        at += take;
    }
    out
}

pub fn deflate_raw(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        return write_stored(data);
    }
    let toks = tokenize(data);
    let (lit_freq, dist_freq) = frequencies(&toks);
    let trees = build_trees(&lit_freq, &dist_freq);
    let fixed = fixed_trees();

    let dynamic_cost = header_bits(&trees) + data_bits(&toks, &trees.lit_len, &trees.dist_len);
    let fixed_cost = 3 + data_bits(&toks, &fixed.lit_len, &fixed.dist_len);
    let stored_cost = 8 * (data.len() as u64 + 5);

    let mut best = if dynamic_cost <= fixed_cost {
        write_dynamic(&toks, &trees)
    } else {
        write_fixed(&toks, &fixed)
    };
    if stored_cost / 8 < best.len() as u64 {
        best = write_stored(data);
    }
    best
}

pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut scratch = crate::deflate::Scratch::new();
    compress_with(data, &mut scratch)
}

pub fn compress_with(data: &[u8], scratch: &mut crate::deflate::Scratch) -> Vec<u8> {
    compress_with_effort(data, scratch, crate::deflate::enc::Effort::Default)
}

pub fn compress_with_effort(
    data: &[u8],
    scratch: &mut crate::deflate::Scratch,
    effort: crate::deflate::enc::Effort,
) -> Vec<u8> {
    let body = crate::deflate::enc::deflate_with_effort(data, scratch, effort);
    let mut out = Vec::with_capacity(body.len() + 6);
    out.extend_from_slice(&[0x78, 0x9C]);
    out.extend_from_slice(&body);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 16);
    out.extend_from_slice(&[0x78, 0x9C]);
    out.extend_from_slice(&deflate_raw(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

#[cfg(test)]
mod limits_that_the_callers_cannot_break {
    use super::*;

    /// A depth past the format's four-bit field is refused, not truncated.
    #[test]
    #[should_panic(expected = "a code length is at most 15 bits")]
    fn a_code_length_past_fifteen_is_refused() {
        let freqs = vec![1u32; MAX_SYMBOLS];
        let _ = build_lengths(&freqs, 16);
    }

    /// An alphabet wider than the literal table is refused, not indexed past.
    #[test]
    #[should_panic(expected = "a symbol is at most 286")]
    fn a_symbol_past_the_alphabet_is_refused() {
        let freqs = vec![1u32; MAX_SYMBOLS + 1];
        let _ = build_lengths(&freqs, 15);
    }

    /// The two bounds above are the ones the casts rely on: a match and a
    /// distance fit the sixteen-bit fields the format gives them.
    #[test]
    fn a_match_and_a_window_fit_their_sixteen_bit_fields() {
        assert!(MAX_MATCH <= u16::MAX as usize);
        assert!(WINDOW <= u16::MAX as usize);
        assert!(MAX_SYMBOLS <= u16::MAX as usize);
    }
}
