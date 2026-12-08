//! The cap on a helper that never returns.
//!
//! src/util.rs documents output_within: a helper that never returns would hold
//! the conversion for ever, so at the limit the child is killed and the error
//! says so. The video route passes a limit through to it, and a caller can lower
//! it. Nothing proved any of that: a route with a cap and a route without one
//! return the same way from a test that only asserts the call came back, and the
//! difference between them is the whole point.
//!
//! So the helper here sleeps instead of working, the limit is one second, and
//! the assertion is the message. A test that only timed the call could not tell
//! a stopped child from a fast one.

use std::time::{Duration, Instant};

/// A directory holding a program called `ffmpeg` that sleeps instead of working.
fn sleeping_helper() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-sleeping-helper-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("helper directory");
    let path = dir.join("ffmpeg");
    // exec, so the program that is killed is the one that sleeps rather than a
    // shell waiting on it.
    std::fs::write(&path, "#!/bin/sh\nexec sleep 30\n").expect("helper script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = std::fs::metadata(&path).expect("helper metadata").permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(&path, perm).expect("helper permissions");
    }
    dir
}

/// Put the directory first on PATH for as long as this guard lives, so the
/// video route finds the sleeping program and not a real one.
struct FirstOnPath {
    old: Option<std::ffi::OsString>,
}

impl FirstOnPath {
    fn new(dir: &std::path::Path) -> FirstOnPath {
        let old = std::env::var_os("PATH");
        let mut paths = vec![dir.to_path_buf()];
        paths.extend(std::env::split_paths(old.as_deref().unwrap_or_default()));
        let joined = std::env::join_paths(paths).expect("PATH");
        unsafe { std::env::set_var("PATH", joined) };
        FirstOnPath { old }
    }
}

impl Drop for FirstOnPath {
    fn drop(&mut self) {
        unsafe {
            match self.old.take() {
                Some(old) => std::env::set_var("PATH", old),
                None => std::env::remove_var("PATH"),
            }
        }
    }
}

#[test]
fn a_helper_that_never_returns_is_stopped_at_the_limit() {
    let dir = sleeping_helper();
    let _path = FirstOnPath::new(&dir);

    let input = "harness/fixtures/colour/untagged-720p.mp4";
    // A container our own writer does not write, so the conversion takes the
    // route that calls the program on PATH. That is the route a caller reaches
    // by asking for anything this build cannot write itself.
    let out = std::env::temp_dir().join("fileconv-tool-timeout-out.webm");
    let out = out.to_string_lossy().into_owned();

    let started = Instant::now();
    let got = fileconv::video::transcode(input, &out, None, None, Some(Duration::from_secs(1)), None);
    let took = started.elapsed();

    let err = got.expect_err("a helper that never returns must not report success");
    assert!(
        err.contains("did not finish within 1 seconds and was stopped"),
        "the conversion must end with the message from the cap and not another one: {err}"
    );
    assert!(
        took >= Duration::from_millis(900),
        "the call came back in {took:?}, before the second it was given"
    );
    assert!(took < Duration::from_secs(10), "the call took {took:?}");
    assert!(!std::path::Path::new(&out).exists(), "the half-written output was left behind");
}
