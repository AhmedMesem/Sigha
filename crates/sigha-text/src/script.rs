use crate::presentation_data;

pub fn is_arabic_letter(c: char) -> bool {
    matches!(c as u32,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Whether a character is written right to left.
///
/// This is a property of the script, not of Arabic: the answer is the bidi
/// class, and the bidi class is a table read out of the Unicode Character
/// Database (`bidi_data::CLASS_RANGES`, 766 ranges, DerivedBidiClass 18.0.0).
/// It used to be a hand-written list of Arabic blocks plus Syriac, Thaana and
/// Adlam, which left out Hebrew entirely along with NKo, Samaritan, Mandaic and
/// Arabic Extended-B and -C. Deriving it means a script cannot be forgotten by
/// whoever next edits the list, because there is no list to edit.
pub fn is_rtl(c: char) -> bool {
    matches!(crate::bidi::class_of(c), crate::bidi::Class::R | crate::bidi::Class::AL)
}

pub fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c as u32, 0x00C0..=0x024F | 0x0370..=0x04FF)
}

pub fn counts(s: &str) -> (usize, usize) {
    let mut r = 0;
    let mut l = 0;
    for c in s.chars() {
        if is_rtl(c) {
            r += 1;
        } else if is_latin_letter(c) {
            l += 1;
        }
    }
    (r, l)
}

/// Whether the text holds any right-to-left character at all.
///
/// This is the containment question: does this run need the right-to-left
/// face, does this string need the bidi pass. It is not the direction
/// question. A line or a paragraph is laid out on a side by the first strong
/// character (UAX #9 rule P2), which is what [`line_rtl`] asks; asking this of
/// a line instead put `\u{5e9}\u{5dc}\u{5d5}\u{5dd} hello world` and
/// `\u{62a}\u{642}\u{631}\u{64a}\u{631} final report 2026.pdf` on the left,
/// because the Latin letters outnumbered the right-to-left ones.
///
/// It used to answer `r > 0 && r >= l` under the name `is_rtl_text`, and that
/// one name for two questions is where the bug came from.
pub fn has_rtl(s: &str) -> bool {
    s.chars().any(is_rtl)
}

/// The side a line or a paragraph is laid out on: P2's answer.
pub fn line_rtl(s: &str) -> bool {
    matches!(crate::bidi::paragraph_dir(s), crate::bidi::Dir::Rtl)
}

pub fn presentation_to_base(s: &str) -> String {
    if !s.chars().any(|c| (0xFB50..=0xFEFF).contains(&(c as u32))) {
        return s.to_string();
    }
    let table = presentation_data::DECOMP;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let u = c as u32;
        if ((0xFB50..=0xFDFF).contains(&u) || (0xFE70..=0xFEFC).contains(&u))
            && let Ok(i) = table.binary_search_by_key(&u, |e| e.0) {
                let d = table.get(i).map(|e| e.1).unwrap_or("");
                let d = match d.strip_prefix(' ') {
                    Some(rest) if rest.chars().next().is_some_and(|m| ('\u{064B}'..='\u{0652}').contains(&m)) => rest,
                    _ => d,
                };
                out.push_str(d);
                continue;
            }
        out.push(c);
    }
    out
}

pub fn strip_tatweel(s: &str) -> String {
    s.replace('\u{0640}', "")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DigitMode {
    Keep,
    Ascii,
    Arabic,
}

impl DigitMode {
    pub fn parse(s: &str) -> Option<DigitMode> {
        match s {
            "keep" => Some(DigitMode::Keep),
            "ascii" | "latin" => Some(DigitMode::Ascii),
            "arabic" | "ar" | "hindi" => Some(DigitMode::Arabic),
            _ => None,
        }
    }
}

fn map_digit(c: char, to_ascii: bool) -> Option<char> {
    let u = c as u32;
    
    if (0x0660..=0x0669).contains(&u) || (0x06F0..=0x06F9).contains(&u) {
        let d = (u % 16) as u8;
        if to_ascii {
            return Some((b'0' + d) as char);
        }
    }
    if c.is_ascii_digit() && !to_ascii {
        return char::from_u32(0x0660 + (c as u32 - u32::from(b'0')));
    }
    None
}

pub fn map_digits(s: &str, mode: DigitMode) -> String {
    match mode {
        DigitMode::Keep => s.to_string(),
        DigitMode::Ascii => s
            .chars()
            .map(|c| map_digit(c, true).unwrap_or(c))
            .collect(),
        DigitMode::Arabic => s
            .chars()
            .map(|c| map_digit(c, false).unwrap_or(c))
            .collect(),
    }
}

pub fn tidy_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        let is_sp = c == ' ' || c == '\t' || c == '\u{00a0}';
        if is_sp {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            prev_space = false;
            out.push(c);
        }
    }
    let mut out = out.trim().to_string();
    for p in [
        "،", "؛", "؟", ",", ";", "?", "!", ".", ":", ")", "]", "»",
    ] {
        out = out.replace(&format!(" {}", p), p);
    }
    for p in ["(", "[", "«"] {
        out = out.replace(&format!("{} ", p), p);
    }
    out
}

pub fn mostly_latin(s: &str) -> bool {
    let (r, l) = counts(s);
    l > 0 && l >= r
}
