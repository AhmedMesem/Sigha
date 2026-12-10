//! Drawing files: the precision formats, where the geometry is a model and not a
//! picture.
//!
//! The mesh module reads formats whose subject is a surface made of triangles.
//! This one reads formats whose subject is a drawing: entities organised into
//! named layers, placed through block definitions, measured in a unit the file
//! states. A drawing that has been turned into triangles has lost the thing that
//! made it a drawing, which is why this is its own lane and its own document type
//! rather than a route through [`crate::mesh`].
//!
//! Modules:
//!
//! - [`model`] (landed): the document - layers, blocks, entities, and the unit the
//!   file stated through the shared [`crate::unit`] type.
//! - [`aci`] (landed): the color index resolved as a rule rather than a copied
//!   table, with the background index 7 depends on passed in by the caller.
//! - [`dxf`] (landed): the tagged group-code text format, read straight off the
//!   byte buffer, with blocks kept as placements and every loss reported.
//!
//! - [`view`] (landed): the transform from the drawing's units to screen pixels, and
//!   the quads a line becomes where the command set has no stroked segment.
//!
//! The binary drafting format every CAD program also writes is not read here, and
//! it is refused by name with the version it declares rather than opened and
//! guessed at; that refusal lives with the format sniffing in the app, where a
//! person meets it.

pub mod account;
pub mod aci;
pub mod dxf;
pub mod dwg;
pub mod model;
pub mod view;

pub use model::*;

/// The text measurement a drawing needs from a face.
///
/// A drawing names a font and carries none, so placing its text needs glyph
/// outlines this crate does not have: fonts live in `sigha-text`, and neither
/// crate may depend on the other. So the drawing side states the three questions
/// it has to ask - where a text record inks, how tall it is, and where its ink is
/// on one scanline - and the text side answers them for the face it holds. The app
/// passes the face in; nothing here knows what a font file is.
pub trait TextFace {
    /// The two corners of the box a text record inks, in the drawing's own units.
    fn text_box(&self, drawing: &Drawing, kind: &Geometry) -> Option<(Point2, Point2)>;

    /// The lowest and highest y a text record inks, in the drawing's own units.
    fn text_bounds(&self, drawing: &Drawing, kind: &Geometry) -> Option<(f64, f64)>;

    /// The x runs a text record inks on the scanline at `y`.
    fn spans_at(&self, drawing: &Drawing, kind: &Geometry, y: f64) -> Vec<(f64, f64)>;
}

use std::path::Path;

/// Read a drawing by extension. `.dxf` today; a `.dwg` is refused here by name and
/// by the version its header states, and anything else is refused by name.
pub fn read_path(path: &Path) -> Result<(Drawing, Report), Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "dxf" => {
            let bytes = std::fs::read(path).map_err(Error::io)?;
            dxf::read(&bytes)
        }
        // A DWG is refused, not attempted: the version is read out of the six
        // bytes the format states it in, and nothing else is touched.
        "dwg" => {
            let head = std::fs::read(path).map_err(Error::io)?;
            Err(Error::Unsupported { feature: "DWG".into(), detail: dwg::refusal(&head) })
        }
        other => Err(Error::Unsupported { feature: format!("drawing extension .{other}"), detail: "expected .dxf".into() }),
    }
}
