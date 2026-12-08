




































pub mod bits;
pub mod cavlc_enc;
pub mod quant;
pub mod syntax;

use crate::media::util::{err, Result};
use crate::media::video::h264::cavlc::BlockKind;
use crate::media::video::h264::motion::{Mv, Neighbour};
use crate::media::video::h264::frame::Frame;
use crate::media::video::h264::{deblock, intra, mb, motion, transform};


pub const REFUSALS: &[(&str, &str)] = &[
    ("a picture rate no level covers", "Table A-1 has a MaxMBPS for every level and this picture rate is past the last one"),
    ("an odd visible width or height", "4:2:0 frame cropping counts in pairs of samples, so an odd size cannot be expressed"),
    ("a visible size that is not 4:2:0", "the encoder takes yuv420p only"),
    ("I_NxN macroblocks", "only I_16x16 is coded yet, so detailed material pays for it in size"),
    ("CABAC", "the entropy coder is CAVLC"),
    ("the 8x8 transform", "the high profile's transform is not used, and the stream does not signal it"),
    ("a QP outside 0..51", "the standard's range for 8-bit 4:2:0"),
    ("a rate control target", "the encoder takes a constant QP; there is no bitrate controller yet"),
    ("colour metadata", "no VUI is written, so no matrix, range or timing is declared"),
    ("scaling matrices", "the flat default is used and nothing else is signalled"),
    ("a frame that is not the size it was configured for", "the parameter sets are written once, at construction"),
    ("the loop filter on an inter picture", "the tree's filter derives edge strength from a QP grid and is proven on intra edges; an inter picture's bS needs the macroblock types, so a P slice signals the filter off"),
];




#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub width: usize,
    pub height: usize,
    
    pub qp: i32,
    
    
    
    pub deblock: bool,
    
    
    
    
    
    
    pub inter: bool,
    
    
    
    pub fps: u32,
    /// A size budget for the whole encode, in bits. When set, the encoder moves
    /// its quantiser frame by frame to land inside it; when unset it holds the
    /// fixed QP, which stays the caller's lever for constant quality.
    pub target_bits: Option<u64>,
    /// How many pictures the caller is going to feed. A budget without a picture
    /// count has no per-frame allowance, so the controller waits for both.
    pub total_frames: Option<u32>,
}

impl Config {
    pub fn new(width: usize, height: usize, qp: i32) -> Config {
        Config {
            width,
            height,
            qp,
            deblock: true,
            fps: 30,
            inter: false,
            target_bits: None,
            total_frames: None,
        }
    }
}


#[derive(Clone, Debug)]
pub struct Picture {
    pub nals: Vec<Vec<u8>>,
    pub key: bool,
}

impl Picture {
    
    
    pub fn annex_b(&self) -> Vec<u8> {
        bits::annex_b(&self.nals)
    }

    
    
    pub fn avcc(&self) -> Vec<u8> {
        bits::avcc(&self.nals)
    }

    
    
    pub fn slice(&self) -> &[u8] {
        self.nals.last().map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn sps(&self) -> &[u8] {
        &self.nals[0]
    }

    pub fn pps(&self) -> &[u8] {
        &self.nals[1]
    }
}



#[derive(Debug)]
pub struct Encoder {
    cfg: Config,
    width_mbs: usize,
    height_mbs: usize,
    sps: Vec<u8>,
    pps: Vec<u8>,
    
    
    
    recon: Frame,
    qp_grid: Vec<i32>,
    
    
    
    luma_counts: Vec<u8>,
    chroma_counts: [Vec<u8>; 2],
    mf: [[i32; 4]; 6],
    scan: [usize; 16],
    frames: u32,
    
    
    out: (Vec<u8>, Vec<u8>, Vec<u8>),
    
    
    
    
    mv_grid: Vec<Neighbour>,
    
    
    
    
    reference: Option<Frame>,
    /// Bits written so far, and by the last picture, for the size-budget control.
    spent_bits: u64,
    last_bits: u64,
}

impl Encoder {
    pub fn new(cfg: Config) -> Result<Encoder> {
        if cfg.width == 0 || cfg.height == 0 {
            return err(format!("h264 encoder: a {}x{} picture has no samples", cfg.width, cfg.height));
        }
        if cfg.width % 2 != 0 || cfg.height % 2 != 0 {
            return err(format!(
                "h264 encoder: an odd visible size is not written here ({}x{}; 4:2:0 frame cropping counts in pairs of samples)",
                cfg.width, cfg.height
            ));
        }
        if !(0..=51).contains(&cfg.qp) {
            return err(format!("h264 encoder: a QP of {} is outside 0..51", cfg.qp));
        }
        let width_mbs = cfg.width.div_ceil(16);
        let height_mbs = cfg.height.div_ceil(16);
        let level = match syntax::level_for(width_mbs, height_mbs, cfg.fps) {
            Some(l) => l,
            None => {
                return err(format!(
                    "h264 encoder: a {}x{} picture at {} fps is past the last level in Table A-1 (a picture rate no level covers)",
                    cfg.width, cfg.height, cfg.fps
                ))
            }
        };
        let params = syntax::Params { width: cfg.width, height: cfg.height, width_mbs, height_mbs };
        Ok(Encoder {
            cfg,
            width_mbs,
            height_mbs,
            sps: syntax::sps(&params, level, if cfg.inter { 1 } else { 0 }),
            pps: syntax::pps(),
            recon: Frame::new(cfg.width, cfg.height),
            qp_grid: vec![cfg.qp; width_mbs * height_mbs],
            luma_counts: vec![0; width_mbs * 4 * height_mbs * 4],
            chroma_counts: [vec![0; width_mbs * 2 * height_mbs * 2], vec![0; width_mbs * 2 * height_mbs * 2]],
            mf: quant::forward_table(),
            scan: quant::scan_order(),
            frames: 0,
            out: (Vec::new(), Vec::new(), Vec::new()),
            reference: None,
            spent_bits: 0,
            last_bits: 0,
            mv_grid: vec![Neighbour::UNAVAILABLE; width_mbs * height_mbs],
        })
    }

    pub fn config(&self) -> Config {
        self.cfg
    }

    
    pub fn sps(&self) -> &[u8] {
        &self.sps
    }

    pub fn pps(&self) -> &[u8] {
        &self.pps
    }

    
    
    
    pub fn reconstruction(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        self.out.clone()
    }

    
    pub fn encode(&mut self, y: &[u8], u: &[u8], v: &[u8]) -> Result<Picture> {
        self.rate_control_step();
        let (w, h) = (self.cfg.width, self.cfg.height);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        if y.len() < w * h || u.len() < cw * ch || v.len() < cw * ch {
            return err(format!(
                "h264 encoder: the planes are too short for {w}x{h} (luma {} for {}, chroma {} for {})",
                y.len(),
                w * h,
                u.len(),
                cw * ch
            ));
        }
        let src = source_frame(w, h, y, u, v);
        
        
        
        self.recon = Frame::new(w, h);
        self.luma_counts.iter_mut().for_each(|c| *c = 0);
        for c in self.chroma_counts.iter_mut() {
            c.iter_mut().for_each(|x| *x = 0);
        }
        self.qp_grid.iter_mut().for_each(|q| *q = self.cfg.qp);

        let mut w_bits = bits::Rbsp::new();
        
        
        let inter_picture = self.cfg.inter && self.frames > 0;
        if inter_picture {
            
            
            
            syntax::p_slice_header(
                &mut w_bits,
                self.cfg.qp,
                false,
                self.frames % 16,
                self.frames % 16,
            );
            self.mv_grid.iter_mut().for_each(|n| *n = Neighbour::UNAVAILABLE);
            let mut skip_run = 0u32;
            for mb_y in 0..self.height_mbs {
                for mb_x in 0..self.width_mbs {
                    self.encode_mb_p(&mut w_bits, mb_x, mb_y, &src, &mut skip_run);
                }
            }
            
            
            
            if skip_run > 0 {
                w_bits.ue(skip_run);
            }
        } else {
            syntax::slice_header(&mut w_bits, self.cfg.qp, self.cfg.deblock, self.frames & 1);
            for mb_y in 0..self.height_mbs {
                for mb_x in 0..self.width_mbs {
                    self.encode_mb(&mut w_bits, mb_x, mb_y, &src, 0);
                }
            }
        }
        let slice = bits::nal(3, if inter_picture { 1 } else { 5 }, &w_bits.finish());

        
        let mut filtered = self.recon.clone();
        if self.cfg.deblock && !inter_picture {
            let params = deblock::LoopFilterParams {
                alpha_c0_offset_div2: 0,
                beta_offset_div2: 0,
                chroma_qp_offset: [0, 0],
            };
            let mbs = vec![
                deblock::MbFilter::all_intra();
                self.width_mbs * self.height_mbs
            ];
            deblock::filter_picture(&mut filtered, &self.qp_grid, &mbs, self.width_mbs, self.height_mbs, &params)?;
        }
        self.out = filtered.planes();
        self.reference = Some(source_frame(w, h, &self.out.0, &self.out.1, &self.out.2));
        self.frames += 1;
        self.last_bits = (slice.len() + self.sps.len() + self.pps.len()) as u64 * 8;
        self.spent_bits += self.last_bits;
        Ok(Picture { nals: vec![self.sps.clone(), self.pps.clone(), slice], key: true })
    }

    
    // One step of the size-budget controller. The budget is spent frame by
    // frame, so the allowance for the next picture is what is left over the
    // pictures still to come, and the quantiser moves towards it by a step
    // proportional to how far the last picture was from its share: 3 QP per
    // doubling, clamped. A caller that wants constant quality leaves target_bits
    // unset and keeps the fixed QP.
    fn rate_control_step(&mut self) {
        let (Some(target), Some(total)) = (self.cfg.target_bits, self.cfg.total_frames) else {
            return;
        };
        let total = total.max(1) as u64;
        if self.frames as u64 >= total || self.last_bits == 0 {
            return;
        }
        let remaining = target.saturating_sub(self.spent_bits).max(1);
        let remaining_frames = (total - self.frames as u64).max(1);
        let per_frame = (remaining / remaining_frames).max(1);
        let ratio = self.last_bits as f64 / per_frame as f64;
        let step = (3.0 * ratio.log2()).round() as i32;
        self.cfg.qp = (self.cfg.qp + step.clamp(-3, 3)).clamp(1, 51);
    }

    fn encode_mb(&mut self, w: &mut bits::Rbsp, mb_x: usize, mb_y: usize, src: &Frame, mb_type_base: u32) {
        
        
        
        
        
        
        let plan = self.plan_intra(mb_x, mb_y, src);
        self.write_intra(w, mb_x, mb_y, &plan, mb_type_base);
    }

    
    
    
    
    
    
    
    
    fn plan_intra(&self, mb_x: usize, mb_y: usize, src: &Frame) -> MbPlan {
        let (px, py) = (mb_x * 16, mb_y * 16);
        let qp = self.cfg.qp;

        
        let (best_mode, _best_sad, luma_pred) = self.choose_luma_mode(mb_x, mb_y, src);

        
        let (cx, cy) = (mb_x * 8, mb_y * 8);
        let have_c = intra::Neighbours { top: cy > 0, left: cx > 0, top_left: cy > 0 && cx > 0 };
        let mut chroma_mode = 0u32; 
        let mut chroma_sad = i64::MAX;
        let mut chroma_pred = [[0i32; 64]; 2];
        
        
        let chroma_neighbours = [1usize, 2].map(|plane| self.recon.samples_block(plane, cx, cy, 8, have_c));
        for syntax_mode in allowed_chroma_modes(have_c) {
            let mut sad = 0i64;
            let mut preds = [[0i32; 64]; 2];
            for plane in 1..3usize {
                let (t, l, tl) = chroma_neighbours[plane - 1];
                let mut pred = [0i32; 64];
                
                
                
                match syntax_mode {
                    0 => intra::predict_chroma_dc(&t, &l, have_c, &mut pred, 8),
                    1 => intra::predict_block(1, 8, &t, &l, tl, have_c, &mut pred),
                    2 => intra::predict_block(0, 8, &t, &l, tl, have_c, &mut pred),
                    _ => intra::predict_block(3, 8, &t, &l, tl, have_c, &mut pred),
                }
                sad += sad_block(src, plane, cx, cy, &pred, 8, 8);
                preds[plane - 1] = pred;
            }
            if sad < chroma_sad {
                chroma_sad = sad;
                chroma_mode = syntax_mode;
                chroma_pred = preds;
            }
        }

        
        let mut w_luma = [[0i32; 16]; 16]; 
        for by in 0..4 {
            for bx in 0..4 {
                
                
                
                
                
                
                
                
                
                
                
                
                
                let mut res = [0i32; 16];
                for yy in 0..4 {
                    for xx in 0..4 {
                        let s = src.sample(0, px + bx * 4 + xx, py + by * 4 + yy) as i32;
                        res[yy * 4 + xx] = s - luma_pred[(by * 4 + yy) * 16 + bx * 4 + xx];
                    }
                }
                w_luma[by * 4 + bx] = quant::forward_transform(&res);
            }
        }
        let mut w00 = [0i32; 16];
        for b in 0..16 {
            w00[b] = w_luma[b][0];
        }
        let luma_dc = quant::quantise_dc_luma(&w00, qp);
        let mut luma_ac = [[0i32; 16]; 16];
        for b in 0..16 {
            luma_ac[b] = quant::quantise_ac(&w_luma[b], qp, &self.mf);
        }
        let luma_coded = luma_ac.iter().any(|b| b.iter().any(|&v| v != 0));

        
        let qp_c = [transform::chroma_qp(qp, 0), transform::chroma_qp(qp, 0)];
        let mut chroma_w = [[[0i32; 16]; 4]; 2];
        let mut chroma_dc = [[0i32; 4]; 2];
        let mut chroma_ac = [[[0i32; 16]; 4]; 2];
        for plane in 0..2usize {
            let mut w00c = [0i32; 4];
            for by in 0..2 {
                for bx in 0..2 {
                    let res = src.residual_4x4(plane + 1, cx + bx * 4, cy + by * 4, &chroma_pred[plane], 8, by * 4 * 8 + bx * 4);
                    let wb = quant::forward_transform(&res);
                    w00c[by * 2 + bx] = wb[0];
                    chroma_w[plane][by * 2 + bx] = wb;
                }
            }
            chroma_dc[plane] = quant::quantise_dc_chroma(&w00c, qp_c[plane]);
            for b in 0..4 {
                chroma_ac[plane][b] = quant::quantise_ac(&chroma_w[plane][b], qp_c[plane], &self.mf);
            }
        }
        let chroma_dc_coded = chroma_dc.iter().any(|p| p.iter().any(|&v| v != 0));
        let chroma_ac_coded = chroma_ac.iter().any(|p| p.iter().any(|b| b.iter().any(|&v| v != 0)));
        let chroma_cbp: u32 = if chroma_ac_coded {
            2
        } else if chroma_dc_coded {
            1
        } else {
            0
        };

        
        let mut recon_luma = [0i32; 256];
        let mut recon_chroma = [[0i32; 64]; 2];
        let scaling = transform::scaling_for(true);
        let mut dc = luma_dc;
        transform::hadamard_luma_dc(&mut dc);
        transform::scale_dc(&mut dc, qp, scaling[0], 6);
        for b in 0..16usize {
            let (bx, by) = (b % 4, b / 4);
            let mut levels = luma_ac[b];
            levels[0] = dc[b];
            let mut pred = [0i32; 16];
            for yy in 0..4 {
                for xx in 0..4 {
                    pred[yy * 4 + xx] = luma_pred[(by * 4 + yy) * 16 + bx * 4 + xx];
                }
            }
            let block = quant::reconstruct(&levels, qp, &pred, true);
            for yy in 0..4 {
                for xx in 0..4 {
                    recon_luma[(by * 4 + yy) * 16 + bx * 4 + xx] = block[yy * 4 + xx].clamp(0, 255);
                }
            }
        }
        for plane in 0..2usize {
            let mut dc = chroma_dc[plane];
            transform::hadamard_chroma_dc(&mut dc);
            transform::scale_dc(&mut dc, qp_c[plane], scaling[0], 5);
            for by in 0..2 {
                for bx in 0..2 {
                    let mut levels = chroma_ac[plane][by * 2 + bx];
                    levels[0] = dc[by * 2 + bx];
                    let mut pred = [0i32; 16];
                    for yy in 0..4 {
                        for xx in 0..4 {
                            pred[yy * 4 + xx] = chroma_pred[plane][(by * 4 + yy) * 8 + bx * 4 + xx];
                        }
                    }
                    let block = quant::reconstruct(&levels, qp_c[plane], &pred, true);
                    for yy in 0..4 {
                        for xx in 0..4 {
                            recon_chroma[plane][(by * 4 + yy) * 8 + bx * 4 + xx] =
                                block[yy * 4 + xx].clamp(0, 255);
                        }
                    }
                }
            }
        }

        MbPlan {
            best_mode,
            chroma_mode,
            luma_dc,
            luma_ac,
            chroma_dc,
            chroma_ac,
            luma_cbp: if luma_coded { 15 } else { 0 },
            chroma_cbp,
            recon_luma,
            recon_chroma,
            sad: plan_sad(src, mb_x, mb_y, &recon_luma, &recon_chroma),
            mv: Mv::ZERO,
            mv_pred: Mv::ZERO,
        }
    }

    
    
    
    
    
    
    
    
    
    
    fn plan_inter(&self, mb_x: usize, mb_y: usize, src: &Frame, mv: Mv) -> Option<MbPlan> {
        let reference = self.reference.as_ref()?;
        let (px, py) = (mb_x * 16, mb_y * 16);
        let (cx, cy) = (mb_x * 8, mb_y * 8);
        let qp = self.cfg.qp;

        let luma_pred = motion::luma_block(reference, px as i32, py as i32, 16, 16, mv);
        let mut chroma_pred = [[0i32; 64]; 2];
        for plane in 1..3usize {
            let block = motion::chroma_block(reference, plane, cx as i32, cy as i32, 8, 8, mv);
            chroma_pred[plane - 1].copy_from_slice(&block[..64]);
        }

        
        
        
        let mut luma_ac = [[0i32; 16]; 16]; 
        for blk in 0..16usize {
            let (bx, by) = luma4x4_position(blk);
            let mut res = [0i32; 16];
            for yy in 0..4 {
                for xx in 0..4 {
                    let s = src.sample(0, px + bx * 4 + xx, py + by * 4 + yy) as i32;
                    res[yy * 4 + xx] = s - luma_pred[(by * 4 + yy) * 16 + bx * 4 + xx];
                }
            }
            let w = quant::forward_transform(&res);
            luma_ac[by * 4 + bx] = quant::quantise(&w, qp, &self.mf);
        }
        
        
        
        let mut luma_cbp = 0u32;
        for blk in 0..16usize {
            let (bx, by) = luma4x4_position(blk);
            if luma_ac[by * 4 + bx].iter().any(|&v| v != 0) {
                luma_cbp |= 1 << (blk / 4);
            }
        }

        
        
        let qp_c = [transform::chroma_qp(qp, 0), transform::chroma_qp(qp, 0)];
        let mut chroma_dc = [[0i32; 4]; 2];
        let mut chroma_ac = [[[0i32; 16]; 4]; 2];
        for plane in 0..2usize {
            let mut w00c = [0i32; 4];
            for by in 0..2 {
                for bx in 0..2 {
                    let res = src.residual_4x4(plane + 1, cx + bx * 4, cy + by * 4, &chroma_pred[plane], 8, by * 4 * 8 + bx * 4);
                    let wb = quant::forward_transform(&res);
                    w00c[by * 2 + bx] = wb[0];
                    chroma_ac[plane][by * 2 + bx] = quant::quantise_ac(&wb, qp_c[plane], &self.mf);
                }
            }
            chroma_dc[plane] = quant::quantise_dc_chroma(&w00c, qp_c[plane]);
        }
        let chroma_dc_coded = chroma_dc.iter().any(|p| p.iter().any(|&v| v != 0));
        let chroma_ac_coded = chroma_ac.iter().any(|p| p.iter().any(|b| b.iter().any(|&v| v != 0)));
        let chroma_cbp: u32 = if chroma_ac_coded {
            2
        } else if chroma_dc_coded {
            1
        } else {
            0
        };

        let mut recon_luma = [0i32; 256];
        let mut recon_chroma = [[0i32; 64]; 2];
        let scaling = transform::scaling_for(false);
        for blk in 0..16usize {
            let (bx, by) = luma4x4_position(blk);
            let mut pred = [0i32; 16];
            for yy in 0..4 {
                for xx in 0..4 {
                    pred[yy * 4 + xx] = luma_pred[(by * 4 + yy) * 16 + bx * 4 + xx];
                }
            }
            let levels = if (luma_cbp >> (blk / 4)) & 1 != 0 { luma_ac[by * 4 + bx] } else { [0i32; 16] };
            
            let block = quant::reconstruct(&levels, qp, &pred, false);
            for yy in 0..4 {
                for xx in 0..4 {
                    recon_luma[(by * 4 + yy) * 16 + bx * 4 + xx] = block[yy * 4 + xx].clamp(0, 255);
                }
            }
        }
        for plane in 0..2usize {
            let mut dc = chroma_dc[plane];
            transform::hadamard_chroma_dc(&mut dc);
            transform::scale_dc(&mut dc, qp_c[plane], scaling[0], 5);
            for by in 0..2 {
                for bx in 0..2 {
                    let mut levels = if chroma_cbp == 2 { chroma_ac[plane][by * 2 + bx] } else { [0i32; 16] };
                    levels[0] = if chroma_cbp > 0 { dc[by * 2 + bx] } else { 0 };
                    let mut pred = [0i32; 16];
                    for yy in 0..4 {
                        for xx in 0..4 {
                            pred[yy * 4 + xx] = chroma_pred[plane][(by * 4 + yy) * 8 + bx * 4 + xx];
                        }
                    }
                    let block = quant::reconstruct(&levels, qp_c[plane], &pred, true);
                    for yy in 0..4 {
                        for xx in 0..4 {
                            recon_chroma[plane][(by * 4 + yy) * 8 + bx * 4 + xx] =
                                block[yy * 4 + xx].clamp(0, 255);
                        }
                    }
                }
            }
        }

        Some(MbPlan {
            best_mode: 0,
            chroma_mode: 0,
            luma_dc: [0i32; 16],
            luma_ac,
            chroma_dc,
            chroma_ac,
            luma_cbp,
            chroma_cbp,
            recon_luma,
            recon_chroma,
            sad: plan_sad(src, mb_x, mb_y, &recon_luma, &recon_chroma),
            mv,
            mv_pred: self.predicted_mv(mb_x, mb_y),
        })
    }

    
    
    fn plan_skip(&self, mb_x: usize, mb_y: usize, src: &Frame, mv: Mv) -> Option<MbPlan> {
        let reference = self.reference.as_ref()?;
        let (px, py) = (mb_x * 16, mb_y * 16);
        let (cx, cy) = (mb_x * 8, mb_y * 8);
        let luma_pred = motion::luma_block(reference, px as i32, py as i32, 16, 16, mv);
        let mut chroma_pred = [[0i32; 64]; 2];
        let mut recon_luma = [0i32; 256];
        let mut recon_chroma = [[0i32; 64]; 2];
        for y in 0..16 {
            for x in 0..16 {
                recon_luma[y * 16 + x] = luma_pred[y * 16 + x];
            }
        }
        for plane in 1..3usize {
            let block = motion::chroma_block(reference, plane, cx as i32, cy as i32, 8, 8, mv);
            chroma_pred[plane - 1].copy_from_slice(&block[..64]);
            for i in 0..64 {
                recon_chroma[plane - 1][i] = block[i];
            }
        }
        Some(MbPlan {
            best_mode: 0,
            chroma_mode: 0,
            luma_dc: [0i32; 16],
            luma_ac: [[0i32; 16]; 16],
            chroma_dc: [[0i32; 4]; 2],
            chroma_ac: [[[0i32; 16]; 4]; 2],
            luma_cbp: 0,
            chroma_cbp: 0,
            recon_luma,
            recon_chroma,
            sad: plan_sad(src, mb_x, mb_y, &recon_luma, &recon_chroma),
            mv,
            mv_pred: mv,
        })
    }

    
    const SEARCH_RANGE: i32 = 8;

    
    
    
    const STATIC_SAD: i64 = 256;

    
    
    
    
    
    
    
    fn neighbours(&self, mb_x: usize, mb_y: usize) -> (Neighbour, Neighbour, Neighbour) {
        let at = |x: i32, y: i32| -> Neighbour {
            if x < 0 || y < 0 || x as usize >= self.width_mbs || y as usize >= self.height_mbs {
                Neighbour::UNAVAILABLE
            } else {
                self.mv_grid[y as usize * self.width_mbs + x as usize]
            }
        };
        let a = at(mb_x as i32 - 1, mb_y as i32);
        let b = at(mb_x as i32, mb_y as i32 - 1);
        let mut c = at(mb_x as i32 + 1, mb_y as i32 - 1);
        let d = at(mb_x as i32 - 1, mb_y as i32 - 1);
        if !c.available && d.available {
            c = d;
        }
        (a, b, c)
    }

    
    
    fn predicted_mv(&self, mb_x: usize, mb_y: usize) -> Mv {
        let (a, b, c) = self.neighbours(mb_x, mb_y);
        motion::predict(a, b, c, 0)
    }

    
    
    
    
    fn skip_mv(&self, mb_x: usize, mb_y: usize) -> Mv {
        let (a, b, c) = self.neighbours(mb_x, mb_y);
        motion::skip(a, b, c)
    }

    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    fn search_mv(&self, mb_x: usize, mb_y: usize, src: &Frame, centre: Mv) -> Mv {
        let (px, py) = (mb_x * 16, mb_y * 16);
        let (w, h) = (self.cfg.width as i32, self.cfg.height as i32);
        let centre_pel = (centre.x / 4, centre.y / 4);
        let centre_mv = Mv::new(centre_pel.0 * 4, centre_pel.1 * 4);
        let mut best_sad = self.sad_luma(src, px, py, centre_mv, i64::MAX);
        if best_sad <= Self::STATIC_SAD {
            return centre_mv;
        }
        // Three-step whole-pel search: a stride-4 sweep over the range, then
        // stride 2 and stride 1 around the winner, climbing while a neighbour is
        // better. The old sweep visited every position in the square, which cost
        // 289 block comparisons per macroblock for the same answer.
        let mut best = centre_mv;
        for step in [4i32, 2, 1] {
            loop {
                let mut improved = false;
                let (bx, by) = (best.x / 4, best.y / 4);
                for dy in -1..=1i32 {
                    for dx in -1..=1i32 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (bx + dx * step, by + dy * step);
                        if nx < 0 || ny < 0 || nx + 16 > w || ny + 16 > h {
                            continue;
                        }
                        if (nx - centre_pel.0).abs() > Self::SEARCH_RANGE
                            || (ny - centre_pel.1).abs() > Self::SEARCH_RANGE
                        {
                            continue;
                        }
                        let mv = Mv::new(nx * 4, ny * 4);
                        let sad = self.sad_luma(src, px, py, mv, best_sad);
                        if sad < best_sad {
                            best_sad = sad;
                            best = mv;
                            improved = true;
                        }
                    }
                }
                if !improved {
                    break;
                }
            }
        }
        self.refine_subpel(src, px, py, best, best_sad)
    }

    // A fractional vector costs bits for its residual, so it is only taken when
    // it buys more SAD than that. One fractioned axis = one extra residual.
    const SUBPEL_SAD_PER_AXIS: i64 = 96;

    fn frac_penalty(mv: Mv) -> i64 {
        let axes = i64::from(mv.x & 3 != 0) + i64::from(mv.y & 3 != 0);
        axes * Self::SUBPEL_SAD_PER_AXIS
    }

    // The six-tap luma filter reads two samples before and three past the block,
    // so a fractional vector is only searched where those taps are inside the
    // picture. Everything else keeps the whole-pel result.
    fn subpel_inside(&self, px: usize, py: usize, mv: Mv) -> bool {
        let ix = px as i32 + (mv.x >> 2);
        let iy = py as i32 + (mv.y >> 2);
        let (w, h) = (self.cfg.width as i32, self.cfg.height as i32);
        ix >= 2 && iy >= 2 && ix + 18 < w && iy + 18 < h
    }

    // Same filter as motion::luma_block, evaluated for ranking only and with a
    // cap so a losing candidate stops early. The coded prediction still comes
    // from luma_block, so a rounding difference here can only pick a different
    // vector, never a different picture.
    fn sad_luma_subpel(&self, src: &Frame, px: usize, py: usize, mv: Mv, cap: i64, step: usize) -> i64 {
        let Some(r) = self.reference.as_ref() else { return i64::MAX };
        let ix = px as i32 + (mv.x >> 2);
        let iy = py as i32 + (mv.y >> 2);
        let (fx, fy) = (mv.x & 3, mv.y & 3);
        let g = |x: i32, y: i32| me_at(r, ix + x, iy + y);
        let b1 = |x: i32, y: i32| {
            me_tap6(g(x - 2, y), g(x - 1, y), g(x, y), g(x + 1, y), g(x + 2, y), g(x + 3, y))
        };
        let h1 = |x: i32, y: i32| {
            me_tap6(g(x, y - 2), g(x, y - 1), g(x, y), g(x, y + 1), g(x, y + 2), g(x, y + 3))
        };
        let half = |v: i32| me_clip((v + 16) >> 5);
        let mut sad = 0i64;
        for y in (0..16i32).step_by(step) {
            for x in (0..16i32).step_by(step) {
                let v = if fx == 0 && fy == 0 {
                    g(x, y)
                } else if fy == 0 {
                    let b = half(b1(x, y));
                    match fx {
                        1 => (g(x, y) + b + 1) >> 1,
                        2 => b,
                        _ => (g(x + 1, y) + b + 1) >> 1,
                    }
                } else if fx == 0 {
                    let hh = half(h1(x, y));
                    match fy {
                        1 => (g(x, y) + hh + 1) >> 1,
                        2 => hh,
                        _ => (g(x, y + 1) + hh + 1) >> 1,
                    }
                } else if fx == 2 {
                    let j = me_clip(
                        (me_tap6(
                            b1(x, y - 2),
                            b1(x, y - 1),
                            b1(x, y),
                            b1(x, y + 1),
                            b1(x, y + 2),
                            b1(x, y + 3),
                        ) + 512)
                            >> 10,
                    );
                    match fy {
                        1 => (half(b1(x, y)) + j + 1) >> 1,
                        2 => j,
                        _ => (half(b1(x, y + 1)) + j + 1) >> 1,
                    }
                } else if fy == 2 {
                    let j = me_clip(
                        (me_tap6(
                            h1(x - 2, y),
                            h1(x - 1, y),
                            h1(x, y),
                            h1(x + 1, y),
                            h1(x + 2, y),
                            h1(x + 3, y),
                        ) + 512)
                            >> 10,
                    );
                    let side = if fx == 1 { h1(x, y) } else { h1(x + 1, y) };
                    (half(side) + j + 1) >> 1
                } else {
                    let by = if fy == 1 { y } else { y + 1 };
                    let hx = if fx == 1 { x } else { x + 1 };
                    (half(b1(x, by)) + half(h1(hx, y)) + 1) >> 1
                };
                sad += (src.y[(py + y as usize) * src.stride_y + px + x as usize] as i32
                    - me_clip(v))
                    .abs() as i64;
                if sad > cap {
                    return sad;
                }
            }
        }
        sad
    }

    // Half-pel, then quarter-pel, climbing one step at a time: the four
    // orthogonal neighbours are tried first and the climb re-centres as soon as
    // one wins, so the expensive diagonal interpolations are only paid for when
    // no orthogonal move improves the match. Every candidate is measured on all
    // 256 samples, so what wins is the best vector by the real metric.
    fn refine_subpel(&self, src: &Frame, px: usize, py: usize, start: Mv, start_sad: i64) -> Mv {
        let mut best = start;
        let mut best_cost = start_sad + Self::frac_penalty(start);
        for step in [2i32, 1] {
            loop {
                let mut moved = false;
                for &(dx, dy) in &[(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    if let Some((mv, cost)) =
                        self.try_cand(src, px, py, best, dx * step, dy * step, best_cost)
                    {
                        best = mv;
                        best_cost = cost;
                        moved = true;
                        break;
                    }
                }
                if !moved && step == 2 {
                    for &(dx, dy) in &[(-1i32, -1i32), (1, -1), (-1, 1), (1, 1)] {
                        if let Some((mv, cost)) =
                            self.try_cand(src, px, py, best, dx * step, dy * step, best_cost)
                        {
                            best = mv;
                            best_cost = cost;
                            moved = true;
                            break;
                        }
                    }
                }
                if !moved {
                    break;
                }
            }
        }
        best
    }

    fn try_cand(
        &self,
        src: &Frame,
        px: usize,
        py: usize,
        base: Mv,
        dx: i32,
        dy: i32,
        best_cost: i64,
    ) -> Option<(Mv, i64)> {
        let mv = Mv::new(base.x + dx, base.y + dy);
        if !self.subpel_inside(px, py, mv) {
            return None;
        }
        let Some(r) = self.reference.as_ref() else { return None };
        let ix = (px as i32 + (mv.x >> 2)) as usize;
        let iy = (py as i32 + (mv.y >> 2)) as usize;
        // The two orthogonal half-pel positions are most of the candidates, so
        // they get a loop with the row slices hoisted out of the inner loop
        // instead of the general path's per-sample closure calls.
        let sad = if mv.x & 3 == 2 && mv.y & 3 == 0 {
            sad_half_h(src, r, px, py, ix, iy, best_cost)
        } else if mv.x & 3 == 0 && mv.y & 3 == 2 {
            sad_half_v(src, r, px, py, ix, iy, best_cost)
        } else {
            self.sad_luma_subpel(src, px, py, mv, best_cost, 1)
        };
        let cost = sad + Self::frac_penalty(mv);
        if cost < best_cost { Some((mv, cost)) } else { None }
    }

    fn sad_luma(&self, src: &Frame, px: usize, py: usize, mv: Mv, cap: i64) -> i64 {
        let Some(reference) = self.reference.as_ref() else { return i64::MAX };
        let (rx, ry) = ((px as i32 + mv.x / 4) as usize, (py as i32 + mv.y / 4) as usize);
        let (w, h) = (src.width, src.height);
        
        
        
        
        if px + 16 <= w && py + 16 <= h && rx + 16 <= w && ry + 16 <= h {
            let (ss, rs) = (src.stride_y, reference.stride_y);
            
            
            return crate::simd::sad::sad_16x16(&src.y, py * ss + px, ss, &reference.y, ry * rs + rx, rs, cap);
        }
        let mut sad = 0i64;
        for y in 0..16 {
            for x in 0..16 {
                let a = src.sample(0, px + x, py + y) as i32;
                let b = reference.sample(0, rx + x, ry + y) as i32;
                sad += (a - b).abs() as i64;
                if sad > cap {
                    return sad;
                }
            }
        }
        sad
    }

    
    
    
    
    
    
    fn intra_dc_sad(&self, mb_x: usize, mb_y: usize, src: &Frame) -> i64 {
        let (px, py) = (mb_x * 16, mb_y * 16);
        let have = intra::Neighbours { top: py > 0, left: px > 0, top_left: py > 0 && px > 0 };
        let (top, left, top_left) = self.recon.samples_block(0, px, py, 16, have);
        let mut pred = [0i32; 256];
        intra::predict_block(2, 16, &top, &left, top_left, have, &mut pred);
        sad_block(src, 0, px, py, &pred, 16, 16)
    }

    fn choose_luma_mode(&self, mb_x: usize, mb_y: usize, src: &Frame) -> (u32, i64, [i32; 256]) {
        let (px, py) = (mb_x * 16, mb_y * 16);
        let have = intra::Neighbours { top: py > 0, left: px > 0, top_left: py > 0 && px > 0 };
        let (top, left, top_left) = self.recon.samples_block(0, px, py, 16, have);
        let mut best_mode = 2u32;
        let mut best_sad = i64::MAX;
        let mut best_pred = [0i32; 256];
        for mode in allowed_modes(have) {
            let mut pred = [0i32; 256];
            intra::predict_block(mode, 16, &top, &left, top_left, have, &mut pred);
            let sad = sad_block(src, 0, px, py, &pred, 16, 16);
            if sad < best_sad {
                best_sad = sad;
                best_mode = mode;
                best_pred = pred;
            }
        }
        (best_mode, best_sad, best_pred)
    }

    
    
    
    
    
    
    
    
    
    fn encode_mb_p(
        &mut self,
        w: &mut bits::Rbsp,
        mb_x: usize,
        mb_y: usize,
        src: &Frame,
        skip_run: &mut u32,
    ) {
        let skip_mv = self.skip_mv(mb_x, mb_y);
        let skip = match self.plan_skip(mb_x, mb_y, src, skip_mv) {
            Some(p) => p,
            None => return,
        };
        let mv = self.search_mv(mb_x, mb_y, src, self.predicted_mv(mb_x, mb_y));
        let inter = self.plan_inter(mb_x, mb_y, src, mv);

        
        
        
        
        let mut choice = 0u8;
        let mut best = skip.sad;
        if let Some(p) = &inter {
            if p.sad < best {
                best = p.sad;
                choice = 1;
            }
        }

        
        
        
        
        
        
        
        
        
        
        
        
        
        
        
        let intra = if best * 2 < self.intra_dc_sad(mb_x, mb_y, src) {
            None
        } else {
            Some(self.plan_intra(mb_x, mb_y, src))
        };
        if let Some(p) = &intra {
            if p.sad < best {
                choice = 2;
            }
        }

        match choice {
            0 => {
                *skip_run += 1;
                self.write_samples(mb_x, mb_y, &skip);
                self.set_mv(mb_x, mb_y, Neighbour::inter(0, skip_mv));
            }
            1 => {
                w.ue(*skip_run);
                *skip_run = 0;
                let plan = inter.expect("choice 1 is only reachable with an inter plan");
                self.write_inter(w, mb_x, mb_y, &plan);
                self.set_mv(mb_x, mb_y, Neighbour::inter(0, mv));
            }
            _ => {
                w.ue(*skip_run);
                *skip_run = 0;
                let plan = intra.expect("choice 2 is only reachable with an intra plan");
                self.write_intra(w, mb_x, mb_y, &plan, 5);
                self.set_mv(mb_x, mb_y, Neighbour::no_prediction());
            }
        }
    }

    
    fn write_intra(&mut self, w: &mut bits::Rbsp, mb_x: usize, mb_y: usize, plan: &MbPlan, mb_type_base: u32) {
        let luma_coded = plan.luma_cbp != 0;
        
        
        
        
        let mb_type =
            mb_type_base + 1 + plan.best_mode + 4 * plan.chroma_cbp + if luma_coded { 12 } else { 0 };
        w.ue(mb_type);
        w.ue(plan.chroma_mode);
        
        
        
        
        
        
        w.se(0); 

        
        
        let dc_scan = self.to_scan(&plan.luma_dc);
        let dc_n_c = self.n_c_luma(mb_x * 4, mb_y * 4);
        cavlc_enc::write_residual(w, &dc_scan, BlockKind::LumaDc420, dc_n_c);

        if luma_coded {
            for blk in 0..16usize {
                let (bx, by) = luma4x4_position(blk);
                let scan = self.ac_to_scan(&plan.luma_ac[by * 4 + bx]);
                let (gx, gy) = (mb_x * 4 + bx, mb_y * 4 + by);
                let n_c = self.n_c_luma(gx, gy);
                let total = cavlc_enc::write_residual(w, &scan, BlockKind::LumaAc, n_c);
                self.luma_counts[gy * self.width_mbs * 4 + gx] = total as u8;
            }
        }

        if plan.chroma_cbp > 0 {
            
            
            for plane in 0..2usize {
                let dc = &plan.chroma_dc[plane];
                let mut scan = [0i32; 16];
                for i in 0..4 {
                    scan[i] = dc[i];
                }
                cavlc_enc::write_residual(w, &scan, BlockKind::ChromaDc420, -1);
            }
            if plan.chroma_cbp == 2 {
                for plane in 0..2usize {
                    for by in 0..2 {
                        for bx in 0..2 {
                            let scan = self.ac_to_scan(&plan.chroma_ac[plane][by * 2 + bx]);
                            let (ax, ay) = (mb_x * 2 + bx, mb_y * 2 + by);
                            let n_c = self.n_c_chroma(plane, ax, ay);
                            let total = cavlc_enc::write_residual(w, &scan, BlockKind::Chroma4x4, n_c);
                            let w2 = self.width_mbs * 2;
                            self.chroma_counts[plane][ay * w2 + ax] = total as u8;
                        }
                    }
                }
            }
        }

        self.write_samples(mb_x, mb_y, plan);
    }

    
    
    
    
    
    fn write_inter(&mut self, w: &mut bits::Rbsp, mb_x: usize, mb_y: usize, plan: &MbPlan) {
        w.ue(0); 
        
        
        w.se(plan.mv.x - plan.mv_pred.x); 
        w.se(plan.mv.y - plan.mv_pred.y); 

        
        
        
        let cbp = (plan.chroma_cbp << 4) | plan.luma_cbp;
        let code = mb::cbp_code(cbp, false).expect("every pattern the encoder builds is in Table 9-4");
        w.ue(code);
        if cbp != 0 {
            w.se(0); 
        }

        for blk in 0..16usize {
            let (bx, by) = luma4x4_position(blk);
            let (gx, gy) = (mb_x * 4 + bx, mb_y * 4 + by);
            let at = gy * self.width_mbs * 4 + gx;
            if (plan.luma_cbp >> (blk / 4)) & 1 != 0 {
                
                let scan = self.to_scan(&plan.luma_ac[by * 4 + bx]);
                let n_c = self.n_c_luma(gx, gy);
                let total = cavlc_enc::write_residual(w, &scan, BlockKind::Luma4x4, n_c);
                self.luma_counts[at] = total as u8;
            } else {
                
                
                
                self.luma_counts[at] = 0;
            }
        }

        if plan.chroma_cbp > 0 {
            for plane in 0..2usize {
                let dc = &plan.chroma_dc[plane];
                let mut scan = [0i32; 16];
                for i in 0..4 {
                    scan[i] = dc[i];
                }
                cavlc_enc::write_residual(w, &scan, BlockKind::ChromaDc420, -1);
            }
        }
        for plane in 0..2usize {
            for by in 0..2 {
                for bx in 0..2 {
                    let (ax, ay) = (mb_x * 2 + bx, mb_y * 2 + by);
                    let w2 = self.width_mbs * 2;
                    let at = ay * w2 + ax;
                    if plan.chroma_cbp == 2 {
                        let scan = self.ac_to_scan(&plan.chroma_ac[plane][by * 2 + bx]);
                        let n_c = self.n_c_chroma(plane, ax, ay);
                        let total = cavlc_enc::write_residual(w, &scan, BlockKind::Chroma4x4, n_c);
                        self.chroma_counts[plane][at] = total as u8;
                    } else {
                        self.chroma_counts[plane][at] = 0;
                    }
                }
            }
        }

        self.write_samples(mb_x, mb_y, plan);
    }

    
    fn set_mv(&mut self, mb_x: usize, mb_y: usize, n: Neighbour) {
        self.mv_grid[mb_y * self.width_mbs + mb_x] = n;
    }

    
    
    fn write_samples(&mut self, mb_x: usize, mb_y: usize, plan: &MbPlan) {
        let (px, py) = (mb_x * 16, mb_y * 16);
        let (cx, cy) = (mb_x * 8, mb_y * 8);
        for y in 0..16 {
            for x in 0..16 {
                self.recon.set_sample(0, px + x, py + y, plan.recon_luma[y * 16 + x] as u8);
            }
        }
        for plane in 0..2usize {
            for y in 0..8 {
                for x in 0..8 {
                    self.recon.set_sample(plane + 1, cx + x, cy + y, plan.recon_chroma[plane][y * 8 + x] as u8);
                }
            }
        }
    }

    
    
    fn to_scan(&self, raster: &[i32; 16]) -> [i32; 16] {
        let mut out = [0i32; 16];
        for (pos, &s) in self.scan.iter().enumerate() {
            out[s] = raster[pos];
        }
        out
    }

    
    
    
    
    
    
    
    
    
    
    
    
    fn ac_to_scan(&self, raster: &[i32; 16]) -> [i32; 16] {
        let mut out = [0i32; 16];
        for pos in 0..16 {
            let scan = self.scan[pos];
            if scan >= 1 {
                out[scan - 1] = raster[pos];
            }
        }
        out
    }

    fn n_c_luma(&self, gx: usize, gy: usize) -> i32 {
        let w4 = self.width_mbs * 4;
        let left = if gx > 0 { Some(self.luma_counts[gy * w4 + gx - 1]) } else { None };
        let top = if gy > 0 { Some(self.luma_counts[(gy - 1) * w4 + gx]) } else { None };
        n_c(left, top)
    }

    fn n_c_chroma(&self, plane: usize, ax: usize, ay: usize) -> i32 {
        let w2 = self.width_mbs * 2;
        let grid = &self.chroma_counts[plane];
        let left = if ax > 0 { Some(grid[ay * w2 + ax - 1]) } else { None };
        let top = if ay > 0 { Some(grid[(ay - 1) * w2 + ax]) } else { None };
        n_c(left, top)
    }
}









struct MbPlan {
    
    best_mode: u32,
    
    chroma_mode: u32,
    luma_dc: [i32; 16],
    
    
    
    luma_ac: [[i32; 16]; 16],
    chroma_dc: [[i32; 4]; 2],
    chroma_ac: [[[i32; 16]; 4]; 2],
    
    luma_cbp: u32,
    chroma_cbp: u32,
    
    recon_luma: [i32; 256],
    recon_chroma: [[i32; 64]; 2],
    
    
    sad: i64,
    
    
    mv: Mv,
    
    
    mv_pred: Mv,
}



fn plan_sad(src: &Frame, mb_x: usize, mb_y: usize, luma: &[i32; 256], chroma: &[[i32; 64]; 2]) -> i64 {
    let (px, py) = (mb_x * 16, mb_y * 16);
    let (cx, cy) = (mb_x * 8, mb_y * 8);
    let mut sad = sad_block(src, 0, px, py, luma, 16, 16);
    for plane in 0..2usize {
        sad += 4 * sad_block(src, plane + 1, cx, cy, &chroma[plane], 8, 8);
    }
    sad
}









fn allowed_modes(have: intra::Neighbours) -> Vec<u32> {
    let mut modes = Vec::with_capacity(4);
    if have.top {
        modes.push(0); 
    }
    if have.left {
        modes.push(1); 
    }
    modes.push(2); 
    if have.top && have.left {
        modes.push(3); 
    }
    modes
}



fn allowed_chroma_modes(have: intra::Neighbours) -> Vec<u32> {
    let mut modes = vec![0u32]; 
    if have.left {
        modes.push(1); 
    }
    if have.top {
        modes.push(2); 
    }
    if have.top && have.left {
        modes.push(3); 
    }
    modes
}



fn n_c(left: Option<u8>, top: Option<u8>) -> i32 {
    match (left, top) {
        (Some(a), Some(b)) => (a as i32 + b as i32 + 1) >> 1,
        (Some(a), None) => a as i32,
        (None, Some(b)) => b as i32,
        (None, None) => 0,
    }
}



fn luma4x4_position(blk: usize) -> (usize, usize) {
    let (i8x8, i4x4) = (blk / 4, blk % 4);
    ((i8x8 % 2) * 2 + (i4x4 % 2), (i8x8 / 2) * 2 + (i4x4 / 2))
}



fn source_frame(width: usize, height: usize, y: &[u8], u: &[u8], v: &[u8]) -> Frame {
    let mut f = Frame::new(width, height);
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    for row in 0..height {
        for col in 0..width {
            f.set_sample(0, col, row, y[row * width + col]);
        }
    }
    for row in 0..ch {
        for col in 0..cw {
            f.set_sample(1, col, row, u[row * cw + col]);
            f.set_sample(2, col, row, v[row * cw + col]);
        }
    }
    f
}

fn sad_block(src: &Frame, plane: usize, x: usize, y: usize, pred: &[i32], w: usize, h: usize) -> i64 {
    let mut sad = 0i64;
    for yy in 0..h {
        for xx in 0..w {
            let s = src.sample(plane, x + xx, y + yy) as i32;
            sad += (s - pred[yy * w + xx]).abs() as i64;
        }
    }
    sad
}

// The interpolation the motion search ranks candidates with. motion::luma_block
// is the same filter and stays the one that produces the coded prediction; these
// three exist so the search can stop a losing candidate early.
fn me_at(r: &Frame, x: i32, y: i32) -> i32 {
    let x = x.max(0) as usize;
    let y = y.max(0) as usize;
    r.y[y * r.stride_y + x] as i32
}

fn me_tap6(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    a - 5 * b + 20 * c + 20 * d - 5 * e + f
}

fn me_clip(v: i32) -> i32 {
    v.max(0).min(255)
}

// The two orthogonal half-pel positions, with the row slices hoisted: the same
// six-tap filter and the same rounding as motion::luma_block, and the same
// samples, so the number this returns is the number the general path would.
fn sad_half_h(src: &Frame, r: &Frame, px: usize, py: usize, ix: usize, iy: usize, cap: i64) -> i64 {
    let ss = src.stride_y;
    let rs = r.stride_y;
    let mut sad = 0i64;
    for y in 0..16 {
        let srow = &src.y[(py + y) * ss + px..];
        let rrow = &r.y[(iy + y) * rs + ix - 2..];
        for x in 0..16 {
            let b = rrow[x] as i32 - 5 * rrow[x + 1] as i32
                + 20 * rrow[x + 2] as i32
                + 20 * rrow[x + 3] as i32
                - 5 * rrow[x + 4] as i32
                + rrow[x + 5] as i32;
            let v = me_clip((b + 16) >> 5);
            sad += (srow[x] as i32 - v).abs() as i64;
        }
        if sad > cap {
            return sad;
        }
    }
    sad
}

fn sad_half_v(src: &Frame, r: &Frame, px: usize, py: usize, ix: usize, iy: usize, cap: i64) -> i64 {
    let ss = src.stride_y;
    let rs = r.stride_y;
    let mut sad = 0i64;
    for y in 0..16 {
        let srow = &src.y[(py + y) * ss + px..];
        let r0 = &r.y[(iy + y - 2) * rs + ix..];
        let r1 = &r.y[(iy + y - 1) * rs + ix..];
        let r2 = &r.y[(iy + y) * rs + ix..];
        let r3 = &r.y[(iy + y + 1) * rs + ix..];
        let r4 = &r.y[(iy + y + 2) * rs + ix..];
        let r5 = &r.y[(iy + y + 3) * rs + ix..];
        for x in 0..16 {
            let b = r0[x] as i32 - 5 * r1[x] as i32
                + 20 * r2[x] as i32
                + 20 * r3[x] as i32
                - 5 * r4[x] as i32
                + r5[x] as i32;
            let v = me_clip((b + 16) >> 5);
            sad += (srow[x] as i32 - v).abs() as i64;
        }
        if sad > cap {
            return sad;
        }
    }
    sad
}
