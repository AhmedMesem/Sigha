use std::collections::HashMap;
use std::hash::BuildHasherDefault;

use crate::pix::{Pix, Rgb8};
use crate::util::Res;

#[derive(Default)]
struct KeyHasher(u64);

impl std::hash::Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            self.0 ^= self.0 >> 29;
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0 ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 29;
    }
}

type KeyMap<V> = HashMap<u32, V, BuildHasherDefault<KeyHasher>>;

const MAX_COLORS: usize = 256;

const MAX_CODE: u16 = 4096;

pub fn encode(img: &Pix) -> Res<Vec<u8>> {
    encode_frames(std::slice::from_ref(img), 0)
}

pub fn encode_frames(frames: &[Pix], delay_cs: u16) -> Res<Vec<u8>> {
    encode_with(frames, delay_cs, 0)
}

const DITHER_SPREAD: i32 = 24;

pub fn encode_frames_dithered(frames: &[Pix], delay_cs: u16) -> Res<Vec<u8>> {
    encode_with(frames, delay_cs, DITHER_SPREAD)
}

fn encode_with(frames: &[Pix], delay_cs: u16, dither: i32) -> Res<Vec<u8>> {
    if frames.is_empty() {
        return Err("gif: no frames".to_string());
    }
    let (w, h) = frames[0].dimensions();
    if w == 0 || h == 0 {
        return Err(format!("gif: empty picture, {}x{}", w, h));
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!(
            "gif: {}x{} does not fit a gif, whose sides are 16 bits",
            w, h
        ));
    }
    let mut rgbs = Vec::with_capacity(frames.len());
    for f in frames {
        if f.dimensions() != (w, h) {
            return Err(format!(
                "gif: frame is {}x{}, the first is {}x{}",
                f.width(),
                f.height(),
                w,
                h
            ));
        }
        rgbs.push(f.to_rgb8());
    }

    let mut hist: KeyMap<u32> = KeyMap::default();
    for rgb in &rgbs {
        for p in rgb.as_raw().as_chunks::<3>().0 {
            *hist.entry(key(p)).or_insert(0) += 1;
        }
    }
    
    let animated = rgbs.len() > 1;
    let colors = if animated { MAX_COLORS - 1 } else { MAX_COLORS };
    let mut palette = median_cut(&hist, colors);
    let mut index = PaletteIndex::new();
    let mut refine_index = PaletteIndex::with_shift(REFINE_CELL_SHIFT);
    let stats = refine(&hist, &mut palette, &mut refine_index);
    
    if hist.len() > palette.len() && separate(&mut palette, &stats) >= SETTLE_MIN_MERGED {
        refine_n(&hist, &mut palette, &mut refine_index, SETTLE_ITERATIONS);
    }
    
    index.reset();
    
    let mut bits = palette.len().max(2).next_power_of_two().trailing_zeros() as usize;
    
    if animated && (1usize << bits) <= palette.len() {
        bits += 1;
    }
    let table_len = 1usize << bits;
    
    let transparent = (table_len - 1) as u8;

    let mut out = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    
    out.push(0x80 | 0x70 | (bits as u8 - 1));
    out.push(0); 
    out.push(0); 
    for i in 0..table_len {
        let c = palette.get(i).copied().unwrap_or([0, 0, 0]);
        out.extend_from_slice(&c);
    }
    if rgbs.len() > 1 {
        out.extend_from_slice(&[0x21, 0xFF, 0x0B]);
        out.extend_from_slice(b"NETSCAPE2.0");
        
        out.extend_from_slice(&[0x03, 0x01, 0x00, 0x00, 0x00]);
    }

    let mut previous: Vec<u8> = Vec::new();
    for (k, rgb) in rgbs.iter().enumerate() {
        
        let delta = animated && k > 0;
        let packed = if delta { 0x04 | 0x01 } else { 0x04 };
        out.extend_from_slice(&[0x21, 0xF9, 0x04, packed]);
        out.extend_from_slice(&delay_cs.to_le_bytes());
        out.push(if delta { transparent } else { 0x00 });
        out.push(0x00);
        out.push(0x2C);
        out.extend_from_slice(&[0, 0, 0, 0]); 
        out.extend_from_slice(&(w as u16).to_le_bytes());
        out.extend_from_slice(&(h as u16).to_le_bytes());
        out.push(0x00); 
        let indices = indices_for_with(rgb, &palette, dither, &mut index);
        let mut coded = indices.clone();
        if delta {
            for (i, a) in coded.iter_mut().enumerate() {
                if indices[i] == previous[i] {
                    *a = transparent;
                }
            }
        }
        previous = indices;
        let min_code_size = bits.max(2);
        out.push(min_code_size as u8);
        let data = lzw(&coded, min_code_size);
        for chunk in data.chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        out.push(0x00); 
    }
    out.push(0x3B); 
    Ok(out)
}

fn key(p: &[u8]) -> u32 {
    (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32
}

fn unkey(k: u32) -> [u8; 3] {
    [(k >> 16) as u8, (k >> 8) as u8, k as u8]
}

fn median_cut(hist: &KeyMap<u32>, max: usize) -> Vec<[u8; 3]> {
    let mut colors: Vec<(u32, [u8; 3])> = hist.iter().map(|(&k, &n)| (n, unkey(k))).collect();
    
    colors.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    if colors.len() <= max {
        return colors.iter().map(|(_, c)| *c).collect();
    }
    
    let mut boxes: Vec<(Vec<usize>, u64)> = vec![{
        let b: Vec<usize> = (0..colors.len()).collect();
        let score = box_score(&b, &colors);
        (b, score)
    }];
    while boxes.len() < max {
        let mut best: Option<(usize, u64)> = None;
        for (i, (b, score)) in boxes.iter().enumerate() {
            if b.len() < 2 {
                continue;
            }
            if best.is_none_or(|(_, s)| *score > s) {
                best = Some((i, *score));
            }
        }
        let Some((bi, score)) = best else { break };
        if score == 0 {
            break;
        }
        let (b, _) = boxes.remove(bi);
        let mut lo = [255u8; 3];
        let mut hi = [0u8; 3];
        for &i in &b {
            for ch in 0..3 {
                lo[ch] = lo[ch].min(colors[i].1[ch]);
                hi[ch] = hi[ch].max(colors[i].1[ch]);
            }
        }
        let ch = (0..3).max_by_key(|&c| hi[c] - lo[c]).expect("three channels");
        let mut sorted = b;
        sorted.sort_unstable_by_key(|&i| colors[i].1[ch]);
        let total: u64 = sorted.iter().map(|&i| colors[i].0 as u64).sum();
        let mut acc = 0u64;
        let mut cut = sorted.len() - 1;
        for (j, &i) in sorted.iter().enumerate() {
            acc += colors[i].0 as u64;
            if acc * 2 >= total {
                cut = (j + 1).clamp(1, sorted.len() - 1);
                break;
            }
        }
        let right = sorted.split_off(cut);
        let left_score = box_score(&sorted, &colors);
        let right_score = box_score(&right, &colors);
        boxes.push((sorted, left_score));
        boxes.push((right, right_score));
    }
    boxes
        .iter()
        .map(|(b, _)| {
            let total: u64 = b.iter().map(|&i| colors[i].0 as u64).sum();
            let mut sum = [0u64; 3];
            for &i in b {
                for ch in 0..3 {
                    sum[ch] += colors[i].0 as u64 * colors[i].1[ch] as u64;
                }
            }
            [
                (sum[0] / total) as u8,
                (sum[1] / total) as u8,
                (sum[2] / total) as u8,
            ]
        })
        .collect()
}

fn box_score(b: &[usize], colors: &[(u32, [u8; 3])]) -> u64 {
    let (ext, weight) = extent(b, colors);
    ext as u64 * weight
}

const REFINE_ITERATIONS: usize = 4;

fn refine(hist: &KeyMap<u32>, palette: &mut [[u8; 3]], index: &mut PaletteIndex) -> ClusterStats {
    refine_n(hist, palette, index, REFINE_ITERATIONS)
}

fn refine_n(
    hist: &KeyMap<u32>,
    palette: &mut [[u8; 3]],
    _index: &mut PaletteIndex,
    passes: usize,
) -> ClusterStats {
    let mut stats = ClusterStats::new(palette.len());
    if hist.len() <= palette.len() {
        return stats;
    }
    for _ in 0..passes {
        let green = GreenOrder::new(palette);
        let mut sums = vec![[0u64; 3]; palette.len()];
        stats = ClusterStats::new(palette.len());
        for (&k, &n) in hist.iter() {
            let c = unkey(k);
            let i = green.nearest(palette, &c) as usize;
            let d = dist2(&c, &palette[i]);
            for ch in 0..3 {
                sums[i][ch] += c[ch] as u64 * n as u64;
            }
            stats.weight[i] += n as u64;
            stats.sse[i] += d as u64 * n as u64;
            if d > stats.far_d[i] {
                stats.far_d[i] = d;
                stats.far[i] = c;
            }
        }
        let mut moved = false;
        for i in 0..palette.len() {
            if stats.weight[i] == 0 {
                continue;
            }
            let mut c = [0u8; 3];
            for ch in 0..3 {
                
                c[ch] = ((sums[i][ch] + stats.weight[i] / 2) / stats.weight[i]) as u8;
            }
            if c != palette[i] {
                palette[i] = c;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    stats
}

struct ClusterStats {
    weight: Vec<u64>,
    sse: Vec<u64>,
    far: Vec<[u8; 3]>,
    far_d: Vec<u32>,
}

impl ClusterStats {
    fn new(n: usize) -> ClusterStats {
        ClusterStats {
            weight: vec![0u64; n],
            sse: vec![0u64; n],
            far: vec![[0u8; 3]; n],
            far_d: vec![0u32; n],
        }
    }
}

const MERGE_DIST2: u32 = 2;

const SETTLE_ITERATIONS: usize = 2;

const SETTLE_MIN_MERGED: usize = 4;

fn separate(palette: &mut Vec<[u8; 3]>, stats: &ClusterStats) -> usize {
    let n = palette.len();
    let mut weight = stats.weight.clone();
    let mut sse = stats.sse.clone();
    let mut far = stats.far.clone();
    let mut far_d = stats.far_d.clone();
    let mut dead = vec![false; n];
    let mut merged = 0usize;
    for i in 0..n {
        if dead[i] {
            continue;
        }
        for j in (i + 1)..n {
            if dead[j] || dist2(&palette[i], &palette[j]) > MERGE_DIST2 {
                continue;
            }
            let (keep, lose) = if weight[j] > weight[i] { (j, i) } else { (i, j) };
            dead[lose] = true;
            merged += 1;
            weight[keep] += weight[lose];
            sse[keep] += sse[lose];
            if far_d[lose] > far_d[keep] {
                far_d[keep] = far_d[lose];
                far[keep] = far[lose];
            }
            if lose == i {
                break;
            }
        }
    }
    if merged == 0 {
        return 0;
    }
    for slot in 0..n {
        if !dead[slot] {
            continue;
        }
        let mut donor = usize::MAX;
        let mut worst = 0u64;
        for i in 0..n {
            if dead[i] {
                continue;
            }
            if sse[i] > worst {
                worst = sse[i];
                donor = i;
            }
        }
        if donor == usize::MAX || far_d[donor] == 0 {
            continue;
        }
        palette[slot] = far[donor];
        dead[slot] = false;
        weight[slot] = 0;
        sse[donor] /= 2;
    }
    
    let mut i = 0;
    palette.retain(|_| {
        let keep = !dead[i];
        i += 1;
        keep
    });
    merged
}

fn extent(b: &[usize], colors: &[(u32, [u8; 3])]) -> (u8, u64) {
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    let mut weight = 0u64;
    for &i in b {
        for ch in 0..3 {
            lo[ch] = lo[ch].min(colors[i].1[ch]);
            hi[ch] = hi[ch].max(colors[i].1[ch]);
        }
        weight += colors[i].0 as u64;
    }
    ((hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]), weight)
}

const BAYER8: [[u8; 8]; 8] = {
    let mut m = [[0u8; 8]; 8];
    m[0][0] = 0;
    m[0][1] = 2;
    m[1][0] = 3;
    m[1][1] = 1;
    
    let mut side = 2usize;
    while side < 8 {
        let mut y = 0;
        while y < side {
            let mut x = 0;
            while x < side {
                let v = m[y][x] * 4;
                m[y][x] = v;
                m[y][x + side] = v + 2;
                m[y + side][x] = v + 3;
                m[y + side][x + side] = v + 1;
                x += 1;
            }
            y += 1;
        }
        side *= 2;
    }
    m
};

fn indices_for_with(
    rgb: &Rgb8,
    palette: &[[u8; 3]],
    dither: i32,
    index: &mut PaletteIndex,
) -> Vec<u8> {
    
    let mut memo: Vec<(u32, u8)> = vec![(NO_KEY, 0); MEMO_SLOTS];
    
    let mut dither_memo: Vec<(u32, u8, u8, f64)> = if dither == 0 {
        Vec::new()
    } else {
        vec![(NO_KEY, 0, 0, 0.0); MEMO_SLOTS]
    };
    let threshold = dither_thresholds(dither);
    let exact = ExactIndex::new(palette);
    let w = rgb.width() as usize;
    let mut out = Vec::with_capacity((rgb.width() * rgb.height()) as usize);
    let (mut px, mut py) = (0usize, 0usize);
    
    let mut coherent_on = dither == 0;
    let mut idle = 0usize;
    for p in rgb.as_raw().as_chunks::<3>().0 {
        let k = key(p);
        if let Some(idx) = exact.get(k) {
            out.push(idx);
        } else if dither == 0 {
            let slot = memo_slot(k);
            let idx = if memo[slot].0 == k {
                memo[slot].1
            } else {
                let idx = index.pick(palette, p).0;
                memo[slot] = (k, idx);
                idx
            };
            if coherent_on {
                let c = coherent(idx, p, palette, &out, px, py, w);
                if c == idx {
                    idle += 1;
                } else {
                    idle = 0;
                }
                out.push(c);
            } else {
                out.push(idx);
            }
        } else {
            let slot = memo_slot(k);
            let held = dither_memo[slot];
            let (i0, i1, fraction) = if held.0 == k {
                (held.1, held.2, held.3)
            } else {
                let (i0, i1, fraction) = dither_fraction(p, palette, index);
                dither_memo[slot] = (k, i0, i1, fraction);
                (i0, i1, fraction)
            };
            out.push(if i0 != i1 && fraction > threshold[py & 7][px & 7] {
                i1
            } else {
                i0
            });
        }
        
        px += 1;
        if px == w {
            px = 0;
            py += 1;
            
            coherent_on = dither == 0;
            idle = 0;
        } else if coherent_on && idle >= COHERENCE_IDLE {
            coherent_on = false;
        }
    }
    out
}

const COHERENCE_TOL: u32 = 0;

const COHERENCE_IDLE: usize = 256;

fn coherent(best: u8, p: &[u8], palette: &[[u8; 3]], out: &[u8], px: usize, py: usize, w: usize) -> u8 {
    let own = dist2(p, &palette[best as usize]);
    if px > 0 {
        let left = out[out.len() - 1];
        if left != best && dist2(p, &palette[left as usize]) <= own + COHERENCE_TOL {
            return left;
        }
    }
    if py > 0 {
        let up = out[out.len() - w];
        if up != best && dist2(p, &palette[up as usize]) <= own + COHERENCE_TOL {
            return up;
        }
    }
    best
}

fn dither_fraction(p: &[u8], palette: &[[u8; 3]], index: &mut PaletteIndex) -> (u8, u8, f64) {
    let (i0, i1) = index.pick(palette, p);
    if i0 == i1 {
        return (i0, i1, 0.0);
    }
    let c0 = palette[i0 as usize];
    let c1 = palette[i1 as usize];
    let mut num = 0i64;
    let mut den = 0i64;
    for ch in 0..3 {
        let d = c1[ch] as i64 - c0[ch] as i64;
        num += (p[ch] as i64 - c0[ch] as i64) * d;
        den += d * d;
    }
    
    let fraction = if den == 0 {
        0.0
    } else {
        (num as f64 / den as f64).clamp(0.0, 1.0)
    };
    (i0, i1, fraction)
}

fn dither_thresholds(dither: i32) -> [[f64; 8]; 8] {
    let amplitude = dither as f64 / 64.0;
    let mut t = [[0.0f64; 8]; 8];
    for y in 0..8 {
        for x in 0..8 {
            let v = (BAYER8[y][x] as f64 + 0.5) / 64.0;
            t[y][x] = 0.5 + (v - 0.5) * amplitude;
        }
    }
    t
}

fn two_nearest(p: &[u8], palette: &[[u8; 3]]) -> (u8, u8) {
    let mut first = (u32::MAX, 0usize);
    let mut second = (u32::MAX, 0usize);
    for (i, c) in palette.iter().enumerate() {
        let d = dist2(p, c);
        if d < first.0 {
            second = first;
            first = (d, i);
        } else if d < second.0 {
            second = (d, i);
        }
    }
    (first.1 as u8, second.1 as u8)
}

fn dist2(p: &[u8], c: &[u8; 3]) -> u32 {
    let dr = p[0] as i32 - c[0] as i32;
    let dg = p[1] as i32 - c[1] as i32;
    let db = p[2] as i32 - c[2] as i32;
    (dr * dr + dg * dg + db * db) as u32
}

struct PaletteIndex {
    
    shift: usize,
    
    start: Vec<u32>,
    
    count: Vec<u16>,
    pool: Vec<u8>,
}

const MAX_CANDIDATES: usize = 64;

const UNBUILT: u32 = u32::MAX;

const TOO_MANY: u16 = u16::MAX;

const CELL_SHIFT: usize = 3;

const REFINE_CELL_SHIFT: usize = 3;

impl PaletteIndex {
    fn new() -> PaletteIndex {
        PaletteIndex::with_shift(CELL_SHIFT)
    }

    fn with_shift(shift: usize) -> PaletteIndex {
        let cells = 1 << (3 * (8 - shift));
        PaletteIndex {
            shift,
            start: vec![UNBUILT; cells],
            count: vec![0; cells],
            pool: Vec::new(),
        }
    }

    fn radius(&self) -> f64 {
        let half = (1usize << (self.shift - 1)) as f64;
        (3.0 * half * half).sqrt()
    }

    fn cell_of(&self, p: &[u8]) -> usize {
        let bits = 8 - self.shift;
        ((p[0] as usize >> self.shift) << (2 * bits))
            | ((p[1] as usize >> self.shift) << bits)
            | (p[2] as usize >> self.shift)
    }

    fn reset(&mut self) {
        for s in self.start.iter_mut() {
            *s = UNBUILT;
        }
        for c in self.count.iter_mut() {
            *c = 0;
        }
        self.pool.clear();
    }

    fn pick(&mut self, palette: &[[u8; 3]], p: &[u8]) -> (u8, u8) {
        let cell = self.cell_of(p);
        if self.start[cell] == UNBUILT && self.count[cell] != TOO_MANY {
            self.build(palette, cell);
        }
        if self.count[cell] == TOO_MANY {
            return two_nearest(p, palette);
        }
        let at = self.start[cell] as usize;
        let n = self.count[cell] as usize;
        let mut first = (u32::MAX, 0usize);
        let mut second = (u32::MAX, 0usize);
        for &i in &self.pool[at..at + n] {
            let d = dist2(p, &palette[i as usize]);
            if d < first.0 {
                second = first;
                first = (d, i as usize);
            } else if d < second.0 {
                second = (d, i as usize);
            }
        }
        (first.1 as u8, second.1 as u8)
    }

    fn build(&mut self, palette: &[[u8; 3]], cell: usize) {
        let bits = 8 - self.shift;
        let side = (1usize << bits) - 1;
        let half = 1usize << (self.shift - 1);
        let cr = ((((cell >> (2 * bits)) & side) << self.shift) + half) as u8;
        let cg = ((((cell >> bits) & side) << self.shift) + half) as u8;
        let cb = (((cell & side) << self.shift) + half) as u8;
        let centre = [cr, cg, cb];
        let mut d0 = u32::MAX;
        let mut d1 = u32::MAX;
        for c in palette.iter() {
            let d = dist2(&centre, c);
            if d < d0 {
                d1 = d0;
                d0 = d;
            } else if d < d1 {
                d1 = d;
            }
        }
        
        let bound = if d1 == u32::MAX {
            f64::INFINITY
        } else {
            let reach = (d1 as f64).sqrt() + 2.0 * self.radius() + 1e-3;
            reach * reach
        };
        let mut n = 0u16;
        for c in palette.iter() {
            if (dist2(&centre, c) as f64) <= bound {
                n += 1;
            }
        }
        if n as usize > MAX_CANDIDATES {
            self.count[cell] = TOO_MANY;
            return;
        }
        let at = self.pool.len() as u32;
        for (i, c) in palette.iter().enumerate() {
            if (dist2(&centre, c) as f64) <= bound {
                self.pool.push(i as u8);
            }
        }
        self.start[cell] = at;
        self.count[cell] = n;
    }
}

const NO_KEY: u32 = u32::MAX;

const MEMO_SLOTS: usize = 1 << 12;

/// The palette in green order, for a nearest-colour scan that stops once the
/// green gap alone is farther than the best distance found so far. Exact: a
/// candidate past that point cannot be nearer, because its distance is at
/// least its green gap, and the scan runs both ways from the pixel's own green.
///
/// This is for the palette refinement, which asks once per histogram colour
/// per pass. The cell index the pixel loop uses costs a scan of every palette
/// entry to build a cell, and the refinement pays that far more often than it
/// saves, because its queries are one per colour rather than one per pixel.
struct GreenOrder {
    order: Vec<u8>,
}

impl GreenOrder {
    fn new(palette: &[[u8; 3]]) -> GreenOrder {
        // palette.len() is 256 as often as not, and 256 as a u8 is zero, which
        // would build an empty order and answer every query with entry 0.
        let mut order: Vec<u8> = (0..palette.len()).map(|i| i as u8).collect();
        order.sort_unstable_by_key(|&i| palette[i as usize][1]);
        GreenOrder { order }
    }

    fn nearest(&self, palette: &[[u8; 3]], p: &[u8]) -> u8 {
        let at = self.order.partition_point(|&i| palette[i as usize][1] < p[1]);
        let mut best = u32::MAX;
        let mut best_i = 0u8;
        for &i in self.order[at..].iter() {
            let g = palette[i as usize][1] as i32 - p[1] as i32;
            if (g * g) as u32 > best {
                break;
            }
            let d = dist2(p, &palette[i as usize]);
            if d < best || (d == best && i < best_i) {
                best = d;
                best_i = i;
            }
        }
        for &i in self.order[..at].iter().rev() {
            let g = palette[i as usize][1] as i32 - p[1] as i32;
            if (g * g) as u32 > best {
                break;
            }
            let d = dist2(p, &palette[i as usize]);
            if d < best || (d == best && i < best_i) {
                best = d;
                best_i = i;
            }
        }
        best_i
    }
}

fn memo_slot(k: u32) -> usize {
    (k.wrapping_mul(0x9E37_79B1) >> 20) as usize & (MEMO_SLOTS - 1)
}

struct ExactIndex {
    keys: Vec<u32>,
    vals: Vec<u8>,
}

impl ExactIndex {
    fn new(palette: &[[u8; 3]]) -> ExactIndex {
        let mut keys = vec![NO_KEY; EXACT_SLOTS];
        let mut vals = vec![0u8; EXACT_SLOTS];
        for (i, c) in palette.iter().enumerate() {
            let k = key(c);
            let mut s = memo_slot(k) & (EXACT_SLOTS - 1);
            loop {
                if keys[s] == NO_KEY {
                    keys[s] = k;
                    vals[s] = i as u8;
                    break;
                }
                if keys[s] == k {
                    break;
                }
                s = (s + 1) & (EXACT_SLOTS - 1);
            }
        }
        ExactIndex { keys, vals }
    }

    fn get(&self, k: u32) -> Option<u8> {
        let mut s = memo_slot(k) & (EXACT_SLOTS - 1);
        loop {
            let held = self.keys[s];
            if held == NO_KEY {
                return None;
            }
            if held == k {
                return Some(self.vals[s]);
            }
            s = (s + 1) & (EXACT_SLOTS - 1);
        }
    }
}

const EXACT_SLOTS: usize = 1 << 10;

fn lzw(indices: &[u8], min_code_size: usize) -> Vec<u8> {
    let clear = 1u16 << min_code_size;
    let end = clear + 1;
    let mut bw = BitWriter::new();
    let mut width = min_code_size + 1;
    bw.put(clear, width);
    let mut next = end + 1;
    let mut dict: KeyMap<u16> = KeyMap::default();
    let mut iter = indices.iter();
    let Some(&first) = iter.next() else {
        bw.put(end, width);
        return bw.finish();
    };
    let mut prefix = first as u16;
    for &b in iter {
        match dict.get(&((prefix as u32) << 8 | b as u32)) {
            Some(&code) => prefix = code,
            None => {
                bw.put(prefix, width);
                if next < MAX_CODE {
                    dict.insert((prefix as u32) << 8 | b as u32, next);
                    next += 1;
                    
                    if next > (1 << width) && width < 12 {
                        width += 1;
                    }
                } else {
                    bw.put(clear, width);
                    dict.clear();
                    next = end + 1;
                    width = min_code_size + 1;
                }
                prefix = b as u16;
            }
        }
    }
    bw.put(prefix, width);
    bw.put(end, width);
    bw.finish()
}

struct BitWriter {
    out: Vec<u8>,
    cur: u32,
    bits: u32,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter { out: Vec::new(), cur: 0, bits: 0 }
    }

    fn put(&mut self, code: u16, width: usize) {
        self.cur |= (code as u32) << self.bits;
        self.bits += width as u32;
        while self.bits >= 8 {
            self.out.push((self.cur & 0xFF) as u8);
            self.cur >>= 8;
            self.bits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.cur & 0xFF) as u8);
        }
        self.out
    }
}

/// The widest or tallest side a gif can carry. The logical screen width and
/// height in the header, and an image descriptor's frame size, are 16-bit
/// fields, so a larger picture cannot be written at all.
///
/// The number is named because two `as u16` writes above are exact only under
/// it: a side over the bound would be truncated and the file would state a
/// width the picture does not have, without failing. `burhan::machine::
/// prove_gif_side_is_exact` proves the write carries the side whenever the
/// guard lets it through, and `crates/burhan/tests/proofs.rs` holds this
/// constant and that proof's bound together.
pub const MAX_SIDE: u32 = 65_535;

#[cfg(test)]
mod tests {
    use super::*;

    /// The guard is the only thing standing between a picture and the two
    /// `as u16` writes, so it is driven here rather than assumed: a side one
    /// past the field is refused, and nothing is written.
    #[test]
    fn a_side_too_wide_for_the_field_is_refused_before_the_cast() {
        let wide = Rgb8::from_fn(MAX_SIDE + 1, 1, |_, _| [0, 0, 0]);
        let e = encode(&Pix::Rgb8(wide)).expect_err("a gif side is a 16-bit field");
        assert!(e.contains("16 bits"), "{}", e);
    }

    /// And the widest side the field does hold is written and reads back as
    /// itself: at the bound the cast is exact, which is the half of the claim
    /// `burhan::machine::prove_gif_side_is_exact` proves in the kernel.
    #[test]
    fn the_widest_side_the_field_holds_is_written_and_reads_back_as_itself() {
        let edge = Rgb8::from_fn(MAX_SIDE, 1, |x, _| [(x & 0xFF) as u8, 0, 0]);
        let out = encode(&Pix::Rgb8(edge)).expect("the widest side a gif carries");
        assert_eq!(&out[6..8], &(MAX_SIDE as u16).to_le_bytes());
        let back = crate::gif_read::decode(&out).expect("a file this build wrote reads back");
        assert_eq!(back.pix.width(), MAX_SIDE);
    }
}
