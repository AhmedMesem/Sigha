//! The fallback's own output opens again, with the tool gone.
//!
//! When our own path declines a file, the fallback hands it to the external tool
//! and used to say nothing about the picture stream, so the tool wrote what it
//! writes by default: High profile, B slices, CABAC, the 8x8 transform. This
//! build refuses High, so the file the fallback had just written could not be
//! opened by the program that wrote it, only by the tool that made it.
//!
//! The tool here is a script that behaves the way the encoder it stands in for
//! does: handed the baseline flags it writes the baseline picture, handed nothing
//! it writes the High one. So this test is about the arguments the fallback
//! chooses and whether the picture they ask for can be read back. It is not a
//! measurement of libx264 honouring those arguments - that is the real tool, and
//! it was taken separately.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use fileconv::video::{transcode, Did};

const HIGH: &str = "fixtures/h264/refused_high.mp4";
const BASELINE: &str = "fixtures/colour/small/a-untagged-64x48.mp4";

/// A program called `ffmpeg` that answers the way the encoder does: the baseline
/// picture when the arguments ask for baseline, the High picture otherwise.
fn encoder_stand_in(dir: &Path) -> PathBuf {
    let argv = dir.join("argv");
    let high = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(HIGH);
    let baseline = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(BASELINE);
    let path = dir.join("ffmpeg");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$@\" > '{}'\n\
             for a in \"$@\"; do last=$a; done\n\
             case \" $* \" in\n\
             *' -profile:v baseline '*) cp '{}' \"$last\" ;;\n\
             *) cp '{}' \"$last\" ;;\n\
             esac\n",
            argv.display(),
            baseline.display(),
            high.display()
        ),
    )
    .expect("stand-in script");
    use std::os::unix::fs::PermissionsExt;
    let mut perm = std::fs::metadata(&path).expect("stand-in metadata").permissions();
    perm.set_mode(0o755);
    std::fs::set_permissions(&path, perm).expect("stand-in permissions");
    argv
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
    let dir = std::env::temp_dir().join(format!("sigha-fallback-{}-{}", label, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test directory");
    dir
}

#[test]
fn the_fallback_output_reopens_with_the_tool_gone() {
    let work = a_directory("reopens");
    let tools = work.join("tools");
    std::fs::create_dir_all(&tools).expect("tool directory");
    let argv = encoder_stand_in(&tools);
    let empty = work.join("empty");
    std::fs::create_dir_all(&empty).expect("empty directory");

    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(HIGH);
    let fell = work.join("fell.mp4");
    let fell_s = fell.to_string_lossy().into_owned();

    // The tool's own PATH keeps the machine's directories, because the stand-in
    // calls cp.
    let _tool_path = PathGuard::new(&[
        &tools,
        std::path::Path::new("/usr/bin"),
        std::path::Path::new("/bin"),
    ]);
    let did = transcode(
        input.to_str().expect("input path"),
        &fell_s,
        None,
        None,
        Some(Duration::from_secs(30)),
        None,
    )
    .expect("the stand-in answers, so the fallback finishes");
    assert!(
        matches!(did, Did::Tool { .. }),
        "this test is about the fallback, so the fallback has to be the path that ran"
    );
    assert!(fell.exists(), "the fallback's output is missing");

    // The tool is gone: a directory with nothing in it and nothing else on PATH.
    let _empty_path = PathGuard::new(&[&empty]);
    let reopened = work.join("reopened.mp4");
    let got = transcode(
        &fell_s,
        &reopened.to_string_lossy(),
        None,
        None,
        Some(Duration::from_secs(30)),
        None,
    );
    match got {
        Ok(Did::Ours(_)) => {}
        Ok(Did::Tool { why }) => panic!(
            "the fallback's own output was converted by the tool, so this build still cannot read \
             what it writes: {why}"
        ),
        Err(e) => panic!(
            "the fallback's own output could not be opened with the tool gone, which is the defect \
             this test is for: {e}"
        ),
    }
    let said = std::fs::read_to_string(&argv).expect("the stand-in recorded its arguments");
    assert!(
        said.contains("-profile:v") && said.contains("baseline"),
        "the fallback has to ask for the picture this build can read back, and it asked for: {said}"
    );
    assert!(reopened.exists(), "the reopened file is missing");
}
