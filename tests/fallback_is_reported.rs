//! Which path converted the file, said in the report.
//!
//! When our own conversion path declines a file, `video::transcode` hands it to
//! the external ffmpeg tool. That hand-off used to leave the run report exactly
//! as a success leaves it - `in -> out` - so a run where the external tool did
//! the work and a run where this build did it were the same sentence, and the
//! only trace was a line on stderr that nobody running the window sees. A lane
//! reported "ran with the tool absent from PATH" while `/usr/bin/ffmpeg` was
//! converting the file, and the claim looked true for four minutes.
//!
//! The proof is the report a person reads: a conversion that must fall back
//! names the external tool and repeats the refusal our own path gave, and a
//! conversion this build does itself says nothing about the tool. The external
//! tool here is a script that writes its output and exits, so the test says
//! nothing about what ffmpeg does with the bytes; it is about what the run
//! says, which is the thing that was wrong.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use fileconv::{convert_detailed, Args};

/// A directory holding a program called `ffmpeg` that writes its last argument
/// and exits: the fallback runs, and the report is the only thing under test.
fn writing_ffmpeg(dir: &Path) -> PathBuf {
    let helper = dir.join("tool");
    std::fs::create_dir_all(&helper).expect("helper directory");
    let path = helper.join("ffmpeg");
    std::fs::write(
        &path,
        "#!/bin/sh\n\
         for last in \"$@\"; do :; done\n\
         printf 'written by the external tool' > \"$last\"\n",
    )
    .expect("helper script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = std::fs::metadata(&path).expect("helper metadata").permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(&path, perm).expect("helper permissions");
    }
    helper
}

/// Put a directory first on PATH for as long as this guard lives, so the route
/// finds the script and not whatever ffmpeg the machine has.
struct FirstOnPath {
    old: Option<std::ffi::OsString>,
}

impl FirstOnPath {
    fn new(dir: &Path) -> FirstOnPath {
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

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-fallback-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn args(input: &Path, target: &Path) -> Args {
    Args {
        input: input.display().to_string(),
        target: target.display().to_string(),
        lang: "eng".to_string(),
        ..Default::default()
    }
}

/// The refusal `transcode_ours` gives for a `.webm` target, word for word: the
/// point of the test is that the report repeats this and not a generic
/// "converted by the tool".
const NO_WEBM_WRITER: &str = ".webm: our own writer writes MP4, Matroska, a transport stream and AVI";

/// One test, because PATH is the whole process's: a second test running beside
/// this one would see the script too.
#[test]
fn a_run_says_which_path_did_the_work_and_why_ours_declined() {
    let dir = scratch("report");
    let _path = FirstOnPath::new(&writing_ffmpeg(&dir));

    // A file this tree's own reader handles, taken from the colour corpus.
    let input = Path::new("fixtures/colour/small/a-untagged-64x48.mp4");
    assert!(input.is_file(), "the fixture is missing: {}", input.display());

    // A .webm target: this build has no webm writer, so our own path declines
    // the file by name and the external tool converts it.
    let fell = dir.join("fell-back.webm");
    let outcome = match convert_detailed(&args(input, &fell)) {
        Ok(o) => o,
        Err(r) => panic!("the external tool converted this file, so the run did not fail: {}", r.text),
    };
    let said = outcome.sentence();
    assert!(
        said.contains(fileconv::TOOL_RAN),
        "a run the external tool did must say so in the report, not only on a stream: {said}"
    );
    assert!(
        said.contains(NO_WEBM_WRITER),
        "the report must repeat the refusal our own path gave, word for word, and not a generic \
         message: {said}"
    );

    // The same file into a target this build writes: our own path does the
    // work, and the report says nothing about the tool. This is the half that
    // makes "ours did it" and "the tool did it" tell apart by looking at the
    // app, which is what the silence broke.
    let ours = dir.join("ours.mp4");
    let outcome = match convert_detailed(&args(input, &ours)) {
        Ok(o) => o,
        Err(r) => panic!("this build converts an mp4 to an mp4: {}", r.text),
    };
    let said = outcome.sentence();
    assert!(
        !said.contains("external"),
        "a run this build did itself must not mention the external tool: {said}"
    );
}
