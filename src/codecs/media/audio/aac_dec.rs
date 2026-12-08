










use crate::codecs::media::util::{err, Result};
use super::aac::*;
use super::aac_tables;
use std::f64::consts::PI;

const TNS_MAX_BANDS_LONG: [usize; 12] = [31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39];
const TNS_MAX_BANDS_SHORT: [usize; 12] = [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14];






struct Fft { n: usize, rev: Vec<u32>, stages: Vec<(Vec<f32>, Vec<f32>)> }
impl Fft {
    fn new(n: usize) -> Fft {
        let bits = n.trailing_zeros();
        let rev = (0..n as u32).map(|i| if bits == 0 { 0 } else { i.reverse_bits() >> (32 - bits) }).collect();
        let mut stages = Vec::new();
        let mut len = 8;
        while len <= n {
            let half = len / 2;
            let wr = (0..half).map(|k| (-2.0 * PI * k as f64 / len as f64).cos() as f32).collect();
            let wi = (0..half).map(|k| (-2.0 * PI * k as f64 / len as f64).sin() as f32).collect();
            stages.push((wr, wi));
            len <<= 1;
        }
        Fft { n, rev, stages }
    }
    
    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        
        let mut s = 0;
        while s < n {
            let (a0r, a0i, a1r, a1i, a2r, a2i, a3r, a3i) = (re[s], im[s], re[s + 1], im[s + 1], re[s + 2], im[s + 2], re[s + 3], im[s + 3]);
            let (b0r, b0i, b1r, b1i) = (a0r + a1r, a0i + a1i, a0r - a1r, a0i - a1i);
            let (b2r, b2i, b3r, b3i) = (a2r + a3r, a2i + a3i, a2r - a3r, a2i - a3i);
            re[s] = b0r + b2r; im[s] = b0i + b2i;
            re[s + 2] = b0r - b2r; im[s + 2] = b0i - b2i;
            
            re[s + 1] = b1r + b3i; im[s + 1] = b1i - b3r;
            re[s + 3] = b1r - b3i; im[s + 3] = b1i + b3r;
            s += 4;
        }
        let mut len = 8;
        for (wr, wi) in &self.stages {
            let half = len / 2;
            let mut s = 0;
            while s < n {
                let (lo_r, hi_r) = re[s..s + len].split_at_mut(half);
                let (lo_i, hi_i) = im[s..s + len].split_at_mut(half);
                crate::codecs::simd::butterfly(lo_r, lo_i, hi_r, hi_i, wr, wi);
                s += len;
            }
            len <<= 1;
        }
    }
}


struct Dct4 { n: usize, fft: Fft, c1: Vec<f32>, s1: Vec<f32>, c2: Vec<f32>, s2: Vec<f32>, re: Vec<f32>, im: Vec<f32> }
impl Dct4 {
    fn new(n: usize) -> Dct4 {
        let f = |scale: fn(usize) -> f64, g: fn(f64) -> f64| -> Vec<f32> { (0..n / 2).map(|k| g(-PI * scale(k) / (4 * n) as f64) as f32).collect() };
        let _ = f;
        let c1 = (0..n / 2).map(|k| (-PI * (4 * k + 1) as f64 / (4 * n) as f64).cos() as f32).collect();
        let s1 = (0..n / 2).map(|k| (-PI * (4 * k + 1) as f64 / (4 * n) as f64).sin() as f32).collect();
        let c2 = (0..n / 2).map(|k| (-PI * k as f64 / n as f64).cos() as f32).collect();
        let s2 = (0..n / 2).map(|k| (-PI * k as f64 / n as f64).sin() as f32).collect();
        Dct4 { n, fft: Fft::new(n / 2), c1, s1, c2, s2, re: vec![0.0; n / 2], im: vec![0.0; n / 2] }
    }
    
    fn run(&mut self, x: &[f32], y: &mut [f32]) {
        let n = self.n;
        let h = n / 2;
        for k in 0..h {
            let (c, s) = (self.c1[k], self.s1[k]);
            let (a, b) = (x[2 * k], x[n - 1 - 2 * k]);
            let d = self.fft.rev[k] as usize;
            self.re[d] = a * c - b * s;
            self.im[d] = a * s + b * c;
        }
        self.fft.run(&mut self.re, &mut self.im);
        for k in 0..h {
            let (c, s) = (self.c2[k], self.s2[k]);
            let (a, b) = (self.re[k], self.im[k]);
            y[2 * k] = a * c - b * s;
            y[n - 1 - 2 * k] = -(a * s + b * c);
        }
    }
}


struct Imdct { n: usize, dct: Dct4, tmp: Vec<f32> }
impl Imdct {
    fn new(n: usize) -> Imdct { Imdct { n, dct: Dct4::new(n), tmp: vec![0.0; n] } }
    fn run(&mut self, x: &[f32], out: &mut [f32]) {
        let n = self.n;
        self.dct.run(x, &mut self.tmp);
        let sc = 1.0 / n as f32;
        let y = &self.tmp;
        let h = n / 2;
        for i in 0..h { out[i] = y[h + i] * sc; }
        for i in h..3 * h { out[i] = -y[3 * h - 1 - i] * sc; }
        for i in 3 * h..2 * n { out[i] = -y[i - 3 * h] * sc; }
    }
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    let mut k = 1.0;
    while term > 1e-20 * sum { term *= q / (k * k); sum += term; k += 1.0; }
    sum
}


fn kbd_rise(n: usize, alpha: f64) -> Vec<f32> {
    let w: Vec<f64> = (0..=n).map(|i| { let r = 2.0 * i as f64 / n as f64 - 1.0; bessel_i0(PI * alpha * (1.0 - r * r).max(0.0).sqrt()) }).collect();
    let total: f64 = w.iter().sum();
    let mut acc = 0.0;
    (0..n).map(|i| { acc += w[i]; (acc / total).sqrt() as f32 }).collect()
}
fn sine_rise(n: usize) -> Vec<f32> { (0..n).map(|i| (PI * (i as f64 + 0.5) / (2 * n) as f64).sin() as f32).collect() }



#[derive(Clone, Default)]
struct TnsFilter { length: usize, order: usize, down: bool, lpc: [f32; 24] }

#[derive(Default)]
struct Ics {
    info: IcsInfo,
    num_swb: usize,
    cb: Vec<u8>,
    sf: Vec<i32>,
    q: Vec<i32>,
    pulse: Option<(usize, Vec<(usize, i32)>)>,
    tns: Vec<Vec<TnsFilter>>,
}

pub struct AacDecoder {
    fs_index: usize,
    books: Vec<BookIdx>,
    tuples: Vec<Vec<[i8; 4]>>,
    sf_book: BookIdx,
    pow43: Vec<f32>,
    pow2: Vec<f32>, 
    long: Imdct,
    short: Imdct,
    win_long: [Vec<f32>; 2],
    win_short: [Vec<f32>; 2],
    overlap: Vec<Vec<f32>>,
    prev_shape: Vec<u8>,
    rng: u32,
    channels: usize,
    buf: Vec<f32>,
    sbuf: Vec<f32>,
}

fn sign_extend(v: u32, bits: u32) -> i32 { if v >> (bits - 1) & 1 == 1 { v as i32 - (1 << bits) } else { v as i32 } }

impl AacDecoder {
    pub fn new(sample_rate: u32, channels: usize) -> Result<AacDecoder> {
        let fs_index = SAMPLE_RATES.iter().position(|&r| r == sample_rate).ok_or_else(|| crate::codecs::media::util::MediaError("aac: unknown sample rate".into()))?;
        if fs_index >= 12 { return err("aac: 7350 Hz is not covered by the band tables"); }
        if channels == 0 || channels > 2 { return err("aac: only mono and stereo layouts are supported"); }
        let books = (0..12).map(|n| book_index(aac_tables::book(n))).collect();
        let sf_book = book_index(&aac_tables::HCOD_SF[..]);
        
        let tuples: Vec<Vec<[i8; 4]>> = (0..12).map(|cb| {
            if cb == 0 { return Vec::new(); }
            let dim = aac_tables::DIM[cb];
            let lav = aac_tables::LAV[cb];
            let (m, off) = if aac_tables::UNSIGNED[cb] { (lav + 1, 0i32) } else { (2 * lav + 1, lav as i32) };
            (0..aac_tables::book(cb).len() as u32).map(|idx| {
                let mut rem = idx; let mut v = [0i8; 4];
                for k in 0..dim { v[dim - 1 - k] = ((rem % m) as i32 - off) as i8; rem /= m; }
                v
            }).collect()
        }).collect();
        let pow43 = (0..8192 + 16).map(|i| (i as f64).powf(4.0 / 3.0) as f32).collect();
        let pow2 = (0..600).map(|i| 2f64.powf((i as f64 - 256.0) / 4.0) as f32).collect();
        Ok(AacDecoder {
            fs_index, books, tuples, sf_book, pow43, pow2,
            long: Imdct::new(1024), short: Imdct::new(128),
            win_long: [sine_rise(1024), kbd_rise(1024, 4.0)],
            win_short: [sine_rise(128), kbd_rise(128, 6.0)],
            overlap: vec![vec![0.0; 1024]; channels], prev_shape: vec![0; channels],
            rng: 0x1f2e3d4c, channels, buf: vec![0.0; 2048], sbuf: vec![0.0; 256],
        })
    }

    fn parse_ics(&mut self, b: &mut Bits, shared: Option<&IcsInfo>) -> Result<Ics> {
        let fs = self.fs_index;
        let global_gain = b.read(8)? as i32;
        let info = match shared { Some(i) => *i, None => ics_info(b, fs)? };
        let short = info.window_seq == EIGHT_SHORT;
        let num_swb = if short { aac_tables::NUM_SWB_SHORT[fs] } else { aac_tables::NUM_SWB_LONG[fs] };
        let row: &[u16] = if short { aac_tables::SWB_SHORT[fs] } else { aac_tables::SWB_LONG[fs] };
        let (len_bits, esc_val) = if short { (3u32, 7usize) } else { (5u32, 31usize) };
        let mut cb = vec![0u8; info.num_groups * num_swb];
        for g in 0..info.num_groups {
            let mut k = 0usize;
            while k < info.max_sfb {
                let codebook = b.read(4)? as u8;
                let mut len = 0usize;
                loop { let inc = b.read(len_bits)? as usize; len += inc; if inc != esc_val { break; } }
                if codebook == 12 { return err("aac: reserved codebook 12"); }
                if len == 0 || k + len > info.max_sfb { return err("aac: section runs past max_sfb"); }
                for i in 0..len { cb[g * num_swb + k + i] = codebook; }
                k += len;
            }
        }
        
        let mut sf = vec![0i32; info.num_groups * num_swb];
        let mut last_sf = global_gain;
        let mut last_nrg = global_gain - 90 - 256;
        let mut last_is = 0i32;
        let mut noise_pcm = true;
        for g in 0..info.num_groups {
            for sfb in 0..info.max_sfb {
                let c = cb[g * num_swb + sfb];
                if c == 0 { continue; }
                let idx = g * num_swb + sfb;
                if c == 13 {
                    if noise_pcm { noise_pcm = false; last_nrg += b.read(9)? as i32; }
                    else { last_nrg += huff_sf(b, &self.sf_book)? as i32 - 60; }
                    sf[idx] = last_nrg;
                } else if c >= 14 {
                    last_is += huff_sf(b, &self.sf_book)? as i32 - 60;
                    sf[idx] = last_is;
                } else {
                    last_sf += huff_sf(b, &self.sf_book)? as i32 - 60;
                    if !(0..=255).contains(&last_sf) { return err("aac: scalefactor out of range"); }
                    sf[idx] = last_sf;
                }
            }
        }
        let mut ics = Ics { info, num_swb, cb, sf, q: vec![0; 1024], pulse: None, tns: Vec::new() };
        
        if b.read(1)? == 1 {
            if short { return err("aac: pulse data in a short window"); }
            let n = b.read(2)? as usize + 1;
            let start_sfb = b.read(6)? as usize;
            if start_sfb >= num_swb { return err("aac: pulse start band out of range"); }
            let mut v = Vec::new();
            for _ in 0..n { let off = b.read(5)? as usize; let amp = b.read(4)? as i32; v.push((off, amp)); }
            ics.pulse = Some((start_sfb, v));
        }
        
        if b.read(1)? == 1 {
            for _w in 0..info.num_windows {
                let n_filt = b.read(if short { 1 } else { 2 })? as usize;
                let mut filts = Vec::new();
                if n_filt > 0 {
                    let coef_res = b.read(1)?;
                    for _ in 0..n_filt {
                        let length = b.read(if short { 4 } else { 6 })? as usize;
                        let order = b.read(if short { 3 } else { 5 })? as usize;
                        let mut f = TnsFilter { length, order, ..Default::default() };
                        if order > 0 {
                            if order > 20 { return err("aac: tns order too large"); }
                            f.down = b.read(1)? == 1;
                            let compress = b.read(1)?;
                            let res_bits = 3 + coef_res;
                            let cbits = res_bits - compress;
                            let mut par = [0f64; 24];
                            for m in 0..order {
                                let idx = sign_extend(b.read(cbits)?, cbits);
                                let iq = if idx >= 0 { ((1u32 << (res_bits - 1)) as f64 - 0.5) / (PI / 2.0) } else { ((1u32 << (res_bits - 1)) as f64 + 0.5) / (PI / 2.0) };
                                par[m] = (idx as f64 / iq).sin();
                            }
                            
                            let mut a = [0f64; 25];
                            a[0] = 1.0;
                            for m in 1..=order {
                                let k = par[m - 1];
                                let prev = a;
                                a[m] = k;
                                for i in 1..m { a[i] = prev[i] + k * prev[m - i]; }
                            }
                            for i in 0..order { f.lpc[i] = a[i + 1] as f32; }
                        }
                        filts.push(f);
                    }
                }
                ics.tns.push(filts);
            }
        }
        if b.read(1)? == 1 { return err("aac: gain control data in an LC stream"); }
        
        let lay = |g_first_win: usize, j: usize, sfb: usize, k: usize| -> usize {
            if short { (g_first_win + j) * 128 + row[sfb] as usize + k } else { row[sfb] as usize + k }
        };
        let mut first_win = 0usize;
        for g in 0..info.num_groups {
            let glen = info.group_len[g];
            for sfb in 0..info.max_sfb {
                let codebook = ics.cb[g * num_swb + sfb] as usize;
                if codebook == 0 || codebook >= 13 { continue; }
                let dim = aac_tables::DIM[codebook];
                let width = (row[sfb + 1] - row[sfb]) as usize;
                let _lav = aac_tables::LAV[codebook];
                let (mut j, mut kk) = (0usize, 0usize);
                let total = width * glen;
                let mut i = 0;
                while i < total {
                    let v = huff(b, &[], &self.books[codebook])?;
                    let tv = self.tuples[codebook][v];
                    let mut vals = [tv[0] as i32, tv[1] as i32, tv[2] as i32, tv[3] as i32];
                    if aac_tables::UNSIGNED[codebook] {
                        let nz = vals[..dim].iter().filter(|&&x| x != 0).count() as u32;
                        if nz > 0 {
                            let mut sg = b.read(nz)? << (32 - nz);
                            for k in 0..dim { if vals[k] != 0 { if sg & 0x8000_0000 != 0 { vals[k] = -vals[k]; } sg <<= 1; } }
                        }
                        if codebook == 11 {
                            for k in 0..dim {
                                if vals[k].unsigned_abs() == 16 {
                                    let mut n = 0u32;
                                    while b.bit()? == 1 { n += 1; if n > 12 { return err("aac: escape prefix too long"); } }
                                    let mag = (1i32 << (n + 4)) + b.read(n + 4)? as i32;
                                    if mag > 8191 { return err("aac: escape value above 8191"); }
                                    vals[k] = if vals[k] < 0 { -mag } else { mag };
                                }
                            }
                        }
                    }
                    for t in 0..dim { ics.q[lay(first_win, j, sfb, kk + t)] = vals[t]; }
                    i += dim; kk += dim;
                    if kk >= width { kk = 0; j += 1; }
                }
            }
            first_win += glen;
        }
        
        if let Some((start_sfb, v)) = &ics.pulse {
            let mut pos = row[*start_sfb] as usize;
            for &(off, amp) in v {
                pos += off;
                if pos >= 1024 { return err("aac: pulse position out of range"); }
                if ics.q[pos] > 0 { ics.q[pos] += amp } else { ics.q[pos] -= amp }
            }
        }
        Ok(ics)
    }

    
    fn dequant(&mut self, ics: &Ics, spec: &mut [f32; 1024]) -> Result<()> {
        let fs = self.fs_index;
        let info = &ics.info;
        let short = info.window_seq == EIGHT_SHORT;
        let row: &[u16] = if short { aac_tables::SWB_SHORT[fs] } else { aac_tables::SWB_LONG[fs] };
        let mut first_win = 0usize;
        for g in 0..info.num_groups {
            let glen = info.group_len[g];
            for sfb in 0..info.max_sfb {
                let idx = g * ics.num_swb + sfb;
                let c = ics.cb[idx];
                let width = (row[sfb + 1] - row[sfb]) as usize;
                for j in 0..glen {
                    let base = if short { (first_win + j) * 128 } else { 0 } + row[sfb] as usize;
                    if c == 0 || c >= 14 {  }
                    else if c == 13 {
                        let mut e = 0f64;
                        for k in 0..width {
                            self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
                            let r = self.rng as i32 as f32;
                            spec[base + k] = r; e += (r as f64) * (r as f64);
                        }
                        let scale = (2f64.powf(ics.sf[idx] as f64 * 0.25) / e.sqrt()) as f32;
                        for k in 0..width { spec[base + k] *= scale; }
                    } else {
                        let gain = self.pow2[(ics.sf[idx] - 100 + 256) as usize];
                        let pw = &self.pow43[..];
                        for (o, &q) in spec[base..base + width].iter_mut().zip(&ics.q[base..base + width]) {
                            let v = pw[(q.unsigned_abs() as usize).min(pw.len() - 1)] * gain;
                            *o = f32::from_bits(v.to_bits() | ((q as u32) & 0x8000_0000));
                        }
                    }
                }
            }
            first_win += glen;
        }
        
        let _ = first_win;
        Ok(())
    }

    fn tns(&self, ics: &Ics, spec: &mut [f32; 1024]) {
        if ics.tns.is_empty() { return; }
        let fs = self.fs_index;
        let info = &ics.info;
        let short = info.window_seq == EIGHT_SHORT;
        let row: &[u16] = if short { aac_tables::SWB_SHORT[fs] } else { aac_tables::SWB_LONG[fs] };
        let maxb = if short { TNS_MAX_BANDS_SHORT[fs] } else { TNS_MAX_BANDS_LONG[fs] };
        let lim = maxb.min(info.max_sfb);
        for (w, filts) in ics.tns.iter().enumerate() {
            let mut bottom = ics.num_swb;
            for f in filts {
                let top = bottom;
                bottom = top.saturating_sub(f.length);
                if f.order == 0 { continue; }
                let start = row[bottom.min(lim)] as usize + if short { w * 128 } else { 0 };
                let end = row[top.min(lim)] as usize + if short { w * 128 } else { 0 };
                if end <= start { continue; }
                let n = end - start;
                if f.down {
                    for m in 0..n {
                        let pos = end - 1 - m;
                        let mut acc = spec[pos];
                        for i in 1..=f.order.min(m) { acc -= f.lpc[i - 1] * spec[pos + i]; }
                        spec[pos] = acc;
                    }
                } else {
                    for m in 0..n {
                        let pos = start + m;
                        let mut acc = spec[pos];
                        for i in 1..=f.order.min(m) { acc -= f.lpc[i - 1] * spec[pos - i]; }
                        spec[pos] = acc;
                    }
                }
            }
        }
    }

    
    fn synth(&mut self, ch: usize, ics: &Ics, spec: &[f32; 1024], out: &mut [f32], stride: usize) {
        let info = &ics.info;
        let cur = info.window_shape as usize & 1;
        let prev = self.prev_shape[ch] as usize & 1;
        let buf = &mut self.buf;
        for v in buf.iter_mut() { *v = 0.0; }
        match info.window_seq {
            EIGHT_SHORT => {
                for w in 0..8 {
                    self.short.run(&spec[w * 128..w * 128 + 128], &mut self.sbuf);
                    let lw = if w == 0 { &self.win_short[prev] } else { &self.win_short[cur] };
                    let rw = &self.win_short[cur];
                    let off = 448 + 128 * w;
                    for i in 0..128 { buf[off + i] += self.sbuf[i] * lw[i]; }
                    for i in 0..128 { buf[off + 128 + i] += self.sbuf[128 + i] * rw[127 - i]; }
                }
            }
            seq => {
                self.long.run(&spec[..], &mut buf[..]);
                let lw = &self.win_long[prev];
                let rw = &self.win_long[cur];
                let sw_l = &self.win_short[prev];
                let sw_r = &self.win_short[cur];
                if seq == ONLY_LONG {
                    let (a, b) = buf.split_at_mut(1024);
                    for ((x, w), y) in a.iter_mut().zip(lw.iter()).zip(0..) { let _ = y; *x *= *w; }
                    for (x, w) in b.iter_mut().zip(rw.iter().rev()) { *x *= *w; }
                } else {
                    for i in 0..1024 {
                        let wl = if seq == LONG_STOP { if i < 448 { 0.0 } else if i < 576 { sw_l[i - 448] } else { 1.0 } } else { lw[i] };
                        let wr = if seq == LONG_START { if i < 448 { 1.0 } else if i < 576 { sw_r[127 - (i - 448)] } else { 0.0 } } else { rw[1023 - i] };
                        buf[i] *= wl;
                        buf[1024 + i] *= wr;
                    }
                }
            }
        }
        let ov = &mut self.overlap[ch];
        let (a, b) = buf.split_at(1024);
        if stride == 1 {
            for ((o, x), v) in out[..1024].iter_mut().zip(a).zip(ov.iter()) { *o = x + v; }
        } else {
            for ((o, x), v) in out[ch..].iter_mut().step_by(stride).zip(a).zip(ov.iter()) { *o = x + v; }
        }
        ov.copy_from_slice(b);
        self.prev_shape[ch] = info.window_shape;
    }

    
    pub fn decode_frame(&mut self, payload: &[u8]) -> Result<Vec<f32>> {
        let mut b = Bits::new(payload);
        let nch = self.channels;
        let mut out = vec![0f32; 1024 * nch];
        let mut ch = 0usize;
        loop {
            let id = b.read(3)?;
            match id {
                0 | 3 => {
                    let _tag = b.read(4)?;
                    if ch >= nch { return err("aac: more channels than the stream header declares"); }
                    let ics = self.parse_ics(&mut b, None)?;
                    let mut spec = [0f32; 1024];
                    self.dequant(&ics, &mut spec)?;
                    self.tns(&ics, &mut spec);
                    self.synth(ch, &ics, &spec, &mut out, nch);
                    ch += 1;
                }
                1 => {
                    let _tag = b.read(4)?;
                    if ch + 2 > nch { return err("aac: more channels than the stream header declares"); }
                    let common = b.read(1)? == 1;
                    let mut info = None;
                    let mut ms: Vec<bool> = Vec::new();
                    let mut ms_present = false;
                    if common {
                        let i = ics_info(&mut b, self.fs_index)?;
                        let m = b.read(2)?;
                        ms_present = m != 0;
                        if m == 3 { return err("aac: ms_mask_present reserved value"); }
                        ms = vec![m == 2; i.num_groups * i.max_sfb];
                        if m == 1 { for v in ms.iter_mut() { *v = b.read(1)? == 1; } }
                        info = Some(i);
                    }
                    let i0 = self.parse_ics(&mut b, info.as_ref())?;
                    let i1 = self.parse_ics(&mut b, info.as_ref())?;
                    let mut s0 = [0f32; 1024];
                    let mut s1 = [0f32; 1024];
                    self.dequant(&i0, &mut s0)?;
                    self.dequant(&i1, &mut s1)?;
                    if common { self.stereo(&i0, &i1, ms_present, &ms, &mut s0, &mut s1); }
                    self.tns(&i0, &mut s0);
                    self.tns(&i1, &mut s1);
                    self.synth(ch, &i0, &s0, &mut out, nch);
                    self.synth(ch + 1, &i1, &s1, &mut out, nch);
                    ch += 2;
                }
                2 => return err("aac: coupling channel element (not implemented)"),
                4 => {
                    let _tag = b.read(4)?;
                    let align = b.read(1)?;
                    let mut cnt = b.read(8)? as usize;
                    if cnt == 255 { cnt += b.read(8)? as usize; }
                    if align == 1 { let pad = (8 - (b.pos & 7)) & 7; let _ = b.read(pad as u32)?; }
                    for _ in 0..cnt { let _ = b.read(8)?; }
                }
                5 => return err("aac: program config element (not implemented)"),
                6 => {
                    let mut cnt = b.read(4)? as usize;
                    if cnt == 15 { cnt += b.read(8)? as usize - 1; }
                    for _ in 0..cnt { let _ = b.read(8)?; }
                }
                _ => break,
            }
        }
        if ch != nch { return err("aac: frame carried fewer channels than declared"); }
        Ok(out)
    }

    fn stereo(&self, i0: &Ics, i1: &Ics, ms_present: bool, ms: &[bool], s0: &mut [f32; 1024], s1: &mut [f32; 1024]) {
        let fs = self.fs_index;
        let info = &i0.info;
        let short = info.window_seq == EIGHT_SHORT;
        let row: &[u16] = if short { aac_tables::SWB_SHORT[fs] } else { aac_tables::SWB_LONG[fs] };
        let mut first_win = 0usize;
        for g in 0..info.num_groups {
            let glen = info.group_len[g];
            for sfb in 0..info.max_sfb {
                let idx = g * i0.num_swb + sfb;
                let used = ms_present && ms[g * info.max_sfb + sfb];
                let (c0, c1) = (i0.cb[idx], i1.cb[idx]);
                let width = (row[sfb + 1] - row[sfb]) as usize;
                for j in 0..glen {
                    let base = if short { (first_win + j) * 128 } else { 0 } + row[sfb] as usize;
                    if c1 >= 14 {
                        let mut scale = 2f32.powf(-0.25 * i1.sf[idx] as f32);
                        if c1 == 14 { scale = -scale; }
                        if used { scale = -scale; }
                        for k in 0..width { s1[base + k] = s0[base + k] * scale; }
                    } else if used && c0 < 13 && c1 < 13 {
                        for k in 0..width {
                            let (m, s) = (s0[base + k], s1[base + k]);
                            s0[base + k] = m + s; s1[base + k] = m - s;
                        }
                    }
                }
            }
            first_win += glen;
        }
    }
}



pub fn decode_adts_f32(d: &[u8]) -> Result<(u32, usize, Vec<f32>)> {
    let frames = adts_frames(d)?;
    let f0 = frames.first().ok_or_else(|| crate::codecs::media::util::MediaError("aac: no frames".into()))?;
    if f0.object_type != 2 { return err(format!("aac: object type {} is not AAC-LC", f0.object_type)); }
    let nch = f0.channels as usize;
    let mut dec = AacDecoder::new(f0.sample_rate, nch)?;
    let mut out = Vec::with_capacity(frames.len() * 1024 * nch);
    for f in &frames { out.extend_from_slice(&dec.decode_frame(&d[f.start..f.end])?); }
    Ok((f0.sample_rate, nch, out))
}


pub struct Pcm16 { pub sample_rate: u32, pub channels: u16, pub samples: Vec<i16> }


struct AacSource {
    sample_rate: u32,
    channels: usize,
    trim: usize,
    output_frames: Option<usize>,
    frames: Vec<(usize, usize)>,
}

fn open_aac(d: &[u8]) -> Result<AacSource> {
    use crate::codecs::media::container::{mkv, mp4};
    if mp4::is_mp4(d) {
        let ts = mp4::audio_tracks(d)?;
        let t = ts.first().ok_or_else(|| crate::codecs::media::util::MediaError("no audio track".into()))?;
        if t.codec_label() != "aac" || t.object_type != 0x40 { return err("aac: first audio track is not AAC"); }
        let cfg = mp4::aac_config(&t.asc)?;
        if cfg.object_type != 2 { return err("aac: object type is not AAC-LC"); }
        let sr = *SAMPLE_RATES.get(cfg.freq_index as usize).ok_or_else(|| crate::codecs::media::util::MediaError("aac: bad frequency index".into()))?;
        let trim = if t.timescale > 0 { (t.edit_start as u128 * sr as u128 / t.timescale as u128) as usize } else { 0 };
        let (duration, timescale) = t.edit_duration.unwrap_or((t.duration, t.timescale));
        let output_frames = if duration > 0 && timescale > 0 {
            Some((duration as u128 * sr as u128 / timescale as u128).min(usize::MAX as u128) as usize)
        } else {
            None
        };
        let frames = t.packets.iter().map(|&(o, l)| (o as usize, l as usize)).collect();
        Ok(AacSource { sample_rate: sr, channels: cfg.channels as usize, trim, output_frames, frames })
    } else if mkv::is_mkv(d) {
        let ts = mkv::audio_tracks(d)?;
        let t = ts.first().ok_or_else(|| crate::codecs::media::util::MediaError("no audio track".into()))?;
        if t.codec_id != "A_AAC" { return err("aac: first audio track is not AAC"); }
        let cfg = mp4::aac_config(&t.codec_private)?;
        if cfg.object_type != 2 { return err("aac: object type is not AAC-LC"); }
        let sr = *SAMPLE_RATES.get(cfg.freq_index as usize).ok_or_else(|| crate::codecs::media::util::MediaError("aac: bad frequency index".into()))?;
        let trim = (t.codec_delay_ns as u128 * sr as u128 / 1_000_000_000) as usize;
        let frames = t.packets.iter().map(|&(o, l)| (o as usize, l as usize)).collect();
        Ok(AacSource { sample_rate: sr, channels: cfg.channels as usize, trim, output_frames: None, frames })
    } else {
        let fr = adts_frames(d)?;
        let f0 = fr.first().ok_or_else(|| crate::codecs::media::util::MediaError("aac: no frames".into()))?;
        if f0.object_type != 2 { return err(format!("aac: object type {} is not AAC-LC", f0.object_type)); }
        Ok(AacSource { sample_rate: f0.sample_rate, channels: f0.channels as usize, trim: 0, output_frames: None, frames: fr.iter().map(|f| (f.start, f.end - f.start)).collect() })
    }
}





pub fn decode_stream_pcm16(d: &[u8], mut sink: impl FnMut(&[i16]) -> Result<()>) -> Result<(u32, u16)> {
    let src = open_aac(d)?;
    let nch = src.channels;
    let mut dec = AacDecoder::new(src.sample_rate, nch)?;
    let mut skip = src.trim * nch;
    let mut remaining = src.output_frames;
    let mut blk: Vec<i16> = Vec::with_capacity(1024 * nch);
    for &(o, l) in &src.frames {
        if remaining == Some(0) { break; }
        if o + l > d.len() { return err("aac: frame past the end of the file"); }
        let f = dec.decode_frame(&d[o..o + l])?;
        blk.clear();
        blk.extend(f.iter().map(|&v| v.round_ties_even().clamp(-32768.0, 32767.0) as i16));
        let cut = skip.min(blk.len());
        skip -= cut;
        if cut < blk.len() {
            let available = (blk.len() - cut) / nch;
            let emit = remaining.map_or(available, |left| available.min(left));
            if emit > 0 {
                sink(&blk[cut..cut + emit * nch])?;
                if let Some(left) = &mut remaining { *left -= emit; }
            }
        }
    }
    Ok((src.sample_rate, nch as u16))
}




pub struct AacReader {
    d: Vec<u8>,
    src: AacSource,
    dec: AacDecoder,
    next: usize,
    skip: usize,
    remaining_frames: Option<usize>,
    buf: Vec<i16>,
}

impl AacReader {
    
    pub fn open(path: &str) -> Result<AacReader> {
        let d = std::fs::read(path).map_err(|e| crate::codecs::media::util::MediaError(format!("{path}: {e}")))?;
        Self::from_bytes(d)
    }
    pub fn from_bytes(d: Vec<u8>) -> Result<AacReader> {
        let src = open_aac(&d)?;
        let dec = AacDecoder::new(src.sample_rate, src.channels)?;
        let skip = src.trim * src.channels;
        let remaining_frames = src.output_frames;
        Ok(AacReader { d, src, dec, next: 0, skip, remaining_frames, buf: Vec::new() })
    }
    pub fn sample_rate(&self) -> u32 { self.src.sample_rate }
    pub fn channels(&self) -> u16 { self.src.channels as u16 }
    
    
    pub fn next_frame(&mut self) -> Result<Option<&[i16]>> {
        loop {
            if self.remaining_frames == Some(0) { return Ok(None); }
            if self.next >= self.src.frames.len() { return Ok(None); }
            let (o, l) = self.src.frames[self.next];
            self.next += 1;
            if o + l > self.d.len() { return err("aac: frame past the end of the file"); }
            let f = self.dec.decode_frame(&self.d[o..o + l])?;
            self.buf.clear();
            self.buf.extend(f.iter().map(|&v| v.round_ties_even().clamp(-32768.0, 32767.0) as i16));
            let cut = self.skip.min(self.buf.len());
            if cut > 0 {
                self.skip -= cut;
                self.buf.drain(..cut);
            }
            let nch = self.src.channels;
            let frames = self.buf.len() / nch;
            let emit = self.remaining_frames.map_or(frames, |left| frames.min(left));
            self.buf.truncate(emit * nch);
            if let Some(left) = &mut self.remaining_frames { *left -= emit; }
            if !self.buf.is_empty() { return Ok(Some(&self.buf)); }
        }
    }
}


pub fn decode_to_pcm16(d: &[u8]) -> Result<Pcm16> {
    let mut samples = Vec::new();
    let (sr, ch) = decode_stream_pcm16(d, |b| { samples.extend_from_slice(b); Ok(()) })?;
    Ok(Pcm16 { sample_rate: sr, channels: ch, samples })
}

