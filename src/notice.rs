//! The notices this program has to be able to hand to whoever it reaches.
//!
//! NOTICE travels as a file in every package, and that is not enough on its own: the
//! bare `sigha.exe` is published without it, and a program that cannot produce its own
//! third-party notices is not meeting the obligation they carry. So the same text is
//! compiled in, and `sigha --licenses` prints it.
//!
//! It is the file in the repository root, included at build time: one copy, so the flag
//! and the shipped file cannot drift.

/// The text of NOTICE, as the repository ships it.
pub const TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/NOTICE"));
