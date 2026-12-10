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

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used)]
#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Edge> {
        let pts = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        poly_edges(&[&pts[..]], 1.0, 0.0, 0.0)
    }

    fn at(c: &Coverage, x: u32, y: u32) -> u8 {
        let ix = (y - c.y) as usize * c.w as usize + (x - c.x) as usize;
        *c.data.get(ix).expect("the sample point is inside the tile")
    }

    /// A rectangle on the pixel grid covers whole pixels and nothing else: the
    /// answer the geometry path has always given for an axis-aligned edge.
    #[test]
    fn a_grid_aligned_rectangle_is_exact() {
        let c = fill_edges_bbox(&rect(4.0, 6.0, 9.0, 11.0), 16, 16, 0.0, 0.0);
        for y in 6..11 {
            for x in 4..9 {
                assert_eq!(at(&c, x, y), 255, "inside at {x},{y}");
            }
        }
        assert_eq!(at(&c, 3, 8), 0);
        assert_eq!(at(&c, 9, 8), 0);
        assert_eq!(at(&c, 6, 5), 0);
        assert_eq!(at(&c, 6, 11), 0);
    }

    /// A vertical edge halfway across a pixel column gives that column half a
    /// pixel of coverage. Snapping the span to the pixel boundary gave it all or
    /// nothing, which is the horizontal staircase.
    #[test]
    fn a_vertical_edge_between_pixels_is_half_a_pixel() {
        let c = fill_edges_bbox(&rect(4.5, 2.0, 9.0, 12.0), 16, 16, 0.0, 0.0);
        assert_eq!(at(&c, 4, 8), 128, "half a column");
        assert_eq!(at(&c, 5, 8), 255, "a whole column");
        assert_eq!(at(&c, 8, 8), 255);
        assert_eq!(at(&c, 3, 8), 0);
    }

    /// A diagonal band carries the same coverage on every row it crosses, which
    /// is what it means for the edge to be antialiased rather than quantised.
    #[test]
    fn a_diagonal_band_holds_its_coverage_across_rows() {
        let pts = [(4.0, 4.0), (20.0, 20.0), (20.0, 24.0), (4.0, 8.0)];
        let edges = poly_edges(&[&pts[..]], 1.0, 0.0, 0.0);
        let c = fill_edges_bbox(&edges, 32, 32, 0.0, 0.0);
        let mass = |y: u32| -> u32 {
            let row = (y - c.y) as usize * c.w as usize;
        (0..c.w).map(|i| *c.data.get(row + i as usize).expect("the row is inside the tile") as u32).sum()
        };
        let first = mass(8);
        for y in 9..19 {
            let m = mass(y);
            let d = (m as i32 - first as i32).abs();
            assert!(d <= 4 * 255 / 16, "row {y} carries {m}, row 8 carries {first}");
        }
    }

    /// Winding is non-zero, so the two triangles of a quad fill as one shape and
    /// the shared diagonal is not counted twice.
    #[test]
    fn a_quad_of_two_triangles_has_no_seam() {
        let q = [(4.0f32, 4.0f32), (20.0, 4.0), (20.0, 20.0), (4.0, 20.0)];
        let (a, b) = (q[0], q[1]);
        let (c, d) = (q[2], q[3]);
        let t1 = crate::raster::Triangle::new(
            crate::raster::Pt::new(a.0, a.1),
            crate::raster::Pt::new(b.0, b.1),
            crate::raster::Pt::new(c.0, c.1),
        )
        .expect("a triangle")
        .0;
        let t2 = crate::raster::Triangle::new(
            crate::raster::Pt::new(a.0, a.1),
            crate::raster::Pt::new(c.0, c.1),
            crate::raster::Pt::new(d.0, d.1),
        )
        .expect("a triangle")
        .0;
        let cov = fill_edges_bbox(&tri_edges(&[t1, t2]), 32, 32, 0.0, 0.0);
        for y in 4..20 {
            for x in 4..20 {
                assert_eq!(at(&cov, x, y), 255, "the quad is solid at {x},{y}");
            }
        }
    }

    /// The tolerance is four float steps at the coordinate, which is 1/1024 in
    /// the octave the scene fixtures sit in, doubles with each octave, and stops
    /// at a sixteenth.
    #[test]
    fn the_join_is_four_float_steps_at_the_position_up_to_a_cap() {
        assert_eq!(join_for(2048.0), 1.0 / 1024.0);
        assert_eq!(join_for(4000.0), 1.0 / 1024.0);
        assert_eq!(join_for(4096.0), 1.0 / 512.0);
        assert_eq!(join_for(-12000.0), 1.0 / 256.0);
        assert_eq!(join_for(36000.0), 1.0 / 64.0);
        assert!(join_for(100.0) < 1.0 / 1024.0);
        assert_eq!(join_for(1.0e9), 1.0 / 16.0);
        assert_eq!(join_for(f32::INFINITY), 1.0 / 16.0);
    }

    /// The seam a shared edge leaves is the float rounding of two crossings
    /// that are the same place, and that rounding grows with how far the tile's
    /// own origin is from the position. A fan and a diagonal both hold it at
    /// zero from the origin out to sixteen thousand pixels.
    ///
    /// The fan of a round shape: a centre and a ring, one triangle per rim
    /// segment, all wound the same way.
    #[test]
    fn a_fan_has_no_seam_however_far_from_the_origin() {
        use crate::raster::{Pt, Triangle};
        for &off in &[0.0f32, 700.0, 3000.0, 9000.0, 16000.0] {
            let (cx, cy, rad) = (off + 60.37f32, 61.21f32, 50.0f32);
            let n = 24;
            let ring: Vec<(f32, f32)> = (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    (cx + rad * a.cos(), cy + rad * a.sin())
                })
                .collect();
            let tris: Vec<Triangle> = (0..n)
                .map(|i| {
                    let p = ring.get(i).copied().expect("the ring point");
                    let q = ring.get((i + 1) % n).copied().expect("the next ring point");
                    Triangle::new(Pt::new(p.0, p.1), Pt::new(cx, cy), Pt::new(q.0, q.1)).expect("a triangle").0
                })
                .collect();
            let cov = fill_edges_bbox(&tri_edges(&tris), 16200, 130, 0.0, 0.0);
            let mut short = 0;
            for y in 0..130u32 {
                for x in (off as u32)..(off as u32 + 125) {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    if dx * dx + dy * dy < (rad - 1.5) * (rad - 1.5)
                        && y >= cov.y
                        && y < cov.y + cov.h
                        && x >= cov.x
                        && x < cov.x + cov.w
                        && at(&cov, x, y) != 255
                    {
                        short += 1;
                    }
                }
            }
            assert_eq!(short, 0, "pixels short of full inside the fan at offset {off}");
        }
    }

    /// The same shared edge as a quad of two triangles, its diagonal at an
    /// angle that is no friend of the float, is solid inside at every offset.
    #[test]
    fn a_shared_diagonal_has_no_seam_however_far_from_the_origin() {
        use crate::raster::{Pt, Triangle};
        for &off in &[0.0f32, 700.0, 3000.0, 9000.0, 16000.0] {
            let p = |x: f32, y: f32| Pt::new(off + x + 0.37, y + 0.21);
            let (a, b, c, d) = (p(3.0, 0.0), p(41.3, 1.7), p(40.1, 29.9), p(2.2, 31.1));
            let tri = |u: Pt, v: Pt, w: Pt| Triangle::new(u, v, w).expect("a triangle").0;
            let edges = tri_edges(&[tri(a, c, d), tri(a, b, c)]);
            let cov = fill_edges_bbox(&edges, 16100, 40, 0.0, 0.0);
            let mut short = 0;
            for y in 4..26u32 {
                for x in (off as u32 + 8)..(off as u32 + 36) {
                    if at(&cov, x, y) != 255 {
                        short += 1;
                    }
                }
            }
            assert_eq!(short, 0, "pixels short of full inside the quad at offset {off}");
        }
    }

    /// The same quad with its edges half a pixel off the grid and its shared
    /// diagonal running down the middle of a pixel column. Each half rounds its
    /// overlap with that column on its own, so the column's accumulator lands
    /// one unit past full, and the cast to a byte wrapped that past 255 and back
    /// to 3: a near-black dot on the diagonal of a solid stroke, every other
    /// row. Coverage is a fraction of a pixel and nothing can be more than all
    /// of it.
    #[test]
    fn a_shared_diagonal_that_rounds_past_full_is_still_full() {
        let q = [(0.5f32, 0.0f32), (0.5, 60.0), (3.5, 60.0), (3.5, 0.0)];
        let mk = |p: (f32, f32), r: (f32, f32), s: (f32, f32)| {
            crate::raster::Triangle::new(
                crate::raster::Pt::new(p.0, p.1),
                crate::raster::Pt::new(r.0, r.1),
                crate::raster::Pt::new(s.0, s.1),
            )
            .expect("a triangle")
            .0
        };
        let edges = tri_edges(&[mk(q[0], q[1], q[2]), mk(q[0], q[2], q[3])]);
        let cov = fill_edges_bbox(&edges, 8, 64, 0.0, 0.0);
        // Columns 1 and 2 are a whole pixel inside the stroke whatever the
        // diagonal does, and a pixel inside a solid stroke is all of it.
        for y in 0..60u32 {
            assert_eq!(at(&cov, 1, y), 255, "column 1 of row {y}");
            assert_eq!(at(&cov, 2, y), 255, "column 2 of row {y}");
        }
    }

    /// Where a horizontal edge's coverage comes from, row by row. The band
    /// starts a third of a pixel into row 20; the sweep reports 191 of 255 for
    /// that row, because the edge is quantised to the sub-scanline grid: with
    /// four sub-scanlines a row can only report a multiple of a quarter, and
    /// three of the four land inside. This is the derivation for the dash and
    /// axis numbers, and it is the bias a measured horizontal overlap would
    /// remove.
    #[test]
    fn a_horizontal_edge_is_quantised_to_the_sub_scanline_grid() {
        let c = fill_edges_bbox(&rect(4.0, 20.3, 12.0, 24.0), 24, 28, 0.0, 0.0);
        let rows: Vec<u8> = (c.y..c.y + c.h).map(|y| at(&c, 8, y)).collect();
        println!("rows {}..{}: {rows:?}", c.y, c.y + c.h);
        let first = at(&c, 8, 20);
        let three_quarters = (255.0f32 * 3.0 / SS as f32).round() as u8;
        assert_eq!(
            first, three_quarters,
            "three of the four sub-scanlines of row 20 are inside, and a row can only report whole ones"
        );
        let truth = (255.0f32 * 0.7).round() as i32;
        assert!(
            (first as i32 - truth).abs() <= 255 / SS as i32,
            "the error is bounded by one sub-scanline"
        );
    }

    /// The seam test: one slanted stroke as the geometry path builds it, a quad
    /// of two triangles, swept as a union against swept triangle by triangle and
    /// composited the way the renderer does it. If the union holds the stroke's
    /// width and the composited pair does not, the loss is the internal diagonal
    /// being blended twice rather than the sweep.
    #[test]
    fn a_quad_blended_per_triangle_loses_its_diagonal() {
        let (x0, y0) = (8.0f32, 8.0f32);
        let (x1, y1) = (28.0f32, 28.0f32);
        let (nx, ny) = (-std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
        let a = (x0 + nx * 0.5, y0 + ny * 0.5);
        let b = (x0 - nx * 0.5, y0 - ny * 0.5);
        let c = (x1 - nx * 0.5, y1 - ny * 0.5);
        let d = (x1 + nx * 0.5, y1 + ny * 0.5);
        let mk = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
            crate::raster::Triangle::new(
                crate::raster::Pt::new(p.0, p.1),
                crate::raster::Pt::new(q.0, q.1),
                crate::raster::Pt::new(r.0, r.1),
            )
            .expect("a triangle")
            .0
        };
        let t1 = mk(a, b, c);
        let t2 = mk(a, c, d);
        let both = fill_edges_bbox(&tri_edges(&[t1, t2]), 64, 64, 0.0, 0.0);
        let one = fill_edges_bbox(&tri_edges(&[t1]), 64, 64, 0.0, 0.0);
        let two = fill_edges_bbox(&tri_edges(&[t2]), 64, 64, 0.0, 0.0);
        let val = |c: &Coverage, x: u32, y: u32| -> f32 {
            if x < c.x || y < c.y || x >= c.x + c.w || y >= c.y + c.h {
                0.0
            } else {
                *c.data.get(((y - c.y) * c.w + (x - c.x)) as usize).expect("the sample point is inside the tile") as f32 / 255.0
            }
        };
        for y in [12u32, 20, 24] {
            let union: f32 = (0..64).map(|x| val(&both, x, y)).sum();
            let mut apart = 0.0f32;
            for x in 0..64 {
                let (p, q) = (val(&one, x, y), val(&two, x, y));
                apart += p + q * (1.0 - p);
            }
            println!("row {y}: union {union:.3}  blended per triangle {apart:.3}");
            assert!(union >= apart, "the union cannot be narrower than its parts");
        }
    }

    /// Does subtracting the span's origin change the coverage it reports? The
    /// same triangle is swept twice: once where it is, over a surface-sized
    /// box, and once with the box origin subtracted, over a box the size of the
    /// span. If the two disagree, the renderer's shift is where the coverage
    /// goes.
    #[test]
    fn a_tile_built_from_the_span_origin_holds_what_the_absolute_one_holds() {
        let (x0, y0) = (8.0f32, 8.0f32);
        let (x1, y1) = (28.0f32, 28.0f32);
        let (nx, ny) = (-std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
        let mk = |p: (f32, f32)| crate::raster::Pt::new(p.0, p.1);
        let t = crate::raster::Triangle::new(
            mk((x0 + nx * 0.5, y0 + ny * 0.5)),
            mk((x0 - nx * 0.5, y0 - ny * 0.5)),
            mk((x1 - nx * 0.5, y1 - ny * 0.5)),
        )
        .expect("a triangle")
        .0;
        let abs = fill_edges_bbox(&tri_edges(&[t]), 64, 64, 0.0, 0.0);
        let o = 7u32;
        let ss = SS as f32;
        let rel = fill_edges_bbox(
            &tri_edges(&[t]),
            64 - o,
            64 - o,
            -(o as f32) * ss,
            -(o as f32) * ss,
        );
        let val = |c: &Coverage, x: u32, y: u32| -> f32 {
            if x < c.x || y < c.y || x >= c.x + c.w || y >= c.y + c.h {
                0.0
            } else {
                *c.data.get(((y - c.y) * c.w + (x - c.x)) as usize).expect("the sample point is inside the tile") as f32 / 255.0
            }
        };
        let (mut ta, mut tb) = (0.0f32, 0.0f32);
        for y in o..64 {
            for x in o..64 {
                ta += val(&abs, x, y);
            }
        }
        for y in 0..(64 - o) {
            for x in 0..(64 - o) {
                tb += val(&rel, x, y);
            }
        }
        println!("absolute {ta:.3}  from the span origin {tb:.3}");
        assert!((ta - tb).abs() < 0.5, "the shift must not change the coverage");
    }

    #[test]
    fn a_second_loop_the_same_way_round_is_a_hole_only_under_even_odd() {
        let outer = [(0.0f32, 0.0f32), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)];
        let inner = [(2.0f32, 2.0f32), (6.0, 2.0), (6.0, 6.0), (2.0, 6.0)];
        let paths: [&[(f32, f32)]; 2] = [&outer, &inner];
        let edges = poly_edges(&paths, 1.0, 0.0, 0.0);
        let nz = fill_edges_rule(&edges, 8, 8, 0.0, 0.0, Rule::NonZero);
        let eo = fill_edges_rule(&edges, 8, 8, 0.0, 0.0, Rule::EvenOdd);
        // (4,4) is inside both loops: winding 2 keeps it filled, parity 2 makes it a hole.
        assert_eq!(nz.get(4 * 8 + 4).copied(), Some(255), "nonzero fills the inner loop");
        assert_eq!(eo.get(4 * 8 + 4).copied(), Some(0), "even-odd leaves it empty");
        // (1,1) is inside the outer loop only: both rules fill it.
        assert_eq!(nz.get(1 * 8 + 1).copied(), Some(255), "nonzero fills the ring");
        assert_eq!(eo.get(1 * 8 + 1).copied(), Some(255), "even-odd fills the ring");
    }
}
