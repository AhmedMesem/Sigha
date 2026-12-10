use super::frame::Frame;
use super::motion::Mv;
use crate::media::util::{err, Result};

const ALPHA: [u8; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 
    4, 4, 5, 6, 7, 8, 9, 10, 12, 13, 
    15, 17, 20, 22, 25, 28, 32, 36, 40, 45, 
    50, 56, 63, 71, 80, 90, 101, 113, 127, 144, 
    162, 182, 203, 226, 255, 255, 
];

const BETA: [u8; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 
    2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 
    6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 
    11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 
    16, 16, 17, 17, 18, 18, 
];

const TC0: [[u8; 3]; 52] = [
    [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], 
    [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], 
    [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], 
    [0, 0, 0], [0, 0, 0], 
    [0, 0, 1], [0, 0, 1], [0, 0, 1], [0, 0, 1], 
    [0, 1, 1], [0, 1, 1], 
    [1, 1, 1], [1, 1, 1], [1, 1, 1], [1, 1, 1], 
    [1, 1, 2], [1, 1, 2], [1, 1, 2], [1, 1, 2], 
    [1, 2, 3], [1, 2, 3], 
    [2, 2, 3], [2, 2, 4], [2, 3, 4], [2, 3, 4], 
    [3, 3, 5], [3, 4, 6], [3, 4, 6], 
    [4, 5, 7], [4, 5, 8], [4, 6, 9], 
    [5, 7, 10], [6, 8, 11], 
    [6, 8, 13], [7, 10, 14], [8, 11, 16], 
    [9, 12, 18], [10, 13, 20], [11, 15, 23], [13, 17, 25], 
];

#[derive(Debug, Clone, Copy)]
pub struct LoopFilterParams {
    pub alpha_c0_offset_div2: i32,
    pub beta_offset_div2: i32,
    pub chroma_qp_offset: [i32; 2],
    /// Stop after the vertical edges. A decoder that filters a picture fully
    /// and one that stops here differ by exactly the horizontal pass, so this
    /// is how a harness reads the state the horizontal pass was given.
    pub vertical_only: bool,
}

#[inline]
fn clip3(lo: i32, hi: i32, v: i32) -> i32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MbFilter {
    
    pub intra: bool,
    
    pub coeff: u16,
    
    pub ref_idx: [i8; 16],
    
    pub mv: [Mv; 16],
}

impl MbFilter {
    
    pub fn all_intra() -> MbFilter {
        MbFilter {
            intra: true,
            coeff: 0,
            ref_idx: [-1; 16],
            mv: [Mv::new(0, 0); 16],
        }
    }

    fn coded(&self, blk: usize) -> bool {
        (self.coeff >> (blk & 15)) & 1 != 0
    }
}

fn boundary_strength(
    p: &MbFilter,
    q: &MbFilter,
    macroblock_edge: bool,
    p_blk: usize,
    q_blk: usize,
) -> u8 {
    if p.intra || q.intra {
        return if macroblock_edge { 4 } else { 3 };
    }
    if p.coded(p_blk) || q.coded(q_blk) {
        return 2;
    }
    let (a, b) = (p.mv[p_blk & 15], q.mv[q_blk & 15]);
    if p.ref_idx[p_blk & 15] != q.ref_idx[q_blk & 15]
        || (a.x - b.x).abs() >= 4
        || (a.y - b.y).abs() >= 4
    {
        return 1;
    }
    0
}

fn filter_edge(
    s: &mut [i32; 8],
    bs: u8,
    qp_avg: i32,
    alpha_offset: i32,
    beta_offset: i32,
    chroma: bool,
) {
    if bs == 0 {
        return;
    }
    let index_a = clip3(0, 51, qp_avg + alpha_offset) as usize;
    let index_b = clip3(0, 51, qp_avg + beta_offset) as usize;
    let alpha = ALPHA[index_a] as i32;
    let beta = BETA[index_b] as i32;

    let (p3, p2, p1, p0) = (s[0], s[1], s[2], s[3]);
    let (q0, q1, q2, q3) = (s[4], s[5], s[6], s[7]);

    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }

    let a_p = (p2 - p0).abs();
    let a_q = (q2 - q0).abs();

    if bs < 4 {
        
        let tc0 = TC0[index_a][(bs - 1) as usize] as i32;
        let tc = if chroma {
            tc0 + 1
        } else {
            tc0 + i32::from(a_p < beta) + i32::from(a_q < beta)
        };
        let delta = clip3(-tc, tc, (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3);
        s[3] = (p0 + delta).clamp(0, 255);
        s[4] = (q0 - delta).clamp(0, 255);
        
        if !chroma && a_p < beta {
            s[2] = p1 + clip3(-tc0, tc0, (p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1);
        }
        if !chroma && a_q < beta {
            
            s[5] = q1 + clip3(-tc0, tc0, (q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1);
        }
        return;
    }

    let flat = (p0 - q0).abs() < ((alpha >> 2) + 2);
    if chroma {
        
        s[3] = (2 * p1 + p0 + q1 + 2) >> 2;
        s[4] = (2 * q1 + q0 + p1 + 2) >> 2;
        return;
    }
    if a_p < beta && flat {
        s[3] = (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3;
        s[2] = (p2 + p1 + p0 + q0 + 2) >> 2;
        s[1] = (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3;
    } else {
        s[3] = (2 * p1 + p0 + q1 + 2) >> 2;
    }
    if a_q < beta && flat {
        s[4] = (p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3;
        s[5] = (p0 + q0 + q1 + q2 + 2) >> 2;
        s[6] = (2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3;
    } else {
        s[4] = (2 * q1 + q0 + p1 + 2) >> 2;
    }
}

struct Plane<'a> {
    data: &'a mut [u8],
    stride: usize,
    width: usize,
    height: usize,
}

impl Plane<'_> {
    
    #[allow(clippy::too_many_arguments)]
    fn vertical(
        &mut self,
        x0: usize,
        y0: usize,
        lines: usize,
        bs: u8,
        qp_avg: i32,
        alpha_offset: i32,
        beta_offset: i32,
        chroma: bool,
    ) {
        if x0 < 4 || x0 + 4 > self.width {
            return;
        }
        for i in 0..lines {
            let y = y0 + i;
            if y >= self.height {
                return;
            }
            let mut s = [0i32; 8];
            let row = y * self.stride + x0 - 4;
            for (k, slot) in s.iter_mut().enumerate() {
                *slot = self.data[row + k] as i32;
            }
            filter_edge(&mut s, bs, qp_avg, alpha_offset, beta_offset, chroma);
            for (k, v) in s.iter().enumerate() {
                self.data[row + k] = (*v).clamp(0, 255) as u8;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn horizontal(
        &mut self,
        x0: usize,
        y0: usize,
        samples: usize,
        bs: u8,
        qp_avg: i32,
        alpha_offset: i32,
        beta_offset: i32,
        chroma: bool,
    ) {
        if y0 < 4 || y0 + 4 > self.height {
            return;
        }
        for i in 0..samples {
            let x = x0 + i;
            if x >= self.width {
                return;
            }
            let mut s = [0i32; 8];
            for (k, slot) in s.iter_mut().enumerate() {
                *slot = self.data[(y0 - 4 + k) * self.stride + x] as i32;
            }
            filter_edge(&mut s, bs, qp_avg, alpha_offset, beta_offset, chroma);
            for (k, v) in s.iter().enumerate() {
                self.data[(y0 - 4 + k) * self.stride + x] = (*v).clamp(0, 255) as u8;
            }
        }
    }
}

fn luma_blocks(
    seg: usize,
    e: usize,
    edges: usize,
    chroma: bool,
    vertical: bool,
    part: usize,
) -> (usize, usize) {
    let lp = if e == 0 { edges - 1 } else { e - 1 };
    let along = if chroma { seg * 2 + part } else { seg };
    let idx = |along: usize, across: usize| -> usize {
        if vertical {
            along * 4 + across
        } else {
            across * 4 + along
        }
    };
    if chroma {
        (idx(along, lp * 2 + 1), idx(along, e * 2))
    } else {
        (idx(along, lp), idx(along, e))
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_plane(
    plane: &mut Plane<'_>,
    qp: &[i32],
    mbs: &[MbFilter],
    width_mbs: usize,
    height_mbs: usize,
    alpha_offset: i32,
    beta_offset: i32,
    plane_index: usize,
    horizontal: bool,
) {
    let chroma = plane_index != 0;
    let size = if chroma { 8 } else { 16 };
    let edges = size / 4;
    
    let groups = if chroma { 2 } else { 1 };
    let lines = if chroma { 2 } else { 4 };
    for mb_y in 0..height_mbs {
        for mb_x in 0..width_mbs {
            let addr = mb_y * width_mbs + mb_x;
            let qp_q = qp[addr];
            let (x0, y0) = (mb_x * size, mb_y * size);
            for e in 0..edges {
                let edge_x = x0 + e * 4;
                if edge_x == 0 {
                    continue;
                }
                
                let p_addr = if e == 0 { addr - 1 } else { addr };
                let qp_p = if e == 0 { qp[p_addr] } else { qp_q };
                let qp_avg = (qp_p + qp_q + 1) >> 1;
                for seg in 0..edges {
                    for part in 0..groups {
                        let (p_blk, q_blk) = luma_blocks(seg, e, edges, chroma, true, part);
                        let bs = boundary_strength(&mbs[p_addr], &mbs[addr], e == 0, p_blk, q_blk);
                        if bs == 0 {
                            continue;
                        }
                        plane.vertical(
                            edge_x,
                            y0 + seg * 4 + part * lines,
                            lines,
                            bs,
                            qp_avg,
                            alpha_offset,
                            beta_offset,
                            chroma,
                        );
                    }
                }
            }
            if !horizontal {
                continue;
            }
            for e in 0..edges {
                let edge_y = y0 + e * 4;
                if edge_y == 0 {
                    continue;
                }
                let p_addr = if e == 0 { addr - width_mbs } else { addr };
                let qp_p = if e == 0 { qp[p_addr] } else { qp_q };
                let qp_avg = (qp_p + qp_q + 1) >> 1;
                for seg in 0..edges {
                    for part in 0..groups {
                        let (p_blk, q_blk) = luma_blocks(seg, e, edges, chroma, false, part);
                        let bs = boundary_strength(&mbs[p_addr], &mbs[addr], e == 0, p_blk, q_blk);
                        if bs == 0 {
                            continue;
                        }
                        plane.horizontal(
                            x0 + seg * 4 + part * lines,
                            edge_y,
                            lines,
                            bs,
                            qp_avg,
                            alpha_offset,
                            beta_offset,
                            chroma,
                        );
                    }
                }
            }
        }
    }
}

pub fn filter_picture(
    frame: &mut Frame,
    qp: &[i32],
    mbs: &[MbFilter],
    width_mbs: usize,
    height_mbs: usize,
    params: &LoopFilterParams,
) -> Result<()> {
    let needed = width_mbs * height_mbs;
    if mbs.len() < needed {
        return err(format!(
            "h264: the loop filter has {} macroblock records for a picture of {} macroblocks",
            mbs.len(),
            needed
        ));
    }
    if qp.len() < needed {
        return err(format!(
            "h264: the loop filter has {} macroblock QP values for a picture of {} macroblocks",
            qp.len(),
            needed
        ));
    }
    let alpha_offset = params.alpha_c0_offset_div2 * 2;
    let beta_offset = params.beta_offset_div2 * 2;
    let (width, height) = (frame.width, frame.height);

    let Frame { stride_y, stride_c, y, u, v, .. } = frame;
    let mut luma = Plane { data: y, stride: *stride_y, width, height };
    filter_plane(
        &mut luma,
        qp,
        mbs,
        width_mbs,
        height_mbs,
        alpha_offset,
        beta_offset,
        0,
        !params.vertical_only,
    );

    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let mut chroma_qp = vec![0i32; needed];
    for (plane, &off) in params.chroma_qp_offset.iter().enumerate() {
        for addr in 0..needed {
            chroma_qp[addr] = super::transform::chroma_qp(qp[addr], off);
        }
        let mut p = Plane {
            data: if plane == 0 { &mut *u } else { &mut *v },
            stride: *stride_c,
            width: cw,
            height: ch,
        };
        filter_plane(
            &mut p,
            &chroma_qp,
            mbs,
            width_mbs,
            height_mbs,
            alpha_offset,
            beta_offset,
            plane + 1,
            !params.vertical_only,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The filter looks a block's motion vector, reference index and coefficient
    /// bit up by this number, and those arrays are filled in raster order -
    /// p_slice.rs builds them as `(cell.y + y) * 4 + cell.x + x`. So this
    /// numbering is raster order, and the coefficient mask has to be numbered
    /// the same way. It is the property that was violated when the mask was
    /// built from the residual array's spec numbering instead.
    #[test]
    fn luma_blocks_numbers_blocks_in_raster_order() {
        let p: Vec<usize> = (0..4).map(|seg| luma_blocks(seg, 0, 4, false, true, 0).0).collect();
        let q: Vec<usize> = (0..4).map(|seg| luma_blocks(seg, 0, 4, false, true, 0).1).collect();
        assert_eq!(p, vec![3, 7, 11, 15], "a vertical macroblock edge reads p down the right-hand column");
        assert_eq!(q, vec![0, 4, 8, 12], "and q down the left-hand column");

        let p: Vec<usize> = (0..4).map(|seg| luma_blocks(seg, 0, 4, false, false, 0).0).collect();
        let q: Vec<usize> = (0..4).map(|seg| luma_blocks(seg, 0, 4, false, false, 0).1).collect();
        assert_eq!(p, vec![12, 13, 14, 15], "a horizontal macroblock edge reads p along the bottom row");
        assert_eq!(q, vec![0, 1, 2, 3], "and q along the top row");

        assert_eq!(luma_blocks(2, 1, 4, false, true, 0), (8, 9), "the internal vertical edge at x = 4 splits blocks 8 and 9");
        assert_eq!(luma_blocks(2, 1, 4, false, false, 0), (2, 6), "the internal horizontal edge at y = 4 splits blocks 2 and 6");
    }
}
