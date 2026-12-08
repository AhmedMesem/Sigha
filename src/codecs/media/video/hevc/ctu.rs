












use super::cabac::{
    Cabac, B_CBF_CB_CR, B_CBF_LUMA, B_CU_TRANSQUANT, B_PART_MODE,
    B_PREV_INTRA_LUMA_PRED, B_SPLIT_CU, B_SPLIT_TRANSFORM,
};
use super::frame::Frame;
use super::intra::{Flags, Neighbours, INTRA_DC, INTRA_PLANAR};
use super::residual::{self, Params as ResParams};
use super::scan::ScanIdx;
use super::transform;
use crate::codecs::media::util::{err, Result};


fn chroma_qp(qpi: i32) -> i32 {
    const TABLE: [i32; 22] = [
        29, 30, 31, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37,
    ];
    if qpi < 30 {
        qpi
    } else if qpi <= 43 {
        TABLE[(qpi - 30) as usize]
    } else {
        qpi - 6
    }
}


#[derive(Clone, Debug)]
pub struct Config {
    pub width: usize,
    pub height: usize,
    pub log2_ctb: usize,
    pub log2_min_cb: usize,
    pub log2_min_tb: usize,
    pub log2_max_tb: usize,
    pub max_hierarchy_depth_intra: usize,
    pub bit_depth: u32,
    pub qp: i32,
    pub cb_qp_offset: i32,
    pub cr_qp_offset: i32,
    pub sign_data_hiding: bool,
    pub transform_skip_enabled: bool,
    pub log2_max_transform_skip: usize,
    pub transquant_bypass: bool,
    pub pcm_enabled: bool,
    pub cu_qp_delta_enabled: bool,
    
    
    
    
    
    pub final_shift: bool,
    pub flags: Flags,
}

struct Walk<'a> {
    cfg: &'a Config,
    frame: &'a mut Frame,
    grid_w: usize,
    
    ct_depth: Vec<u8>,
    
    intra_mode: Vec<u8>,
    
    
    by_mpm: u64,
    by_rem: u64,
    by_chroma: u64,
}

impl<'a> Walk<'a> {
    fn new(cfg: &'a Config, frame: &'a mut Frame) -> Self {
        let grid_w = (cfg.width + 3) / 4;
        let grid_h = (cfg.height + 3) / 4;
        Walk {
            cfg,
            frame,
            grid_w,
            ct_depth: vec![0; grid_w * grid_h],
            intra_mode: vec![u8::MAX; grid_w * grid_h],
            by_mpm: 0,
            by_rem: 0,
            by_chroma: 0,
        }
    }

    fn cell(&self, x: usize, y: usize) -> usize {
        (y / 4) * self.grid_w + (x / 4)
    }

    
    fn split_cu_ctx(&self, x0: usize, y0: usize, cqt_depth: usize) -> usize {
        let mut ctx = 0;
        if x0 > 0 {
            let d = self.ct_depth[self.cell(x0 - 1, y0)] as usize;
            if d > cqt_depth {
                ctx += 1;
            }
        }
        if y0 > 0 {
            let d = self.ct_depth[self.cell(x0, y0 - 1)] as usize;
            if d > cqt_depth {
                ctx += 1;
            }
        }
        ctx
    }

    fn decode_picture(&mut self, cabac: &mut Cabac) -> Result<()> {
        let ctb = 1usize << self.cfg.log2_ctb;
        let mut y0 = 0;
        while y0 < self.cfg.height {
            let mut x0 = 0;
            while x0 < self.cfg.width {
                self.decode_quadtree(cabac, x0, y0, self.cfg.log2_ctb, 0)?;
                x0 += ctb;
            }
            y0 += ctb;
        }
        if std::env::var("HEVC_TRACE").is_ok() {
            eprintln!(
                "bypass breakdown: total={} mpm_idx={} rem_intra_luma_pred_mode={} intra_chroma_pred_mode={} signs_and_other={}",
                cabac.bypass_bins,
                self.by_mpm,
                self.by_rem,
                self.by_chroma,
                cabac.bypass_bins - self.by_mpm - self.by_rem - self.by_chroma
            );
        }
        Ok(())
    }

    fn decode_quadtree(
        &mut self,
        cabac: &mut Cabac,
        x0: usize,
        y0: usize,
        log2_cb: usize,
        cqt_depth: usize,
    ) -> Result<()> {
        let size = 1usize << log2_cb;
        let mut split = false;
        if x0 + size <= self.cfg.width
            && y0 + size <= self.cfg.height
            && log2_cb > self.cfg.log2_min_cb
        {
            let ctx = self.split_cu_ctx(x0, y0, cqt_depth);
            if std::env::var("HEVC_FORCE_NOSPLIT").is_ok() && cqt_depth == 0 {
                
                
                let _ = cabac.decision(B_SPLIT_CU + ctx);
                split = false;
            } else {
                split = cabac.decision(B_SPLIT_CU + ctx) == 1;
            }
        }
        if split {
            let half = size / 2;
            self.decode_quadtree(cabac, x0, y0, log2_cb - 1, cqt_depth + 1)?;
            if x0 + half < self.cfg.width {
                self.decode_quadtree(cabac, x0 + half, y0, log2_cb - 1, cqt_depth + 1)?;
            }
            if y0 + half < self.cfg.height {
                self.decode_quadtree(cabac, x0, y0 + half, log2_cb - 1, cqt_depth + 1)?;
            }
            if x0 + half < self.cfg.width && y0 + half < self.cfg.height {
                self.decode_quadtree(cabac, x0 + half, y0 + half, log2_cb - 1, cqt_depth + 1)?;
            }
        } else {
            for yy in y0..(y0 + size).min(self.cfg.height) {
                for xx in x0..(x0 + size).min(self.cfg.width) {
                    let c = self.cell(xx, yy);
                    self.ct_depth[c] = cqt_depth as u8;
                }
            }
            self.decode_coding_unit(cabac, x0, y0, log2_cb)?;
        }
        Ok(())
    }

    fn decode_coding_unit(
        &mut self,
        cabac: &mut Cabac,
        x0: usize,
        y0: usize,
        log2_cb: usize,
    ) -> Result<()> {
        if self.cfg.transquant_bypass && cabac.decision(B_CU_TRANSQUANT) == 1 {
            return err("hevc: cu_transquant_bypass_flag is not supported");
        }
        let n_cb = 1usize << log2_cb;
        
        let mut n_pb = 1usize;
        if log2_cb == self.cfg.log2_min_cb {
            let two_n_by_two_n = cabac.decision(B_PART_MODE) == 1;
            if !two_n_by_two_n {
                n_pb = 2;
            }
        }
        if self.cfg.pcm_enabled {
            
            
            
            
            return err("hevc: pcm_enabled_flag is set and PCM is not supported");
        }
        let pb_offset = n_cb / n_pb;
        let mut modes = vec![0u32; n_pb * n_pb];
        for j in 0..n_pb {
            for i in 0..n_pb {
                let px = x0 + i * pb_offset;
                let py = y0 + j * pb_offset;
                let prev = cabac.decision(B_PREV_INTRA_LUMA_PRED) == 1;
                let mpm = self.mpm_list(px, py);
                let bypass_before = cabac.bypass_bins;
                let mode = if prev {
                    let idx = decode_mpm_idx(cabac)? as usize;
                    mpm[idx]
                } else {
                    let rem = cabac.bypass_bits(5);
                    let mut sorted = mpm;
                    sorted.sort_unstable();
                    let mut mode = rem;
                    for cand in sorted.iter() {
                        if mode >= *cand {
                            mode += 1;
                        }
                    }
                    mode
                };
                let spent = cabac.bypass_bins - bypass_before;
                if prev {
                    self.by_mpm += spent;
                } else {
                    self.by_rem += spent;
                }
                modes[j * n_pb + i] = mode;
                for yy in py..(py + pb_offset).min(self.cfg.height) {
                    for xx in px..(px + pb_offset).min(self.cfg.width) {
                        let c = self.cell(xx, yy);
                        self.intra_mode[c] = mode as u8;
                    }
                }
            }
        }
        let chroma_before = cabac.bypass_bins;
        let chroma_mode = decode_intra_chroma_mode(cabac, modes[0])?;
        self.by_chroma += cabac.bypass_bins - chroma_before;
        let intra_split = if n_pb == 2 { 1 } else { 0 };
        let max_depth = self.cfg.max_hierarchy_depth_intra + intra_split;
        let mut cbf = Cbf::default();
        self.transform_tree(
            cabac,
            x0,
            y0,
            x0,
            y0,
            log2_cb,
            0,
            max_depth,
            modes[0],
            chroma_mode,
            &mut cbf,
        )
    }

    
    fn mpm_list(&self, x: usize, y: usize) -> [u32; 3] {
        let mut cand_a = INTRA_DC;
        if x > 0 {
            let m = self.intra_mode[self.cell(x - 1, y)];
            if m != u8::MAX {
                cand_a = m as u32;
            }
        }
        let mut cand_b = INTRA_DC;
        let ctb = 1usize << self.cfg.log2_ctb;
        let ctu_top = (y >> self.cfg.log2_ctb) << self.cfg.log2_ctb;
        if y > 0 && (y - 1) >= ctu_top {
            let m = self.intra_mode[self.cell(x, y - 1)];
            if m != u8::MAX {
                cand_b = m as u32;
            }
        }
        let _ = ctb;
        if cand_a == cand_b {
            if cand_a < 2 {
                [INTRA_PLANAR, INTRA_DC, 26]
            } else {
                [
                    cand_a,
                    2 + ((cand_a + 29) % 32),
                    2 + ((cand_a + 31) % 32),
                ]
            }
        } else {
            let third = if cand_a != INTRA_PLANAR && cand_b != INTRA_PLANAR {
                INTRA_PLANAR
            } else if cand_a != INTRA_DC && cand_b != INTRA_DC {
                INTRA_DC
            } else {
                26
            };
            [cand_a, cand_b, third]
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn transform_tree(
        &mut self,
        cabac: &mut Cabac,
        x0: usize,
        y0: usize,
        x_base: usize,
        y_base: usize,
        log2_tb: usize,
        trafo_depth: usize,
        max_depth: usize,
        luma_mode: u32,
        chroma_mode: u32,
        cbf: &mut Cbf,
    ) -> Result<()> {
        let mut split = false;
        if log2_tb <= self.cfg.log2_max_tb
            && log2_tb > self.cfg.log2_min_tb
            && trafo_depth < max_depth
            && !(max_depth > self.cfg.max_hierarchy_depth_intra && trafo_depth == 0)
        {
            split = cabac.decision(B_SPLIT_TRANSFORM + trafo_depth.min(2)) == 1;
        }
        if log2_tb > 2 {
            if trafo_depth == 0 || cbf.cb[trafo_depth - 1] {
                cbf.cb[trafo_depth] = cabac.decision(B_CBF_CB_CR + trafo_depth.min(4)) == 1;
            }
            if trafo_depth == 0 || cbf.cr[trafo_depth - 1] {
                cbf.cr[trafo_depth] = cabac.decision(B_CBF_CB_CR + trafo_depth.min(4)) == 1;
            }
        }
        if split {
            let half = 1usize << (log2_tb - 1);
            let children = [
                (x0, y0),
                (x0 + half, y0),
                (x0, y0 + half),
                (x0 + half, y0 + half),
            ];
            for (blk, (cx, cy)) in children.iter().enumerate() {
                self.transform_tree(
                    cabac,
                    *cx,
                    *cy,
                    x0,
                    y0,
                    log2_tb - 1,
                    trafo_depth + 1,
                    max_depth,
                    luma_mode,
                    chroma_mode,
                    cbf,
                )?;
                let _ = blk;
            }
        } else {
            cbf.luma[trafo_depth] = cabac.decision(B_CBF_LUMA + trafo_depth.min(1)) == 1;
            self.transform_unit(
                cabac,
                x0,
                y0,
                x_base,
                y_base,
                log2_tb,
                trafo_depth,
                luma_mode,
                chroma_mode,
                cbf,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn transform_unit(
        &mut self,
        cabac: &mut Cabac,
        x0: usize,
        y0: usize,
        x_base: usize,
        y_base: usize,
        log2_tb: usize,
        trafo_depth: usize,
        luma_mode: u32,
        chroma_mode: u32,
        cbf: &mut Cbf,
    ) -> Result<()> {
        let log2_tb_c = (log2_tb - 1).max(2);
        let cbf_depth_c = if log2_tb == 2 {
            trafo_depth.saturating_sub(1)
        } else {
            trafo_depth
        };
        let (xc, yc) = if log2_tb == 2 {
            (x_base, y_base)
        } else {
            (x0, y0)
        };
        let cbf_luma = cbf.luma[trafo_depth];
        let cbf_chroma = cbf.cb.get(cbf_depth_c).copied().unwrap_or(false)
            || cbf.cr.get(cbf_depth_c).copied().unwrap_or(false);
        if !cbf_luma && !cbf_chroma {
            return Ok(());
        }
        if self.cfg.cu_qp_delta_enabled && log2_tb >= 3 {
            
            
            return err("hevc: cu_qp_delta_enabled_flag is not supported");
        }
        let qp = self.cfg.qp;
        if cbf_luma {
            self.decode_block(cabac, x0, y0, log2_tb, 0, luma_mode, qp)?;
        }
        if log2_tb > 2 {
            if cbf.cb.get(trafo_depth).copied().unwrap_or(false) {
                self.decode_block(
                    cabac,
                    x0 / 2,
                    y0 / 2,
                    log2_tb_c,
                    1,
                    chroma_mode,
                    chroma_qp(qp + self.cfg.cb_qp_offset),
                )?;
            }
            if cbf.cr.get(trafo_depth).copied().unwrap_or(false) {
                self.decode_block(
                    cabac,
                    x0 / 2,
                    y0 / 2,
                    log2_tb_c,
                    2,
                    chroma_mode,
                    chroma_qp(qp + self.cfg.cr_qp_offset),
                )?;
            }
        } else if trafo_depth > 0 {
            
            
            if cbf.cb.get(cbf_depth_c).copied().unwrap_or(false) {
                self.decode_block(
                    cabac,
                    xc / 2,
                    yc / 2,
                    log2_tb_c.max(2),
                    1,
                    chroma_mode,
                    chroma_qp(qp + self.cfg.cb_qp_offset),
                )?;
                cbf.cb[cbf_depth_c] = false;
            }
            if cbf.cr.get(cbf_depth_c).copied().unwrap_or(false) {
                self.decode_block(
                    cabac,
                    xc / 2,
                    yc / 2,
                    log2_tb_c.max(2),
                    2,
                    chroma_mode,
                    chroma_qp(qp + self.cfg.cr_qp_offset),
                )?;
                cbf.cr[cbf_depth_c] = false;
            }
        }
        Ok(())
    }

    
    
    fn decode_block(
        &mut self,
        cabac: &mut Cabac,
        x0: usize,
        y0: usize,
        log2_tb: usize,
        c_idx: usize,
        mode: u32,
        qp: i32,
    ) -> Result<()> {
        let scan_idx = if c_idx == 0 {
            if (6..=14).contains(&mode) {
                ScanIdx::Vertical
            } else if (22..=30).contains(&mode) {
                ScanIdx::Horizontal
            } else {
                ScanIdx::Diagonal
            }
        } else {
            ScanIdx::Diagonal
        };
        let p = ResParams {
            c_idx,
            log2_size: log2_tb,
            scan_idx,
            transform_skip_enabled: self.cfg.transform_skip_enabled,
            log2_max_transform_skip_size: self.cfg.log2_max_transform_skip,
            sign_data_hiding_enabled: self.cfg.sign_data_hiding,
            persistent_rice_adaptation: false,
            cu_transquant_bypass: false,
            is_inter: false,
        };
        let block = residual::decode(cabac, &p)?;
        if std::env::var("HEVC_TRACE").is_ok() {
            eprintln!(
                "block ({},{}) n={} cIdx={} levels={:?}",
                x0,
                y0,
                n_of(log2_tb),
                c_idx,
                &block.levels[..]
            );
        }
        if block.transform_skip {
            return err("hevc: transform_skip_flag is set and transform skip is not supported");
        }
        let n = 1usize << log2_tb;
        let dq = transform::dequant(&block.levels, n, qp, self.cfg.bit_depth)?;
        let dst = log2_tb == 2 && c_idx == 0;
        let res = if self.cfg.final_shift {
            transform::inverse_2d_with_final_shift(&dq, n, dst)
        } else {
            transform::inverse_2d(&dq, n, dst)
        };
        self.add_residual(x0, y0, n, c_idx, mode, &res)
    }

    fn add_residual(
        &mut self,
        x0: usize,
        y0: usize,
        n: usize,
        c_idx: usize,
        mode: u32,
        res: &[i32],
    ) -> Result<()> {
        let mut nb = Neighbours::new(n);
        let (pw, ph) = match c_idx {
            0 => (self.frame.y.width, self.frame.y.height),
            _ => (self.frame.u.width, self.frame.u.height),
        };
        for y in 0..2 * n {
            let sy = y0 as isize + y as isize - 1;
            if sy >= 0 && (sy as usize) < ph {
                if x0 > 0 {
                    nb.left[y + 1] = self.sample(x0 - 1, sy as usize, c_idx) as i32;
                    nb.left_available[y + 1] = true;
                }
            }
        }
        for x in 0..2 * n {
            let sx = x0 as isize + x as isize - 1;
            if sx >= 0 && (sx as usize) < pw {
                if y0 > 0 {
                    nb.top[x + 1] = self.sample(sx as usize, y0 - 1, c_idx) as i32;
                    nb.top_available[x + 1] = true;
                }
            }
        }
        nb.substitute(n, self.cfg.bit_depth);
        let filtered = nb.filter(n, mode, c_idx, self.cfg.bit_depth, self.cfg.flags);
        let pred = filtered.predict(n, mode, c_idx, self.cfg.bit_depth, self.cfg.flags)?;
        if std::env::var("HEVC_TRACE").is_ok() {
            eprintln!(
                "TU ({},{}) n={} cIdx={} mode={} pred={:?} res={:?}",
                x0,
                y0,
                n,
                c_idx,
                mode,
                &pred[..n.min(8)],
                &res[..n.min(8)]
            );
        }
        let max = (1i32 << self.cfg.bit_depth) - 1;
        for y in 0..n {
            for x in 0..n {
                let v = (pred[y * n + x] + res[y * n + x]).clamp(0, max) as u8;
                self.put(x0 + x, y0 + y, c_idx, v);
            }
        }
        Ok(())
    }

    fn sample(&self, x: usize, y: usize, c_idx: usize) -> u8 {
        match c_idx {
            0 => self.frame.y.at(x, y),
            1 => self.frame.u.at(x, y),
            _ => self.frame.v.at(x, y),
        }
    }

    fn put(&mut self, x: usize, y: usize, c_idx: usize, v: u8) {
        match c_idx {
            0 => self.frame.y.put(x, y, v),
            1 => self.frame.u.put(x, y, v),
            _ => self.frame.v.put(x, y, v),
        }
    }
}

fn n_of(log2_tb: usize) -> usize {
    1usize << log2_tb
}

#[derive(Default)]
struct Cbf {
    luma: [bool; 4],
    cb: [bool; 4],
    cr: [bool; 4],
}


fn decode_mpm_idx(cabac: &mut Cabac) -> Result<u32> {
    let mut v = 0u32;
    while v < 2 {
        if cabac.bypass() == 1 {
            v += 1;
        } else {
            break;
        }
    }
    Ok(v)
}


fn decode_intra_chroma_mode(cabac: &mut Cabac, luma: u32) -> Result<u32> {
    let first = cabac.bypass();
    let idx = if first == 0 {
        
        4u32
    } else {
        cabac.bypass_bits(2)
    };
    let mode_idx = match (idx, luma) {
        (0, 0) => 34,
        (0, _) => 0,
        (1, 26) => 34,
        (1, _) => 26,
        (2, 10) => 34,
        (2, _) => 10,
        (3, 1) => 34,
        (3, _) => 1,
        (4, x) => x,
        _ => return err("hevc: intra_chroma_pred_mode is outside 0..=4"),
    };
    Ok(mode_idx)
}


pub fn decode_i_picture(cabac: &mut Cabac, cfg: &Config, frame: &mut Frame) -> Result<()> {
    let mut walk = Walk::new(cfg, frame);
    walk.decode_picture(cabac)
}

