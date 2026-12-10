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

#[cfg(test)]
mod tests {
    use super::*;

    /// The census, one case per class: every pair the two old tables disagreed
    /// on, with the verdict the census reached. The name says what the rule is,
    /// so a failure names the fault and not an offset.
    fn start_after(prev: char, here: char) -> bool {
        let s: String = [prev, here].iter().collect();
        is_cluster_start(&s, 1)
    }

    #[test]
    fn census_a_combining_acute_is_not_a_start() {
        assert!(!start_after('e', '\u{0301}'));
    }

    #[test]
    fn census_a_combining_symbol_for_arrows_is_not_a_start() {
        assert!(!start_after('x', '\u{20d0}'));
    }

    #[test]
    fn census_a_variation_selector_supplement_is_not_a_start() {
        assert!(!start_after('a', '\u{e0100}'));
    }

    #[test]
    fn census_hebrew_point_after_hebrew_letter_is_not_a_start() {
        assert!(!start_after('\u{05e9}', '\u{05b8}'));
    }

    #[test]
    fn census_hebrew_point_after_hebrew_point_is_not_a_start() {
        assert!(!start_after('\u{05b8}', '\u{05c1}'));
    }

    #[test]
    fn census_hebrew_point_after_vav_is_not_a_start() {
        assert!(!start_after('\u{05d5}', '\u{05b9}'));
    }

    #[test]
    fn census_devanagari_vowel_sign_is_not_a_start() {
        assert!(!start_after('\u{0924}', '\u{0947}'));
    }

    #[test]
    fn census_devanagari_virama_is_not_a_start() {
        assert!(!start_after('\u{0938}', '\u{094d}'));
    }

    #[test]
    fn census_thai_vowel_sign_is_not_a_start() {
        assert!(!start_after('\u{0e01}', '\u{0e34}'));
    }

    #[test]
    fn census_thai_tone_mark_after_vowel_sign_is_not_a_start() {
        assert!(!start_after('\u{0e34}', '\u{0e49}'));
    }

    #[test]
    fn census_a_zero_width_joiner_is_not_a_start() {
        assert!(!start_after('b', '\u{200d}'));
    }

    #[test]
    fn census_a_joiner_after_a_man_is_not_a_start() {
        assert!(!start_after('\u{1f468}', '\u{200d}'));
    }

    #[test]
    fn census_a_joiner_after_a_woman_is_not_a_start() {
        assert!(!start_after('\u{1f469}', '\u{200d}'));
    }

    #[test]
    fn census_hangul_leading_and_vowel_are_one_character() {
        assert!(!start_after('\u{1100}', '\u{1161}'));
    }

    #[test]
    fn census_hangul_vowel_and_trailing_are_one_character() {
        assert!(!start_after('\u{1161}', '\u{11a8}'));
    }

    #[test]
    fn census_a_regional_pair_is_one_character() {
        assert!(!start_after('\u{1f1ec}', '\u{1f1e7}'));
        assert!(!start_after('\u{1f1fa}', '\u{1f1f8}'));
    }

    #[test]
    fn census_a_third_regional_indicator_starts_a_new_pair() {
        let s = "\u{1f1ec}\u{1f1e7}\u{1f1fa}";
        assert!(is_cluster_start(s, 2), "the third indicator begins the next flag");
    }

    #[test]
    fn census_a_tag_character_after_a_black_flag_is_not_a_start() {
        assert!(!start_after('\u{1f3f4}', '\u{e0067}'));
    }

    #[test]
    fn census_tag_characters_run_together() {
        for (a, b) in [
            ('\u{e0062}', '\u{e0065}'),
            ('\u{e0065}', '\u{e006e}'),
            ('\u{e0067}', '\u{e0062}'),
            ('\u{e006e}', '\u{e0067}'),
        ] {
            assert!(!start_after(a, b), "{a:?} then {b:?} is one character");
        }
    }

    #[test]
    fn census_a_tag_terminator_ends_the_same_character() {
        assert!(!start_after('\u{e0067}', '\u{e007f}'));
    }

    #[test]
    fn census_a_lam_and_an_alef_are_two_characters() {
        // Not a cluster boundary in the line breaker's eyes, but the caret may
        // sit here, so the shared rule says start. The line breaker applies the
        // ligature rule on top of this table.
        assert!(start_after('\u{0644}', '\u{0627}'));
    }

    #[test]
    fn offset_zero_and_the_end_are_always_starts() {
        let s = "abc";
        assert!(is_cluster_start(s, 0));
        assert!(is_cluster_start(s, 3));
        assert!(is_cluster_start("", 0));
    }

    #[test]
    fn a_plain_letter_after_a_plain_letter_is_a_start() {
        assert!(start_after('a', 'b'));
    }

    #[test]
    fn the_two_faces_agree_on_every_offset() {
        let samples = [
            "a\u{301}b",
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
            "\u{1f1ec}\u{1f1e7}\u{1f1fa}\u{1f1f8}",
            "\u{1100}\u{1161}\u{11a8}\u{1100}",
            "\u{0644}\u{0627}\u{0644}\u{0627}",
            "\u{1f3f4}\u{e0067}\u{e0062}\u{e007f}",
        ];
        for s in samples {
            let by_bytes = cluster_starts(s);
            let chars: Vec<char> = s.chars().collect();
            let mut expected = Vec::new();
            let mut byte = 0usize;
            for (i, c) in chars.iter().enumerate() {
                if is_cluster_start(s, i) {
                    expected.push(byte);
                }
                byte += c.len_utf8();
            }
            assert_eq!(by_bytes, expected, "the two faces disagree on {s:?}");
        }
    }
}
