//! Coverage: the fraction of each pixel a shape covers, as an 8-bit tile.
//!
//! A path arrives as device-space edges ([`poly_edges`]), or as the edges of a
//! fan of triangles ([`tri_edges`]), and leaves as a [`Coverage`] tile: a
//! rectangle of the surface plus one byte per pixel, 255 for a pixel the shape
//! fills and 0 for one it misses.
//!
//! The sweep runs [`SS`] sub-scanlines per pixel row. On each sub-scanline the
//! crossings of every live edge are sorted, the winding count says which spans
//! are inside, and each span contributes the length of its overlap with every
//! pixel it touches, to a sixteenth of a pixel. Winding is non-zero, so a fan of
//! triangles fills as the union of its triangles: a pixel on the shared diagonal
//! of a quad is covered once, not twice, and no seam appears along it. That is
//! inside one fill: two fills that share an edge are blended one after the other
//! rather than unioned, and [`super::blend_over`] records what that costs.
//!
//! The overlap is measured rather than snapped. Snapping it to whole pixels
//! leaves an edge that runs mostly vertically with no horizontal antialiasing at
//! all, because every span end lands on a pixel boundary however far across the
//! pixel the true edge is; measuring it gives such an edge the same treatment a
//! mostly horizontal one gets from the sub-scanlines.
//!
//! The tile is clamped to the surface it is drawn into, on both axes and in the
//! sub-scanline loop as well as the pixel rectangle. That clamp is load-bearing:
//! a page can hold a stroke whose geometry reaches twenty thousand pixels past
//! the edge of the page, and without the clamp the sweep would run over that
//! reach instead of over the page.

/// Sub-scanlines per pixel row.
pub const SS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    NonZero,
    EvenOdd,
}

/// Horizontal positions per subsample: the overlap of a span with a pixel is
/// measured to a sixteenth of a subsample, which is sixteen times finer than
/// the vertical sub-scanline spacing.
///
/// What this number buys is measured against geometry, not against the
/// reference renderer. Each piece of a run is rounded to a whole number of
/// these units, and at 45 degrees that rounding is a bias, not noise: the row
/// mass of a stroke 2 pixels wide read +1.65% over its true value at 4, +0.54%
/// at 16 and -0.02% at 64, and a stroke 0.4 wide read +6.76%, -0.17% and
/// -0.17%. Sixteen is the smallest value that removes the bias; 64 buys half a
/// point more for four times the units.
///
/// The census, which measures against the reference renderer, goes the other
/// way, and by little: the mean edge error is 30.3854 at 4, 30.3912 at 16 and
/// 30.4029 at 64, so sixteen is 0.06% further from the reference. That is not
/// a regression. The reference reads a 2 pixel stroke 5.2% thicker than the
/// geometry and a 0.4 pixel stroke 74% thicker, because it enforces a minimum
/// width, so agreement with it is agreement with an engine, not accuracy. The
/// device, which measures coverage by the same edge equations, agrees better
/// the higher this goes: 2723, 2588 and 2433 differing pixels on UI shapes at
/// 900x600 (540000 pixels) for 4, 16 and 64.
///
/// An earlier note here said raising this does not move the error. That held
/// for the census alone, which is the oracle that cannot see the bias. More
/// sub-scanlines are a different matter and are still not wanted: sixteen of
/// them on the rows that hold a vertex moved the census mean edge error from
/// 30.3907 to 31.4643, because the limit of the sweep is the rounding of a span
/// end, which is this number, not how often it samples.
const HSUB: u32 = 16;

/// The full-coverage accumulator value: [`SS`] sub-scanlines, each contributing
/// at most one whole pixel of overlap, each in [`HSUB`] parts.
const FULL: u32 = SS * SS * HSUB;

/// The most the join tolerance may grow to, in subsamples. At a coordinate of
/// 2^19 subsamples the float step is already 1/16, so past that the position
/// itself cannot say where a crossing is to better than the tolerance.
const MAX_JOIN: f32 = 1.0 / 16.0;

/// The widest gap, in subsamples, between two runs of one sub-scanline that is
/// still read as no gap: four float steps at the largest coordinate the sweep
/// computes a crossing from, `xmax` in subsamples.
///
/// Why a step and not a constant. A crossing is `x0 + t * (x1 - x0) + dx`, and
/// the two triangles that share an edge evaluate it from opposite ends, so the
/// two answers differ by the rounding of that sum, which is a few steps of the
/// float at the size of its largest term. Measured, with the join turned off,
/// on a fan and on a quad at tile offsets of 0 to 16000 pixels: the widest gap
/// between two runs that is not a real gap was one step at the position, 3e-5
/// at 100 subsamples, 2.4e-4 at 2700, 9.8e-4 at 12000 and 3.9e-3 at 36000 or
/// more. At the scale the scene fixtures sit at, a step of 2^-12 times four is
/// 1/1024, the constant this replaced.
///
/// Four steps is chosen, not derived, with that measurement as its floor: the
/// gap seen was one, and the sum has three roundings. From 6e-5 up to 1/16 of a
/// subsample the census edge mean did not move in the runs that chose this
/// constant, and at 1/4 it did, which is why [`MAX_JOIN`] caps it. No fixture
/// was found that shows a pixel short of full at a far offset with the join off,
/// so the far end of this is the measured gap and not a failing render.
///
/// The two things that do check a rendered frame are outside this comment's
/// reach and are named here so a reader can run them: the harness binary
/// `scene_prove`, whose geometry is built in code and compared against
/// arithmetic that shares no line with the renderer, and which the gate runs as
/// one of its harness checks; and the census program in
/// `examples/raster_census.rs`, which prints its numbers rather than pinning
/// them.
fn join_for(xmax: f32) -> f32 {
    let a = xmax.abs();
    if !a.is_finite() {
        return MAX_JOIN;
    }
    let step = f32::from_bits(a.to_bits() + 1) - a;
    (4.0 * step).min(MAX_JOIN)
}

pub struct Coverage {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// The edges of a path in subsample space. `k` scales a path unit to a device
/// pixel, `ox`/`oy` place it on the surface.
pub fn poly_edges(subpaths: &[&[(f32, f32)]], k: f32, ox: f32, oy: f32) -> Vec<Edge> {
    let (k, ox, oy) = (k * SS as f32, ox * SS as f32, oy * SS as f32);
    let mut out = Vec::new();
    for loop_pts in subpaths {
        if loop_pts.len() < 3 {
            continue;
        }
        for (&(ax, ay), &(bx, by)) in loop_pts.iter().zip(loop_pts.iter().cycle().skip(1)) {
            let (x0, y0) = (ax * k + ox, ay * k + oy);
            let (x1, y1) = (bx * k + ox, by * k + oy);
            if (y0 - y1).abs() < f32::EPSILON {
                continue;
            }
            out.push(Edge { x0, y0, x1, y1 });
        }
    }
    out
}

/// The edges of a fan of triangles in subsample space. Horizontal edges are
/// dropped, which changes nothing: a horizontal edge crosses no scanline.
pub fn tri_edges(tris: &[super::Triangle]) -> Vec<Edge> {
    let ss = SS as f32;
    let mut out = Vec::with_capacity(tris.len() * 3);
    for t in tris {
        let p = t.points();
        for (a, b) in p.iter().zip(p.iter().cycle().skip(1)).take(3) {
            let (x0, y0) = (a.x * ss, a.y * ss);
            let (x1, y1) = (b.x * ss, b.y * ss);
            if (y0 - y1).abs() < f32::EPSILON {
                continue;
            }
            out.push(Edge { x0, y0, x1, y1 });
        }
    }
    out
}

/// The same coverage, copied into a tile the size of the whole surface.
pub fn fill_edges(edges: &[Edge], w: u32, h: u32, dx: f32, dy: f32) -> Vec<u8> {
    fill_edges_rule(edges, w, h, dx, dy, Rule::NonZero)
}

/// The same tile, with the fill rule chosen by the caller.
pub fn fill_edges_rule(edges: &[Edge], w: u32, h: u32, dx: f32, dy: f32, rule: Rule) -> Vec<u8> {
    let c = fill_edges_bbox_rule(edges, w, h, dx, dy, rule);
    let mut out = vec![0u8; (w * h) as usize];
    for row in 0..c.h as usize {
        let src = row * c.w as usize;
        let dst = (c.y as usize + row) * w as usize + c.x as usize;
        let n = c.w as usize;
        if let (Some(to), Some(from)) = (out.get_mut(dst..dst + n), c.data.get(src..src + n)) {
            to.copy_from_slice(from);
        }
    }
    out
}

/// The coverage of an axis-aligned rectangle, as the product of its two edges
/// instead of a sweep over its area, and equal to [`fill_edges_rule`] on the
/// same rectangle to the byte.
///
/// A page is often clipped to one rectangle the size of the page, and a sweep
/// over that area costs a crossing sort on every sub-scanline of every pixel:
/// 8,709,164 pixels on an A4 page at 300 dpi, measured at 415 ms for one clip.
/// A rectangle does not need the sweep. Every sub-scanline inside it carries the
/// same span, so a pixel's accumulator is the number of that pixel's
/// sub-scanlines the rectangle holds times the sixteenths its span covers - the
/// same two integers the sweep adds up, multiplied instead of summed.
///
/// The rounding is the sweep's own, and it has to stay that way: each
/// sub-scanline's overlap is rounded to a sixteenth before it is added, so the
/// product is taken as `rows * units` with `units` already rounded, never as a
/// rounded product of a fractional overlap. That is why this is a multiply and
/// not a formula for the area.
///
/// One rectangle fills the same under both fill rules - the winding leaves zero
/// at the right edge however the corners are wound - so there is no rule to
/// pass.
pub fn fill_rect_rule(x0: f32, y0: f32, x1: f32, y1: f32, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h) as usize];
    if w == 0 || h == 0 {
        return out;
    }
    let (lo_x, hi_x) = (x0.min(x1), x0.max(x1));
    let (lo_y, hi_y) = (y0.min(y1), y0.max(y1));
    if !(lo_x.is_finite() && hi_x.is_finite() && lo_y.is_finite() && hi_y.is_finite()) {
        return out;
    }
    if hi_x <= lo_x || hi_y <= lo_y {
        return out;
    }
    let ss = SS as f32;
    // The sweep's pixel rectangle, one pixel of slack each way and clamped to
    // the surface, so a rectangle that runs past the page costs the page and
    // not its reach.
    let px0 = (lo_x.floor() - 1.0).max(0.0) as u32;
    let py0 = (lo_y.floor() - 1.0).max(0.0) as u32;
    let px1 = (((hi_x.ceil() + 1.0).max(0.0)) as u32).min(w);
    let py1 = (((hi_y.ceil() + 1.0).max(0.0)) as u32).min(h);
    if px1 <= px0 || py1 <= py0 {
        return out;
    }
    let (sx0, sx1) = (px0 as f64 * ss as f64, px1 as f64 * ss as f64);
    // The span, clamped the way the sweep clamps a run, then rounded to
    // sixteenths once per pixel column, exactly as the sweep rounds it per
    // sub-scanline.
    let a0 = (lo_x as f64 * ss as f64).max(sx0).min(sx1);
    let b0 = (hi_x as f64 * ss as f64).max(sx0).min(sx1);
    let ncols = (px1 - px0) as usize;
    let mut units = vec![0u32; ncols];
    for (i, u) in units.iter_mut().enumerate() {
        let pa = (px0 as usize + i) as f64 * ss as f64;
        let a = a0.max(pa);
        let b = b0.min(pa + ss as f64);
        if b > a {
            *u = ((((b - a) * HSUB as f64) + 0.5) as u32).min(SS * HSUB);
        }
    }
    // The vertical half: how many of a pixel row's sub-scanlines the rectangle
    // holds, tested with the sweep's own float expression.
    let (top, bottom) = (lo_y * ss, hi_y * ss);
    let mut rows = vec![0u32; (py1 - py0) as usize];
    for (q, r) in rows.iter_mut().enumerate() {
        let y0 = py0 + q as u32;
        for sy in (y0 * SS)..((y0 + 1) * SS) {
            let y = sy as f32 + 0.5;
            if top <= y && y < bottom {
                *r += 1;
            }
        }
    }
    let full_units = SS * HSUB;
    let byte = |r: u32, u: u32| -> u8 { (((r * u * 255) + FULL / 2) / FULL).min(255) as u8 };

    // The rows and columns that are whole: one fill for the block they cross,
    // instead of a write per pixel. Everything else is an edge - at most two
    // rows and two columns - and those keep the per-pixel arithmetic.
    let row_full: Vec<bool> = rows.iter().map(|r| *r == SS).collect();
    let col_full: Vec<bool> = units.iter().map(|u| *u == full_units).collect();
    let row_first_full = row_full.iter().position(|f| *f);
    let row_last_full = row_full.iter().rposition(|f| *f);
    let col_first_full = col_full.iter().position(|f| *f);
    let col_last_full = col_full.iter().rposition(|f| *f);
    if let (Some(rf), Some(rl), Some(cf), Some(cl)) = (row_first_full, row_last_full, col_first_full, col_last_full) {
        for q in rf..=rl {
            let base = (py0 as usize + q) * w as usize + px0 as usize;
            if let Some(slice) = out.get_mut(base + cf..base + cl + 1) {
                slice.fill(255);
            }
        }
        // The partial columns, on the rows that are whole.
        for (i, u) in units.iter().enumerate() {
            if *u == 0 || *u == full_units {
                continue;
            }
            let cov = byte(SS, *u);
            for q in rf..=rl {
                if let Some(cell) = out.get_mut((py0 as usize + q) * w as usize + px0 as usize + i) {
                    *cell = cov;
                }
            }
        }
    }
    // The partial rows last, over every column: a pixel on a partial row is
    // owned by its row, whichever column it is in.
    for (q, r) in rows.iter().enumerate() {
        if *r == 0 || *r == SS {
            continue;
        }
        let base = (py0 as usize + q) * w as usize + px0 as usize;
        for (i, u) in units.iter().enumerate() {
            if *u == 0 {
                continue;
            }
            if let Some(cell) = out.get_mut(base + i) {
                *cell = byte(*r, *u);
            }
        }
    }
    out
}

/// Sweep a set of subsample-space edges into a coverage tile, clamped to a
/// surface `w` by `h`, and offset by `(dx, dy)` subsamples.
pub fn fill_edges_bbox(edges: &[Edge], w: u32, h: u32, dx: f32, dy: f32) -> Coverage {
    fill_edges_bbox_rule(edges, w, h, dx, dy, Rule::NonZero)
}

/// The same sweep, with the fill rule chosen by the caller. Nonzero keeps a
/// span while the winding is not zero; even-odd keeps it while the winding is
/// odd, which is what turns a second loop wound the same way into a hole.
pub fn fill_edges_bbox_rule(
    edges: &[Edge],
    w: u32,
    h: u32,
    dx: f32,
    dy: f32,
    rule: Rule,
) -> Coverage {
    if w == 0 || h == 0 || edges.is_empty() {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let (mut minx, mut maxx) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut xmax = 0.0f32;
    let (mut miny, mut maxy) = (f32::INFINITY, f32::NEG_INFINITY);
    for e in edges {
        xmax = xmax.max(e.x0.abs()).max(e.x1.abs()).max((e.x0 + dx).abs()).max((e.x1 + dx).abs());
        let (x0, x1) = (e.x0 + dx, e.x1 + dx);
        let (y0, y1) = (e.y0 + dy, e.y1 + dy);
        minx = minx.min(x0.min(x1));
        maxx = maxx.max(x0.max(x1));
        miny = miny.min(y0.min(y1));
        maxy = maxy.max(y0.max(y1));
    }
    if !(minx.is_finite() && maxx.is_finite() && miny.is_finite() && maxy.is_finite()) {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let ss = SS as f32;
    let px0 = ((minx / ss).floor() - 1.0).max(0.0) as u32;
    let py0 = ((miny / ss).floor() - 1.0).max(0.0) as u32;
    let px1 = (((maxx / ss).ceil() + 1.0).max(0.0) as u32).min(w);
    let py1 = (((maxy / ss).ceil() + 1.0).max(0.0) as u32).min(h);
    if px1 <= px0 || py1 <= py0 {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let (bw, bh) = (px1 - px0, py1 - py0);
    let (sx0, sx1) = (px0 * SS, px1 * SS);
    let mut acc = vec![0u16; (bw * bh) as usize];

    let tops: Vec<f32> = edges.iter().map(|e| e.y0.min(e.y1)).collect();
    let mut order: Vec<u32> = (0..edges.len() as u32).collect();
    order.sort_by(|&a, &b| {
        let top = |i: u32| tops.get(i as usize).copied().unwrap_or(f32::NAN);
        top(a)
            .partial_cmp(&top(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut next = 0usize;
    let mut crossings: Vec<(f32, u32, i32)> = Vec::with_capacity(1024);
    let mut runs: Vec<(f32, f32)> = Vec::with_capacity(64);
    let join = join_for(xmax);
    for sy in (py0 * SS)..(py1 * SS) {
        let y = sy as f32 + 0.5 - dy;
        crossings.retain(|&(_, i, _)| edges.get(i as usize).is_some_and(|e| e.y0.max(e.y1) > y));
        while let Some(&i) = order.get(next) {
            if !tops.get(i as usize).is_some_and(|&t| t <= y) {
                break;
            }
            let Some(e) = edges.get(i as usize) else {
                next += 1;
                continue;
            };
            if e.y0.max(e.y1) > y {
                let t = (y - e.y0) / (e.y1 - e.y0);
                let x = e.x0 + t * (e.x1 - e.x0) + dx;
                let wind = if e.y1 > e.y0 { 1 } else { -1 };
                crossings.push((x, i, wind));
            }
            next += 1;
        }
        if crossings.is_empty() {
            continue;
        }
        for c in crossings.iter_mut() {
            let Some(e) = edges.get(c.1 as usize) else {
                continue;
            };
            let t = (y - e.y0) / (e.y1 - e.y0);
            c.0 = e.x0 + t * (e.x1 - e.x0) + dx;
        }
        if crossings.iter().any(|c| c.0.is_nan()) {
            crossings.sort_by(|a, b| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.1.cmp(&b.1))
            });
        } else {
            // Stable, and the order of equal positions is the order the edges
            // were met in, which is what the insertion sort here kept.
            crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        let row = (sy / SS - py0) as usize * bw as usize;
        let mut wind = 0i32;
        let inside_at = |w: i32| match rule {
            Rule::NonZero => w != 0,
            Rule::EvenOdd => w & 1 != 0,
        };
        runs.clear();
        let mut run_start = 0.0f32;
        for &(x, _, wnd) in &crossings {
            let before = wind;
            wind += wnd;
            if !inside_at(before) && inside_at(wind) {
                run_start = x;
            } else if inside_at(before) && !inside_at(wind) && x > run_start {
                // Two fan triangles meet along an edge both of them carry, and
                // each reports it at the same position to within the rounding
                // of the float. When the one that leaves is met before the one
                // that enters the count touches zero for no width at all, and
                // the run is cut in two there. A gap that narrow is not a gap.
                match runs.last_mut() {
                    Some(last) if run_start - last.1 <= join => last.1 = x,
                    _ => runs.push((run_start, x)),
                }
            }
        }
        for &(run_start, x) in &runs {
            // A run is measured whole, from where the fill rule starts keeping
            // the span to where it stops. Two triangles that meet inside a
            // pixel make one run there; measured as two spans each rounds its
            // own half and the pixel on the shared edge comes out a unit or two
            // short of full.
            let a0 = (run_start as f64).max(sx0 as f64).min(sx1 as f64);
            let b0 = (x as f64).max(sx0 as f64).min(sx1 as f64);
            if b0 > a0 {
                let ss_f = ss as f64;
                let mut p = (a0 / ss_f).floor().max(0.0) as usize;
                while p < bw as usize + px0 as usize {
                    let pa = p as f64 * ss_f;
                    if pa >= b0 {
                        break;
                    }
                    let a = a0.max(pa);
                    let b = b0.min(pa + ss_f);
                    if b > a {
                        let units = (((b - a) * HSUB as f64) + 0.5) as u32;
                        let slot = row + p - px0 as usize;
                        if let Some(v) = acc.get_mut(slot) {
                            *v = v.saturating_add(units.min(SS * HSUB) as u16);
                        }
                    }
                    p += 1;
                }
            }
        }
    }
    // Two runs that touch inside a pixel round their halves up on their own,
    // so a pixel can accumulate a unit or two past full. Clamping is what keeps
    // that a fraction of a level instead of a byte that wrapped past 255 and
    // came back near zero.
    let cov: Vec<u8> = acc
        .iter()
        .map(|&a| ((a as u32 * 255 + FULL / 2) / FULL).min(255) as u8)
        .collect();
    Coverage { x: px0, y: py0, w: bw, h: bh, data: cov }
}
