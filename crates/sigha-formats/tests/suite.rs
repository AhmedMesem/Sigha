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

#[path = "docx_altchunk_note.rs"]
mod docx_altchunk_note;

#[path = "docx_cell_paragraphs.rs"]
mod docx_cell_paragraphs;

#[path = "docx_chart_note.rs"]
mod docx_chart_note;

#[path = "docx_part_limit.rs"]
mod docx_part_limit;

#[path = "docx_wiring.rs"]
mod docx_wiring;

#[path = "pe_corpus_pin.rs"]
mod pe_corpus_pin;

#[path = "warn_round_trip.rs"]
mod warn_round_trip;

#[path = "zip_corpus_pin.rs"]
mod zip_corpus_pin;

#[path = "zip_names_limit.rs"]
mod zip_names_limit;

#[path = "zip_offset_overflow.rs"]
mod zip_offset_overflow;
