//! Stage clock: with `SIGHA_STAGE_LOG` set, each mark prints one line on
//! stderr saying which stage just finished and how long it took.
//!
//! `stage<TAB>name<TAB>since_previous_us<TAB>since_start_us`
//!
//! A mark closes the segment that began at the previous mark, so the marks are
//! placed where a phase ends and named after the phase they close. It is off
//! unless the variable is set and non-empty, and the check is one atomic load
//! on the path that runs per conversion, not per byte.
//!
//! Why stderr and not stdout: stdout carries the one sentence the command
//! reports, which `cargo xtask perf` pins. Timing that shared a stream with
//! that sentence would change the thing being measured.

//! The implementation lives in `sigha-base`, so a stage marked inside a codec
//! crate and a stage marked here are the same clock: one start, one previous
//! mark, one stream of lines. A copy in this crate would print a second start
//! and measure its own segments against it.
pub use sigha_base::stageclock::{mark, note, on};
