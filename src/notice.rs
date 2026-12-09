//! The notices this program has to be able to hand to whoever it reaches.
//!
//! NOTICE travels as a file in every package, and that is not enough on its own: the
//! bare `sigha.exe` is published without it, and a program that cannot produce its own
//! third-party notices is not meeting the obligation they carry. So the same text is
//! compiled in, and `sigha --licenses` prints it.
//!
//! It is the file in the repository root, included at build time: one copy, so the flag
//! and the shipped file cannot drift.

/// The text of NOTICE, as the repository ships it.
pub const TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/NOTICE"));

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

    #[test]
    fn the_notices_are_in_the_binary_and_say_what_they_are() {
        assert!(!super::TEXT.is_empty(), "the compiled-in notices are empty");
        assert!(
            super::TEXT.starts_with("Sigha"),
            "the compiled-in notices do not start with the document's own title"
        );
        // The two things the notice exists to state: the tree's own licence, and that
        // third-party material is named item by item.
        assert!(super::TEXT.contains("LICENSE"), "the notices do not point at LICENSE");
        assert!(
            super::TEXT.contains("third-party"),
            "the notices do not name the third-party material they cover"
        );
    }
}
