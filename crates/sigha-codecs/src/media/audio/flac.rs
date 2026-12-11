use super::AudioBuffer;
use crate::media::util::{crc16_8, crc8, err, BitWriter, Md5, MediaError, Result};

const EOD: &str = "flac: need more data";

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

struct Br<'a> { d: &'a [u8], pos: usize  }
impl<'a> Br<'a> {
    #[inline(always)]
    fn read(&mut self, n: u32) -> Result<u64> {
        if n == 0 { return Ok(0); }
        if n > 32 { let hi = self.read(n - 32)?; let lo = self.read(32)?; return Ok(hi << 32 | lo); }
        let end = self.pos + n as usize;
        if end > self.d.len() * 8 { return err(EOD); }
        let sh = (self.pos & 7) as u32;
        let v = (ld64(self.d, self.pos >> 3) << sh) >> (64 - n);
        self.pos = end;
        Ok(v)
    }
    #[inline(always)]
    fn read_signed(&mut self, n: u32) -> Result<i64> {
        let v = self.read(n)? as i64;
        Ok(if n == 0 { 0 } else { (v << (64 - n)) >> (64 - n) })
    }
    #[inline(always)]
    fn unary(&mut self) -> Result<u32> {
        let mut q = 0u32;
        loop {
            let byte = self.pos >> 3;
            if byte >= self.d.len() { return err(EOD); }
            let sh = (self.pos & 7) as u32;
            let t = ld64(self.d, byte) << sh;
            let lz = t.leading_zeros();
            if lz < 64 - sh { self.pos += lz as usize + 1; return Ok(q + lz); }
            
            let adv = 64 - sh as usize;
            self.pos += adv; q += adv as u32;
            if q > (1 << 24) { return err("flac: unary run too long"); }
        }
    }
    fn align(&mut self) { self.pos = (self.pos + 7) & !7; }
}

pub struct StreamInfo {
    pub sample_rate: u32, pub channels: u16, pub bits: u8,
    pub total_samples: u64, pub md5: [u8; 16],
}

pub struct Decoded { pub audio: AudioBuffer, pub info: StreamInfo, pub md5_ok: Option<bool>, pub frames: usize }

pub fn decode(d: &[u8]) -> Result<AudioBuffer> { Ok(decode_full(d)?.audio) }

pub fn decode_fast(d: &[u8]) -> Result<AudioBuffer> { Ok(decode_impl2(d, false, false)?.audio) }

pub fn decode_no_md5(d: &[u8]) -> Result<AudioBuffer> { Ok(decode_impl2(d, false, true)?.audio) }

pub fn stream_info(d: &[u8]) -> Result<StreamInfo> {
    if d.len() < 8 || &d[0..4] != b"fLaC" { return err("not a FLAC file"); }
    let mut pos = 4;
    loop {
        if pos + 4 > d.len() { return err("flac: truncated metadata"); }
        let h = d[pos]; let len = (d[pos + 1] as usize) << 16 | (d[pos + 2] as usize) << 8 | d[pos + 3] as usize;
        pos += 4;
        if pos + len > d.len() { return err("flac: truncated metadata block"); }
        if h & 0x7f == 0 {
            if len < 34 { return err("flac: short STREAMINFO"); }
            let b = &d[pos..pos + len];
            let mut r = Br { d: b, pos: 80 };
            let sr = r.read(20)? as u32; let ch = r.read(3)? as u16 + 1; let bps = r.read(5)? as u8 + 1; let ts = r.read(36)?;
            let mut md5 = [0u8; 16]; md5.copy_from_slice(&b[18..34]);
            return Ok(StreamInfo { sample_rate: sr, channels: ch, bits: bps, total_samples: ts, md5 });
        }
        pos += len;
        if h & 0x80 != 0 { return err("flac: no STREAMINFO"); }
    }
}

pub fn decode_full(d: &[u8]) -> Result<Decoded> { decode_impl(d, true) }

fn decode_impl(d: &[u8], verify_md5: bool) -> Result<Decoded> { decode_impl2(d, verify_md5, verify_md5) }

fn decode_impl2(d: &[u8], verify_md5: bool, verify_crc: bool) -> Result<Decoded> {
    if d.len() < 8 || &d[0..4] != b"fLaC" { return err("not a FLAC file"); }
    let mut pos = 4;
    let mut si: Option<StreamInfo> = None;
    loop {
        if pos + 4 > d.len() { return err("flac: truncated metadata"); }
        let h = d[pos];
        let last = h & 0x80 != 0;
        let ty = h & 0x7f;
        let len = (d[pos + 1] as usize) << 16 | (d[pos + 2] as usize) << 8 | d[pos + 3] as usize;
        pos += 4;
        if pos + len > d.len() { return err("flac: truncated metadata block"); }
        if ty == 0 {
            if len < 34 { return err("flac: short STREAMINFO"); }
            let b = &d[pos..pos + len];
            let mut r = Br { d: b, pos: 80 };
            let sr = r.read(20)? as u32; let ch = r.read(3)? as u16 + 1; let bps = r.read(5)? as u8 + 1; let ts = r.read(36)?;
            let mut md5 = [0u8; 16]; md5.copy_from_slice(&b[18..34]);
            si = Some(StreamInfo { sample_rate: sr, channels: ch, bits: bps, total_samples: ts, md5 });
        } else if ty == 127 { return err("flac: invalid metadata type"); }
        pos += len;
        if last { break; }
    }
    let si = si.ok_or_else(|| crate::media::util::MediaError("flac: no STREAMINFO".into()))?;
    let nch = si.channels as usize;
    let mut out: Vec<i32> = Vec::with_capacity(si.total_samples as usize * nch);
    let mut chans: Vec<Vec<i64>> = vec![Vec::new(); nch];
    let mut nframes = 0;
    while pos + 6 < d.len() {
        let start = pos;
        pos = decode_frame(d, start, &si, nch, &mut chans, &mut out, verify_crc)
            .map_err(|e| if e.0 == EOD { MediaError("flac: unexpected end of data".into()) } else { e })?;
        nframes += 1;
    }
    
    let md5_ok = if !verify_md5 || si.md5 == [0u8; 16] { None } else {
        let nb = (si.bits as usize).div_ceil(8);
        let mut m = Md5::new();
        let mut buf = Vec::with_capacity(1 << 16);
        for &s in &out { buf.extend_from_slice(&s.to_le_bytes()[..nb]); if buf.len() >= 1 << 16 { m.update(&buf); buf.clear(); } }
        m.update(&buf);
        Some(m.finish() == si.md5)
    };
    let audio = super::int_block(si.sample_rate, si.channels, si.bits, out)?;
    Ok(Decoded { audio, info: si, md5_ok, frames: nframes })
}

fn decode_frame(d: &[u8], start: usize, si: &StreamInfo, nch: usize,
                chans: &mut [Vec<i64>], out: &mut Vec<i32>, verify_crc: bool) -> Result<usize> {
    if start + 2 > d.len() { return err(EOD); }
    if d[start] != 0xFF || d[start + 1] & 0xFE != 0xF8 { return err(format!("flac: lost sync at byte {start}")); }
    let mut r = Br { d, pos: (start + 2) * 8 };
    let bs_code = r.read(4)? as usize; let sr_code = r.read(4)? as usize;
    let ch_code = r.read(4)? as usize; let ss_code = r.read(3)? as usize; r.read(1)?;
    
    let first = r.read(8)? as u32;
    let extra = if first < 0x80 { 0 } else if first >= 0xFE { 6 } else { ((first as u8).leading_ones() - 1) as usize };
    for _ in 0..extra { let b = r.read(8)?; if b & 0xC0 != 0x80 { return err(format!("flac: bad frame number at byte {start}, first {first:#x}")); } }
    let bs = match bs_code { 0 => return err("flac: reserved block size"), 1 => 192, 2..=5 => 576 << (bs_code - 2),
        6 => r.read(8)? as usize + 1, 7 => r.read(16)? as usize + 1, _ => 256 << (bs_code - 8) };
    match sr_code { 12 => { r.read(8)?; } 13 | 14 => { r.read(16)?; } 15 => return err("flac: bad sample rate code"), _ => {} }
    let hdr_end = r.pos / 8;
    let c8 = r.read(8)? as u8;
    if crc8(&d[start..hdr_end]) != c8 { return err("flac: frame header CRC mismatch"); }
    let bps = match ss_code { 0 => si.bits as u32, 1 => 8, 2 => 12, 4 => 16, 5 => 20, 6 => 24, 7 => 32, _ => return err("flac: reserved sample size") };
    if bps != si.bits as u32 { return err("flac: sample size changes mid-stream (unsupported)"); }
    let (nc, mode) = match ch_code { 0..=7 => (ch_code + 1, 0), 8 => (2, 1), 9 => (2, 2), 10 => (2, 3), _ => return err("flac: reserved channel assignment") };
    if nc != nch { return err("flac: channel count changes mid-stream"); }
    for (c, v) in chans.iter_mut().enumerate().take(nc) {
        let extra_bit = match (mode, c) { (1, 1) | (2, 0) | (3, 1) => 1, _ => 0 };
        
        if v.len() < bs { v.resize(bs, 0); }
        subframe(&mut r, &mut v[..bs], bps + extra_bit)?;
    }
    r.align();
    let end = r.pos / 8;
    let c16 = r.read(16)? as u16;
    if verify_crc && crc16_8(&d[start..end]) != c16 { return err(format!("flac: frame CRC mismatch at byte {start}")); }
    match mode {
        1 => { let (a, b) = chans.split_at_mut(1); for i in 0..bs { b[0][i] = a[0][i] - b[0][i]; } }
        2 => { let (a, b) = chans.split_at_mut(1); for i in 0..bs { a[0][i] += b[0][i]; } }
        3 => { let (a, b) = chans.split_at_mut(1);
            for i in 0..bs { let s = b[0][i]; let m = (a[0][i] << 1) | (s & 1); a[0][i] = (m + s) >> 1; b[0][i] = (m - s) >> 1; } }
        _ => {}
    }
    let base = out.len();
    out.resize(base + bs * nc, 0);
    let dst = &mut out[base..];
    if nc == 2 {
        let (l, r2) = (&chans[0], &chans[1]);
        for (chunk, (a, b)) in dst.as_chunks_mut::<2>().0.iter_mut().zip(l[..bs].iter().zip(r2[..bs].iter())) {
            chunk[0] = *a as i32; chunk[1] = *b as i32;
        }
    } else {
        for c in 0..nc { let src = &chans[c]; for i in 0..bs { dst[i * nc + c] = src[i] as i32; } }
    }
    Ok(r.pos / 8)
}

fn subframe(r: &mut Br, out: &mut [i64], bps: u32) -> Result<()> {
    if r.read(1)? != 0 { return err("flac: subframe padding bit set"); }
    let ty = r.read(6)? as u32;
    let mut wasted = 0;
    if r.read(1)? == 1 { wasted = r.unary()? + 1; }
    if wasted >= bps { return err("flac: wasted bits >= sample size"); }
    let bps = bps - wasted;
    let n = out.len();
    match ty {
        0 => { let v = r.read_signed(bps)?; out.iter_mut().for_each(|x| *x = v); }
        1 => { for x in out.iter_mut() { *x = r.read_signed(bps)?; } }
        8..=15 => {
            let ord = (ty & 7) as usize;
            if ord > 4 || ord > n { return err("flac: bad fixed order"); }
            for slot in out.iter_mut().take(ord) { *slot = r.read_signed(bps)?; }
            residual(r, out, ord)?;
            match ord {
                0 => {}
                1 => { let mut a = out[0]; for x in out[1..n].iter_mut() { a += *x; *x = a; } }
                2 => { let (mut a, mut b) = (out[0], out[1]);
                       for x in out[2..n].iter_mut() { let v = *x + 2 * b - a; a = b; b = v; *x = v; } }
                3 => { let (mut a, mut b, mut c) = (out[0], out[1], out[2]);
                       for x in out[3..n].iter_mut() { let v = *x + 3 * c - 3 * b + a; a = b; b = c; c = v; *x = v; } }
                _ => { let (mut a, mut b, mut c, mut d) = (out[0], out[1], out[2], out[3]);
                       for x in out[4..n].iter_mut() { let v = *x + 4 * d - 6 * c + 4 * b - a; a = b; b = c; c = d; d = v; *x = v; } }
            }
        }
        32..=63 => {
            let ord = (ty & 31) as usize + 1;
            if ord > n { return err("flac: LPC order > block size"); }
            for slot in out.iter_mut().take(ord) { *slot = r.read_signed(bps)?; }
            let prec = r.read(4)? as u32 + 1;
            if prec == 16 { return err("flac: invalid LPC precision"); }
            let shift = r.read_signed(5)?;
            if shift < 0 { return err("flac: negative LPC shift"); }
            let mut co = [0i64; 32];
            for c in co.iter_mut().take(ord) { *c = r.read_signed(prec)?; }
            residual(r, out, ord)?;
            lpc_restore(out, &co, ord, shift as u32, n)?;
        }
        _ => return err("flac: reserved subframe type"),
    }
    if wasted > 0 { out.iter_mut().for_each(|x| *x <<= wasted); }
    Ok(())
}

/// One term of the predictor's sum, checked rather than wrapped.
///
/// A stream that follows the format cannot overflow 64-bit arithmetic here: the
/// coefficients are at most fifteen bits, a sample at most thirty-two, and the
/// order at most thirty-two, so the widest sum is under 2^50. A damaged file
/// states whatever it likes, and in a release build a wrapped sum is a wrong
/// sample that nothing downstream can notice: the file plays, quietly wrong. So
/// the arithmetic is checked, and a file that overflows it is refused by name.
/// Wrapping would be correct for the format only if the format bounded what
/// these values may be, and it does not bound a file that is damaged.
fn lpc_term(s: i64, c: i64, h: i64) -> Result<i64> {
    match c.checked_mul(h).and_then(|p| s.checked_add(p)) {
        Some(v) => Ok(v),
        None => err(format!(
            "flac: the LPC predictor overflows 64-bit arithmetic (coefficient {c} times sample {h}); \
             the file is damaged, and this build refuses it rather than wrapping the arithmetic"
        )),
    }
}

/// The predictor's output added to the residual, checked for the same reason.
fn lpc_add(x: i64, s: i64, shift: u32) -> Result<i64> {
    match x.checked_add(s >> shift) {
        Some(v) => Ok(v),
        None => err(format!(
            "flac: the LPC predictor overflows 64-bit arithmetic (residual {x} plus {s} >> {shift}); \
             the file is damaged, and this build refuses it rather than wrapping the arithmetic"
        )),
    }
}

fn lpc_restore(out: &mut [i64], co: &[i64], ord: usize, shift: u32, n: usize) -> Result<()> {
    macro_rules! k { ($kk:expr) => {{
        let mut h = [0i64; $kk];
        h.copy_from_slice(&out[..$kk]);
        for x in out[$kk..n].iter_mut() {
            let mut s = 0i64;
            let mut j = 0;
            while j < $kk { s = lpc_term(s, co[j], h[$kk - 1 - j])?; j += 1; }
            let v = lpc_add(*x, s, shift)?;
            *x = v;
            h.rotate_left(1);
            h[$kk - 1] = v;
        }
    }}; }
    match ord {
        1 => k!(1), 2 => k!(2), 3 => k!(3), 4 => k!(4), 5 => k!(5), 6 => k!(6),
        7 => k!(7), 8 => k!(8), 9 => k!(9), 10 => k!(10), 11 => k!(11), 12 => k!(12),
        _ => {
            let mut h = [0i64; 32];
            for j in 0..ord { h[j] = out[ord - 1 - j]; }
            for x in out[ord..n].iter_mut() {
                let mut s = 0i64;
                for (c, hv) in co[..ord].iter().zip(h[..ord].iter()) { s = lpc_term(s, *c, *hv)?; }
                let v = lpc_add(*x, s, shift)?;
                *x = v;
                h.copy_within(0..ord - 1, 1);
                h[0] = v;
            }
        }
    }
    Ok(())
}

fn residual(r: &mut Br, out: &mut [i64], ord: usize) -> Result<()> {
    let method = r.read(2)?;
    if method > 1 { return err("flac: bad residual coding method"); }
    let (pbits, esc) = if method == 0 { (4, 15) } else { (5, 31) };
    let po = r.read(4)? as u32;
    let n = out.len();
    let parts = 1usize << po;
    if !n.is_multiple_of(parts) || (n >> po) < ord { return err("flac: bad partition order"); }
    let psize = n >> po;
    let mut i = ord;
    for p in 0..parts {
        let cnt = if p == 0 { psize - ord } else { psize };
        let k = r.read(pbits)? as u32;
        if k == esc {
            let nb = r.read(5)? as u32;
            for _ in 0..cnt { out[i] = r.read_signed(nb)?; i += 1; }
        } else {
            
            let d = r.d; let total = d.len() * 8;
            let mut pos = r.pos;
            let kk = k as usize;
            let dst = &mut out[i..i + cnt];
            let mut done = 0usize;
            for o in dst.iter_mut() {
                if pos >= total { break; }
                let sh = (pos & 7) as u32;
                let w = ld64(d, pos >> 3);
                let t = w << sh;
                let q = t.leading_zeros() as usize;
                if sh as usize + q + 1 + kk > 64 { break; }
                let low = if kk == 0 { 0 } else { (w << (sh + q as u32 + 1)) >> (64 - kk) };
                pos += q + 1 + kk;
                let u = ((q as u64) << kk) | low;
                *o = ((u >> 1) as i64) ^ -((u & 1) as i64);
                done += 1;
            }
            i += cnt; r.pos = pos;   
            
            for o in dst[done..].iter_mut() {
                let q = r.unary()? as u64;
                let low = r.read(k)?;
                let u = (q << k) | low;
                *o = ((u >> 1) as i64) ^ -((u & 1) as i64);
            }
        }
    }
    Ok(())
}

const BLOCK: usize = 4096;

enum Sub { Constant(i64), Verbatim, Fixed(usize), Lpc { order: usize, coefs: Vec<i64>, shift: u32, prec: u32 } }

struct Cand { sub: Sub, resid: Vec<i64>, est_bits: u64 }

fn est_rice(res: &[i64], n: usize, ord: usize) -> (u64, u32) {
    
    let zz: Vec<u64> = res.iter().map(|&e| ((e << 1) ^ (e >> 63)) as u64).collect();
    let mut best = (u64::MAX, 0u32);
    for po in 0..=8u32 {
        let parts = 1usize << po;
        if !n.is_multiple_of(parts) || (n >> po) <= ord { break; }
        let ps = n >> po;
        let mut bits = 0u64;
        let mut idx = 0usize;
        for p in 0..parts {
            let cnt = if p == 0 { ps - ord } else { ps };
            let sum: u64 = zz[idx..idx + cnt].iter().sum();
            idx += cnt;
            bits += 4 + rice_cost_est(sum, cnt as u64).1;
        }
        if bits < best.0 { best = (bits, po); }
    }
    best
}

fn rice_cost_est(sum: u64, cnt: u64) -> (u32, u64) {
    if cnt == 0 { return (0, 0); }
    let mean = sum / cnt;
    let mut k = 0u32;
    while k < 30 && (1u64 << (k + 1)) <= mean + 1 { k += 1; }
    let mut best = (k, u64::MAX);
    for kk in [k.saturating_sub(1), k, (k + 1).min(30)] {
        let b = cnt * (kk as u64 + 1) + (sum >> kk);
        if b < best.1 { best = (kk, b); }
    }
    best
}

fn fixed_resid(x: &[i64], ord: usize) -> Vec<i64> {
    let n = x.len();
    let mut r = Vec::with_capacity(n - ord);
    for i in ord..n {
        r.push(match ord {
            0 => x[i],
            1 => x[i] - x[i - 1],
            2 => x[i] - 2 * x[i - 1] + x[i - 2],
            3 => x[i] - 3 * x[i - 1] + 3 * x[i - 2] - x[i - 3],
            _ => x[i] - 4 * x[i - 1] + 6 * x[i - 2] - 4 * x[i - 3] + x[i - 4],
        });
    }
    r
}

fn lpc_candidates(x: &[i64], bps: u32) -> Vec<(usize, Vec<i64>, u32, u32)> {
    const MAXO: usize = 12;
    let n = x.len();
    if n < 32 { return vec![]; }
    
    let mut w = vec![0f64; n];
    let p = 0.5f64;
    let edge = (p * (n as f64 - 1.0) / 2.0) as usize;
    for (i, wi) in w.iter_mut().enumerate() {
        *wi = if i < edge { 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / edge as f64).cos()) }
        else if i >= n - edge { 0.5 * (1.0 - (std::f64::consts::PI * (n - 1 - i) as f64 / edge as f64).cos()) } else { 1.0 };
    }
    let xs: Vec<f64> = x.iter().zip(&w).map(|(&a, &b)| a as f64 * b).collect();
    let mut ac = [0f64; MAXO + 1];
    for lag in 0..=MAXO { let mut s = 0.0; for i in lag..n { s += xs[i] * xs[i - lag]; } ac[lag] = s; }
    if ac[0] <= 0.0 { return vec![]; }
    ac[0] *= 1.0 + 1e-9;
    
    let mut a = [0f64; MAXO + 1];
    let mut err = ac[0];
    let mut all: Vec<(usize, [f64; MAXO])> = Vec::new();
    for m in 1..=MAXO {
        let mut acc = ac[m];
        for j in 1..m { acc -= a[j] * ac[m - j]; }
        let k = acc / err;
        let mut na = a;
        na[m] = k;
        for j in 1..m { na[j] = a[j] - k * a[m - j]; }
        a = na;
        err *= 1.0 - k * k;
        if err <= 0.0 { break; }
        let mut c = [0f64; MAXO]; c[..m].copy_from_slice(&a[1..=m]);
        all.push((m, c));
    }
    let mut out = Vec::new();
    for &(m, ref c) in &all {
        if !matches!(m, 2 | 4 | 6 | 8 | 12) { continue; }
        let prec_max = 15u32;
        let mut prec = 12u32.min(prec_max);
        
        let lg = (usize::BITS - (m - 1).leading_zeros()) as u32;
        while prec > 5 && bps + prec + lg > 32 { prec -= 1; }
        let cmax = c[..m].iter().fold(0f64, |a, &b| a.max(b.abs()));
        if cmax <= 0.0 { continue; }
        let e = cmax.log2().floor() as i32 + 1; 
        let shift = (prec as i32 - 1 - e).clamp(0, 15) as u32;
        let qmax = (1i64 << (prec - 1)) - 1;
        let mut q = Vec::with_capacity(m);
        let mut errf = 0f64;
        for &cj in c.iter().take(m) {
            errf += cj * (1u64 << shift) as f64;
            let qi = (errf.round() as i64).clamp(-qmax - 1, qmax);
            errf -= qi as f64;
            q.push(qi);
        }
        out.push((m, q, shift, prec));
    }
    out
}

fn lpc_resid(x: &[i64], co: &[i64], shift: u32) -> Vec<i64> {
    let ord = co.len();
    let mut r = Vec::with_capacity(x.len() - ord);
    for i in ord..x.len() {
        let mut s = 0i64;
        for j in 0..ord { s += co[j] * x[i - 1 - j]; }
        r.push(x[i] - (s >> shift));
    }
    r
}

fn best_candidate(x: &[i64], bps: u32) -> (Cand, u32) {
    
    let or = x.iter().fold(0i64, |a, &b| a | b);
    let wasted = if or == 0 { 0 } else { or.trailing_zeros().min(bps - 1) };
    let xs: Vec<i64> = if wasted > 0 { x.iter().map(|&v| v >> wasted).collect() } else { x.to_vec() };
    let bps = bps - wasted;
    let n = xs.len();
    if xs.iter().all(|&v| v == xs[0]) {
        return (Cand { sub: Sub::Constant(xs[0]), resid: vec![], est_bits: bps as u64 }, wasted);
    }
    let mut best = Cand { sub: Sub::Verbatim, resid: vec![], est_bits: n as u64 * bps as u64 };
    for ord in 0..=4usize {
        if ord >= n { break; }
        let res = fixed_resid(&xs, ord);
        let (b, _po) = est_rice(&res, n, ord);
        let total = ord as u64 * bps as u64 + 2 + b;
        if total < best.est_bits { best = Cand { sub: Sub::Fixed(ord), resid: res, est_bits: total }; }
    }
    for (ord, co, shift, prec) in lpc_candidates(&xs, bps) {
        let res = lpc_resid(&xs, &co, shift);
        let (b, _po) = est_rice(&res, n, ord);
        let total = ord as u64 * bps as u64 + 4 + 5 + ord as u64 * prec as u64 + 2 + b;
        if total < best.est_bits { best = Cand { sub: Sub::Lpc { order: ord, coefs: co, shift, prec }, resid: res, est_bits: total }; }
    }
    (best, wasted)
}

fn write_subframe(w: &mut BitWriter, x: &[i64], bps: u32, c: &Cand, wasted: u32) {
    let sh: Vec<i64>;
    let xs: &[i64] = if wasted > 0 { sh = x.iter().map(|&v| v >> wasted).collect(); &sh } else { x };
    let eb = bps - wasted;
    w.put(0, 1);
    let ty: u64 = match c.sub { Sub::Constant(_) => 0, Sub::Verbatim => 1, Sub::Fixed(o) => 8 + o as u64, Sub::Lpc { order, .. } => 32 + order as u64 - 1 };
    w.put(ty, 6);
    if wasted > 0 { w.put(1, 1); w.unary_zeros(wasted - 1); } else { w.put(0, 1); }
    match &c.sub {
        Sub::Constant(v) => w.put_signed(*v, eb),
        Sub::Verbatim => for &v in xs { w.put_signed(v, eb); },
        Sub::Fixed(o) => { for &v in &xs[..*o] { w.put_signed(v, eb); } write_residual(w, &c.resid, xs.len(), *o); }
        Sub::Lpc { order, coefs, shift, prec } => {
            for &v in &xs[..*order] { w.put_signed(v, eb); }
            w.put(*prec as u64 - 1, 4);
            w.put_signed(*shift as i64, 5);
            for &cf in coefs { w.put_signed(cf, *prec); }
            write_residual(w, &c.resid, xs.len(), *order);
        }
    }
}

fn write_residual(w: &mut BitWriter, res: &[i64], n: usize, ord: usize) {
    
    let zz: Vec<u64> = res.iter().map(|&e| ((e << 1) ^ (e >> 63)) as u64).collect();
    let mut best: Option<(u64, u32, Vec<u32>)> = None;
    for po in 0..=8u32 {
        let parts = 1usize << po;
        if !n.is_multiple_of(parts) || (n >> po) <= ord { break; }
        let ps = n >> po;
        let (mut bits, mut idx) = (0u64, 0usize);
        let mut ks = Vec::with_capacity(parts);
        for p in 0..parts {
            let cnt = if p == 0 { ps - ord } else { ps };
            let part = &zz[idx..idx + cnt]; idx += cnt;
            let sum: u64 = part.iter().sum();
            let (k0, _) = rice_cost_est(sum, cnt as u64);
            let mut bk = (0u32, u64::MAX);
            for k in k0.saturating_sub(1)..=(k0 + 1).min(30) {
                let b: u64 = part.iter().map(|&u| (u >> k) + 1 + k as u64).sum();
                if b < bk.1 { bk = (k, b); }
            }
            ks.push(bk.0); bits += bk.1 + 5;
        }
        if best.as_ref().map_or(true, |b| bits < b.0) { best = Some((bits, po, ks)); }
    }
    let (_, po, ks) = best.unwrap();
    let method = if ks.iter().any(|&k| k >= 15) { 1 } else { 0 };
    w.put(method, 2);
    w.put(po as u64, 4);
    let pb = if method == 0 { 4 } else { 5 };
    let (parts, ps) = (1usize << po, n >> po);
    let mut idx = 0;
    for (p, &k) in ks.iter().enumerate().take(parts) {
        let cnt = if p == 0 { ps - ord } else { ps };
        w.put(k as u64, pb);
        for &u in &zz[idx..idx + cnt] {
            w.unary_zeros((u >> k) as u32);
            w.put(u & ((1u64 << k) - 1), k);
        }
        idx += cnt;
    }
}

fn utf8_num(w: &mut BitWriter, v: u64) {
    if v < 0x80 { w.put(v, 8); return; }
    let mut nbytes = 2;
    while v >> (6 * (nbytes - 1) + (7 - nbytes)) != 0 { nbytes += 1; }
    let lead = (0xFFu64 << (8 - nbytes)) & 0xFF;
    w.put(lead | (v >> (6 * (nbytes - 1))), 8);
    for i in (0..nbytes - 1).rev() { w.put(0x80 | ((v >> (6 * i)) & 0x3F), 8); }
}

pub fn encode(a: &AudioBuffer) -> Result<Vec<u8>> {
    let mut cur = std::io::Cursor::new(Vec::new());
    encode_stream(&mut crate::media::audio::BufferSource::new(a)?, &mut cur)?;
    Ok(cur.into_inner())
}

/// The header one FLAC frame is written with: the block size, bit depth and channel
/// count of the stream, the frame number, and the two codes the format stores in
/// place of the sample rate and the sample size. They are one object, and they are
/// the same object at every frame of a stream except the number.
struct FrameHeader {
    bs: usize,
    bps: u32,
    nch: usize,
    fno: u64,
    sr_code: u32,
    ss_code: u32,
}

struct BlockEnc { chans: Vec<Vec<i64>>, w: BitWriter }

impl BlockEnc {
    fn new(nch: usize) -> Self { BlockEnc { chans: vec![Vec::new(); nch], w: BitWriter::new() } }

    fn frame(&mut self, samples: &[i32], h: FrameHeader) {
        let FrameHeader { bs, bps, nch, fno, sr_code, ss_code } = h;
        let Self { chans, w } = self;
        for c in 0..nch {
            let v = &mut chans[c];
            v.clear();
            v.extend((0..bs).map(|i| samples[i * nch + c] as i64));
        }
        let mut chosen: Vec<(Cand, u32, u32)> = Vec::new(); 
        let mut code = nch as u64 - 1;
        if nch == 2 {
            let (cl, cr, cm, cs, m, sd) = {
                let (l, r) = (&chans[0], &chans[1]);
                let m: Vec<i64> = l.iter().zip(r.iter()).map(|(&a, &b)| (a + b) >> 1).collect();
                let sd: Vec<i64> = l.iter().zip(r.iter()).map(|(&a, &b)| a - b).collect();
                (best_candidate(l, bps), best_candidate(r, bps), best_candidate(&m, bps), best_candidate(&sd, bps + 1), m, sd)
            };
            let e = |c: &(Cand, u32)| c.0.est_bits;
            let opts = [(e(&cl) + e(&cr), 1u8), (e(&cl) + e(&cs), 8), (e(&cr) + e(&cs), 9), (e(&cm) + e(&cs), 10)];
            let (_, mode) = *opts.iter().min_by_key(|o| o.0).unwrap();
            match mode {
                1 => { code = 1; chosen = vec![(cl.0, cl.1, bps), (cr.0, cr.1, bps)]; }
                8 => { code = 8; chosen = vec![(cl.0, cl.1, bps), (cs.0, cs.1, bps + 1)]; chans[1] = sd; }
                9 => { code = 9; chosen = vec![(cs.0, cs.1, bps + 1), (cr.0, cr.1, bps)]; chans[0] = sd; }
                _ => { code = 10; chosen = vec![(cm.0, cm.1, bps), (cs.0, cs.1, bps + 1)]; chans[0] = m; chans[1] = sd; }
            }
        } else {
            for ch in chans.iter().take(nch) { let b = best_candidate(ch, bps); chosen.push((b.0, b.1, bps)); }
        }
        w.reset();
        w.put(0b11111111111110, 14); w.put(0, 1); w.put(0, 1); 
        let bs_code = if bs == 4096 { 12 } else if bs <= 256 { 6 } else { 7 };
        w.put(bs_code as u64, 4); w.put(sr_code as u64, 4); w.put(code, 4); w.put(ss_code as u64, 3); w.put(0, 1);
        utf8_num(w, fno);
        if bs_code == 6 { w.put(bs as u64 - 1, 8); } else if bs_code == 7 { w.put(bs as u64 - 1, 16); }
        let c8 = crc8(&w.out); w.put(c8 as u64, 8);
        for (c, (cand, wasted, sb)) in chosen.iter().enumerate() { write_subframe(w, &chans[c], *sb, cand, *wasted); }
        w.align();
        let c16 = crc16_8(&w.out); w.put(c16 as u64, 16);
    }
}

fn wr(e: std::io::Error) -> MediaError { MediaError(format!("flac: write failed: {e}")) }
fn sk(e: std::io::Error) -> MediaError { MediaError(format!("flac: seek failed: {e}")) }

pub fn encode_stream<S: crate::media::audio::Source + ?Sized, W: std::io::Write + std::io::Seek>(src: &mut S, sink: &mut W) -> Result<()> {
    let f = src.format();
    if f.channels() == 0 || f.channels() > 8 { return err("flac: 1..8 channels supported"); }
    if f.source_bits < 4 || f.source_bits > 32 { return err("flac: bit depth 4..32 supported"); }
    if f.sample_rate == 0 || f.sample_rate >= 1 << 20 { return err("flac: sample rate out of range"); }
    let nch = f.channels() as usize;
    let bps = f.source_bits as u32;
    let mut hdr: Vec<u8> = Vec::with_capacity(42);
    hdr.extend_from_slice(b"fLaC");
    hdr.extend_from_slice(&[0x80, 0, 0, 34]);
    hdr.extend_from_slice(&[0u8; 34]); 
    sink.write_all(&hdr).map_err(wr)?;
    let sr_code = match f.sample_rate { 88200 => 1, 176400 => 2, 192000 => 3, 8000 => 4, 16000 => 5, 22050 => 6, 24000 => 7, 32000 => 8, 44100 => 9, 48000 => 10, 96000 => 11, _ => 0 };
    let ss_code = match bps { 8 => 1, 12 => 2, 16 => 4, 20 => 5, 24 => 6, 32 => 7, _ => 0 };
    let nb = (bps as usize).div_ceil(8);
    let mut md5 = Md5::new();
    let mut mbuf: Vec<u8> = Vec::with_capacity(1 << 16);
    let mut enc = BlockEnc::new(nch);
    let mut samples: Vec<i32> = Vec::new();
    let (mut minf, mut maxf) = (u32::MAX, 0u32);
    let mut fno = 0u64;
    let mut total = 0u64;
    loop {
        let n = src.read_block(&mut samples, BLOCK)?;
        if n == 0 { break; }
        enc.frame(&samples, FrameHeader { bs: n, bps, nch, fno, sr_code, ss_code });
        for &s in &samples { mbuf.extend_from_slice(&s.to_le_bytes()[..nb]); if mbuf.len() >= 1 << 16 { md5.update(&mbuf); mbuf.clear(); } }
        let fl = enc.w.out.len() as u32;
        minf = minf.min(fl); maxf = maxf.max(fl);
        sink.write_all(&enc.w.out).map_err(wr)?;
        fno += 1;
        total += n as u64;
    }
    md5.update(&mbuf);
    if total == 0 { minf = 0; }
    let mut si = BitWriter::new();
    si.put(BLOCK as u64, 16); si.put(BLOCK as u64, 16);
    si.put(minf as u64, 24); si.put(maxf as u64, 24);
    si.put(f.sample_rate as u64, 20); si.put(nch as u64 - 1, 3); si.put(bps as u64 - 1, 5); si.put(total, 36);
    let mut si_bytes = si.out.clone();
    si_bytes.extend_from_slice(&md5.finish());
    let end = sink.stream_position().map_err(sk)?;
    sink.seek(std::io::SeekFrom::Start(8)).map_err(sk)?;
    sink.write_all(&si_bytes).map_err(wr)?;
    sink.seek(std::io::SeekFrom::Start(end)).map_err(sk)?;
    Ok(())
}

fn fill_exact<R: std::io::Read>(r: &mut R, buf: &mut Vec<u8>, n: usize) -> Result<()> {
    let mut chunk = [0u8; 65536];
    let mut left = n;
    while left > 0 {
        let k = left.min(65536);
        let mut got = 0;
        while got < k {
            match r.read(&mut chunk[got..k]) {
                Ok(0) => return Err(MediaError("flac: truncated metadata".into())),
                Ok(m) => got += m,
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(MediaError(format!("flac: read failed: {e}"))),
            }
        }
        buf.extend_from_slice(&chunk[..k]);
        left -= k;
    }
    Ok(())
}

pub struct FlacReader<R: std::io::Read> {
    r: R,
    buf: Vec<u8>,
    pos: usize,
    info: StreamInfo,
    nch: usize,
    chans: Vec<Vec<i64>>,
    pend: Vec<i32>,
    pend_off: usize,
    eof: bool,
    verify_crc: bool,
    md5: Option<Md5>,
    md5_ok: Option<bool>,
    frames: u64,
}

impl<R: std::io::Read> FlacReader<R> {
    pub fn new(mut r: R) -> Result<Self> {
        let mut buf: Vec<u8> = Vec::new();
        fill_exact(&mut r, &mut buf, 4)?;
        if &buf[0..4] != b"fLaC" { return err("not a FLAC file"); }
        let mut si: Option<StreamInfo> = None;
        loop {
            let h0 = buf.len();
            fill_exact(&mut r, &mut buf, 4)?;
            let h = buf[h0];
            let last = h & 0x80 != 0;
            let ty = h & 0x7f;
            let len = (buf[h0 + 1] as usize) << 16 | (buf[h0 + 2] as usize) << 8 | buf[h0 + 3] as usize;
            fill_exact(&mut r, &mut buf, len)?;
            if ty == 0 {
                if len < 34 { return err("flac: short STREAMINFO"); }
                let b = &buf[h0 + 4..h0 + 4 + len];
                let mut rr = Br { d: b, pos: 80 };
                let sr = rr.read(20)? as u32;
                let ch = rr.read(3)? as u16 + 1;
                let bps = rr.read(5)? as u8 + 1;
                let ts = rr.read(36)?;
                let mut md5 = [0u8; 16];
                md5.copy_from_slice(&b[18..34]);
                si = Some(StreamInfo { sample_rate: sr, channels: ch, bits: bps, total_samples: ts, md5 });
            } else if ty == 127 {
                return err("flac: invalid metadata type");
            }
            if last { break; }
        }
        let info = si.ok_or_else(|| MediaError("flac: no STREAMINFO".into()))?;
        let nch = info.channels as usize;
        let pos = buf.len();
        Ok(FlacReader {
            r, buf, pos, info, nch,
            chans: vec![Vec::new(); nch],
            pend: Vec::new(), pend_off: 0,
            eof: false, verify_crc: true,
            md5: None, md5_ok: None, frames: 0,
        })
    }

    pub fn with_md5(mut self, on: bool) -> Self { self.md5 = if on { Some(Md5::new()) } else { None }; self }
    pub fn with_crc(mut self, on: bool) -> Self { self.verify_crc = on; self }
    pub fn stream_info(&self) -> &StreamInfo { &self.info }
    pub fn frames_decoded(&self) -> u64 { self.frames }
    
    pub fn md5_ok(&self) -> Option<bool> { self.md5_ok }

    fn read_more(&mut self) -> Result<()> {
        if self.eof { return Ok(()); }
        let mut chunk = [0u8; 65536];
        match self.r.read(&mut chunk) {
            Ok(0) => self.eof = true,
            Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(MediaError(format!("flac: read failed: {e}"))),
        }
        Ok(())
    }

    fn close_md5(&mut self) {
        if self.md5_ok.is_none()
            && let Some(m) = self.md5.take() {
                self.md5_ok = if self.info.md5 == [0u8; 16] { None } else { Some(m.finish() == self.info.md5) };
            }
    }

    fn next_frame(&mut self) -> Result<bool> {
        loop {
            if self.pos >= 1 << 20 { self.buf.drain(..self.pos); self.pos = 0; }
            if self.buf.len() - self.pos < 2 {
                if self.eof { self.close_md5(); return Ok(false); }
                self.read_more()?;
                if self.buf.len() - self.pos < 2 { self.close_md5(); return Ok(false); }
            }
            self.pend.clear();
            match decode_frame(&self.buf, self.pos, &self.info, self.nch, &mut self.chans, &mut self.pend, self.verify_crc) {
                Ok(end) => {
                    self.pos = end;
                    if let Some(m) = self.md5.as_mut() {
                        let nb = (self.info.bits as usize).div_ceil(8);
                        let mut b: Vec<u8> = Vec::with_capacity(1 << 16);
                        for &s in &self.pend { b.extend_from_slice(&s.to_le_bytes()[..nb]); if b.len() >= 1 << 16 { m.update(&b); b.clear(); } }
                        m.update(&b);
                    }
                    self.pend_off = 0;
                    self.frames += 1;
                    return Ok(true);
                }
                Err(e) if e.0 == EOD => {
                    if self.eof { return err("flac: truncated frame"); }
                    self.read_more()?;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl<R: std::io::Read> crate::media::audio::Source for FlacReader<R> {
    fn format(&self) -> crate::media::audio::StreamFormat {
        {
            let mut f = crate::media::audio::stream_int(self.info.sample_rate, self.info.channels, self.info.bits)
                .unwrap_or_else(|_| unreachable!("STREAMINFO was validated when the reader opened"));
            if self.info.total_samples > 0 { f = f.with_total_frames(self.info.total_samples); }
            f
        }
    }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        out.clear();
        let nch = self.nch;
        let avail = (self.pend.len() - self.pend_off) / nch;
        let n = avail.min(max_frames);
        if n > 0 {
            out.extend_from_slice(&self.pend[self.pend_off..self.pend_off + n * nch]);
            self.pend_off += n * nch;
        }
        if n < max_frames && self.next_frame()? {
            let avail2 = self.pend.len() / nch;
            let n2 = avail2.min(max_frames - n);
            out.extend_from_slice(&self.pend[..n2 * nch]);
            self.pend_off = n2 * nch;
        }
        Ok(out.len() / nch)
    }
}
