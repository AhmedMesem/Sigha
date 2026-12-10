//! What a face answers about its own glyphs.
//!
//! A DXF names a font by file name - `arial.ttf` - and carries no font, so the
//! text cannot be drawn as the file asked; it can only be drawn with a face this
//! program has. The drawing side asks the questions - see
//! [`sigha_base::GlyphOutlines`] - and does all of the geometry. This module is
//! the answers, in the units the face states.

use sigha_base::GlyphOutlines;

use crate::font::{Font, OutlineSink};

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
    contours: Vec<Vec<[f64; 2]>>,
    current: Vec<[f64; 2]>,
}

impl Flatten {
    fn new() -> Flatten {
        Flatten { contours: vec![], current: vec![] }
    }

    fn push(&mut self, p: [f64; 2]) {
        if self.current.last() != Some(&p) {
            self.current.push(p);
        }
    }

    fn finish(mut self) -> Vec<Vec<[f64; 2]>> {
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
pub fn glyph_polylines(face: &Font, gid: u16) -> Vec<Vec<[f64; 2]>> {
    let mut f = Flatten::new();
    face.outline(gid, &mut f);
    f.finish()
}

impl GlyphOutlines for Font {
    fn units_per_em(&self) -> f64 {
        Font::units_per_em(self) as f64
    }

    fn cap_height(&self) -> Option<f64> {
        Font::capital_height(self).map(|c| c as f64)
    }

    fn glyph_index(&self, code: u32) -> Option<u16> {
        self.glyph_index_by_code(code)
    }

    fn advance(&self, gid: u16) -> Option<u16> {
        self.glyph_hor_advance(gid)
    }

    fn glyph(&self, gid: u16) -> Vec<Vec<[f64; 2]>> {
        glyph_polylines(self, gid)
    }
}
