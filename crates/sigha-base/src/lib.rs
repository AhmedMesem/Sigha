#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

pub mod audio;
pub mod base64;
pub mod bidi;
pub mod brotli;
pub mod buf;
pub mod cff;
mod charstring;
pub mod color;
pub mod deflate;
pub mod endian;
pub mod font;
pub mod font_cache;
pub mod glyph_data;
pub mod hash;
pub mod list;
pub mod lzw;
pub mod mesh;
pub use mesh::json;
pub mod model;
pub mod pixel;
pub mod presentation_data;
pub mod raster;
pub mod scale;
pub mod scene;
pub mod refusal;
pub mod script;
pub mod std14;
mod std14_widths;
pub mod draw;
pub mod unit;
