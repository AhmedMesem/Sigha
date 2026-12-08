
















#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Neighbours {
    pub top: bool,
    pub left: bool,
    pub top_left: bool,
}

impl Neighbours {
    
    pub const NONE: Neighbours = Neighbours { top: false, left: false, top_left: false };
    pub const ALL: Neighbours = Neighbours { top: true, left: true, top_left: true };
}




#[derive(Debug, Clone, Copy)]
pub struct Samples4x4 {
    pub top: [i32; 8],
    pub left: [i32; 5],
    pub top_left: i32,
    pub have: Neighbours,
    
    
    
    
    
    
    pub top_right: bool,
}

fn clip(v: i32) -> i32 {
    v.clamp(0, 255)
}




fn fill(s: &Samples4x4) -> ([i32; 8], [i32; 5], i32) {
    let mut top = s.top;
    let mut left = s.left;
    let mut top_left = s.top_left;
    match (s.have.top, s.have.left) {
        (true, true) => {
            if !s.top_right {
                for i in 4..8 {
                    top[i] = top[3];
                }
            }
        }
        (true, false) => {
            left = [top[0]; 5];
            top_left = top[0];
            if !s.top_right {
                for i in 4..8 {
                    top[i] = top[3];
                }
            }
        }
        (false, true) => {
            top = [left[0]; 8];
            top_left = left[0];
        }
        (false, false) => {
            top = [128; 8];
            left = [128; 5];
            top_left = 128;
        }
    }
    (top, left, top_left)
}














pub fn predict_chroma_dc(
    top: &[i32],
    left: &[i32],
    have: Neighbours,
    out: &mut [i32],
    size: usize,
) {
    let default_dc = 128;
    for y_o in (0..size).step_by(4) {
        for x_o in (0..size).step_by(4) {
            let sum_top = || top[x_o] + top[x_o + 1] + top[x_o + 2] + top[x_o + 3];
            let sum_left = || left[y_o] + left[y_o + 1] + left[y_o + 2] + left[y_o + 3];
            let dc = if x_o == 0 && y_o == 0 {
                if have.top && have.left {
                    (sum_top() + sum_left() + 4) >> 3
                } else if have.top {
                    (sum_top() + 2) >> 2
                } else if have.left {
                    (sum_left() + 2) >> 2
                } else {
                    default_dc
                }
            } else if y_o == 0 {
                if have.top {
                    (sum_top() + 2) >> 2
                } else if have.left {
                    (sum_left() + 2) >> 2
                } else {
                    default_dc
                }
            } else if x_o == 0 {
                if have.left {
                    (sum_left() + 2) >> 2
                } else if have.top {
                    (sum_top() + 2) >> 2
                } else {
                    default_dc
                }
            } else if have.top && have.left {
                (sum_top() + sum_left() + 4) >> 3
            } else if have.top {
                (sum_top() + 2) >> 2
            } else if have.left {
                (sum_left() + 2) >> 2
            } else {
                default_dc
            };
            for yy in 0..4 {
                for xx in 0..4 {
                    out[(y_o + yy) * size + x_o + xx] = dc;
                }
            }
        }
    }
}

pub fn predict_block(
    mode: u32,
    size: usize,
    top: &[i32],
    left: &[i32],
    top_left: i32,
    have: Neighbours,
    out: &mut [i32],
) {
    let (top_v, left_v) = match (have.top, have.left) {
        (true, true) => (top[0], left[0]),
        (true, false) => (top[0], top[0]),
        (false, true) => (left[0], left[0]),
        (false, false) => (128, 128),
    };
    match mode {
        
        0 => {
            for y in 0..size {
                for x in 0..size {
                    out[y * size + x] = if have.top { top[x] } else { 128 };
                }
            }
        }
        
        1 => {
            for y in 0..size {
                for x in 0..size {
                    out[y * size + x] = if have.left { left[y] } else { 128 };
                }
            }
        }
        
        2 => {
            let v = match (have.top, have.left) {
                (true, true) => {
                    let sum: i32 = top[..size].iter().sum::<i32>()
                        + left[..size].iter().sum::<i32>();
                    (sum + size as i32) / (2 * size as i32)
                }
                (true, false) => {
                    let sum: i32 = top[..size].iter().sum();
                    (sum + size as i32 / 2) / size as i32
                }
                (false, true) => {
                    let sum: i32 = left[..size].iter().sum();
                    (sum + size as i32 / 2) / size as i32
                }
                (false, false) => 128,
            };
            out[..size * size].fill(v);
        }
        
        
        
        
        
        
        
        
        
        
        _ => {
            let size_i = size as i32;
            let half = size / 2;
            if have.top && have.left && top.len() >= size && left.len() >= size {
                let p_top = |x: i32| -> i32 {
                    if x < 0 { top_left } else { top[x as usize] }
                };
                let p_left = |y: i32| -> i32 {
                    if y < 0 { top_left } else { left[y as usize] }
                };
                let mut h = 0i32;
                let mut v = 0i32;
                for i in 0..half {
                    let w = (i + 1) as i32;
                    
                    h += w * (p_top((half + i) as i32) - p_top((half as i32 - 2) - i as i32));
                    
                    v += w * (p_left((half + i) as i32) - p_left((half as i32 - 2) - i as i32));
                }
                
                
                
                
                
                let a = 16 * (left[size - 1] + top[size - 1]);
                let coef = if size == 16 { 5 } else { 34 };
                let b = (coef * h + 32) >> 6;
                let c = (coef * v + 32) >> 6;
                let centre = half as i32 - 1;
                for y in 0..size_i {
                    for x in 0..size_i {
                        
                        let pred = (a + b * (x - centre) + c * (y - centre) + 16) >> 5;
                        out[(y * size_i + x) as usize] = clip(pred);
                    }
                }
            } else {
                
                
                let v = (top_v + left_v) / 2;
                out[..size * size].fill(v);
            }
        }
    }
}



pub fn predict_4x4(mode: u32, s: &Samples4x4, out: &mut [i32; 16]) {
    let (top, left, tl) = fill(s);
    
    
    
    
    
    let pt = |x: i32| -> i32 {
        if x < 0 {
            tl
        } else {
            top[x as usize]
        }
    };
    let pl = |y: i32| -> i32 {
        if y < 0 {
            tl
        } else {
            left[y as usize]
        }
    };
    if mode == 2 {
        
        let v = match (s.have.top, s.have.left) {
            (true, true) => {
                (top[0] + top[1] + top[2] + top[3] + left[0] + left[1] + left[2] + left[3] + 4) >> 3
            }
            (true, false) => (top[0] + top[1] + top[2] + top[3] + 2) >> 2,
            (false, true) => (left[0] + left[1] + left[2] + left[3] + 2) >> 2,
            (false, false) => 128,
        };
        out.fill(v);
        return;
    }
    for y in 0..4i32 {
        for x in 0..4i32 {
            let pred = match mode {
                0 => pt(x),
                1 => pl(y),
                3 => {
                    
                    if x == 3 && y == 3 {
                        (pt(6) + 3 * pt(7) + 2) >> 2
                    } else {
                        (pt(x + y) + 2 * pt(x + y + 1) + pt(x + y + 2) + 2) >> 2
                    }
                }
                4 => {
                    
                    if x > y {
                        (pt(x - y - 2) + 2 * pt(x - y - 1) + pt(x - y) + 2) >> 2
                    } else if x < y {
                        (pl(y - x - 2) + 2 * pl(y - x - 1) + pl(y - x) + 2) >> 2
                    } else {
                        (pt(0) + 2 * tl + pl(0) + 2) >> 2
                    }
                }
                5 => {
                    
                    let z = 2 * x - y;
                    let h = y >> 1;
                    if z >= 0 && z % 2 == 0 {
                        (pt(x - h - 1) + pt(x - h) + 1) >> 1
                    } else if z > 0 {
                        (pt(x - h - 2) + 2 * pt(x - h - 1) + pt(x - h) + 2) >> 2
                    } else if z == -1 {
                        (pl(0) + 2 * tl + pt(0) + 2) >> 2
                    } else {
                        (pl(y - 1) + 2 * pl(y - 2) + pl(y - 3) + 2) >> 2
                    }
                }
                6 => {
                    
                    let z = 2 * y - x;
                    let h = x >> 1;
                    if z >= 0 && z % 2 == 0 {
                        (pl(y - h - 1) + pl(y - h) + 1) >> 1
                    } else if z > 0 {
                        (pl(y - h - 2) + 2 * pl(y - h - 1) + pl(y - h) + 2) >> 2
                    } else if z == -1 {
                        (pl(0) + 2 * tl + pt(0) + 2) >> 2
                    } else {
                        (pt(x - 1) + 2 * pt(x - 2) + pt(x - 3) + 2) >> 2
                    }
                }
                7 => {
                    
                    let h = y >> 1;
                    if y % 2 == 0 {
                        (pt(x + h) + pt(x + h + 1) + 1) >> 1
                    } else {
                        (pt(x + h) + 2 * pt(x + h + 1) + pt(x + h + 2) + 2) >> 2
                    }
                }
                8 => {
                    
                    let z = x + 2 * y;
                    let h = x >> 1;
                    if z % 2 == 0 && z < 6 {
                        (pl(y + h) + pl(y + h + 1) + 1) >> 1
                    } else if z < 5 {
                        (pl(y + h) + 2 * pl(y + h + 1) + pl(y + h + 2) + 2) >> 2
                    } else if z == 5 {
                        (pl(2) + 3 * pl(3) + 2) >> 2
                    } else {
                        pl(3)
                    }
                }
                _ => return,
            };
            out[(y * 4 + x) as usize] = clip(pred);
        }
    }
}

