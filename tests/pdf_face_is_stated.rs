//! A PDF this program writes is set in a face this program carries, never in the
//! face the source document names: a source that names a face usually does not
//! carry it, and the writer picks a face by script rather than by the name the
//! document gives. That used to happen silently, so a person who opened the
//! converted file and found different letters had nothing to read that said why.
//!
//! The proof is the run's own warning list, and the face name inside the PDF the
//! run wrote. A plain text source names no face at all, so it has nothing to say
//! and must not say it.

use std::path::Path;

use fileconv::{convert_detailed, Args};

const DOCX: &[u8] = include_bytes!("../fixtures/docx/with-comment.docx");

fn args(input: &Path, target: &Path) -> Args {
    Args {
        input: input.display().to_string(),
        target: target.display().to_string(),
        ..Args::default()
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-pdf-face-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn substituted(outcome: &fileconv::Outcome) -> Option<String> {
    outcome.warnings.iter().find_map(|w| match w {
        sigha_formats::warn::Warning::FaceSubstituted { face } => Some(face.clone()),
        _ => None,
    })
}

#[test]
fn a_written_pdf_says_which_face_its_text_came_out_in() {
    let dir = scratch("docx");
    let input = dir.join("book.docx");
    std::fs::write(&input, DOCX).expect("the fixture is written");
    let out = dir.join("book.pdf");
    let outcome = match convert_detailed(&args(&input, &out)) {
        Ok(o) => o,
        Err(r) => panic!("the document converts: {}", r.text),
    };
    let said = substituted(&outcome).expect("the run says the text is set in a face of its own");
    assert!(said.contains("Liberation"), "it names the face it used: {said}");
    // The document really is written with the face the warning names.
    let pdf = String::from_utf8_lossy(&std::fs::read(&out).expect("the pdf was written")).into_owned();
    assert!(
        pdf.contains(&said),
        "the PDF names {said} and the warning says it was written with it"
    );

    // A plain text source names no face, so there is nothing to replace.
    let txt = dir.join("notes.txt");
    std::fs::write(&txt, "a line of plain text, with nothing to say about faces\n").expect("the fixture is written");
    let out = dir.join("notes.pdf");
    let outcome = match convert_detailed(&args(&txt, &out)) {
        Ok(o) => o,
        Err(r) => panic!("plain text converts: {}", r.text),
    };
    assert!(
        substituted(&outcome).is_none(),
        "a plain text source names no face and has nothing to say about one"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
