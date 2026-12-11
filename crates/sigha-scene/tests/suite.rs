//! This crate's integration tests as one binary.
//!
//! Each file under `tests/` used to be its own test binary, and every binary
//! linked the whole crate: 114 of them across the workspace, and on 11 December
//! that linking was 35-47 s of every suite shard's step. The files that can share
//! a process are modules of this binary now.
//!
//! Nothing moved and nothing was deleted: `#[path]` points at the same file, and
//! every test still runs exactly once. What changes is the id: `suite::<file>::<test>`
//! instead of `<file>::<test>`. A file that says its observable needs its own
//! process is not here - it keeps its own binary and its own process.
//!
//! `autotests = false` in `Cargo.toml` is what stops cargo building each file as
//! its own binary; the `[[test]]` entries there declare this one and the few that
//! have to stay apart.

#[path = "gltf_expansion.rs"]
mod gltf_expansion;

#[path = "ply_corpus_pin.rs"]
mod ply_corpus_pin;

#[path = "ply_empty_element.rs"]
mod ply_empty_element;
