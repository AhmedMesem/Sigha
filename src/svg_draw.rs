use crate::pix::Rgb8;
use crate::svg::{BlendMode, Clip, Filter, FillRule, FxInput, FxNode, Gradient, Mat, Paint, Path, Scene, Seg, Spread, Units};
use sigha_raster::raster::{fill_edges_bbox_rule, poly_edges, Coverage, Rule};
use std::collections::HashMap;

pub const FLATTEN_TOLERANCE: f32 = 0.2;

pub struct Target {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Target {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        if x >= self.w || y >= self.h {
            return [0, 0, 0];
        }
        let i = ((y * self.w + x) * 3) as usize;
        match self.data.get(i..i + 3) {
            Some(s) => [s[0], s[1], s[2]],
            None => [0, 0, 0],
        }
    }

    pub fn into_rgb8(self) -> Option<Rgb8> {
        Rgb8::from_raw(self.w, self.h, self.data)
    }
}

fn invert(m: Mat) -> Option<Mat> {
    let [a, b, c, d, e, f] = m.0;
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let k = 1.0 / det;
    Some(Mat([d * k, -b * k, -c * k, a * k, (c * f - d * e) * k, (b * e - a * f) * k]))
}

fn unit_box(loops: &[Vec<(f32, f32)>]) -> Mat {
    let mut lo = (f32::MAX, f32::MAX);
    let mut hi = (f32::MIN, f32::MIN);
    for l in loops {
        for &(x, y) in l {
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
    }
    if !(lo.0.is_finite() && hi.0.is_finite()) {
        return Mat::ID;
    }
    Mat([hi.0 - lo.0, 0.0, 0.0, hi.1 - lo.1, lo.0, lo.1])
}

fn stops_at(stops: &[crate::svg::Stop], t: f32) -> [f32; 4] {
    let Some(first) = stops.first() else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    if t <= first.offset {
        return first.color;
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.offset {
            let span = b.offset - a.offset;
            let u = if span <= 0.0 { 0.0 } else { (t - a.offset) / span };
            let mut out = [0.0f32; 4];
            for k in 0..4 {
                out[k] = a.color[k] + (b.color[k] - a.color[k]) * u;
            }
            return out;
        }
    }
    stops[stops.len() - 1].color
}

fn sample(g: &Gradient, p: (f32, f32)) -> [f32; 4] {
    let t = if g.linear {
        let (dx, dy) = (g.x2 - g.x1, g.y2 - g.y1);
        let len2 = dx * dx + dy * dy;
        if len2 <= 0.0 {
            0.0
        } else {
            ((p.0 - g.x1) * dx + (p.1 - g.y1) * dy) / len2
        }
    } else {
        // The radial gradient is a cone from the focus: t is the fraction of
        // the way along the ray from the focus to the point where that ray
        // crosses the circle, so t = 1 / s where focus + s * (p - focus) lies
        // on the circle. With the focus at the centre this is the plain
        // distance over the radius, which is the case fx and fy leave alone.
        let (vx, vy) = (g.fx - g.cx, g.fy - g.cy);
        let (dx, dy) = (p.0 - g.fx, p.1 - g.fy);
        let a = dx * dx + dy * dy;
        if g.r <= 0.0 || a <= 0.0 {
            0.0
        } else {
            let b = 2.0 * (dx * vx + dy * vy);
            let c = vx * vx + vy * vy - g.r * g.r;
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                1.0
            } else {
                let s = (-b + disc.sqrt()) / (2.0 * a);
                if s <= 0.0 { 0.0 } else { 1.0 / s }
            }
        }
    };
    let t = match g.spread {
        Spread::Pad => t.clamp(0.0, 1.0),
        Spread::Repeat => t.rem_euclid(1.0),
        Spread::Reflect => {
            let u = t.rem_euclid(2.0);
            if u > 1.0 { 2.0 - u } else { u }
        }
    };
    stops_at(&g.stops, t)
}

fn blend_gradient(data: &mut [u8], w: u32, cov: &Coverage, g: &Gradient, inv: Mat, opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    for row in 0..cov.h {
        let y = cov.y + row;
        for col in 0..cov.w {
            let c = match cov.data.get((row * cov.w + col) as usize) {
                Some(v) => *v,
                None => continue,
            };
            if c == 0 {
                continue;
            }
            let x = cov.x + col;
            let (gx, gy) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
            let rgba = sample(g, (gx, gy));
            let alpha = rgba[3].clamp(0.0, 1.0) * opacity;
            if alpha <= 0.0 {
                continue;
            }
            let a = c as f32 / 255.0 * alpha;
            let i = ((y * w + x) * 3) as usize;
            for (k, &rg) in rgba.iter().enumerate().take(3) {
                let Some(dst) = data.get(i + k).copied() else { continue };
                let out = rg.clamp(0.0, 1.0) * a + (dst as f32 / 255.0) * (1.0 - a);
                if let Some(slot) = data.get_mut(i + k) {
                    *slot = (out.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_coverage(
    data: &mut [u8],
    w: u32,
    cov: &Coverage,
    paint: &Paint,
    scene: &Scene,
    loops: &[Vec<(f32, f32)>],
    m: Mat,
    opacity: f32,
) {
    match paint {
        Paint::Solid(rgba) => blend(data, w, cov, *rgba, opacity),
        Paint::Ref(id) => {
            let Some(g) = scene.gradients.iter().find(|g| &g.id == id) else {
                return;
            };
            let to_user = match g.units {
                Units::UserSpace => g.ctm,
                Units::BoundingBox => unit_box(loops).then(g.ctm),
            };
            let Some(inv) = invert(m.then(to_user)) else {
                return;
            };
            blend_gradient(data, w, cov, g, inv, opacity);
        }
    }
}

fn disc(cx: f32, cy: f32, r: f32, out: &mut Vec<Vec<(f32, f32)>>) {
    const N: usize = 24;
    let mut v = Vec::with_capacity(N);
    for i in 0..N {
        let a = i as f32 * std::f32::consts::TAU / N as f32;
        v.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    out.push(v);
}

/// Cut a polyline into the runs a dash pattern keeps. The pattern repeats; an
/// odd count is duplicated first, as the spec says, so every cycle has the same
/// on and off lengths.
fn dash_split(poly: &[(f32, f32)], dash: &[f32], offset: f32, closed: bool) -> Vec<Vec<(f32, f32)>> {
    let mut pts: Vec<(f32, f32)> = poly.to_vec();
    if closed && pts.len() > 1 {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        if (a.0 - b.0).abs() > 1e-6 || (a.1 - b.1).abs() > 1e-6 {
            pts.push(a);
        }
    }
    let mut pattern: Vec<f32> = dash.to_vec();
    if pattern.len() % 2 == 1 {
        pattern.extend_from_slice(dash);
    }
    let cycle: f32 = pattern.iter().sum();
    if pattern.is_empty() || !(cycle > 0.0) || pts.len() < 2 {
        return vec![pts];
    }
    let mut idx = 0usize;
    let mut remaining = pattern[0];
    let mut on = true;
    let mut skip = offset.rem_euclid(cycle);
    let mut guard = 0;
    while skip > 0.0 && guard < 100000 {
        guard += 1;
        if skip >= remaining {
            skip -= remaining;
            let mut hops = 0;
            loop {
                idx = (idx + 1) % pattern.len();
                remaining = pattern[idx];
                on = idx.is_multiple_of(2);
                hops += 1;
                if remaining > 1e-9 || hops >= pattern.len() {
                    break;
                }
            }
        } else {
            remaining -= skip;
            skip = 0.0;
        }
    }
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = if on { vec![pts[0]] } else { Vec::new() };
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
        if seg <= 0.0 {
            continue;
        }
        let mut done = 0.0f32;
        let mut steps = 0;
        while done < seg - 1e-9 && steps < 10000 {
            steps += 1;
            let take = remaining.min(seg - done);
            done += take;
            remaining -= take;
            let t = (done / seg).clamp(0.0, 1.0);
            let q = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if on {
                cur.push(q);
            }
            if remaining <= 1e-9 {
                if on && cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                let mut hops = 0;
                loop {
                    idx = (idx + 1) % pattern.len();
                    remaining = pattern[idx];
                    on = idx.is_multiple_of(2);
                    hops += 1;
                    if remaining > 1e-9 || hops >= pattern.len() {
                        break;
                    }
                }
                if on {
                    cur = vec![q];
                }
            }
        }
    }
    if on && cur.len() > 1 {
        out.push(cur);
    }
    out
}

fn stroke_loops(
    polys: &[Vec<(f32, f32)>],
    closed: bool,
    width: f32,
    cap: u8,
    join: u8,
    miter_limit: f32,
) -> Vec<Vec<(f32, f32)>> {
    let h = width * 0.5;
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    if !(h > 0.0) {
        return out;
    }
    for p in polys {
        if p.len() < 2 {
            continue;
        }
        let n = p.len();
        let last = if closed { n } else { n - 1 };
        for i in 0..last {
            let (ax, ay) = p[i];
            let (bx, by) = p[(i + 1) % n];
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= 0.0 {
                continue;
            }
            let (nx, ny) = (-dy / len, dx / len);
            out.push(vec![
                (ax + nx * h, ay + ny * h),
                (bx + nx * h, by + ny * h),
                (bx - nx * h, by - ny * h),
                (ax - nx * h, ay - ny * h),
            ]);
        }
        let interior = if closed { 0..n } else { 1..n.saturating_sub(1) };
        for i in interior {
            let (px, py) = p[(i + n - 1) % n];
            let (vx, vy) = p[i];
            let (qx, qy) = p[(i + 1) % n];
            let (u1x, u1y) = norm(vx - px, vy - py);
            let (u2x, u2y) = norm(qx - vx, qy - vy);
            if u1x == 0.0 && u1y == 0.0 || u2x == 0.0 && u2y == 0.0 {
                continue;
            }
            let cross = u1x * u2y - u1y * u2x;
            if cross.abs() < 1e-6 {
                continue;
            }
            let side = if cross > 0.0 { 1.0 } else { -1.0 };
            let (n1x, n1y) = (-u1y * side, u1x * side);
            let (n2x, n2y) = (-u2y * side, u2x * side);
            let d = n1x * n2x + n1y * n2y;
            let ratio = if 1.0 + d > 1e-6 {
                (2.0 / (1.0 + d)).sqrt()
            } else {
                f32::MAX
            };
            let bevel = || {
                let mut v = Vec::with_capacity(3);
                v.push((vx, vy));
                v.push((vx + n1x * h, vy + n1y * h));
                v.push((vx + n2x * h, vy + n2y * h));
                v
            };
            if join == 1 {
                disc(vx, vy, h, &mut out);
            } else if ratio <= miter_limit {
                let k = h / (1.0 + d);
                let mx = vx + (n1x + n2x) * k;
                let my = vy + (n1y + n2y) * k;
                out.push(vec![
                    (vx, vy),
                    (vx + n1x * h, vy + n1y * h),
                    (mx, my),
                    (vx + n2x * h, vy + n2y * h),
                ]);
            } else {
                out.push(bevel());
            }
        }
        if !closed {
            for (idx, dir) in [(0usize, -1.0f32), (n - 1, 1.0)] {
                let (vx, vy) = p[idx];
                let (ox, oy) = if dir < 0.0 {
                    (p[0].0 - p[1].0, p[0].1 - p[1].1)
                } else {
                    (p[n - 1].0 - p[n - 2].0, p[n - 1].1 - p[n - 2].1)
                };
                let (ux, uy) = norm(ox, oy);
                if ux == 0.0 && uy == 0.0 {
                    continue;
                }
                let (nx, ny) = (-uy, ux);
                match cap {
                    1 => disc(vx, vy, h, &mut out),
                    2 => out.push(vec![
                        (vx + nx * h, vy + ny * h),
                        (vx + nx * h + ux * h, vy + ny * h + uy * h),
                        (vx - nx * h + ux * h, vy - ny * h + uy * h),
                        (vx - nx * h, vy - ny * h),
                    ]),
                    _ => {}
                }
            }
        }
    }
    // One union, one winding: the pieces of a stroke are filled together under
    // the nonzero rule, so an overlap whose two loops ran opposite ways would
    // cancel to a hole.
    for l in out.iter_mut() {
        if signed_area(l) < 0.0 {
            l.reverse();
        }
    }
    out
}

fn signed_area(l: &[(f32, f32)]) -> f32 {
    let mut a = 0.0;
    for i in 0..l.len() {
        let (x0, y0) = l[i];
        let (x1, y1) = l[(i + 1) % l.len()];
        a += x0 * y1 - x1 * y0;
    }
    a * 0.5
}

fn norm(x: f32, y: f32) -> (f32, f32) {
    let l = (x * x + y * y).sqrt();
    if l <= 0.0 { (0.0, 0.0) } else { (x / l, y / l) }
}

fn rule_of(rule: FillRule) -> Rule {
    match rule {
        FillRule::NonZero => Rule::NonZero,
        FillRule::EvenOdd => Rule::EvenOdd,
    }
}


impl Layer {
    /// Blur at half resolution: average 2 by 2 blocks, convolve the small
    /// image, then sample it back up bilinearly. Only the filter region and the
    /// kernel's reach are written back.
    fn blur_reduced(&mut self, sigma: f32, region: [f32; 4]) {
        let sw = self.w.div_ceil(2);
        let sh = self.h.div_ceil(2);
        let mut small = vec![0.0f32; (sw as usize) * (sh as usize) * 4];
        for y in 0..self.h {
            for x in 0..self.w {
                let i = ((y * self.w + x) * 4) as usize;
                let j = (((y / 2) * sw + x / 2) * 4) as usize;
                for c in 0..4 {
                    small[j + c] += self.data.get(i + c).copied().unwrap_or(0.0) * 0.25;
                }
            }
        }
        let mut half = Layer { w: sw, h: sh, data: small, lo: (self.lo.0 / 2, self.lo.1 / 2), hi: (self.hi.0 / 2, self.hi.1 / 2) };
        let (rx0, ry0, rx1, ry1) = self.region_rect(region);
        let rect = (rx0 / 2, ry0 / 2, rx1 / 2 + 1, ry1 / 2 + 1);
        half.convolution(sigma * 0.5, rect);
        // Bilinear reconstruction, sampled at the centre of each device pixel.
        let (rx0, ry0, rx1, ry1) = self.region_rect(region);
        let pad = (3.0 * sigma).ceil() as i32;
        let x0 = (rx0 - pad).clamp(0, self.w as i32 - 1);
        let x1 = (rx1 + pad).clamp(0, self.w as i32 - 1);
        let y0 = (ry0 - pad).clamp(0, self.h as i32 - 1);
        let y1 = (ry1 + pad).clamp(0, self.h as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let fx = (x as f32 + 0.5) * 0.5 - 0.5;
                let fy = (y as f32 + 0.5) * 0.5 - 0.5;
                let ix = fx.floor();
                let iy = fy.floor();
                let tx = fx - ix;
                let ty = fy - iy;
                let ix0 = (ix as i32).clamp(0, sw as i32 - 1);
                let iy0 = (iy as i32).clamp(0, sh as i32 - 1);
                let ix1 = (ix as i32 + 1).clamp(0, sw as i32 - 1);
                let iy1 = (iy as i32 + 1).clamp(0, sh as i32 - 1);
                let mut acc = [0.0f32; 4];
                for (c, slot) in acc.iter_mut().enumerate() {
                    let p00 = half.data.get(((iy0 * sw as i32 + ix0) * 4 + c as i32) as usize).copied().unwrap_or(0.0);
                    let p10 = half.data.get(((iy0 * sw as i32 + ix1) * 4 + c as i32) as usize).copied().unwrap_or(0.0);
                    let p01 = half.data.get(((iy1 * sw as i32 + ix0) * 4 + c as i32) as usize).copied().unwrap_or(0.0);
                    let p11 = half.data.get(((iy1 * sw as i32 + ix1) * 4 + c as i32) as usize).copied().unwrap_or(0.0);
                    let top = p00 + (p10 - p00) * tx;
                    let bottom = p01 + (p11 - p01) * tx;
                    *slot = top + (bottom - top) * ty;
                }
                let i = ((y as u32 * self.w + x as u32) * 4) as usize;
                self.data[i..i + 4].copy_from_slice(&acc);
            }
        }
    }
}

/// The clip region of one item as a coverage byte per pixel, the intersection
/// of every clip path that reached it: within one clip path the parts union by
/// highest coverage, and separate clip paths on nested elements intersect.
fn clip_mask(clips: &[Clip], device_view: Mat, w: u32, h: u32, tol: f32) -> Vec<u8> {
    let n = (w * h) as usize;
    let mut mask: Vec<u8> = Vec::new();
    for clip in clips {
        let base = device_view.then(clip.ctm);
        let mut piece = vec![0u8; n];
        for (path, local, rule) in &clip.parts {
            let m = base.then(*local);
            let loops = flatten(path, tol);
            if loops.is_empty() {
                continue;
            }
            let polys: Vec<Vec<(f32, f32)>> =
                loops.iter().map(|l| l.iter().map(|&(x, y)| m.apply(x, y)).collect()).collect();
            let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
            let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
            if edges.is_empty() {
                continue;
            }
            let cov = fill_edges_bbox_rule(&edges, w, h, 0.0, 0.0, rule_of(*rule));
            for row in 0..cov.h {
                let y = cov.y + row;
                for col in 0..cov.w {
                    let c = match cov.data.get((row * cov.w + col) as usize) {
                        Some(v) => *v,
                        None => continue,
                    };
                    if c == 0 {
                        continue;
                    }
                    let i = (y * w + cov.x + col) as usize;
                    if let Some(slot) = piece.get_mut(i)
                        && *slot < c {
                            *slot = c;
                        }
                }
            }
        }
        if mask.is_empty() {
            mask = piece;
        } else {
            for (a, b) in mask.iter_mut().zip(piece.iter()) {
                *a = (((*a as u32) * (*b as u32) + 127) / 255) as u8;
            }
        }
    }
    mask
}

fn clip_coverage(cov: &mut Coverage, mask: &[u8], w: u32) {
    for row in 0..cov.h {
        let y = cov.y + row;
        for col in 0..cov.w {
            let i = (y * w + cov.x + col) as usize;
            let m = mask.get(i).copied().unwrap_or(0) as u32;
            if let Some(slot) = cov.data.get_mut((row * cov.w + col) as usize) {
                *slot = (((*slot as u32) * m + 127) / 255) as u8;
            }
        }
    }
}

/// One element's own image while its filter is applied: premultiplied RGBA,
/// transparent where nothing was painted, so a blur fades into the page rather
/// than into a background colour.
struct Layer {
    w: u32,
    h: u32,
    data: Vec<f32>,
    lo: (u32, u32),
    hi: (u32, u32),
}

impl Layer {
    fn new(w: u32, h: u32) -> Layer {
        Layer { w, h, data: vec![0.0; (w as usize) * (h as usize) * 4], lo: (u32::MAX, u32::MAX), hi: (0, 0) }
    }

    fn mark(&mut self, x: u32, y: u32) {
        self.lo = (self.lo.0.min(x), self.lo.1.min(y));
        self.hi = (self.hi.0.max(x), self.hi.1.max(y));
    }

    fn paint(&mut self, cov: &Coverage, paint: &Paint, scene: &Scene, loops: &[Vec<(f32, f32)>], m: Mat, opacity: f32) {
        match paint {
            Paint::Solid(rgba) => self.add_solid(cov, *rgba, opacity),
            Paint::Ref(id) => {
                let Some(g) = scene.gradients.iter().find(|g| &g.id == id) else {
                    return;
                };
                let to_user = match g.units {
                    Units::UserSpace => g.ctm,
                    Units::BoundingBox => unit_box(loops).then(g.ctm),
                };
                let Some(inv) = invert(m.then(to_user)) else {
                    return;
                };
                self.add_gradient(cov, g, inv, opacity);
            }
        }
    }

    fn add_solid(&mut self, cov: &Coverage, rgba: [f32; 4], opacity: f32) {
        let a0 = rgba[3].clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0);
        if a0 <= 0.0 {
            return;
        }
        let src = [rgba[0].clamp(0.0, 1.0), rgba[1].clamp(0.0, 1.0), rgba[2].clamp(0.0, 1.0)];
        for row in 0..cov.h {
            let y = cov.y + row;
            for col in 0..cov.w {
                let c = match cov.data.get((row * cov.w + col) as usize) {
                    Some(v) => *v,
                    None => continue,
                };
                if c == 0 {
                    continue;
                }
                let x = cov.x + col;
                let a = a0 * (c as f32 / 255.0);
                let i = ((y * self.w + x) * 4) as usize;
                for (k, &s) in src.iter().enumerate() {
                    if let Some(slot) = self.data.get_mut(i + k) {
                        *slot = s * a + *slot * (1.0 - a);
                    }
                }
                if let Some(slot) = self.data.get_mut(i + 3) {
                    *slot = a + *slot * (1.0 - a);
                }
                self.mark(x, y);
            }
        }
    }

    fn add_gradient(&mut self, cov: &Coverage, g: &Gradient, inv: Mat, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        for row in 0..cov.h {
            let y = cov.y + row;
            for col in 0..cov.w {
                let c = match cov.data.get((row * cov.w + col) as usize) {
                    Some(v) => *v,
                    None => continue,
                };
                if c == 0 {
                    continue;
                }
                let x = cov.x + col;
                let (gx, gy) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let rgba = sample(g, (gx, gy));
                let alpha = rgba[3].clamp(0.0, 1.0) * opacity;
                if alpha <= 0.0 {
                    continue;
                }
                let a = c as f32 / 255.0 * alpha;
                let i = ((y * self.w + x) * 4) as usize;
                for (k, &rg) in rgba.iter().enumerate().take(3) {
                    if let Some(slot) = self.data.get_mut(i + k) {
                        *slot = rg.clamp(0.0, 1.0) * a + *slot * (1.0 - a);
                    }
                }
                if let Some(slot) = self.data.get_mut(i + 3) {
                    *slot = a + *slot * (1.0 - a);
                }
                self.mark(x, y);
            }
        }
    }

    /// The filter region in device pixels: the painted bounds grown by the
    /// region's fractions of themselves.
    fn region_rect(&self, region: [f32; 4]) -> (i32, i32, i32, i32) {
        if self.hi.0 < self.lo.0 {
            return (0, -1, 0, -1);
        }
        let (bx, by) = (self.lo.0 as f32, self.lo.1 as f32);
        let (bw, bh) = ((self.hi.0 - self.lo.0 + 1) as f32, (self.hi.1 - self.lo.1 + 1) as f32);
        let x0 = bx + region[0] * bw;
        let y0 = by + region[1] * bh;
        let x1 = x0 + region[2] * bw;
        let y1 = y0 + region[3] * bh;
        (x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32)
    }

    /// A separable Gaussian, the same convolution along each axis, on all four
    /// premultiplied channels at once. The radius is three standard deviations,
    /// where the weights are small enough to drop. Only the rows and columns
    /// the filter region can reach are touched, which is the difference between
    /// a blur of the shape and a blur of the whole page.
    fn blur(&mut self, sigma: f32, region: [f32; 4]) {
        if !(sigma > 0.0) || !sigma.is_finite() {
            return;
        }
        // Above REDUCED_FROM the blur runs at half resolution. The derivation:
        // a 2 by 2 box downsample adds f^2 / 12 = 1/3 of a pixel of variance
        // and the bilinear reconstruction adds about f^2 / 6 = 2/3, so the
        // resampling adds about f^2 / 4 = 1 pixel of variance in total. Keeping
        // that under one per cent of sigma squared needs sigma >= 10, and at
        // that point the error in sigma is sqrt(1 + 1/100) - 1 = 0.5 per cent,
        // a twentieth of a pixel at the radius of three sigma.
        const REDUCED_FROM: f32 = 10.0;
        if sigma >= REDUCED_FROM {
            self.blur_reduced(sigma, region);
            return;
        }
        let rect = self.region_rect(region);
        self.convolution(sigma, rect);
    }

    /// The separable convolution itself, over an explicit device rectangle.
    fn convolution(&mut self, sigma: f32, rect: (i32, i32, i32, i32)) {
        let r = (3.0 * sigma).ceil() as i32;
        let mut k: Vec<f32> = Vec::with_capacity((2 * r + 1) as usize);
        let mut sum = 0.0;
        for i in -r..=r {
            let v = (-((i * i) as f32) / (2.0 * sigma * sigma)).exp();
            k.push(v);
            sum += v;
        }
        if sum <= 0.0 {
            return;
        }
        for v in k.iter_mut() {
            *v /= sum;
        }
        let (w, h) = (self.w as i32, self.h as i32);
        let (rx0, ry0, rx1, ry1) = rect;
        let x0 = (rx0 - r).clamp(0, w - 1);
        let x1 = (rx1 + r).clamp(0, w - 1);
        let y0 = (ry0 - r).clamp(0, h - 1);
        let y1 = (ry1 + r).clamp(0, h - 1);
        if x1 < x0 || y1 < y0 {
            return;
        }
        let mut tmp = vec![0.0f32; self.data.len()];
        for y in (y0 - r).clamp(0, h - 1)..=y1 {
            for x in x0..=x1 {
                let mut acc = [0.0f32; 4];
                for (t, weight) in k.iter().enumerate() {
                    let sx = (x + t as i32 - r).clamp(0, w - 1);
                    let i = ((y * w + sx) * 4) as usize;
                    for (c, slot) in acc.iter_mut().enumerate() {
                        *slot += self.data.get(i + c).copied().unwrap_or(0.0) * weight;
                    }
                }
                let i = ((y * w + x) * 4) as usize;
                tmp[i..i + 4].copy_from_slice(&acc);
            }
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let mut acc = [0.0f32; 4];
                for (t, weight) in k.iter().enumerate() {
                    let sy = (y + t as i32 - r).clamp(0, h - 1);
                    let i = ((sy * w + x) * 4) as usize;
                    for (c, slot) in acc.iter_mut().enumerate() {
                        *slot += tmp.get(i + c).copied().unwrap_or(0.0) * weight;
                    }
                }
                let i = ((y * w + x) * 4) as usize;
                self.data[i..i + 4].copy_from_slice(&acc);
            }
        }
    }

/// One node of a filter chain: it takes a layer and returns a new one, so a
/// filter graph can wrap it later instead of rewriting it.
fn color_matrix(input: &Layer, m: &[f32; 20]) -> Layer {
    let mut out = Layer::new(input.w, input.h);
    out.lo = input.lo;
    out.hi = input.hi;
    for i in (0..input.data.len()).step_by(4) {
        let a = input.data.get(i + 3).copied().unwrap_or(0.0);
        if a <= 0.0 {
            continue;
        }
        // feColorMatrix works on non-premultiplied colour, and its fourth row
        // produces the new alpha.
        let r = input.data[i] / a;
        let g = input.data[i + 1] / a;
        let b = input.data[i + 2] / a;
        let nr = (m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4]).clamp(0.0, 1.0);
        let ng = (m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9]).clamp(0.0, 1.0);
        let nb = (m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14]).clamp(0.0, 1.0);
        let na = (m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19]).clamp(0.0, 1.0);
        out.data[i] = nr * na;
        out.data[i + 1] = ng * na;
        out.data[i + 2] = nb * na;
        out.data[i + 3] = na;
    }
    out
}

    /// Place this layer over another layer instead of over the page: the result
    /// of an inner filter becomes the input of the filter that encloses it, so
    /// the enclosing blur sees the child's blurred image and not the child's
    /// raw shape.
    fn composite_into(&self, dst: &mut Layer, region: [f32; 4]) {
        if self.hi.0 < self.lo.0 {
            return;
        }
        let (bx, by) = (self.lo.0 as f32, self.lo.1 as f32);
        let (bw, bh) = ((self.hi.0 - self.lo.0 + 1) as f32, (self.hi.1 - self.lo.1 + 1) as f32);
        let rx0 = bx + region[0] * bw;
        let ry0 = by + region[1] * bh;
        let rx1 = rx0 + region[2] * bw;
        let ry1 = ry0 + region[3] * bh;
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                if px < rx0 || px > rx1 || py < ry0 || py > ry1 {
                    continue;
                }
                let i = ((y * self.w + x) * 4) as usize;
                let a = self.data.get(i + 3).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                for c in 0..4 {
                    let src = self.data.get(i + c).copied().unwrap_or(0.0);
                    if let Some(slot) = dst.data.get_mut(i + c) {
                        *slot = src + *slot * (1.0 - a);
                    }
                }
                dst.mark(x, y);
            }
        }
    }

    /// Place the layer over the page, inside the filter region and nowhere else.
    fn composite(&self, out: &mut [u8], region: [f32; 4]) {
        if self.hi.0 < self.lo.0 {
            return;
        }
        let (bx, by) = (self.lo.0 as f32, self.lo.1 as f32);
        let (bw, bh) = ((self.hi.0 - self.lo.0 + 1) as f32, (self.hi.1 - self.lo.1 + 1) as f32);
        let rx0 = bx + region[0] * bw;
        let ry0 = by + region[1] * bh;
        let rx1 = rx0 + region[2] * bw;
        let ry1 = ry0 + region[3] * bh;
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                if px < rx0 || px > rx1 || py < ry0 || py > ry1 {
                    continue;
                }
                let i = ((y * self.w + x) * 4) as usize;
                let a = self.data.get(i + 3).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let o = ((y * self.w + x) * 3) as usize;
                for c in 0..3 {
                    let src = self.data.get(i + c).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                    let dst = out.get(o + c).copied().unwrap_or(255) as f32 / 255.0;
                    if let Some(slot) = out.get_mut(o + c) {
                        *slot = ((src + dst * (1.0 - a)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    }
                }
            }
        }
    }
}

/// Where a filtered layer is about to be placed. A filter's BackgroundImage
/// names the image already there, which is the page or the layer that will
/// receive this one.
enum Dest<'a> {
    Page(&'a [u8]),
    Layer(&'a Layer),
}

impl Layer {
    fn duplicate(&self) -> Layer {
        Layer { w: self.w, h: self.h, data: self.data.clone(), lo: self.lo, hi: self.hi }
    }
}

/// The image under the layer, as a layer of its own.
///
/// The specification defines BackgroundImage as the canvas as it stood before
/// this element was painted. Chrome instead hands the filter the backdrop with
/// the element's own paint already in it - measured, not assumed: a red square
/// screening against it comes out at screen(red, red) in linear light, 237, not
/// screen(red, page), 204. We follow the browser where it differs from the
/// standard here, deliberately, because the documents we are measured against
/// were authored in browsers, and a filter written to screen against its own
/// paint has no meaning under the standard's reading. So the source is
/// composited over the backdrop before the graph reads it.
fn background_layer(dest: &Dest, w: u32, h: u32, source: &Layer) -> Layer {
    let mut out = Layer::new(w, h);
    match dest {
        Dest::Page(d) => {
            for i in 0..(w as usize * h as usize) {
                let s = i * 3;
                out.data[i * 4] = d.get(s).copied().unwrap_or(255) as f32 / 255.0;
                out.data[i * 4 + 1] = d.get(s + 1).copied().unwrap_or(255) as f32 / 255.0;
                out.data[i * 4 + 2] = d.get(s + 2).copied().unwrap_or(255) as f32 / 255.0;
                out.data[i * 4 + 3] = 1.0;
            }
            out.lo = (0, 0);
            out.hi = (w.saturating_sub(1), h.saturating_sub(1));
        }
        Dest::Layer(l) => {
            out.data.copy_from_slice(&l.data);
            out.lo = l.lo;
            out.hi = l.hi;
        }
    }
    for i in (0..out.data.len()).step_by(4) {
        let sa = source.data[i + 3].clamp(0.0, 1.0);
        if sa <= 0.0 {
            continue;
        }
        for k in 0..3 {
            out.data[i + k] = source.data[i + k] + out.data[i + k] * (1.0 - sa);
        }
        out.data[i + 3] = sa + out.data[i + 3] * (1.0 - sa);
        let x = (i / 4) as u32 % w;
        let y = (i / 4) as u32 / w;
        out.mark(x, y);
    }
    out
}

/// Chrome filters in linear light by default, which for a blur of a saturated
/// edge is under one level but for a blend is up to thirteen, so the blend is
/// done there and the result comes back to sRGB to be stored.
fn to_linear(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn blend_channel(cb: f32, cs: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs,
        BlendMode::Screen => cb + cs - cb * cs,
        BlendMode::Darken => cb.min(cs),
        BlendMode::Lighten => cb.max(cs),
        BlendMode::Overlay => {
            if cb <= 0.5 {
                2.0 * cb * cs
            } else {
                1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
            }
        }
    }
}

/// feBlend. The blend function applies where the two overlap and the backdrop
/// shows through where the source is empty, so a region wider than the shape
/// comes out as the backdrop it started as rather than as a darkened rectangle.
/// In premultiplied terms, with Cs and Cb the source and backdrop colours:
/// out = as*(1-ab)*Cs + as*ab*B(Cb,Cs) + (1-as)*ab*Cb, alpha = as + ab*(1-as).
fn blend_layers(a: &Layer, b: &Layer, mode: BlendMode) -> Layer {
    let mut out = a.duplicate();
    for i in (0..a.data.len()).step_by(4) {
        let sa = a.data[i + 3].clamp(0.0, 1.0);
        let sb = b.data[i + 3].clamp(0.0, 1.0);
        let ra = sa + sb * (1.0 - sa);
        if ra <= 0.0 {
            out.data[i] = 0.0;
            out.data[i + 1] = 0.0;
            out.data[i + 2] = 0.0;
            out.data[i + 3] = 0.0;
            continue;
        }
        let cs = if sa > 0.0 { [a.data[i] / sa, a.data[i + 1] / sa, a.data[i + 2] / sa] } else { [0.0; 3] };
        let cb = if sb > 0.0 { [b.data[i] / sb, b.data[i + 1] / sb, b.data[i + 2] / sb] } else { [0.0; 3] };
        for k in 0..3 {
            let (sl, bl) = (to_linear(cs[k]), to_linear(cb[k]));
            let blended = blend_channel(bl, sl, mode);
            let v = sa * (1.0 - sb) * sl + sa * sb * blended + (1.0 - sa) * sb * bl;
            out.data[i + k] = to_srgb(v);
        }
        out.data[i + 3] = ra;
    }
    out
}

fn take_input(
    input: &FxInput,
    named: &HashMap<String, Layer>,
    source: &Layer,
    bg: &mut Option<Layer>,
    dest: &Dest,
    w: u32,
    h: u32,
) -> Layer {
    match input {
        FxInput::Source => source.duplicate(),
        FxInput::Background => {
            if bg.is_none() {
                *bg = Some(background_layer(dest, w, h, source));
            }
            match bg.as_ref() {
                Some(l) => l.duplicate(),
                None => source.duplicate(),
            }
        }
        FxInput::Named(n) => match named.get(n) {
            Some(l) => l.duplicate(),
            None => source.duplicate(),
        },
    }
}

/// Evaluate a filter graph on the element's own image. The last node's result
/// is what the element looks like; anything the graph did not name is dropped.
fn eval_nodes(nodes: &[FxNode], source: Layer, dest: &Dest, w: u32, h: u32, region: [f32; 4], scale: f32) -> Layer {
    let mut named: HashMap<String, Layer> = HashMap::new();
    let mut bg: Option<Layer> = None;
    let mut last: Option<String> = None;
    for node in nodes {
        let (result, out) = match node {
            FxNode::Blur { input, sigma, result } => {
                let mut l = take_input(input, &named, &source, &mut bg, dest, w, h);
                l.blur(*sigma * scale, region);
                (result.clone(), l)
            }
            FxNode::Matrix { input, m, result } => {
                let l = take_input(input, &named, &source, &mut bg, dest, w, h);
                (result.clone(), Layer::color_matrix(&l, m))
            }
            FxNode::Blend { input, input2, mode, result } => {
                let a = take_input(input, &named, &source, &mut bg, dest, w, h);
                let b = take_input(input2, &named, &source, &mut bg, dest, w, h);
                (result.clone(), blend_layers(&a, &b, *mode))
            }
        };
        named.insert(result.clone(), out);
        last = Some(result);
    }
    match last.and_then(|n| named.remove(&n)) {
        Some(l) => l,
        None => source,
    }
}

/// The finished image of one filtered element: a plain chain uses the blur and
/// the colour matrix, a graph evaluates its nodes.
#[allow(clippy::too_many_arguments)]
fn finish_layer(
    f: &Filter,
    sigma: f32,
    l: Layer,
    stack: &[(Filter, f32, Layer)],
    data: &[u8],
    w: u32,
    h: u32,
    scale: f32,
) -> Layer {
    if f.nodes.is_empty() {
        let mut l = l;
        l.blur(sigma, f.region);
        return match f.matrix {
            Some(m) => Layer::color_matrix(&l, &m),
            None => l,
        };
    }
    let dest = match stack.last() {
        Some(parent) => Dest::Layer(&parent.2),
        None => Dest::Page(data),
    };
    eval_nodes(&f.nodes, l, &dest, w, h, f.region, scale)
}

pub fn render(scene: &Scene, scale: f32) -> Target {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let w = ((scene.width * scale).ceil() as u32).max(1);
    let h = ((scene.height * scale).ceil() as u32).max(1);
    let mut data = vec![255u8; w as usize * h as usize * 3];
    // A filtered element is painted into its own transparent layer and the
    // layer is blurred once, then placed over what is under it. Filters nest:
    // an element inside a filtered group is blurred by its own filter and that
    // result is blurred again by the group's, so the layers form a stack and an
    // inner one is composited into the layer that encloses it, not onto the
    // page. Everything under one filtered element shares its layer, so a group
    // is blurred as one image instead of each child being blurred on its own.
    let mut stack: Vec<(Filter, f32, Layer)> = Vec::new();
    let device = Mat::scale(scale, scale);
    let base_scale = device.then(scene.view).scale_factor();
    let tol = FLATTEN_TOLERANCE / scale;
    for item in &scene.items {
        let m = device.then(scene.view).then(item.ctm);
        // The filters an item carries are nested, so the layers it needs are a
        // prefix of the stack that is already open. Close the ones that are not,
        // innermost first, and open the rest.
        let mut common = 0;
        while common < item.filters.len()
            && common < stack.len()
            && stack[common].0.key == item.filters[common].key
            && stack[common].0.seq == item.filters[common].seq
        {
            common += 1;
        }
        while stack.len() > common {
            let Some((f, sigma, l)) = stack.pop() else { break };
            let out = finish_layer(&f, sigma, l, &stack, &data, w, h, f.scale * base_scale);
            match stack.last_mut() {
                Some(parent) => out.composite_into(&mut parent.2, f.region),
                None => out.composite(&mut data, f.region),
            }
        }
        // A filter's stdDeviation is in the user units of the element that
        // carries the filter. SVG 1.1 gives a filter primitive userSpaceOnUse
        // by default, meaning the coordinate system in place where the filter is
        // referenced, and the filtered result is drawn back in that same system,
        // so the carrying element's own transform scales the blur along with
        // everything under it. A transform on a child inside the filtered
        // element lives inside that system: it moves the child's geometry and
        // leaves sigma alone. So each filter carries the scale of the element it
        // sits on, not the scale of the item being painted.
        for f in item.filters.iter().skip(common) {
            let sigma = f.sigma * f.scale * base_scale;
            stack.push((f.clone(), sigma, Layer::new(w, h)));
        }
        let clip = if item.clip.is_empty() {
            None
        } else {
            Some(clip_mask(&item.clip, device.then(scene.view), w, h, tol))
        };
        let loops = flatten(&item.path, tol);
        if loops.is_empty() {
            continue;
        }
        let polys: Vec<Vec<(f32, f32)>> = loops
            .iter()
            .map(|l| l.iter().map(|&(x, y)| m.apply(x, y)).collect())
            .collect();
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        if let Some(paint) = item.fill.as_ref() {
            let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
            if !edges.is_empty() {
                let mut cov = fill_edges_bbox_rule(&edges, w, h, 0.0, 0.0, rule_of(item.fill_rule));
                if let Some(cm) = clip.as_ref() {
                    clip_coverage(&mut cov, cm, w);
                }
                match stack.last_mut() {
                    Some(l) => l.2.paint(&cov, paint, scene, &loops, m, item.opacity),
                    None => paint_coverage(&mut data, w, &cov, paint, scene, &loops, m, item.opacity),
                }
            }
        }
        if let Some(stroke) = item.stroke.as_ref() {
            let width = stroke.width * m.scale_factor();
            let closed = loops.iter().all(|l| {
                l.len() > 2 && {
                    let (a, b) = (l[0], l[l.len() - 1]);
                    (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4
                }
            });
            let solid = stroke.dash.is_empty()
                || stroke.dash.iter().any(|d| *d < 0.0)
                || !(stroke.dash.iter().sum::<f32>() > 0.0);
            let outline = if solid {
                stroke_loops(&polys, closed, width, stroke.cap, stroke.join, stroke.miter)
            } else {
                // The dash pattern is in user units, so it scales with the same
                // factor the width does. Each dash is an open run of the path,
                // stroked with the same cap and join rules, so a round cap
                // closes a dash with a disc.
                let k = m.scale_factor();
                let pattern: Vec<f32> = stroke.dash.iter().map(|d| (d * k).max(0.0)).collect();
                let mut out = Vec::new();
                for poly in &polys {
                    for run in dash_split(poly, &pattern, stroke.dash_offset * k, closed) {
                        out.extend(stroke_loops(&[run], false, width, stroke.cap, stroke.join, stroke.miter));
                    }
                }
                out
            };
            // The pieces of one stroke are unioned by taking the highest
            // coverage any piece gives a pixel, then painted once. Filling them
            // as one polygon set would need every piece to share a winding
            // direction, and a piece that ran the other way cancels the overlap
            // to a hole; painting them one after another double-paints the
            // overlap, which a stroke under 255 alpha shows as a darker spot.
            let mut mask = vec![0u8; (w * h) as usize];
            let mut lo = (u32::MAX, u32::MAX);
            let mut hi = (0u32, 0u32);
            for piece in &outline {
                let one: [&[(f32, f32)]; 1] = [piece.as_slice()];
                let edges = poly_edges(&one, 1.0, 0.0, 0.0);
                if edges.is_empty() {
                    continue;
                }
                let cov = fill_edges_bbox_rule(&edges, w, h, 0.0, 0.0, Rule::NonZero);
                for row in 0..cov.h {
                    let y = cov.y + row;
                    for col in 0..cov.w {
                        let c = match cov.data.get((row * cov.w + col) as usize) {
                            Some(v) => *v,
                            None => continue,
                        };
                        if c == 0 {
                            continue;
                        }
                        let x = cov.x + col;
                        let i = (y * w + x) as usize;
                        if let Some(slot) = mask.get_mut(i)
                            && *slot < c {
                                *slot = c;
                            }
                        lo = (lo.0.min(x), lo.1.min(y));
                        hi = (hi.0.max(x), hi.1.max(y));
                    }
                }
            }
            if hi.0 > lo.0 || hi.1 > lo.1 {
                let bw = hi.0 - lo.0 + 1;
                let bh = hi.1 - lo.1 + 1;
                let mut data_buf = vec![0u8; (bw * bh) as usize];
                for row in 0..bh {
                    for col in 0..bw {
                        let i = ((lo.1 + row) * w + lo.0 + col) as usize;
                        if let Some(v) = mask.get(i) {
                            data_buf[(row * bw + col) as usize] = *v;
                        }
                    }
                }
                let mut cov = Coverage { x: lo.0, y: lo.1, w: bw, h: bh, data: data_buf };
                if let Some(cm) = clip.as_ref() {
                    clip_coverage(&mut cov, cm, w);
                }
                match stack.last_mut() {
                    Some(l) => l.2.paint(&cov, &stroke.paint, scene, &loops, m, item.opacity),
                    None => paint_coverage(&mut data, w, &cov, &stroke.paint, scene, &loops, m, item.opacity),
                }
            }
        }
    }
    while let Some((f, sigma, l)) = stack.pop() {
        let out = finish_layer(&f, sigma, l, &stack, &data, w, h, f.scale * base_scale);
        match stack.last_mut() {
            Some(parent) => out.composite_into(&mut parent.2, f.region),
            None => out.composite(&mut data, f.region),
        }
    }
    Target { w, h, data }
}

fn blend(data: &mut [u8], w: u32, cov: &Coverage, rgba: [f32; 4], opacity: f32) {
    let alpha = rgba[3].clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let src = [rgba[0].clamp(0.0, 1.0), rgba[1].clamp(0.0, 1.0), rgba[2].clamp(0.0, 1.0)];
    for row in 0..cov.h {
        let y = cov.y + row;
        for col in 0..cov.w {
            let c = match cov.data.get((row * cov.w + col) as usize) {
                Some(v) => *v,
                None => continue,
            };
            if c == 0 {
                continue;
            }
            let a = c as f32 / 255.0 * alpha;
            let x = cov.x + col;
            let i = ((y * w + x) * 3) as usize;
            for (k, &s) in src.iter().enumerate() {
                let Some(dst) = data.get(i + k).copied() else { continue };
                let out = s * a + (dst as f32 / 255.0) * (1.0 - a);
                if let Some(slot) = data.get_mut(i + k) {
                    *slot = (out.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }
}

pub fn flatten(path: &Path, tol: f32) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    for seg in &path.segs {
        match *seg {
            Seg::Move(x, y) => {
                out.push(vec![(x, y)]);
                cur = (x, y);
                start = cur;
            }
            Seg::Line(x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                if let Some(l) = out.last_mut() {
                    l.push((x, y));
                }
                cur = (x, y);
            }
            Seg::Quad(cx, cy, x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                let c1 = (cur.0 + 2.0 / 3.0 * (cx - cur.0), cur.1 + 2.0 / 3.0 * (cy - cur.1));
                let c2 = (x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y));
                let mut pts = Vec::new();
                flatten_cubic(&mut pts, cur, c1, c2, (x, y), tol, 0);
                if let Some(l) = out.last_mut() {
                    l.extend(pts);
                }
                cur = (x, y);
            }
            Seg::Cubic(c1x, c1y, c2x, c2y, x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                let mut pts = Vec::new();
                flatten_cubic(&mut pts, cur, (c1x, c1y), (c2x, c2y), (x, y), tol, 0);
                if let Some(l) = out.last_mut() {
                    l.extend(pts);
                }
                cur = (x, y);
            }
            Seg::Close => {
                cur = start;
            }
        }
    }
    // Two points are a valid stroke: a straight segment. Fills still skip
    // anything under three points, and poly_edges does that on its own.
    out.retain(|l| l.len() >= 2);
    out
}

fn midpoint(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn chord_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return ((p.0 - a.0) * (p.0 - a.0) + (p.1 - a.1) * (p.1 - a.1)).sqrt();
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
}

fn flatten_cubic(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    tol: f32,
    depth: u32,
) {
    if depth >= 16 || (chord_distance(p1, p0, p3) <= tol && chord_distance(p2, p0, p3) <= tol) {
        out.push(p3);
        return;
    }
    let p01 = midpoint(p0, p1);
    let p12 = midpoint(p1, p2);
    let p23 = midpoint(p2, p3);
    let p012 = midpoint(p01, p12);
    let p123 = midpoint(p12, p23);
    let mid = midpoint(p012, p123);
    flatten_cubic(out, p0, p01, p012, mid, tol, depth + 1);
    flatten_cubic(out, mid, p123, p23, p3, tol, depth + 1);
}
