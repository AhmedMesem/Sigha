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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg;

    fn doc(body: &str) -> Scene {
        let s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" {body}");
        match svg::parse(s.as_bytes()) {
            Ok(v) => v,
            Err(e) => {
                assert!(false, "parse failed: {e}");
                Scene::default()
            }
        }
    }

    fn inside(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
        let mut crossings = 0i32;
        let n = poly.len();
        for i in 0..n {
            let (x0, y0) = poly[i];
            let (x1, y1) = poly[(i + 1) % n];
            if (y0 <= py) != (y1 <= py) {
                let t = (py - y0) / (y1 - y0);
                if x0 + t * (x1 - x0) > px {
                    crossings += 1;
                }
            }
        }
        crossings % 2 == 1
    }

    fn brute_fine(poly: &[(f32, f32)], x: u32, y: u32) -> u8 {
        // 64 by 64 samples inside one pixel, which is sixteen times finer than
        // the filler's own 4 by 4 grid. The filler integrates the edge rather
        // than counting a fixed grid, so the comparison is against a much
        // finer count with a tolerance of half the filler's own step.
        let n = 64u32;
        let mut inside_n = 0u32;
        for sy in 0..n {
            for sx in 0..n {
                let px = x as f32 + (sx as f32 + 0.5) / n as f32;
                let py = y as f32 + (sy as f32 + 0.5) / n as f32;
                if inside(px, py, poly) {
                    inside_n += 1;
                }
            }
        }
        ((inside_n * 255 + (n * n) / 2) / (n * n)) as u8
    }

    #[test]
    fn a_rectangle_on_pixel_boundaries_is_black_inside_and_white_outside() {
        let s = doc("width=\"16\" height=\"16\"><rect x=\"2\" y=\"2\" width=\"4\" height=\"4\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!((t.w, t.h), (16, 16));
        assert_eq!(t.pixel(2, 2), [0, 0, 0]);
        assert_eq!(t.pixel(5, 5), [0, 0, 0]);
        assert_eq!(t.pixel(1, 2), [255, 255, 255]);
        assert_eq!(t.pixel(6, 5), [255, 255, 255]);
    }

    #[test]
    fn the_view_box_decides_where_the_shape_lands() {
        let s = doc("width=\"100\" height=\"100\" viewBox=\"0 0 50 50\"><rect x=\"10\" y=\"10\" width=\"10\" height=\"10\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(20, 20), [0, 0, 0]);
        assert_eq!(t.pixel(39, 39), [0, 0, 0]);
        assert_eq!(t.pixel(19, 20), [255, 255, 255]);
        assert_eq!(t.pixel(40, 40), [255, 255, 255]);
    }

    #[test]
    fn a_document_in_inches_is_rendered_at_ninety_six_pixels() {
        let s = doc("width=\"1in\" height=\"1in\"><rect x=\"0\" y=\"0\" width=\"96\" height=\"96\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!((t.w, t.h), (96, 96));
        assert_eq!(t.pixel(95, 95), [0, 0, 0]);
    }

    #[test]
    fn fill_rule_even_odd_makes_the_hole_nonzero_does_not() {
        let body = "width=\"16\" height=\"16\"><path d=\"M1 1 H15 V15 H1 Z M4 4 H12 V12 H4 Z\" fill=\"#000\" fill-rule=\"%s\"/></svg>";
        let nz = render(&doc(&body.replace("%s", "nonzero")), 1.0);
        let eo = render(&doc(&body.replace("%s", "evenodd")), 1.0);
        assert_eq!(nz.pixel(8, 8), [0, 0, 0]);
        assert_eq!(eo.pixel(8, 8), [255, 255, 255]);
        assert_eq!(nz.pixel(2, 2), [0, 0, 0]);
        assert_eq!(eo.pixel(2, 2), [0, 0, 0]);
    }

    #[test]
    fn a_diagonal_edge_matches_an_independent_subsample_count() {
        let s = doc("width=\"16\" height=\"16\"><polygon points=\"1,1 15,3 4,14\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        let poly = [(1.0f32, 1.0f32), (15.0, 3.0), (4.0, 14.0)];
        for y in 0..16u32 {
            for x in 0..16u32 {
                let want = brute_fine(&poly, x, y) as i32;
                let got = 255 - t.pixel(x, y)[0] as i32;
                assert!(
                    (got - want).abs() <= 16,
                    "at {x},{y}: {got} against {want}"
                );
            }
        }
    }

    #[test]
    fn the_same_scene_renders_to_the_same_bytes() {
        let s = doc("width=\"24\" height=\"24\"><circle cx=\"12\" cy=\"12\" r=\"7\" fill=\"#3366cc\"/></svg>");
        let a = render(&s, 1.0);
        let b = render(&s, 1.0);
        assert_eq!(a.data, b.data);
    }

    #[test]
    fn a_file_that_differs_only_in_ways_that_cannot_change_the_picture_renders_identically() {
        let one = doc("width=\"20\" height=\"20\"><g transform=\"translate(0,0)\"><rect fill=\"#123456\" height=\"6\" width=\"6\" x=\"3\" y=\"3\"/></g></svg>");
        let two = doc("width=\"20\" height=\"20\">\n  <g>\n    <rect x=\"3\"  y=\"3\" width=\"6\"\n          height=\"6\" fill=\"#123456\"/>\n  </g>\n</svg>");
        assert_eq!(render(&one, 1.0).data, render(&two, 1.0).data);
    }

    #[test]
    fn a_curve_flattens_within_the_tolerance_it_is_given() {
        let path = svg::parse_path("M0 0 C 0 10 10 10 10 0");
        let coarse = flatten(&path, 1.0);
        let fine = flatten(&path, 0.01);
        let c = coarse.first().map(|l| l.len()).unwrap_or(0);
        let f = fine.first().map(|l| l.len()).unwrap_or(0);
        assert!(f > c, "fine {f} against coarse {c}");
    }

    #[test]
    fn a_view_box_puts_the_shape_where_the_declared_geometry_puts_it() {
        // Declared 200 by 400, viewBox 0 0 100 100, preserveAspectRatio default
        // (xMidYMid meet): scale = min(200/100, 400/100) = 2, and the 200-tall
        // content is centred in the 400-tall viewport, so ty = (400 - 200) / 2 = 100.
        // A square from (10,10) to (20,20) in user units therefore covers device
        // x 20..40 and y 120..140.
        // The square sits inside a group with its own translate, so the item
        // transform and the viewBox mapping both apply and their order shows.
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"400\" viewBox=\"0 0 100 100\"><g transform=\"translate(10,10)\"><rect x=\"10\" y=\"10\" width=\"10\" height=\"10\" fill=\"#000000\"/></g></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        let t = render(&scene, 1.0);
        assert_eq!((t.w, t.h), (200, 400));
        assert_eq!(t.pixel(55, 155), [0, 0, 0], "the centre of the square");
        assert_eq!(t.pixel(35, 135), [255, 255, 255], "outside it, toward the origin");
        // At scale 2 the device scale is a further factor of two outside the
        // viewBox mapping, so the same square covers device x 80..120 and
        // y 280..320. That is where the order of the three transforms shows:
        // an outer scale applied before the item transform lands it at
        // x 60..80, y 160..180 instead.
        let t2 = render(&scene, 2.0);
        assert_eq!((t2.w, t2.h), (400, 800));
        assert_eq!(t2.pixel(100, 300), [0, 0, 0], "the centre of the square at scale 2");
        assert_eq!(t2.pixel(70, 170), [255, 255, 255], "where a device-first order would put it");
    }

    fn ramp(units: &str, coords: &str) -> Target {
        let doc = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"1\">\
             <defs><linearGradient id=\"g\" gradientUnits=\"{units}\" {coords}>\
             <stop offset=\"0\" stop-color=\"#000000\"/>\
             <stop offset=\"1\" stop-color=\"#ffffff\"/>\
             </linearGradient></defs>\
             <rect x=\"0\" y=\"0\" width=\"100\" height=\"1\" fill=\"url(#g)\"/></svg>"
        );
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        render(&scene, 1.0)
    }

    #[test]
    fn a_linear_gradient_ramps_at_the_pixel_centres() {
        // Stops black at 0 and white at 1 across 100 units. The sample point of
        // pixel n is its centre, n + 0.5, so the ramp value there is
        // (n + 0.5) / 100 and the byte is that times 255, rounded once:
        //   25 -> 0.255 -> 65.025 -> 65
        //   50 -> 0.505 -> 128.775 -> 129
        //   75 -> 0.755 -> 192.525 -> 193
        // The rounded 64, 128, 192 would mean the parameter was quantised
        // before interpolation, which is the bug a smooth gradient hides.
        let t = ramp("userSpaceOnUse", "x1=\"0\" y1=\"0\" x2=\"100\" y2=\"0\"");
        assert_eq!(t.pixel(25, 0), [65, 65, 65]);
        assert_eq!(t.pixel(50, 0), [129, 129, 129]);
        assert_eq!(t.pixel(75, 0), [193, 193, 193]);
        assert_eq!(t.pixel(0, 0), [1, 1, 1], "the first pixel centre is 0.005");
        assert_eq!(t.pixel(99, 0), [254, 254, 254], "the last is 0.995");
    }

    #[test]
    fn object_bounding_box_units_reach_the_same_pixels() {
        // The same ramp declared in the element's own box, where the box is
        // 0..100 by 0..1, so the numbers must match the user-space case.
        let t = ramp("objectBoundingBox", "x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\"");
        assert_eq!(t.pixel(25, 0), [65, 65, 65]);
        assert_eq!(t.pixel(50, 0), [129, 129, 129]);
        assert_eq!(t.pixel(75, 0), [193, 193, 193]);
    }

    #[test]
    fn a_page_tall_as_a4_puts_a_view_box_that_is_not_the_page_at_the_row_it_declares() {
        // The tiger's own numbers: viewBox 0 0 594 840 on a page declared
        // 594 wide and 297mm tall. 297mm is 1122.5197px, the viewBox scales by
        // min(594/594, 1122.52/840) = 1, and xMidYMid centres it, so
        // ty = (1122.5197 - 840) / 2 = 141.2598. A rect whose top is at y 96.7
        // therefore starts at 237.9598, which is inside row 237 by its centre
        // 237.5 and inside row 238 by its centre 238.5. This pins the placement
        // that gradients must not disturb.
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"594\" height=\"297mm\" viewBox=\"0 0 594 840\"><rect x=\"0\" y=\"96.7\" width=\"100\" height=\"100\" fill=\"#000000\"/></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        let t = render(&scene, 1.0);
        assert_eq!(t.h, 1123);
        assert_eq!(t.pixel(10, 237), [255, 255, 255], "row 237 is above the rect");
        assert_eq!(t.pixel(10, 238), [0, 0, 0], "row 238 is the first row inside it");
    }

    fn one_stroke_only_line(cap: &str) -> Target {
        let doc = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\">\
             <line x1=\"10\" y1=\"50\" x2=\"90\" y2=\"50\" fill=\"none\" stroke=\"#000000\" stroke-width=\"4\"{cap}/></svg>"
        );
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        render(&scene, 1.0)
    }

    #[test]
    fn a_stroke_is_the_band_its_width_declares() {
        // A line from x 10 to x 90 at y 50, width 4, so the band is y 48..52.
        // Row 48 has its centre at 48.5, inside; row 47 at 47.5, outside.
        // Butt caps mean the band starts at x 10 and ends at x 90 exactly.
        let t = one_stroke_only_line("");
        assert_eq!(t.pixel(50, 47), [255, 255, 255], "above the band");
        assert_eq!(t.pixel(50, 48), [0, 0, 0], "first row of the band");
        assert_eq!(t.pixel(50, 51), [0, 0, 0], "last row of the band");
        assert_eq!(t.pixel(50, 52), [255, 255, 255], "below the band");
        assert_eq!(t.pixel(9, 50), [255, 255, 255], "before a butt cap");
        assert_eq!(t.pixel(10, 50), [0, 0, 0], "the first column of the band");
        assert_eq!(t.pixel(89, 50), [0, 0, 0], "the last column of the band");
        assert_eq!(t.pixel(90, 50), [255, 255, 255], "after a butt cap");
    }

    #[test]
    fn a_round_cap_reaches_half_the_width_past_the_end() {
        // Half the width is 2, so the cap reaches x 8. Pixel 8 has its centre
        // at 8.5, which is 1.58 from the end point (10, 50) and therefore
        // inside a radius of 2; pixel 7 has its centre at 7.5, which is 2.55
        // away and outside. The cap is a 24-sided polygon inscribed in that
        // circle, so pixel 8 is covered but not completely: its outer corner
        // falls outside the polygon, which is why it is dark rather than black.
        let t = one_stroke_only_line(" stroke-linecap=\"round\"");
        let cap = t.pixel(8, 50);
        assert!(cap[0] < 40, "inside the round cap, got {cap:?}");
        assert_eq!(t.pixel(7, 50), [255, 255, 255], "past the round cap");
        let far = t.pixel(91, 50);
        assert!(far[0] < 40, "inside the cap at the other end, got {far:?}");
        assert_eq!(t.pixel(92, 50), [255, 255, 255], "past it");
    }


    #[test]
    fn debug_round_cap() {
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\"><line x1=\"10\" y1=\"50\" x2=\"90\" y2=\"50\" fill=\"none\" stroke=\"#000000\" stroke-width=\"4\" stroke-linecap=\"round\"/></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("parse");
        println!("stroke {:?}", scene.items[0].stroke);
        let loops = flatten(&scene.items[0].path, 0.2);
        println!("loops {:?}", loops);
        let outline = stroke_loops(&loops, false, 4.0, 1, 0, 4.0);
        println!("outline len {} first {:?}", outline.len(), outline.first());
        let t = render(&scene, 1.0);
        for x in 6..14 {
            println!("x {x}: {:?}", t.pixel(x, 50));
        }
        for y in 46..54 {
            println!("y {y} at x 50: {:?}", t.pixel(50, y));
        }
    }



    #[test]
    fn a_translucent_stroke_does_not_darken_where_its_pieces_overlap() {
        // Width 10, opacity 0.5 over white: the band reads 128. The round cap
        // at the start covers the same pixels as the band there, so painting
        // the pieces one after another would read 64. One union, one paint.
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\"><line x1=\"10\" y1=\"50\" x2=\"90\" y2=\"50\" fill=\"none\" stroke=\"#000000\" stroke-width=\"10\" opacity=\"0.5\" stroke-linecap=\"round\"/></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        let t = render(&scene, 1.0);
        let band = t.pixel(50, 50);
        assert_eq!(band, [128, 128, 128], "half black over white");
        let overlap = t.pixel(12, 50);
        assert_eq!(overlap, band, "the cap overlaps the band and must not darken it");
    }

    #[test]
    fn a_focal_point_moves_the_centre_of_a_radial_gradient() {
        // Circle centre (50, 50) radius 50, focus pulled to (25, 50). t is 0 at
        // the focus, 1 where the ray from the focus crosses the circle at
        // (100, 50), and 0.5 at (62.5, 50) because that point is halfway along
        // that ray. With the focus at the centre the same 0.5 would sit at
        // (75, 50), so the two cases are told apart by one pixel.
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\"><defs><radialGradient id=\"g\" gradientUnits=\"userSpaceOnUse\" cx=\"50\" cy=\"50\" r=\"50\" fx=\"25\" fy=\"50\"><stop offset=\"0\" stop-color=\"#000000\"/><stop offset=\"1\" stop-color=\"#ffffff\"/></radialGradient></defs><rect x=\"0\" y=\"0\" width=\"100\" height=\"100\" fill=\"url(#g)\"/></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        let t = render(&scene, 1.0);
        assert!(t.pixel(25, 50)[0] < 8, "the focus itself is the dark end, got {:?}", t.pixel(25, 50));
        assert!(t.pixel(99, 50)[0] > 240, "the far side of the circle is the light end, got {:?}", t.pixel(99, 50));
        let half = t.pixel(62, 50)[0] as i32;
        assert!((half - 128).abs() < 20, "halfway along the ray is mid grey, got {half}");
    }
    fn dark_count(t: &Target) -> u32 {
        let mut n = 0;
        for y in 0..t.h {
            for x in 0..t.w {
                if t.pixel(x, y) != [255, 255, 255] {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn a_clip_keeps_only_what_lies_inside_it() {
        // A black square over the whole page, clipped by a circle of radius 4
        // at the centre of a 16 by 16 page. The circle holds pi * 16 = 50.3
        // pixels, so the dark count has to sit between the inscribed square,
        // 32, and the circumscribed one, 64, and within a fifth of the area.
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><circle cx=\"8\" cy=\"8\" r=\"4\"/></clipPath></defs><rect width=\"16\" height=\"16\" fill=\"#000\" clip-path=\"url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(8, 8), [0, 0, 0], "the centre of the circle is inside the clip");
        assert_eq!(t.pixel(1, 1), [255, 255, 255], "the corner is outside the clip");
        assert_eq!(t.pixel(14, 8), [255, 255, 255], "so is the middle of the right edge");
        let dark = dark_count(&t);
        let area = std::f32::consts::PI * 16.0;
        assert!((32..=64).contains(&dark), "dark pixels {dark} outside the square bounds");
        assert!((dark as f32 - area).abs() <= area * 0.2, "dark pixels {dark} against the circle's {area}");
    }

    #[test]
    fn a_clip_on_a_group_reaches_every_child() {
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><rect x=\"0\" y=\"0\" width=\"8\" height=\"16\"/></clipPath></defs><g clip-path=\"url(#c)\"><rect x=\"0\" y=\"0\" width=\"4\" height=\"4\" fill=\"#000\"/><rect x=\"12\" y=\"0\" width=\"4\" height=\"4\" fill=\"#000\"/></g></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(1, 1), [0, 0, 0], "the child inside the clip is painted");
        assert_eq!(t.pixel(13, 1), [255, 255, 255], "the child outside the clip is not");
    }

    #[test]
    fn an_even_odd_clip_keeps_the_hole_it_declares() {
        // The hole is made by the two subpaths of one path, which is how a
        // clip path is written in the wild: the rule applies within a part,
        // while separate parts of a clip path union, as the spec says.
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\" clip-rule=\"evenodd\"><path d=\"M2,2 L14,2 L14,14 L2,14 Z M5,5 L11,5 L11,11 L5,11 Z\"/></clipPath></defs><rect width=\"16\" height=\"16\" fill=\"#000\" clip-path=\"url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(8, 8), [255, 255, 255], "the inner square is a hole in an even-odd clip");
        assert_eq!(t.pixel(3, 8), [0, 0, 0], "the ring between the two squares is kept");
        assert_eq!(t.pixel(0, 8), [255, 255, 255], "outside the outer square is clipped away");
    }

    #[test]
    fn separate_parts_of_a_clip_path_union() {
        // Two squares that touch at their edge: a nonzero union paints the
        // seam between them, where an intersection would leave it blank.
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><rect x=\"2\" y=\"2\" width=\"5\" height=\"12\"/><rect x=\"7\" y=\"2\" width=\"5\" height=\"12\"/></clipPath></defs><rect width=\"16\" height=\"16\" fill=\"#000\" clip-path=\"url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(7, 8), [0, 0, 0], "the seam belongs to the union");
        assert_eq!(t.pixel(12, 8), [255, 255, 255], "past the union it is clipped away");
    }

    #[test]
    fn a_clip_that_already_contains_the_shape_renders_the_same_bytes() {
        let plain = doc("width=\"16\" height=\"16\"><rect x=\"4\" y=\"4\" width=\"8\" height=\"8\" fill=\"#000\"/></svg>");
        let clipped = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><rect x=\"0\" y=\"0\" width=\"16\" height=\"16\"/></clipPath></defs><rect x=\"4\" y=\"4\" width=\"8\" height=\"8\" fill=\"#000\" clip-path=\"url(#c)\"/></svg>");
        assert_eq!(render(&plain, 1.0).data, render(&clipped, 1.0).data);
    }

    #[test]
    fn clip_units_of_object_bounding_box_are_fractions_of_the_shape() {
        // The shape is 8 by 8 at 4,4, so a clip rect of 0,0 by 0.5,1 in
        // bounding box units keeps the left half: columns 4 to 7, nothing at 8.
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\" clipPathUnits=\"objectBoundingBox\"><rect x=\"0\" y=\"0\" width=\"0.5\" height=\"1\"/></clipPath></defs><rect x=\"4\" y=\"4\" width=\"8\" height=\"8\" fill=\"#000\" clip-path=\"url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(4, 8), [0, 0, 0]);
        assert_eq!(t.pixel(7, 8), [0, 0, 0]);
        assert_eq!(t.pixel(8, 8), [255, 255, 255]);
        assert_eq!(t.pixel(11, 8), [255, 255, 255]);
    }

    #[test]
    fn a_clip_path_written_in_the_style_attribute_is_honoured() {
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><rect x=\"0\" y=\"0\" width=\"8\" height=\"16\"/></clipPath></defs><rect width=\"16\" height=\"16\" fill=\"#000\" style=\"clip-path:url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(2, 8), [0, 0, 0]);
        assert_eq!(t.pixel(12, 8), [255, 255, 255]);
    }

    #[test]
    fn a_clip_cuts_a_stroke_as_well_as_a_fill() {
        let s = doc("width=\"16\" height=\"16\"><defs><clipPath id=\"c\"><rect x=\"0\" y=\"0\" width=\"8\" height=\"16\"/></clipPath></defs><line x1=\"0\" y1=\"8\" x2=\"16\" y2=\"8\" stroke=\"#000\" stroke-width=\"4\" clip-path=\"url(#c)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(4, 8), [0, 0, 0], "the stroke inside the clip is drawn");
        assert_eq!(t.pixel(12, 8), [255, 255, 255], "the stroke past the clip edge is not");
    }

    #[test]
    fn numbers_that_touch_are_two_numbers() {
        // "l.5.5" is two numbers, half a unit each way; a tokenizer that reads
        // the second point as part of the first draws a different shape.
        let touching = doc("width=\"16\" height=\"16\"><path d=\"M2,2 l.5.5 h4 v4 h-4 Z\" fill=\"#000\"/></svg>");
        let spaced = doc("width=\"16\" height=\"16\"><path d=\"M2,2 l0.5,0.5 h4 v4 h-4 Z\" fill=\"#000\"/></svg>");
        assert_eq!(render(&touching, 1.0).data, render(&spaced, 1.0).data);
    }

    #[test]
    fn a_path_does_not_stop_at_a_touching_number() {
        // The same shape as the Angular logo's letters: an argument that runs
        // straight into the next one. Dropping that argument shifted every
        // number after it and the rest of the path, including the second
        // subpath here, was never drawn.
        let s = doc("width=\"16\" height=\"16\"><path d=\"M1,1 l3.355.082 h2 v2 h-2 Z M10,10 h4 v4 h-4 Z\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(11, 11), [0, 0, 0], "the subpath after the touching number is drawn");
        assert_eq!(t.pixel(8, 1), [255, 255, 255], "and nothing is drawn between the two subpaths");
    }

    #[test]
    fn a_stop_without_an_offset_starts_the_ramp() {
        // The first stop carries no offset, so it sits at zero and the centre
        // is its colour at full strength. Dropping it started the ramp at the
        // last stop's zero opacity and the whole disc came out blank.
        let s = doc("width=\"16\" height=\"16\"><defs><radialGradient id=\"g\" gradientUnits=\"userSpaceOnUse\" cx=\"8.5\" cy=\"8.5\" r=\"8\"><stop stop-color=\"#ff0000\"/><stop offset=\"1\" stop-color=\"#ff0000\" stop-opacity=\"0\"/></radialGradient></defs><rect width=\"16\" height=\"16\" fill=\"url(#g)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(8, 8), [255, 0, 0], "the centre is the first stop at full opacity");
        let edge = t.pixel(1, 8);
        assert!(edge[1] > 200, "the ramp fades out towards the edge, got {edge:?}");
    }

    #[test]
    fn a_stop_without_an_offset_takes_the_one_before_it() {
        // Two stops at the same place: the second one wins from there on, so
        // the pixel just inside the middle is the first colour and just
        // outside it is already blending towards the second.
        let s = doc("width=\"16\" height=\"16\"><defs><radialGradient id=\"g\" gradientUnits=\"userSpaceOnUse\" cx=\"8.5\" cy=\"8.5\" r=\"8\"><stop offset=\"0\" stop-color=\"#0000ff\"/><stop stop-color=\"#0000ff\"/><stop offset=\"1\" stop-color=\"#ffffff\"/></radialGradient></defs><rect width=\"16\" height=\"16\" fill=\"url(#g)\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(8, 8), [0, 0, 255], "the centre is still the first colour");
        let mid = t.pixel(11, 8);
        assert!(mid[0] > 0, "halfway out it has started to blend towards white, got {mid:?}");
    }

    fn dash_line(extra: &str) -> Target {
        let s = doc(&format!("width=\"16\" height=\"16\"><line x1=\"0\" y1=\"8\" x2=\"16\" y2=\"8\" stroke=\"#000\" stroke-width=\"2\" {extra}/></svg>"));
        render(&s, 1.0)
    }

    #[test]
    fn a_dash_pattern_leaves_the_gaps_it_declares() {
        let t = dash_line("stroke-dasharray=\"4 4\"");
        assert_eq!(t.pixel(2, 8), [0, 0, 0], "the first four units are drawn");
        assert_eq!(t.pixel(6, 8), [255, 255, 255], "the next four are a gap");
        assert_eq!(t.pixel(10, 8), [0, 0, 0], "the pattern repeats");
        assert_eq!(t.pixel(14, 8), [255, 255, 255], "and repeats its gap");
    }

    #[test]
    fn an_odd_dash_count_is_repeated_to_an_even_one() {
        let odd = dash_line("stroke-dasharray=\"4\"");
        let even = dash_line("stroke-dasharray=\"4 4\"");
        assert_eq!(odd.data, even.data);
    }

    #[test]
    fn a_dash_offset_moves_the_pattern_along_the_path() {
        let t = dash_line("stroke-dasharray=\"4 4\" stroke-dashoffset=\"4\"");
        assert_eq!(t.pixel(2, 8), [255, 255, 255], "the offset starts the path in a gap");
        assert_eq!(t.pixel(6, 8), [0, 0, 0], "and the first dash lands four units in");
    }

    #[test]
    fn a_round_cap_closes_each_dash_with_a_disc() {
        // The dash from 4 to 8 ends at 8, and a round cap adds half the width,
        // so the pixel just past the end is covered; with a butt cap it is not.
        let round = dash_line("stroke-dasharray=\"4 100\" stroke-linecap=\"round\"");
        let butt = dash_line("stroke-dasharray=\"4 100\" stroke-linecap=\"butt\"");
        assert_eq!(butt.pixel(4, 8), [255, 255, 255], "the butt cap stops at the dash end");
        assert!(round.pixel(4, 8)[0] < 128, "the round cap reaches past it, got {:?}", round.pixel(4, 8));
        assert_eq!(round.pixel(6, 8), [255, 255, 255], "and no further than half the width");
    }

    #[test]
    fn a_blur_softens_the_edge_it_covers() {
        // A step edge blurred by a Gaussian of sigma 4: at 1.5 pixels outside
        // the edge the coverage is half erfc(1.5 / (sigma * sqrt 2)) = 0.354,
        // and at 6 pixels out it is 0.067, so the far pixel is nearly white.
        let s = doc("width=\"60\" height=\"60\"><defs><filter id=\"b\"><feGaussianBlur stdDeviation=\"4\"/></filter></defs><rect x=\"10\" y=\"10\" width=\"20\" height=\"40\" fill=\"#000\" filter=\"url(#b)\"/></svg>");
        let t = render(&s, 1.0);
        let middle = t.pixel(20, 30)[0];
        assert!(middle < 10, "the middle stays nearly fully covered, got {middle}");
        let near = t.pixel(31, 30)[0];
        assert!(near > 140 && near < 190, "1.5 outside the edge is about 0.354 coverage, got {near}");
        let far = t.pixel(36, 30)[0];
        assert!(far > 220, "6 pixels out is nearly white, got {far}");
        assert_eq!(t.pixel(55, 30), [255, 255, 255], "and well away it is white");
    }

    #[test]
    fn a_blurred_group_is_blurred_as_one_image() {
        // Two squares that share an edge, inside one filtered group. Blurred
        // together the seam keeps full coverage; blurred one child at a time it
        // would dip, because each child fades out at the seam on its own.
        let s = doc("width=\"80\" height=\"80\"><defs><filter id=\"b\"><feGaussianBlur stdDeviation=\"3\"/></filter></defs><g filter=\"url(#b)\"><rect x=\"20\" y=\"20\" width=\"20\" height=\"40\" fill=\"#000\"/><rect x=\"40\" y=\"20\" width=\"20\" height=\"40\" fill=\"#000\"/></g></svg>");
        let t = render(&s, 1.0);
        let seam = t.pixel(40, 40);
        let inside = t.pixel(30, 40);
        assert_eq!(seam, inside, "the seam is as covered as the inside, got {seam:?} against {inside:?}");
    }

    #[test]
    fn a_filter_that_is_not_a_blur_leaves_the_shape_alone() {
        // Only the Gaussian blur is read. A filter built from other primitives
        // is not half applied: the shape is drawn as if it had none.
        let plain = doc("width=\"16\" height=\"16\"><rect x=\"4\" y=\"4\" width=\"8\" height=\"8\" fill=\"#000\"/></svg>");
        let filtered = doc("width=\"16\" height=\"16\"><defs><filter id=\"f\"><feFlood flood-color=\"#ff0000\"/></filter></defs><rect x=\"4\" y=\"4\" width=\"8\" height=\"8\" fill=\"#000\" filter=\"url(#f)\"/></svg>");
        assert_eq!(render(&plain, 1.0).data, render(&filtered, 1.0).data);
    }

    #[test]
    fn a_large_blur_still_lands_where_the_gaussian_says() {
        // sigma 12 is above the switch to half resolution, so this pins the
        // reduced path rather than the plain convolution: at 1.5 pixels outside
        // a step edge the coverage is half erfc(1.5 / (12 * sqrt 2)) = 0.45,
        // which is 140 on a black shape over white.
        let s = doc("width=\"160\" height=\"160\"><defs><filter id=\"b\" x=\"-0.5\" y=\"-0.5\" width=\"2\" height=\"2\"><feGaussianBlur stdDeviation=\"12\"/></filter></defs><rect x=\"50\" y=\"50\" width=\"60\" height=\"60\" fill=\"#000\" filter=\"url(#b)\"/></svg>");
        let t = render(&s, 1.0);
        let near = t.pixel(111, 80)[0];
        assert!(near > 120 && near < 165, "1.5 outside the edge is about 0.45 coverage, got {near}");
        let far = t.pixel(140, 80)[0];
        assert!(far > 240, "6 sigma out is white again, got {far}");
    }

    #[test]
    fn a_filtered_child_is_blurred_by_its_filtered_parent_as_well() {
        // The blue square carries its own sigma-2 filter and sits inside a group
        // with sigma 12. A filter on a group applies to the group's rendered
        // result, so the blue square is blurred twice and the parent's shadow
        // reaches ten pixels past the child's own edge. Left out of the parent's
        // layer, that pixel is page white, which is what this pins. Chrome at
        // the same size gives 206,226,245 there.
        let s = doc("width=\"300\" height=\"200\"><defs><filter id=\"big\" x=\"-0.5\" y=\"-0.5\" width=\"2\" height=\"2\"><feGaussianBlur stdDeviation=\"12\"/></filter><filter id=\"small\" x=\"-0.5\" y=\"-0.5\" width=\"2\" height=\"2\"><feGaussianBlur stdDeviation=\"2\"/></filter></defs><g filter=\"url(#big)\"><rect x=\"30\" y=\"60\" width=\"80\" height=\"80\" fill=\"#c00\"/><g filter=\"url(#small)\"><rect x=\"150\" y=\"60\" width=\"80\" height=\"80\" fill=\"#06c\"/></g></g></svg>");
        let t = render(&s, 1.0);
        let past = t.pixel(240, 100);
        assert_ne!(past, [255, 255, 255], "the parent's blur reaches past the child's edge");
        assert!(past[0] < 240, "and by a visible amount, got {past:?}");
        assert!(past[2] > past[0], "and it is the child's blue, not a grey, got {past:?}");
    }

    #[test]
    fn a_group_filter_keeps_its_sigma_in_the_groups_own_units() {
        // The filter is on the group, so its stdDeviation is in the group's user
        // units and the child's scale(4) must not stretch it. The square covers
        // 120 to 200; six pixels past its edge a sigma-4 blur has about 0.067
        // coverage, which is 238 on white, while a sigma-16 blur left by scaling
        // it by the child's transform would be at 0.354, which is 165.
        let s = doc("width=\"240\" height=\"200\"><defs><filter id=\"b\"><feGaussianBlur stdDeviation=\"4\"/></filter></defs><g filter=\"url(#b)\"><rect x=\"20\" y=\"20\" width=\"20\" height=\"20\" transform=\"translate(40,40) scale(4)\" fill=\"#000\"/></g></svg>");
        let t = render(&s, 1.0);
        let past = t.pixel(206, 160)[0];
        assert!(past > 220, "six pixels out is nearly white for sigma 4, got {past}");
        let edge = t.pixel(200, 160)[0];
        assert!(edge < 160, "and the edge itself is still covered, got {edge}");
    }

    #[test]
    fn a_colour_matrix_is_applied_to_the_filtered_layer() {
        // saturate(0) is the luminance matrix, so pure red becomes its own
        // luminance in every channel: 0.213 * 255 = 54. Nothing else moves,
        // which is what makes this a test of the matrix and not of the blur.
        let s = doc("width=\"32\" height=\"32\"><defs><filter id=\"f\"><feColorMatrix type=\"saturate\" values=\"0\"/></filter></defs><rect x=\"8\" y=\"8\" width=\"16\" height=\"16\" fill=\"#ff0000\" filter=\"url(#f)\"/></svg>");
        let t = render(&s, 1.0);
        let px = t.pixel(16, 16);
        for (c, v) in px.iter().enumerate() {
            assert!((*v as i32 - 54).abs() <= 1, "channel {c} is the luminance, expected 54, got {px:?}");
        }
        assert_eq!(t.pixel(2, 2), [255, 255, 255], "and outside the shape nothing changed");
    }


    #[test]
    fn a_blurred_blend_keeps_its_bytes() {
        // A pin, not a comparison: one small render at a fixed size, hashed, so
        // any change to the filter graph that moves a pixel shows up here with a
        // number in it. FNV-1a over the RGB bytes of a 32 by 32 render at scale
        // 1, produced by `cargo test --lib a_blurred_blend_keeps_its_bytes` on
        // this tree. The rasteriser is ours and single threaded, so the bytes do
        // not depend on the machine; if that ever stops being true, pin the
        // graph shape instead of this hash.
        let s = doc("width=\"32\" height=\"32\"><defs><filter id=\"f\"><feGaussianBlur stdDeviation=\"2\" result=\"b\"/><feBlend in=\"b\" in2=\"SourceGraphic\" mode=\"multiply\"/></filter></defs><rect x=\"8\" y=\"8\" width=\"16\" height=\"16\" fill=\"#3c78c8\" filter=\"url(#f)\"/></svg>");
        let t = render(&s, 1.0);
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in &t.data {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        assert_eq!(h, 0xe2c6_fb6a_d241_7e25, "the render hash, got {h:#x}");
    }
}
