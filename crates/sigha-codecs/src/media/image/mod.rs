//! Still-image codecs.
//!
//! One module per format, and each one keeps the same split: the file as it is
//! written, and the picture. The first of them is the JPEG coefficient layer,
//! which is what a byte-exact rebuild of a JPEG needs and what the JPEG XL
//! recompression path consumes.

pub mod jpeg;
pub mod jxl;
