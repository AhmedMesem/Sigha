//! The cap on a helper that never returns.
//!
//! `src/util.rs` documents `output_within`: a helper that never returns would
//! hold the work for ever, so at the limit the child is killed and the error
//! says so. Nothing proved that: a call with a cap and a call without one return
//! the same way from a test that only asserts the call came back, and the
//! difference between them is the whole point.
//!
//! This used to be proved through the video route and a fake media tool on PATH.
//! That route is on its way out of the tree, so the proof moved to the two
//! things that stay: the mechanism itself, and the OCR route, which is the other
//! caller and the one that will still be passing a limit down when the media
//! route is gone. A test that only timed the call could not tell a stopped child
//! from a fast one, so both of these assert the message and the clock.

#![cfg(unix)]

use std::time::{Duration, Instant};

/// A directory holding a program called `tesseract` that answers the two probes
/// and sleeps instead of reading.
fn sleeping_tesseract() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-sleeping-ocr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("helper directory");
    let path = dir.join("tesseract");
    // The version and language probes have their own long limit, so they are
    // answered here; only the read itself hangs. exec, so the program that is
    // killed is the one that sleeps rather than a shell waiting on it.
    std::fs::write(
        &path,
        "#!/bin/sh\n\
         case \"$1\" in\n\
         --version) echo 'tesseract 5.3.4'; exit 0;;\n\
         --list-langs) printf 'List of available languages (2):\\neng\\nara\\n'; exit 0;;\n\
         esac\n\
         exec sleep 30\n",
    )
    .expect("helper script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = std::fs::metadata(&path).expect("helper metadata").permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(&path, perm).expect("helper permissions");
    }
    dir
}

/// Put the directory first on PATH for as long as this guard lives, so the route
/// finds the sleeping program and not a real one.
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

/// The mechanism on its own: a program that never returns, a limit of one
/// second, and the sentence that says which of the two ended the call.
#[test]
fn a_helper_that_never_returns_is_stopped_at_the_limit() {
    let mut cmd = std::process::Command::new("sh");
    cmd.args(["-c", "exec sleep 30"]);

    let started = Instant::now();
    let got = fileconv::util::output_within(&mut cmd, Duration::from_secs(1));
    let took = started.elapsed();

    let err = got.err().expect("a helper that never returns must not report success");
    let said = err.to_string();
    assert!(
        said.contains("did not finish within 1 seconds and was stopped"),
        "the call must end with the message from the cap and not another one: {said}"
    );
    assert!(
        took >= Duration::from_millis(900),
        "the call came back in {took:?}, before the second it was given"
    );
    assert!(took < Duration::from_secs(10), "the call took {took:?}");
}

/// A route that stays: OCR passes its own limit down to the same call, so a
/// reader that hangs ends the conversion at the limit the caller set instead of
/// holding the program for the fifteen minutes it allows by default.
#[test]
fn the_ocr_route_stops_a_reader_that_never_returns() {
    let dir = sleeping_tesseract();
    let _path = FirstOnPath::new(&dir);

    let mut o = fileconv::ocr::OcrOpts::default();
    o.lang = "eng".to_string();
    o.tool_timeout = Some(Duration::from_secs(1));

    let started = Instant::now();
    let got = fileconv::ocr::ocr_image_file("assets/icons/hicolor/16x16/apps/sigha.png", &o);
    let took = started.elapsed();

    let err = got.err().expect("a reader that never returns must not report success");
    assert!(
        err.contains("did not finish within 1 seconds and was stopped"),
        "the conversion must end with the message from the cap and not another one: {err}"
    );
    assert!(
        took >= Duration::from_millis(900),
        "the call came back in {took:?}, before the second it was given"
    );
    assert!(took < Duration::from_secs(10), "the call took {took:?}");
}
