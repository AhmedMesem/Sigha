use super::frame::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mv {
    pub x: i32,
    pub y: i32,
}

impl Mv {
    pub const ZERO: Mv = Mv { x: 0, y: 0 };

    pub fn new(x: i32, y: i32) -> Mv {
        Mv { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Neighbour {
    pub available: bool,
    pub ref_idx: i32,
    pub mv: Mv,
}

impl Neighbour {
    pub const UNAVAILABLE: Neighbour =
        Neighbour { available: false, ref_idx: -1, mv: Mv::ZERO };

    pub fn inter(ref_idx: u32, mv: Mv) -> Neighbour {
        Neighbour { available: true, ref_idx: ref_idx as i32, mv }
    }

    pub fn no_prediction() -> Neighbour {
        Neighbour { available: true, ref_idx: -1, mv: Mv::ZERO }
    }
}

fn median3(a: i32, b: i32, c: i32) -> i32 {
    let lo = a.min(b.min(c));
    let hi = a.max(b.max(c));
    a + b + c - lo - hi
}

pub fn predict(a: Neighbour, b: Neighbour, c: Neighbour, ref_idx: u32) -> Mv {
    let (a, b, c) = if !b.available && !c.available && a.available {
        (a, a, a)
    } else {
        (a, b, c)
    };
    let want = ref_idx as i32;
    let a_match = a.available && a.ref_idx == want;
    let b_match = b.available && b.ref_idx == want;
    let c_match = c.available && c.ref_idx == want;
    match (a_match as u32) + (b_match as u32) + (c_match as u32) {
        1 if a_match => a.mv,
        1 if b_match => b.mv,
        1 => c.mv,
        _ => Mv::new(
            median3(a.mv.x, b.mv.x, c.mv.x),
            median3(a.mv.y, b.mv.y, c.mv.y),
        ),
    }
}

pub fn skip(a: Neighbour, b: Neighbour, c: Neighbour) -> Mv {
    if !a.available || !b.available {
        return Mv::ZERO;
    }
    if a.ref_idx == 0 && a.mv == Mv::ZERO {
        return Mv::ZERO;
    }
    if b.ref_idx == 0 && b.mv == Mv::ZERO {
        return Mv::ZERO;
    }
    predict(a, b, c, 0)
}

fn at(frame: &Frame, plane: usize, x: i32, y: i32) -> i32 {
    frame.sample(plane, x.max(0) as usize, y.max(0) as usize) as i32
}

fn tap6(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    a - 5 * b + 20 * c + 20 * d - 5 * e + f
}

fn clip(v: i32) -> i32 {
    v.max(0).min(255)
}

pub fn luma_block(ref_frame: &Frame, x0: i32, y0: i32, w: usize, h: usize, mv: Mv) -> Vec<i32> {
    let ix = x0 + (mv.x >> 2);
    let iy = y0 + (mv.y >> 2);
    let fx = mv.x & 3;
    let fy = mv.y & 3;
    let g = |x: i32, y: i32| at(ref_frame, 0, ix + x, iy + y);
    
    let b1 = |x: i32, y: i32| {
        tap6(g(x - 2, y), g(x - 1, y), g(x, y), g(x + 1, y), g(x + 2, y), g(x + 3, y))
    };
    
    let h1 = |x: i32, y: i32| {
        tap6(g(x, y - 2), g(x, y - 1), g(x, y), g(x, y + 1), g(x, y + 2), g(x, y + 3))
    };
    let half = |v: i32| clip((v + 16) >> 5);
    let mut out = vec![0i32; w * h];
    for y in 0..i32::try_from(h).expect("a block is at most 16 rows") {
        for x in 0..i32::try_from(w).expect("a block is at most 16 columns") {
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
                
                let j = clip(
                    (tap6(b1(x, y - 2), b1(x, y - 1), b1(x, y), b1(x, y + 1), b1(x, y + 2), b1(x, y + 3))
                        + 512)
                        >> 10,
                );
                match fy {
                    1 => (half(b1(x, y)) + j + 1) >> 1,
                    2 => j,
                    _ => (half(b1(x, y + 1)) + j + 1) >> 1,
                }
            } else if fy == 2 {
                
                let j = clip(
                    (tap6(h1(x - 2, y), h1(x - 1, y), h1(x, y), h1(x + 1, y), h1(x + 2, y), h1(x + 3, y))
                        + 512)
                        >> 10,
                );
                let side = if fx == 1 { h1(x, y) } else { h1(x + 1, y) };
                (half(side) + j + 1) >> 1
            } else {
                
                let by = if fy == 1 { y } else { y + 1 };
                let hx = if fx == 1 { x } else { x + 1 };
                (half(b1(x, by)) + half(h1(hx, y)) + 1) >> 1
            };
            out[(y as usize) * w + x as usize] = clip(v);
        }
    }
    out
}

pub fn chroma_block(
    ref_frame: &Frame,
    plane: usize,
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    mv: Mv,
) -> Vec<i32> {
    let ix = x0 + (mv.x >> 3);
    let iy = y0 + (mv.y >> 3);
    let fx = mv.x & 7;
    let fy = mv.y & 7;
    let mut out = vec![0i32; w * h];
    if fx == 0 && fy == 0 {
        for y in 0..i32::try_from(h).expect("a block is at most 16 rows") {
            for x in 0..i32::try_from(w).expect("a block is at most 16 columns") {
                out[(y as usize) * w + x as usize] = at(ref_frame, plane, ix + x, iy + y);
            }
        }
        return out;
    }
    let c00 = (8 - fx) * (8 - fy);
    let c10 = fx * (8 - fy);
    let c01 = (8 - fx) * fy;
    let c11 = fx * fy;
    for y in 0..i32::try_from(h).expect("a block is at most 16 rows") {
        for x in 0..i32::try_from(w).expect("a block is at most 16 columns") {
            let a = at(ref_frame, plane, ix + x, iy + y);
            let b = at(ref_frame, plane, ix + x + 1, iy + y);
            let c = at(ref_frame, plane, ix + x, iy + y + 1);
            let d = at(ref_frame, plane, ix + x + 1, iy + y + 1);
            out[(y as usize) * w + x as usize] =
                clip((c00 * a + c10 * b + c01 * c + c11 * d + 32) >> 6);
        }
    }
    out
}
