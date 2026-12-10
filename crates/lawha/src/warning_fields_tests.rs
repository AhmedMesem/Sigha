// A warning carries facts, and the window has to show them.
//
// Nine kinds carry a name, a count or a reason that the window's own sentence
// used to leave out while the command line kept it: the same warning reached
// the two places and said less in one of them. The window now shows the one
// English sentence, so every fact a kind carries has to survive to the screen.
// This fails if one goes missing again, which is the whole point: the loss was
// invisible precisely because nothing checked it.

use crate::strings::{warning_words, Lang};
use fileconv::formats::warn::{ReplacedPicture, Warning};

/// The sentence the window draws, in the interface's language. Both are checked
/// because a warning is English in every language now, and a later change that
/// quietly gives one language its own sentence would have to keep the facts.
fn shown(w: &Warning) -> Vec<String> {
    [Lang::En, Lang::Ar].iter().map(|l| warning_words(*l, w)).collect()
}

fn carries(w: &Warning, facts: &[&str]) {
    for text in shown(w) {
        for fact in facts {
            assert!(
                text.contains(fact),
                "the window's sentence for {} does not carry {fact:?}: {text}",
                w.key()
            );
        }
    }
}

#[test]
fn a_missing_part_is_named() {
    carries(&Warning::PictureMissing { part: "media/image1.png".to_string() }, &["media/image1.png"]);
    carries(&Warning::NotAPicture { part: "media/notes.bin".to_string() }, &["media/notes.bin"]);
}

#[test]
fn a_part_that_mismatched_is_named() {
    carries(&Warning::SizeMismatch { name: "word/document.xml".to_string() }, &["word/document.xml"]);
    carries(
        &Warning::ChecksumMismatch { name: "word/styles.xml".to_string() },
        &["word/styles.xml"],
    );
}

#[test]
fn how_many_were_dropped_is_said() {
    carries(&Warning::CommentDropped { count: 7 }, &["7"]);
    carries(&Warning::HeaderFooterDropped { header: 3, footer: 2 }, &["3", "2"]);
    carries(
        &Warning::PictureReplaced {
            pictures: vec![ReplacedPicture {
                part: "media/image9.png".to_string(),
                media_type: "image/png".to_string(),
                page: 4,
            }],
        },
        &["media/image9.png"],
    );
}

#[test]
fn why_a_picture_or_a_line_of_text_was_not_drawn_is_said() {
    carries(
        &Warning::PictureDropped { page: 4, why: "oversize".to_string() },
        &["4", "oversize"],
    );
    carries(
        &Warning::TextDropped { page: 4, why: "U+6F22".to_string() },
        &["4", "U+6F22"],
    );
}
