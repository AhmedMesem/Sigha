//! The other side of the same verdict, so the test beside this one proves more
//! than "the line can say OK": with no face anywhere it can see, the verdict has
//! to say UNAVAILABLE and to name both scripts it could not draw.

use fileconv::doctor;

#[test]
fn the_verdict_is_unavailable_when_no_face_can_be_found() {
    let empty = std::env::temp_dir().join(format!("sigha-no-fonts-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("a temporary directory");
    // Both ways in, closed: no system font directory to walk, and nothing beside
    // the program or under FILECONV_ASSETS to find. This is the only machine
    // state in which the writer has no face either, and the verdict has to
    // report that state rather than a state of its own.
    unsafe {
        std::env::set_var("FILECONV_FONT_DIRS", &empty);
        std::env::set_var("FILECONV_ASSETS", &empty);
    }
    // The third way in: the working directory, where a checkout keeps
    // assets/fonts beside the sources. The resolver looks there last, so a test
    // that runs from the repository root finds the faces this tree ships and
    // would be asserting a machine state that no longer exists. Run from the
    // empty directory instead, which is also what a stranger's machine is.
    std::env::set_current_dir(&empty).expect("move to the empty directory");
    let env = doctor::gather(false);
    let line = doctor::verdicts(&env)
        .into_iter()
        .find(|l| l.spec.id == "pdf_output")
        .expect("the report has a PDF output line");
    assert_eq!(
        line.verdict,
        doctor::Verdict::Unavailable,
        "the verdict claims PDF output works on a machine with no font at all: {}",
        line.detail
    );
    assert!(
        line.detail.contains("no Latin face") && line.detail.contains("no Arabic face"),
        "the verdict does not say which script it could not draw: {}",
        line.detail
    );
    let _ = std::fs::remove_dir_all(&empty);
}
