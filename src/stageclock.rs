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

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ON: OnceLock<bool> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
static LAST: OnceLock<Mutex<Instant>> = OnceLock::new();

/// Whether the clock is on. Read once: the environment does not change under
/// a running conversion, and a conversion marks a handful of times.
pub fn on() -> bool {
    *ON.get_or_init(|| std::env::var_os("SIGHA_STAGE_LOG").is_some_and(|v| !v.is_empty()))
}

/// Report a span somebody else measured, in microseconds.
///
/// `mark` closes the segment since the previous mark; a phase that is measured
/// by its own counter (the rasterizer keeps six) is reported with `note`, so
/// both kinds of stage arrive in the same stream and the sweep pins them the
/// same way.
pub fn note(name: &'static str, us: u64) {
    if !on() {
        return;
    }
    eprintln!("stage\t{name}\t{us}\t{us}");
}

/// Close the current segment and name it.
pub fn mark(name: &'static str) {
    if !on() {
        return;
    }
    let now = Instant::now();
    let start = *START.get_or_init(|| now);
    let last = LAST.get_or_init(|| Mutex::new(start));
    let Ok(mut previous) = last.lock() else { return };
    let since = now.duration_since(*previous);
    *previous = now;
    eprintln!(
        "stage\t{name}\t{}\t{}",
        since.as_micros(),
        now.duration_since(start).as_micros()
    );
}
