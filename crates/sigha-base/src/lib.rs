#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The rule for these four lints, everywhere they are denied: expect_used and panic
// may be allowed in test code, but only where the failure already says what failed;
// unwrap_used and indexing_slicing are never allowed in tests, and a site that has
// one gets a check or a message instead of an exception.

pub mod audio;
pub mod base64;
pub mod bits;
pub mod buf;
pub mod color;
pub mod deflate;
pub mod endian;
pub mod escape;
pub mod stageclock;
pub mod hash;
pub mod lzw;
pub mod model;
pub mod pixel;
pub mod pixels;
pub mod scale;
pub mod refusal;
pub mod unit;
pub mod text_face;
pub mod json;
pub use refusal::{Error, Level};
pub use text_face::GlyphOutlines;

#[doc(hidden)]
pub mod test_paths;
