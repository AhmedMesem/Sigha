use super::cavlc::{self, BlockKind};
use super::frame::Frame;
use super::intra::{self, Neighbours};
use super::mb::{Macroblock, MbKind};
use super::nal::Rbsp;
use super::pps::Pps;
use super::sps::Sps;
use super::transform;
use crate::media::util::Result;

pub fn dc_transform_luma(dc: &mut [i32; 16]) {
    
    for y in 0..4 {
        let d = [dc[y * 4], dc[y * 4 + 1], dc[y * 4 + 2], dc[y * 4 + 3]];
        let e = [d[0] + d[2], d[0] - d[2], d[1] - d[3], d[1] + d[3]];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for x in 0..4 {
            dc[y * 4 + x] = f[x];
        }
    }
    for x in 0..4 {
        let d = [dc[x], dc[4 + x], dc[8 + x], dc[12 + x]];
        let e = [d[0] + d[2], d[0] - d[2], d[1] - d[3], d[1] + d[3]];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for y in 0..4 {
            dc[y * 4 + x] = (f[y] + 32) >> 6;
        }
    }
}

pub fn dc_transform_chroma(dc: &mut [i32; 4]) {
    let f = [
        dc[0] + dc[2],
        dc[1] + dc[3],
        dc[0] - dc[2],
        dc[1] - dc[3],
    ];
    let g = [f[0] + f[1], f[2] + f[3], f[0] - f[1], f[2] - f[3]];
    for i in 0..4 {
        dc[i] = (g[i] + 32) >> 6;
    }
}

#[derive(Clone, Copy)]
pub struct SliceStart {
    pub first_mb: usize,
    pub width_mbs: usize,
}

impl SliceStart {
    fn addr(self, mb_x: usize, mb_y: usize) -> usize {
        mb_y * self.width_mbs + mb_x
    }
    
    pub fn top(self, mb_x: usize, mb_y: usize) -> bool {
        let a = self.addr(mb_x, mb_y);
        a >= self.width_mbs && a - self.width_mbs >= self.first_mb
    }
    
    pub fn left(self, mb_x: usize, mb_y: usize) -> bool {
        let a = self.addr(mb_x, mb_y);
        !a.is_multiple_of(self.width_mbs) && a > self.first_mb
    }
}

pub fn neighbours_4x4(mb_x: usize, mb_y: usize, x: usize, y: usize, slice: SliceStart) -> Neighbours {
    
    let top = y > 0 || slice.top(mb_x, mb_y);
    let left = x > 0 || slice.left(mb_x, mb_y);
    
    Neighbours { top, left, top_left: top && left }
}

pub struct Counts {
    luma: Vec<u8>,
    w4: usize,
    cb: Vec<u8>,
    cr: Vec<u8>,
    wc: usize,
}

impl Counts {
    pub fn new(width_mbs: usize, height_mbs: usize) -> Counts {
        Counts {
            luma: vec![0; width_mbs * 4 * height_mbs * 4],
            w4: width_mbs * 4,
            cb: vec![0; width_mbs * 2 * height_mbs * 2],
            cr: vec![0; width_mbs * 2 * height_mbs * 2],
            wc: width_mbs * 2,
        }
    }

    pub(crate) fn get(&self, plane: usize, x: usize, y: usize) -> Option<u32> {
        match plane {
            0 => self.luma.get(y * self.w4 + x).map(|&v| v as u32),
            1 => self.cb.get(y * self.wc + x).map(|&v| v as u32),
            _ => self.cr.get(y * self.wc + x).map(|&v| v as u32),
        }
    }

    pub(crate) fn set(&mut self, plane: usize, x: usize, y: usize, value: u8) {
        let (grid, w) = match plane {
            0 => (&mut self.luma, self.w4),
            1 => (&mut self.cb, self.wc),
            _ => (&mut self.cr, self.wc),
        };
        if let Some(slot) = grid.get_mut(y * w + x) {
            *slot = value;
        }
    }
}

pub struct Modes {
    grid: Vec<u8>,
    w4: usize,
    h4: usize,
}

impl Modes {
    pub fn new(width_mbs: usize, height_mbs: usize) -> Modes {
        Modes {
            grid: vec![2; width_mbs * 4 * height_mbs * 4],
            w4: width_mbs * 4,
            h4: height_mbs * 4,
        }
    }

    fn get(&self, x: usize, y: usize) -> Option<u32> {
        if x < self.w4 && y < self.h4 {
            self.grid.get(y * self.w4 + x).map(|&v| v as u32)
        } else {
            None
        }
    }

    fn set(&mut self, x: usize, y: usize, mode: u8) {
        if x < self.w4 && y < self.h4 {
            self.grid[y * self.w4 + x] = mode;
        }
    }
}

fn n_c(left: Option<u32>, top: Option<u32>) -> i32 {
    match (left, top) {
        (Some(a), Some(b)) => ((a + b + 1) >> 1) as i32,
        (Some(a), None) => a as i32,
        (None, Some(b)) => b as i32,
        (None, None) => 0,
    }
}

#[derive(Debug, Clone)]
pub struct Residuals {
    luma_dc: [i32; 16],
    luma_ac: [[i32; 16]; 16],
    chroma_dc: [[i32; 4]; 2],
    chroma_ac: [[[i32; 16]; 4]; 2],
}

fn pad16(scan: &[i32]) -> [i32; 16] {
    let mut out = [0i32; 16];
    for (i, v) in scan.iter().take(16).enumerate() {
        out[i] = *v;
    }
    out
}

impl Residuals {
    pub(crate) fn zero() -> Residuals {
        Residuals {
            luma_dc: [0; 16],
            luma_ac: [[0; 16]; 16],
            chroma_dc: [[0; 4]; 2],
            chroma_ac: [[[0; 16]; 4]; 2],
        }
    }

    /// The luma DC block of an Intra_16x16 macroblock, in scan order.
    pub(crate) fn set_luma_dc_scan(&mut self, scan: &[i32]) {
        self.luma_dc = transform::inverse_scan_4x4(&pad16(scan));
    }

    /// One luma AC block of an Intra_16x16 macroblock, in scan order. The block
    /// holds fifteen coefficients and the DC position stays empty, because an
    /// Intra_16x16 macroblock keeps its DC in the block above.
    pub(crate) fn set_luma_ac_scan(&mut self, blk: usize, scan: &[i32]) {
        let mut levels = [0i32; 16];
        for (i, v) in scan.iter().take(15).enumerate() {
            levels[i] = *v;
        }
        self.luma_ac[blk] = transform::inverse_scan_4x4_ac(&levels);
    }

    /// A whole luma 4x4 block of an Intra_4x4 macroblock, in scan order.
    pub(crate) fn set_luma_4x4_scan(&mut self, blk: usize, scan: &[i32]) {
        self.luma_ac[blk] = transform::inverse_scan_4x4(&pad16(scan));
    }

    /// One chroma DC block, in raster order: four coefficients, no scan.
    pub(crate) fn set_chroma_dc(&mut self, plane: usize, scan: &[i32]) {
        for (i, v) in self.chroma_dc[plane].iter_mut().enumerate() {
            *v = scan.get(i).copied().unwrap_or(0);
        }
    }

    /// A luma 4x4 block in raster order, as the inter reconstruction adds it
    /// to the prediction.
    pub(crate) fn luma_4x4(&self, blk: usize) -> [i32; 16] {
        self.luma_ac[blk]
    }

    /// A chroma DC block in raster order: four coefficients, no scan.
    pub(crate) fn chroma_dc(&self, plane: usize) -> [i32; 4] {
        self.chroma_dc[plane]
    }

    /// A chroma AC block in raster order, with the DC position left empty.
    pub(crate) fn chroma_ac(&self, plane: usize, blk: usize) -> [i32; 16] {
        self.chroma_ac[plane][blk]
    }

    /// One chroma AC block, in scan order, with the DC position left empty.
    pub(crate) fn set_chroma_ac_scan(&mut self, plane: usize, blk: usize, scan: &[i32]) {
        let mut levels = [0i32; 16];
        for (i, v) in scan.iter().take(15).enumerate() {
            levels[i] = *v;
        }
        self.chroma_ac[plane][blk] = transform::inverse_scan_4x4_ac(&levels);
    }
}





#[allow(clippy::too_many_arguments)]
pub fn parse_residuals_cavlc(
    rbsp: &mut Rbsp,
    mb: &Macroblock,
    mb_x: usize,
    mb_y: usize,
    counts: &mut Counts,
    slice: SliceStart,
) -> Result<Residuals> {
    let mut out = Residuals::zero();

    match &mb.kind {
        MbKind::Intra16x16 { luma_cbp, .. } => {
            let luma_cbp = *luma_cbp;
            let (ax, ay) = (mb_x * 4, mb_y * 4);
            let left_n = if slice.left(mb_x, mb_y) { counts.get(0, ax - 1, ay) } else { None };
            let top_n = if slice.top(mb_x, mb_y) { counts.get(0, ax, ay - 1) } else { None };
            let dc_n_c = n_c(left_n, top_n);
            let dc_raw = cavlc::residual_block(rbsp, BlockKind::LumaDc420, dc_n_c)?.coeffs;
            out.luma_dc = transform::inverse_scan_4x4(&dc_raw);

            if luma_cbp != 0 {
                for (blk, slot) in out.luma_ac.iter_mut().enumerate() {
                    let (bx, by) = luma4x4_position(blk);
                    let (ax, ay) = (mb_x * 4 + bx, mb_y * 4 + by);
                    let left_n = if bx > 0 || slice.left(mb_x, mb_y) { counts.get(0, ax - 1, ay) } else { None };
                    let top_n = if by > 0 || slice.top(mb_x, mb_y) { counts.get(0, ax, ay - 1) } else { None };
                    let n_c = n_c(left_n, top_n);
                    let ac = cavlc::residual_block(rbsp, BlockKind::LumaAc, n_c)?;
                    counts.set(0, ax, ay, super::byte(ac.total_coeff, "total_coeff")?);
                    *slot = transform::inverse_scan_4x4_ac(&ac.coeffs);
                }
            }
        }
        MbKind::Intra4x4 => {
            for (blk, slot) in out.luma_ac.iter_mut().enumerate() {
                let (bx, by) = luma4x4_position(blk);
                let (ax, ay) = (mb_x * 4 + bx, mb_y * 4 + by);
                let left_n = if bx > 0 || slice.left(mb_x, mb_y) { counts.get(0, ax - 1, ay) } else { None };
                let top_n = if by > 0 || slice.top(mb_x, mb_y) { counts.get(0, ax, ay - 1) } else { None };
                if (mb.cbp_luma >> (blk / 4)) & 1 != 0 {
                    let n_c = n_c(left_n, top_n);
                    let decoded = cavlc::residual_block(rbsp, BlockKind::Luma4x4, n_c)?;
                    counts.set(0, ax, ay, super::byte(decoded.total_coeff, "total_coeff")?);
                    *slot = transform::inverse_scan_4x4(&decoded.coeffs);
                }
            }
        }
        MbKind::Inter { .. } => {
            return Err(crate::media::util::MediaError(
                "h264: an inter macroblock reached the intra residual parse (driver bug)"
                    .to_string(),
            ));
        }
    }

    if mb.cbp_chroma > 0 {
        for plane in 1..3usize {
            let block = cavlc::residual_block(rbsp, BlockKind::ChromaDc420, -1)?;
            out.chroma_dc[plane - 1].copy_from_slice(&block.coeffs[..4]);
        }
    }

    if mb.cbp_chroma == 2 {
        for plane in 1..3usize {
            for by in 0..2 {
                for bx in 0..2 {
                    let (ax, ay) = (mb_x * 2 + bx, mb_y * 2 + by);
                    let left_n = if bx > 0 || slice.left(mb_x, mb_y) {
                        counts.get(plane, ax - 1, ay)
                    } else {
                        None
                    };
                    let top_n = if by > 0 || slice.top(mb_x, mb_y) {
                        counts.get(plane, ax, ay - 1)
                    } else {
                        None
                    };
                    let n_c = n_c(left_n, top_n);
                    let ac = cavlc::residual_block(rbsp, BlockKind::Chroma4x4, n_c)?;
                    counts.set(plane, ax, ay, super::byte(ac.total_coeff, "total_coeff")?);
                    out.chroma_ac[plane - 1][by * 2 + bx] = transform::inverse_scan_4x4_ac(&ac.coeffs);
                }
            }
        }
    }

    Ok(out)
}





#[allow(clippy::too_many_arguments)]
pub fn reconstruct_intra(
    mb: &Macroblock,
    residuals: &Residuals,
    frame: &mut Frame,
    mb_x: usize,
    mb_y: usize,
    qp: i32,
    _sps: &Sps,
    pps: &Pps,
    modes: &mut Modes,
    slice: SliceStart,
) -> Result<()> {
    let (px, py) = (mb_x * 16, mb_y * 16);
    // An intra macroblock is dequantised with the Intra lists, and the two
    // chroma planes have one each (7.4.1.2.1.1). A picture that states no list
    // resolves to the flat default in `Pps::inherit_from`, which is the same
    // matrix this path used before the lists were carried at all.
    let scaling_y = pps.scaling4[0];
    let scaling_c = [pps.scaling4[2], pps.scaling4[3]];

    match &mb.kind {
        MbKind::Intra16x16 { pred_mode, luma_cbp, .. } => {
            let (pred_mode, luma_cbp) = (*pred_mode, *luma_cbp);

            for blk in 0..16 {
                let (bx, by) = luma4x4_position(blk);
                modes.set(mb_x * 4 + bx, mb_y * 4 + by, 2);
            }

            let have = Neighbours {
                top: py > 0 && slice.top(mb_x, mb_y),
                left: px > 0 && slice.left(mb_x, mb_y),
                top_left: py > 0 && px > 0 && slice.top(mb_x, mb_y) && slice.left(mb_x, mb_y),
            };
            let (top, left, top_left) = frame.samples_block(0, px, py, 16, have);
            let mut pred = vec![0i32; 256];
            intra::predict_block(pred_mode, 16, &top, &left, top_left, have, &mut pred);

            let mut dc_levels = residuals.luma_dc;
            transform::hadamard_luma_dc(&mut dc_levels);
            transform::scale_dc(&mut dc_levels, qp, scaling_y[0], 6);

            for (blk, ac) in residuals.luma_ac.iter().enumerate() {
                let (bx, by) = luma4x4_position(blk);
                {
                    let mut block = [0i32; 16];
                    if luma_cbp != 0 {
                        block = *ac;
                    }
                    block[0] = dc_levels[by * 4 + bx];
                    transform::dequantise_ac(&mut block, qp, &scaling_y);
                    transform::inverse_transform(&mut block);
                    for y in 0..4 {
                        for x in 0..4 {
                            let i = y * 4 + x;
                            let v = pred[(by * 4 + y) * 16 + bx * 4 + x] + block[i];
                            frame.set_sample(0, px + bx * 4 + x, py + by * 4 + y, v.clamp(0, 255) as u8);
                        }
                    }
                }
            }
        }
        MbKind::Inter { .. } => {
            return Err(crate::media::util::MediaError(
                "h264: an inter macroblock reached the intra reconstruction path (driver bug)"
                    .to_string(),
            ));
        }
        MbKind::Intra4x4 => {
            for blk in 0..16 {
                let (bx, by) = luma4x4_position(blk);
                {
                    let (x, y) = (px + bx * 4, py + by * 4);
                    let have = neighbours_4x4(mb_x, mb_y, bx * 4, by * 4, slice);

                    let (gx, gy) = (mb_x * 4 + bx, mb_y * 4 + by);
                    let left_mode = if have.left { modes.get(gx - 1, gy) } else { None };
                    let top_mode = if have.top { modes.get(gx, gy - 1) } else { None };
                    let predicted = predicted_mode(left_mode, top_mode);
                    let raw = mb.intra4x4_modes[blk];
                    let mode = if raw == 255 {
                        predicted
                    } else if raw < predicted {
                        raw
                    } else {
                        raw + 1
                    };
                    modes.set(gx, gy, super::byte(mode, "intra4x4 mode")?);

                    let top_right = have.top && !matches!(blk, 3 | 7 | 11 | 13 | 15);
                    let samples = frame.samples_4x4(x, y, have, top_right);
                    let mut pred = [0i32; 16];
                    intra::predict_4x4(mode, &samples, &mut pred);

                    let mut block = if (mb.cbp_luma >> (blk / 4)) & 1 != 0 {
                        residuals.luma_ac[blk]
                    } else {
                        [0i32; 16]
                    };

                    transform::dequantise(&mut block, qp, &scaling_y);
                    transform::inverse_transform(&mut block);
                    for yy in 0..4 {
                        for xx in 0..4 {
                            let v = pred[yy * 4 + xx] + block[yy * 4 + xx];
                            frame.set_sample(0, x + xx, y + yy, v.clamp(0, 255) as u8);
                        }
                    }
                }
            }
        }
    }

    let cx = mb_x * 8;
    let cy = mb_y * 8;
    let have_c = Neighbours {
        top: cy > 0 && slice.top(mb_x, mb_y),
        left: cx > 0 && slice.left(mb_x, mb_y),
        top_left: cy > 0 && cx > 0 && slice.top(mb_x, mb_y) && slice.left(mb_x, mb_y),
    };
    let qp_c = [
        0,
        transform::chroma_qp(qp, pps.chroma_qp_index_offset),
        transform::chroma_qp(qp, pps.second_chroma_qp_index_offset),
    ];

    let mut dc = [[0i32; 4]; 3];
    if mb.cbp_chroma > 0 {
        for plane in 1..3usize {
            dc[plane] = residuals.chroma_dc[plane - 1];
            transform::hadamard_chroma_dc(&mut dc[plane]);
            transform::scale_dc(&mut dc[plane], qp_c[plane], scaling_c[plane - 1][0], 5);
        }
    }

    for plane in 1..3usize {
        let (top, left, top_left) = frame.samples_block(plane, cx, cy, 8, have_c);
        let mut pred = vec![0i32; 64];

        let chroma_mode = match mb.chroma_pred_mode {
            0 => 2,
            1 => 1,
            2 => 0,
            _ => 3,
        };
        if chroma_mode == 2 {
            intra::predict_chroma_dc(&top, &left, have_c, &mut pred, 8);
        } else {
            intra::predict_block(chroma_mode, 8, &top, &left, top_left, have_c, &mut pred);
        }
        for by in 0..2 {
            for bx in 0..2 {
                let mut block = residuals.chroma_ac[plane - 1][by * 2 + bx];
                block[0] = dc[plane][by * 2 + bx];
                transform::dequantise_ac(&mut block, qp_c[plane], &scaling_c[plane - 1]);
                transform::inverse_transform(&mut block);
                for y in 0..4 {
                    for x in 0..4 {
                        let v = pred[(by * 4 + y) * 8 + bx * 4 + x] + block[y * 4 + x];
                        frame.set_sample(plane, cx + bx * 4 + x, cy + by * 4 + y, v.clamp(0, 255) as u8);
                    }
                }
            }
        }
    }
    Ok(())
}










fn luma4x4_position(blk: usize) -> (usize, usize) {
    let (i8x8, i4x4) = (blk / 4, blk % 4);
    ((i8x8 % 2) * 2 + (i4x4 % 2), (i8x8 / 2) * 2 + (i4x4 / 2))
}

fn predicted_mode(left: Option<u32>, top: Option<u32>) -> u32 {
    match (left, top) {
        (Some(a), Some(b)) => a.min(b),
        
        _ => 2,
    }
}

pub fn mb_qp(previous: i32, delta: i32, pic_init_qp: i32) -> i32 {
    let base = if previous < 0 { pic_init_qp } else { previous };
    // The macroblock's own delta is a signed Exp-Golomb value, and this sum is
    // made before `rem_euclid` can fold it: in i32 a delta near i32::MAX
    // overflows the addition, which is a panic in a build with overflow checks
    // and a wrapped QP in a release one. The sum is made in i64, where no pair of
    // i32 addends can leave the type, and the fold is the QP the spec defines.
    let folded = (i64::from(base) + i64::from(delta) + 52).rem_euclid(52);
    // `rem_euclid(52)` answers 0..=51 for every i64, which is the whole reason
    // the conversion cannot fail.
    i32::try_from(folded).expect("a remainder below 52 fits i32")
}
