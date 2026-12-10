//! What the drawing side needs from a font face, stated in primitives only.
//!
//! A drawing names a font and carries none. Placing its text needs glyph
//! outlines, and outlines live in `sigha-text`; `sigha-draw` may not depend on
//! that crate and `sigha-text` may not depend on `sigha-draw`. So the two meet
//! here, on numbers and points: the drawing side asks a face for its glyphs and
//! their metrics, and does the geometry itself - the scale the text height asks
//! for, the rotation about the insertion point, the scanlines a letter covers.

/// The outline and the metrics of one face, in the units the face states.
pub trait GlyphOutlines {
    /// The face's em size, in font units.
    fn units_per_em(&self) -> f64;

    /// The height of a capital letter, in font units, when the face states one.
    fn cap_height(&self) -> Option<f64>;

    /// The glyph a character code draws, when the face has one.
    fn glyph_index(&self, code: u32) -> Option<u16>;

    /// How far the pen moves after drawing a glyph, in font units.
    fn advance(&self, gid: u16) -> Option<u16>;

    /// The glyph's contours, in font units, curves already flattened.
    fn glyph(&self, gid: u16) -> Vec<Vec<[f64; 2]>>;
}
