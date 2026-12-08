//! The JPEG XL side of the recompression path, written from ISO/IEC 18181.
//!
//! Part two is the file: a container that wraps a codestream, and the
//! reconstruction data that lets the original JPEG be rebuilt byte for byte.
//! Part one is the codestream itself, which is not here yet.

pub mod container;
