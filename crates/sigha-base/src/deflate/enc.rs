
const MAX_MATCH: usize = 258;

const MIN_MATCH: usize = 3;
const WINDOW: usize = 32 * 1024;
const HASH_BITS: u32 = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;

const MAX_CHAIN: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effort {
    Fast,
    Default,
    Best,
}

impl Effort {
    fn chain(self) -> usize {
        match self {
            Effort::Fast => 16,
            Effort::Default => MAX_CHAIN,
            Effort::Best => 1024,
        }
    }
}

const BLOCK_TOKENS: usize = 8192;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

#[derive(Clone, Copy)]
enum Token {
    Lit(u8),
    Match { len: u16, dist: u16 },
}

pub fn deflate(input: &[u8]) -> Vec<u8> {
    let mut scratch = Scratch::new();
    deflate_with(input, &mut scratch)
}

#[derive(Default)]
pub struct Scratch {
    head: Vec<i32>,
    prev: Vec<i32>,
    tokens: Vec<Token>,
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch::default()
    }
}

pub fn deflate_with(input: &[u8], scratch: &mut Scratch) -> Vec<u8> {
    deflate_with_effort(input, scratch, Effort::Default)
}

pub fn deflate_with_effort(input: &[u8], scratch: &mut Scratch, effort: Effort) -> Vec<u8> {
    let tokens = lz77_into_effort(input, scratch, effort.chain());
    
    let dynamic = bytes_of(tokens.chunks(BLOCK_TOKENS).map(|piece| dynamic_bits(&tally(piece))).sum());
    let fixed = fixed_len(&tally(tokens));
    let plain = stored_len(input.len());
    if dynamic <= fixed && dynamic <= plain {
        coded(tokens, Kind::Dynamic)
    } else if fixed <= plain {
        coded(tokens, Kind::Fixed)
    } else {
        stored(input)
    }
}

fn coded(tokens: &[Token], kind: Kind) -> Vec<u8> {
    let mut w = Bits::new(tokens.len() + 64);
    let mut rest = tokens;
    loop {
        let take = rest.len().min(BLOCK_TOKENS);
        let (piece, tail) = rest.split_at(take);
        let last = tail.is_empty();
        emit_block_end(piece, kind, &mut w, last);
        if last {
            return w.finish();
        }
        rest = tail;
    }
}

pub fn deflate_or_stored(input: &[u8]) -> (Vec<u8>, bool) {
    let packed = deflate(input);
    let deflated = packed.len() < stored_len(input.len());
    (packed, deflated)
}

pub fn stored(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() + 5);
    let mut rest = input;
    loop {
        let take = rest.len().min(65_535);
        let last = take == rest.len();
        // 65_535 is the loop's own bound, so the conversion cannot fail; the
        // format's stored-block length field is 16 bits.
        let n = u16::try_from(take).expect("a stored block is at most 65_535 bytes");
        out.push(u8::from(last));
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(!n).to_le_bytes());
        out.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
        if last {
            break;
        }
    }
    out
}

fn stored_len(n: usize) -> usize {
    let mut rest = n;
    let mut total = 0;
    loop {
        let take = rest.min(65_535);
        total += 5 + take;
        rest -= take;
        if rest == 0 {
            break;
        }
    }
    total
}

fn lz77_into_effort<'a>(input: &[u8], scratch: &'a mut Scratch, chain_limit: usize) -> &'a [Token] {
    let Scratch { head, prev, tokens } = scratch;
    tokens.clear();
    tokens.reserve(input.len() / 4 + 16);
    if input.is_empty() {
        return tokens;
    }
    head.clear();
    head.resize(HASH_SIZE, -1);
    
    prev.clear();
    prev.resize(WINDOW, -1);
    let mut i = 0;
    while i < input.len() {
        let (mut len, mut dist) = find(input, head, prev, i, chain_limit);
        
        if len == MIN_MATCH && dist > 4096 {
            len = 0;
            dist = 0;
        }
        
        if (MIN_MATCH..MAX_MATCH).contains(&len) && i + 1 < input.len() {
            let (next, _) = find(input, head, prev, i + 1, chain_limit);
            if next > len {
                tokens.push(Token::Lit(input[i]));
                insert(input, head, prev, i);
                i += 1;
                continue;
            }
        }
        if len >= MIN_MATCH {
            tokens.push(Token::Match {
                // A match is at most MAX_MATCH (258) and a distance at most the
                // window (32 KiB), both of which fit the format's 16-bit fields.
                len: u16::try_from(len).expect("a match is at most 258"),
                dist: u16::try_from(dist).expect("a distance is at most 32 KiB"),
            });
            for k in i..i + len {
                insert(input, head, prev, k);
            }
            i += len;
        } else {
            tokens.push(Token::Lit(input[i]));
            insert(input, head, prev, i);
            i += 1;
        }
    }
    tokens
}

fn hash_at(input: &[u8], i: usize) -> usize {
    let h = (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8) | u32::from(input[i + 2]);
    ((h.wrapping_mul(2_654_435_761)) >> (32 - HASH_BITS)) as usize
}

fn insert(input: &[u8], head: &mut [i32], prev: &mut [i32], i: usize) {
    if i + 2 < input.len() {
        let h = hash_at(input, i);
        prev[i & (WINDOW - 1)] = head[h];
        // The table's empty sentinel is -1, so a position has to fit `i32`. Past
        // that the finder stops recording, which costs compression and never
        // correctness: the output is still a valid stream of literals.
        let Ok(at) = i32::try_from(i) else { return };
        head[h] = at;
    }
}

fn find(input: &[u8], head: &[i32], prev: &[i32], i: usize, chain_limit: usize) -> (usize, usize) {
    if i + MIN_MATCH > input.len() {
        return (0, 0);
    }
    let mut cand = head[hash_at(input, i)];
    let limit = i.saturating_sub(WINDOW);
    let max = MAX_MATCH.min(input.len() - i);
    let (mut best_len, mut best_dist) = (0usize, 0usize);
    let mut chain = 0;
    while cand >= 0 && (cand as usize) >= limit && chain < chain_limit {
        let c = cand as usize;
        
        let mut n = 0;
        while n + 8 <= max {
            let here = u64::from_ne_bytes(input[i + n..i + n + 8].try_into().unwrap_or([0; 8]));
            let cand = u64::from_ne_bytes(input[c + n..c + n + 8].try_into().unwrap_or([0; 8]));
            let differs = here ^ cand;
            if differs != 0 {
                n += (differs.trailing_zeros() / 8) as usize;
                break;
            }
            n += 8;
        }
        while n < max && input[c + n] == input[i + n] {
            n += 1;
        }
        if n > best_len {
            best_len = n;
            best_dist = i - c;
            if n == max {
                break;
            }
        }
        cand = prev[c & (WINDOW - 1)];
        chain += 1;
    }
    if best_len < MIN_MATCH { (0, 0) } else { (best_len, best_dist) }
}

struct Tally {
    lit: [u32; 286],
    dist: [u32; 30],
    len_extra: u64,
    dist_extra: u64,
}

fn tally(tokens: &[Token]) -> Tally {
    let mut t = Tally { lit: [0; 286], dist: [0; 30], len_extra: 0, dist_extra: 0 };
    for token in tokens {
        match *token {
            Token::Lit(b) => t.lit[usize::from(b)] += 1,
            Token::Match { len, dist } => {
                let li = length_index(usize::from(len));
                t.lit[257 + li] += 1;
                t.len_extra += u64::from(LENGTH_EXTRA[li]);
                let di = distance_index(usize::from(dist));
                t.dist[di] += 1;
                t.dist_extra += u64::from(DIST_EXTRA[di]);
            }
        }
    }
    t.lit[256] += 1; 
    t
}

fn data_bits(t: &Tally, lit_len: &[u8], dist_len: &[u8]) -> u64 {
    let mut bits = t.len_extra + t.dist_extra;
    for (s, &n) in t.lit.iter().enumerate() {
        bits += u64::from(n) * u64::from(lit_len[s]);
    }
    for (s, &n) in t.dist.iter().enumerate() {
        bits += u64::from(n) * u64::from(dist_len[s]);
    }
    bits
}

fn bytes_of(bits: u64) -> usize {
    // The count is summed from lengths that are `usize`, so it fits one.
    usize::try_from(bits.div_ceil(8)).expect("a block's bit count comes from usize lengths")
}

fn dynamic_bits(t: &Tally) -> u64 {
    let lit_len = build_lengths(&t.lit, 15);
    let dist_len = build_lengths(&t.dist, 15);
    let mut header = Bits::counting();
    write_dynamic_header(&mut header, &lit_len, &dist_len);
    3 + header.bits_written() + data_bits(t, &lit_len, &dist_len)
}

fn fixed_bits(t: &Tally) -> u64 {
    let lit_len = fixed_lengths();
    let dist_len = vec![5u8; 30];
    3 + data_bits(t, &lit_len, &dist_len)
}

fn fixed_len(t: &Tally) -> usize {
    bytes_of(fixed_bits(t))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Fixed,
    Dynamic,
}

fn emit_block_end(tokens: &[Token], kind: Kind, w: &mut Bits, final_block: bool) {
    let mut lit_freq = [0u32; 286];
    let mut dist_freq = [0u32; 30];
    for t in tokens {
        match *t {
            Token::Lit(b) => lit_freq[usize::from(b)] += 1,
            Token::Match { len, dist } => {
                lit_freq[257 + length_index(usize::from(len))] += 1;
                dist_freq[distance_index(usize::from(dist))] += 1;
            }
        }
    }
    lit_freq[256] += 1; 

    let (lit_len, dist_len) = match kind {
        Kind::Fixed => (fixed_lengths(), vec![5u8; 30]),
        Kind::Dynamic => (build_lengths(&lit_freq, 15), build_lengths(&dist_freq, 15)),
    };
    let lit_code = reversed(&lit_len);
    let dist_code = reversed(&dist_len);

    w.bits(u32::from(final_block), 1); 
    match kind {
        Kind::Fixed => w.bits(1, 2),
        Kind::Dynamic => {
            w.bits(2, 2);
            write_dynamic_header(w, &lit_len, &dist_len);
        }
    }
    for t in tokens {
        match *t {
            Token::Lit(b) => {
                let s = usize::from(b);
                w.bits(lit_code[s], u32::from(lit_len[s]));
            }
            Token::Match { len, dist } => {
                let li = length_index(usize::from(len));
                let s = 257 + li;
                w.bits(lit_code[s], u32::from(lit_len[s]));
                let extra = LENGTH_EXTRA[li];
                if extra > 0 {
                    w.bits(u32::from(len) - u32::from(LENGTH_BASE[li]), u32::from(extra));
                }
                let di = distance_index(usize::from(dist));
                w.bits(dist_code[di], u32::from(dist_len[di]));
                let extra = DIST_EXTRA[di];
                if extra > 0 {
                    w.bits(u32::from(dist) - u32::from(DIST_BASE[di]), u32::from(extra));
                }
            }
        }
    }
    w.bits(lit_code[256], u32::from(lit_len[256]));
}

fn length_index(len: usize) -> usize {
    
    LENGTH_BASE.partition_point(|&base| usize::from(base) <= len).saturating_sub(1)
}

fn distance_index(dist: usize) -> usize {
    DIST_BASE.partition_point(|&base| usize::from(base) <= dist).saturating_sub(1)
}

fn fixed_lengths() -> Vec<u8> {
    let mut l = vec![0u8; 288];
    for (s, slot) in l.iter_mut().enumerate() {
        *slot = match s {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    l
}

fn build_lengths(freq: &[u32], max_bits: u8) -> Vec<u8> {
    let mut f: Vec<u32> = freq.to_vec();
    loop {
        let lengths = huffman(&f);
        let deepest = lengths.iter().copied().max().unwrap_or(0);
        if deepest <= max_bits {
            return lengths;
        }
        for x in f.iter_mut() {
            if *x > 0 {
                *x = (*x).div_ceil(2);
            }
        }
    }
}

fn huffman(freq: &[u32]) -> Vec<u8> {
    let mut lengths = vec![0u8; freq.len()];
    let nodes: Vec<(u32, Option<usize>)> = freq
        .iter()
        .enumerate()
        .filter(|(_, f)| **f > 0)
        .map(|(s, f)| (*f, Some(s)))
        .collect();
    if nodes.is_empty() {
        lengths[0] = 1;
        lengths[1] = 1;
        return lengths;
    }
    if nodes.len() == 1 {
        let s = nodes[0].1.unwrap_or(0);
        lengths[s] = 1;
        
        let other = if s == 0 { 1 } else { 0 };
        lengths[other] = 1;
        return lengths;
    }
    
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len() * 2];
    let mut weight: Vec<u32> = nodes.iter().map(|n| n.0).collect();
    let mut alive: Vec<usize> = (0..nodes.len()).collect();
    let mut next = nodes.len();
    while alive.len() > 1 {
        alive.sort_by_key(|i| (weight[*i], *i));
        let (a, b) = (alive[0], alive[1]);
        weight.push(weight[a] + weight[b]);
        parent.push(None);
        parent[a] = Some(next);
        parent[b] = Some(next);
        alive.remove(0);
        alive.remove(0);
        alive.push(next);
        next += 1;
    }
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(s) = node.1 {
            let mut depth = 0u32;
            let mut cur = idx;
            while let Some(p) = parent[cur] {
                depth += 1;
                cur = p;
                if depth > 64 {
                    break;
                }
            }
            
            lengths[s] = depth.clamp(1, 255) as u8;
        }
    }
    lengths
}

fn reversed(lengths: &[u8]) -> Vec<u32> {
    let codes = canonical(lengths);
    let mut out = vec![0u32; lengths.len()];
    for (s, &l) in lengths.iter().enumerate() {
        let mut r = 0u32;
        for b in 0..u32::from(l) {
            r |= ((codes[s] >> b) & 1) << (u32::from(l) - 1 - b);
        }
        out[s] = r;
    }
    out
}

fn canonical(lengths: &[u8]) -> Vec<u32> {
    let mut count = [0u32; 16];
    for &l in lengths {
        if l > 0 {
            count[usize::from(l)] += 1;
        }
    }
    let mut next = [0u32; 16];
    let mut code = 0u32;
    for bits in 1..16 {
        code = (code + count[bits - 1]) << 1;
        next[bits] = code;
    }
    let mut codes = vec![0u32; lengths.len()];
    for (s, &l) in lengths.iter().enumerate() {
        if l > 0 {
            codes[s] = next[usize::from(l)];
            next[usize::from(l)] += 1;
        }
    }
    codes
}

fn write_dynamic_header(w: &mut Bits, lit_len: &[u8], dist_len: &[u8]) {
    let hlit = lit_len.iter().rposition(|&l| l > 0).map(|p| p + 1).unwrap_or(257).max(257);
    let hdist = dist_len.iter().rposition(|&l| l > 0).map(|p| p + 1).unwrap_or(1).max(1);
    let mut all: Vec<u8> = Vec::with_capacity(hlit + hdist);
    all.extend_from_slice(&lit_len[..hlit]);
    all.extend_from_slice(&dist_len[..hdist]);

    let rle = run_length(&all);
    let mut cl_freq = [0u32; 19];
    for (sym, _) in &rle {
        cl_freq[usize::from(*sym)] += 1;
    }
    let cl_len = build_lengths(&cl_freq, 7);
    let cl_code = canonical(&cl_len);
    let hclen = CL_ORDER.iter().rposition(|&s| cl_len[s] > 0).map(|p| p + 1).unwrap_or(4).max(4);

    // 257..=286, 1..=30 and 4..=19: the three counts the format states in five,
    // five and four bits.
    w.bits(u32::try_from(hlit - 257).expect("hlit is 257..=286"), 5);
    w.bits(u32::try_from(hdist - 1).expect("hdist is 1..=30"), 5);
    w.bits(u32::try_from(hclen - 4).expect("hclen is 4..=19"), 4);
    for &s in CL_ORDER.iter().take(hclen) {
        w.bits(u32::from(cl_len[s]), 3);
    }
    for (sym, extra) in rle {
        let s = usize::from(sym);
        w.code(cl_code[s], u32::from(cl_len[s]));
        match sym {
            16 => w.bits(extra, 2),
            17 => w.bits(extra, 3),
            18 => w.bits(extra, 7),
            _ => {}
        }
    }
}

fn run_length(all: &[u8]) -> Vec<(u8, u32)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let v = all[i];
        let mut run = 1;
        while i + run < all.len() && all[i + run] == v {
            run += 1;
        }
        if v == 0 {
            let mut left = run;
            while left > 0 {
                if left >= 11 {
                    let take = left.min(138);
                    out.push((18, u32::try_from(take - 11).expect("a run of 11..=138")));
                    left -= take;
                } else if left >= 3 {
                    let take = left.min(10);
                    out.push((17, u32::try_from(take - 3).expect("a run of 3..=10")));
                    left -= take;
                } else {
                    out.push((0, 0));
                    left -= 1;
                }
            }
        } else {
            out.push((v, 0));
            let mut left = run - 1;
            while left > 0 {
                if left >= 3 {
                    let take = left.min(6);
                    out.push((16, u32::try_from(take - 3).expect("a run of 3..=6")));
                    left -= take;
                } else {
                    out.push((v, 0));
                    left -= 1;
                }
            }
        }
        i += run;
    }
    out
}

enum Sink {
    Buf(Vec<u8>),
    Count(usize),
}

struct Bits {
    out: Sink,
    acc: u64,
    n: u32,
}

impl Bits {
    fn new(cap: usize) -> Bits {
        Bits { out: Sink::Buf(Vec::with_capacity(cap)), acc: 0, n: 0 }
    }

    fn counting() -> Bits {
        Bits { out: Sink::Count(0), acc: 0, n: 0 }
    }

    fn put(&mut self, b: u8) {
        match &mut self.out {
            Sink::Buf(v) => v.push(b),
            Sink::Count(n) => *n += 1,
        }
    }

    fn bits_written(&self) -> u64 {
        let whole = match &self.out {
            Sink::Buf(v) => v.len() as u64,
            Sink::Count(n) => *n as u64,
        };
        whole * 8 + u64::from(self.n)
    }

    fn bits(&mut self, value: u32, count: u32) {
        self.acc |= u64::from(value) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.put((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn code(&mut self, value: u32, count: u32) {
        let mut rev = 0u32;
        for i in 0..count {
            rev |= ((value >> i) & 1) << (count - 1 - i);
        }
        self.bits(rev, count);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.put((self.acc & 0xFF) as u8);
        }
        match self.out {
            Sink::Buf(v) => v,
            Sink::Count(_) => Vec::new(),
        }
    }
}
