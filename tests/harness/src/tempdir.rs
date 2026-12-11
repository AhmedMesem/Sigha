//! A scratch path that belongs to one call.
//!
//! A test that builds its path from the process id alone shares it with every
//! other test in that process: one writes while the other reads, and the run
//! passes or fails by the order the tests happen to run in. The counter makes
//! the path unique per call, which is the property a test needs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A path under the system temporary directory, unique to this call.
pub fn unique(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()))
}
