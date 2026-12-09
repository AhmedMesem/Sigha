//! A Word document keeps its header and footer in parts of their own, and the
//! body never holds them. The reader reads the body, so the header and footer
//! used to leave the conversion line without a word: a document whose page said
//! "CONFIDENTIAL - DRAFT" at the top and "page 3 of 40" at the bottom came out as
//! two blocks and nothing else.
//!
//! Every fixture here is the same real Word document with its header and footer
//! parts attached or taken away, so the only thing that changes between them is
//! what the file has to lose. That is what makes the negative tests mean
//! something: a document with neither says nothing, and a header part with no
//! text in it loses nothing, so it says nothing either.

use fileconv::{Args, convert};

const BOTH: &[u8] = include_bytes!("../fixtures/docx/header-and-footer.docx");
const HEADER_ONLY: &[u8] = include_bytes!("../fixtures/docx/header-only.docx");
const FOOTER_ONLY: &[u8] = include_bytes!("../fixtures/docx/footer-only.docx");
const NEITHER: &[u8] = include_bytes!("../fixtures/docx/no-header-footer.docx");
const HEADER_WITH_NO_TEXT: &[u8] = include_bytes!("../fixtures/docx/header-with-no-text.docx");
const TWO_LINE_HEADER: &[u8] = include_bytes!("../fixtures/docx/header-two-lines.docx");

const NOTE: &str = "not part of the body text";

fn scratch(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("fileconv-docx-header-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Converts a fixture and returns the line the program printed, with the text of
/// the file it wrote beside it.
fn run(fixture: &[u8], to: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let input = dir.join("document.docx");
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join(to);
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        ..Args::default()
    };
    let line = convert(&args).expect("the conversion runs");
    let written = std::fs::read_to_string(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (line, written)
}

#[test]
fn a_header_and_a_footer_are_named_with_the_lines_they_held() {
    let (line, md) = run(BOTH, "document.md", "both");
    assert!(
        line.contains("1 line of header and 1 line of footer are not part of the body text, so they are left out"),
        "the line does not name the header and footer the body leaves behind: {line}"
    );
    // The sentence is one clause on one line, and one is all there is: the same
    // sentence twice is the defect this series fixed elsewhere.
    assert_eq!(line.matches(NOTE).count(), 1, "the sentence is not said exactly once: {line}");
    // Said, not carried, and not refused: the body still converts.
    assert!(md.contains("Body paragraph."), "the body was lost as well: {md}");
    assert!(!md.contains("HEADER TEXT"), "the header was carried into the output: {md}");
    assert!(!md.contains("FOOTER TEXT"), "the footer was carried into the output: {md}");
}

#[test]
fn a_header_alone_is_named_alone() {
    let (line, _) = run(HEADER_ONLY, "document.md", "header-only");
    assert!(
        line.contains("1 line of header is not part of the body text, so it is left out"),
        "the line does not name the header: {line}"
    );
    assert!(!line.contains("of footer"), "a document with no footer was told it had one: {line}");
}

#[test]
fn a_footer_alone_is_named_alone() {
    let (line, _) = run(FOOTER_ONLY, "document.md", "footer-only");
    assert!(
        line.contains("1 line of footer is not part of the body text, so it is left out"),
        "the line does not name the footer: {line}"
    );
    assert!(!line.contains("of header"), "a document with no header was told it had one: {line}");
}

#[test]
fn the_count_is_the_lines_the_part_holds() {
    let (line, _) = run(TWO_LINE_HEADER, "document.md", "two-line-header");
    assert!(
        line.contains("2 lines of header and 1 line of footer are not part of the body text, so they are left out"),
        "the line does not count what each part held: {line}"
    );
    assert_eq!(line.matches(NOTE).count(), 1, "the sentence is not said exactly once: {line}");
}

#[test]
fn a_document_with_neither_says_nothing() {
    let (line, _) = run(NEITHER, "document.md", "neither");
    assert!(!line.contains(NOTE), "a document with no header and no footer was told it lost one: {line}");
    assert!(!line.contains("of header") && !line.contains("of footer"), "nothing was lost, so nothing should be named: {line}");
}

#[test]
fn a_header_with_no_text_in_it_says_nothing() {
    let (line, _) = run(HEADER_WITH_NO_TEXT, "document.md", "empty-header");
    assert!(
        !line.contains(NOTE),
        "a header part with no text in it holds no line to lose, so the line must stay quiet: {line}"
    );
}

#[test]
fn the_sentence_is_the_same_for_every_target_that_reads_the_body() {
    // Each writer rebuilds the document from the body, so the header and footer
    // are gone in all of them; the sentence must not depend on which one ran.
    for (i, to) in ["document.md", "document.txt", "document.rtf", "document.epub", "document.odt"]
        .into_iter()
        .enumerate()
    {
        let (line, _) = run(BOTH, to, &format!("target-{i}"));
        assert!(
            line.contains("1 line of header and 1 line of footer are not part of the body text"),
            "the .{} output did not say what it left behind: {line}",
            to.rsplit('.').next().unwrap_or(to)
        );
    }
}
