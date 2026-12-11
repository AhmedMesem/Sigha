use super::cavlc::{self, BlockKind};
use super::frame::Frame;
use super::mb::{MbKind, Macroblock, PPartition, SubPartition};
use super::motion::{self, Mv};
use super::nal::Rbsp;
use super::pps::Pps;
use super::reconstruct::{Counts, Residuals};
use super::slice::{PredWeights, Weight};
use super::transform;
use crate::media::util::{err, Result};

fn n_c(left: Option<u32>, top: Option<u32>) -> i32 {
    match (left, top) {
        (Some(l), Some(t)) => ((l + t + 1) >> 1) as i32,
        (Some(v), None) | (None, Some(v)) => v as i32,
        (None, None) => 0,
    }
}

fn luma4x4_position(blk: usize) -> (usize, usize) {
    let quadrant = blk / 4;
    let inside = blk % 4;
    ((quadrant % 2) * 2 + inside % 2, (quadrant / 2) * 2 + inside / 2)
}

pub(super) fn pick<'a>(refs: &[&'a Frame], idx: u32) -> Result<&'a Frame> {
    match refs.get(idx as usize) {
        Some(f) => Ok(*f),
        None => err(format!(
            "h264: a partition names reference {idx}, and the reference list for this slice holds {} picture(s)",
            refs.len()
        )),
    }
}

fn weighted(sample: i32, log2: u32, w: i32, o: i32) -> i32 {
    let v = if log2 >= 1 {
        ((sample * w + (1 << (log2 - 1))) >> log2) + o
    } else {
        sample * w + o
    };
    v.clamp(0, 255)
}

fn weight_for(
    weights: Option<&PredWeights>,
    idx: u32,
) -> Result<Option<(&PredWeights, &Weight)>> {
    let Some(w) = weights else { return Ok(None) };
    match w.l0.get(idx as usize) {
        Some(entry) => Ok(Some((w, entry))),
        None => err(format!(
            "h264: a partition names reference {idx}, and the slice's prediction weight table holds {} entry(ies)",
            w.l0.len()
        )),
    }
}

pub(super) fn weight_block(
    block: &mut [i32],
    weights: Option<&PredWeights>,
    idx: u32,
    plane: usize,
) -> Result<()> {
    let Some((table, weight)) = weight_for(weights, idx)? else { return Ok(()) };
    let (log2, w, o) = if plane == 0 {
        (table.luma_log2, weight.luma_w, weight.luma_o)
    } else {
        (table.chroma_log2, weight.chroma_w[plane - 1], weight.chroma_o[plane - 1])
    };
    for sample in block.iter_mut() {
        *sample = weighted(*sample, log2, w, o);
    }
    Ok(())
}

pub fn supported(partition: PPartition) -> bool {
    matches!(
        partition,
        PPartition::P16x16 | PPartition::P16x8 | PPartition::P8x16 | PPartition::P8x8
    )
}

#[allow(clippy::too_many_arguments)]
pub fn reconstruct_inter(
    rbsp: &mut Rbsp,
    mb: &Macroblock,
    frame: &mut Frame,
    refs: &[&Frame],
    mb_x: usize,
    mb_y: usize,
    qp: i32,
    pps: &Pps,
    weights: Option<&PredWeights>,
    counts: &mut Counts,
    cells: &[SubPartition],
    mvs: &[Mv],
    ref_idxs: &[u32],
    slice: crate::media::video::h264::reconstruct::SliceStart,
) -> Result<()> {
    let residuals = inter_residuals_cavlc(rbsp, mb, mb_x, mb_y, counts, slice)?;
    place_inter(mb, &residuals, frame, refs, mb_x, mb_y, qp, pps, weights, cells, mvs, ref_idxs)
}

/// The same reconstruction from levels that another reader decoded. The CABAC
/// macroblock layer derives the coded-block contexts from its own neighbour
/// state, so the nC counts this module fills for CAVLC are not needed here and
/// nothing is written back to them.
#[allow(clippy::too_many_arguments)]
pub fn reconstruct_inter_decoded(
    mb: &Macroblock,
    residuals: &Residuals,
    frame: &mut Frame,
    refs: &[&Frame],
    mb_x: usize,
    mb_y: usize,
    qp: i32,
    pps: &Pps,
    weights: Option<&PredWeights>,
    cells: &[SubPartition],
    mvs: &[Mv],
    ref_idxs: &[u32],
) -> Result<()> {
    place_inter(mb, residuals, frame, refs, mb_x, mb_y, qp, pps, weights, cells, mvs, ref_idxs)
}

#[allow(clippy::too_many_arguments)]
fn inter_residuals_cavlc(
    rbsp: &mut Rbsp,
    mb: &Macroblock,
    mb_x: usize,
    mb_y: usize,
    counts: &mut Counts,
    slice: crate::media::video::h264::reconstruct::SliceStart,
) -> Result<Residuals> {
    let mut out = Residuals::zero();
    for blk in 0..16usize {
        let (bx, by) = luma4x4_position(blk);
        let (ax, ay) = (mb_x * 4 + bx, mb_y * 4 + by);
        if (mb.cbp_luma >> (blk / 4)) & 1 != 0 {
            let left_n = if bx > 0 || slice.left(mb_x, mb_y) {
                counts.get(0, ax - 1, ay)
            } else {
                None
            };
            let top_n = if by > 0 || slice.top(mb_x, mb_y) {
                counts.get(0, ax, ay - 1)
            } else {
                None
            };
            let n_c = n_c(left_n, top_n);
            let decoded = cavlc::residual_block(rbsp, BlockKind::Luma4x4, n_c)?;
            counts.set(0, ax, ay, super::byte(decoded.total_coeff, "total_coeff")?);
            out.set_luma_4x4_scan(blk, &decoded.coeffs);
        }
    }
    if mb.cbp_chroma > 0 {
        for plane in 1..3usize {
            let block = cavlc::residual_block(rbsp, BlockKind::ChromaDc420, -1)?;
            out.set_chroma_dc(plane - 1, &block.coeffs[..4]);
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
                    out.set_chroma_ac_scan(plane - 1, by * 2 + bx, &ac.coeffs);
                }
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn place_inter(
    mb: &Macroblock,
    residuals: &Residuals,
    frame: &mut Frame,
    refs: &[&Frame],
    mb_x: usize,
    mb_y: usize,
    qp: i32,
    pps: &Pps,
    weights: Option<&PredWeights>,
    cells: &[SubPartition],
    mvs: &[Mv],
    ref_idxs: &[u32],
) -> Result<()> {
    let partition = match &mb.kind {
        MbKind::Inter { partition, .. } => *partition,
        _ => return err("h264: reconstruct_inter was handed an intra macroblock"),
    };
    if !supported(partition) {
        return err(format!(
            "h264: this build reconstructs every P partition shape; this one is {}",
            partition.name()
        ));
    }
    if ref_idxs.len() != cells.len() {
        return err(format!(
            "h264: a {} macroblock codes {} motion vector(s); {} reference index(es) were given",
            partition.name(),
            cells.len(),
            ref_idxs.len()
        ));
    }
    if cells.len() != mvs.len() {
        return err(format!(
            "h264: a {} macroblock codes {} motion vector(s); {} were given",
            partition.name(),
            cells.len(),
            mvs.len()
        ));
    }
    let (px, py) = (mb_x * 16, mb_y * 16);
    let (cx, cy) = (mb_x * 8, mb_y * 8);
    let scaling = transform::scaling_for(false);

    let mut pred = [0i32; 256];
    for ((cell, mv), idx) in cells.iter().zip(mvs).zip(ref_idxs) {
        let w = cell.across * 4;
        let h = cell.down * 4;
        let mut block = motion::luma_block(
            pick(refs, *idx)?,
            super::coord(px + cell.x * 4, "luma x")?,
            super::coord(py + cell.y * 4, "luma y")?,
            w,
            h,
            *mv,
        );
        weight_block(&mut block, weights, *idx, 0)?;
        for yy in 0..h {
            for xx in 0..w {
                pred[(cell.y * 4 + yy) * 16 + cell.x * 4 + xx] = block[yy * w + xx];
            }
        }
    }

    let mut pred_c = [[0i32; 64]; 2];
    for ((cell, mv), idx) in cells.iter().zip(mvs).zip(ref_idxs) {
        let (w, h) = (cell.across * 2, cell.down * 2);
        let (ox, oy) = (cell.x * 2, cell.y * 2);
        for plane in 1..3usize {
            let mut block = motion::chroma_block(
                pick(refs, *idx)?,
                plane,
                super::coord(cx + ox, "chroma x")?,
                super::coord(cy + oy, "chroma y")?,
                w,
                h,
                *mv,
            );
            weight_block(&mut block, weights, *idx, plane)?;
            for yy in 0..h {
                for xx in 0..w {
                    pred_c[plane - 1][(oy + yy) * 8 + ox + xx] = block[yy * w + xx];
                }
            }
        }
    }

    for blk in 0..16usize {
        let (bx, by) = luma4x4_position(blk);
        let (x, y) = (px + bx * 4, py + by * 4);
        let mut block = if (mb.cbp_luma >> (blk / 4)) & 1 != 0 {
            residuals.luma_4x4(blk)
        } else {
            [0i32; 16]
        };
        transform::dequantise(&mut block, qp, &scaling);
        transform::inverse_transform(&mut block);
        for yy in 0..4 {
            for xx in 0..4 {
                let v = pred[(by * 4 + yy) * 16 + bx * 4 + xx] + block[yy * 4 + xx];
                frame.set_sample(0, x + xx, y + yy, v.clamp(0, 255) as u8);
            }
        }
    }

    let qp_c = [
        0,
        transform::chroma_qp(qp, pps.chroma_qp_index_offset),
        transform::chroma_qp(qp, pps.second_chroma_qp_index_offset),
    ];
    let mut dc = [[0i32; 4]; 3];
    if mb.cbp_chroma > 0 {
        for plane in 1..3usize {
            dc[plane] = residuals.chroma_dc(plane - 1);
            transform::hadamard_chroma_dc(&mut dc[plane]);
            transform::scale_dc(&mut dc[plane], qp_c[plane], scaling[0], 5);
        }
    }
    for plane in 1..3usize {
        for by in 0..2 {
            for bx in 0..2 {
                let mut block = if mb.cbp_chroma == 2 {
                    residuals.chroma_ac(plane - 1, by * 2 + bx)
                } else {
                    [0i32; 16]
                };
                block[0] = dc[plane][by * 2 + bx];
                transform::dequantise_ac(&mut block, qp_c[plane], &scaling);
                transform::inverse_transform(&mut block);
                for yy in 0..4 {
                    for xx in 0..4 {
                        let v = pred_c[plane - 1][(by * 4 + yy) * 8 + bx * 4 + xx] + block[yy * 4 + xx];
                        frame.set_sample(
                            plane,
                            cx + bx * 4 + xx,
                            cy + by * 4 + yy,
                            v.clamp(0, 255) as u8,
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
