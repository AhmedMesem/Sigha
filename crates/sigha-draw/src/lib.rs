//! Drawings: the precision formats, where the geometry is a model and not a
//! picture.
//!
//! The document type is a drawing - layers, blocks, entities, and the unit the
//! file states - and the modules below read it, resolve its colours, place its
//! text and turn it into the quads a page is made of. Fonts are not here: a face
//! answers the questions this crate asks through [`sigha_base::GlyphOutlines`],
//! and the geometry stays on this side.

pub mod draw;
