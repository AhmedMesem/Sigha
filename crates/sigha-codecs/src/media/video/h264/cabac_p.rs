use super::cabac_res::{
    Reader, CAT_CHROMA_AC, CAT_CHROMA_DC, CAT_LUMA_4X4, CAT_LUMA_AC, CAT_LUMA_DC, KIND_INTER,
    KIND_INTRA_16X16, KIND_SKIP,
};
use super::nal::Rbsp;
use super::pps::Pps;
use super::slice::SliceHeader;
use super::sps::Sps;
use crate::media::util::{err, MediaError, Result};

pub const SKIP_OFF: usize = 11;
pub const MB_TYPE_OFF: usize = 14;
pub const MVD_X_OFF: usize = 40;
pub const MVD_Y_OFF: usize = 47;

#[derive(Debug, Clone)]
pub struct PMbSyntax {
    pub skip: bool,
    pub mb_type: u32,
    pub partition: u32,
    pub intra: bool,
    pub pred_mode: u32,
    pub mvd: Vec<(i32, i32)>,
    pub luma_cbp: u32,
    pub chroma_cbp: u32,
    pub chroma_pred: u32,
    pub qp_delta: i32,
    pub coeffs: u32,
}

pub struct CabacP<'a> {
    r: Reader<'a>,
    num_ref: usize,
    out: Vec<PMbSyntax>,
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
        Ok(CabacP { r: Reader::new(rbsp, sps, pps, header)?, num_ref, out: Vec::new() })
    }

    fn decision(&mut self, ctx_idx: usize) -> Result<u32> {
        self.r.decision(ctx_idx)
    }

    fn bypass(&mut self) -> Result<u32> {
        self.r.bypass()
    }

    pub fn terminate(&mut self) -> Result<bool> {
        self.r.terminate()
    }

    fn se(&mut self, inc: usize) -> Result<i32> {
        let mut value = 0u32;
        let mut i = 0usize;
        while i < 14 && self.decision(60 + if i == 0 { inc } else if i == 1 { 2 } else { 3 })? == 1 {
            value += 1;
            i += 1;
        }
        if i >= 14 {
            return err("h264 cabac: mb_qp_delta ran past 14 prefix bins");
        }
        let mapped = value;
        Ok(if mapped % 2 == 0 { -((mapped / 2) as i32) } else { (mapped / 2) as i32 + 1 })
    }

    fn mvd(&mut self, off: usize, inc: usize) -> Result<i32> {
        if self.decision(off + inc)? == 0 {
            return Ok(0);
        }
        let mag = if self.decision(off + 3)? == 0 {
            1u32
        } else {
            let mut suf = 0u32;
            let mut k = 3u32;
            loop {
                if self.bypass()? == 1 {
                    suf = suf.wrapping_add(1 << k);
                    k += 1;
                    if k > 20 {
                        return err("h264 cabac: a motion vector difference ran past 20 suffix bins");
                    }
                } else {
                    let mut v = 0u32;
                    for _ in 0..k {
                        v = (v << 1) | self.bypass()?;
                    }
                    suf = suf.wrapping_add(v);
                    break;
                }
            }
            2 + suf
        };
        let sign = self.bypass()?;
        Ok(if sign == 1 { -(mag as i32) } else { mag as i32 })
    }

    fn luma_residual(&mut self, mbx: usize, mby: usize, luma_cbp: u32, cat: usize, start: usize, end: usize, max: usize, intra: bool) -> Result<u32> {
        let mut coeffs = 0u32;
        for blk in 0..16 {
            if (luma_cbp >> (blk / 4)) & 1 == 0 {
                continue;
            }
            let inc = self.r.cbf_inc(cat, mbx, mby, blk, 0, intra);
            let (c, any) = self.r.residual_block(cat, start, end, max, inc)?;
            coeffs += c.iter().filter(|x| **x != 0).count() as u32;
            self.r.set_luma_cbf(mbx, mby, blk, any);
        }
        Ok(coeffs)
    }

    fn chroma_residual(&mut self, mbx: usize, mby: usize, chroma_cbp: u32, intra: bool) -> Result<u32> {
        let mut coeffs = 0u32;
        for plane in 0..2usize {
            if chroma_cbp == 0 {
                continue;
            }
            let inc = self.r.cbf_inc(CAT_CHROMA_DC, mbx, mby, 0, plane, intra);
            let (c, _coded) = self.r.residual_block(CAT_CHROMA_DC, 0, 3, 4, inc)?;
            coeffs += c.iter().filter(|x| **x != 0).count() as u32;
            if chroma_cbp == 2 {
                for blk in 0..4 {
                    let inc = self.r.cbf_inc(CAT_CHROMA_AC, mbx, mby, blk, plane, intra);
                    let (c, any) = self.r.residual_block(CAT_CHROMA_AC, 0, 15, 15, inc)?;
                    coeffs += c.iter().filter(|x| **x != 0).count() as u32;
                    self.r.set_chroma_cbf(plane, mbx, mby, blk, any);
                }
            }
        }
        Ok(coeffs)
    }

    pub fn parse_macroblock(&mut self, addr: usize) -> Result<PMbSyntax> {
        let start_bit = self.r.tell();
        let out = self.parse_mb_inner(addr);
        if self.r.tuning.mb_bits {
            eprintln!("  bits {start_bit}..{}", self.r.tell());
        }
        out
    }

    fn parse_mb_inner(&mut self, addr: usize) -> Result<PMbSyntax> {
        let (mbx, mby) = (addr % self.r.width_mbs, addr / self.r.width_mbs);
        if self.decision(SKIP_OFF + self.r.skip_inc(mbx, mby, KIND_SKIP))? == 1 {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(KIND_SKIP);
            st.luma_cbp = 0;
            st.chroma_cbp = 0;
            st.qp_delta = 0;
            st.mvdx = [0; 16];
            st.mvdy = [0; 16];
            return Ok(PMbSyntax {
                skip: true,
                mb_type: 0,
                partition: 0,
                intra: false,
                pred_mode: 0,
                mvd: Vec::new(),
                luma_cbp: 0,
                chroma_cbp: 0,
                chroma_pred: 0,
                qp_delta: 0,
                coeffs: 0,
            });
        }

        let b0 = self.decision(MB_TYPE_OFF)?;
        if b0 == 1 {
            if self.terminate()? {
                return err("h264 cabac: an I_PCM macroblock inside a P slice is not read by this build");
            }
            let b1 = self.decision(18)?;
            let b2 = self.decision(19)?;
            let chroma_cbp = if b2 == 1 { 1 + self.decision(19)? } else { 0 };
            let pred_mode = (self.decision(20)? << 1) | self.decision(20)?;
            let luma_cbp = if b1 == 1 { 15 } else { 0 };
            let mb_type = 5 + chroma_cbp * 8 + (if b1 == 1 { 4 } else { 0 }) + pred_mode;
            let chroma_pred = if self.decision(64)? == 0 {
                0u32
            } else if self.decision(67)? == 0 {
                1
            } else if self.decision(67)? == 0 {
                2
            } else {
                3
            };
            let qp_delta = self.se(self.r.qp_delta_inc(addr))?;
            let dc_inc = self.r.cbf_inc(CAT_LUMA_DC, mbx, mby, 0, 0, true);
            let (c, coded) = self.r.residual_block(CAT_LUMA_DC, 0, 15, 16, dc_inc)?;
            let mut coeffs = c.iter().filter(|x| **x != 0).count() as u32;
            {
                let st = &mut self.r.mbs[addr];
                st.dc[0] = coded;
                st.kind = Some(KIND_INTRA_16X16);
                st.luma_cbp = luma_cbp;
                st.chroma_cbp = chroma_cbp;
                st.chroma_pred = chroma_pred;
                st.qp_delta = qp_delta;
            }
            coeffs += self.luma_residual(mbx, mby, luma_cbp, CAT_LUMA_AC, 1, 15, 15, true)?;
            coeffs += self.chroma_residual(mbx, mby, chroma_cbp, true)?;
            return Ok(PMbSyntax {
                skip: false,
                mb_type,
                partition: 0,
                intra: true,
                pred_mode,
                mvd: Vec::new(),
                luma_cbp,
                chroma_cbp,
                chroma_pred,
                qp_delta,
                coeffs,
            });
        }

        let b1 = self.decision(15)?;
        let b2 = self.decision(if b1 != 1 { 16 } else { 17 })?;
        let (mb_type, partition) = match (b1, b2) {
            (0, 0) => (0u32, 0u32),
            (0, 1) => (3u32, 3u32),
            (1, 1) => (1u32, 1u32),
            (1, 0) => (2u32, 2u32),
            _ => return err("h264 cabac: a P macroblock type fell outside Table 9-37"),
        };
        if partition == 3 {
            return err("h264 cabac: a P_8x8 macroblock (sub_mb_type) is not read by this build");
        }
        let parts = if partition == 0 { 1usize } else { 2 };
        let mut mvd = Vec::with_capacity(parts);
        for p in 0..parts {
            if self.num_ref > 1 {
                let inc = 54 + self.r.mvd_inc(mbx, mby, p, 0);
                let _ = self.decision(inc)?;
            }
            let inc = self.r.mvd_inc(mbx, mby, p, 0);
            let dx = self.mvd(MVD_X_OFF, inc)?;
            let inc = self.r.mvd_inc(mbx, mby, p, 1);
            let dy = self.mvd(MVD_Y_OFF, inc)?;
            mvd.push((dx, dy));
        }

        let mut luma_cbp = 0u32;
        let mut decoded = 0u32;
        for bin in 0..4 {
            let inc = self.r.cbp_luma_inc(mbx, mby, bin, decoded);
            let bit = self.decision(73 + inc)?;
            if bit == 1 {
                luma_cbp |= 1 << bin;
            }
            decoded = (decoded << 1) | bit;
        }
        let chroma_cbp = if self.decision(77 + self.r.cbp_chroma_inc(mbx, mby, 0))? == 1 {
            1 + self.bypass()?
        } else {
            0
        };
        let qp_delta = if luma_cbp != 0 || chroma_cbp != 0 {
            self.se(self.r.qp_delta_inc(addr))?
        } else {
            0
        };

        {
            let st = &mut self.r.mbs[addr];
            st.kind = Some(KIND_INTER);
            st.luma_cbp = luma_cbp;
            st.chroma_cbp = chroma_cbp;
            st.chroma_pred = 0;
            st.qp_delta = qp_delta;
            st.dc = [false; 3];
            for (p, (dx, dy)) in mvd.iter().enumerate() {
                st.mvdx[p] = dx.unsigned_abs();
                st.mvdy[p] = dy.unsigned_abs();
            }
            for p in parts..16 {
                st.mvdx[p] = 0;
                st.mvdy[p] = 0;
            }
        }

        let mut coeffs = self.luma_residual(mbx, mby, luma_cbp, CAT_LUMA_4X4, 0, 15, 16, false)?;
        coeffs += self.chroma_residual(mbx, mby, chroma_cbp, false)?;
        Ok(PMbSyntax {
            skip: false,
            mb_type,
            partition,
            intra: false,
            pred_mode: 0,
            mvd,
            luma_cbp,
            chroma_cbp,
            chroma_pred: 0,
            qp_delta,
            coeffs,
        })
    }

    pub fn decode_slice(&mut self, first_mb: usize) -> Result<Vec<PMbSyntax>> {
        let total = self.r.width_mbs * self.r.height_mbs;
        let mut addr = first_mb;
        let mut out = Vec::new();
        loop {
            if addr >= total {
                return Err(MediaError(format!(
                    "h264 cabac: the slice has more macroblocks than the picture holds ({total})"
                )));
            }
            let mb = match self.parse_macroblock(addr) {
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
        }
        self.out = out.clone();
        Ok(out)
    }

    pub fn tell(&self) -> usize {
        self.r.tell()
    }
}
