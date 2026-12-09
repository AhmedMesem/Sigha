// A list marker is decided here and nowhere else: what counts as a marker at
// the front of a line, how a marker is written for an item, and which side of
// the line the flow starts from. A renderer asks this module for that answer
// and then places the marker its own way, because a page and a window place a
// cell differently. Changing the grammar here changes every renderer at once.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub text: String,
    pub ordered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

pub const BULLET: char = '\u{2022}';
pub const ORDERED_SUFFIX: char = '.';

// the side a marker stands on is the side the flow starts from
pub fn side(rtl: bool) -> Side {
    if rtl {
        Side::Right
    } else {
        Side::Left
    }
}

pub fn bullet() -> Marker {
    Marker {
        text: BULLET.to_string(),
        ordered: false,
    }
}

pub fn numbered(n: usize) -> Marker {
    Marker {
        text: format!("{}{}", n, ORDERED_SUFFIX),
        ordered: true,
    }
}

fn is_bullet(c: char) -> bool {
    matches!(c, '\u{2022}' | '\u{2023}' | '\u{25E6}' | '-' | '*' | '+')
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn after_space(s: &str) -> Option<&str> {
    let body = s.strip_prefix(' ').or_else(|| s.strip_prefix('\t'))?;
    if body.trim().is_empty() {
        None
    } else {
        Some(body)
    }
}

// the marker a line starts with, and the line without it. A marker is a bullet
// or a number and its suffix, then one space. A decimal is not a marker and
// neither is a dash with nothing after it.
pub fn at_start(line: &str) -> Option<(Marker, &str)> {
    let first = line.chars().next()?;
    if is_bullet(first) {
        let rest = &line[first.len_utf8()..];
        return Some((bullet(), after_space(rest)?));
    }
    let mut end = 0usize;
    let mut digits = 0usize;
    for (i, c) in line.char_indices() {
        if !is_digit(c) {
            break;
        }
        digits += 1;
        end = i + c.len_utf8();
    }
    if digits == 0 {
        return None;
    }
    let rest = &line[end..];
    match rest.chars().next()? {
        ORDERED_SUFFIX | ')' => {}
        _ => return None,
    }
    let body = after_space(&rest[1..])?;
    Some((
        Marker {
            text: format!("{}{}", &line[..end], ORDERED_SUFFIX),
            ordered: true,
        },
        body,
    ))
}

// a renderer's one call: the marker, the side it stands on, and the rest of the
// line
pub fn split(line: &str, rtl: bool) -> Option<(Marker, Side, &str)> {
    let (m, body) = at_start(line)?;
    Some((m, side(rtl), body))
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bullet_is_a_marker_and_the_body_starts_after_the_space() {
        let (m, body) = at_start("- first item").expect("a bullet line has a marker");
        assert_eq!(m.text, BULLET.to_string());
        assert!(!m.ordered);
        assert_eq!(body, "first item");
    }

    #[test]
    fn a_numbered_item_is_a_marker_in_either_kind_of_digit() {
        let (m, body) = at_start("\u{661}. \u{627}\u{644}\u{628}\u{646}\u{62F}").expect("a numbered line has a marker");
        assert_eq!(m.text, "\u{661}.");
        assert!(m.ordered);
        assert_eq!(body, "\u{627}\u{644}\u{628}\u{646}\u{62F}");
        let (m, body) = at_start("12) step").expect("a parenthesised number is a marker");
        assert_eq!(m.text, "12.");
        assert_eq!(body, "step");
    }

    #[test]
    fn a_decimal_number_is_not_a_marker() {
        assert!(at_start("3.14 is pi").is_none());
    }

    #[test]
    fn a_dash_with_nothing_after_it_is_not_a_marker() {
        assert!(at_start("-").is_none());
        assert!(at_start("1.").is_none());
    }

    #[test]
    fn the_side_a_marker_stands_on_is_the_side_the_flow_starts_from() {
        assert_eq!(side(true), Side::Right);
        assert_eq!(side(false), Side::Left);
    }

    #[test]
    fn a_marker_written_for_an_item_reads_back_from_the_line_unchanged() {
        for n in [1usize, 7, 42, 9999] {
            let m = numbered(n);
            let line = format!("{} item", m.text);
            let (back, body) = at_start(&line).expect("a written marker must read back");
            assert_eq!(back.text, m.text);
            assert!(back.ordered);
            assert_eq!(body, "item");
        }
        let m = bullet();
        let line = format!("{} item", m.text);
        let (back, body) = at_start(&line).expect("a written bullet must read back");
        assert_eq!(back.text, m.text);
        assert!(!back.ordered);
        assert_eq!(body, "item");
    }
}
