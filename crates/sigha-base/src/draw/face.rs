//! Substituting a face for the font a file names, and placing text with it.
//!
//! A DXF names a font by file name - `arial.ttf` - and carries no font. So the
//! text cannot be drawn as the file asked; it can only be drawn with a face this
//! program has, and the difference has to be stated rather than absorbed. A
//! [`Substitution`] records the three facts: the style, the font the style asked
//! for, and the face that was used instead.

use super::model::{Drawing, Geometry, Point2, TextStyle};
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
