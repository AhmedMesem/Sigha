#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    
    NoteMissing,
    
    PictureLinked,
    
    DrawingEmpty,

    /// An imported part was not read: the text it holds lives in that part and
    /// nowhere in the output. Carries the part, so the reader can name the file
    /// the text is still in.
    AltChunk { part: String },

    /// A table written inside a cell has no representation in a flat table, so
    /// its rows became text in that cell. Carries how many rows and where the
    /// first cell holding one is, never a sentence.
    NestedTable { rows: u32, first: String },

    /// Cells whose paragraphs the target cannot keep apart, joined into one line
    /// with a visible separator between them. Carries how many cells and where
    /// the first one is.
    CellParagraphs { cells: u32, tables: u32, first: String },
    
    PictureMissing { part: String },
    
    NotAPicture { part: String },
    
    SizeMismatch { name: String },
    
    ChecksumMismatch { name: String },
    
    ImageIncomplete,

    /// A media container said something that changes what the result means.
    /// It carries the kind and how much, never a sentence, so each language
    /// builds its own.
    ContainerNote { issue: ContainerIssue, count: usize },

    /// Part of the text had to be guessed, because the font gives no glyph for
    /// the character found. Carries how many of how many, never a sentence.
    TextGuessed { guessed: usize, total: usize },

    /// The document itself says some of its glyphs carry no character, so the
    /// text is shorter than the page. Nothing was guessed here: the character
    /// was never there to read, and the remedy is on the producer's side.
    TextDeclaredEmpty { missing: usize, total: usize },

    /// Content streams that asked for more bytes than this reader will decode.
    /// The text on those pages may well be there if the limit were raised.
    StreamsOverLimit { count: usize },

    /// Content streams that are damaged and could not be decoded. Nothing
    /// recovers them.
    StreamsDamaged { count: usize },

    /// Nested Form XObjects deeper than this reader follows. The text below
    /// that depth was never read, and the reason is the reader's own cap: the
    /// sentence must say the reader stopped, never that the page has no text.
    /// Carries how many forms went unread below the cap.
    FormNestingRefused { count: usize },

    /// The document's text was set in a face this program carries, not in the
    /// face the document names: a source that names a face usually does not
    /// carry it, and this program resolves a face by script rather than by the
    /// name the document gives. Carries the faces it did use, never a sentence.
    FaceSubstituted { face: String },
    
    CommentDropped { count: u32 },

    /// Lines of header and footer text the body does not include, so the output
    /// has none of them. Carries how many lines each part holds, never a
    /// sentence, so the reader says which of the two was left out and how much.
    HeaderFooterDropped { header: u32, footer: u32 },
    
    
    PictureReplaced { pictures: Vec<ReplacedPicture> },
    
    PictureDropped { page: u32, why: String },

    /// Text on a page that could not be drawn: the shaper refused the script, or
    /// no face on this machine covers the character. Carries the reason the
    /// renderer recorded, never a sentence of its own.
    TextDropped { page: u32, why: String },
}

impl Warning {
    /// The stable name of this kind, for anything that has to hold a warning
    /// without holding its sentence: a data table, a log line, a test that says
    /// which warning it is about. One key per kind, and the match is
    /// exhaustive, so a kind added without a key does not compile.
    ///
    /// A key never changes when the sentence does, and the sentence is the only
    /// thing the person sees.
    pub fn key(&self) -> &'static str {
        match self {
            Warning::NoteMissing => "note_missing",
            Warning::PictureLinked => "picture_linked",
            Warning::DrawingEmpty => "drawing_empty",
            Warning::AltChunk { .. } => "alt_chunk",
            Warning::NestedTable { .. } => "nested_table",
            Warning::CellParagraphs { .. } => "cell_paragraphs",
            Warning::PictureMissing { .. } => "picture_missing",
            Warning::NotAPicture { .. } => "not_a_picture",
            Warning::SizeMismatch { .. } => "size_mismatch",
            Warning::ChecksumMismatch { .. } => "checksum_mismatch",
            Warning::ImageIncomplete => "image_incomplete",
            // Three keys, because the three say different things: bytes short
            // of a packet, one entry skipped, and several entries skipped.
            Warning::ContainerNote { issue: ContainerIssue::TrailingBytes, .. } => {
                "container_trailing_bytes"
            }
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 1 } => {
                "container_skipped_one"
            }
            Warning::ContainerNote { issue: ContainerIssue::Skipped, .. } => {
                "container_skipped_many"
            }
            Warning::TextGuessed { .. } => "text_guessed",
            Warning::TextDeclaredEmpty { .. } => "text_declared_empty",
            Warning::StreamsOverLimit { .. } => "streams_over_limit",
            Warning::StreamsDamaged { .. } => "streams_damaged",
            Warning::FormNestingRefused { .. } => "form_nesting_refused",
            Warning::FaceSubstituted { .. } => "face_substituted",
            Warning::CommentDropped { .. } => "comment_dropped",
            Warning::HeaderFooterDropped { .. } => "header_footer_dropped",
            Warning::PictureReplaced { .. } => "picture_replaced",
            Warning::PictureDropped { .. } => "picture_dropped",
            Warning::TextDropped { .. } => "text_dropped",
        }
    }
}

/// What a media container did that the reader could not use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerIssue {
    /// The file ends in bytes too few to make a whole packet.
    TrailingBytes,
    /// Entries the container lists that the reader does not use.
    Skipped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplacedPicture {
    
    pub part: String,
    
    pub media_type: String,
    
    pub page: u32,
}

#[cfg(test)]
mod container_note_tests {
    use super::*;

    #[test]
    fn a_header_footer_note_survives_the_round_trip_through_text() {
        for (header, footer) in [(1, 0), (0, 1), (2, 0), (0, 3), (1, 1), (2, 1), (12, 40)] {
            let w = Warning::HeaderFooterDropped { header, footer };
            assert_eq!(Warning::parse(&w.text()), Some(w.clone()), "{}", w.text());
        }
        // Nothing to report is nothing to say, not a sentence with a zero in it.
        assert_eq!(Warning::HeaderFooterDropped { header: 0, footer: 0 }.text(), "");
    }

    #[test]
    fn a_container_note_survives_the_round_trip_through_text() {
        for w in [
            Warning::TextGuessed { guessed: 3, total: 3 },
            Warning::TextGuessed { guessed: 12, total: 40 },
            Warning::TextDeclaredEmpty { missing: 12, total: 40 },
            Warning::ContainerNote { issue: ContainerIssue::TrailingBytes, count: 40 },
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 1 },
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 7 },
            Warning::FaceSubstituted { face: "LiberationSans".to_string() },
            Warning::FaceSubstituted { face: "LiberationSans, NotoNaskhArabic".to_string() },
        ] {
            assert_eq!(Warning::parse(&w.text()), Some(w.clone()), "{}", w.text());
        }
    }
}


/// The sentence for header and footer text the body does not include, or None
/// when there is none to report.
fn header_footer_text(header: u32, footer: u32) -> Option<String> {
    fn part(n: u32, name: &str) -> String {
        format!("{n} line{} of {name}", if n == 1 { "" } else { "s" })
    }
    let what = match (header, footer) {
        (0, 0) => return None,
        (h, 0) => part(h, "header"),
        (0, f) => part(f, "footer"),
        (h, f) => format!("{} and {}", part(h, "header"), part(f, "footer")),
    };
    Some(if header + footer == 1 {
        format!("{what} is not part of the body text, so it is left out")
    } else {
        format!("{what} are not part of the body text, so they are left out")
    })
}

/// The two counts back out of the phrase `header_footer_text` wrote.
fn header_footer_counts(what: &str) -> Option<(u32, u32)> {
    let mut counts = (0, 0);
    for piece in what.split(" and ") {
        let (n, rest) = piece.split_once(" line")?;
        let rest = rest.strip_prefix('s').unwrap_or(rest).strip_prefix(" of ")?;
        let n = n.parse::<u32>().ok()?;
        match rest {
            "header" => counts.0 = n,
            "footer" => counts.1 = n,
            _ => return None,
        }
    }
    Some(counts)
}

impl ReplacedPicture {
    fn text(&self) -> String {
        format!("{} ({}) on page {}", self.part, self.media_type, self.page)
    }

    fn parse(s: &str) -> Option<ReplacedPicture> {
        let (head, page) = s.rsplit_once(" on page ")?;
        let page = page.parse::<u32>().ok()?;
        let (part, media_type) = head.rsplit_once(" (")?;
        let media_type = media_type.strip_suffix(')')?;
        Some(ReplacedPicture { part: part.to_string(), media_type: media_type.to_string(), page })
    }
}

impl Warning {
    
    pub fn text(&self) -> String {
        match self {
            Warning::NoteMissing => "a note reference points at a note the document does not have".into(),
            Warning::PictureLinked => "a picture linked from outside the document was dropped".into(),
            Warning::DrawingEmpty => "a drawing with no picture in it was dropped".into(),
            Warning::AltChunk { part } => format!("an imported part was not read, so its text is missing: {part}"),
            Warning::NestedTable { rows, first } => format!(
                "a table inside a cell was flattened into that cell's text: {} {}, the first at {first}",
                rows,
                if *rows == 1 { "row" } else { "rows" }
            ),
            Warning::CellParagraphs { cells, tables, first } => format!(
                "{} holding more than one paragraph {} joined into one line here: {cells} {} in {tables} {}, the first at {first}",
                if *cells == 1 { "a cell" } else { "cells" },
                if *cells == 1 { "is" } else { "are" },
                if *cells == 1 { "cell" } else { "cells" },
                if *tables == 1 { "table" } else { "tables" }
            ),
            Warning::PictureMissing { part } => format!("a picture is missing from the document: {part}"),
            Warning::NotAPicture { part } => format!("a file named as a picture is not one and was dropped: {part}"),
            Warning::SizeMismatch { name } => format!("{name}: size does not match the directory; read anyway"),
            Warning::ChecksumMismatch { name } => format!("{name}: checksum does not match; read anyway"),
            Warning::ImageIncomplete => "the image data ends early, so part of the picture is missing".into(),
            Warning::ContainerNote { issue: ContainerIssue::TrailingBytes, count } => format!(
                "in this file's container: the file ends in {count} bytes, too few for a whole packet, so the packets at the end are missing"
            ),
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 1 } => {
                "in this file's container: one entry in this file's stream list was not read".into()
            }
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count } => format!(
                "in this file's container: {count} entries in this file's stream list were not read"
            ),
            Warning::TextGuessed { guessed, total } => format!(
                "in this document's text: {guessed} of {total} characters were guessed, because the font does not define them"
            ),
            Warning::TextDeclaredEmpty { missing, total } => format!(
                "in this document's text: {missing} of {total} characters are missing, because the document itself says those glyphs carry no character"
            ),
            Warning::StreamsOverLimit { count: 1 } => "in this document's text: one content stream asks for more bytes than this reader will decode, so the text on that page may be missing".into(),
            Warning::StreamsDamaged { count: 1 } => "in this document's text: one content stream is damaged and could not be decoded, so the text on that page is lost".into(),
            Warning::StreamsOverLimit { count } => format!(
                "in this document's text: {count} content streams ask for more bytes than this reader will decode, so the text on those pages may be missing"
            ),
            Warning::StreamsDamaged { count } => format!(
                "in this document's text: {count} content streams are damaged and could not be decoded, so the text on those pages is lost"
            ),
            Warning::FormNestingRefused { count: 1 } => "in this document's text: this reader stopped following nested forms 256 deep, so one form below that depth was not read and the text in it is missing".into(),
            Warning::FormNestingRefused { count } => format!(
                "in this document's text: this reader stopped following nested forms 256 deep, so {count} forms below that depth were not read and the text in them is missing"
            ),
            Warning::FaceSubstituted { face } => format!(
                "in this document's text: the text is set in a face this program carries, not in the face the document names: {face}"
            ),
            Warning::PictureDropped { page, why } => format!("page {}: {}", page, why),
            // Not the same shape as the picture sentence above: the two collided, so a text loss
            // was read back as a picture loss and the window named the wrong thing.
            Warning::TextDropped { page, why } => {
                format!("text on page {} was not drawn: {}", page, why)
            }
            Warning::CommentDropped { count: 1 } => {
                "a comment in this document was not carried over, so the converted file has none of it".into()
            }
            Warning::CommentDropped { count } => {
                format!("{count} comments in this document were not carried over, so the converted file has none of them")
            }
            Warning::HeaderFooterDropped { header, footer } => {
                header_footer_text(*header, *footer).unwrap_or_default()
            }
            Warning::PictureReplaced { pictures } if pictures.len() == 1 => pictures
                .first()
                .map(|p| format!("a picture could not be read and is a line of text: {}", p.text()))
                .unwrap_or_default(),
            Warning::PictureReplaced { pictures } => format!(
                "{} pictures could not be read and are lines of text: {}",
                pictures.len(),
                pictures.iter().map(|p| p.text()).collect::<Vec<_>>().join("; ")
            ),
        }
    }

    pub fn parse(s: &str) -> Option<Warning> {
        const A: &str = "a picture is missing from the document: ";
        const B: &str = "a file named as a picture is not one and was dropped: ";
        const C: &str = ": size does not match the directory; read anyway";
        const D: &str = ": checksum does not match; read anyway";
        for w in [
            Warning::NoteMissing,
            Warning::PictureLinked,
            Warning::DrawingEmpty,
            Warning::ImageIncomplete,
            Warning::CommentDropped { count: 1 },
        ] {
            if w.text() == s {
                return Some(w);
            }
        }
        const TQ: &str = "in this document's text: ";
        const TQ_END: &str = " characters were guessed, because the font does not define them";
        if let Some(rest) = s.strip_prefix(TQ).and_then(|r| r.strip_suffix(TQ_END))
            && let Some((g, t)) = rest.split_once(" of ")
                && let (Ok(guessed), Ok(total)) = (g.parse::<usize>(), t.parse::<usize>()) {
                    return Some(Warning::TextGuessed { guessed, total });
                }
        const TD_END: &str =
            " characters are missing, because the document itself says those glyphs carry no character";
        if let Some(rest) = s.strip_prefix(TQ).and_then(|r| r.strip_suffix(TD_END))
            && let Some((m, t)) = rest.split_once(" of ")
                && let (Ok(missing), Ok(total)) = (m.parse::<usize>(), t.parse::<usize>()) {
                    return Some(Warning::TextDeclaredEmpty { missing, total });
                }
        const FS: &str = "in this document's text: the text is set in a face this program carries, not in the face the document names: ";
        if let Some(rest) = s.strip_prefix(FS) {
            return Some(Warning::FaceSubstituted { face: rest.to_string() });
        }
        const K: &str = "in this file's container: ";
        if let Some(rest) = s.strip_prefix(K) {
            const T: &str = "the file ends in ";
            const T_END: &str = " bytes, too few for a whole packet, so the packets at the end are missing";
            if let Some(n) = rest.strip_prefix(T).and_then(|r| r.strip_suffix(T_END))
                && let Ok(count) = n.parse::<usize>() {
                    return Some(Warning::ContainerNote {
                        issue: ContainerIssue::TrailingBytes,
                        count,
                    });
                }
            const S_ONE: &str = "one entry in this file's stream list was not read";
            if rest == S_ONE {
                return Some(Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 1 });
            }
            const S_END: &str = " entries in this file's stream list were not read";
            if let Some(n) = rest.strip_suffix(S_END)
                && let Ok(count) = n.parse::<usize>() {
                    return Some(Warning::ContainerNote {
                        issue: ContainerIssue::Skipped,
                        count,
                    });
                }
        }
        const ALT: &str = "an imported part was not read, so its text is missing: ";
        if let Some(part) = s.strip_prefix(ALT) {
            return Some(Warning::AltChunk { part: part.to_string() });
        }
        const NT: &str = "a table inside a cell was flattened into that cell's text: ";
        if let Some(rest) = s.strip_prefix(NT)
            && let Some((rows, first)) = rest.split_once(", the first at ")
                && let Some(rows) = rows.split(' ').next().and_then(|n| n.parse::<u32>().ok()) {
                    return Some(Warning::NestedTable { rows, first: first.to_string() });
                }
        const CP: &str = "cells holding more than one paragraph are joined into one line here: ";
        if let Some(rest) = s.strip_prefix(CP)
            && let Some((counts, first)) = rest.split_once(", the first at ")
                && let Some((cells, tables)) = counts.split_once(" cells in ")
                    && let (Ok(cells), Ok(tables)) =
                        (cells.parse::<u32>(), tables.trim_end_matches(" tables").parse::<u32>()) {
                        return Some(Warning::CellParagraphs { cells, tables, first: first.to_string() });
                    }
        const SL: &str = "in this document's text: ";
        const SL_END: &str = " content streams ask for more bytes than this reader will decode, so the text on those pages may be missing";
        if let Some(n) = s.strip_prefix(SL).and_then(|r| r.strip_suffix(SL_END))
            && let Ok(count) = n.parse::<usize>() {
                return Some(Warning::StreamsOverLimit { count });
            }
        const SD_END: &str = " content streams are damaged and could not be decoded, so the text on those pages is lost";
        if let Some(n) = s.strip_prefix(SL).and_then(|r| r.strip_suffix(SD_END))
            && let Ok(count) = n.parse::<usize>() {
                return Some(Warning::StreamsDamaged { count });
            }
        const FN_HEAD: &str = "in this document's text: this reader stopped following nested forms 256 deep, so ";
        const FN_END: &str = " forms below that depth were not read and the text in them is missing";
        const FN_ONE: &str = "in this document's text: this reader stopped following nested forms 256 deep, so one form below that depth was not read and the text in it is missing";
        if s == FN_ONE {
            return Some(Warning::FormNestingRefused { count: 1 });
        }
        if let Some(n) = s.strip_prefix(FN_HEAD).and_then(|r| r.strip_suffix(FN_END))
            && let Ok(count) = n.parse::<usize>() {
                return Some(Warning::FormNestingRefused { count });
            }
        const TD: &str = "text on page ";
        const TD_MID: &str = " was not drawn: ";
        if let Some(rest) = s.strip_prefix(TD)
            && let Some((n, why)) = rest.split_once(TD_MID)
                && let Ok(page) = n.parse::<u32>() {
                    return Some(Warning::TextDropped { page, why: why.to_string() });
                }
        if let Some(p) = s.strip_prefix(A) {
            return Some(Warning::PictureMissing { part: p.to_string() });
        }
        if let Some(p) = s.strip_prefix(B) {
            return Some(Warning::NotAPicture { part: p.to_string() });
        }
        if let Some(n) = s.strip_suffix(C) {
            return Some(Warning::SizeMismatch { name: n.to_string() });
        }
        if let Some(n) = s.strip_suffix(D) {
            return Some(Warning::ChecksumMismatch { name: n.to_string() });
        }
        
        if let Some(rest) = s.strip_prefix("page ")
            && let Some((n, why)) = rest.split_once(": ")
                && let Ok(page) = n.parse::<u32>() {
                    return Some(Warning::PictureDropped { page, why: why.to_string() });
                }
        const E: &str = " comments in this document were not carried over, so the converted file has none of them";
        if let Some(n) = s.strip_suffix(E)
            && let Ok(count) = n.parse::<u32>() {
                return Some(Warning::CommentDropped { count });
            }
        for suffix in [
            " is not part of the body text, so it is left out",
            " are not part of the body text, so they are left out",
        ] {
            if let Some(what) = s.strip_suffix(suffix)
                && let Some((header, footer)) = header_footer_counts(what) {
                    return Some(Warning::HeaderFooterDropped { header, footer });
                }
        }
        const P: &str = "a picture could not be read and is a line of text: ";
        if let Some(rest) = s.strip_prefix(P) {
            return Some(Warning::PictureReplaced { pictures: vec![ReplacedPicture::parse(rest)?] });
        }
        const Q: &str = " pictures could not be read and are lines of text: ";
        if let Some((n, rest)) = s.split_once(Q)
            && let Ok(count) = n.parse::<usize>() {
                let pictures: Vec<ReplacedPicture> =
                    rest.split("; ").map(ReplacedPicture::parse).collect::<Option<_>>()?;
                if pictures.len() == count {
                    return Some(Warning::PictureReplaced { pictures });
                }
            }
        None
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    /// One sample of every kind, so the keys can be counted against the kinds.
    /// A kind added without a key does not compile, which is the real guard;
    /// this catches the other hole, two kinds answering with the same key,
    /// which would make a data table hold one row where there are two.
    fn every_kind() -> Vec<Warning> {
        vec![
            Warning::NoteMissing,
            Warning::PictureLinked,
            Warning::DrawingEmpty,
            Warning::AltChunk { part: "word/afchunk.mht".to_string() },
            Warning::NestedTable { rows: 3, first: "A1".to_string() },
            Warning::CellParagraphs { cells: 2, tables: 1, first: "B2".to_string() },
            Warning::PictureMissing { part: "media/image1.png".to_string() },
            Warning::NotAPicture { part: "media/notes.bin".to_string() },
            Warning::SizeMismatch { name: "word/document.xml".to_string() },
            Warning::ChecksumMismatch { name: "word/styles.xml".to_string() },
            Warning::ImageIncomplete,
            Warning::ContainerNote { issue: ContainerIssue::TrailingBytes, count: 7 },
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 1 },
            Warning::ContainerNote { issue: ContainerIssue::Skipped, count: 4 },
            Warning::TextGuessed { guessed: 2, total: 40 },
            Warning::TextDeclaredEmpty { missing: 3, total: 40 },
            Warning::StreamsOverLimit { count: 2 },
            Warning::StreamsDamaged { count: 1 },
            Warning::FaceSubstituted { face: "Amiri".to_string() },
            Warning::CommentDropped { count: 5 },
            Warning::HeaderFooterDropped { header: 3, footer: 2 },
            Warning::PictureReplaced {
                pictures: vec![ReplacedPicture {
                    part: "media/image9.png".to_string(),
                    media_type: "image/png".to_string(),
                    page: 4,
                }],
            },
            Warning::PictureDropped { page: 4, why: "too large to draw".to_string() },
            Warning::TextDropped { page: 4, why: "no face covers U+6F22".to_string() },
        ]
    }

    #[test]
    fn every_kind_has_its_own_key() {
        let mut seen: std::collections::HashMap<&'static str, String> = std::collections::HashMap::new();
        for w in every_kind() {
            let key = w.key();
            assert!(!key.is_empty(), "a kind has an empty key");
            assert!(
                key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "a key is not lower_snake: {key}"
            );
            let previous = seen.insert(key, format!("{w:?}"));
            assert!(
                previous.is_none(),
                "two kinds share the key {key}: {} and {w:?}",
                previous.unwrap_or_default()
            );
        }
        assert_eq!(seen.len(), 24, "the samples and the keys disagree on how many kinds there are");
    }

    #[test]
    fn a_key_does_not_depend_on_what_the_warning_carries() {
        let a = Warning::PictureDropped { page: 1, why: "x".to_string() };
        let b = Warning::PictureDropped { page: 90, why: "another reason".to_string() };
        assert_eq!(a.key(), b.key());
    }
}
