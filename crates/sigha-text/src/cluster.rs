//! What counts as one character when a person is editing text.
//!
//! A character on screen can be built from several code points: a letter and a
//! combining mark, a Hangul syllable from two jamo, a flag from two regional
//! indicators, a family from emoji joined by zero width joiners, an Arabic
//! letter and the mark that changes how it reads. The editor must never put the
//! caret inside one of those, and the line breaker must never cut one in half.
//!
//! There used to be two tables for this, one in the editor and one in the line
//! breaker, and they disagreed on 24 pairs out of 391,039 offsets: the editor
//! knew about combining marks the line breaker had never heard of, and the line
//! breaker knew about joiners, Hangul, flags and tag characters the editor did
//! not. This is the one table, with two faces: one that answers for a character
//! offset, and one that answers with the byte offsets a cut may land on.
//!
//! One rule is deliberately not here. A lam followed by an alef is one
//! ligature, so a line must not be cut between them, but the caret may sit
//! there and an edit may land there: it is line-break policy, not a cluster
//! boundary. The line breaker applies it on top of this table.

/// True for a code point that attaches to the character before it: a combining
/// mark, a variation selector, a joiner, a skin tone, a tag character.
pub fn is_extender(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        // Combining marks, by script block.
        0x0300..=0x036f | 0x0483..=0x0489 | 0x0591..=0x05bd | 0x05bf | 0x05c1..=0x05c2
        | 0x05c4..=0x05c5 | 0x0610..=0x061a | 0x064b..=0x065f | 0x0670 | 0x06d6..=0x06dc
        | 0x06df..=0x06e4 | 0x06e7..=0x06e8 | 0x06ea..=0x06ed | 0x0711 | 0x0730..=0x074a
        | 0x07a6..=0x07b0 | 0x08d3..=0x08ff
        | 0x0900..=0x0903 | 0x093a..=0x094f | 0x0951..=0x0957 | 0x0962..=0x0963
        | 0x0e31 | 0x0e34..=0x0e3a | 0x0e47..=0x0e4e
        | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff
        // Variation selectors, and the combining half marks.
        | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f
        // The zero width joiner, which binds the character before it to the one
        // after it. The keycap mark (0x20e3) needs no arm of its own: it is in
        // the combining block above.
        | 0x200d
        // Skin tones.
        | 0x1f3fb..=0x1f3ff
        // Tag characters, which spell out a subdivision flag after the base.
        | 0xe0020..=0xe007f | 0xe0100..=0xe01ef)
}

/// True when `here` continues the character that `prev` began, so that there is
/// no boundary between them. `regional_run` is how many regional indicators in
/// a row end at `prev`: they pair up, so the boundary falls between the pairs.
pub fn joins(prev: char, here: char, regional_run: usize) -> bool {
    if is_extender(here) || prev == '\u{200d}' {
        return true;
    }
    if is_regional(here) && is_regional(prev) {
        return regional_run % 2 == 1;
    }
    matches!(
        (hangul(prev), hangul(here)),
        (1, 1) | (1, 2) | (2, 2) | (2, 3) | (3, 3) | (4, 2) | (4, 3) | (5, 2) | (5, 3)
    )
}

pub fn is_regional(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

/// The Hangul part a code point plays in a syllable: 1 leading consonant, 2
/// vowel, 3 trailing consonant, 4 a whole syllable with no trailing consonant,
/// 5 a whole syllable with one, 0 not Hangul at all.
pub fn hangul(c: char) -> u8 {
    match c as u32 {
        0x1100..=0x115f | 0xa960..=0xa97c => 1,
        0x1160..=0x11a7 | 0xd7b0..=0xd7c6 => 2,
        0x11a8..=0x11ff | 0xd7cb..=0xd7fb => 3,
        0xac00..=0xd7a3 => {
            if (c as u32 - 0xac00).is_multiple_of(28) {
                4
            } else {
                5
            }
        }
        _ => 0,
    }
}

/// The character-offset face: may an edit start at `char_off`? Offset 0 and the
/// end of the text are always boundaries.
pub fn is_cluster_start(text: &str, char_off: usize) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if char_off == 0 || char_off >= chars.len() {
        return true;
    }
    let (Some(&prev), Some(&here)) = (chars.get(char_off - 1), chars.get(char_off)) else {
        return true;
    };
    !joins(prev, here, regional_run_before(&chars, char_off))
}

/// The byte-offset face: the offsets a cut may land on, the start of every
/// character.
pub fn cluster_starts(s: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut regional = 0usize;
    for (i, c) in s.char_indices() {
        let starts = match prev {
            None => true,
            Some(p) => !joins(p, c, regional),
        };
        regional = if is_regional(c) { regional + 1 } else { 0 };
        if starts {
            out.push(i);
        }
        prev = Some(c);
    }
    out
}

/// How many regional indicators in a row end just before `char_off`.
fn regional_run_before(chars: &[char], char_off: usize) -> usize {
    let mut n = 0;
    let mut i = char_off;
    while i > 0 && chars.get(i - 1).copied().is_some_and(is_regional) {
        n += 1;
        i -= 1;
    }
    n
}
