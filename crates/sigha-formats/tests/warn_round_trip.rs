//! Every warning this crate can raise has to come back as itself after the trip through
//! `text()` and `parse()`.
//!
//! That trip is not a test convenience: `Parsed.warnings` is `Vec<String>`, and the window's
//! warning rows are built by parsing those strings back into variants (src/lib.rs). So a
//! sentence the parser does not recognise is dropped in silence on one surface while the
//! report line still shows it on the other, and a sentence that parses as a different variant
//! tells the reader the wrong thing happened.
//!
//! Two guards, because the first is the one that keeps this honest as the enum grows:
//! `every_variant_is_listed` matches every variant with no wildcard, so adding one to the enum
//! fails to compile here until it is handled, and the count check catches a variant that is
//! handled in the match but left out of the list.

use sigha_formats::warn::{ContainerIssue, ReplacedPicture, Warning};

/// One representative value per variant.
fn all() -> Vec<Warning> {
    vec![
        Warning::NoteMissing,
        Warning::PictureLinked,
        Warning::DrawingEmpty,
        Warning::AltChunk { part: "word/afchunk.html".to_string() },
        Warning::NestedTable { rows: 2, first: "row 1, column 1 of table 1".to_string() },
        Warning::CellParagraphs { cells: 315, tables: 14, first: "row 1, column 2 of table 1".to_string() },
        Warning::PictureMissing { part: "word/media/image1.png".to_string() },
        Warning::NotAPicture { part: "word/media/image2.png".to_string() },
        Warning::SizeMismatch { name: "a.png".to_string() },
        Warning::ChecksumMismatch { name: "b.png".to_string() },
        Warning::ImageIncomplete,
        Warning::ContainerNote { issue: ContainerIssue::TrailingBytes, count: 40 },
        Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 3 },
        Warning::TextGuessed { guessed: 3, total: 40 },
        Warning::TextDeclaredEmpty { missing: 2, total: 40 },
        Warning::StreamsOverLimit { count: 2 },
        Warning::StreamsDamaged { count: 5 },
        Warning::FormNestingRefused { count: 1 },
        Warning::FormNestingRefused { count: 9 },
        Warning::FaceSubstituted { face: "LiberationSans".to_string() },
        Warning::CommentDropped { count: 4 },
        Warning::HeaderFooterDropped { header: 2, footer: 1 },
        Warning::PictureReplaced {
            pictures: vec![ReplacedPicture {
                part: "p.png".to_string(),
                media_type: "image/png".to_string(),
                page: 2,
            }],
        },
        Warning::PictureDropped { page: 7, why: "too large".to_string() },
        Warning::TextDropped { page: 3, why: "no face".to_string() },
    ]
}

/// One arm per variant, no wildcard: a new variant fails to compile until it is listed.
#[allow(dead_code)]
fn every_variant_is_listed(w: &Warning) {
    match w {
        Warning::NoteMissing => {}
        Warning::PictureLinked => {}
        Warning::DrawingEmpty => {}
        Warning::AltChunk { .. } => {}
        Warning::NestedTable { .. } => {}
        Warning::CellParagraphs { .. } => {}
        Warning::PictureMissing { .. } => {}
        Warning::NotAPicture { .. } => {}
        Warning::SizeMismatch { .. } => {}
        Warning::ChecksumMismatch { .. } => {}
        Warning::ImageIncomplete => {}
        Warning::ContainerNote { .. } => {}
        Warning::TextGuessed { .. } => {}
        Warning::TextDeclaredEmpty { .. } => {}
        Warning::StreamsOverLimit { .. } => {}
        Warning::StreamsDamaged { .. } => {}
        Warning::FormNestingRefused { .. } => {}
        Warning::FaceSubstituted { .. } => {}
        Warning::CommentDropped { .. } => {}
        Warning::HeaderFooterDropped { .. } => {}
        Warning::PictureReplaced { .. } => {}
        Warning::PictureDropped { .. } => {}
        Warning::TextDropped { .. } => {}
    }
}

#[test]
fn every_variant_survives_the_round_trip() {
    let list = all();
    assert_eq!(list.len(), 25, "a variant was added without a representative value");
    let mut bad: Vec<String> = Vec::new();
    for w in &list {
        every_variant_is_listed(w);
        let sentence = w.text();
        match Warning::parse(&sentence) {
            Some(back) if back == *w => {}
            Some(back) => bad.push(format!("{w:?} reads back as {back:?}, sentence {sentence:?}")),
            None => bad.push(format!("{w:?} is dropped, sentence {sentence:?}")),
        }
    }
    assert!(bad.is_empty(), "{} of {} do not come back:\n{}", bad.len(), list.len(), bad.join("\n"));
}

#[test]
fn a_text_loss_is_not_read_back_as_a_picture_loss() {
    // These two sentences were identical in shape, so a text loss reached the window named as
    // a picture loss. Different leading words, so the shapes cannot collide again.
    let text = Warning::TextDropped { page: 3, why: "no face".to_string() };
    let picture = Warning::PictureDropped { page: 3, why: "no face".to_string() };
    assert_ne!(text.text(), picture.text(), "the two losses share one sentence again");
    assert_eq!(Warning::parse(&text.text()), Some(text));
    assert_eq!(Warning::parse(&picture.text()), Some(picture));
}
