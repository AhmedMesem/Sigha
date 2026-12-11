//! The external tool's own account of where it is reaches the cell.
//!
//! When our own path declines a file, the fallback hands it to the external tool
//! and used to report nothing while it ran: the conversion set the cell to 0.05
//! before it started and to 1.0 after the rename, so a person converting a phone
//! video watched a bar that did not move for however long the tool took, and the
//! progress an agent reads over the wire said the same nothing.
//!
//! The tool here is a script that answers the way ffmpeg does on
//! `-progress pipe:1`: a position in microseconds, four times, then `progress=end`.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use fileconv::video::{transcode, Did};

/// A file our own writer declines, so the tool path is the one that runs.
const REFUSED: &str = "fixtures/h264/refused_high.mp4";
/// What the stand-in copies to the output, so the run leaves a file behind.
const PICTURE: &str = "fixtures/colour/small/a-untagged-64x48.mp4";

/// A program called `ffmpeg` that reports a position in the shape ffmpeg reports
/// it, at the quarters of `length` seconds.
fn tool(dir: &Path, length: f64) -> PathBuf {
    let path = dir.join("ffmpeg");
    let picture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    let at = |f: f64| (length * f * 1_000_000.0).round() as u64;
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n\
             for a in \"$@\"; do last=$a; done\n\
             printf 'out_time_us=0\\n'\n\
             sleep 0.2\n\
             printf 'out_time_us={}\\n'\n\
             sleep 0.2\n\
             printf 'out_time_us={}\\n'\n\
             sleep 0.2\n\
             printf 'out_time_us={}\\n'\n\
             sleep 0.2\n\
             printf 'progress=end\\n'\n\
             cp '{}' \"$last\"\n",
            at(0.25),
            at(0.50),
            at(0.75),
            picture.display()
        ),
    )
    .expect("stand-in script");
    use std::os::unix::fs::PermissionsExt;
    let mut perm = std::fs::metadata(&path).expect("stand-in metadata").permissions();
    perm.set_mode(0o755);
    std::fs::set_permissions(&path, perm).expect("stand-in permissions");
    path
}

/// A PATH holding exactly the directories given, restored when this is dropped.
struct PathGuard {
    old: Option<std::ffi::OsString>,
}

impl PathGuard {
    fn new(dirs: &[&Path]) -> PathGuard {
        let old = std::env::var_os("PATH");
        let joined = std::env::join_paths(dirs.iter().map(|d| d.to_path_buf())).expect("PATH");
        unsafe { std::env::set_var("PATH", joined) };
        PathGuard { old }
    }
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        unsafe {
            match self.old.take() {
                Some(old) => std::env::set_var("PATH", old),
                None => std::env::remove_var("PATH"),
            }
        }
    }
}

fn a_directory(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-tool-progress-{}-{}", label, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test directory");
    dir
}

#[test]
fn the_tool_path_reports_where_it_is() {
    let work = a_directory("reports");
    let tools = work.join("tools");
    std::fs::create_dir_all(&tools).expect("tool directory");
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(REFUSED);
    let input_s = input.to_string_lossy().into_owned();
    // The length comes from the file, the same number the fallback divides by.
    let length = fileconv::video::duration(&input_s).expect("the fixture states a length");
    assert!(length > 0.0, "a denominator has to come from the file, and this one is {length}");
    tool(&tools, length);

    let out = work.join("out.mp4");
    // The callback the fallback takes has to outlive the call, so it cannot
    // borrow a local vector.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
    let sink = seen.clone();
    // The tool's PATH keeps the machine's directories, because the stand-in calls cp.
    let _path = PathGuard::new(&[&tools, Path::new("/usr/bin"), Path::new("/bin")]);
    let did = transcode(
        &input_s,
        &out.to_string_lossy(),
        None,
        None,
        Some(Duration::from_secs(30)),
        Some(Box::new(move |p: f32| {
            if let Ok(mut g) = sink.lock() {
                g.push(p);
            }
        })),
    )
    .expect("the stand-in answers, so the fallback finishes");
    let samples: Vec<f32> = seen.lock().map(|g| g.clone()).unwrap_or_default();

    assert!(
        matches!(did, Did::Tool { .. }),
        "this test is about the tool path, so the tool path has to be the one that ran"
    );
    assert!(out.exists(), "the fallback's output is missing");
    assert!(
        !samples.is_empty(),
        "the tool path reported nothing, so the bar sits where the conversion started: {samples:?}"
    );
    assert!(
        samples.windows(2).all(|w| w[1] >= w[0]),
        "the bar went backwards: {samples:?}"
    );
    let last = *samples.last().expect("a sample");
    assert!(
        last > 0.5,
        "the last position reported was {last} after the tool had said it was three quarters through; \
         samples: {samples:?}"
    );
    let _ = std::fs::remove_dir_all(&work);
}
