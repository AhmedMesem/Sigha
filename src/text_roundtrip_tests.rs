//! A text file read and written back as text, for every reader that lands in the txt path.
//!
//! The defect these hold down: the plain-text reader made one paragraph of every line, and the
//! txt writer puts a blank line between paragraphs, so `a\nb\n` came out as `a\n\nb\n`, and each
//! further pass added more. Every case below compares a first pass with a second one, which is
//! the property the dogfood check needs, and the txt case also holds the exact bytes.

use crate::model::Doc;
use crate::{csv_read, md_read, plain_text_to_doc, render_text};

/// Read `source` the way the CLI reads that kind.
fn read(kind: &str, source: &str) -> Doc {
    match kind {
        "txt" => plain_text_to_doc(source),
        "csv" => csv_read::read_text(source, b','),
        "md" => md_read::parse(source),
        "html" => {
            sigha_formats::html::parse_doc(source.as_bytes(), sigha_formats::html::Limits::DEFAULT)
                .expect("the html fixture parses")
        }
        other => panic!("no reader for {other}"),
    }
}

#[test]
fn two_lines_of_a_text_file_stay_one_paragraph() {
    let once = render_text::to_txt(&plain_text_to_doc("a\nb\n"));
    assert_eq!(once, "a\nb\n", "two lines came out as two paragraphs");
}

#[test]
fn a_text_file_read_and_written_comes_back_unchanged() {
    for source in ["a\nb\n", "one line\n", "a\nb\n\nc\n", "first\n\nsecond\nthird\n", ""] {
        let once = render_text::to_txt(&plain_text_to_doc(source));
        assert_eq!(once, source, "the text changed: {source:?} became {once:?}");
        let twice = render_text::to_txt(&plain_text_to_doc(&once));
        assert_eq!(twice, once, "a second pass changed the text: {source:?}");
    }
}

/// Every reader that lands in the txt path: the txt of the document is stable, so converting it
/// again changes nothing. Before the fix the second pass grew the text for all four.
#[test]
fn every_text_reader_reaches_txt_stable_on_a_second_pass() {
    let cases = [
        ("txt", "alpha\nbeta\n\ngamma\n"),
        ("csv", "name,qty\napple,3\npear,12\n"),
        ("md", "# Title\n\nFirst paragraph.\n\n- one\n- two\n"),
        ("html", "<p>one</p><p>two</p>"),
    ];
    for (kind, source) in cases {
        let once = render_text::to_txt(&read(kind, source));
        let twice = render_text::to_txt(&plain_text_to_doc(&once));
        assert_eq!(
            once.len(),
            twice.len(),
            "{kind}: {} bytes became {} bytes on a second pass ({once:?} then {twice:?})",
            once.len(),
            twice.len()
        );
        assert_eq!(twice, once, "{kind}: a second txt pass changed the text");
        assert!(!once.contains("\n\n\n"), "{kind}: a run of blank lines appeared in {once:?}");
    }
}
