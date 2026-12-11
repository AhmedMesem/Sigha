//! Paths for tests that write a file.
//!
//! A test that writes a fixture to `std::env::temp_dir()` and names it after the
//! process id alone is racing every other test in the same binary: the harness
//! runs them on threads of one process, so they share a pid, and whichever
//! writes second decides what the first one reads. It has cost three reds -
//! `flv_source_tests::opened`, `odt_write::written`, `epub_write::written` - and
//! on Linux the last pair won the race every time while Windows lost it.
//!
//! This is the shape that cannot race, so nobody has to think about it:
//!
//! ```
//! let path = sigha_base::test_paths::scratch_path("flv-source");
//! ```
//!
//! The path carries the test's own name, the process id, and a counter for the
//! case where one test asks twice. `cargo xtask laws --check` holds the other
//! shape down: a pid-only temp path that two tests can reach is a `temp-names`
//! site.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A path no other test in this process can be using.
pub fn scratch_path(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("sigha-test-{name}-{}-{seq}", std::process::id()))
}
