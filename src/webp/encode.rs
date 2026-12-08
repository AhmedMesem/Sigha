


































pub static P_TILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static P_MATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static P_HUFF: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static P_WRITE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);







const MAX_DISTANCE: usize = (1 << 19) - 1 - 120;

const MAX_CODE_LEN: u16 = 15;


const CODE_LENGTH_ORDER: [usize; 19] = [
    17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];


struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter { out: Vec::new(), acc: 0, n: 0 }
    }

    fn bits(&mut self, count: u32, value: u32) {
        if count == 0 {
            return;
        }
        debug_assert!(count <= 32);
        let mask = if count == 32 { u32::MAX } else { (1u32 << count) - 1 };
        self.acc |= ((value & mask) as u64) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn bit(&mut self, value: bool) {
        self.bits(1, value as u32);
    }

    
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push((self.acc & 0xff) as u8);
        }
        self.out
    }
}


fn reverse(mut value: u32, n: u32) -> u32 {
    let mut out = 0u32;
    for _ in 0..n {
        out = (out << 1) | (value & 1);
        value >>= 1;
    }
    out
}







fn code_lengths(freqs: &[u32], max_len: u16) -> Vec<u16> {
    let mut lengths = vec![0u16; freqs.len()];
    let mut used: Vec<(u64, usize)> = freqs
        .iter()
        .enumerate()
        .filter(|(_, f)| **f > 0)
        .map(|(i, &f)| (f as u64, i))
        .collect();
    if used.is_empty() {
        return lengths;
    }
    if used.len() == 1 {
        lengths[used[0].1] = 1;
        return lengths;
    }

    
    
    
    
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let count = used.len();
    let mut parent: Vec<i32> = vec![-1; count * 2];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::with_capacity(count);
    for (leaf, &(freq, _)) in used.iter().enumerate() {
        heap.push(Reverse((freq, leaf)));
    }
    let mut next = count;
    while heap.len() > 1 {
        let Reverse((fa, a)) = heap.pop().expect("two nodes");
        let Reverse((fb, b)) = heap.pop().expect("two nodes");
        parent[a] = next as i32;
        parent[b] = next as i32;
        heap.push(Reverse((fa + fb, next)));
        next += 1;
    }
    for (leaf, &(_, symbol)) in used.iter().enumerate() {
        let mut depth = 0u16;
        let mut cur = leaf as i32;
        while parent[cur as usize] >= 0 {
            depth += 1;
            cur = parent[cur as usize];
        }
        lengths[symbol] = depth;
    }

    
    
    
    let cap = max_len as usize;
    let longest = lengths.iter().cloned().max().unwrap_or(0) as usize;
    if longest > cap {
        let mut bl_count = vec![0u32; longest + 1];
        for &l in &lengths {
            if l > 0 {
                bl_count[l as usize] += 1;
            }
        }
        for bits in (cap + 1)..=longest {
            bl_count[cap] += bl_count[bits];
            bl_count[bits] = 0;
        }
        let mut excess = (1..=cap).map(|b| (bl_count[b] as i64) << (cap - b)).sum::<i64>() - (1i64 << cap);
        while excess > 0 {
            let mut bits = cap - 1;
            while bl_count[bits] == 0 {
                bits -= 1;
            }
            bl_count[bits] -= 1;
            bl_count[bits + 1] += 2;
            bl_count[cap] -= 1;
            excess -= 1;
        }
        
        used.sort_by_key(|&(f, i)| (f, i));
        let mut at = 0usize;
        for bits in (1..=cap).rev() {
            for _ in 0..bl_count[bits] {
                lengths[used[at].1] = bits as u16;
                at += 1;
            }
        }
    }
    lengths
}


fn canonical(lengths: &[u16]) -> Vec<(u32, u32)> {
    let mut count = [0u32; MAX_CODE_LEN as usize + 1];
    for &l in lengths {
        if l > 0 {
            count[l as usize] += 1;
        }
    }
    if lengths.iter().filter(|&&l| l != 0).count() == 1 {
        return vec![(0, 0); lengths.len()];
    }
    let mut next = [0u32; MAX_CODE_LEN as usize + 1];
    let mut code = 0u32;
    for len in 1..=MAX_CODE_LEN as usize {
        code = (code + count[len - 1]) << 1;
        next[len] = code;
    }
    let mut out = vec![(0u32, 0u32); lengths.len()];
    for (symbol, &len) in lengths.iter().enumerate() {
        if len == 0 {
            continue;
        }
        let len32 = len as u32;
        let canonical = next[len as usize];
        next[len as usize] += 1;
        out[symbol] = (reverse(canonical, len32), len32);
    }
    out
}


fn write_tree(w: &mut BitWriter, lengths: &[u16]) -> Result<(), String> {
    let used: Vec<usize> = lengths.iter().enumerate().filter(|(_, l)| **l > 0).map(|(i, _)| i).collect();
    if used.is_empty() {
        return Err("vp8l: a Huffman tree with no symbols cannot be written".to_string());
    }
    if used.len() <= 2 && used.iter().all(|&x| x < 256) {
        
        
        w.bit(true);
        w.bit(used.len() == 2);
        let wide = used[0] >= 2;
        w.bit(wide);
        if wide {
            w.bits(8, used[0] as u32);
        } else {
            w.bits(1, used[0] as u32);
        }
        if used.len() == 2 {
            w.bits(8, used[1] as u32);
        }
        return Ok(());
    }

    w.bit(false);

    
    
    let mut sequence: Vec<(u32, u32)> = Vec::new(); 
    let mut i = 0usize;
    while i < lengths.len() {
        let value = lengths[i];
        let mut run = 1usize;
        while i + run < lengths.len() && lengths[i + run] == value {
            run += 1;
        }
        if value == 0 {
            let mut left = run;
            while left >= 11 {
                let take = left.min(138);
                sequence.push((18, (take - 11) as u32));
                left -= take;
            }
            if left >= 3 {
                sequence.push((17, (left - 3) as u32));
                left = 0;
            }
            for _ in 0..left {
                sequence.push((0, 0));
            }
        } else {
            sequence.push((value as u32, 0));
            let mut left = run - 1;
            while left >= 3 {
                let take = left.min(6);
                sequence.push((16, (take - 3) as u32));
                left -= take;
            }
            for _ in 0..left {
                sequence.push((value as u32, 0));
            }
        }
        i += run;
    }

    let mut freq = [0u32; 19];
    for &(symbol, _) in &sequence {
        freq[symbol as usize] += 1;
    }
    let cl_lengths = code_lengths(&freq, 7);

    
    
    let mut count = 4usize;
    for (slot, &order) in CODE_LENGTH_ORDER.iter().enumerate() {
        if cl_lengths[order] > 0 {
            count = (slot + 1).max(4);
        }
    }
    w.bits(4, (count - 4) as u32);
    for &order in CODE_LENGTH_ORDER.iter().take(count) {
        w.bits(3, cl_lengths[order] as u32);
    }

    
    
    w.bit(false);

    let codes = canonical(&cl_lengths);
    for &(symbol, extra) in &sequence {
        let (code, len) = codes[symbol as usize];
        w.bits(len, code);
        match symbol {
            16 => w.bits(2, extra),
            17 => w.bits(3, extra),
            18 => w.bits(7, extra),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Token { Literal(u32), Copy(usize, usize) }

fn prefix(value: usize) -> (usize, u32, u32) {
    if value <= 4 { return (value - 1, 0, 0); }
    let v = value - 1;
    let bits = (usize::BITS - 1 - v.leading_zeros()) as usize;
    let extra = bits - 1;
    let half = (v >> extra) & 1;
    let code = 2 + 2 * extra + half;
    let base = (2 + half) << extra;
    (code, extra as u32, (v - base) as u32)
}

fn tokens(pixels: &[u32], chain: usize) -> Vec<Token> {
    use std::collections::HashMap;
    let mut last: HashMap<(u32,u32), usize> = HashMap::new();
    let mut previous = vec![usize::MAX; pixels.len()];
    let mut out = Vec::new();
    let mut i = 0;
    while i < pixels.len() {
        let mut best = (0, 0);
        if i + 2 < pixels.len() {
            let key = (pixels[i], pixels[i+1]);
            let mut candidate = last.get(&key).copied().unwrap_or(usize::MAX);
            let limit = (pixels.len() - i).min(4096);
            for _ in 0..chain {
                if candidate == usize::MAX { break; }
                let distance = i - candidate;
                if distance > MAX_DISTANCE { break; }
                let mut n = 0;
                while n < limit && pixels[candidate+n] == pixels[i+n] { n += 1; }
                if n > best.0 { best = (n, distance); }
                if n == limit { break; }
                candidate = previous[candidate];
            }
        }
        let step = if best.0 >= 3 {
            out.push(Token::Copy(best.0, best.1)); best.0
        } else { out.push(Token::Literal(pixels[i])); 1 };
        for at in i..i+step {
            if at + 1 < pixels.len() {
                let key = (pixels[at], pixels[at+1]);
                previous[at] = last.insert(key, at).unwrap_or(usize::MAX);
            }
        }
        i += step;
    }
    out
}

fn distance_code(distance: usize, width: usize) -> usize {
    if distance == width { 1 } else if distance == 1 { 2 } else { distance + 120 }
}




const MAX_GROUPS: usize = 4;

const GROUP_BITS: u32 = 6;

fn write_stream(w: &mut BitWriter, pixels: &[u32], width: usize, top: bool, chain: usize) -> Result<(), String> {
    let height = if width == 0 { 0 } else { pixels.len() / width };
    let t_match = std::time::Instant::now();
    let tokens = tokens(pixels, chain);
    P_MATCH.fetch_add(t_match.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    
    let mut starts = Vec::with_capacity(tokens.len());
    let mut pos = 0usize;
    for t in &tokens {
        starts.push(pos);
        pos += match t {
            Token::Literal(_) => 1,
            Token::Copy(n, _) => *n,
        };
    }

    let mut size_bits = 0u32;
    let mut mw = 1usize;
    let mut tile_group: Vec<u8> = vec![0];
    if top && height > 0 {
        let (sb, mwv, groups) = choose_groups(&tokens, &starts, width, height);
        size_bits = sb;
        mw = mwv;
        tile_group = groups;
    }
    let ngroups = tile_group.iter().copied().max().unwrap_or(0) as usize + 1;

    let mut hists = vec![new_hist(); ngroups];
    for (k, &t) in tokens.iter().enumerate() {
        let g = group_of(&tile_group, starts[k], width, size_bits, mw);
        add_token(&mut hists[g], t, width);
    }
    for h in &mut hists {
        for ch in h.iter_mut() {
            if ch.iter().all(|&n| n == 0) {
                ch[0] = 1;
            }
        }
    }
    let t_huff = std::time::Instant::now();
    let lengths: Vec<Vec<Vec<u16>>> =
        hists.iter().map(|h| h.iter().map(|c| code_lengths(c, MAX_CODE_LEN)).collect()).collect();
    P_HUFF.fetch_add(t_huff.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);

    if top {
        if ngroups > 1 {
            
            
            
            w.bit(true);
            w.bits(3, size_bits - 2);
            let mut map = Vec::with_capacity(tile_group.len());
            for &g in &tile_group {
                let g = g as u32;
                map.push(0xff00_0000 | ((g >> 8) << 16) | ((g & 0xff) << 8));
            }
            w.bit(false); 
            write_stream(w, &map, mw, false, 0)?;
        } else {
            w.bit(false);
        }
    }
    for l in &lengths {
        for ch in l {
            write_tree(w, ch)?;
        }
    }
    let codes: Vec<Vec<Vec<(u32, u32)>>> =
        lengths.iter().map(|l| l.iter().map(|c| canonical(c)).collect()).collect();
    for (k, &t) in tokens.iter().enumerate() {
        let g = group_of(&tile_group, starts[k], width, size_bits, mw);
        let cd = &codes[g];
        match t {
            Token::Literal(p) => {
                let (code, len) = cd[0][((p >> 8) & 255) as usize];
                w.bits(len, code);
                let (code, len) = cd[1][((p >> 16) & 255) as usize];
                w.bits(len, code);
                let (code, len) = cd[2][(p & 255) as usize];
                w.bits(len, code);
                let (code, len) = cd[3][(p >> 24) as usize];
                w.bits(len, code);
            }
            Token::Copy(n, d) => {
                let (code, bits, extra) = prefix(n);
                let (c, l) = cd[0][256 + code];
                w.bits(l, c);
                w.bits(bits, extra);
                let (code, bits, extra) = prefix(distance_code(d, width));
                let (c, l) = cd[4][code];
                w.bits(l, c);
                w.bits(bits, extra);
            }
        }
    }
    Ok(())
}


fn new_hist() -> Vec<Vec<u32>> {
    vec![vec![0u32; 280], vec![0; 256], vec![0; 256], vec![0; 256], vec![0; 40]]
}


fn add_token(hist: &mut [Vec<u32>], token: Token, width: usize) {
    match token {
        Token::Literal(p) => {
            hist[0][((p >> 8) & 255) as usize] += 1;
            hist[1][((p >> 16) & 255) as usize] += 1;
            hist[2][(p & 255) as usize] += 1;
            hist[3][(p >> 24) as usize] += 1;
        }
        Token::Copy(n, d) => {
            hist[0][256 + prefix(n).0] += 1;
            hist[4][prefix(distance_code(d, width)).0] += 1;
        }
    }
}


fn group_of(tile_group: &[u8], pos: usize, width: usize, size_bits: u32, mw: usize) -> usize {
    if tile_group.len() <= 1 || width == 0 {
        return 0;
    }
    let y = pos / width;
    let x = pos % width;
    let tile = (y >> size_bits) * mw + (x >> size_bits);
    tile_group.get(tile).copied().unwrap_or(0) as usize
}










fn choose_groups(tokens: &[Token], starts: &[usize], width: usize, height: usize) -> (u32, usize, Vec<u8>) {
    let sb = GROUP_BITS;
    let mw = (width + (1usize << sb) - 1) >> sb;
    let mh = (height + (1usize << sb) - 1) >> sb;
    let ntiles = mw * mh;
    if ntiles <= 1 {
        return (sb, mw, vec![0]);
    }
    let mut tile_hists = vec![new_hist(); ntiles];
    for (k, &t) in tokens.iter().enumerate() {
        let pos = starts[k];
        let y = pos / width;
        let x = pos % width;
        let tile = (y >> sb) * mw + (x >> sb);
        if tile < ntiles {
            add_token(&mut tile_hists[tile], t, width);
        }
    }
    let k = MAX_GROUPS.min(ntiles);
    
    
    let mut order: Vec<usize> = (0..ntiles).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(hist_total(&tile_hists[i])));
    let mut cents: Vec<Vec<Vec<u32>>> = Vec::with_capacity(k);
    for j in 0..k {
        cents.push(tile_hists[order[j * ntiles / k]].clone());
    }
    let mut assign = vec![0u8; ntiles];
    for _ in 0..3 {
        let costs: Vec<Vec<i64>> = cents.iter().map(|c| cost_table(c)).collect();
        for (t, h) in tile_hists.iter().enumerate() {
            let mut best = (i64::MAX, 0usize);
            for (g, ct) in costs.iter().enumerate() {
                let c = hist_cost(h, ct);
                if c < best.0 {
                    best = (c, g);
                }
            }
            assign[t] = best.1 as u8;
        }
        let mut sums = vec![new_hist(); k];
        for (t, h) in tile_hists.iter().enumerate() {
            let g = assign[t] as usize;
            for ch in 0..5 {
                for sym in 0..sums[g][ch].len() {
                    sums[g][ch][sym] += h[ch][sym];
                }
            }
        }
        for (g, sum) in sums.iter().enumerate() {
            if sum.iter().any(|ch| ch.iter().any(|&n| n > 0)) {
                cents[g] = sum.clone();
            }
        }
    }
    
    let mut seen = [false; MAX_GROUPS];
    for &g in &assign {
        seen[g as usize] = true;
    }
    let mut remap = [0u8; MAX_GROUPS];
    let mut next = 0u8;
    for (g, &used) in seen.iter().enumerate() {
        if used {
            remap[g] = next;
            next += 1;
        }
    }
    for a in &mut assign {
        *a = remap[*a as usize];
    }
    (sb, mw, assign)
}

fn hist_total(h: &[Vec<u32>]) -> u64 {
    h.iter().map(|ch| ch.iter().map(|&n| n as u64).sum::<u64>()).sum()
}


fn cost_table(c: &[Vec<u32>]) -> Vec<i64> {
    let total: u64 = hist_total(c).max(1);
    let log_total = (total as f64).log2();
    c.iter()
        .flat_map(|ch| {
            ch.iter().map(move |&n| {
                if n == 0 {
                    
                    
                    
                    
                    ((log_total + 10.0) * 16.0) as i64
                } else {
                    ((log_total - (n as f64).log2()) * 16.0) as i64
                }
            })
        })
        .collect()
}

fn hist_cost(h: &[Vec<u32>], table: &[i64]) -> i64 {
    let mut cost = 0i64;
    let mut i = 0usize;
    for ch in h {
        for &n in ch {
            if n > 0 {
                cost += n as i64 * table[i];
            }
            i += 1;
        }
    }
    cost
}


fn residuals(pixels: &[u32], width: usize, mode: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity(pixels.len());
    for (i, &p) in pixels.iter().enumerate() {
        let x = i % width;
        let prediction = if i == 0 { 0xff00_0000 }
            else if i < width { pixels[i-1] }
            else if x == 0 { pixels[i-width] }
            else if mode == 1 { pixels[i-1] }
            else if mode == 2 { pixels[i-width] }
            else {
                let (l,t,tl) = (pixels[i-1], pixels[i-width], pixels[i-width-1]);
                let mut v = 0;
                for shift in [0,8,16,24] {
                    let channel = |p: u32| ((p >> shift) & 255) as i32;
                    v |= ((channel(l) + channel(t) - channel(tl)).clamp(0,255) as u32) << shift;
                }
                v
            };
        let mut delta = 0;
        for shift in [0,8,16,24] {
            delta |= (((p >> shift) as u8).wrapping_sub((prediction >> shift) as u8) as u32) << shift;
        }
        out.push(delta);
    }
    out
}

fn subtract_green(pixels: &[u32]) -> Vec<u32> {
    pixels.iter().map(|&p| {
        let g = (p >> 8) as u8;
        let r = ((p >> 16) as u8).wrapping_sub(g);
        let b = (p as u8).wrapping_sub(g);
        (p & 0xff00_ff00) | ((r as u32) << 16) | b as u32
    }).collect()
}



const TILE_BITS: u32 = 9;



fn predicted(pixels: &[u32], width: usize, i: usize, mode: u32) -> u32 {
    if i == 0 {
        return 0xff00_0000;
    }
    let x = i % width;
    if i < width {
        return pixels[i - 1];
    }
    if x == 0 {
        return pixels[i - width];
    }
    match mode {
        0 => 0xff00_0000, 
        1 => pixels[i - 1],
        2 => pixels[i - width],
        _ => {
            let (l, t, tl) = (pixels[i - 1], pixels[i - width], pixels[i - width - 1]);
            let mut v = 0u32;
            for shift in [0, 8, 16, 24] {
                let ch = |q: u32| ((q >> shift) & 255) as i32;
                v |= ((ch(l) + ch(t) - ch(tl)).clamp(0, 255) as u32) << shift;
            }
            v
        }
    }
}


fn residual(pixels: &[u32], width: usize, i: usize, mode: u32) -> u32 {
    let p = pixels[i];
    let q = predicted(pixels, width, i, mode);
    let mut d = 0u32;
    for shift in [0, 8, 16, 24] {
        d |= ((((p >> shift) as u8).wrapping_sub((q >> shift) as u8)) as u32) << shift;
    }
    d
}









fn tile_residuals(pixels: &[u32], width: usize, height: usize) -> (Vec<u32>, Vec<u32>) {
    let side = 1usize << TILE_BITS;
    let tw = width.div_ceil(side);
    let th = height.div_ceil(side);
    let mut map = vec![0u32; tw * th];
    let mut out = vec![0u32; pixels.len()];
    for ty in 0..th {
        for tx in 0..tw {
            let x0 = tx * side;
            let x1 = (x0 + side).min(width);
            let y0 = ty * side;
            let y1 = (y0 + side).min(height);
            let mut best = (f64::INFINITY, 0u32);
            for mode in [0u32, 1, 2, 12] {
                let mut hist = [0u32; 4 * 256];
                for y in y0..y1 {
                    for x in x0..x1 {
                        let d = residual(pixels, width, y * width + x, mode);
                        for (c, shift) in [0usize, 8, 16, 24].into_iter().enumerate() {
                            hist[c * 256 + ((d >> shift) as u8) as usize] += 1;
                        }
                    }
                }
                let n = ((x1 - x0) * (y1 - y0)) as f64;
                let mut cost = 0.0f64;
                for &count in hist.iter() {
                    if count > 0 {
                        cost -= count as f64 * (count as f64 / n).log2();
                    }
                }
                if cost < best.0 {
                    best = (cost, mode);
                }
            }
            map[ty * tw + tx] = 0xff00_0000 | (best.1 << 8);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = y * width + x;
                    out[i] = residual(pixels, width, i, best.1);
                }
            }
        }
    }
    (map, out)
}

fn body_for(width: u32, height: u32, alpha: bool, pixels: &[u32], mode: Option<u32>, sg: bool, chain: usize, tiles: bool) -> Result<Vec<u8>, String> {
    let green_applied;
    let pixels: &[u32] = if sg { green_applied = subtract_green(pixels); &green_applied } else { pixels };
    let mut w = BitWriter::new();
    w.bits(8, 0x2f);
    w.bits(14, width - 1);
    w.bits(14, height - 1);
    w.bit(alpha);
    w.bits(3, 0);
    if sg { w.bit(true); w.bits(2, 2); }
    let transformed;
    let coded = if tiles {
        w.bit(true);
        w.bits(2, 0); 
        w.bits(3, TILE_BITS - 2); 
        let t_tile = std::time::Instant::now();
        let (map, residuals) = tile_residuals(pixels, width as usize, height as usize);
        P_TILE.fetch_add(t_tile.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        w.bit(false); 
        write_stream(&mut w, &map, width.div_ceil(512) as usize, false, 0)?;
        transformed = residuals;
        &transformed
    } else if let Some(mode) = mode {
        w.bit(true);
        w.bits(2, 0); 
        w.bits(3, 7); 
        let tiles = width.div_ceil(512) * height.div_ceil(512);
        let map = vec![0xff00_0000 | (mode << 8); tiles as usize];
        w.bit(false); 
        write_stream(&mut w, &map, width.div_ceil(512) as usize, false, 0)?;
        transformed = residuals(pixels, width as usize, mode);
        &transformed
    } else { pixels };
    w.bit(false); 
    w.bit(false); 
    write_stream(&mut w, coded, width as usize, true, chain)?;
    Ok(w.finish())
}

























pub const CHAIN: usize = 16;

pub fn encode_lossless(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    encode_lossless_tuned(width, height, rgba, CHAIN)
}




pub fn encode_lossless_with_icc(
    width: u32,
    height: u32,
    rgba: &[u8],
    icc: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    encode_lossless_meta(width, height, rgba, CHAIN, icc, None)
}




pub fn encode_lossless_with_meta(
    width: u32,
    height: u32,
    rgba: &[u8],
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    encode_lossless_meta(width, height, rgba, CHAIN, icc, exif)
}



pub fn encode_lossless_tuned(width: u32, height: u32, rgba: &[u8], chain: usize) -> Result<Vec<u8>, String> {
    encode_lossless_meta(width, height, rgba, chain, None, None)
}

fn encode_lossless_meta(
    width: u32,
    height: u32,
    rgba: &[u8],
    chain: usize,
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("vp8l: a picture with no pixels cannot be written".to_string());
    }
    if width > 16_384 || height > 16_384 {
        return Err(format!(
            "vp8l: {width} x {height} is past the format's 16384 pixel limit"
        ));
    }
    let expect = width as usize * height as usize * 4;
    if rgba.len() != expect {
        return Err(format!(
            "vp8l: {} bytes for a {width} x {height} picture, which needs {expect}",
            rgba.len()
        ));
    }
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    let mut alpha = false;
    for pixel in rgba.as_chunks::<4>().0 {
        let a = pixel[3];
        if a != 255 {
            alpha = true;
        }
        pixels.push(((a as u32) << 24) | ((pixel[0] as u32) << 16) | ((pixel[1] as u32) << 8) | pixel[2] as u32);
    }

    
    
    
    
    
    let mut body = body_for(width, height, alpha, &pixels, None, false, chain, false)?;
    for sg in [false, true] {
        let candidate = body_for(width, height, alpha, &pixels, None, sg, chain, true)?;
        if candidate.len() < body.len() {
            body = candidate;
        }
    }

    
    
    let mut chunks: Vec<u8> = Vec::new();
    if icc.is_some() || exif.is_some() {
        
        
        
        
        let mut vp8x = [0u8; 10];
        vp8x[0] = (if icc.is_some() { 0x20 } else { 0 })
            | (if exif.is_some() { 0x08 } else { 0 })
            | if alpha { 0x10 } else { 0 };
        let (cw, ch) = (width - 1, height - 1);
        vp8x[4] = cw as u8;
        vp8x[5] = (cw >> 8) as u8;
        vp8x[6] = (cw >> 16) as u8;
        vp8x[7] = ch as u8;
        vp8x[8] = (ch >> 8) as u8;
        vp8x[9] = (ch >> 16) as u8;
        push_chunk(&mut chunks, b"VP8X", &vp8x);
        if let Some(profile) = icc {
            push_chunk(&mut chunks, b"ICCP", profile);
        }
    }
    push_chunk(&mut chunks, b"VP8L", &body);
    
    
    if let Some(block) = exif {
        push_chunk(&mut chunks, b"EXIF", block);
    }

    let mut out = Vec::with_capacity(chunks.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + chunks.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&chunks);
    Ok(out)
}



fn push_chunk(out: &mut Vec<u8>, fourcc: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() & 1 == 1 {
        out.push(0);
    }
}


