//! Where the drawing sits on the screen, and what a line becomes there.
//!
//! The window's command set has no stroked segment: the nearest filled shape that
//! is not axis-aligned is a triangle, so a line on screen is a quad split into two
//! of them. This module turns a [`Drawing`] and a [`View`] into those quads, and it
//! owns the transform so that a zoom cannot disagree with a pan about where a point
//! is.
//!
//! The arithmetic is in device pixels and in the drawing's own units, and nothing
//! here rounds a coordinate: the window is free to floor when it rasterises, and a
//! reader that rounded first would lose a line thinner than the rounding.
//!
//! Curves are tessellated to a chord tolerance of half a device pixel, which is
//! finer than a screen can show and cheap enough to rebuild on every pan: the
//! tolerance is a screen-space quantity, so the segment count changes with the
//! zoom and a circle never looks like a polygon at one scale and a circle at
//! another.

use super::model::{Color, Drawing, Geometry, Point2};
use sigha_base::GlyphOutlines;

use super::text::{spans_at, text_bounds};

/// What part of the drawing is on screen, and how big the screen is.
///
/// `centre` is a point in the drawing's own units, and `px_per_unit` is the scale:
/// a drawing unit that is 0.4 px long is zoomed out. Screen coordinates are the
/// window's: x right, y **down**, which is the one place this module flips an axis,
/// because a drawing's y goes up and a window's does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub centre: Point2,
    pub px_per_unit: f64,
    pub width: f64,
    pub height: f64,
}

/// Pieces the dash walk may cut in one pass over a drawing.
///
/// A dashed line is cut once per pattern repeat, and the repeat is the file's
/// pattern times its `$LTSCALE` times this view's scale: a 10-unit line at 800
/// device units is 19 pieces at `$LTSCALE` 1, 18,857 at 1e-3, 1,885,619 at 1e-5
/// (300 ms) and 188 million at 1e-7, which is an out-of-memory kill from a
/// 250-byte file. Measured here, 262,144 pieces take about 40 ms, so this bounds
/// one pass near that. When it runs out the rest of the segment is drawn as one
/// solid quad: a document that opens with a note beats one that dies, and beats
/// one that quietly loses half a line.
const MAX_DASH_QUADS: usize = 262_144;

/// What one pass may still cut, and how many segments the budget ran out on.
struct DashBudget {
    left: usize,
    solid: usize,
}

impl DashBudget {
    fn new() -> DashBudget {
        DashBudget { left: MAX_DASH_QUADS, solid: 0 }
    }

    /// The note for a pass that ran out, naming the limit and what it covered.
    fn note(&self) -> Option<String> {
        if self.solid == 0 {
            return None;
        }
        Some(match self.solid {
            1 => format!(
                "the dash walk reached its budget of {} pieces; one segment past it is drawn as one solid quad",
                MAX_DASH_QUADS
            ),
            n => format!(
                "the dash walk reached its budget of {} pieces; {} segments past it are drawn as one solid quad each",
                MAX_DASH_QUADS, n
            ),
        })
    }
}

impl View {
    /// A view that puts `extents` in the middle of a window, with a margin in
    /// pixels, at the largest scale that fits both axes.
    pub fn fit(extents: (Point2, Point2), width: f64, height: f64, margin_px: f64) -> View {
        let (lo, hi) = extents;
        let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let usable_w = (width - 2.0 * margin_px).max(1.0);
        let usable_h = (height - 2.0 * margin_px).max(1.0);
        let span_x = (hi[0] - lo[0]).abs();
        let span_y = (hi[1] - lo[1]).abs();
        let scale_x = if span_x > 0.0 { usable_w / span_x } else { f64::INFINITY };
        let scale_y = if span_y > 0.0 { usable_h / span_y } else { f64::INFINITY };
        let px_per_unit = scale_x.min(scale_y);
        View {
            centre,
            px_per_unit: if px_per_unit.is_finite() { px_per_unit } else { 1.0 },
            width,
            height,
        }
    }

    /// A point in the drawing's units, in screen pixels.
    pub fn to_screen(&self, p: Point2) -> Point2 {
        [
            (p[0] - self.centre[0]) * self.px_per_unit + self.width / 2.0,
            self.height / 2.0 - (p[1] - self.centre[1]) * self.px_per_unit,
        ]
    }

    /// A screen pixel, in the drawing's units.
    pub fn to_world(&self, q: Point2) -> Point2 {
        [
            (q[0] - self.width / 2.0) / self.px_per_unit + self.centre[0],
            self.centre[1] - (q[1] - self.height / 2.0) / self.px_per_unit,
        ]
    }

    /// Move the drawing by a drag in pixels: the point under the finger stays
    /// under the finger, which is what a pan has to mean.
    pub fn pan_px(&mut self, dx: f64, dy: f64) {
        self.centre[0] -= dx / self.px_per_unit;
        self.centre[1] += dy / self.px_per_unit;
    }

    /// Zoom by `factor` about a screen point, keeping the world point under that
    /// point where it is. Zooming about the window's centre instead moves the thing
    /// a person was looking at, which is the bug every naive zoom has.
    pub fn zoom_at(&mut self, factor: f64, at: Point2) {
        if !matches!(factor.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater)) || !factor.is_finite() {
            return;
        }
        let before = self.to_world(at);
        self.px_per_unit *= factor;
        let after = self.to_world(at);
        self.centre[0] += before[0] - after[0];
        self.centre[1] += before[1] - after[1];
    }

    /// The quads a window fills to draw this drawing, in screen pixels.
    ///
    /// One quad per straight run, each at the width the file states and no thinner
    /// than `floor_px`. A curve is tessellated first, so the count is the drawing's
    /// segments at this zoom and not the file's entity count: that is the number a
    /// window cares about, and the number this reports.
    pub fn quads(&self, drawing: &Drawing, floor_px: f64) -> Vec<[Point2; 4]> {
        self.strokes_weighted(drawing, floor_px).into_iter().map(|(_, _, q)| q).collect()
    }

    /// Text as axis-aligned rectangles on the pixel grid, one per scanline span.
    ///
    /// Rectangles rather than two triangles per span because a triangle's diagonal
    /// cuts every pixel it crosses in half: composited twice, a letter's interior
    /// comes out at three-quarter coverage instead of full, which is a grey stem
    /// where a black one was asked for. A rectangle has no diagonal.
    pub fn text_rects<F: GlyphOutlines + ?Sized>(
        &self,
        drawing: &Drawing,
        face: Option<&F>,
    ) -> Vec<(u16, Color, [f64; 4])> {
        let Some(face) = face else { return vec![] };
        let mut out = Vec::new();
        for (layer, color, g) in drawing.drawn_entities() {
            if !matches!(g, Geometry::Text { .. } | Geometry::MText { .. }) {
                continue;
            }
            let Some((lo, hi)) = text_bounds(face, drawing, &g) else { continue };
            let (s_lo, s_hi) = (self.to_screen([0.0, lo])[1], self.to_screen([0.0, hi])[1]);
            let (k0, k1) = (s_lo.min(s_hi).floor(), s_lo.max(s_hi).ceil());
            let mut k = k0;
            while k < k1 {
                let y = self.to_world([0.0, k + 0.5])[1];
                for (x0, x1) in spans_at(face, drawing, &g, y) {
                    let sx0 = self.to_screen([x0, 0.0])[0];
                    let sx1 = self.to_screen([x1, 0.0])[0];
                    out.push((layer, color, [sx0.min(sx1), k, (sx1 - sx0).abs(), 1.0]));
                }
                k += 1.0;
            }
        }
        out
    }

    /// The same quads, with text placed using `face`.
    ///
    /// A file names a font and carries none, so text can only be drawn with a face
    /// this program has. Passing `None` draws no text at all, which is the honest
    /// result of having no face: a substituted letter is a decision, and a decision
    /// belongs in the loss table rather than in a silent default.
    pub fn strokes_with_face<F: GlyphOutlines + ?Sized>(
        &self,
        drawing: &Drawing,
        floor_px: f64,
        face: Option<&F>,
    ) -> Vec<(u16, Color, [Point2; 4])> {
        let mut out = self.strokes_weighted(drawing, floor_px);
        let Some(face) = face else { return out };
        for (layer, color, g) in drawing.drawn_entities() {
            if !matches!(g, Geometry::Text { .. } | Geometry::MText { .. }) {
                continue;
            }
            // Filled, not stroked: a letter in a drawing is a shape, and an outline
            // of a letter is a drawing of its edge. The bands are one device pixel
            // tall and their edges sit on whole pixels, because a band whose edge
            // falls inside a pixel is antialiased against the page on both sides of
            // the seam and the letter comes out striped.
            let Some((lo, hi)) = text_bounds(face, drawing, &g) else { continue };
            let (s_lo, s_hi) = (self.to_screen([0.0, lo])[1], self.to_screen([0.0, hi])[1]);
            let (k0, k1) = (s_lo.min(s_hi).floor(), s_lo.max(s_hi).ceil());
            let mut k = k0;
            while k < k1 {
                let y = self.to_world([0.0, k + 0.5])[1];
                for (x0, x1) in spans_at(face, drawing, &g, y) {
                    let sx0 = self.to_screen([x0, 0.0])[0];
                    let sx1 = self.to_screen([x1, 0.0])[0];
                    out.push((layer, color, [[sx0, k], [sx1, k], [sx1, k + 1.0], [sx0, k + 1.0]]));
                }
                k += 1.0;
            }
        }
        out
    }

    /// The same quads, each at the width the file states for it.
    ///
    /// The weight arrives in millimetres and is converted through the drawing's
    /// own unit and this view's scale, then floored at `floor_px`: a weight
    /// thinner than a device pixel is drawn at one device pixel, which is what a
    /// CAD viewer does and what keeps a 0.13 mm line visible on a plan two metres
    /// across. A file that states no weight, and a drawing whose unit is unknown,
    /// both draw at the floor - the difference between them is what the loss table
    /// says, not what the page shows.
    pub fn strokes_weighted(&self, drawing: &Drawing, floor_px: f64) -> Vec<(u16, Color, [Point2; 4])> {
        self.strokes_weighted_noting(drawing, floor_px, &mut Vec::new())
    }

    /// The same quads, and a note in `notes` when the dash walk ran out of budget.
    ///
    /// The note names the limit and how many segments it covered, so a caller with
    /// somewhere to say it can: a page that silently stops cutting dashes is a page
    /// that lies about the drawing.
    pub fn strokes_weighted_noting(
        &self,
        drawing: &Drawing,
        floor_px: f64,
        notes: &mut Vec<String>,
    ) -> Vec<(u16, Color, [Point2; 4])> {
        let scale = (self.to_screen([1.0, 0.0])[0] - self.to_screen([0.0, 0.0])[0]).abs();
        let per_metre = drawing.convention.unit.per_metre().unwrap_or(0.0);
        // The floor is the caller's, in the caller's own device unit: pixels for a
        // window, points for a page. A constant here would mean half a pixel in
        // one caller and half a point in another, and the two are not the same
        // size - that is what this replaced.
        let floor = floor_px;
        let mut out = Vec::new();
        let mut budget = DashBudget::new();
        for (layer, color, g, mm, dash) in drawing.drawn_entities_weighted() {
            let width = match mm {
                Some(mm) if per_metre > 0.0 => {
                    (mm as f64 / 1000.0 * per_metre * scale).max(floor)
                }
                _ => floor,
            };
            // A dash length is in the drawing's own unit, so it takes the two
            // conversions a weight takes: the file's linetype scale, and this
            // view's device units per drawing unit. A file with no $LTSCALE reads
            // as 1.0, which is the format's own default and not a guess.
            let pat = dash.map(|p| dash_in_device(&p, drawing.linetype_scale * scale));
            self.push_geometry(&mut out, layer, color, &g, width, pat.as_deref(), &mut budget);
        }
        if let Some(n) = budget.note() {
            notes.push(n);
        }
        out
    }

    fn push_geometry(
        &self,
        out: &mut Vec<(u16, Color, [Point2; 4])>,
        layer: u16,
        color: Color,
        g: &Geometry,
        width_px: f64,
        dash: Option<&[f64]>,
        budget: &mut DashBudget,
    ) {
        let half = width_px / 2.0;
        {
            // One state for the whole record, so the dash phase carries across the
            // runs of a polyline instead of restarting at every vertex: a dashed
            // polyline whose dashes reset at each corner is not the pattern the
            // file states.
            let mut state = DashState::new();
            let mut qs: Vec<[Point2; 4]> = Vec::new();
            match g {
                Geometry::Line { a, b } => push_run(&mut qs, &[*a, *b], self, half, false, dash, &mut state, budget),
                Geometry::Polyline { points, bulges, closed } => {
                    let runs = polyline_runs(points, bulges, *closed, self);
                    for run in runs {
                        push_run(&mut qs, &run, self, half, false, dash, &mut state, budget);
                    }
                }
                Geometry::Circle { center, radius } => {
                    let pts = ellipse_points(*center, [*radius, 0.0], 1.0, 0.0, std::f64::consts::TAU, self);
                    push_run(&mut qs, &pts, self, half, true, dash, &mut state, budget);
                }
                Geometry::Arc { center, radius, start_deg, end_deg } => {
                    let a = start_deg.to_radians();
                    let mut sweep = (end_deg - start_deg).to_radians();
                    if sweep <= 0.0 {
                        sweep += std::f64::consts::TAU;
                    }
                    let pts = ellipse_points(*center, [*radius, 0.0], 1.0, a, sweep, self);
                    push_run(&mut qs, &pts, self, half, false, dash, &mut state, budget);
                }
                Geometry::Ellipse { center, major_axis, ratio, start_rad, end_rad } => {
                    let mut sweep = end_rad - start_rad;
                    if sweep <= 0.0 {
                        sweep += std::f64::consts::TAU;
                    }
                    let pts = ellipse_points(*center, *major_axis, *ratio, *start_rad, sweep, self);
                    push_run(&mut qs, &pts, self, half, (sweep - std::f64::consts::TAU).abs() < 1e-9, dash, &mut state, budget);
                }
                Geometry::Spline { points, .. } => push_run(&mut qs, points, self, half, false, dash, &mut state, budget),
                // A point, a text item, a fill and a dimension are not lines; the
                // view census counts them so the window can say what it is missing.
                Geometry::Point { .. }
                | Geometry::Text { .. }
                | Geometry::MText { .. }
                | Geometry::Solid { .. }
                | Geometry::Insert { .. }
                | Geometry::Dimension { .. } => {}
            }
            out.extend(qs.into_iter().map(|q| (layer, color, q)));
        }
    }
}

/// A quad for each segment of a run, as two triangles' worth of corners.
///
/// The four corners are the segment's ends offset by half the width along the
/// segment's normal, so a horizontal and a vertical line come out the same width,
/// and a diagonal one is not thinner than it looks.
fn push_run(
    out: &mut Vec<[Point2; 4]>,
    pts: &[Point2],
    view: &View,
    half: f64,
    close: bool,
    dash: Option<&[f64]>,
    state: &mut DashState,
    budget: &mut DashBudget,
) {
    if pts.len() < 2 {
        return;
    }
    let Some(first) = pts.first().copied() else { return };
    let mut prev = view.to_screen(first);
    let n = if close { pts.len() } else { pts.len() - 1 };
    for i in 0..n {
        let Some(next_world) = pts.get((i + 1) % pts.len()).copied() else { continue };
        let next = view.to_screen(next_world);
        push_segment(out, prev, next, half, dash, state, budget);
        prev = next;
    }
}

/// One segment, or the visible parts of it when a dash pattern applies.
///
/// The pattern is walked in device units along the segment, and a piece that
/// crosses a pattern boundary is cut there rather than moved to it: the dashes
/// stay on the line, which is the difference between a dashed line and a line of
/// dashes near the line.
// elements.len() equals the pattern's length, which the arm above proved non-empty, and
// state.idx is only ever moved by a modulo of that same length.
#[allow(clippy::indexing_slicing)]
fn push_segment(
    out: &mut Vec<[Point2; 4]>,
    a: Point2,
    b: Point2,
    half: f64,
    dash: Option<&[f64]>,
    state: &mut DashState,
    budget: &mut DashBudget,
) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if !(len > 0.0) {
        return;
    }
    let elements = match dash {
        Some(p) if !p.is_empty() => dash_elements(p, half),
        _ => {
            push_quad(out, a, b, half);
            return;
        }
    };
    // A period under half a device unit cannot show a dash: every piece is thinner
    // than the pixel it lands on, and the line reads as solid however it is cut. So
    // it is drawn solid, which is both what the pattern looks like at this zoom and
    // what keeps a $LTSCALE of 1e-9 from asking for a piece every hundred-millionth
    // of a unit.
    if elements.iter().map(|e| e.0).sum::<f64>() < 0.5 {
        push_quad(out, a, b, half);
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    if !state.started {
        state.started = true;
        state.idx = 0;
        state.left = elements[0].0;
    }
    let mut t = 0.0;
    while t < len {
        if budget.left == 0 {
            // The budget is spent: the rest of this segment is one quad, so the
            // line stays where the file puts it and the pass still terminates.
            let from = [a[0] + ux * t, a[1] + uy * t];
            push_quad(out, from, b, half);
            budget.solid += 1;
            return;
        }
        if state.left <= 0.0 {
            state.idx = (state.idx + 1) % elements.len();
            state.left = elements[state.idx].0;
        }
        let step = state.left.min(len - t);
        if elements[state.idx].1 {
            let from = [a[0] + ux * t, a[1] + uy * t];
            let to = [a[0] + ux * (t + step), a[1] + uy * (t + step)];
            push_quad(out, from, to, half);
            budget.left -= 1;
        }
        t += step;
        state.left -= step;
    }
}

/// One segment as a quad, whatever it crosses.
fn push_quad(out: &mut Vec<[Point2; 4]>, a: Point2, b: Point2, half: f64) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if !(len > 0.0) {
        return;
    }
    let nx = -dy / len * half;
    let ny = dx / len * half;
    out.push([
        [a[0] + nx, a[1] + ny],
        [b[0] + nx, b[1] + ny],
        [b[0] - nx, b[1] - ny],
        [a[0] - nx, a[1] - ny],
    ]);
}

/// Where the last segment left off in the pattern.
///
/// Held across the segments and runs of one record so the phase continues: a
/// pattern restarted at every vertex draws a dash at each corner whatever the
/// pattern says.
struct DashState {
    idx: usize,
    left: f64,
    started: bool,
}

impl DashState {
    fn new() -> DashState {
        DashState { idx: 0, left: 0.0, started: false }
    }
}

/// The pattern as lengths and whether each one is drawn.
///
/// A negative element is a gap and a positive one is a dash. Zero is a dot, which
/// the format draws as a point; here it is drawn as one stroke width long, because
/// a zero-length quad is nothing and a dot that draws nothing is a gap.
fn dash_elements(pattern: &[f64], half: f64) -> Vec<(f64, bool)> {
    pattern
        .iter()
        .map(|v| if *v < 0.0 { (-*v, false) } else if *v == 0.0 { (2.0 * half, true) } else { (*v, true) })
        .collect()
}

/// A pattern given in drawing units, as device lengths.
fn dash_in_device(pattern: &[f64], device_per_unit: f64) -> Vec<f64> {
    pattern.iter().map(|v| v * device_per_unit).collect()
}

/// How many segments a curve of this screen radius needs at half a pixel of chord
/// error, capped so a circle zoomed to a hundred metres still terminates.
fn curve_segments(radius_px: f64) -> usize {
    if !matches!(radius_px.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater)) {
        return 1;
    }
    let tol = 0.5_f64;
    if radius_px <= tol {
        return 6;
    }
    let ratio = (1.0 - tol / radius_px).clamp(-1.0, 1.0);
    let step = 2.0 * ratio.acos();
    if !matches!(step.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater)) {
        return 512;
    }
    ((std::f64::consts::TAU / step).ceil() as usize).clamp(6, 512)
}

/// Points along an elliptical arc, in the drawing's units.
fn ellipse_points(center: Point2, major: Point2, ratio: f64, start: f64, sweep: f64, view: &View) -> Vec<Point2> {
    let major_len = (major[0] * major[0] + major[1] * major[1]).sqrt();
    let minor_len = major_len * ratio.abs();
    let radius_px = major_len.max(minor_len) * view.px_per_unit;
    let segments = curve_segments(radius_px);
    let rotation = major[1].atan2(major[0]);
    let mut out = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = start + sweep * (i as f64) / (segments as f64);
        let (sin_t, cos_t) = t.sin_cos();
        let (sin_r, cos_r) = rotation.sin_cos();
        let x = major_len * cos_t;
        let y = minor_len * sin_t;
        out.push([center[0] + x * cos_r - y * sin_r, center[1] + x * sin_r + y * cos_r]);
    }
    out
}

/// The runs a polyline makes, with each bulge replaced by the arc it stands for.
fn polyline_runs(points: &[Point2], bulges: &[f64], closed: bool, view: &View) -> Vec<Vec<Point2>> {
    if points.len() < 2 {
        return Vec::new();
    }
    let segments = if closed { points.len() } else { points.len() - 1 };
    let Some(first) = points.first().copied() else { return Vec::new() };
    let mut runs: Vec<Vec<Point2>> = Vec::new();
    let mut run: Vec<Point2> = vec![first];
    for i in 0..segments {
        let Some(a) = points.get(i).copied() else { continue };
        let Some(b) = points.get((i + 1) % points.len()).copied() else { continue };
        let bulge = bulges.get(i).copied().unwrap_or(0.0);
        if bulge.abs() < 1e-12 {
            run.push(b);
            continue;
        }
        // A bulge is tan(included angle / 4), which is how a drawing states an arc
        // inside a polyline without a second entity.
        let arc = bulge_arc(a, b, bulge, view);
        match arc.get(1..) {
            Some(rest) if arc.len() > 2 => run.extend_from_slice(rest),
            _ => run.push(b),
        }
    }
    if closed && run.len() > 1 {
        run.push(first);
    }
    if run.len() > 1 {
        runs.push(run);
    }
    runs
}

/// The points along the arc a bulge stands for, from `a` to `b`.
fn bulge_arc(a: Point2, b: Point2, bulge: f64, view: &View) -> Vec<Point2> {
    let chord = [b[0] - a[0], b[1] - a[1]];
    let len = (chord[0] * chord[0] + chord[1] * chord[1]).sqrt();
    if len <= 0.0 {
        return vec![a, b];
    }
    let theta = 4.0 * bulge.atan();
    let radius = len / (2.0 * (theta / 2.0).sin()).abs();
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    // The centre sits on the chord's perpendicular, at the distance the half angle
    // puts it; a positive bulge turns counter-clockwise, which fixes the side.
    let h = (radius * radius - len * len / 4.0).max(0.0).sqrt();
    let sign = if bulge > 0.0 { -1.0 } else { 1.0 };
    let centre = [mid[0] + sign * h * (-chord[1] / len), mid[1] + sign * h * (chord[0] / len)];
    let start = (a[1] - centre[1]).atan2(a[0] - centre[0]);
    let segments = curve_segments(radius * view.px_per_unit);
    let mut out = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = start + theta * (i as f64) / (segments as f64);
        let (sin_t, cos_t) = t.sin_cos();
        out.push([centre[0] + radius * cos_t, centre[1] + radius * sin_t]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::model::{drawing_convention, Color, Entity};
    use sigha_base::unit::Unit;

    fn panic_test() -> ! {
        // A test that cannot build its fixture has failed; this keeps the deny on
        // `panic` while still failing loudly.
        std::process::exit(101)
    }

    fn drawing_with(kind: Geometry) -> Drawing {
        let mut d = Drawing::new(drawing_convention(Unit::Millimetre));
        d.entities.push(Entity { layer: 0, color: Color::ByLayer, linetype: None, kind, handle: None, owner: None, linetype_scale: 1.0, lineweight: crate::draw::LineWeight::Default });
        d
    }

    #[test]
    fn a_point_round_trips_through_the_transform() {
        let v = View::fit(([0.0, 0.0], [100.0, 50.0]), 800.0, 600.0, 20.0);
        for p in [[0.0, 0.0], [100.0, 50.0], [37.5, 12.25], [-10.0, 90.0]] {
            let back = v.to_world(v.to_screen(p));
            assert!((back[0] - p[0]).abs() < 1e-9, "{p:?} -> {back:?}");
            assert!((back[1] - p[1]).abs() < 1e-9, "{p:?} -> {back:?}");
        }
    }

    #[test]
    fn fitting_puts_the_extents_inside_the_window_with_its_margin() {
        let v = View::fit(([0.0, 0.0], [100.0, 50.0]), 800.0, 600.0, 20.0);
        let lo = v.to_screen([0.0, 0.0]);
        let hi = v.to_screen([100.0, 50.0]);
        // The width is the binding constraint here, so x fills the margin exactly
        // and y is centred: y is also flipped, the drawing's low y being the
        // window's high y.
        assert!((lo[0] - 20.0).abs() < 1e-9, "{lo:?}");
        assert!((hi[0] - 780.0).abs() < 1e-9, "{hi:?}");
        assert!((lo[1] - 490.0).abs() < 1e-9, "{lo:?}");
        assert!((hi[1] - 110.0).abs() < 1e-9, "{hi:?}");
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor_where_it_is() {
        let mut v = View::fit(([0.0, 0.0], [100.0, 50.0]), 800.0, 600.0, 20.0);
        let cursor = [610.0, 240.0];
        let before = v.to_world(cursor);
        v.zoom_at(2.5, cursor);
        let after = v.to_world(cursor);
        assert!((after[0] - before[0]).abs() < 1e-9, "{before:?} {after:?}");
        assert!((after[1] - before[1]).abs() < 1e-9, "{before:?} {after:?}");
    }

    #[test]
    fn a_pan_moves_the_drawing_with_the_finger() {
        let mut v = View::fit(([0.0, 0.0], [100.0, 50.0]), 800.0, 600.0, 20.0);
        let p = [10.0, 10.0];
        let before = v.to_screen(p);
        v.pan_px(15.0, -7.0);
        let after = v.to_screen(p);
        assert!((after[0] - before[0] - 15.0).abs() < 1e-9);
        assert!((after[1] - before[1] + 7.0).abs() < 1e-9);
    }

    #[test]
    fn a_line_becomes_one_quad_of_the_width_asked_for() {
        let d = drawing_with(Geometry::Line { a: [0.0, 0.0], b: [100.0, 0.0] });
        let v = View::fit(([0.0, 0.0], [100.0, 100.0]), 1000.0, 1000.0, 0.0);
        let quads = v.quads(&d, 2.0);
        assert_eq!(quads.len(), 1);
        let Some([p0, p1, _, p3]) = quads.first().copied() else { panic_test() };
        // A horizontal line's quad is one pixel above and one below it.
        assert!((p0[1] - p3[1]).abs() - 2.0 < 1e-9);
        assert!((p0[0] - p1[0]).abs() > 900.0);
    }

    #[test]
    fn a_circle_is_tessellated_finer_as_it_gets_bigger_on_screen() {
        let small = drawing_with(Geometry::Circle { center: [0.0, 0.0], radius: 1.0 });
        let big = drawing_with(Geometry::Circle { center: [0.0, 0.0], radius: 1000.0 });
        let mut v = View::fit(([-1.0, -1.0], [1.0, 1.0]), 400.0, 400.0, 10.0);
        let near = v.quads(&small, 1.0).len();
        v.zoom_at(50.0, [200.0, 200.0]);
        let far = v.quads(&big, 1.0).len();
        assert!(near >= 6, "{near}");
        assert!(far > near, "{near} {far}");
    }

    #[test]
    fn a_bulge_becomes_an_arc_and_a_half_circle_lands_on_its_own_centre() {
        // A bulge of 1 is tan(90 degrees / 2), a half circle, so the arc's midpoint
        // is one radius off the chord's midpoint.
        let mut d = Drawing::new(drawing_convention(Unit::Millimetre));
        d.entities.push(Entity {
            layer: 0,
            color: Color::ByLayer,
            linetype: None,
            kind: Geometry::Polyline {
                points: vec![[0.0, 0.0], [10.0, 0.0]],
                bulges: vec![1.0, 0.0],
                closed: false,
            },
            handle: None,
            owner: None,
            linetype_scale: 1.0,
            lineweight: crate::draw::LineWeight::Default,
        });
        let v = View::fit(([-1.0, -1.0], [11.0, 11.0]), 600.0, 600.0, 10.0);
        let quads = v.quads(&d, 1.0);
        assert!(quads.len() > 6, "a half circle is more than one segment: {}", quads.len());
        // Every quad's corners are within a pixel of the arc, which is a circle of
        // radius 5 about the chord's midpoint.
        let centre = v.to_screen([5.0, 0.0]);
        for q in &quads {
            for c in q {
                let r = ((c[0] - centre[0]).powi(2) + (c[1] - centre[1]).powi(2)).sqrt();
                assert!((r - 5.0 * v.px_per_unit).abs() < 1.0, "radius {r} at {c:?}");
            }
        }
    }

    #[test]
    fn what_is_not_a_line_draws_no_quads() {
        let d = drawing_with(Geometry::Point { at: [1.0, 1.0] });
        let v = View::fit(([0.0, 0.0], [2.0, 2.0]), 100.0, 100.0, 0.0);
        assert!(v.quads(&d, 1.0).is_empty());
    }
}
