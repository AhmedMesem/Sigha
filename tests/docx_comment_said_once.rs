//! A reader note that already reached the conversion line is not repeated after
//! it. The same words twice on one line teaches a person to skip the line, and
//! then the warnings that only appear once are skipped with it.
//!
//! The fixture is a real docx with one comment, written by python-docx.

use fileconv::{Args, convert};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-docx-comment-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const DOCX_COMMENT: &[u8] = include_bytes!("../fixtures/docx/with-comment.docx");

#[test]
fn a_comment_sentence_appears_once_on_the_line() {
    let dir = scratch("comment-once");
    let input = dir.join("book.docx");
    std::fs::write(&input, DOCX_COMMENT).expect("the fixture");
    let output = dir.join("book.md");
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        ..Args::default()
    };
    let line = convert(&args).expect("the conversion runs");
    let _ = std::fs::remove_dir_all(&dir);
    let said = "a comment in this document was not carried over";
    assert_eq!(
        line.matches(said).count(),
        1,
        "the comment sentence must be said once, counted here rather than eyeballed: {line}"
    );
}
