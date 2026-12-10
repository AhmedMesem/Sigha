#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The rule for these four lints, everywhere they are denied: expect_used and panic
// may be allowed in test code, but only where the failure already says what failed;
// unwrap_used and indexing_slicing are never allowed in tests, and a site that has
// one gets a check or a message instead of an exception.

//! Scenes: a camera, a light, materials and the triangles they look at.
//!
//! This is the three-dimensional half of the drawing side, on [`sigha_base`] and
//! nothing else. A scene is described once and drawn either by the software
//! rasterizer in `raster3d` or by the window's renderer; the description is what
//! both read, so a picture of a model does not depend on which one drew it.
//!
//! Geometry can be built from a mesh, and the model formats live here with it:
//! STL, OBJ, PLY, glTF and GLB, and the loss table that says what each conversion
//! costs. What a reader reports on - `sigha_base::Error`, `sigha_base::Level` -
//! stays in base, because a drawing refuses in the same words.

pub mod mesh;
pub mod scene;

pub use scene::*;
