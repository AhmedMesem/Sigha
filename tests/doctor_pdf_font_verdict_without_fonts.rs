//! The PDF output line in the two states it can still be in, each tested at the
//! level that can reach it.
//!
//! This file used to assert UNAVAILABLE by hiding every face from the program:
//! no system directory, nothing under FILECONV_ASSETS, and a working directory
//! with no assets/fonts in it. That machine state no longer exists. The six faces
//! are compiled into the binary, so the verdict now answers OK there and names
//! them, which is the correct answer and the one a stranger's machine gets.
//!
//! So the two states are tested apart:
//!
//! * the machine state, here, with every face on disk hidden: the verdict has to
//!   say OK and to name the binary's own faces, not a file this machine happens
//!   to have. That is the state a bare copy runs in, and the state that would
//!   hide a broken embed if it were left untested;
//! * the empty state, by asking the line itself what it says when a slot
//!   resolves to nothing. That branch is still real for a build with the faces
//!   stripped out, and a verdict that cannot say UNAVAILABLE cannot report such a
//!   build.
//!
//! Do not put the environment case back for the second half: on this binary it
//! asserts a machine state that cannot be reached, so its failure would be the
//! program working.

use fileconv::doctor;
use fileconv::font_source::Slot;

#[test]
fn the_verdict_names_the_binarys_faces_when_the_machine_has_none() {
    let empty = std::env::temp_dir().join(format!("sigha-no-fonts-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("a temporary directory");
    // Every way in, closed: no system font directory to walk, and nothing beside
    // the program or under FILECONV_ASSETS to find.
    unsafe {
        std::env::set_var("FILECONV_FONT_DIRS", &empty);
        std::env::set_var("FILECONV_ASSETS", &empty);
    }
    // The last way in: the working directory, where a checkout keeps assets/fonts
    // beside the sources. Run from the empty directory instead, which is also what
    // a stranger's machine is.
    std::env::set_current_dir(&empty).expect("move to the empty directory");
    let env = doctor::gather(false);
    let line = doctor::verdicts(&env)
        .into_iter()
        .find(|l| l.spec.id == "pdf_output")
        .expect("the report has a PDF output line");
    assert_eq!(
        line.verdict,
        doctor::Verdict::Ok,
        "the verdict refuses PDF output on a machine with no font on disk, though the binary \
         carries the faces: {}",
        line.detail
    );
    // Both slots, from the binary, and named as such: a verdict that says "from the
    // tree" here is describing a file that does not exist on this machine.
    for label in ["Latin", "Arabic"] {
        assert!(
            line.detail.contains(&format!("{label} from the binary")),
            "the verdict does not say the {label} face came from the binary: {}",
            line.detail
        );
    }
    assert_eq!(
        line.detail.matches("from the binary").count(),
        2,
        "expected one face from the binary for each script: {}",
        line.detail
    );
    assert!(
        !line.detail.contains("from the system") && !line.detail.contains("from the tree"),
        "the verdict names a face off this machine, which has none: {}",
        line.detail
    );
    assert!(
        line.detail.contains("embedded:fonts/"),
        "the verdict does not name the face it will draw with: {}",
        line.detail
    );
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_verdict_is_unavailable_when_a_slot_resolves_to_no_face() {
    // An empty candidate list for both slots: the state of a build with the faces
    // stripped, which no environment variable can produce any more.
    let line = doctor::pdf_output_line(&[(Slot::Latin, None), (Slot::Arabic, None)]);
    assert_eq!(
        line.verdict,
        doctor::Verdict::Unavailable,
        "the line claims PDF output works with no face for either script: {}",
        line.detail
    );
    assert!(
        line.detail.contains("no Latin face") && line.detail.contains("no Arabic face"),
        "the verdict does not say which script it could not draw: {}",
        line.detail
    );
}
