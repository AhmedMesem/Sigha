//! A line that starts with `#` and is not a heading is text.
//!
//! It used to be neither. The paragraph loop stopped at any line starting with
//! `#`, and `heading` declined the ones with no space after the hashes and the
//! ones with more than six of them, so no branch consumed the line and the reader
//! looped on it forever. `sigha #a.md out.txt` printed nothing and never exited,
//! for every output format, and `#a` is ordinary text in a markdown file.

use std::sync::mpsc;
use std::time::Duration;

use sigha_base::model::{text_of, Block};

fn parse_with_a_deadline(src: &'static str) -> sigha_base::model::Doc {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(fileconv::md_read::parse(src));
    });
    rx.recv_timeout(Duration::from_secs(5)).expect(
        "the reader returned. It does not when a line starts with # and is not a heading: \
         nothing consumed the line and the loop never advanced",
    )
}

#[test]
fn a_hash_with_no_space_after_it_is_text() {
    let doc = parse_with_a_deadline("#a heading that is not one\n");
    match doc.blocks.first() {
        Some(Block::Para(inlines)) => assert_eq!(text_of(inlines), "#a heading that is not one"),
        other => panic!("expected the line to come out as a paragraph, got {other:?}"),
    }
}

#[test]
fn more_than_six_hashes_are_text() {
    let doc = parse_with_a_deadline("####### seven\n");
    match doc.blocks.first() {
        Some(Block::Para(inlines)) => assert_eq!(text_of(inlines), "####### seven"),
        other => panic!("expected the line to come out as a paragraph, got {other:?}"),
    }
}

#[test]
fn a_real_heading_is_still_a_heading() {
    let doc = parse_with_a_deadline("# Title\n\nbody\n");
    match doc.blocks.first() {
        Some(Block::Heading(level, inlines)) => {
            assert_eq!(*level, 1);
            assert_eq!(text_of(inlines), "Title");
        }
        other => panic!("a heading with a space after the hash stopped being a heading: {other:?}"),
    }
}
