use super::mp3_tables::*;
use super::synth::Synth;
use super::AudioBuffer;
use crate::media::util::{err, Result};

struct Hdr { lsf: bool, ver_group: usize, sr_idx: usize, sample_rate: u32, mode: u8, mode_ext: u8,
             frame_len: usize, side_len: usize, crc: bool, nch: usize }

fn parse_hdr(d: &[u8]) -> Option<Hdr> {
    if d.len() < 4 || d[0] != 0xFF || d[1] & 0xE0 != 0xE0 { return None; }
    let vb = (d[1] >> 3) & 3; let layer = (d[1] >> 1) & 3;
    if vb == 1 || layer != 1 { return None; }
    let crc = d[1] & 1 == 0;
    let br_idx = (d[2] >> 4) as usize; let sr_idx = ((d[2] >> 2) & 3) as usize; let pad = ((d[2] >> 1) & 1) as usize;
    if br_idx == 0 || br_idx == 15 || sr_idx == 3 { return None; }
    let (lsf, ver_group) = match vb { 3 => (false, 0), 2 => (true, 1), _ => (true, 2) };
    const BR1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const BR2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const SR: [[u32; 3]; 3] = [[44100, 48000, 32000], [22050, 24000, 16000], [11025, 12000, 8000]];
    let bitrate = if lsf { BR2[br_idx] } else { BR1[br_idx] } * 1000;
    let sample_rate = SR[ver_group][sr_idx];
    let mode = d[3] >> 6; let mode_ext = (d[3] >> 4) & 3;
    let nch = if mode == 3 { 1 } else { 2 };
    let frame_len = (if lsf { 72 } else { 144 }) * bitrate as usize / sample_rate as usize + pad;
    let side_len = match (lsf, nch) { (false, 1) => 17, (false, _) => 32, (true, 1) => 9, (true, _) => 17 };
    Some(Hdr { lsf, ver_group, sr_idx, sample_rate, mode, mode_ext, frame_len, side_len, crc, nch })
}

pub(super) struct Br<'a> { d: &'a [u8], pos: usize }
impl<'a> Br<'a> {
    pub(super) fn new(d: &'a [u8]) -> Br<'a> { Br { d, pos: 0 } }
    #[inline] pub(super) fn read(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..n { let byte = self.pos >> 3; let bit = if byte < self.d.len() { (self.d[byte] >> (7 - (self.pos & 7))) & 1 } else { 0 }; v = (v << 1) | bit as u32; self.pos += 1; }
        v
    }
    #[inline] pub(super) fn bit(&mut self) -> u32 { self.read(1) }
}

#[derive(Clone, Default)]
struct Gc { part23: usize, big_values: usize, gg: i32, sc_compress: u32, ws: bool, bt: u8, mixed: bool,
            tsel: [u8; 3], sbg: [i32; 3], r0: usize, r1: usize, preflag: bool, sfscale: bool, c1sel: bool }

const SFB_L_22: [u32; 23] = [0,6,12,18,24,30,36,44,54,66,80,96,116,140,168,200,238,284,336,396,464,522,576];
const SFB_L_24: [u32; 23] = [0,6,12,18,24,30,36,44,54,66,80,96,114,136,162,194,232,278,332,394,464,540,576];
const SFB_L_8: [u32; 23] = [0,12,24,36,48,60,72,88,108,132,160,192,232,280,336,400,476,566,568,570,572,574,576];
const SFB_S_22: [u32; 14] = [0,4,8,12,18,24,32,42,56,74,100,132,174,192];
const SFB_S_24: [u32; 14] = [0,4,8,12,18,26,36,48,62,80,104,136,180,192];
const SFB_S_16: [u32; 14] = [0,4,8,12,18,26,36,48,62,80,104,134,174,192];
const SFB_S_8: [u32; 14] = [0,8,16,24,36,52,72,96,124,160,162,164,166,192];
fn sfb_tables(ver_group: usize, sr_idx: usize) -> ([u32; 23], [u32; 14]) {
    match (ver_group, sr_idx) {
        (0, i) => SCALE_FACTOR_BAND_INDICES[i],
        (1, 0) => (SFB_L_22, SFB_S_22), (1, 1) => (SFB_L_24, SFB_S_24), (1, _) => (SFB_L_22, SFB_S_16),
        (_, 0) | (_, 1) => (SFB_L_22, SFB_S_16),
        _ => (SFB_L_8, SFB_S_8),
    }
}

const PRETAB: [usize; 22] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0];

#[inline(always)]
fn ld64(d: &[u8], byte: usize) -> u64 {
    let n = d.len();
    if byte + 8 <= n {
        let mut b = [0u8; 8];
        b.copy_from_slice(&d[byte..byte + 8]);
        u64::from_be_bytes(b)
    } else {
        let mut w = 0u64;
        let mut i = byte;
        while i < n && i < byte + 8 { w |= (d[i] as u64) << (56 - 8 * (i - byte)); i += 1; }
        w
    }
}

fn huff(br: &mut Br, t: &HuffmanTable, fast: &[u16]) -> (i32, i32, i32, i32) {
    
    let (x, y);
    if t.data.is_empty() { return (0, 0, 0, 0); }
    if !fast.is_empty() && br.pos + 10 <= br.d.len() * 8 {
        let idx = (((ld64(br.d, br.pos >> 3) << (br.pos & 7)) >> 54) & 1023) as usize;
        let e = fast[idx];
        if e != 0 {
            br.pos += (e >> 8) as usize;
            x = ((e >> 4) & 0xf) as i32; y = (e & 0xf) as i32;
            return huff_tail(br, t, x, y);
        }
    }
    let mut p = 0usize; let mut guard = 0;
    loop {
        let w = t.data[p];
        if w & 0xff00 == 0 { x = ((w >> 4) & 0xf) as i32; y = (w & 0xf) as i32; break; }
        if br.bit() == 1 { while (t.data[p] & 0xff) >= 250 { p += (t.data[p] & 0xff) as usize; } p += (t.data[p] & 0xff) as usize; }
        else { while (t.data[p] >> 8) >= 250 { p += (t.data[p] >> 8) as usize; } p += (t.data[p] >> 8) as usize; }
        guard += 1; if guard >= 32 || p >= t.data.len() { return (0, 0, 0, 0); }
    }
    huff_tail(br, t, x, y)
}

fn huff_tail(br: &mut Br, t: &HuffmanTable, x: i32, y: i32) -> (i32, i32, i32, i32) {
    let (mut x, mut y) = (x, y);
    if t.quads {
        let (mut v, mut w, mut xx, mut yy) = ((y >> 3) & 1, (y >> 2) & 1, (y >> 1) & 1, y & 1);
        if v != 0 && br.bit() == 1 { v = -v; } if w != 0 && br.bit() == 1 { w = -w; }
        if xx != 0 && br.bit() == 1 { xx = -xx; } if yy != 0 && br.bit() == 1 { yy = -yy; }
        return (xx, yy, v, w);
    }
    if t.linbits > 0 && x == 15 { x += br.read(t.linbits as u32) as i32; }
    if x != 0 && br.bit() == 1 { x = -x; }
    if t.linbits > 0 && y == 15 { y += br.read(t.linbits as u32) as i32; }
    if y != 0 && br.bit() == 1 { y = -y; }
    (x, y, 0, 0)
}

pub struct Mp3Decoded { pub sample_rate: u32, pub channels: u16, pub samples: Vec<f32>, pub frames: usize,
                        pub skipped_start: usize, pub trimmed_end: usize, pub gapless_tag: bool }

struct Dec {
    reservoir: Vec<u8>, prev: [[f32; 576]; 2], syn: Synth,
    cos36: Vec<f32>, cos12: Vec<f32>, win: [[f32; 36]; 4], win12: [f32; 12], pow43: Vec<f32>,
    hfast: Vec<Vec<u16>>,
    sf_long: [[[usize; 22]; 2]; 2], sf_short: [[[[usize; 3]; 13]; 2]; 2],
}
impl Dec {
    fn new() -> Dec {
        let pi = std::f64::consts::PI;
        let mut cos36 = vec![0f32; 36 * 18];
        for i in 0..36 { for k in 0..18 { cos36[i * 18 + k] = ((pi / 72.0) * ((2 * i + 1 + 18) * (2 * k + 1)) as f64).cos() as f32; } }
        let mut cos12 = vec![0f32; 12 * 6];
        for i in 0..12 { for k in 0..6 { cos12[i * 6 + k] = ((pi / 24.0) * ((2 * i + 1 + 6) * (2 * k + 1)) as f64).cos() as f32; } }
        let mut win = [[0f32; 36]; 4];
        for i in 0..36 {
            let s = |n: f64, i: f64| (pi / n * (i + 0.5)).sin() as f32;
            win[0][i] = s(36.0, i as f64);
            win[1][i] = if i < 18 { s(36.0, i as f64) } else if i < 24 { 1.0 } else if i < 30 { s(12.0, (i - 18) as f64) } else { 0.0 };
            win[3][i] = if i < 6 { 0.0 } else if i < 12 { s(12.0, (i - 6) as f64) } else if i < 18 { 1.0 } else { s(36.0, i as f64) };
            win[2][i] = 0.0;
        }
        let mut win12 = [0f32; 12];
        for (i, w) in win12.iter_mut().enumerate() { *w = (pi / 12.0 * (i as f64 + 0.5)).sin() as f32; }
        
        let pow43: Vec<f32> = (0..8207).map(|i| (i as f64).powf(4.0 / 3.0) as f32).collect();
        Dec { reservoir: Vec::new(), prev: [[0.0; 576]; 2], syn: Synth::new(), cos36, cos12, win, win12, pow43, hfast: build_hfast(),
              sf_long: [[[0; 22]; 2]; 2], sf_short: [[[[0; 3]; 13]; 2]; 2] }
    }

    fn frame(&mut self, h: &Hdr, fd: &[u8], out: &mut Vec<f32>) -> Result<()> {
        let nch = h.nch; let ngr = if h.lsf { 1 } else { 2 };
        let hdr_len = 4 + if h.crc { 2 } else { 0 };
        if fd.len() < hdr_len + h.side_len { return err("mp3: short frame"); }
        let si = &fd[hdr_len..hdr_len + h.side_len];
        let data = &fd[hdr_len + h.side_len..];
        let mut r = Br { d: si, pos: 0 };
        let mdb = r.read(if h.lsf { 8 } else { 9 }) as usize;
        r.read(if h.lsf { if nch == 1 { 1 } else { 2 } } else if nch == 1 { 5 } else { 3 });
        let mut scfsi = [[false; 4]; 2];
        if !h.lsf {
            for row in scfsi.iter_mut().take(nch) { for s in row.iter_mut() { *s = r.bit() == 1; } }
        }
        let mut gcs = vec![vec![Gc::default(); nch]; ngr];
        for row in gcs.iter_mut() { for x in row.iter_mut() {
            x.part23 = r.read(12) as usize; x.big_values = r.read(9) as usize; x.gg = r.read(8) as i32;
            x.sc_compress = r.read(if h.lsf { 9 } else { 4 });
            x.ws = r.bit() == 1;
            if x.ws {
                x.bt = r.read(2) as u8; x.mixed = r.bit() == 1;
                x.tsel[0] = r.read(5) as u8; x.tsel[1] = r.read(5) as u8;
                for s in x.sbg.iter_mut() { *s = r.read(3) as i32; }
                if x.bt == 0 { return err("mp3: window switching with block_type 0"); }
                if x.bt == 2 && x.mixed { return err("mp3: mixed blocks not supported"); }
            } else {
                for s in x.tsel.iter_mut() { *s = r.read(5) as u8; }
                x.r0 = r.read(4) as usize; x.r1 = r.read(3) as usize;
            }
            
            x.preflag = if h.lsf { x.sc_compress >= 500 } else { r.bit() == 1 };
            x.sfscale = r.bit() == 1; x.c1sel = r.bit() == 1;
        } }
        if h.mode == 1 && h.mode_ext & 1 == 1 { return err("mp3: intensity stereo not supported"); }
        
        let mut buf: Vec<u8> = Vec::with_capacity(mdb + data.len());
        let ok = self.reservoir.len() >= mdb;
        if ok { buf.extend_from_slice(&self.reservoir[self.reservoir.len() - mdb..]); }
        buf.extend_from_slice(data);
        self.reservoir.extend_from_slice(data);
        if self.reservoir.len() > 511 { let cut = self.reservoir.len() - 511; self.reservoir.drain(..cut); }
        if !ok { out.extend(std::iter::repeat_n(0.0, 576 * ngr * nch)); return Ok(()); }

        let sfb_t = sfb_tables(h.ver_group, h.sr_idx); let sfb = &sfb_t;
        let mut pos = 0usize;
        let mut pcm = [[0f32; 576]; 2];
        let mut outg = [[[0f32; 576]; 2]; 2];
        for g in 0..ngr {
            let mut xr = [[0f32; 576]; 2];
            for c in 0..nch {
                let gc = gcs[g][c].clone();
                let mut b = Br { d: &buf, pos };
                let end = pos + gc.part23;
                self.scalefactors(&mut b, h, &gc, g, c, &scfsi[c]);
                
                let mut is = [0i32; 576];
                
                let short_r0 = if h.sample_rate == 8000 { 72 } else { 36 };
                let (r1s, r2s) = if gc.ws { (if gc.bt == 2 { short_r0 } else { sfb.0[8] as usize }, 576) } else {
                    (sfb.0[(gc.r0 + 1).min(22)] as usize, sfb.0[(gc.r0 + gc.r1 + 2).min(22)] as usize) };
                let mut i = 0; let nb = (gc.big_values * 2).min(576);
                while i < nb {
                    let t = if i < r1s { gc.tsel[0] } else if i < r2s { gc.tsel[1] } else { gc.tsel[2] };
                    let (x, y, _, _) = huff(&mut b, &HUFFMAN_TABLES[t as usize], &self.hfast[t as usize]);
                    is[i] = x; is[i + 1] = y; i += 2;
                }
                let qi = if gc.c1sel { 33 } else { 32 }; let qt = &HUFFMAN_TABLES[qi];
                while i + 4 <= 576 && b.pos < end {
                    let (x, y, v, w) = huff(&mut b, qt, &self.hfast[qi]);
                    is[i] = v; is[i + 1] = w; is[i + 2] = x; is[i + 3] = y; i += 4;
                }
                if b.pos > end && i >= 4 && i > nb { i -= 4; for k in 0..4 { is[i + k] = 0; } }
                self.requant(&is, &gc, sfb, h, g, c, &mut xr[c]);
                pos = end;
            }
            if h.mode == 1 && h.mode_ext & 2 != 0 && nch == 2 {
                for i in 0..576 { let (m, s) = (xr[0][i], xr[1][i]); xr[0][i] = (m + s) * std::f32::consts::FRAC_1_SQRT_2; xr[1][i] = (m - s) * std::f32::consts::FRAC_1_SQRT_2; }
            }
            for c in 0..nch {
                let gc = &gcs[g][c];
                let bt = if gc.ws { gc.bt } else { 0 };
                let mut x = xr[c];
                if bt != 2 {
                    const CI: [f64; 8] = [-0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037];
                    for sb in 1..32 { for k in 0..8 {
                        let cs = (1.0 / (1.0 + CI[k] * CI[k]).sqrt()) as f32; let ca = (CI[k] / (1.0 + CI[k] * CI[k]).sqrt()) as f32;
                        let (a, bb) = (x[18 * sb - 1 - k], x[18 * sb + k]);
                        x[18 * sb - 1 - k] = a * cs - bb * ca; x[18 * sb + k] = bb * cs + a * ca;
                    } }
                }
                let mut sbs = [0f32; 32 * 18];
                for sb in 0..32 {
                    let xin = &x[sb * 18..sb * 18 + 18];
                    let mut z = [0f32; 36];
                    if xin.iter().any(|&v| v != 0.0) {
                        if bt == 2 {
                            for w in 0..3 { for i in 0..12 {
                                let mut s = 0f32; for k in 0..6 { s += xin[w + 3 * k] * self.cos12[i * 6 + k]; }
                                z[6 + 6 * w + i] += s * self.win12[i];
                            } }
                        } else {
                            for i in 0..36 { let mut s = 0f32; let row = &self.cos36[i * 18..i * 18 + 18]; for k in 0..18 { s += xin[k] * row[k]; } z[i] = s * self.win[bt as usize][i]; }
                        }
                    }
                    for i in 0..18 { sbs[sb * 18 + i] = z[i] + self.prev[c][sb * 18 + i]; self.prev[c][sb * 18 + i] = z[18 + i]; }
                    if sb & 1 == 1 { for i in (1..18).step_by(2) { sbs[sb * 18 + i] = -sbs[sb * 18 + i]; } }
                }
                self.syn.run(c, &sbs, 18, &mut pcm[c]);
                outg[g][c] = pcm[c];
            }
        }
        
        let base = out.len();
        out.resize(base + 576 * ngr * nch, 0.0);
        let dst = &mut out[base..];
        if nch == 2 {
            for g in 0..ngr {
                let (l, r) = (&outg[g][0], &outg[g][1]);
                let d = &mut dst[g * 1152..g * 1152 + 1152];
                for (chunk, (a, b)) in d.as_chunks_mut::<2>().0.iter_mut().zip(l.iter().zip(r.iter())) { chunk[0] = *a; chunk[1] = *b; }
            }
        } else {
            for g in 0..ngr { for c in 0..nch { let src = &outg[g][c]; let d = &mut dst[g * 576 * nch..]; for i in 0..576 { d[i * nch + c] = src[i]; } } }
        }
        Ok(())
    }

    fn scalefactors(&mut self, b: &mut Br, h: &Hdr, gc: &Gc, g: usize, c: usize, scfsi: &[bool; 4]) {
        let short = gc.ws && gc.bt == 2;
        if !h.lsf {
            let (s1, s2) = SCALE_FACTOR_SIZES[gc.sc_compress as usize];
            if short {
                for (sfb, row) in self.sf_short[g][c].iter_mut().take(12).enumerate() { for s in row.iter_mut() { *s = b.read(if sfb < 6 { s1 } else { s2 }) as usize; } }
                self.sf_short[g][c][12] = [0; 3];
            } else {
                const BANDS: [(usize, usize); 4] = [(0, 6), (6, 11), (11, 16), (16, 21)];
                for (k, &(lo, hi)) in BANDS.iter().enumerate() {
                    if g == 1 && scfsi[k] { for s in lo..hi { self.sf_long[1][c][s] = self.sf_long[0][c][s]; } }
                    else {
                        for (s, v) in self.sf_long[g][c].iter_mut().enumerate().take(hi).skip(lo) { *v = b.read(if s < 11 { s1 } else { s2 }) as usize; }
                    }
                }
                self.sf_long[g][c][21] = 0;
            }
        } else {
            let sc = gc.sc_compress as usize;
            let (slen, row, pre): ([usize; 4], usize, bool) = if sc < 400 { ([(sc >> 4) / 5, (sc >> 4) % 5, (sc & 15) >> 2, sc & 3], 0, false) }
                else if sc < 500 { let s = sc - 400; ([(s >> 2) / 5, (s >> 2) % 5, s & 3, 0], 1, false) }
                else { let s = sc - 500; ([s / 3, s % 3, 0, 0], 2, true) };
            let kind = if short { 1 } else { 0 };
            let nsfb = LFS_TABLE[kind][row];
            let mut vals = Vec::with_capacity(40);
            for p in 0..4 { for _ in 0..nsfb[p] { vals.push(b.read(slen[p] as u32) as usize); } }
            if short {
                for (sfb, row) in self.sf_short[g][c].iter_mut().take(12).enumerate() { for (w, s) in row.iter_mut().enumerate() { *s = *vals.get(sfb * 3 + w).unwrap_or(&0); } }
                self.sf_short[g][c][12] = [0; 3];
            } else {
                for (s, v) in self.sf_long[g][c].iter_mut().take(21).enumerate() { *v = *vals.get(s).unwrap_or(&0); }
                self.sf_long[g][c][21] = 0;
            }
            
            let _ = pre;
        }
    }

    fn requant(&self, is: &[i32; 576], gc: &Gc, sfb: &([u32; 23], [u32; 14]), _h: &Hdr, g: usize, c: usize, xr: &mut [f32; 576]) {
        let p = |v: i32| -> f32 { let a = v.unsigned_abs() as usize; let m = if a < self.pow43.len() { self.pow43[a] } else { (a as f64).powf(4.0 / 3.0) as f32 }; if v < 0 { -m } else { m } };
        let scale = if gc.sfscale { 1.0 } else { 0.5 };
        if gc.ws && gc.bt == 2 {
            for s in 0..13 {
                let st = sfb.1[s] as usize; let wd = (sfb.1[s + 1] - sfb.1[s]) as usize;
                for w in 0..3 {
                    let k = (gc.gg - 210 - 8 * gc.sbg[w]) - (4.0 * scale) as i32 * self.sf_short[g][c][s][w] as i32;
                    let m = pow2_q4(k);
                    for k in 0..wd { xr[3 * (st + k) + w] = p(is[3 * st + w * wd + k]) * m; }
                }
            }
        } else {
            for s in 0..22 {
                let pre = if gc.preflag { PRETAB[s] } else { 0 };
                let k = (gc.gg - 210) - (4.0 * scale) as i32 * (self.sf_long[g][c][s] + pre) as i32;
                let m = pow2_q4(k);
                for i in sfb.0[s] as usize..sfb.0[s + 1] as usize { xr[i] = p(is[i]) * m; }
            }
        }
    }
}

// 2^(k/4) for k = 0..3, the fractional powers the requantisation step scales
// by. The third entry is not std::f32::consts::SQRT_2: it parses to
// 1.414213657 where the nearest f32 to sqrt2 is 1.414213538, one ulp apart, and
// that ulp is part of this decoder's measured output. Replacing the literal
// with the named constant changes decoded samples by up to one least
// significant bit, so the lint is allowed here rather than satisfied.
#[allow(clippy::approx_constant)]
const POW2_FRAC: [f32; 4] = [1.0, 1.189_207_1, 1.414_213_6, 1.681_792_9];
#[inline(always)]
fn pow2_q4(k: i32) -> f32 {
    let n = k >> 2;
    let f = (k & 3) as usize;
    let base = if (-126..=127).contains(&n) { f32::from_bits(((n + 127) as u32) << 23) } else if n < -126 { 0.0 } else { f32::INFINITY };
    base * POW2_FRAC[f]
}

fn build_hfast() -> Vec<Vec<u16>> {
    let mut out = Vec::with_capacity(HUFFMAN_TABLES.len());
    for t in HUFFMAN_TABLES.iter() {
        if t.data.is_empty() { out.push(Vec::new()); continue; }
        let mut tab = vec![0u16; 1024];
        for pat in 0..1024u32 {
            let mut p = 0usize; let mut len = 0usize; let mut entry = 0u16;
            loop {
                if p >= t.data.len() || len >= 10 { break; }
                let w = t.data[p];
                if w & 0xff00 == 0 {
                    entry = ((len as u16) << 8) | (((w >> 4) & 0xf) << 4) | (w & 0xf);
                    break;
                }
                let bit = (pat >> (9 - len)) & 1;
                len += 1;
                p = if bit == 1 { let mut q = p; while (t.data[q] & 0xff) >= 250 { q += (t.data[q] & 0xff) as usize; } q + (t.data[q] & 0xff) as usize }
                    else { let mut q = p; while (t.data[q] >> 8) >= 250 { q += (t.data[q] >> 8) as usize; } q + (t.data[q] >> 8) as usize };
            }
            tab[pat as usize] = entry;
        }
        out.push(tab);
    }
    out
}

fn skip_id3(d: &[u8]) -> usize {
    if d.len() >= 10 && &d[0..3] == b"ID3" {
        let sz = ((d[6] as usize & 0x7f) << 21) | ((d[7] as usize & 0x7f) << 14) | ((d[8] as usize & 0x7f) << 7) | (d[9] as usize & 0x7f);
        10 + sz + if d[5] & 0x10 != 0 { 10 } else { 0 }
    } else { 0 }
}

pub fn decode_f32(d: &[u8], gapless: bool) -> Result<Mp3Decoded> {
    let mut pos = skip_id3(d);
    let mut dec = Dec::new();
    let mut out: Vec<f32> = Vec::new();
    let (mut sr, mut nch) = (0u32, 0usize);
    let (mut delay, mut padding, mut xing_frames, mut have_tag) = (0usize, 0usize, 0usize, false);
    let mut first = true; let mut nframes = 0usize; let mut spf = 1152; let mut format_changes = 0usize;
    while pos + 4 <= d.len() {
        let h = match parse_hdr(&d[pos..]) { Some(h) => h, None => { pos += 1; continue; } };
        if pos + h.frame_len > d.len() { break; }
        
        if pos + h.frame_len + 4 <= d.len() && parse_hdr(&d[pos + h.frame_len..]).is_none() && !(d.len() - pos - h.frame_len <= 128 + 4 + 4096) { pos += 1; continue; }
        if sr == 0 { sr = h.sample_rate; nch = h.nch; }
        if h.sample_rate != sr || h.nch != nch { format_changes += 1; pos += h.frame_len; continue; }
        spf = if h.lsf { 576 } else { 1152 };
        let fd = &d[pos..pos + h.frame_len];
        if first {
            first = false;
            let off = 4 + if h.crc { 2 } else { 0 } + h.side_len;
            if fd.len() >= off + 8 && (&fd[off..off + 4] == b"Xing" || &fd[off..off + 4] == b"Info") {
                let fl = u32::from_be_bytes([fd[off + 4], fd[off + 5], fd[off + 6], fd[off + 7]]);
                let mut q = off + 8;
                if fl & 1 != 0 && fd.len() >= q + 4 { xing_frames = u32::from_be_bytes([fd[q], fd[q + 1], fd[q + 2], fd[q + 3]]) as usize; q += 4; }
                if fl & 2 != 0 { q += 4; } if fl & 4 != 0 { q += 100; } if fl & 8 != 0 { q += 4; }
                if fd.len() >= q + 24 {
                    let ver = &fd[q..q + 4];
                    if ver == b"LAME" || ver == b"Lavf" || ver == b"Lavc" {
                        let v = ((fd[q + 21] as usize) << 16) | ((fd[q + 22] as usize) << 8) | fd[q + 23] as usize;
                        delay = v >> 12; padding = v & 0xfff; have_tag = true;
                    }
                }
                pos += h.frame_len; continue; 
            }
        }
        dec.frame(&h, fd, &mut out)?;
        nframes += 1;
        pos += h.frame_len;
    }
    if nch == 0 { return err("mp3: no frames found"); }
    if format_changes > 0 {
        return err(format!(
            "mp3: {format_changes} frame(s) in this file state a different sample rate or channel count from the {sr} Hz and {nch} channel(s) the file starts with; this build decodes one format per file, so the audio from that point would be missing and nothing is written"
        ));
    }
    let (mut skipped, mut trimmed) = (0usize, 0usize);
    if gapless {
        // This decoder's own synthesis delay is 528 + 1 samples, and every MP3
        // decoder has it, so it is skipped whether or not the file states
        // anything: that is the decoder's arithmetic, not a guess about the
        // encoder. What a tag may state on top is the encoder's own delay, and
        // only a LAME-style tag states it - without one the encoder's delay is
        // unknown, so it is left in and the file is marked as carrying no tag
        // rather than guessed at.
        let start = (if have_tag { delay } else { 0 } + 528 + 1).min(out.len() / nch);
        let total = if xing_frames > 0 { xing_frames * spf } else { out.len() / nch };
        let end = (total + 528 + 1).saturating_sub(padding).min(out.len() / nch).max(start);
        trimmed = out.len() / nch - end; skipped = start;
        out.truncate(end * nch); out.drain(..start * nch);
    }
    Ok(Mp3Decoded { sample_rate: sr, channels: nch as u16, samples: out, frames: nframes, skipped_start: skipped, trimmed_end: trimmed, gapless_tag: have_tag })
}

pub fn decode(d: &[u8]) -> Result<AudioBuffer> {
    let m = decode_f32(d, true)?;
    let s: Vec<i32> = m.samples.iter().map(|&x| { let v = (x * 32768.0).round_ties_even(); v.clamp(-32768.0, 32767.0) as i32 }).collect();
    super::int_block(m.sample_rate, m.channels, 16, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frames of an MP3-in-AVI fixture: bare MPEG frames with no Xing or
    /// LAME frame in front of them, which is what a container stores.
    fn avi_frames() -> Vec<u8> {
        let avi = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/p2/src_avi_mp3.avi"
        ))
        .expect("the fixture is in the tree");
        let m = crate::media::container::avi::read(&avi).expect("the avi reads");
        let at = m
            .streams
            .iter()
            .position(|s| s.kind == crate::media::container::avi::Kind::Audio)
            .expect("the fixture has sound");
        let mut all = Vec::new();
        for p in m.packets.iter().filter(|p| p.stream == at) {
            all.extend_from_slice(&p.data);
        }
        all
    }

    /// A file that states its delay keeps the delay it states: 576 from the
    /// LAME tag plus this decoder's own 528 + 1. This is the path that already
    /// landed on the source, and it must not move.
    ///
    /// Measured against the source it was encoded from (88,200 samples, 441 Hz
    /// mono): offset 0, mean absolute difference 0.002 against another decoder's
    /// decode of the same file.
    #[test]
    fn a_tagged_file_skips_the_delay_its_tag_states() {
        let d = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.mp3"))
            .expect("the fixture is in the tree");
        let out = decode_f32(&d, true).expect("a tagged mp3 decodes");
        assert!(out.gapless_tag, "this fixture carries a LAME tag");
        assert_eq!(out.skipped_start, 1_105, "576 from the tag plus the decoder's 529");
        assert_eq!(out.samples.len(), 88_200, "and it lands on the source's length");
    }

    /// Every frame header after the first `after` frames is rewritten to declare
    /// two channels instead of one. The frame length is unchanged (it is set by
    /// the bitrate and the sample rate, not by the channel count), so the walk
    /// stays aligned and only the format the header states moves.
    fn with_a_channel_change(mut d: Vec<u8>, after: usize) -> Vec<u8> {
        let mut pos = 0usize;
        let mut n = 0usize;
        while pos + 4 <= d.len() {
            let h = match parse_hdr(&d[pos..]) {
                Some(h) => h,
                None => {
                    pos += 1;
                    continue;
                }
            };
            if pos + h.frame_len > d.len() {
                break;
            }
            n += 1;
            if n > after {
                d[pos + 3] &= 0x3F;
            }
            pos += h.frame_len;
        }
        d
    }

    /// A file that changes format part-way is not half a file presented as a
    /// whole one. The frames after the change carry a different channel count,
    /// and before this test they were dropped in silence: the audio after that
    /// point was gone, the run said it succeeded, and nothing counted what was
    /// lost. Two seconds of audio decoded as one, with exit 0.
    ///
    /// The decoder now refuses the file and says what it met, which is the same
    /// shape as every other refusal in this crate: a sentence naming the thing
    /// that was not written.
    #[test]
    fn a_file_that_changes_format_mid_way_is_refused_not_halved() {
        let frames = avi_frames();
        let whole = decode_f32(&frames, true).expect("the unpatched frames decode");
        assert!(whole.frames > 41, "the fixture is longer than the part this test leaves alone");
        let mixed = with_a_channel_change(frames, 40);
        let e = match decode_f32(&mixed, true) {
            Ok(m) => panic!(
                "a file that changes format mid-way decoded as if it did not: {} frames out of the {} the whole file has",
                m.frames, whole.frames
            ),
            Err(e) => e,
        };
        assert!(
            e.0.contains("state a different sample rate or channel count"),
            "the refusal says what it met, not just that something failed: {}",
            e.0
        );
    }

    /// A file with no tag trims only what the decoder knows about. The encoder's
    /// own delay is unknown without a tag - 576 is a LAME convention, not
    /// something the format guarantees - so it is left in rather than guessed,
    /// and `gapless_tag` is false so a caller can say so.
    ///
    /// Measured against the source: before this change the AVI's sound led by
    /// 1,105 samples; after it, by 576, which is the encoder's delay and nothing
    /// else. The sample count falls from 89,856 to 89,327, the 529.
    #[test]
    fn a_file_with_no_tag_skips_only_the_decoders_own_delay() {
        let out = decode_f32(&avi_frames(), true).expect("bare frames decode");
        assert!(!out.gapless_tag, "bare frames carry no tag");
        assert_eq!(out.skipped_start, 529, "528 + 1, the decoder's own synthesis delay");
        assert_eq!(out.samples.len(), 89_327, "the frame count less that delay");
    }
}
