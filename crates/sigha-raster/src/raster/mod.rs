//! One rasteriser: the single place a shape becomes pixels.
//!
//! [`span`] walks a triangle row by row with the top-left fill rule and is the
//! point sampler. [`coverage`] turns a path, or a fan of triangles, into an
//! 8-bit coverage tile. [`blend_over`] composites a source over a destination,
//! [`Mask`] and [`Scissor`] clip, and the gradient below is the two-stop axial
//! form a page shading and a UI fill share.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Pt { x, y }
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    
    pub spans: u64,
    
    pub tris: u64,
    
    pub px_tests: u64,
    
    pub edge_tests: u64,
    
    pub covered: u64,
    
    pub taps: u64,
    
    pub solid: u64,
    
    pub opaque: u64,
    
    pub px_tests_hi: u64,
    pub edge_tests_hi: u64,
    pub covered_hi: u64,
}

impl Stats {
    pub fn merge(&mut self, o: Stats) {
        self.spans += o.spans;
        self.tris += o.tris;
        self.px_tests += o.px_tests;
        self.edge_tests += o.edge_tests;
        self.covered += o.covered;
        self.taps += o.taps;
        self.solid += o.solid;
        self.opaque += o.opaque;
        self.px_tests_hi += o.px_tests_hi;
        self.edge_tests_hi += o.edge_tests_hi;
        self.covered_hi += o.covered_hi;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Triangle {
    p0: Pt,
    p1: Pt,
    p2: Pt,
    inv_d: f32,
    
    tl0: bool,
    tl1: bool,
    tl2: bool,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl Triangle {
    
    pub fn new(a: Pt, b: Pt, c: Pt) -> Option<(Triangle, bool)> {
        let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
        if d.abs() < 1e-9 {
            return None;
        }
        let swapped = d < 0.0;
        let (p0, p1, p2) = if swapped { (a, c, b) } else { (a, b, c) };
        let mut t = Triangle {
            p0,
            p1,
            p2,
            inv_d: 1.0 / d.abs(),
            tl0: false,
            tl1: false,
            tl2: false,
            min_x: p0.x.min(p1.x).min(p2.x),
            min_y: p0.y.min(p1.y).min(p2.y),
            max_x: p0.x.max(p1.x).max(p2.x),
            max_y: p0.y.max(p1.y).max(p2.y),
        };
        for e in 0..3 {
            let (a, b) = match e {
                0 => (t.p1, t.p2),
                1 => (t.p2, t.p0),
                _ => (t.p0, t.p1),
            };
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let tl = dy < 0.0 || (dy == 0.0 && dx > 0.0);
            match e {
                0 => t.tl0 = tl,
                1 => t.tl1 = tl,
                _ => t.tl2 = tl,
            }
        }
        Some((t, swapped))
    }

    pub fn points(&self) -> [Pt; 3] {
        [self.p0, self.p1, self.p2]
    }

    fn tl(&self, i: usize) -> bool {
        match i {
            0 => self.tl0,
            1 => self.tl1,
            _ => self.tl2,
        }
    }

    #[inline]
    pub fn edge_val(&self, i: usize, px: f32, py: f32) -> f32 {
        match i {
            0 => {
                ((self.p1.y - self.p2.y) * (px - self.p2.x)
                    + (self.p2.x - self.p1.x) * (py - self.p2.y))
                    * self.inv_d
            }
            1 => {
                ((self.p2.y - self.p0.y) * (px - self.p2.x)
                    + (self.p0.x - self.p2.x) * (py - self.p2.y))
                    * self.inv_d
            }
            _ => {
                ((self.p0.y - self.p1.y) * (px - self.p1.x)
                    + (self.p1.x - self.p0.x) * (py - self.p1.y))
                    * self.inv_d
            }
        }
    }

    #[inline]
    pub fn weights(&self, px: f32, py: f32) -> (f32, f32, f32) {
        (
            self.edge_val(0, px, py),
            self.edge_val(1, px, py),
            self.edge_val(2, px, py),
        )
    }

    #[inline]
    pub fn cond(&self, i: usize, px: f32, py: f32) -> bool {
        let l = self.edge_val(i, px, py);
        l > 0.0 || (l == 0.0 && self.tl(i))
    }

    #[inline]
    pub fn covers(&self, px: f32, py: f32) -> Option<(f32, f32, f32)> {
        let (l0, l1, l2) = self.weights(px, py);
        let inside = (l0 > 0.0 || (l0 == 0.0 && self.tl0))
            && (l1 > 0.0 || (l1 == 0.0 && self.tl1))
            && (l2 > 0.0 || (l2 == 0.0 && self.tl2));
        if inside {
            Some((l0, l1, l2))
        } else {
            None
        }
    }

    #[inline]
    pub fn row_span(
        &self,
        py: f32,
        x_lo: i32,
        x_hi: i32,
        hi_class: bool,
        stats: &mut Stats,
    ) -> Option<(i32, i32)> {
        let (mut lo, mut hi) = (x_lo, x_hi);
        for i in 0..3 {
            
            let (a, bx, by, c) = match i {
                0 => (
                    self.p1.y - self.p2.y,
                    self.p2.x,
                    self.p2.y,
                    self.p2.x - self.p1.x,
                ),
                1 => (
                    self.p2.y - self.p0.y,
                    self.p2.x,
                    self.p2.y,
                    self.p0.x - self.p2.x,
                ),
                _ => (
                    self.p0.y - self.p1.y,
                    self.p1.x,
                    self.p1.y,
                    self.p1.x - self.p0.x,
                ),
            };
            if a == 0.0 {
                
                stats.edge_tests += 1;
                if hi_class {
                    stats.edge_tests_hi += 1;
                }
                if !self.cond(i, lo as f32 + 0.5, py) {
                    return None;
                }
                continue;
            }
            let x_c = bx - c * (py - by) / a;
            if a > 0.0 {
                
                let mut k = ((x_c - 0.5).floor() as i32).max(lo);
                stats.edge_tests += 1;
                if hi_class {
                    stats.edge_tests_hi += 1;
                }
                while k <= hi && !self.cond(i, k as f32 + 0.5, py) {
                    k += 1;
                    stats.edge_tests += 1;
                    if hi_class {
                        stats.edge_tests_hi += 1;
                    }
                }
                while k > lo && self.cond(i, k as f32 - 0.5, py) {
                    k -= 1;
                    stats.edge_tests += 1;
                    if hi_class {
                        stats.edge_tests_hi += 1;
                    }
                }
                lo = k;
            } else {
                
                let mut k = ((x_c - 0.5).ceil() as i32).min(hi);
                stats.edge_tests += 1;
                if hi_class {
                    stats.edge_tests_hi += 1;
                }
                while k >= lo && !self.cond(i, k as f32 + 0.5, py) {
                    k -= 1;
                    stats.edge_tests += 1;
                    if hi_class {
                        stats.edge_tests_hi += 1;
                    }
                }
                while k < hi && self.cond(i, k as f32 + 1.5, py) {
                    k += 1;
                    stats.edge_tests += 1;
                    if hi_class {
                        stats.edge_tests_hi += 1;
                    }
                }
                hi = k;
            }
            if lo > hi {
                return None;
            }
        }
        if lo > hi { None } else { Some((lo, hi)) }
    }
}

#[derive(Default)]
pub struct SpanWalk {
    hits: Vec<(usize, i32, i32)>,
    taken: Vec<(i32, i32)>,
    segs: Vec<(i32, i32)>,
    rest: Vec<(i32, i32)>,
    out: Vec<(usize, i32, i32)>,
}

impl SpanWalk {
    pub fn new() -> Self {
        SpanWalk {
            hits: Vec::with_capacity(8),
            taken: Vec::with_capacity(4),
            segs: Vec::with_capacity(8),
            rest: Vec::with_capacity(8),
            out: Vec::with_capacity(8),
        }
    }

    pub fn row(
        &mut self,
        tris: &[Triangle],
        py: f32,
        x_lo: i32,
        x_hi: i32,
        hi_class: bool,
        stats: &mut Stats,
    ) -> &[(usize, i32, i32)] {
        self.hits.clear();
        self.out.clear();
        for (ti, t) in tris.iter().enumerate() {
            if py < t.min_y || py > t.max_y {
                continue;
            }
            if let Some((lo, hi)) = t.row_span(py, x_lo, x_hi, hi_class, stats) {
                self.hits.push((ti, lo, hi));
            }
        }
        if self.hits.is_empty() {
            return &self.out;
        }
        self.taken.clear();
        for (ti, lo, hi) in self.hits.iter().copied() {
            
            self.segs.clear();
            self.segs.push((lo, hi));
            for (clo, chi) in self.taken.iter().copied() {
                self.rest.clear();
                for idx in 0..self.segs.len() {
                    let (slo, shi) = match self.segs.get(idx) {
                        Some(&s) => s,
                        None => continue,
                    };
                    if chi < slo || clo > shi {
                        self.rest.push((slo, shi));
                        continue;
                    }
                    if slo < clo {
                        self.rest.push((slo, clo - 1));
                    }
                    if shi > chi {
                        self.rest.push((chi + 1, shi));
                    }
                }
                std::mem::swap(&mut self.segs, &mut self.rest);
            }
            self.taken.push((lo, hi));
            for (slo, shi) in self.segs.iter().copied() {
                self.out.push((ti, slo, shi));
            }
        }
        &self.out
    }
}

#[inline]
pub fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
/// Blend `src` over `dst`.
///
/// Two primitives whose coverage reaches the same pixel are blended one after
/// the other, so that pixel reads 1 - (1-a)(1-b) rather than 1. Where two shapes
/// abut and the shared edge falls inside a pixel the loss is a*b: at most a
/// quarter of full scale (64 of 255), at a = b = 0.5, and nothing at all where
/// the edge falls on a pixel boundary. A corner where four shapes meet loses
/// more, because four coverages are blended in turn: the worst pixel of a grid
/// at a fractional pitch reads 0.686 where the union is 1.000, a loss of 0.314
/// (80 of 255), from coverages of 0.298, 0.298, 0.204 and 0.204, and four equal
/// quarters would lose 1 - (3/4)^4, about 0.68.
///
/// Measured on that grid: at a whole-pixel pitch 0 pixels differ from the sum;
/// at a fractional pitch 6.15% to 23.44% of pixels differ, 0.21 of full scale on
/// average over the affected pixels. This is the blend, not a defect in any one
/// producer: a shape split into two, or two shapes that tile a surface, both
/// show it. It is why the interface does not show it, because panels and tables
/// align to whole pixels, and why the mesh preview and the drawing export do.
pub fn blend_over(dst: &mut [u8; 4], src: [f32; 4]) {
    if src[3] == 1.0 {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = to_u8(s);
        }
        return;
    }
    let inv = 1.0 - src[3];
    for (d, s) in dst.iter_mut().zip(src) {
        let dv = *d as f32 / 255.0;
        *d = to_u8(s + dv * inv);
    }
}

#[inline]
pub fn blend_over_at(fb: &mut [u8], at: usize, src: [f32; 4]) {
    sigha_guardmax::law!(limits, unclassified);
    let end = match at.checked_add(4) {
        Some(e) => e,
        None => return,
    };
    
    let px = match fb.get_mut(at..end).map(<&mut [u8; 4]>::try_from) {
        Some(Ok(px)) => px,
        _ => return,
    };
    blend_over(px, src);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scissor {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Scissor {
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Scissor { x0, y0, x1, y1 }
    }

    pub fn intersect(self, o: Scissor) -> Scissor {
        Scissor {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    pub fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn surface(w: u32, h: u32) -> Scissor {
        Scissor::new(0, 0, w as i32, h as i32)
    }
}

#[derive(Debug, Clone)]
pub struct Mask {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

impl Mask {
    
    pub fn new(w: u32, h: u32) -> Mask {
        let len = (w as usize).saturating_mul(h as usize);
        Mask {
            w,
            h,
            data: vec![0u8; len],
        }
    }

    pub fn width(&self) -> u32 {
        self.w
    }

    pub fn height(&self) -> u32 {
        self.h
    }

    pub fn get(&self, x: u32, y: u32) -> u8 {
        if x >= self.w || y >= self.h {
            return 0;
        }
        let i = y as usize * self.w as usize + x as usize;
        self.data.get(i).copied().unwrap_or(0)
    }

    pub fn set(&mut self, x: u32, y: u32, v: u8) -> bool {
        if x >= self.w || y >= self.h {
            return false;
        }
        let i = y as usize * self.w as usize + x as usize;
        match self.data.get_mut(i) {
            Some(slot) => {
                *slot = v;
                true
            }
            None => false,
        }
    }

    pub fn multiply(&mut self, x: u32, y: u32, m: u8) {
        let cur = self.get(x, y);
        let v = (cur as u32 * m as u32 / 255) as u8;
        self.set(x, y, v);
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    pub fn area_coverage(&self, dw: u32, dh: u32, x: u32, y: u32) -> u8 {
        mask_area_coverage(&self.data, self.w, self.h, dw, dh, x, y)
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.data
    }
}

pub fn mask_area_coverage(mask: &[u8], mw: u32, mh: u32, dw: u32, dh: u32, x: u32, y: u32) -> u8 {
    if mw == 0 || mh == 0 || dw == 0 || dh == 0 || x >= dw || y >= dh {
        return 0;
    }
    if mw == dw && mh == dh {
        return mask.get(y as usize * mw as usize + x as usize).copied().unwrap_or(0);
    }
    let sx = mw as f32 / dw as f32;
    let sy = mh as f32 / dh as f32;
    let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
    let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
    let tx0 = x0.floor().max(0.0) as u32;
    let tx1 = (x1.ceil() as u32).min(mw);
    let ty0 = y0.floor().max(0.0) as u32;
    let ty1 = (y1.ceil() as u32).min(mh);
    let mut sum = 0.0f32;
    let mut area = 0.0f32;
    for ty in ty0..ty1 {
        let wy = y1.min(ty as f32 + 1.0) - y0.max(ty as f32);
        if wy <= 0.0 {
            continue;
        }
        for tx in tx0..tx1 {
            let wx = x1.min(tx as f32 + 1.0) - x0.max(tx as f32);
            if wx <= 0.0 {
                continue;
            }
            let v = mask.get(ty as usize * mw as usize + tx as usize).copied().unwrap_or(0);
            sum += v as f32 * wx * wy;
            area += wx * wy;
        }
    }
    if area <= 0.0 {
        return 0;
    }
    to_u8(sum / area / 255.0)
}


mod coverage;

pub use coverage::{
    fill_edges, fill_edges_bbox, fill_edges_bbox_rule, fill_edges_rule, fill_rect_rule, poly_edges,
    tri_edges, Coverage, Edge, Rule, SS,
};
