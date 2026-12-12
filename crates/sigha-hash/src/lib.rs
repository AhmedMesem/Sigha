//! The digests the tree asks for: MD5 and SHA-2.
//!
//! These were modules inside `sigha-base`. Eight crates and the root's own
//! readers ask for a digest, and every one of them had to depend on all of
//! `sigha-base` to get one - which is the whole of the base crate rebuilt and
//! relinked whenever a digest changed. Nothing here uses anything from the base
//! crate, and nothing in the base crate uses a digest, so the edge only ever
//! pointed one way and only ever cost.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

pub mod md5;
pub mod sha2;
