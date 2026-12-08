









use crate::media::util::{err, Result};


pub const INTRA_PLANAR: u32 = 0;
pub const INTRA_DC: u32 = 1;
pub const INTRA_ANGULAR_MIN: u32 = 2;
pub const INTRA_ANGULAR_MAX: u32 = 34;


const INTRA_PRED_ANGLE: [i32; 33] = [
    32, 26, 21, 17, 13, 9, 5, 2, 0, -2, -5, -9, -13, -17, -21, -26, -32, -26, -21, -17, -13, -9,
    -5, -2, 0, 2, 5, 9, 13, 17, 21, 26, 32,
];


const INV_ANGLE: [i32; 15] = [
    -4096, -1638, -910, -630, -482, -390, -315, -256, -315, -390, -482, -630, -910, -1638, -4096,
];


fn intra_hor_ver_dist_thres(n_tbs: usize) -> i32 {
    match n_tbs {
        8 => 7,
        16 => 1,
        _ => 0,
    }
}


#[derive(Clone, Copy, Debug)]
pub struct Flags {
    pub intra_boundary_filtering_disabled: bool,
    pub strong_intra_smoothing_enabled: bool,
    pub intra_smoothing_disabled: bool,
}


#[derive(Clone, Debug)]
pub struct Neighbours {
    
    pub left: Vec<i32>,
    pub left_available: Vec<bool>,
    
    pub top: Vec<i32>,
    pub top_available: Vec<bool>,
}

impl Neighbours {
    
    
    pub fn new(n_tbs: usize) -> Self {
        
        
        let len = 2 * n_tbs + 1;
        Neighbours {
            left: vec![0; len],
            left_available: vec![false; len],
            top: vec![0; len],
            top_available: vec![false; len],
        }
    }

    
    fn p_top(&self, x: i32) -> i32 {
        self.top[(x + 1) as usize]
    }

    fn p_left(&self, y: i32) -> i32 {
        self.left[(y + 1) as usize]
    }

    
    pub fn substitute(&mut self, n_tbs: usize, bit_depth: u32) {
        let all_unavailable = !self.top_available.iter().any(|a| *a)
            && !self.left_available.iter().any(|a| *a);
        if all_unavailable {
            let fill = 1i32 << (bit_depth - 1);
            self.top.iter_mut().for_each(|s| *s = fill);
            self.left.iter_mut().for_each(|s| *s = fill);
            self.top_available.iter_mut().for_each(|a| *a = true);
            self.left_available.iter_mut().for_each(|a| *a = true);
            return;
        }
        let last = 2 * n_tbs - 1;
        if !self.left_available[last] {
            
            let mut found = None;
            for y in (-1..=last as i32).rev() {
                if self.left_available[(y + 1) as usize] {
                    found = Some(self.p_left(y));
                    break;
                }
            }
            if found.is_none() {
                for x in 0..last {
                    if self.top_available[x + 1] {
                        found = Some(self.p_top(x as i32));
                        break;
                    }
                }
            }
            if let Some(v) = found {
                self.left[last] = v;
                self.left_available[last] = true;
            }
        }
        
        for y in (-1..=(last as i32 - 1)).rev() {
            let i = (y + 1) as usize;
            if !self.left_available[i] {
                self.left[i] = self.left[i + 1];
                self.left_available[i] = true;
            }
        }
        
        for x in 0..last {
            if !self.top_available[x + 1] {
                self.top[x + 1] = self.top[x];
                self.top_available[x + 1] = true;
            }
        }
        self.top_available.iter_mut().for_each(|a| *a = true);
        self.left_available.iter_mut().for_each(|a| *a = true);
    }

    
    
    pub fn filter(
        &self,
        n_tbs: usize,
        pred_mode: u32,
        c_idx: usize,
        bit_depth: u32,
        flags: Flags,
    ) -> Neighbours {
        let mut out = self.clone();
        let filter_flag = if pred_mode == INTRA_DC || n_tbs == 4 {
            false
        } else {
            let mode = pred_mode as i32;
            let min_dist = (mode - 26).abs().min((mode - 10).abs());
            min_dist > intra_hor_ver_dist_thres(n_tbs)
        };
        if !filter_flag {
            return out;
        }
        let last = 2 * n_tbs - 1;
        let bi_int = flags.strong_intra_smoothing_enabled
            && c_idx == 0
            && n_tbs == 32
            && (self.p_top(-1) + self.p_top(last as i32) - 2 * self.p_top(n_tbs as i32 - 1)).abs()
                < (1 << (bit_depth - 5))
            && (self.p_left(-1) + self.p_left(last as i32) - 2 * self.p_left(n_tbs as i32 - 1)).abs()
                < (1 << (bit_depth - 5));
        if bi_int {
            out.left[0] = self.left[0];
            out.top[0] = self.top[0];
            for y in 0..last {
                out.left[y + 1] =
                    ((63 - y as i32) * self.p_left(-1) + (y as i32 + 1) * self.p_left(last as i32) + 32) >> 6;
            }
            out.left[last + 1] = self.left[last + 1];
            for x in 0..last {
                out.top[x + 1] =
                    ((63 - x as i32) * self.p_top(-1) + (x as i32 + 1) * self.p_top(last as i32) + 32) >> 6;
            }
            out.top[last + 1] = self.top[last + 1];
        } else {
            out.left[0] = (self.p_left(0) + 2 * self.p_left(-1) + self.p_top(0) + 2) >> 2;
            out.top[0] = out.left[0];
            for y in 0..last {
                out.left[y + 1] =
                    (self.p_left(y as i32 + 1) + 2 * self.p_left(y as i32) + self.p_left(y as i32 - 1) + 2) >> 2;
            }
            out.left[last + 1] = self.left[last + 1];
            for x in 0..last {
                out.top[x + 1] =
                    (self.p_top(x as i32 + 1) + 2 * self.p_top(x as i32) + self.p_top(x as i32 - 1) + 2) >> 2;
            }
            out.top[last + 1] = self.top[last + 1];
        }
        out
    }

    
    
    pub fn predict(
        &self,
        n_tbs: usize,
        pred_mode: u32,
        c_idx: usize,
        bit_depth: u32,
        flags: Flags,
    ) -> Result<Vec<i32>> {
        if pred_mode == INTRA_PLANAR {
            Ok(self.planar(n_tbs))
        } else if pred_mode == INTRA_DC {
            Ok(self.dc(n_tbs, c_idx, flags))
        } else if (INTRA_ANGULAR_MIN..=INTRA_ANGULAR_MAX).contains(&pred_mode) {
            self.angular(n_tbs, pred_mode, c_idx, bit_depth, flags)
        } else {
            err(format!("hevc: intra prediction mode {} is outside 0..=34", pred_mode))
        }
    }

    
    fn planar(&self, n_tbs: usize) -> Vec<i32> {
        let n = n_tbs as i32;
        let mut out = vec![0i32; n_tbs * n_tbs];
        for y in 0..n_tbs {
            for x in 0..n_tbs {
                let v = (n - 1 - x as i32) * self.p_left(y as i32)
                    + (x as i32 + 1) * self.p_top(n as i32)
                    + (n - 1 - y as i32) * self.p_top(x as i32)
                    + (y as i32 + 1) * self.p_left(n as i32)
                    + n;
                out[y * n_tbs + x] = v >> (n_tbs.trailing_zeros() + 1);
            }
        }
        out
    }

    
    fn dc(&self, n_tbs: usize, c_idx: usize, flags: Flags) -> Vec<i32> {
        let mut sum = n_tbs as i32;
        for x in 0..n_tbs {
            sum += self.p_top(x as i32);
        }
        for y in 0..n_tbs {
            sum += self.p_left(y as i32);
        }
        let k = n_tbs.trailing_zeros();
        let dc_val = sum >> (k + 1);
        let mut out = vec![dc_val; n_tbs * n_tbs];
        if c_idx == 0 && !flags.intra_boundary_filtering_disabled && n_tbs < 32 {
            out[0] = (self.p_left(0) + 2 * dc_val + self.p_top(0) + 2) >> 2;
            for x in 1..n_tbs {
                out[x] = (self.p_top(x as i32) + 3 * dc_val + 2) >> 2;
            }
            for y in 1..n_tbs {
                out[y * n_tbs] = (self.p_left(y as i32) + 3 * dc_val + 2) >> 2;
            }
        }
        out
    }

    
    fn angular(
        &self,
        n_tbs: usize,
        pred_mode: u32,
        c_idx: usize,
        bit_depth: u32,
        flags: Flags,
    ) -> Result<Vec<i32>> {
        let n = n_tbs as i32;
        let angle = INTRA_PRED_ANGLE[(pred_mode - INTRA_ANGULAR_MIN) as usize];
        let inv_angle = if (11..=25).contains(&pred_mode) {
            INV_ANGLE[(pred_mode - 11) as usize]
        } else {
            0
        };
        let max = 1i32 << bit_depth;
        let clip = |v: i32| v.clamp(0, max - 1);
        let mut out = vec![0i32; n_tbs * n_tbs];
        if pred_mode >= 18 {
            
            let mut refv = vec![0i32; 3 * n_tbs + 1];
            // 3n+1 entries indexed at an offset of n, so the fill covers reference
            // positions -n through 2n. The widest read is c + i_idx + 2 + n with
            // i_idx = ((y+1)*angle)>>5, which at n = 4 and angle 26 lands on index 3n,
            // the last element; a negative angle reads at worst one index above the
            // lowest cell the extension writes. Every index read here is one the fill
            // writes, so nothing depends on the zeroed default.
            for x in 0..=n {
                refv[(x + n) as usize] = self.p_top(x - 1);
            }
            if angle < 0 {
                let low = (n * angle) >> 5;
                if low < -1 {
                    let mut x = -1;
                    while x >= low {
                        let off = (x * inv_angle + 128) >> 8;
                        refv[(x + n) as usize] = self.p_left(-1 + off);
                        x -= 1;
                    }
                }
            } else {
                for x in (n + 1)..=(2 * n) {
                    refv[(x + n) as usize] = self.p_top(x - 1);
                }
            }
            for y in 0..n_tbs {
                let i_idx = ((y as i32 + 1) * angle) >> 5;
                let i_fact = ((y as i32 + 1) * angle) & 31;
                for x in 0..n_tbs {
                    let a = refv[(x as i32 + i_idx + 1 + n) as usize];
                    let v = if i_fact != 0 {
                        let b = refv[(x as i32 + i_idx + 2 + n) as usize];
                        ((32 - i_fact) * a + i_fact * b + 16) >> 5
                    } else {
                        a
                    };
                    out[y * n_tbs + x] = v;
                }
            }
            if pred_mode == 26 && c_idx == 0 && n_tbs < 32 && !flags.intra_boundary_filtering_disabled {
                for y in 0..n_tbs {
                    out[y * n_tbs] = clip(self.p_top(0) + ((self.p_left(y as i32) - self.p_left(-1)) >> 1));
                }
            }
        } else {
            let mut refv = vec![0i32; 3 * n_tbs + 1];
            // 3n+1 entries indexed at an offset of n, so the fill covers reference
            // positions -n through 2n. The widest read is c + i_idx + 2 + n with
            // i_idx = ((y+1)*angle)>>5, which at n = 4 and angle 26 lands on index 3n,
            // the last element; a negative angle reads at worst one index above the
            // lowest cell the extension writes. Every index read here is one the fill
            // writes, so nothing depends on the zeroed default.
            for x in 0..=n {
                refv[(x + n) as usize] = self.p_left(x - 1);
            }
            if angle < 0 {
                let low = (n * angle) >> 5;
                if low < -1 {
                    let mut x = -1;
                    while x >= low {
                        let off = (x * inv_angle + 128) >> 8;
                        refv[(x + n) as usize] = self.p_top(-1 + off);
                        x -= 1;
                    }
                }
            } else {
                for x in (n + 1)..=(2 * n) {
                    refv[(x + n) as usize] = self.p_left(x - 1);
                }
            }
            for x in 0..n_tbs {
                let i_idx = ((x as i32 + 1) * angle) >> 5;
                let i_fact = ((x as i32 + 1) * angle) & 31;
                for y in 0..n_tbs {
                    let a = refv[(y as i32 + i_idx + 1 + n) as usize];
                    let v = if i_fact != 0 {
                        let b = refv[(y as i32 + i_idx + 2 + n) as usize];
                        ((32 - i_fact) * a + i_fact * b + 16) >> 5
                    } else {
                        a
                    };
                    out[y * n_tbs + x] = v;
                }
            }
            if pred_mode == 10 && c_idx == 0 && n_tbs < 32 && !flags.intra_boundary_filtering_disabled {
                for x in 0..n_tbs {
                    out[x] = clip(self.p_left(0) + ((self.p_top(x as i32) - self.p_left(-1)) >> 1));
                }
            }
        }
        Ok(out)
    }
}

