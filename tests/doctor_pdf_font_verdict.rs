//! The doctor's PDF-output verdict has to answer the question the writer asks.
//!
//! The case that was wrong: the faces are on the machine and none is bundled, so
//! a PDF is written with them, and the verdict said UNAVAILABLE because it only
//! looked beside the program. This test takes the machine as it is and requires
//! the verdict to say OK and to name the file it will draw with.

use fileconv::doctor;

fn pdf_line() -> doctor::Line {
    let env = doctor::gather(false);
    doctor::verdicts(&env)
        .into_iter()
        .find(|l| l.spec.id == "pdf_output")
        .expect("the report has a PDF output line")
}

/// The paths the verdict named, taken out of the parentheses it puts them in.
fn named_paths(detail: &str) -> Vec<String> {
    detail
        .split('(')
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .map(|p| p.to_string())
        .collect()
}

#[test]
fn the_verdict_is_available_and_names_the_face_it_will_use() {
    // Nothing bundled and the system directories as they are: the case that was
    // wrong. The suite already needs a face on this machine, because the PDF
    // writer's own tests ask font_source for one and expect an answer, so a
    // machine with no font at all fails there first.
    unsafe {
        std::env::remove_var("FILECONV_ASSETS");
        std::env::remove_var("FILECONV_FONT_DIRS");
    }
    let line = pdf_line();
    assert_eq!(
        line.verdict,
        doctor::Verdict::Ok,
        "PDF output is refused on a machine that has fonts: {}. This says the verdict is still \
         asking only about the bundled copy, or that this machine has no face for one of the two \
         scripts (the PDF writer's tests assume it has one).",
        line.detail
    );
    assert!(
        line.detail.contains("from the system") || line.detail.contains("from the tree"),
        "the verdict does not say where the face came from, so a reader cannot tell a bundled \
         font from one this machine happens to have: {}",
        line.detail
    );
    let paths = named_paths(&line.detail);
    assert_eq!(paths.len(), 2, "expected a file named for Latin and for Arabic: {}", line.detail);
    for p in paths {
        assert!(
            std::path::Path::new(&p).is_file(),
            "the verdict names {p}, which is not a file that exists"
        );
    }
}
