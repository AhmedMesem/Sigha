use super::cabac_res::{
    Reader, KIND_INTRA_16X16, KIND_INTRA_NXN, CAT_CHROMA_AC, CAT_CHROMA_DC, CAT_LUMA_4X4,
    CAT_LUMA_AC, CAT_LUMA_DC,
};
use super::nal::Rbsp;
use super::pps::Pps;
use super::slice::SliceHeader;
use super::sps::Sps;
use crate::media::util::{err, MediaError, Result};

pub use super::cabac_res::{CAT_CHROMA_AC as _CAT_CHROMA_AC, CAT_CHROMA_DC as _CAT_CHROMA_DC};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MbKind {
    NxN,
    I16x16,
}

#[derive(Debug, Clone)]
pub struct MbSyntax {
    pub kind: MbKind,
    pub mb_type: u32,
    pub pred_mode: u32,
    pub luma_cbp: u32,
    pub chroma_cbp: u32,
    pub chroma_pred: u32,
    pub qp_delta: i32,
    pub coeffs: u32,
    pub coded_blocks: u32,
    pub luma_dc: bool,
    pub cb_dc: bool,
    pub cr_dc: bool,
    /// The block levels this macroblock carries, in the shape the intra
    /// reconstruction takes. The syntax reader decodes them either way; a
    /// picture cannot be built from the counts alone.
    pub residuals: super::reconstruct::Residuals,
    /// The Intra_4x4 prediction modes as the stream states them: the three bits
    /// that follow a zero prev_intra4x4_pred_mode_flag, and 255 where the flag
    /// says the predicted mode is the one to use.
    pub modes: [u8; 16],
}

pub struct CabacI<'a> {
    r: Reader<'a>,
    out: Vec<MbSyntax>,
}

impl<'a> CabacI<'a> {
    pub fn new(rbsp: Rbsp<'a>, sps: &Sps, pps: &Pps, header: &SliceHeader) -> Result<CabacI<'a>> {
        Ok(CabacI { r: Reader::new(rbsp, sps, pps, header)?, out: Vec::new() })
    }

    pub fn set_tuning(&mut self, t: super::cabac_res::Tuning) {
        self.r.tuning = t;
    }

    fn decision(&mut self, ctx_idx: usize) -> Result<u32> {
        self.r.decision(ctx_idx)
    }

    fn bypass(&mut self) -> Result<u32> {
        self.r.bypass()
    }

    fn terminate(&mut self) -> Result<bool> {
        self.r.terminate()
    }

    fn mb_type_inc(&self, x: usize, y: usize) -> usize {
        let mut inc = 0usize;
        let left = if x > 0 { self.r.mb_at(x - 1, y) } else { None };
        let top = if y > 0 { self.r.mb_at(x, y - 1) } else { None };
        if let Some(m) = left
            && m.kind == Some(KIND_INTRA_16X16) {
                inc += 1;
            }
        if let Some(m) = top
            && m.kind == Some(KIND_INTRA_16X16) {
                inc += 1;
            }
        inc
    }

    fn chroma_pred_inc(&self, x: usize, y: usize) -> usize {
        let mut inc = 0usize;
        for m in [
            if x > 0 { self.r.mb_at(x - 1, y) } else { None },
            if y > 0 { self.r.mb_at(x, y - 1) } else { None },
        ] {
            if let Some(m) = m
                && m.kind.is_some() && m.chroma_pred != 0 {
                    inc += 1;
                }
        }
        inc
    }

    // Equation 9-10: ctxIdxInc = condTermFlagA + 2 * condTermFlagB, where the
    // neighbours are the left and top 8x8 blocks of this bin's own 8x8 block,
    // and a neighbour counts when it does NOT code that block. A neighbour
    // inside the current macroblock is a bin decoded earlier in this loop.
    fn cbp_luma_inc(&self, x: usize, y: usize, bin: usize, decoded: u32) -> usize {
        let (bx, by) = (bin % 2, bin / 2);
        let flag = |codes: Option<bool>| usize::from(codes == Some(false));
        let a = if bx == 1 {
            Some(decoded & 1 != 0)
        } else if x > 0 {
            self.r
                .mb_at(x - 1, y)
                .filter(|m| m.kind.is_some())
                .map(|m| (m.luma_cbp >> (by * 2 + 1)) & 1 != 0)
        } else {
            None
        };
        let b = if by == 1 {
            Some((decoded >> 1) & 1 != 0)
        } else if y > 0 {
            self.r
                .mb_at(x, y - 1)
                .filter(|m| m.kind.is_some())
                .map(|m| (m.luma_cbp >> (2 + bx)) & 1 != 0)
        } else {
            None
        };
        flag(a) + 2 * flag(b)
    }

    // Equation 9-11: ctxIdxInc = condTermFlagA + 2 * condTermFlagB, plus 4 for
    // the second bin. The two bins ask different questions of a neighbour: the
    // first asks whether it codes any chroma, the second whether it codes both.
    fn cbp_chroma_inc(&self, x: usize, y: usize, bin: usize) -> usize {
        let flag = |m: Option<&super::cabac_res::MbState>| -> usize {
            match m {
                Some(m) if m.kind.is_some() => {
                    let hit = if bin == 0 { m.chroma_cbp != 0 } else { m.chroma_cbp == 2 };
                    usize::from(hit)
                }
                _ => 0,
            }
        };
        let a = if x > 0 { self.r.mb_at(x - 1, y) } else { None };
        let b = if y > 0 { self.r.mb_at(x, y - 1) } else { None };
        flag(a) + 2 * flag(b)
    }

    fn qp_delta_inc(&self, addr: usize) -> usize {
        if addr == 0 {
            return 0;
        }
        match self.r.mbs[addr - 1].kind {
            Some(_) if self.r.mbs[addr - 1].qp_delta != 0 => 1,
            _ => 0,
        }
    }

    fn parse_mb(&mut self, addr: usize) -> Result<MbSyntax> {
        let (mbx, mby) = (addr % self.r.width_mbs, addr / self.r.width_mbs);
        let mut modes = [255u8; 16];
        let mut inc = self.mb_type_inc(mbx, mby);
        if self.r.tuning.inc0 {
            inc = 0;
        }
        let mut b0 = self.decision(3 + inc)?;
        if let Some(v) = self.r.tuning.force_b0 {
            b0 = v;
        }
        let (kind, mb_type, pred_mode, mut luma_cbp, mut chroma_cbp) = if b0 == 0 {
            (MbKind::NxN, 0u32, 0u32, 0u32, 0u32)
        } else {
            if self.terminate()? {
                return err("h264 cabac: this macroblock is I_PCM, which this build does not read");
            }

            let mut b2 = self.decision(6)?;
            if let Some(v) = self.r.tuning.force_b2 {
                b2 = v;
            }
            let b3 = self.decision(7)?;
            let chroma = if b3 == 1 { 1 + self.decision(8)? } else { 0 };
            let mode = (self.decision(9)? << 1) | self.decision(10)?;
            let ty = 1 + b2 * 12 + chroma * 4 + mode;
            // Table 7-11 gives CodedBlockPatternLuma only two values for an
            // Intra_16x16 macroblock: 0 when b2 is 0 and 15 when it is 1. Storing
            // the bin itself leaves one 8x8 group coded instead of four, so three
            // quarters of the luma AC blocks are never read and the arithmetic
            // carries on from a stream position the reference has already left.
            (MbKind::I16x16, ty, mode, b2 * 15, chroma)
        };

        for _ in 0..self.r.tuning.extra {
            let _ = self.decision(7)?;
        }
        if kind == MbKind::NxN {
            // prev_intra4x4_pred_mode_flag takes its context from whether the
            // neighbouring blocks' modes are DC, so the modes have to be kept
            // as they are read. Reading every flag at one fixed context is
            // right only for the first macroblock, where no neighbour exists.
            for (blk, m) in modes.iter_mut().enumerate() {
                let (left, top) = self.r.intra4x4_neighbours(mbx, mby, blk);
                // Equation 8-39: the prediction is the smaller of the two
                // neighbour modes, and DC when either neighbour is missing.
                // This has to agree with reconstruct::predicted_mode to the
                // letter: the three bits below are only a mode once the reader
                // and the reconstruction subtract the same prediction.
                let pred = match (left, top) {
                    (Some(a), Some(b)) => a.min(b),
                    _ => 2,
                };
                // prev_intra4x4_pred_mode_flag. A wrong reading here costs
                // three bins and takes the rest of the slice out of step, so
                // the flag and the three bits that follow it are the pair that
                // has to be right for the whole slice to line up.
                let flag = self.decision(68)?;
                let (mode, raw) = if flag == 1 {
                    (pred, 255u8)
                } else {
                    // The three bins carry the value least significant first:
                    // assembling them the other way round turns a mode into its
                    // bit reverse, which stays in sync and silently predicts
                    // from the wrong direction.
                    let b0 = self.decision(69)?;
                    let b1 = self.decision(69)?;
                    let b2 = self.decision(69)?;
                    let rem = (b2 << 2) | (b1 << 1) | b0;
                    // Equation 8-41: the three bits carry the mode with the
                    // predicted value removed from the range, so a value at or
                    // above the prediction is one higher than the bits say.
                    // Three bits, so the value is 0..=7.
                    let rem = u8::try_from(rem).expect("three bits fit a byte");
                    (if rem < pred { rem } else { rem + 1 }, rem)
                };
                self.r.set_pred4x4(mbx, mby, blk, mode);
                *m = raw;
            }
        }
        let cinc = self.chroma_pred_inc(mbx, mby);
        let nochroma = self.r.tuning.nochroma;
        let chroma_pred = if nochroma {
            0
        } else if self.decision(64 + cinc)? == 0 {
            0u32
        } else if self.decision(64 + 3)? == 0 {
            1
        } else if self.decision(64 + 3)? == 0 {
            2
        } else {
            3
        };
        if kind == MbKind::NxN {
            let mut cbp = 0u32;
            let mut decoded = 0u32;
            for bin in 0..4 {
                let cinc = self.cbp_luma_inc(mbx, mby, bin, decoded);
                let bit = self.decision(73 + cinc)?;
                if bit == 1 {
                    cbp |= 1 << bin;
                }
                decoded = (decoded << 1) | bit;
            }
            luma_cbp = cbp;
            // Table 9-34 gives coded_block_pattern a suffix with maxBinIdxCtx 1,
            // so both of its bins are context coded. The second one sits four
            // contexts higher (Equation 9-11), and reading it as a bypass bin
            // costs a bin and desynchronises everything after it.
            chroma_cbp = if self.decision(77 + self.cbp_chroma_inc(mbx, mby, 0))? == 1 {
                1 + self.decision(77 + 4 + self.cbp_chroma_inc(mbx, mby, 1))?
            } else {
                0
            };
        }

        let skip: u32 = self.r.tuning.skip;
        let qp_delta = if skip & 1 == 0 && (kind == MbKind::I16x16 || luma_cbp != 0 || chroma_cbp != 0) {
            let inc = self.qp_delta_inc(addr);
            self.se(inc)?
        } else {
            0
        };

        let mut coeffs = 0u32;
        let mut coded_blocks = 0u32;
        let mut dc = [false; 3];
        let mut res = super::reconstruct::Residuals::zero();
        if kind == MbKind::I16x16 {
            let inc = self.r.cbf_inc(CAT_LUMA_DC, mbx, mby, 0, 0, true);
            let (c, coded) = self.r.residual_block(CAT_LUMA_DC, 0, 15, 16, inc)?;
            coeffs += count(&c);
            coded_blocks += coded as u32;
            dc[0] = coded;
            res.set_luma_dc_scan(&c);
            for _ in 0..self.r.tuning.postj {
                self.bypass()?;
            }
        }
        // 7.3.5 / 9.3.3.1.3: a luma 4x4 block has residual data only when its
        // own bit in CodedBlockPatternLuma is set, for Intra_4x4 as much as for
        // Intra_16x16. Reading a block the pattern leaves out shifts every
        // syntax element after it.
        for blk in 0..16 {
            let coded = (luma_cbp >> (blk / 4)) & 1 != 0;
            if !coded {
                continue;
            }
            let cat = if kind == MbKind::I16x16 { CAT_LUMA_AC } else { CAT_LUMA_4X4 };
            // 7.3.5.3.1 passes max( 0, startIdx - 1 ) to residual_block, and for
            // an Intra_16x16 AC block startIdx is 1, so the first coefficient read
            // is levelListIdx 0. Starting at 1 skips the first AC coefficient and
            // shifts every context after it by one.
            let (start, end, max) = if kind == MbKind::I16x16 { (0, 14, 15) } else { (0, 15, 16) };
            let inc = self.r.cbf_inc(cat, mbx, mby, blk, 0, true);
            let (c, any) = self.r.residual_block(cat, start, end, max, inc)?;
            coeffs += count(&c);
            coded_blocks += any as u32;
            if kind == MbKind::I16x16 {
                res.set_luma_ac_scan(blk, &c);
            } else {
                res.set_luma_4x4_scan(blk, &c);
            }
            self.r.set_luma_cbf(mbx, mby, blk, any);
            if self.r.tuning.dc {
                eprintln!("  luma blk {blk} inc {inc} any {any}");
            }
        }
        for plane in 0..2 {
            if chroma_cbp == 0 {
                continue;
            }
            let inc = self.r.cbf_inc(CAT_CHROMA_DC, mbx, mby, 0, plane, true);
            let (c, coded) = self.r.residual_block(CAT_CHROMA_DC, 0, 3, 4, inc)?;
            coeffs += count(&c);
            coded_blocks += coded as u32;
            dc[1 + plane] = coded;
            res.set_chroma_dc(plane, &c);
        }
        // 7.3.5.3.1: both chroma DC blocks come before any chroma AC block. Reading
        // one component's AC straight after its DC moves every chroma bin that follows.
        if chroma_cbp == 2 {
            for plane in 0..2 {
                for blk in 0..4 {
                    let inc = self.r.cbf_inc(CAT_CHROMA_AC, mbx, mby, blk, plane, true);
                    let (c, any) = self.r.residual_block(CAT_CHROMA_AC, 0, 14, 15, inc)?;
                    coeffs += count(&c);
                    coded_blocks += any as u32;
                    res.set_chroma_ac_scan(plane, blk, &c);
                    self.r.set_chroma_cbf(plane, mbx, mby, blk, any);
                }
            }
        }

        let state = &mut self.r.mbs[addr];
        state.kind = Some(if kind == MbKind::I16x16 { KIND_INTRA_16X16 } else { KIND_INTRA_NXN });
        state.luma_cbp = luma_cbp;
        state.chroma_cbp = chroma_cbp;
        state.chroma_pred = chroma_pred;
        state.qp_delta = qp_delta;
        state.dc = dc;
        Ok(MbSyntax {
            kind,
            mb_type,
            pred_mode,
            luma_cbp,
            chroma_cbp,
            chroma_pred,
            qp_delta,
            coeffs,
            coded_blocks,
            luma_dc: dc[0],
            cb_dc: dc[1],
            cr_dc: dc[2],
            residuals: res,
            modes,
        })
    }

    fn se(&mut self, inc: usize) -> Result<i32> {
        let mut value = 0u32;
        let mut i = 0usize;
        while i < super::cabac_res::MAX_QP_DELTA_BINS && self.decision(60 + if i == 0 { inc } else if i == 1 { 2 } else { 3 })? == 1 {
            value += 1;
            i += 1;
        }
        if i >= super::cabac_res::MAX_QP_DELTA_BINS {
            return err("h264 cabac: mb_qp_delta ran past 102 prefix bins");
        }
        let mapped = value;
        Ok(if mapped.is_multiple_of(2) { -((mapped / 2) as i32) } else { (mapped / 2) as i32 + 1 })
    }

    pub fn decode_slice(&mut self, first_mb: usize) -> Result<Vec<MbSyntax>> {
        let total = self.r.width_mbs * self.r.height_mbs;
        let mut addr = first_mb;
        let mut out = Vec::new();
        loop {
            if addr >= total {
                return Err(MediaError(format!(
                    "h264 cabac: the slice has more macroblocks than the picture holds ({total})"
                )));
            }
            let start_bit = self.r.tell();
            let mb = match self.parse_mb(addr) {
                Ok(m) => m,
                Err(e) => {
                    return Err(MediaError(format!("{} (macroblock {} at bit {})", e, addr, self.r.tell())))
                }
            };
            if self.r.tuning.mb && out.len() < 6 {
                eprintln!("MB {addr}: type {} kind {:?} pred {} luma_cbp {} chroma_cbp {} chroma_pred {} qp_delta {} coeffs {} blocks {} bits {}..{}", mb.mb_type, mb.kind, mb.pred_mode, mb.luma_cbp, mb.chroma_cbp, mb.chroma_pred, mb.qp_delta, mb.coeffs, mb.coded_blocks, start_bit, self.r.tell());
            }
            out.push(mb);
            addr += 1;
            if self.terminate()? {
                break;
            }
        }
        self.out = out.clone();
        Ok(out)
    }

    pub fn bins(&self) -> &[super::cabac_res::Bin] {
        self.r.bins()
    }

    pub fn tell(&self) -> usize {
        self.r.tell()
    }
}

fn count(coeff: &[i32]) -> u32 {
    // A coefficient block holds at most sixteen values.
    u32::try_from(coeff.iter().filter(|c| **c != 0).count())
        .expect("a coefficient block holds at most sixteen values")
}
