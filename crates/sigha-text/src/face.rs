//! Substituting a face for the font a file names, and placing text with it.
//!
//! A DXF names a font by file name - `arial.ttf` - and carries no font. So the
//! text cannot be drawn as the file asked; it can only be drawn with a face this
//! program has, and the difference has to be stated rather than absorbed. A
//! [`Substitution`] records the three facts: the style, the font the style asked
//! for, and the face that was used instead.

use sigha_base::draw::model::{Color, Drawing, Geometry, Point2, TextStyle};
use crate::font::{Font, OutlineSink};

/// What a style asked for and what was drawn with instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Substitution {
    /// The style's name, as the file writes it.
    pub style: String,
    /// The font file the style names, as the file writes it.
    pub requested: String,
    /// The face that was used instead.
    pub used: &'static str,
    /// Why that face and not another.
    pub why: &'static str,
}

/// The substitution made for every style in a drawing that names a font.
pub fn substitutions(drawing: &Drawing, used: &'static str, why: &'static str) -> Vec<Substitution> {
    drawing
        .styles
        .iter()
        .map(|s| Substitution { style: s.name.clone(), requested: s.font.clone(), used, why })
        .collect()
}

/// One face for a drawing, and the record of what it replaced.
///
/// The app decides which face it has; this module only says how a style's request
/// turns into that face, so a caller with no face at all passes `None` and the
/// text stays unplaced rather than silently vanishing.
pub struct Faces<'a> {
    pub face: &'a Font,
    pub label: &'static str,
    pub why: &'static str,
}

/// Flattens a glyph outline into polylines, in font units.
struct Flatten {
    contours: Vec<Vec<Point2>>,
    current: Vec<Point2>,
}

impl Flatten {
    fn new() -> Flatten {
        Flatten { contours: vec![], current: vec![] }
    }

    fn push(&mut self, p: Point2) {
        if self.current.last() != Some(&p) {
            self.current.push(p);
        }
    }

    fn finish(mut self) -> Vec<Vec<Point2>> {
        if self.current.len() > 1 {
            self.contours.push(self.current);
        }
        self.contours
    }
}

/// How many segments a curve is flattened into. A glyph is a shape, not a
/// measurement: eight segments per curve is below the eye at any size a plan is
/// printed at, and the count is stated rather than derived so the number in the
/// table matches what was drawn.
const CURVE_SEGMENTS: usize = 8;

impl OutlineSink for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.current.len() > 1 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
        self.current.push([x as f64, y as f64]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push([x as f64, y as f64]);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = *self.current.last().unwrap_or(&[x1 as f64, y1 as f64]);
        let p1 = [x1 as f64, y1 as f64];
        let p2 = [x as f64, y as f64];
        for i in 1..=CURVE_SEGMENTS {
            let t = i as f64 / CURVE_SEGMENTS as f64;
            let u = 1.0 - t;
            self.push([
                u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
            ]);
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = *self.current.last().unwrap_or(&[x1 as f64, y1 as f64]);
        let p1 = [x1 as f64, y1 as f64];
        let p2 = [x2 as f64, y2 as f64];
        let p3 = [x as f64, y as f64];
        for i in 1..=CURVE_SEGMENTS {
            let t = i as f64 / CURVE_SEGMENTS as f64;
            let u = 1.0 - t;
            let (u2, t2) = (u * u, t * t);
            self.push([
                u2 * u * p0[0] + 3.0 * u2 * t * p1[0] + 3.0 * u * t2 * p2[0] + t2 * t * p3[0],
                u2 * u * p0[1] + 3.0 * u2 * t * p1[1] + 3.0 * u * t2 * p2[1] + t2 * t * p3[1],
            ]);
        }
    }

    fn close(&mut self) {
        if self.current.len() > 1 {
            self.contours.push(std::mem::take(&mut self.current));
        }
    }
}

/// The polylines of one glyph, in font units.
pub fn glyph_polylines(face: &Font, gid: u16) -> Vec<Vec<Point2>> {
    let mut f = Flatten::new();
    face.outline(gid, &mut f);
    f.finish()
}

/// A run of text as polylines, on the baseline, starting at x = 0, with the cap
/// height scaled to `height`.
///
/// DXF text height is the height of a capital letter, so the scale comes from the
/// face's own capital height when it states one; a face that does not is scaled by
/// its em size, which makes the text a little smaller than asked rather than a
/// little larger.
pub fn text_polylines(face: &Font, text: &str, height: f64) -> Vec<Vec<Point2>> {
    let upem = face.units_per_em() as f64;
    let cap = face.capital_height().map(|c| c as f64).filter(|c| *c > 0.0).unwrap_or(upem * 0.7);
    let scale = if cap > 0.0 { height / cap } else { 0.0 };
    let mut out: Vec<Vec<Point2>> = vec![];
    let mut pen = 0.0f64;
    for ch in text.chars() {
        let Some(gid) = face.glyph_index_by_code(ch as u32) else { continue };
        for contour in glyph_polylines(face, gid) {
            out.push(contour.iter().map(|p| [p[0] * scale + pen, p[1] * scale]).collect());
        }
        pen += face.glyph_hor_advance(gid).unwrap_or(0) as f64 * scale;
    }
    out
}

/// Where one text record's polylines land in the drawing.
///
/// The insertion point is the start of the baseline; the style's width factor
/// widens the run, and the record's rotation turns it about that point.
pub fn place(
    face: &Font,
    text: &str,
    at: Point2,
    height: f64,
    rotation_deg: f64,
    width_factor: f64,
) -> Vec<Vec<Point2>> {
    if height <= 0.0 || text.is_empty() {
        return vec![];
    }
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    text_polylines(face, text, height)
        .into_iter()
        .map(|run| {
            run.into_iter()
                .map(|[x, y]| {
                    let (x, y) = (x * width_factor, y);
                    [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos]
                })
                .collect()
        })
        .collect()
}


/// The x spans a nonzero winding fill covers on the line `y`.
///
/// Nonzero rather than even-odd because that is what a font's contours mean: the
/// outer contour of an O runs one way and its hole runs the other, so the hole is
/// covered by winding 0 and stays open. Even-odd would also open the hole here,
/// and would close it again wherever two contours of one glyph overlap.
// i and (i + 1) % c.len() stay inside c, whose length the loop bound keeps non-zero.
#[allow(clippy::indexing_slicing)]
fn spans(contours: &[Vec<Point2>], y: f64) -> Vec<(f64, f64)> {
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for c in contours {
        if c.len() < 2 {
            continue;
        }
        for i in 0..c.len() {
            let a = c[i];
            let b = c[(i + 1) % c.len()];
            if (a[1] <= y) == (b[1] <= y) {
                continue;
            }
            let t = (y - a[1]) / (b[1] - a[1]);
            crossings.push((a[0] + t * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 }));
        }
    }
    crossings.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut winding = 0;
    let mut start = 0.0;
    for (x, dir) in crossings {
        let was = winding;
        winding += dir;
        if was == 0 && winding != 0 {
            start = x;
        } else if was != 0 && winding == 0 && x > start {
            out.push((start, x));
        }
    }
    out
}

/// The vertical span a text record's glyphs occupy, in drawing units.
pub fn text_bounds(face: &Font, drawing: &Drawing, kind: &Geometry) -> Option<(f64, f64)> {
    let contours = place_entity(face, drawing, kind);
    if contours.is_empty() {
        return None;
    }
    let lo = contours.iter().flatten().fold(f64::MAX, |m, p| m.min(p[1]));
    let hi = contours.iter().flatten().fold(f64::MIN, |m, p| m.max(p[1]));
    Some((lo, hi))
}

/// The x spans one text record covers on the horizontal line at `y`.
pub fn spans_at(face: &Font, drawing: &Drawing, kind: &Geometry, y: f64) -> Vec<(f64, f64)> {
    spans(&place_entity(face, drawing, kind), y)
}

/// One text record's glyphs, filled, as the quads a rasteriser can draw.
///
/// `step` is how far apart the scanlines are, in drawing units: the caller sets it
/// from the pixel scale so a letter is filled at the resolution it is seen at and
/// not at a resolution chosen once for every zoom.
pub fn fill_quads(face: &Font, drawing: &Drawing, kind: &Geometry, step: f64) -> Vec<[Point2; 4]> {
    let contours = place_entity(face, drawing, kind);
    if contours.is_empty() || step <= 0.0 {
        return vec![];
    }
    let lo = contours.iter().flatten().fold(f64::MAX, |m, p| m.min(p[1]));
    let hi = contours.iter().flatten().fold(f64::MIN, |m, p| m.max(p[1]));
    let mut out: Vec<[Point2; 4]> = Vec::new();
    let mut y = lo;
    while y < hi {
        let mid = y + step / 2.0;
        for (x0, x1) in spans(&contours, mid) {
            // A quarter pixel of overlap: two bands whose edges only touch leave
            // the antialiaser to blend each side of the seam separately, and the
            // seam shows as a lighter line across the letter. Opaque fill, so an
            // overlap costs nothing and a gap shows.
            out.push([[x0, y], [x1, y], [x1, y + step + step / 2.0], [x0, y + step + step / 2.0]]);
        }
        y += step;
    }
    out
}

/// Every text record's contours, with the layer and colour it draws in, for a
/// renderer that can fill a polygon instead of rasterising one.
/// The box a text record actually inks, in drawing units.
///
/// `Geometry::Text` carries its insertion point and nothing else, so a drawing
/// whose extents come from entity points is short by the width of every label
/// that runs past the right of the last stroke: the title block is the first
/// thing that goes. The box is the vertical band from `text_bounds` and the
/// widest row of `spans_at` across it.
pub fn text_box(face: &Font, drawing: &Drawing, kind: &Geometry) -> Option<(Point2, Point2)> {
    let (lo, hi) = text_bounds(face, drawing, kind)?;
    let mut x0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let rows = 12;
    for i in 0..=rows {
        let y = lo + (hi - lo) * (i as f64) / (rows as f64);
        for (a, b) in spans_at(face, drawing, kind, y) {
            if a.is_finite() && b.is_finite() {
                x0 = x0.min(a.min(b));
                x1 = x1.max(a.max(b));
            }
        }
    }
    if x0.is_finite() && x1.is_finite() && x0 <= x1 {
        Some(([x0, lo], [x1, hi]))
    } else {
        None
    }
}

pub fn text_contours(face: &Font, drawing: &Drawing) -> Vec<(u16, Color, Vec<Vec<Point2>>)> {
    drawing
        .drawn_entities()
        .into_iter()
        .filter(|(_, _, g)| matches!(g, Geometry::Text { .. } | Geometry::MText { .. }))
        .map(|(layer, color, g)| (layer, color, place_entity(face, drawing, &g)))
        .filter(|(_, _, c)| !c.is_empty())
        .collect()
}

/// The polylines for one entity's text, using the style it names when it names one.
pub fn place_entity(face: &Font, drawing: &Drawing, kind: &Geometry) -> Vec<Vec<Point2>> {
    let (at, height, rotation_deg, text, style) = match kind {
        Geometry::Text { at, height, rotation_deg, text, style }
        | Geometry::MText { at, height, rotation_deg, text, style } => (at, height, rotation_deg, text, style),
        _ => return vec![],
    };
    let width = style
        .and_then(|i| drawing.styles.get(i as usize))
        .map(|s: &TextStyle| s.width)
        .unwrap_or(1.0);
    place(face, text, *at, *height, *rotation_deg, width)
}

impl sigha_base::draw::TextFace for Font {
    fn text_box(&self, drawing: &Drawing, kind: &Geometry) -> Option<(Point2, Point2)> {
        text_box(self, drawing, kind)
    }

    fn text_bounds(&self, drawing: &Drawing, kind: &Geometry) -> Option<(f64, f64)> {
        text_bounds(self, drawing, kind)
    }

    fn spans_at(&self, drawing: &Drawing, kind: &Geometry, y: f64) -> Vec<(f64, f64)> {
        spans_at(self, drawing, kind, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face from the system, when the machine has one. The geometry is the same
    /// whatever the face is, so the tests that need glyphs skip when none is here
    /// rather than pretend.
    fn face() -> Option<&'static Font> {
        use std::sync::OnceLock;
        static FACE: OnceLock<Option<Font>> = OnceLock::new();
        FACE.get_or_init(|| {
            const CANDIDATES: &[&str] = &[
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            ];
            for path in CANDIDATES {
                if let Ok(bytes) = std::fs::read(path)
                    && let Ok(f) = Font::parse(&bytes)
                {
                    return Some(f);
                }
            }
            None
        })
        .as_ref()
    }

    #[test]
    fn a_capital_letter_is_as_tall_as_the_text_height() {
        let Some(f) = face() else { return };
        let runs = text_polylines(f, "H", 2.5);
        assert!(!runs.is_empty(), "a capital H has an outline");
        let top = runs.iter().flatten().map(|p| p[1]).fold(f64::MIN, f64::max);
        let bottom = runs.iter().flatten().map(|p| p[1]).fold(f64::MAX, f64::min);
        assert!((top - 2.5).abs() < 0.2, "top {top} against a height of 2.5");
        assert!(bottom.abs() < 0.2, "bottom {bottom} sits on the baseline");
    }

    #[test]
    fn the_insertion_point_is_the_start_of_the_baseline_and_rotation_turns_the_run() {
        let Some(f) = face() else { return };
        let runs = place(f, "HH", [10.0, 5.0], 1.0, 0.0, 1.0);
        let left = runs.iter().flatten().map(|p| p[0]).fold(f64::MAX, f64::min);
        assert!((left - 10.0).abs() < 0.2, "left {left}");
        let turned = place(f, "HH", [10.0, 5.0], 1.0, 90.0, 1.0);
        let top = turned.iter().flatten().map(|p| p[1]).fold(f64::MIN, f64::max);
        let right = turned.iter().flatten().map(|p| p[0]).fold(f64::MIN, f64::max);
        // Turned a quarter turn about the insertion point, the run goes up from it
        // and no further right than the cap height.
        assert!(top > 6.0, "the run rises from its insertion point, top {top}");
        assert!(right < 10.5, "and stops being wide, right {right}");
    }

    #[test]
    fn a_width_factor_widens_the_run_without_making_it_taller() {
        let Some(f) = face() else { return };
        let plain = place(f, "HH", [0.0, 0.0], 1.0, 0.0, 1.0);
        let wide = place(f, "HH", [0.0, 0.0], 1.0, 0.0, 2.0);
        let w = |r: &Vec<Vec<Point2>>| r.iter().flatten().map(|p| p[0]).fold(f64::MIN, f64::max);
        let h = |r: &Vec<Vec<Point2>>| r.iter().flatten().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!((w(&wide) - 2.0 * w(&plain)).abs() < 0.01, "{} vs {}", w(&wide), w(&plain));
        assert!((h(&wide) - h(&plain)).abs() < 0.01);
    }

    #[test]
    fn a_style_naming_no_face_places_nothing_rather_than_guessing() {
        let Some(f) = face() else { return };
        assert!(place(f, "", [0.0, 0.0], 1.0, 0.0, 1.0).is_empty());
        assert!(place(f, "H", [0.0, 0.0], 0.0, 0.0, 1.0).is_empty());
    }
}
