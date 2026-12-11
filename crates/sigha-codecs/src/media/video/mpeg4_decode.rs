use crate::media::util::{err, Result};
use crate::media::video::mpeg4::{parse_vop, Bits, VopType, Vol};
use crate::media::video::mpeg4_tables as t;

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl Frame {
    /// The plane layout these planes were allocated with: the macroblock grid
    /// when the planes are padded to it, the frame's own width when they are
    /// tight. Whoever converts a plane has to know which of the two it is.
    pub fn strides(&self) -> (usize, usize) {
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        if self.y.len() == self.width * self.height && self.u.len() == cw * ch {
            (self.width, cw)
        } else {
            let (pw, _ph) = plane_dims(self.width, self.height);
            (pw, pw / 2)
        }
    }

    pub fn visible(&self) -> Frame {
        if self.y.len() == self.width * self.height
            && self.u.len() == self.width.div_ceil(2) * self.height.div_ceil(2)
        {
            return Frame {
                width: self.width,
                height: self.height,
                y: self.y.clone(),
                u: self.u.clone(),
                v: self.v.clone(),
            };
        }
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let (pw, _ph) = plane_dims(self.width, self.height);
        let cstride = pw / 2;
        let mut out = Frame {
            width: self.width,
            height: self.height,
            y: vec![0; self.width * self.height],
            u: vec![0; cw * ch],
            v: vec![0; cw * ch],
        };
        for row in 0..self.height {
            out.y[row * self.width..][..self.width]
                .copy_from_slice(&self.y[row * pw..][..self.width]);
        }
        for (dst, src) in [(&mut out.u, &self.u), (&mut out.v, &self.v)] {
            for row in 0..ch {
                dst[row * cw..][..cw].copy_from_slice(&src[row * cstride..][..cw]);
            }
        }
        out
    }
}

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const DC_OUTSIDE: i32 = 1024;

const ALT_SCAN_H: [usize; 64] = [
     0,  1,  2,  3,  8,  9, 16, 17,
    10, 11,  4,  5,  6,  7, 15, 14,
    13, 12, 19, 18, 24, 25, 32, 33,
    26, 27, 20, 21, 22, 23, 28, 29,
    30, 31, 34, 35, 40, 41, 48, 49,
    42, 43, 36, 37, 38, 39, 44, 45,
    46, 47, 50, 51, 56, 57, 58, 59,
    52, 53, 54, 55, 60, 61, 62, 63,
];

const ALT_SCAN_V: [usize; 64] = [
     0,  8, 16, 24,  1,  9,  2, 10,
    17, 25, 32, 40, 48, 56, 57, 49,
    41, 33, 26, 18,  3, 11,  4, 12,
    19, 27, 34, 42, 50, 58, 35, 43,
    51, 59, 20, 28,  5, 13,  6, 14,
    21, 29, 36, 44, 52, 60, 37, 45,
    53, 61, 22, 30,  7, 15, 23, 31,
    38, 46, 54, 62, 39, 47, 55, 63,
];

#[derive(Clone, Copy)]
struct Ev { last: bool, run: usize, level: i32 }

fn lookup(table: &[(u32, u8, u8, u8, u16)], code: u32, len: u8) -> Option<Ev> {
    table.iter().find(|&&(c, l, _, _, _)| c == code && l == len)
        .map(|&(_, _, last, run, level)| Ev { last: last == 1, run: run as usize, level: level as i32 })
}

fn read_plain(b: &mut Bits, table: &[(u32, u8, u8, u8, u16)]) -> Result<Ev> {
    let mut code = 0u32;
    for len in 1..=13u8 {
        code = (code << 1) | b.u(1)?;
        if len >= 2 {
            if let Some(mut ev) = lookup(table, code, len) {
                let sign = b.u(1)?;
                if sign == 1 { ev.level = -ev.level; }
                return Ok(ev);
            }
        }
    }
    err("mpeg4: no VLC matched in 13 bits, so the coefficient stream is misaligned")
}

fn read_event(b: &mut Bits, table: &[(u32, u8, u8, u8, u16)]) -> Result<Ev> {
    let mut code = 0u32;
    for len in 1..=13u8 {
        code = (code << 1) | b.u(1)?;
        if len >= 2 && len != 7 {
            if let Some(mut ev) = lookup(table, code, len) {
                let sign = b.u(1)?;
                if sign == 1 { ev.level = -ev.level; }
                return Ok(ev);
            }
        }
        if len == 7 {
            if code == 0b0000011 {
                if b.u(1)? == 0 {
                    let ev = read_plain(b, table)?;
                    let lmax = t::lmax(table, ev.last, ev.run)
                        .ok_or_else(|| crate::media::util::MediaError("mpeg4: escape mode 1 with no LMAX".into()))?;
                    let abs = ev.level.abs() + lmax;
                    let lv = if ev.level < 0 { -abs } else { abs };
                    return Ok(Ev { last: ev.last, run: ev.run, level: lv });
                }
                if b.u(1)? == 0 {
                    let ev = read_plain(b, table)?;
                    let rmax = t::rmax(table, ev.last, ev.level)
                        .ok_or_else(|| crate::media::util::MediaError("mpeg4: escape mode 2 with no RMAX".into()))?;
                    return Ok(Ev { last: ev.last, run: ev.run + rmax + 1, level: ev.level });
                }
                let last = b.u(1)? == 1;
                let run = b.u(6)? as usize;
                if b.u(1)? != 1 { return err("mpeg4: escape marker bit missing before the level"); }
                let raw = b.u(12)? as i32;
                if b.u(1)? != 1 { return err("mpeg4: escape marker bit missing after the level"); }
                let level = if raw >= 0x800 { raw - 0x1000 } else { raw };
                if level == 0 || level == -2048 { return err("mpeg4: reserved escape level"); }
                return Ok(Ev { last, run, level });
            }
            if let Some(mut ev) = lookup(table, code, len) {
                
                if b.u(1)? == 1 { ev.level = -ev.level; }
                return Ok(ev);
            }
        }
    }
    err("mpeg4: no VLC matched in 13 bits, so the coefficient stream is misaligned")
}

fn read_dc_diff(b: &mut Bits, table: &[(u16, u8, u8)]) -> Result<i32> {
    let mut code = 0u32;
    for len in 1..=11u8 {
        code = (code << 1) | b.u(1)?;
        if let Some(&(_, _, size)) = table.iter().find(|&&(c, l, _)| c as u32 == code && l == len) {
            if size == 0 { return Ok(0); }
            let v = b.u(size as u32)? as i32;
            
            return Ok(if v >= (1 << (size - 1)) { v } else { v - (1 << size) + 1 });
        }
    }
    err("mpeg4: no DC size VLC matched in 11 bits")
}

fn div_round_half_away(n: i32, d: i32) -> i32 {
    let d = d.abs();
    let q = (n.abs() + d / 2) / d;
    if n < 0 { -q } else { q }
}

fn dc_scaler(q: u32, luma: bool) -> i32 {
    let q = q as i32;
    if luma {
        match q {
            1..=4 => 8,
            5..=8 => 2 * q,
            9..=24 => q + 8,
            _ => 2 * q - 16,
        }
    } else {
        match q {
            1..=4 => 8,
            5..=24 => (q + 13) / 2,
            _ => q - 6,
        }
    }
}

pub fn dc_offset_residue(quant: u32, luma: bool) -> i32 {
    let scaler = dc_scaler(quant, luma);
    DC_OUTSIDE - scaler * div_round_half_away(DC_OUTSIDE, scaler)
}

fn dequant(qf: i32, quant: u32, intra_dc: bool, scaler: i32) -> i32 {
    if qf == 0 { return 0; }
    if intra_dc { return scaler * qf; }
    let mag = (2 * qf.abs() + 1) * quant as i32;
    let mag = if quant.is_multiple_of(2) { mag - 1 } else { mag };
    if qf < 0 { -mag } else { mag }
}

fn block_to_samples(coeffs: &[i32; 64], out: &mut [i32; 64]) {
    let mut idct = [0i32; 64];
    crate::media::video::mpeg4::idct_reference(coeffs, &mut idct);
    for i in 0..64 { out[i] = (idct[i] + 128).clamp(0, 255); }
}

const INTRA_DC_THRESHOLD: [u32; 8] = [99, 13, 15, 17, 19, 21, 23, 0];

pub struct VopState {
    pub kind: VopType,
    pub quant: u32,
    pub intra_dc_vlc_thr: usize,
    
    pub fcode_forward: u32,
    
    pub rounding_type: bool,
    pub coded: bool,
}

fn read_vop_header<'a>(sample: &'a [u8], vol: &Vol) -> Result<(Bits<'a>, VopState)> {
    let v = crate::media::video::mpeg4::find_vop(sample)?;
    let mut b = Bits::new(&sample[v.offset..]);
    let _ = b.u(32)?;
    let kind = match b.u(2)? {
        0 => VopType::I,
        1 => VopType::P,
        2 => VopType::B,
        _ => VopType::S,
    };
    let mut ones = 0;
    while b.u(1)? == 1 { ones += 1; if ones > 64 { return err("mpeg4: modulo_time_base never ended"); } }
    b.marker()?;
    let n = 32 - (vol.time_resolution - 1).leading_zeros();
    let _ = b.u(n)?;
    b.marker()?;
    if !b.flag()? {
        return Ok((b, VopState { kind, quant: 0, intra_dc_vlc_thr: 0, fcode_forward: 1, rounding_type: false, coded: false }));
    }
    
    let has_forward = kind == VopType::P || kind == VopType::S;
    let rounding_type = if has_forward { b.flag()? } else { false };
    let intra_dc_vlc_thr = b.u(3)? as usize;
    let quant = b.u(5)?;
    if quant == 0 { return err("mpeg4: vop_quant 0 is not a legal quantiser"); }
    
    let fcode_forward = if has_forward { b.u(3)? } else { 1 };
    if has_forward && fcode_forward == 0 { return err("mpeg4: vop_fcode_forward 0 is not a legal range class"); }
    Ok((b, VopState { kind, quant, intra_dc_vlc_thr, fcode_forward, rounding_type, coded: true }))
}

pub struct IntraFrame {
    f: Frame,
    mbw: usize,
    bw: usize,
    
    ygeom: (usize, usize),
    cgeom: (usize, usize),
    dc_y: Vec<i32>,
    has_y: Vec<bool>,
    dc_cb: Vec<i32>,
    dc_cr: Vec<i32>,
    has_c: Vec<bool>,
    row_y: Vec<[i32; 7]>,
    col_y: Vec<[i32; 7]>,
    qp_y: Vec<u32>,
    has_row: Vec<bool>,
    has_col: Vec<bool>,
    row_c: [Vec<[i32; 7]>; 2],
    col_c: [Vec<[i32; 7]>; 2],
    qp_c_grid: [Vec<u32>; 2],
    has_row_c: [Vec<bool>; 2],
    has_col_c: [Vec<bool>; 2],
}

/// What a macroblock is before its coefficients: where it sits, how it is coded,
/// and the quantiser it inherits from the macroblock before it.
///
/// The quantiser is a `&mut` because a macroblock can change it (`dquant`), and
/// the caller's value is what the next macroblock starts from. As positional
/// arguments these were seven parameters, four of them integer types and two of
/// them adjacent `usize`s, in a call nobody could check by reading.
struct MbHead<'a> {
    mx: usize,
    my: usize,
    ty: u8,
    cbpc: u8,
    quant: &'a mut u32,
    thr: usize,
    have_quant: bool,
}

/// The DC predictors a picture carries from one macroblock to the next, and the
/// geometry they are indexed in. Both are per-picture, so they travel together.
struct DcState<'a> {
    y: &'a mut [i32],
    cb: &'a mut [i32],
    cr: &'a mut [i32],
    has_y: &'a mut [bool],
    has_c: &'a mut [bool],
    gw: usize,
    gh: usize,
    mbw: usize,
    bw: usize,
}

/// Where a block sits: its macroblock, and the pixel its top-left corner starts
/// at. The two are not the same number: a macroblock holds four luma blocks, so
/// the pixel origin is the macroblock's origin plus the block's place in it.
struct BlockAt {
    mx: usize,
    my: usize,
    px: usize,
    py: usize,
}

/// A plane of a reference picture: its bytes and the width they are laid out in.
/// The height travels with it because a motion vector can run off the end, and
/// the clamp that catches that needs both.
#[derive(Clone, Copy)]
struct Plane<'a> {
    p: &'a [u8],
    w: usize,
    h: usize,
}

/// Where a compensated block is written: the destination plane, its width, and
/// the corner the block starts at.
struct Block<'a> {
    p: &'a mut [u8],
    w: usize,
    x0: usize,
    y0: usize,
}

/// One motion-compensated block: the reference plane it is read from, the block
/// it is written into, the size of the block, and whether rounding is on. Every
/// one of the three callers passed these in the same order.
struct Mc<'a> {
    rp: Plane<'a>,
    dp: Block<'a>,
    w: usize,
    h: usize,
    no_rounding: bool,
}

impl IntraFrame {
    pub fn new(f: Frame, mbw: usize, mbh: usize,
               ygeom: (usize, usize), cgeom: (usize, usize)) -> Self {
        let bw = mbw * 2;
        let bh = mbh * 2;
        IntraFrame {
            f, mbw, bw, ygeom, cgeom,
            dc_y: vec![0; bw * bh], has_y: vec![false; bw * bh],
            dc_cb: vec![0; mbw * mbh], dc_cr: vec![0; mbw * mbh], has_c: vec![false; mbw * mbh],
            row_y: vec![[0; 7]; bw * bh], col_y: vec![[0; 7]; bw * bh], qp_y: vec![0; bw * bh],
            has_row: vec![false; bw * bh], has_col: vec![false; bw * bh],
            row_c: [vec![[0; 7]; mbw * mbh], vec![[0; 7]; mbw * mbh]],
            col_c: [vec![[0; 7]; mbw * mbh], vec![[0; 7]; mbw * mbh]],
            qp_c_grid: [vec![0; mbw * mbh], vec![0; mbw * mbh]],
            has_row_c: [vec![false; mbw * mbh], vec![false; mbw * mbh]],
            has_col_c: [vec![false; mbw * mbh], vec![false; mbw * mbh]],
        }
    }

    pub fn frame_mut(&mut self) -> &mut Frame { &mut self.f }
    pub fn into_frame(self) -> Frame { self.f }

    pub fn mark_inter(&mut self, mx: usize, my: usize) {
        let (bx, by) = (mx * 2, my * 2);
        for dy in 0..2 {
            for dx in 0..2 {
                self.has_y[(by + dy) * self.bw + bx + dx] = false;
                self.has_row[(by + dy) * self.bw + bx + dx] = false;
                self.has_col[(by + dy) * self.bw + bx + dx] = false;
            }
        }
        let k = my * self.mbw + mx;
        for g in 0..2 {
            self.has_c[k] = false;
            self.has_row_c[g][k] = false;
            self.has_col_c[g][k] = false;
        }
    }

    fn mb(&mut self, b: &mut Bits, head: MbHead<'_>) -> Result<()> {
        let MbHead { mx, my, ty, cbpc, quant: quant_in, thr, have_quant } = head;
        let mut quant = *quant_in;
        let (mbw, bw) = (self.mbw, self.bw);
        let (gw_y, gh_y) = self.ygeom;
        let (gw_c, gh_c) = self.cgeom;
        let ac_pred = b.flag()?;
        
        let mut code = 0u32;
        let mut cbpy = None;
        for len in 1..=6u8 {
            code = (code << 1) | b.u(1)?;
            
            if let Some(&(_, _, ci, _)) = t::CBPY_4.iter().find(|&&(c, l, _, _)| c as u32 == code && l == len) {
                cbpy = Some(ci);
                break;
            }
        }
        let cbpy = cbpy.ok_or_else(|| crate::media::util::MediaError("mpeg4: CBPY did not match".into()))?;
        
        if have_quant {
            let dq = b.u(2)? as i32;
            let delta = match dq { 0 => -1, 1 => -2, 2 => 1, _ => 2 };
            quant = (quant as i32 + delta).clamp(1, 31) as u32;
        }
        let use_dc_vlc = quant < INTRA_DC_THRESHOLD[thr.min(7)];
        let mut coef_count = [0usize; 6];
        let scaler_y = dc_scaler(quant, true);
        let scaler_c = dc_scaler(quant, false);

        for (blk, count) in coef_count.iter_mut().enumerate() {
            let luma = blk < 4;
            
            let (px, py, gw, gh) = if luma {
                (mx * 16 + (blk % 2) * 8, my * 16 + (blk / 2) * 8, gw_y, gh_y)
            } else {
                (mx * 8, my * 8, gw_c, gh_c)
            };
            
            let coded = if blk < 4 { (cbpy >> (3 - blk)) & 1 != 0 } else { (cbpc >> (5 - blk)) & 1 != 0 };
            let scaler = if luma { scaler_y } else { scaler_c };

            let (fa, fb, fc) = if luma {
                let (bx, by) = (mx * 2 + blk % 2, my * 2 + blk / 2);
                let at = |x: usize, y: usize| if self.has_y[y * bw + x] { self.dc_y[y * bw + x] } else { DC_OUTSIDE };
                (
                    if bx > 0 { at(bx - 1, by) } else { DC_OUTSIDE },
                    if bx > 0 && by > 0 { at(bx - 1, by - 1) } else { DC_OUTSIDE },
                    if by > 0 { at(bx, by - 1) } else { DC_OUTSIDE },
                )
            } else {
                let g = if blk == 4 { &self.dc_cb } else { &self.dc_cr };
                let at = |x: usize, y: usize| if self.has_c[y * mbw + x] { g[y * mbw + x] } else { DC_OUTSIDE };
                (
                    if mx > 0 { at(mx - 1, my) } else { DC_OUTSIDE },
                    if mx > 0 && my > 0 { at(mx - 1, my - 1) } else { DC_OUTSIDE },
                    if my > 0 { at(mx, my - 1) } else { DC_OUTSIDE },
                )
            };
            
            let dc_offset = DC_OUTSIDE - dc_offset_residue(quant, luma);
            let from_above = (fa - fb).unsigned_abs() < (fb - fc).unsigned_abs();
            if std::env::var("M4V_DIR").is_ok() {
                eprintln!("dir mb=({mx},{my}) blk={blk} fa={fa} fb={fb} fc={fc} from_above={from_above} coded={coded}");
            }
            let chosen = if from_above { fc } else { fa } - dc_offset;

            let mut coeffs = [0i32; 64];
            let dc_f: i32;
            let mut i: usize;
            if use_dc_vlc {
                let table = if luma { t::DC_SIZE_LUMINANCE } else { t::DC_SIZE_CHROMINANCE };
                let diff = read_dc_diff(b, table)?;
                let qfx = diff + div_round_half_away(chosen, scaler);
                dc_f = scaler * qfx;
                if std::env::var("M4V_TRACE").is_ok() {
                    eprintln!("mb=({mx},{my}) blk={blk} quant={quant} scaler={scaler} pred={chosen} diff={diff} qfx={qfx} F={dc_f} => {:.1}", dc_f as f32 / 8.0 + 128.0);
                }
                i = 1;
            } else {
                
                let ev = read_event(b, t::TCOEF_INTRA)?;
                if ev.run != 0 { return err("mpeg4: the first coefficient of an intra block was not the DC"); }
                let qfx = ev.level + div_round_half_away(chosen, scaler);
                dc_f = scaler * qfx;
                i = 1;
                if !ev.last {
                    
                } else {
                    coeffs[0] = dc_f;
                    let mut samples = [0i32; 64];
                    block_to_samples(&coeffs, &mut samples);
                    place(&mut self.f, DcState {
                        y: &mut self.dc_y, cb: &mut self.dc_cb, cr: &mut self.dc_cr,
                        has_y: &mut self.has_y, has_c: &mut self.has_c, gw, gh, mbw, bw,
                    }, BlockAt { mx, my, px, py }, blk, luma, dc_f + dc_offset, &samples);
                    continue;
                }
            }
            
            let mut qf = [0i32; 64];
            
            let scan: &[usize; 64] = if ac_pred {
                if from_above { &ALT_SCAN_H } else { &ALT_SCAN_V }
            } else {
                &ZIGZAG
            };
            if coded {
                loop {
                    let pos0 = b.tell();
                    let ev = read_event(b, t::TCOEF_INTRA)?;
                    if std::env::var("M4V_POS").is_ok() {
                        eprintln!("   blk{} bits {}..{} run={} last={} level={}", blk, pos0, b.tell(), ev.run, ev.last, ev.level);
                    }
                    i += ev.run;
                    if i > 63 {
                        eprintln!("overrun mb=({mx},{my}) blk={blk} i={i} run={} last={} level={}",
                            ev.run, ev.last, ev.level);
                        if std::env::var("M4V_PARTIAL").is_ok() {
                            let mut out = self.f.y.clone(); out.extend_from_slice(&self.f.u); out.extend_from_slice(&self.f.v);
                            std::fs::write("/tmp/partial.yuv", &out).ok();
                        }
                        return err("mpeg4: coefficient run past the end of the block");
                    }
                    qf[scan[i]] = ev.level;
                    *count += 1;
                    if std::env::var("M4V_COEF").is_ok() {
                        eprintln!("   mb=({},{}) blk{} scan={} natural={} level={} last={}", mx, my, blk, i, scan[i], ev.level, ev.last);
                    }
                    if ev.last { break; }
                    i += 1;
                }
            }
            
            if ac_pred {
                
                if luma {
                    let (bx, by) = (mx * 2 + blk % 2, my * 2 + blk / 2);
                    if from_above && by > 0 && self.has_row[(by - 1) * bw + bx] {
                        let (r, qpc) = (self.row_y[(by - 1) * bw + bx], self.qp_y[(by - 1) * bw + bx]);
                        for u in 1..8 {
                            qf[u] += if qpc == quant { r[u - 1] } else { div_round_half_away(r[u - 1] * qpc as i32, quant as i32) };
                        }
                    } else if !from_above && bx > 0 && self.has_col[by * bw + bx - 1] {
                        let (c, qpa) = (self.col_y[by * bw + bx - 1], self.qp_y[by * bw + bx - 1]);
                        for v in 1..8 {
                            qf[v * 8] += if qpa == quant { c[v - 1] } else { div_round_half_away(c[v - 1] * qpa as i32, quant as i32) };
                        }
                    }
                } else {
                    let g = if blk == 4 { 0 } else { 1 };
                    let k = my * mbw + mx;
                    if from_above && my > 0 && self.has_row_c[g][k - mbw] {
                        let (r, qpc) = (self.row_c[g][k - mbw], self.qp_c_grid[g][k - mbw]);
                        for u in 1..8 {
                            qf[u] += if qpc == quant { r[u - 1] } else { div_round_half_away(r[u - 1] * qpc as i32, quant as i32) };
                        }
                    } else if !from_above && mx > 0 && self.has_col_c[g][k - 1] {
                        let (c, qpa) = (self.col_c[g][k - 1], self.qp_c_grid[g][k - 1]);
                        for v in 1..8 {
                            qf[v * 8] += if qpa == quant { c[v - 1] } else { div_round_half_away(c[v - 1] * qpa as i32, quant as i32) };
                        }
                    }
                }
            }
            if let (Ok(mbx), Ok(mby)) = (std::env::var("M4V_MBX"), std::env::var("M4V_MBY")) {
                if mbx.parse::<usize>().ok() == Some(mx) && mby.parse::<usize>().ok() == Some(my) {
                    eprintln!("ourblk n={blk} dc={} qf={:?}", dc_f / scaler, &qf[..]);
                }
            }
            coeffs[0] = dc_f;
            for k in 1..64 { coeffs[k] = dequant(qf[k], quant, false, scaler); }
            let mut row = [0i32; 7];
            let mut col = [0i32; 7];
            for u in 1..8 { row[u - 1] = qf[u]; }
            for v in 1..8 { col[v - 1] = qf[v * 8]; }
            let mut samples = [0i32; 64];
            block_to_samples(&coeffs, &mut samples);
            {
                let (bx, by) = (mx * 2 + blk % 2, my * 2 + blk / 2);
                if luma {
                    self.row_y[by * bw + bx] = row; self.col_y[by * bw + bx] = col;
                    self.qp_y[by * bw + bx] = quant;
                    self.has_row[by * bw + bx] = true; self.has_col[by * bw + bx] = true;
                } else {
                    let g = if blk == 4 { 0 } else { 1 };
                    let k = my * mbw + mx;
                    self.row_c[g][k] = row; self.col_c[g][k] = col; self.qp_c_grid[g][k] = quant;
                    self.has_row_c[g][k] = true; self.has_col_c[g][k] = true;
                }
            }
            place(&mut self.f, DcState {
                y: &mut self.dc_y, cb: &mut self.dc_cb, cr: &mut self.dc_cr,
                has_y: &mut self.has_y, has_c: &mut self.has_c, gw, gh, mbw, bw,
            }, BlockAt { mx, my, px, py }, blk, luma, dc_f + dc_offset, &samples);
        }
        if std::env::var("M4V_MB").is_ok() {
            eprintln!("mb=({mx},{my}) ty={ty} quant={quant} dquant={have_quant} ac_pred={ac_pred} cbpy={cbpy:04b} cbpc={cbpc:02b} coefs={coef_count:?}");
        }
        *quant_in = quant;
        Ok(())
    }
}

// The picture is allocated from the two dimensions in the layer header, before a
// single block of the body is read, so the one-picture ceiling is asked here
// rather than after the allocation. This decoder had no ceiling at all: a
// 94-byte header declaring 8191x8191 allocated 96 MiB of luma and 96 MiB of
// chroma, and what came back was "MCBPC did not match" - the entropy decoder
// failing on the first macroblock, which is a message about the body.
fn picture_fits(vol: &Vol) -> Result<()> {
    if let Err(m) = crate::media::video::source::picture_guard(vol.width, vol.height) {
        return err(m);
    }
    Ok(())
}

pub fn decode_intra(sample: &[u8], vol: &Vol) -> Result<Frame> {
    picture_fits(vol)?;
    let h = parse_vop(sample, vol)?;
    if h.kind != VopType::I { return err(format!("mpeg4: this step decodes intra VOPs only, got {}", h.kind.name())); }
    if vol.interlaced { return err("mpeg4: interlaced streams select their coefficient scan per VOP, which this decoder does not do"); }
    if !h.coded { return err("mpeg4: VOP is marked not coded, so there is no picture to return"); }
    let (w, ht) = (vol.width, vol.height);
    let mbw = w.div_ceil(16);
    let mbh = ht.div_ceil(16);
    
    let (pw, ph) = plane_dims(w, ht);
    let f = Frame {
        width: w,
        height: ht,
        y: vec![0; pw * ph],
        u: vec![128; pw * ph / 4],
        v: vec![128; pw * ph / 4],
    };

    let (mut b, st) = read_vop_header(sample, vol)?;
    let intra_dc_vlc_thr = st.intra_dc_vlc_thr;
    let mut quant = st.quant;

    let mut iframe = IntraFrame::new(f, mbw, mbh, (pw, ph), (pw / 2, ph / 2));

    for my in 0..mbh {
        for mx in 0..mbw {
            
            let mut code = 0u32;
            let mut mcbpc = None;
            for len in 1..=9u8 {
                code = (code << 1) | b.u(1)?;
                if let Some(&(_, _, ty, cbpc)) = t::MCBPC_I.iter().find(|&&(c, l, _, _)| c as u32 == code && l == len) {
                    mcbpc = Some((ty, cbpc));
                    break;
                }
            }
            let (ty, cbpc) = mcbpc.ok_or_else(|| crate::media::util::MediaError("mpeg4: MCBPC did not match".into()))?;
            if ty > 4 { return err("mpeg4: MCBPC stuffing or non-intra type in an I VOP"); }
            iframe.mb(&mut b, MbHead {
                mx, my, ty, cbpc, quant: &mut quant, thr: intra_dc_vlc_thr as usize, have_quant: ty == 4,
            })?;
        }
    }
    Ok(iframe.into_frame())
}

fn place(f: &mut Frame, dc: DcState<'_>, at: BlockAt, blk: usize, luma: bool, dc_f: i32, samples: &[i32; 64]) {
    let DcState { y: dc_y, cb: dc_cb, cr: dc_cr, has_y, has_c, gw, gh, mbw, bw } = dc;
    let BlockAt { mx, my, px, py } = at;
    if luma {
        let (bx, by) = (mx * 2 + blk % 2, my * 2 + blk / 2);
        dc_y[by * bw + bx] = dc_f;
        has_y[by * bw + bx] = true;
    } else {
        let g = if blk == 4 { dc_cb } else { dc_cr };
        g[my * mbw + mx] = dc_f;
        has_c[my * mbw + mx] = true;
    }
    let dst: &mut Vec<u8> = if luma { &mut f.y } else if blk == 4 { &mut f.u } else { &mut f.v };
    for yy in 0..8 {
        for xx in 0..8 {
            let (gx, gy) = (px + xx, py + yy);
            if gx < gw && gy < gh { dst[gy * gw + gx] = samples[yy * 8 + xx] as u8; }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PMb {
    
    pub skipped: bool,
    pub intra: bool,
    pub dquant: bool,
    pub cbpc: u8,
    pub cbpy: u8,
    
    pub cbp: u8,
    pub ac_pred: bool,
    
    pub mv: (i32, i32),
}

pub struct PPlan {
    pub mbw: usize,
    pub mbh: usize,
    pub mbs: Vec<PMb>,
    
    pub quant_start: u32,
    pub fcode: u32,
    
    pub rounding_type: bool,
    
    pub stuffing: usize,
    
    pub bits_read: usize,
    
    pub mb_bits: Vec<usize>,
}

pub fn parse_p(sample: &[u8], vol: &Vol) -> Result<PPlan> {
    let (mut b, st) = read_vop_header(sample, vol)?;
    if st.kind != VopType::P {
        return err(format!("mpeg4: a P-VOP plan needs a P VOP, got {}", st.kind.name()));
    }
    if vol.interlaced {
        return err("mpeg4: interlaced streams select their coefficient scan per VOP, which this decoder does not do");
    }
    if !st.coded { return err("mpeg4: VOP is marked not coded, so there is no picture to return"); }
    let mbw = vol.width.div_ceil(16);
    let mbh = vol.height.div_ceil(16);
    let mut quant = st.quant;
    let mut mbs = Vec::with_capacity(mbw * mbh);
    
    let mut grid = vec![(0i32, 0i32); mbw * mbh];
    let mut stuffing = 0usize;
    let mut mb_bits = Vec::with_capacity(mbw * mbh);

    for my in 0..mbh {
        for mx in 0..mbw {
            mb_bits.push(b.tell());
            if std::env::var("M4V_PLAN").is_ok() {
                eprintln!("our mbpos ({mx},{my}) bit={}", b.tell());
            }
            
            let mut skipped = false;
            let mut parsed = None;
            loop {
                if b.flag()? { skipped = true; break; }
                let (ty, cbpc) = read_mcbpc_p(&mut b)?;
                if ty == 5 { stuffing += 1; continue; }
                parsed = Some((ty, cbpc));
                break;
            }
            if skipped {
                mbs.push(PMb { skipped: true, intra: false, dquant: false, cbpc: 0, cbpy: 0, cbp: 0, ac_pred: false, mv: (0, 0) });
                grid[my * mbw + mx] = (0, 0);
                continue;
            }
            let (ty, cbpc) = match parsed {
                Some(v) => v,
                None => return err("mpeg4: the macroblock layer ended with no macroblock type"),
            };
            
            let (intra, dquant) = match ty {
                0 => (false, false),
                1 => (false, true),
                3 => (true, false),
                4 => (true, true),
                2 => return err("mpeg4: a four-vector (inter4v) macroblock is not decoded here; this build does 16x16 motion only"),
                _ => return err(format!("mpeg4: MCBPC_P gave macroblock type {ty}, which is not a P-VOP type")),
            };
            if std::env::var("M4V_PLAN").is_ok() {
                eprintln!("mb=({mx},{my}) bit={} ty={ty} cbpc={cbpc:02b} q={quant}", b.tell());
            }
            let ac_pred = if intra { b.flag()? } else { false };
            let (intra_cbpy, inter_cbpy) = read_cbpy(&mut b)?;
            
            let cbpy = if intra { intra_cbpy } else { inter_cbpy };
            if dquant {
                let delta = match b.u(2)? { 0 => -1, 1 => -2, 2 => 1, _ => 2 };
                quant = (quant as i32 + delta).clamp(1, 31) as u32;
            }
            let cbp = (cbpc & 3) | (cbpy << 2);
            let mv = if intra {
                (0, 0)
            } else {
                let p = predict_mv(&grid, mbw, mx, my);
                let dx = decode_mvd(&mut b, st.fcode_forward)?;
                let dy = decode_mvd(&mut b, st.fcode_forward)?;
                
                let bits = 5 + st.fcode_forward;
                (sign_extend(p.0 + dx, bits), sign_extend(p.1 + dy, bits))
            };
            grid[my * mbw + mx] = mv;
            
            let use_dc_vlc = quant < INTRA_DC_THRESHOLD[st.intra_dc_vlc_thr.min(7)];
            for blk in 0..6 {
                let luma = blk < 4;
                let coded = if blk < 4 { (cbpy >> (3 - blk)) & 1 != 0 } else { (cbpc >> (5 - blk)) & 1 != 0 };
                skip_block(&mut b, intra, coded, use_dc_vlc, luma)?;
            }
            if std::env::var("M4V_PLAN").is_ok() {
                eprintln!("our mbdone ({mx},{my}) bit={} ty={ty} cbpy={cbpy:04b} cbp={cbp:06b} use_dc={}",
                    b.tell(), use_dc_vlc as u8);
            }
            mbs.push(PMb { skipped: false, intra, dquant, cbpc, cbpy, cbp, ac_pred, mv });
            if std::env::var("M4V_PMB").is_ok() {
                eprintln!("our pmb mb=({mx},{my}) ty={ty} intra={} cbp={} q={} mv=({},{})", intra as u8, cbp, quant, mv.0, mv.1);
            }
        }
    }
    Ok(PPlan { mbw, mbh, mbs, quant_start: st.quant, fcode: st.fcode_forward, rounding_type: st.rounding_type, stuffing, bits_read: b.tell(), mb_bits })
}

#[inline]
fn hp_pair(a: u8, b: u8, no_rounding: bool) -> u8 {
    let s = a as u32 + b as u32 + if no_rounding { 0 } else { 1 };
    (s >> 1) as u8
}

#[inline]
fn hp_quad(a: u8, b: u8, c: u8, d: u8, no_rounding: bool) -> u8 {
    let s = a as u32 + b as u32 + c as u32 + d as u32 + if no_rounding { 1 } else { 2 };
    (s >> 2) as u8
}

fn mc_block_at(mc: Mc<'_>, ox: isize, oy: isize, fx: bool, fy: bool) {
    let Mc { rp, dp, w, h, no_rounding } = mc;
    let Plane { p: rp, w: rw, h: rh } = rp;
    let Block { p: dp, w: dw, x0: dx0, y0: dy0 } = dp;
    let at = |x: isize, y: isize| -> u8 {
        let cx = x.clamp(0, rw as isize - 1) as usize;
        let cy = y.clamp(0, rh as isize - 1) as usize;
        rp[cy * rw + cx]
    };
    for j in 0..h {
        for i in 0..w {
            let x = ox + i as isize;
            let y = oy + j as isize;
            let v = match (fx, fy) {
                (false, false) => at(x, y),
                (true, false) => hp_pair(at(x, y), at(x + 1, y), no_rounding),
                (false, true) => hp_pair(at(x, y), at(x, y + 1), no_rounding),
                (true, true) => hp_quad(at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1), no_rounding),
            };
            dp[(dy0 + j) * dw + dx0 + i] = v;
        }
    }
}

fn mc_block(mc: Mc<'_>, bx: isize, by: isize, mv: (i32, i32)) {
    
    mc_block_at(mc, bx + (mv.0 >> 1) as isize, by + (mv.1 >> 1) as isize,
                (mv.0 & 1) != 0, (mv.1 & 1) != 0);
}

fn mc_block_chroma(mc: Mc<'_>, bx: isize, by: isize, mv: (i32, i32)) {
    mc_block_at(mc, bx + (mv.0 >> 2) as isize, by + (mv.1 >> 2) as isize,
                (mv.0 & 3) != 0, (mv.1 & 3) != 0);
}

pub fn plane_dims(width: usize, height: usize) -> (usize, usize) {
    (width.div_ceil(16) * 16, height.div_ceil(16) * 16)
}

pub fn mc_macroblock(prev: &Frame, mbx: usize, mby: usize, mv: (i32, i32), no_rounding: bool, dst: &mut Frame) -> Result<()> {
    let (pw, ph) = plane_dims(prev.width, prev.height);
    if prev.y.len() != pw * ph || prev.u.len() != pw * ph / 4 || prev.v.len() != pw * ph / 4 {
        return err("mpeg4: the reference frame's planes are not the macroblock grid");
    }
    if dst.y.len() != pw * ph || dst.u.len() != pw * ph / 4 || dst.v.len() != pw * ph / 4 {
        return err("mpeg4: the destination frame's planes are not the macroblock grid");
    }
    mc_block(
        Mc {
            rp: Plane { p: &prev.y[..], w: pw, h: ph },
            dp: Block { p: &mut dst.y[..], w: pw, x0: mbx * 16, y0: mby * 16 },
            w: 16,
            h: 16,
            no_rounding,
        },
        (mbx * 16) as isize,
        (mby * 16) as isize,
        mv,
    );
    let cw = pw / 2;
    for (rp, dp) in [(&prev.u, &mut dst.u), (&prev.v, &mut dst.v)] {
        mc_block_chroma(
            Mc {
                rp: Plane { p: &rp[..], w: cw, h: ph / 2 },
                dp: Block { p: &mut dp[..], w: cw, x0: mbx * 8, y0: mby * 8 },
                w: 8,
                h: 8,
                no_rounding,
            },
            (mbx * 8) as isize,
            (mby * 8) as isize,
            mv,
        );
    }
    Ok(())
}

pub fn first_uncompensatable(plan: &PPlan) -> Option<(usize, usize, String)> {
    for (i, mb) in plan.mbs.iter().enumerate() {
        let (mx, my) = (i % plan.mbw, i / plan.mbw);
        if mb.intra {
            return Some((mx, my, "an intra macroblock in a P-VOP needs the intra path".to_string()));
        }
        if mb.cbp != 0 {
            return Some((mx, my, format!("cbp {:#08b} carries coefficients", mb.cbp)));
        }
    }
    None
}

pub fn compensate_p(prev: &Frame, plan: &PPlan, no_rounding: bool) -> Result<Frame> {
    if let Some((mx, my, why)) = first_uncompensatable(plan) {
        return err(format!("mpeg4: P-VOP macroblock ({mx},{my}): {why}"));
    }
    let (pw, ph) = plane_dims(prev.width, prev.height);
    let mut dst = Frame {
        width: prev.width,
        height: prev.height,
        y: vec![0u8; pw * ph],
        u: vec![0u8; pw * ph / 4],
        v: vec![0u8; pw * ph / 4],
    };
    for my in 0..plan.mbh {
        for mx in 0..plan.mbw {
            let mb = &plan.mbs[my * plan.mbw + mx];
            mc_macroblock(prev, mx, my, mb.mv, no_rounding, &mut dst)?;
        }
    }
    Ok(dst)
}

fn add_residual(f: &mut Frame, mx: usize, my: usize, blk: usize, idct: &[i32; 64], pw: usize) {
    let (plane, stride, ox, oy) = if blk < 4 {
        (&mut f.y, pw, mx * 16 + (blk % 2) * 8, my * 16 + (blk / 2) * 8)
    } else {
        let cw = pw / 2;
        let p = if blk == 4 { &mut f.u } else { &mut f.v };
        (p, cw, mx * 8, my * 8)
    };
    for j in 0..8 {
        for i in 0..8 {
            let idx = (oy + j) * stride + ox + i;
            if idx < plane.len() {
                plane[idx] = (plane[idx] as i32 + idct[j * 8 + i]).clamp(0, 255) as u8;
            }
        }
    }
}

pub fn decode_p(prev: &Frame, sample: &[u8], vol: &Vol) -> Result<Frame> {
    picture_fits(vol)?;
    let (mut b, st) = read_vop_header(sample, vol)?;
    if st.kind != VopType::P {
        return err(format!("mpeg4: a P-VOP decode needs a P VOP, got {}", st.kind.name()));
    }
    if vol.interlaced {
        return err("mpeg4: interlaced streams select their coefficient scan per VOP, which this decoder does not do");
    }
    if !st.coded { return err("mpeg4: VOP is marked not coded, so there is no picture to return"); }
    let mbw = vol.width.div_ceil(16);
    let mbh = vol.height.div_ceil(16);
    let (pw, ph) = plane_dims(vol.width, vol.height);
    let f = Frame {
        width: vol.width,
        height: vol.height,
        y: vec![0u8; pw * ph],
        u: vec![0u8; pw * ph / 4],
        v: vec![0u8; pw * ph / 4],
    };
    let mut quant = st.quant;
    let mut grid = vec![(0i32, 0i32); mbw * mbh];
    let mut mb_bits = Vec::with_capacity(mbw * mbh);
    let mut coded_mbs = 0usize;
    let mut intra_mbs = 0usize;
    
    let mut iframe = IntraFrame::new(f, mbw, mbh, (pw, ph), (pw / 2, ph / 2));

    for my in 0..mbh {
        for mx in 0..mbw {
            mb_bits.push(b.tell());
            let mut skipped = false;
            let mut parsed = None;
            loop {
                if b.flag()? { skipped = true; break; }
                let (ty, cbpc) = read_mcbpc_p(&mut b)?;
                if ty == 5 { continue; }
                parsed = Some((ty, cbpc));
                break;
            }
            if skipped {
                grid[my * mbw + mx] = (0, 0);
                iframe.mark_inter(mx, my);
                mc_macroblock(prev, mx, my, (0, 0), st.rounding_type, iframe.frame_mut())?;
                continue;
            }
            let (ty, cbpc) = match parsed {
                Some(v) => v,
                None => return err("mpeg4: the macroblock layer ended with no macroblock type"),
            };
            let (intra, dquant) = match ty {
                0 => (false, false),
                1 => (false, true),
                3 => (true, false),
                4 => (true, true),
                2 => return err("mpeg4: a four-vector (inter4v) macroblock is not decoded here; this build does 16x16 motion only"),
                _ => return err(format!("mpeg4: MCBPC_P gave macroblock type {ty}, which is not a P-VOP type")),
            };
            if intra {
                
                iframe.mb(&mut b, MbHead {
                    mx, my, ty, cbpc, quant: &mut quant, thr: st.intra_dc_vlc_thr as usize, have_quant: dquant,
                })?;
                
                grid[my * mbw + mx] = (0, 0);
                intra_mbs += 1;
                continue;
            }
            let (_intra_cbpy, cbpy) = read_cbpy(&mut b)?;
            if dquant {
                let delta = match b.u(2)? { 0 => -1, 1 => -2, 2 => 1, _ => 2 };
                quant = (quant as i32 + delta).clamp(1, 31) as u32;
            }
            let p = predict_mv(&grid, mbw, mx, my);
            let dx = decode_mvd(&mut b, st.fcode_forward)?;
            let dy = decode_mvd(&mut b, st.fcode_forward)?;
            let bits = 5 + st.fcode_forward;
            let mv = (sign_extend(p.0 + dx, bits), sign_extend(p.1 + dy, bits));
            grid[my * mbw + mx] = mv;
            iframe.mark_inter(mx, my);
            mc_macroblock(prev, mx, my, mv, st.rounding_type, iframe.frame_mut())?;
            let mut any = false;
            for blk in 0..6 {
                let luma = blk < 4;
                let coded = if luma { (cbpy >> (3 - blk)) & 1 != 0 } else { (cbpc >> (5 - blk)) & 1 != 0 };
                if !coded { continue; }
                any = true;
                let mut qf = [0i32; 64];
                let mut i = 0usize;
                loop {
                    let ev = read_event(&mut b, t::TCOEF_INTER)?;
                    i += ev.run;
                    if i > 63 {
                        return err(format!("mpeg4: coefficient run past the end of block {blk} at ({mx},{my})"));
                    }
                    qf[ZIGZAG[i]] = ev.level;
                    if ev.last { break; }
                    i += 1;
                }
                
                let mut coefs = [0i32; 64];
                for k in 0..64 { coefs[k] = dequant(qf[k], quant, false, 0); }
                let mut idct = [0i32; 64];
                crate::media::video::mpeg4::idct_reference(&coefs, &mut idct);
                add_residual(iframe.frame_mut(), mx, my, blk, &idct, pw);
            }
            if any { coded_mbs += 1; }
        }
    }
    if std::env::var("M4V_PDEC").is_ok() {
        eprintln!("our decode_p: {} macroblocks with a residual, {} intra, bits_read={}", coded_mbs, intra_mbs, b.tell());
    }
    Ok(iframe.into_frame())
}

fn skip_block(b: &mut Bits, intra: bool, coded: bool, use_dc_vlc: bool, luma: bool) -> Result<()> {
    if intra {
        if use_dc_vlc {
            let table = if luma { t::DC_SIZE_LUMINANCE } else { t::DC_SIZE_CHROMINANCE };
            let _ = read_dc_diff(b, table)?;
        } else {
            
            let ev = read_event(b, t::TCOEF_INTRA)?;
            if ev.run != 0 { return err("mpeg4: the first coefficient of an intra block was not the DC"); }
            if ev.last { return Ok(()); }
        }
    }
    if !coded { return Ok(()); }
    let table = if intra { t::TCOEF_INTRA } else { t::TCOEF_INTER };
    loop {
        let ev = read_event(b, table)?;
        if ev.last { return Ok(()); }
    }
}

fn read_mcbpc_p(b: &mut Bits) -> Result<(u8, u8)> {
    let mut code = 0u16;
    for len in 1..=9u8 {
        code = (code << 1) | b.u(1)? as u16;
        if let Some(&(_, _l, ty, cbpc)) = t::MCBPC_P.iter().find(|&&(c, l, _, _)| c == code && l == len) {
            return Ok((ty, cbpc));
        }
    }
    err("mpeg4: MCBPC_P did not match")
}

fn read_cbpy(b: &mut Bits) -> Result<(u8, u8)> {
    let mut code = 0u8;
    for len in 1..=6u8 {
        code = (code << 1) | b.u(1)? as u8;
        if let Some(&(_c, _l, intra, inter)) = t::CBPY_4.iter().find(|&&(c, l, _, _)| c == code && l == len) {
            return Ok((intra, inter));
        }
    }
    err("mpeg4: CBPY did not match")
}

fn decode_mvd(b: &mut Bits, f_code: u32) -> Result<i32> {
    let mut code = 0u16;
    let mut got = None;
    for len in 1..=13u8 {
        code = (code << 1) | b.u(1)? as u16;
        if let Some(&(_, _l, v)) = t::MVD.iter().find(|&&(c, l, _)| c == code && l == len) {
            got = Some(v);
            break;
        }
    }
    let v = match got {
        Some(v) => v,
        None => return err("mpeg4: MVD did not match"),
    };
    if v == 0 { return Ok(0); }
    
    let shift = f_code - 1;
    let mut mag = v.unsigned_abs();
    if shift > 0 {
        mag = ((mag - 1) << shift) | b.u(shift)?;
        mag += 1;
    }
    Ok(if v < 0 { -(mag as i32) } else { mag as i32 })
}

fn mid_pred(a: i32, b: i32, c: i32) -> i32 {
    let mut v = [a, b, c];
    v.sort_unstable();
    v[1]
}

fn predict_mv(grid: &[(i32, i32)], mbw: usize, mx: usize, my: usize) -> (i32, i32) {
    if my == 0 {
        return if mx == 0 { (0, 0) } else { grid[mx - 1] };
    }
    let a = if mx > 0 { grid[my * mbw + mx - 1] } else { (0, 0) };
    let b = grid[(my - 1) * mbw + mx];
    let c = if mx + 1 < mbw { grid[(my - 1) * mbw + mx + 1] } else { (0, 0) };
    (mid_pred(a.0, b.0, c.0), mid_pred(a.1, b.1, c.1))
}

fn sign_extend(x: i32, bits: u32) -> i32 {
    let m = 1i32 << (bits - 1);
    let x = x & ((1i32 << bits) - 1);
    if x >= m { x - (1i32 << bits) } else { x }
}
