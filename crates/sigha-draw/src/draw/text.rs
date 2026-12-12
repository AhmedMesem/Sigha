//! Placing a drawing's text with a face, and measuring the ink it covers.
//!
//! A drawing names a font and carries none. The outlines come from a face
//! through [`GlyphOutlines`], in font units; everything here is geometry - the
//! scale the text height asks for, the rotation about the insertion point, the
//! scanlines a letter covers - and it is done on this side, because a drawing's
//! geometry belongs to the drawing.

use sigha_base::GlyphOutlines;

use crate::draw::model::{Color, Drawing, Geometry, Point2, TextStyle};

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

/// A run of text as polylines, on the baseline, starting at x = 0, with the cap
/// height scaled to `height`.
///
/// DXF text height is the height of a capital letter, so the scale comes from the
/// face's own capital height when it states one; a face that does not is scaled by
/// its em size, which makes the text a little smaller than asked rather than a
/// little larger.
pub fn text_polylines<F: GlyphOutlines + ?Sized>(face: &F, text: &str, height: f64) -> Vec<Vec<Point2>> {
    let upem = face.units_per_em();
    let cap = face.cap_height().filter(|c| *c > 0.0).unwrap_or(upem * 0.7);
    let scale = if cap > 0.0 { height / cap } else { 0.0 };
    let mut out: Vec<Vec<Point2>> = vec![];
    let mut pen = 0.0f64;
    for ch in text.chars() {
        let Some(gid) = face.glyph_index(ch as u32) else { continue };
        for contour in face.glyph(gid) {
            out.push(contour.iter().map(|p| [p[0] * scale + pen, p[1] * scale]).collect());
        }
        pen += face.advance(gid).unwrap_or(0) as f64 * scale;
    }
    out
}

/// Where one text record's polylines land in the drawing.
///
/// The insertion point is the start of the baseline; the style's width factor
/// widens the run, and the record's rotation turns it about that point.
pub fn place<F: GlyphOutlines + ?Sized>(
    face: &F,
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
pub fn text_bounds<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing, kind: &Geometry) -> Option<(f64, f64)> {
    let contours = place_entity(face, drawing, kind);
    if contours.is_empty() {
        return None;
    }
    let lo = contours.iter().flatten().fold(f64::MAX, |m, p| m.min(p[1]));
    let hi = contours.iter().flatten().fold(f64::MIN, |m, p| m.max(p[1]));
    Some((lo, hi))
}

/// The x spans one text record covers on the horizontal line at `y`.
pub fn spans_at<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing, kind: &Geometry, y: f64) -> Vec<(f64, f64)> {
    spans(&place_entity(face, drawing, kind), y)
}

/// One text record's glyphs, filled, as the quads a rasteriser can draw.
///
/// `step` is how far apart the scanlines are, in drawing units: the caller sets it
/// from the pixel scale so a letter is filled at the resolution it is seen at and
/// not at a resolution chosen once for every zoom.
pub fn fill_quads<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing, kind: &Geometry, step: f64) -> Vec<[Point2; 4]> {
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

/// The box a text record actually inks, in drawing units.
///
/// `Geometry::Text` carries its insertion point and nothing else, so a drawing
/// whose extents come from entity points is short by the width of every label
/// that runs past the right of the last stroke: the title block is the first
/// thing that goes. The box is the vertical band from `text_bounds` and the
/// widest row of `spans_at` across it.
pub fn text_box<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing, kind: &Geometry) -> Option<(Point2, Point2)> {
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

/// Every text record's contours, with the layer and colour it draws in, for a
/// renderer that can fill a polygon instead of rasterising one.
pub fn text_contours<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing) -> Vec<(u16, Color, Vec<Vec<Point2>>)> {
    drawing
        .drawn_entities()
        .into_iter()
        .filter(|(_, _, g)| matches!(g, Geometry::Text { .. } | Geometry::MText { .. }))
        .map(|(layer, color, g)| (layer, color, place_entity(face, drawing, &g)))
        .filter(|(_, _, c)| !c.is_empty())
        .collect()
}

/// The polylines for one entity's text, using the style it names when it names one.
pub fn place_entity<F: GlyphOutlines + ?Sized>(face: &F, drawing: &Drawing, kind: &Geometry) -> Vec<Vec<Point2>> {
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
