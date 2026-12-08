













use super::cabac::{
    Cabac, B_CODED_SUB_BLOCK, B_COEFF_ABS_GREATER1, B_COEFF_ABS_GREATER2, B_LAST_SIG_X,
    B_LAST_SIG_Y, B_SIG_COEFF, B_TRANSFORM_SKIP,
};
use super::scan::{scan_order, ScanIdx};
use crate::codecs::media::util::{err, Result};


const CTX_IDX_MAP: [usize; 16] = [0, 1, 4, 5, 2, 3, 4, 5, 6, 6, 8, 8, 7, 7, 8, 8];


pub struct Params {
    pub c_idx: usize,
    pub log2_size: usize,
    pub scan_idx: ScanIdx,
    pub transform_skip_enabled: bool,
    pub log2_max_transform_skip_size: usize,
    pub sign_data_hiding_enabled: bool,
    pub persistent_rice_adaptation: bool,
    pub cu_transquant_bypass: bool,
    pub is_inter: bool,
}


pub struct Block {
    
    pub levels: Vec<i32>,
    
    pub transform_skip: bool,
}


fn last_sig_prefix_ctx_inc(bin_idx: u32, c_idx: usize, log2_size: usize) -> usize {
    let (offset, shift) = if c_idx == 0 {
        (
            3 * (log2_size - 2) + ((log2_size - 1) >> 2),
            (log2_size + 1) >> 2,
        )
    } else {
        (15, log2_size - 2)
    };
    ((bin_idx as usize) >> shift) + offset
}


fn coded_sub_block_ctx_inc(c_idx: usize, csbf_left: bool, csbf_below: bool) -> usize {
    let csbf_ctx = csbf_left as usize + csbf_below as usize;
    if c_idx == 0 {
        csbf_ctx.min(1)
    } else {
        2 + csbf_ctx.min(1)
    }
}


fn sig_coeff_ctx_inc(
    p: &Params,
    x_c: usize,
    y_c: usize,
    transform_skip: bool,
    csbf_left: bool,
    csbf_below: bool,
) -> usize {
    let log2_size = p.log2_size;
    let sig_ctx = if p.transform_skip_enabled && (transform_skip || p.cu_transquant_bypass) {
        if p.c_idx == 0 {
            42
        } else {
            16
        }
    } else if log2_size == 2 {
        CTX_IDX_MAP[(y_c << 2) + x_c]
    } else if x_c + y_c == 0 {
        0
    } else {
        let x_s = x_c >> 2;
        let y_s = y_c >> 2;
        let prev_csbf = csbf_left as usize + ((csbf_below as usize) << 1);
        let x_p = x_c & 3;
        let y_p = y_c & 3;
        let mut sig_ctx = match prev_csbf {
            0 => {
                if x_p + y_p == 0 {
                    2
                } else if x_p + y_p < 3 {
                    1
                } else {
                    0
                }
            }
            1 => {
                if y_p == 0 {
                    2
                } else if y_p == 1 {
                    1
                } else {
                    0
                }
            }
            2 => {
                if x_p == 0 {
                    2
                } else if x_p == 1 {
                    1
                } else {
                    0
                }
            }
            _ => 2,
        };
        if p.c_idx == 0 {
            if x_s + y_s > 0 {
                sig_ctx += 3;
            }
            if log2_size == 3 {
                sig_ctx += if p.scan_idx == ScanIdx::Diagonal { 9 } else { 15 };
            } else {
                sig_ctx += 21;
            }
        } else if log2_size == 3 {
            sig_ctx += 9;
        } else {
            sig_ctx += 12;
        }
        sig_ctx
    };
    if p.c_idx == 0 {
        sig_ctx
    } else {
        27 + sig_ctx
    }
}




struct Greater1State {
    ctx_set: usize,
    greater1_ctx: usize,
    last_flag: u32,
    have_last_flag: bool,
    sub_block: usize,
    started: bool,
    any_sub_block: bool,
}

impl Greater1State {
    fn new() -> Self {
        Greater1State {
            ctx_set: 0,
            greater1_ctx: 1,
            last_flag: 0,
            have_last_flag: false,
            sub_block: 0,
            started: false,
            any_sub_block: false,
        }
    }

    fn start_sub_block(&mut self, i: usize, c_idx: usize) {
        if self.started && self.sub_block == i {
            return;
        }
        self.sub_block = i;
        self.started = true;
        self.ctx_set = if i == 0 || c_idx > 0 { 0 } else { 2 };
        if self.any_sub_block {
            let mut v = self.greater1_ctx;
            if v > 0 {
                if self.have_last_flag && self.last_flag == 1 {
                    v = 0;
                } else {
                    v += 1;
                }
            }
            if v == 0 {
                self.ctx_set += 1;
            }
        }
        self.greater1_ctx = 1;
        self.any_sub_block = true;
        self.have_last_flag = false;
    }

    
    fn ctx_inc(&mut self, c_idx: usize) -> usize {
        if self.have_last_flag && self.greater1_ctx > 0 {
            if self.last_flag == 1 {
                self.greater1_ctx = 0;
            } else {
                self.greater1_ctx += 1;
            }
        }
        let ctx_inc = self.ctx_set * 4 + self.greater1_ctx.min(3);
        if c_idx > 0 {
            ctx_inc + 16
        } else {
            ctx_inc
        }
    }

    
    fn greater2_ctx_inc(&self, c_idx: usize) -> usize {
        if c_idx > 0 {
            self.ctx_set + 4
        } else {
            self.ctx_set
        }
    }
}



fn decode_tr_prefix(
    cabac: &mut Cabac,
    base: usize,
    c_max: u32,
    mut ctx_inc: impl FnMut(u32) -> usize,
) -> u32 {
    let mut value = 0u32;
    while value < c_max {
        if cabac.decision(base + ctx_inc(value)) == 1 {
            value += 1;
        } else {
            break;
        }
    }
    value
}



fn decode_tr_bypass(cabac: &mut Cabac, c_max: u32) -> u32 {
    let mut value = 0u32;
    while value < c_max {
        if cabac.bypass() == 1 {
            value += 1;
        } else {
            break;
        }
    }
    value
}


fn decode_last_sig(cabac: &mut Cabac, p: &Params) -> (usize, usize) {
    
    
    let c_max = (p.log2_size as u32) * 2 - 1;
    let x_prefix = decode_tr_prefix(cabac, B_LAST_SIG_X, c_max, |bin| {
        last_sig_prefix_ctx_inc(bin, p.c_idx, p.log2_size)
    });
    let y_prefix = decode_tr_prefix(cabac, B_LAST_SIG_Y, c_max, |bin| {
        last_sig_prefix_ctx_inc(bin, p.c_idx, p.log2_size)
    });
    let x = if x_prefix > 3 {
        let n = (x_prefix >> 1) - 1;
        let suffix = cabac.bypass_bits(n);
        (((2 + (x_prefix & 1)) << n) + suffix) as usize
    } else {
        x_prefix as usize
    };
    let y = if y_prefix > 3 {
        let n = (y_prefix >> 1) - 1;
        let suffix = cabac.bypass_bits(n);
        (((2 + (y_prefix & 1)) << n) + suffix) as usize
    } else {
        y_prefix as usize
    };
    (x, y)
}


pub fn decode(cabac: &mut Cabac, p: &Params) -> Result<Block> {
    if p.persistent_rice_adaptation {
        return err("hevc: persistent_rice_adaptation_enabled_flag is not supported");
    }
    if p.cu_transquant_bypass {
        return err("hevc: cu_transquant_bypass_flag is not supported");
    }
    let n = 1usize << p.log2_size;
    let mut transform_skip = false;
    if p.transform_skip_enabled && p.log2_size <= p.log2_max_transform_skip_size {
        let ctx_inc = if p.c_idx == 0 { 0 } else { 1 };
        transform_skip = cabac.decision(B_TRANSFORM_SKIP + ctx_inc) == 1;
    }
    if transform_skip && p.is_inter {
        
        
        
        return err("hevc: inter transform skip (explicit RDPCM) is not supported");
    }

    let mut levels = vec![0i32; n * n];
    let (last_x, last_y) = decode_last_sig(cabac, p);
    if last_x >= n || last_y >= n {
        return err(format!(
            "hevc: last significant coefficient ({}, {}) is outside a {}x{} block",
            last_x, last_y, n, n
        ));
    }

    let sub_side = n >> 2;
    let sub_scan = scan_order(2, p.scan_idx);
    let mut coded_sub_block = vec![false; sub_side * sub_side];

    
    
    let mut last_sub = sub_side * sub_side;
    let mut last_scan_pos = 16usize;
    'outer: for i in (0..sub_side * sub_side).rev() {
        let [x_s, y_s] = sub_scan[i];
        for k in (0..16).rev() {
            let x_c = (x_s << 2) + sub_scan[k][0];
            let y_c = (y_s << 2) + sub_scan[k][1];
            if x_c == last_x && y_c == last_y {
                last_sub = i;
                last_scan_pos = k;
                break 'outer;
            }
        }
    }
    if last_sub == sub_side * sub_side {
        return err("hevc: last significant coefficient is not on the scan");
    }

    let mut sig = vec![false; n * n];
    let mut g1 = Greater1State::new();
    let mut c_last_abs_level = 0u32;
    let mut c_last_rice_param = 0u32;

    for i in (0..=last_sub).rev() {
        let [x_s, y_s] = sub_scan[i];
        let mut infer_sb_dc_sig = false;
        if i < last_sub && i > 0 {
            let csbf_left = if x_s + 1 < sub_side {
                coded_sub_block[(x_s + 1) * sub_side + y_s]
            } else {
                false
            };
            let csbf_below = if y_s + 1 < sub_side {
                coded_sub_block[x_s * sub_side + y_s + 1]
            } else {
                false
            };
            let ctx_inc = coded_sub_block_ctx_inc(p.c_idx, csbf_left, csbf_below);
            let flag = cabac.decision(B_CODED_SUB_BLOCK + ctx_inc) == 1;
            coded_sub_block[x_s * sub_side + y_s] = flag;
            if !flag {
                continue;
            }
            infer_sb_dc_sig = true;
        } else {
            coded_sub_block[x_s * sub_side + y_s] = true;
        }

        
        let start = if i == last_sub { last_scan_pos } else { 16 };
        let mut sig_in_scan_order: Vec<usize> = Vec::new();
        for k in (0..start).rev() {
            let x_c = (x_s << 2) + sub_scan[k][0];
            let y_c = (y_s << 2) + sub_scan[k][1];
            if k == 0 && infer_sb_dc_sig {
                sig[y_c * n + x_c] = true;
                sig_in_scan_order.push(k);
                continue;
            }
            let csbf_left = if x_s + 1 < sub_side {
                coded_sub_block[(x_s + 1) * sub_side + y_s]
            } else {
                false
            };
            let csbf_below = if y_s + 1 < sub_side {
                coded_sub_block[x_s * sub_side + y_s + 1]
            } else {
                false
            };
            let ctx_inc = sig_coeff_ctx_inc(p, x_c, y_c, transform_skip, csbf_left, csbf_below);
            if cabac.decision(B_SIG_COEFF + ctx_inc) == 1 {
                sig[y_c * n + x_c] = true;
                sig_in_scan_order.push(k);
            }
        }
        if i == last_sub {
            let x_c = (x_s << 2) + sub_scan[last_scan_pos][0];
            let y_c = (y_s << 2) + sub_scan[last_scan_pos][1];
            sig[y_c * n + x_c] = true;
            sig_in_scan_order.push(last_scan_pos);
        }

        
        let mut greater1 = [0u32; 16];
        let mut num_greater1 = 0;
        let mut last_greater1_scan_pos: Option<usize> = None;
        let mut first_sig_scan_pos = 16usize;
        let mut last_sig_scan_pos = 16usize;
        g1.start_sub_block(i, p.c_idx);
        for k in (0..16).rev() {
            let x_c = (x_s << 2) + sub_scan[k][0];
            let y_c = (y_s << 2) + sub_scan[k][1];
            if !sig[y_c * n + x_c] {
                continue;
            }
            if num_greater1 < 8 {
                let ctx_inc = g1.ctx_inc(p.c_idx);
                let flag = cabac.decision(B_COEFF_ABS_GREATER1 + ctx_inc);
                g1.last_flag = flag;
                g1.have_last_flag = true;
                greater1[k] = flag;
                num_greater1 += 1;
                if flag == 1 && last_greater1_scan_pos.is_none() {
                    last_greater1_scan_pos = Some(k);
                }
            }
            if last_sig_scan_pos == 16 {
                last_sig_scan_pos = k;
            }
            first_sig_scan_pos = k;
        }

        let sign_hidden = p.sign_data_hiding_enabled
            && last_sig_scan_pos != 16
            && first_sig_scan_pos != 16
            && last_sig_scan_pos.saturating_sub(first_sig_scan_pos) > 3;

        
        let mut greater2 = [0u32; 16];
        if let Some(pos) = last_greater1_scan_pos {
            let ctx_inc = g1.greater2_ctx_inc(p.c_idx);
            greater2[pos] = cabac.decision(B_COEFF_ABS_GREATER2 + ctx_inc);
        }

        
        let mut sign = [0u32; 16];
        for &k in &sig_in_scan_order {
            let hidden = p.sign_data_hiding_enabled && sign_hidden && k == first_sig_scan_pos;
            if !hidden {
                sign[k] = cabac.bypass();
            }
        }

        
        let mut num_sig_coeff = 0;
        let mut sum_abs_level = 0i64;
        let mut first_remaining_in_sub_block = true;
        for k in (0..16).rev() {
            let x_c = (x_s << 2) + sub_scan[k][0];
            let y_c = (y_s << 2) + sub_scan[k][1];
            if !sig[y_c * n + x_c] {
                continue;
            }
            let base_level = 1 + greater1[k] + greater2[k];
            let threshold = if num_sig_coeff < 8 {
                if Some(k) == last_greater1_scan_pos {
                    3
                } else {
                    2
                }
            } else {
                1
            };
            let mut remaining = 0u32;
            if base_level == threshold {
                if first_remaining_in_sub_block {
                    c_last_abs_level = 0;
                    c_last_rice_param = 0;
                    first_remaining_in_sub_block = false;
                }
                let rice = (c_last_rice_param
                    + if c_last_abs_level > (3 * (1 << c_last_rice_param)) {
                        1
                    } else {
                        0
                    })
                .min(4);
                let c_max = 4 << rice;
                remaining = decode_tr_bypass(cabac, c_max);
                if remaining >= c_max {
                    remaining += cabac.bypass_egk(rice + 1)?;
                }
                c_last_abs_level = base_level + remaining;
                c_last_rice_param = rice;
            }
            let abs_level = (base_level + remaining) as i64;
            let mut level = abs_level * if sign[k] == 1 { -1 } else { 1 };
            if p.sign_data_hiding_enabled && sign_hidden {
                sum_abs_level += abs_level;
                if k == first_sig_scan_pos && sum_abs_level % 2 == 1 {
                    level = -level;
                }
            }
            levels[y_c * n + x_c] = level as i32;
            num_sig_coeff += 1;
        }
    }

    Ok(Block {
        levels,
        transform_skip,
    })
}

