#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The rule for these four lints, everywhere they are denied: expect_used and panic
// may be allowed in test code, but only where the failure already says what failed;
// unwrap_used and indexing_slicing are never allowed in tests, and a site that has
// one gets a check or a message instead of an exception.

//! Text: the fonts a document names, and what a run of characters becomes.
//!
//! This crate sits on [`sigha_base`] and holds the part of the tree that knows
//! what a font file is: the outlines in `cff` and `charstring`, the metrics in
//! `std14`, the cmap and glyph names in `font`, the faces found on this machine in
//! `font_cache`, and the Unicode data that decides how a string is ordered and
//! shaped - `bidi`, `bidi_data`, `cluster`, `script`, `presentation_data`.
//!
//! It depends on nothing above base and nothing on the raster side. Where a
//! drawing needs a glyph outline, the drawing states the question through
//! [`sigha_base::draw::TextFace`] and this crate answers it for a [`font::Font`]:
//! the arrows point down from here to base, never back up.

pub mod bidi;
pub mod cff;
mod charstring;
pub mod cluster;
pub mod face;
pub mod font;
pub mod font_cache;
pub mod glyph_data;
pub mod list;
pub mod pdf_codes;
pub mod pdf_font;
pub mod presentation_data;
pub mod script;
pub mod std14;
mod std14_widths;
