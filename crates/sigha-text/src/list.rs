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
