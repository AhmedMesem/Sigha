use super::cabac_res::{
    Reader, CAT_CHROMA_AC, CAT_CHROMA_DC, CAT_LUMA_4X4, CAT_LUMA_AC, CAT_LUMA_DC, KIND_INTER,
    KIND_INTRA_16X16, KIND_INTRA_NXN, KIND_SKIP,
};
use super::mb::PPartition;
use super::nal::Rbsp;
use super::pps::Pps;
use super::reconstruct::Residuals;
use super::slice::SliceHeader;
use super::sps::Sps;
use crate::media::util::{err, MediaError, Result};

pub const SKIP_OFF: usize = 11;
pub const MB_TYPE_OFF: usize = 14;
pub const MVD_X_OFF: usize = 40;
pub const MVD_Y_OFF: usize = 47;

/// Which syntax a macroblock in a P slice carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skip,
    Inter,
    Intra16x16,
    Intra4x4,
}

/// One macroblock of a P slice as the CABAC layer read it: the prediction
/// syntax, the coded block pattern, and the transform coefficient levels.
///
/// The levels are carried, not counted. A P macroblock is reconstructed from
/// them the same way an Intra macroblock is, and a reader that returns only a
/// count cannot build a picture.
#[derive(Debug, Clone)]
pub struct PMb {
    pub kind: Kind,
    pub partition: PPartition,
    pub sub_types: Vec<u8>,
    pub mvd: Vec<(i32, i32)>,
    pub ref_idx: Vec<u32>,
    /// Intra_16x16 prediction mode, 0..=3.
    pub pred_mode: u32,
    /// intra_chroma_pred_mode, 0..=3.
    pub chroma_pred: u32,
    pub luma_cbp: u32,
    pub chroma_cbp: u32,
    pub qp_delta: i32,
    /// The Intra_4x4 modes as the stream states them: the three bits that
    /// follow a zero prev_intra4x4_pred_mode_flag, and 255 where the flag says
    /// the predicted mode is the one to use.
    pub modes: [u8; 16],
    pub residuals: Residuals,
}

impl PMb {
    fn skipped() -> PMb {
        PMb {
            kind: Kind::Skip,
            partition: PPartition::P16x16,
            sub_types: Vec::new(),
            mvd: Vec::new(),
            ref_idx: Vec::new(),
            pred_mode: 0,
            chroma_pred: 0,
            luma_cbp: 0,
            chroma_cbp: 0,
            qp_delta: 0,
            modes: [255; 16],
            residuals: Residuals::zero(),
        }
    }
}

pub struct CabacP<'a> {
    r: Reader<'a>,
    num_ref: usize,
}

impl<'a> CabacP<'a> {
    pub fn new(rbsp: Rbsp<'a>, sps: &Sps, pps: &Pps, header: &SliceHeader) -> Result<CabacP<'a>> {
        if !pps.cabac {
            return err("h264 cabac: this picture is not entropy-coded with CABAC");
        }
        if header.slice_type.is_intra() {
            return err("h264 cabac: the P macroblock layer was handed an intra slice");
        }
        let num_ref = header.num_ref_idx_l0 as usize;
        Ok(CabacP { r: Reader::new(rbsp, sps, pps, header)?, num_ref })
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

    /// 9.3.2.7: mb_qp_delta is a truncated unary run of bins, the first at the
    /// context the previous macroblock's delta selects and the rest at two
    /// contexts that do not move.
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

    /// 9.3.2.3: mvd_lX is UEG3 with uCoff = 9. The prefix is a unary run of at
    /// most eight context-coded bins, and only a value past the eighth escapes
    /// into bypass bins. Reading the first context bin and jumping straight to
    /// the suffix is right for a difference of 0 or 1 and wrong for everything
    /// a real encoder writes.
    fn mvd(&mut self, off: usize, inc: usize) -> Result<i32> {
        if self.decision(off + inc)? == 0 {
            return Ok(0);
        }
        let mut mag = 1u32;
        let mut ctx = off + 3;
        while mag < 9 && self.decision(ctx)? == 1 {
            if mag < 4 {
                ctx += 1;
            }
            mag += 1;
        }
        if mag >= 9 {
            let mut k = 3u32;
            loop {
                if self.bypass()? == 1 {
                    mag = mag.wrapping_add(1 << k);
                    k += 1;
                    if k > 24 {
                        return err("h264 cabac: a motion vector difference ran past 24 suffix bins");
                    }
                } else {
                    let mut v = 0u32;
                    for _ in 0..k {
                        v = (v << 1) | self.bypass()?;
                    }
                    mag = mag.wrapping_add(v);
                    break;
                }
            }
        }
        let sign = self.bypass()?;
        Ok(if sign == 1 { -(mag as i32) } else { mag as i32 })
    }

    /// Equation 9-4 for the four luma bins: a neighbour counts when it is
    /// decoded and does not code that 8x8 block, and the bins already read in
    /// this macroblock stand in for the neighbours that are inside it.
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

    /// Equation 9-5: the same shape as the luma bins, four contexts higher for
    /// the second bin, which asks whether the neighbour codes both chroma
    /// components rather than any.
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

    /// 6.4.7.5 and 9.3.3.1.1.7: the two neighbouring partitions' absolute
    /// motion vector differences, taken from the 4x4 cell that touches this
    /// partition. A neighbour that is missing, skipped or intra contributes
    /// nothing, which is the same rule that makes an unavailable neighbour's
    /// difference zero.
    fn mvd_inc(&self, mbx: usize, mby: usize, cells: &[super::mb::SubPartition], part: usize, comp: usize) -> usize {
        let Some(cell) = cells.get(part) else { return 0 };
        let (gx, gy) = (mbx * 4 + cell.x, mby * 4 + cell.y);
        let a = if gx == 0 { 0 } else { self.abs_mvd(gx - 1, gy, comp) };
        let b = if gy == 0 { 0 } else { self.abs_mvd(gx, gy - 1, comp) };
        let sum = a + b;
        if sum < 3 {
            0
        } else if sum > 32 {
            2
        } else {
            1
        }
    }

    fn abs_mvd(&self, gx: usize, gy: usize, comp: usize) -> u32 {
        let (mx, my) = (gx / 4, gy / 4);
        if mx >= self.r.width_mbs || my >= self.r.height_mbs {
            return 0;
        }
        let Some(m) = self.r.mb_at(mx, my) else { return 0 };
        if m.kind.is_none() || m.kind == Some(KIND_SKIP) {
            return 0;
        }
        if m.kind == Some(KIND_INTRA_16X16) || m.kind == Some(KIND_INTRA_NXN) {
            return 0;
        }
        let cell = (gy % 4) * 4 + (gx % 4);
        m.mvd_abs[comp.min(1)][cell]
    }

    fn intra4x4_modes(&mut self, mbx: usize, mby: usize) -> Result<[u8; 16]> {
        let mut modes = [255u8; 16];
        for (blk, m) in modes.iter_mut().enumerate() {
            let (left, top) = self.r.intra4x4_neighbours(mbx, mby, blk);
            let pred = match (left, top) {
                (Some(a), Some(b)) => a.min(b),
                _ => 2,
            };
            let flag = self.decision(68)?;
            let (mode, raw) = if flag == 1 {
                (pred, 255u8)
            } else {
                let b0 = self.decision(69)?;
                let b1 = self.decision(69)?;
                let b2 = self.decision(69)?;
                // Three bits, so the value is 0..=7.
                let rem = u8::try_from((b2 << 2) | (b1 << 1) | b0).expect("three bits fit a byte");
                (if rem < pred { rem } else { rem + 1 }, rem)
            };
            self.r.set_pred4x4(mbx, mby, blk, mode);
            *m = raw;
        }
        Ok(modes)
    }

    fn chroma_pred_mode(&mut self, mbx: usize, mby: usize) -> Result<u32> {
        let mut inc = 0usize;
        for m in [
            if mbx > 0 { self.r.mb_at(mbx - 1, mby) } else { None },
            if mby > 0 { self.r.mb_at(mbx, mby - 1) } else { None },
        ] {
            if let Some(m) = m
                && m.kind.is_some() && m.chroma_pred != 0 {
                    inc += 1;
                }
        }
        if self.decision(64 + inc)? == 0 {
            return Ok(0);
        }
        if self.decision(67)? == 0 {
            return Ok(1);
        }
        if self.decision(67)? == 0 {
            return Ok(2);
        }
        Ok(3)
    }

    /// 7.3.5.3.2 and 7.3.5.3.3: every luma block the pattern codes carries a
    /// residual block, and the chroma DC blocks of both components come before
    /// any chroma AC block.
    fn residuals(&mut self, mbx: usize, mby: usize, intra: bool, i16x16: bool, luma_cbp: u32, chroma_cbp: u32) -> Result<Residuals> {
        let mut res = Residuals::zero();
        if i16x16 {
            let inc = self.r.cbf_inc(CAT_LUMA_DC, mbx, mby, 0, 0, intra);
            let (c, coded) = self.r.residual_block(CAT_LUMA_DC, 0, 15, 16, inc)?;
            res.set_luma_dc_scan(&c);
            self.r.set_dc(mbx, mby, 0, coded);
        }
        for blk in 0..16usize {
            if (luma_cbp >> (blk / 4)) & 1 == 0 {
                continue;
            }
            let (cat, start, end, max) = if i16x16 {
                (CAT_LUMA_AC, 0usize, 14usize, 15usize)
            } else {
                (CAT_LUMA_4X4, 0, 15, 16)
            };
            let inc = self.r.cbf_inc(cat, mbx, mby, blk, 0, intra);
            let (c, any) = self.r.residual_block(cat, start, end, max, inc)?;
            if i16x16 {
                res.set_luma_ac_scan(blk, &c);
            } else {
                res.set_luma_4x4_scan(blk, &c);
            }
            self.r.set_luma_cbf(mbx, mby, blk, any);
        }
        if chroma_cbp > 0 {
            for plane in 0..2usize {
                let inc = self.r.cbf_inc(CAT_CHROMA_DC, mbx, mby, 0, plane, intra);
                let (c, coded) = self.r.residual_block(CAT_CHROMA_DC, 0, 3, 4, inc)?;
                res.set_chroma_dc(plane, &c);
                self.r.set_dc(mbx, mby, 1 + plane, coded);
            }
        }
        if chroma_cbp == 2 {
            for plane in 0..2usize {
                for blk in 0..4usize {
                    let inc = self.r.cbf_inc(CAT_CHROMA_AC, mbx, mby, blk, plane, intra);
                    let (c, any) = self.r.residual_block(CAT_CHROMA_AC, 0, 14, 15, inc)?;
                    res.set_chroma_ac_scan(plane, blk, &c);
                    self.r.set_chroma_cbf(plane, mbx, mby, blk, any);
                }
            }
        }
        Ok(res)
    }

    fn parse_mb(&mut self, addr: usize) -> Result<PMb> {
        let (mbx, mby) = (addr % self.r.width_mbs, addr / self.r.width_mbs);
        if self.decision(SKIP_OFF + self.r.skip_inc(mbx, mby, KIND_SKIP))? == 1 {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(KIND_SKIP);
            st.luma_cbp = 0;
            st.chroma_cbp = 0;
            st.chroma_pred = 0;
            st.qp_delta = 0;
            st.dc = [false; 3];
            st.mvd_abs = [[0; 16]; 2];
            return Ok(PMb::skipped());
        }
        if self.decision(MB_TYPE_OFF)? == 1 {
            self.parse_intra(addr, mbx, mby)
        } else {
            self.parse_inter(addr, mbx, mby)
        }
    }

    /// The intra suffix of a P macroblock type is Table 9-26 indexed by
    /// mb_type - 5, read at the suffix's own context offset (17) rather than
    /// the prefix's (14). Its first bin is the one that separates Intra_4x4
    /// from Intra_16x16, and the terminate bin after it marks I_PCM.
    fn parse_intra(&mut self, addr: usize, mbx: usize, mby: usize) -> Result<PMb> {
        let i4x4 = self.decision(17)? == 0;
        let (luma_cbp, chroma_cbp, pred_mode) = if i4x4 {
            (0u32, 0u32, 0u32)
        } else {
            // Table 9-26: the terminate bin that marks I_PCM comes after the
            // bin that chose Intra_16x16, so it is read only on that branch.
            // Reading it for an Intra_4x4 macroblock reads a bin the encoder
            // never wrote, and every bin after it comes out of the wrong
            // arithmetic state - which is why a single Intra_4x4 macroblock in
            // a P slice used to take the rest of the slice with it.
            if self.terminate()? {
                return err("h264 cabac: an I_PCM macroblock inside a P slice is not read by this build");
            }
            let luma = self.decision(18)? * 15;
            let chroma = if self.decision(19)? == 1 { 1 + self.decision(19)? } else { 0 };
            let mode = (self.decision(20)? << 1) | self.decision(20)?;
            (luma, chroma, mode)
        };
        let modes = if i4x4 { self.intra4x4_modes(mbx, mby)? } else { [255u8; 16] };
        let chroma_pred = self.chroma_pred_mode(mbx, mby)?;
        let (luma_cbp, chroma_cbp) = if i4x4 {
            let mut cbp = 0u32;
            let mut decoded = 0u32;
            for bin in 0..4 {
                let inc = self.cbp_luma_inc(mbx, mby, bin, decoded);
                let bit = self.decision(73 + inc)?;
                if bit == 1 {
                    cbp |= 1 << bin;
                }
                decoded = (decoded << 1) | bit;
            }
            let chroma = if self.decision(77 + self.cbp_chroma_inc(mbx, mby, 0))? == 1 {
                1 + self.decision(77 + 4 + self.cbp_chroma_inc(mbx, mby, 1))?
            } else {
                0
            };
            (cbp, chroma)
        } else {
            (luma_cbp, chroma_cbp)
        };
        let qp_delta = if !i4x4 || luma_cbp != 0 || chroma_cbp != 0 {
            self.se(self.qp_delta_inc(addr))?
        } else {
            0
        };
        let residuals = self.residuals(mbx, mby, true, !i4x4, luma_cbp, chroma_cbp)?;
        {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(if i4x4 { KIND_INTRA_NXN } else { KIND_INTRA_16X16 });
            st.luma_cbp = luma_cbp;
            st.chroma_cbp = chroma_cbp;
            st.chroma_pred = chroma_pred;
            st.qp_delta = qp_delta;
            st.mvd_abs = [[0; 16]; 2];
        }
        Ok(PMb {
            kind: if i4x4 { Kind::Intra4x4 } else { Kind::Intra16x16 },
            partition: PPartition::P16x16,
            sub_types: Vec::new(),
            mvd: Vec::new(),
            ref_idx: Vec::new(),
            pred_mode,
            chroma_pred,
            luma_cbp,
            chroma_cbp,
            qp_delta,
            modes,
            residuals,
        })
    }

    fn parse_inter(&mut self, addr: usize, mbx: usize, mby: usize) -> Result<PMb> {
        let b1 = self.decision(15)?;
        let b2 = self.decision(if b1 == 1 { 17 } else { 16 })?;
        let partition = match (b1, b2) {
            (0, 0) => PPartition::P16x16,
            (0, 1) => PPartition::P8x8,
            (1, 1) => PPartition::P16x8,
            (1, 0) => PPartition::P8x16,
            _ => return err("h264 cabac: a P macroblock type fell outside Table 9-27"),
        };
        let mut sub_types: Vec<u8> = Vec::new();
        if partition == PPartition::P8x8 {
            // Table 9-28 at its own context offset (21): one bin for an 8x8
            // sub-macroblock, and three bins for the three shapes that split it.
            for _ in 0..4 {
                let st = if self.decision(21)? == 1 {
                    0u8
                } else if self.decision(22)? == 0 {
                    1
                } else if self.decision(23)? == 1 {
                    2
                } else {
                    3
                };
                sub_types.push(st);
            }
        }
        if self.num_ref > 1 {
            return err("h264 cabac: a P slice with more than one active reference picture is not read by this build");
        }
        let cells = super::mb::partition_rects(partition, &sub_types)?;
        let mut mvd = Vec::with_capacity(cells.len());
        let mut ref_idx = Vec::with_capacity(cells.len());
        // 9.3.3.1.1.7: a partition after the first in a macroblock takes its
        // mvd context from the partition decoded immediately beside it, whose
        // |mvd| is already known to the parser. That only works if each
        // partition is published into the macroblock state as it is read.
        // Publishing them all after the residuals left every later partition
        // reading a neighbour of zero, and a zero neighbour where the spec says
        // one is a context index one too low - which consumes the wrong number
        // of bins and desynchronises the slice a few fields later, never here.
        {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(KIND_INTER);
            st.mvd_abs = [[0; 16]; 2];
        }
        for p in 0..cells.len() {
            ref_idx.push(0u32);
            let inc = self.mvd_inc(mbx, mby, &cells, p, 0);
            let dx = self.mvd(MVD_X_OFF, inc)?;
            let inc = self.mvd_inc(mbx, mby, &cells, p, 1);
            let dy = self.mvd(MVD_Y_OFF, inc)?;
            mvd.push((dx, dy));
            let cell = &cells[p];
            let st = &mut self.r.mbs[addr];
            for y in 0..cell.down {
                for x in 0..cell.across {
                    let i = (cell.y + y) * 4 + cell.x + x;
                    sigha_base::law!(halfmb, "the write is loop-carried and comes after the call");
                    st.mvd_abs[0][i] = dx.unsigned_abs();
                    st.mvd_abs[1][i] = dy.unsigned_abs();
                }
            }
        }

        let mut luma_cbp = 0u32;
        let mut decoded = 0u32;
        for bin in 0..4 {
            let inc = self.cbp_luma_inc(mbx, mby, bin, decoded);
            let bit = self.decision(73 + inc)?;
            if bit == 1 {
                luma_cbp |= 1 << bin;
            }
            decoded = (decoded << 1) | bit;
        }
        let chroma_cbp = if self.decision(77 + self.cbp_chroma_inc(mbx, mby, 0))? == 1 {
            1 + self.decision(77 + 4 + self.cbp_chroma_inc(mbx, mby, 1))?
        } else {
            0
        };
        let qp_delta = if luma_cbp != 0 || chroma_cbp != 0 {
            self.se(self.qp_delta_inc(addr))?
        } else {
            0
        };
        let residuals = self.residuals(mbx, mby, false, false, luma_cbp, chroma_cbp)?;

        {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(KIND_INTER);
            st.luma_cbp = luma_cbp;
            st.chroma_cbp = chroma_cbp;
            st.chroma_pred = 0;
            st.qp_delta = qp_delta;
        }

        Ok(PMb {
            kind: Kind::Inter,
            partition,
            sub_types,
            mvd,
            ref_idx,
            pred_mode: 0,
            chroma_pred: 0,
            luma_cbp,
            chroma_cbp,
            qp_delta,
            modes: [255; 16],
            residuals,
        })
    }

    /// Reads the macroblocks of one slice. The slice ends where the encoder's
    /// end_of_slice_flag says it does, and the count is checked against the
    /// number the picture's slice boundaries declare: a reader that stops early
    /// or late is a reader that misread a bin, and that is worth saying out
    /// loud rather than reconstructing from.
    pub fn decode_slice(&mut self, first_mb: usize, count: usize) -> Result<Vec<PMb>> {
        let total = self.r.width_mbs * self.r.height_mbs;
        let mut addr = first_mb;
        let mut out = Vec::new();
        loop {
            if addr >= total {
                return Err(MediaError(format!(
                    "h264 cabac: the slice has more macroblocks than the picture holds ({total})"
                )));
            }
            let mb = match self.parse_mb(addr) {
                Ok(m) => m,
                Err(e) => {
                    return Err(MediaError(format!(
                        "{} (macroblock {} at bit {})",
                        e,
                        addr,
                        self.r.tell()
                    )))
                }
            };
            out.push(mb);
            addr += 1;
            if self.terminate()? {
                break;
            }
            if out.len() > count {
                return Err(MediaError(format!(
                    "h264 cabac: the slice declares {count} macroblock(s) and its end_of_slice_flag has not come after {}",
                    out.len()
                )));
            }
        }
        if out.len() != count {
            return Err(MediaError(format!(
                "h264 cabac: the slice declares {count} macroblock(s) and the end_of_slice_flag came after {}",
                out.len()
            )));
        }
        Ok(out)
    }

    pub fn tell(&self) -> usize {
        self.r.tell()
    }
}
