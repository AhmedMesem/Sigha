//! The drawing vocabulary, on its own so that neither side has to point at the
//! other.
//!
//! The window builds a list of drawing commands; the rasterizers turn that list
//! into pixels; the mesh preview builds the same list to show a model. When this
//! lived in the engine, the window reached down for it and the engine reached up
//! for the window's renderers, which is a circle whatever the directory says.
//! Here it is below both of them, and the dependency runs one way.

#![forbid(unsafe_code)]

pub mod draw;

/// The scanline rasterizers: edges, coverage, spans, blending.
pub mod raster;
