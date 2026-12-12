//! The compression the readers and writers share: DEFLATE, zlib, crc32, LZW.
//!
//! These were modules inside `sigha-base`. A container, a PNG, a PDF stream and
//! a squashfs image each ask for one of them, and each of those readers had to
//! depend on all of `sigha-base` to get it. Nothing here uses anything from the
//! base crate and the base crate uses nothing here, so the edge pointed one way
//! and the cost was every crate above the base.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

pub mod deflate;
pub mod lzw;
