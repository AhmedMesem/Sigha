//! The one escaping a document writer needs, in one place.
//!
//! Every writer in the tree that emits XML (docx, odt, xlsx, pptx, svg, rtf's
//! cousins) has to escape the same five characters, and the same control
//! characters a document is not allowed to carry. Two copies of this rule is two
//! answers to "what does this text look like in the file".

/// `s` with the five XML characters escaped and the characters XML cannot carry
/// replaced: control characters below 0x20 (except tab and newline) become a
/// space, and the two non-characters are dropped.
pub fn xml_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
    o
}
