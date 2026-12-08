#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    pub iso: char,
    pub fin: char,
    
    pub ini: char,
    pub med: char,
}

const fn f(iso: char, fin: char, ini: char, med: char) -> Form {
    Form {
        iso,
        fin,
        ini,
        med,
    }
}

fn form_of(c: char) -> Option<Form> {
    Some(match c {
        '\u{0621}' => f('\u{FE80}', '\u{FE80}', '\0', '\0'), 
        '\u{0622}' => f('\u{FE81}', '\u{FE82}', '\0', '\0'),
        '\u{0623}' => f('\u{FE83}', '\u{FE84}', '\0', '\0'),
        '\u{0624}' => f('\u{FE85}', '\u{FE86}', '\0', '\0'),
        '\u{0625}' => f('\u{FE87}', '\u{FE88}', '\0', '\0'),
        '\u{0626}' => f('\u{FE89}', '\u{FE8A}', '\u{FE8B}', '\u{FE8C}'),
        '\u{0627}' => f('\u{FE8D}', '\u{FE8E}', '\0', '\0'),
        '\u{0628}' => f('\u{FE8F}', '\u{FE90}', '\u{FE91}', '\u{FE92}'),
        '\u{0629}' => f('\u{FE93}', '\u{FE94}', '\0', '\0'),
        '\u{062A}' => f('\u{FE95}', '\u{FE96}', '\u{FE97}', '\u{FE98}'),
        '\u{062B}' => f('\u{FE99}', '\u{FE9A}', '\u{FE9B}', '\u{FE9C}'),
        '\u{062C}' => f('\u{FE9D}', '\u{FE9E}', '\u{FE9F}', '\u{FEA0}'),
        '\u{062D}' => f('\u{FEA1}', '\u{FEA2}', '\u{FEA3}', '\u{FEA4}'),
        '\u{062E}' => f('\u{FEA5}', '\u{FEA6}', '\u{FEA7}', '\u{FEA8}'),
        '\u{062F}' => f('\u{FEA9}', '\u{FEAA}', '\0', '\0'),
        '\u{0630}' => f('\u{FEAB}', '\u{FEAC}', '\0', '\0'),
        '\u{0631}' => f('\u{FEAD}', '\u{FEAE}', '\0', '\0'),
        '\u{0632}' => f('\u{FEAF}', '\u{FEB0}', '\0', '\0'),
        '\u{0633}' => f('\u{FEB1}', '\u{FEB2}', '\u{FEB3}', '\u{FEB4}'),
        '\u{0634}' => f('\u{FEB5}', '\u{FEB6}', '\u{FEB7}', '\u{FEB8}'),
        '\u{0635}' => f('\u{FEB9}', '\u{FEBA}', '\u{FEBB}', '\u{FEBC}'),
        '\u{0636}' => f('\u{FEBD}', '\u{FEBE}', '\u{FEBF}', '\u{FEC0}'),
        '\u{0637}' => f('\u{FEC1}', '\u{FEC2}', '\u{FEC3}', '\u{FEC4}'),
        '\u{0638}' => f('\u{FEC5}', '\u{FEC6}', '\u{FEC7}', '\u{FEC8}'),
        '\u{0639}' => f('\u{FEC9}', '\u{FECA}', '\u{FECB}', '\u{FECC}'),
        '\u{063A}' => f('\u{FECD}', '\u{FECE}', '\u{FECF}', '\u{FED0}'),
        '\u{0641}' => f('\u{FED1}', '\u{FED2}', '\u{FED3}', '\u{FED4}'),
        '\u{0642}' => f('\u{FED5}', '\u{FED6}', '\u{FED7}', '\u{FED8}'),
        '\u{0643}' => f('\u{FED9}', '\u{FEDA}', '\u{FEDB}', '\u{FEDC}'),
        '\u{0644}' => f('\u{FEDD}', '\u{FEDE}', '\u{FEDF}', '\u{FEE0}'),
        '\u{0645}' => f('\u{FEE1}', '\u{FEE2}', '\u{FEE3}', '\u{FEE4}'),
        '\u{0646}' => f('\u{FEE5}', '\u{FEE6}', '\u{FEE7}', '\u{FEE8}'),
        '\u{0647}' => f('\u{FEE9}', '\u{FEEA}', '\u{FEEB}', '\u{FEEC}'),
        '\u{0648}' => f('\u{FEED}', '\u{FEEE}', '\0', '\0'),
        '\u{0649}' => f('\u{FEEF}', '\u{FEF0}', '\0', '\0'),
        '\u{064A}' => f('\u{FEF1}', '\u{FEF2}', '\u{FEF3}', '\u{FEF4}'),
        
        '\u{067E}' => f('\u{FB56}', '\u{FB57}', '\u{FB58}', '\u{FB59}'), 
        '\u{0686}' => f('\u{FB7A}', '\u{FB7B}', '\u{FB7C}', '\u{FB7D}'), 
        '\u{0698}' => f('\u{FB8A}', '\u{FB8B}', '\0', '\0'), 
        '\u{06A9}' => f('\u{FB8E}', '\u{FB8F}', '\u{FB90}', '\u{FB91}'), 
        '\u{06AF}' => f('\u{FB92}', '\u{FB93}', '\u{FB94}', '\u{FB95}'), 
        '\u{06CC}' => f('\u{FBFC}', '\u{FBFD}', '\u{FBFE}', '\u{FBFF}'), 
        _ => return None,
    })
}

pub fn is_mark(c: char) -> bool {
    matches!(c,
        '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | '\u{08D3}'..='\u{08FF}')
}

pub use crate::mark_anchors::MarkAnchors;

fn is_tatweel(c: char) -> bool {
    c == '\u{0640}'
}

fn joins_forward(c: char) -> bool {
    is_tatweel(c) || form_of(c).map(|f| f.ini != '\0').unwrap_or(false)
}

fn joins_backward(c: char) -> bool {
    c != '\u{0621}' && (is_tatweel(c) || form_of(c).is_some())
}

pub(crate) fn lam_alef(alef: char) -> Option<(char, char)> {
    Some(match alef {
        '\u{0622}' => ('\u{FEF5}', '\u{FEF6}'),
        '\u{0623}' => ('\u{FEF7}', '\u{FEF8}'),
        '\u{0625}' => ('\u{FEF9}', '\u{FEFA}'),
        '\u{0627}' => ('\u{FEFB}', '\u{FEFC}'),
        _ => return None,
    })
}

pub fn shape_run(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    
    let mut prev_joins = false;
    while i < chars.len() {
        let c = chars[i];
        if is_mark(c) {
            
            out.push(c);
            i += 1;
            continue;
        }
        if is_tatweel(c) {
            out.push(c);
            prev_joins = true;
            i += 1;
            continue;
        }
        let Some(form) = form_of(c) else {
            out.push(c);
            prev_joins = false;
            i += 1;
            continue;
        };
        
        let mut j = i + 1;
        while j < chars.len() && is_mark(chars[j]) {
            j += 1;
        }
        let next = chars.get(j).copied();

        if c == '\u{0644}' {
            if let Some(alef) = next {
                if let Some((iso, fin)) = lam_alef(alef) {
                    out.push(if prev_joins { fin } else { iso });
                    
                    out.extend(chars[i + 1..j].iter());
                    let mut k = j + 1;
                    while k < chars.len() && is_mark(chars[k]) {
                        out.push(chars[k]);
                        k += 1;
                    }
                    prev_joins = false;
                    i = k;
                    continue;
                }
            }
        }

        let next_joins = next.map(joins_backward).unwrap_or(false);
        let glyph = match (prev_joins, next_joins) {
            (true, true) if form.med != '\0' => form.med,
            (true, _) => form.fin,
            (false, true) if form.ini != '\0' => form.ini,
            _ => form.iso,
        };
        out.push(glyph);
        prev_joins = joins_forward(c);
        i += 1;
    }
    out
}

/// Joining forms for a fixed grid: one output character per input character.
///
/// `shape_run` merges lam-alef into a single glyph, which is right for text laid
/// out as a paragraph and wrong for a terminal cell. A cell is the unit of the
/// cursor, of the selection and of a click, so a glyph spanning two cells would
/// give all three a second coordinate system. This shares the joining table and
/// never merges, so a shaped row can be drawn by column index.
pub fn shape_run_cells(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut prev_joins = false;
    while i < chars.len() {
        let c = chars[i];
        if is_mark(c) {
            out.push(c);
            i += 1;
            continue;
        }
        if is_tatweel(c) {
            out.push(c);
            prev_joins = true;
            i += 1;
            continue;
        }
        let Some(form) = form_of(c) else {
            out.push(c);
            prev_joins = false;
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < chars.len() && is_mark(chars[j]) {
            j += 1;
        }
        let next = chars.get(j).copied();
        let next_joins = next.map(joins_backward).unwrap_or(false);
        let glyph = match (prev_joins, next_joins) {
            (true, true) if form.med != '\0' => form.med,
            (true, _) => form.fin,
            (false, true) if form.ini != '\0' => form.ini,
            _ => form.iso,
        };
        out.push(glyph);
        prev_joins = joins_forward(c);
        i += 1;
    }
    out
}

/// Visual order for one grid row: entry `v` is the logical column drawn in
/// visual cell `v`, and the flag says that cell sits in a right-to-left level,
/// where a bracket is drawn mirrored.
///
/// The grid stays logical. The cursor, the wrap, the selection and everything a
/// program writes keep counting cells in the order they arrived; only the paint
/// reorders, so nothing downstream needs a second coordinate system.
pub fn visual_columns(s: &str) -> Vec<(usize, bool)> {
    use crate::base::bidi::{bracket_of, class_of, reorder, resolve, Dir};
    let chars: Vec<char> = s.chars().collect();
    let cls: Vec<_> = chars.iter().map(|&c| class_of(c)).collect();
    let br: Vec<_> = chars.iter().map(|&c| bracket_of(c)).collect();
    let res = resolve(&cls, &br, Dir::Ltr);
    if res.levels.iter().any(|l| l.is_none()) || res.levels.len() != chars.len() {
        return (0..chars.len()).map(|i| (i, false)).collect();
    }
    reorder(&res.levels)
        .into_iter()
        .map(|i| {
            let rtl = res.levels.get(i).copied().flatten().map(|l| l & 1 == 1).unwrap_or(false);
            (i, rtl)
        })
        .collect()
}

/// Where a logical column lands on screen, using the same map the paint draws
/// with. A right-to-left line moves cells, so the cursor has to be placed by
/// this map too or it sits on a character the program did not write.
/// Which logical column a visual cell holds: the other direction of the same
/// map. A click lands on a visual cell and the program wrote a logical one, so
/// the pointer path needs this the way the cursor path needs the other way.
pub fn logical_of(order: &[(usize, bool)], visual: usize) -> usize {
    order.get(visual).map(|&(l, _)| l).unwrap_or(visual)
}

pub fn visual_cell_of(order: &[(usize, bool)], logical: usize) -> usize {
    order
        .iter()
        .position(|&(l, _)| l == logical)
        .unwrap_or(logical)
}

pub(crate) fn rev_clusters(s: &str) -> String {
    let mut clusters: Vec<String> = Vec::new();
    for c in s.chars() {
        match clusters.last_mut() {
            Some(last) if is_mark(c) => last.push(c),
            _ => clusters.push(c.to_string()),
        }
    }
    clusters.reverse();
    clusters.concat()
}

#[cfg(test)]
mod cell_tests {
    use super::{shape_run, shape_run_cells};

    #[test]
    fn cell_shaping_never_changes_the_number_of_characters() {
        for s in ["لا", "سلام", "بِسْمِ", "abc", "لا إله"] {
            assert_eq!(
                shape_run_cells(s).chars().count(),
                s.chars().count(),
                "a cell cannot hold half a glyph, so {s:?} must keep its length"
            );
        }
    }

    #[test]
    fn ascii_keeps_its_columns() {
        assert_eq!(
            super::visual_columns("abc"),
            vec![(0, false), (1, false), (2, false)]
        );
    }

    #[test]
    fn an_arabic_run_is_drawn_right_to_left() {
        let cols: Vec<usize> = super::visual_columns("\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64A}\u{643}\u{645}")
            .iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(cols, vec![9, 8, 7, 6, 5, 4, 3, 2, 1, 0], "the first letter written is drawn rightmost");
    }

    #[test]
    fn latin_before_an_arabic_run_stays_put() {
        let cols: Vec<usize> = super::visual_columns("ab \u{633}\u{644}\u{627}\u{645}")
            .iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(cols, vec![0, 1, 2, 6, 5, 4, 3]);
    }

    #[test]
    fn digits_inside_an_arabic_run_keep_their_order() {
        let cols: Vec<usize> = super::visual_columns("\u{645} 12").iter().map(|p| p.0).collect();
        let one = cols.iter().position(|&c| c == 2).expect("the 1 is drawn");
        let two = cols.iter().position(|&c| c == 3).expect("the 2 is drawn");
        assert!(one < two, "a number keeps its own order inside a right-to-left line");
    }

    #[test]
    fn the_cursor_follows_its_letter_into_the_reordered_line() {
        let order = super::visual_columns(
            "\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64A}\u{643}\u{645}",
        );
        assert_eq!(super::visual_cell_of(&order, 0), 9, "the first letter written is drawn rightmost");
        assert_eq!(super::visual_cell_of(&order, 9), 0, "the last letter written is drawn leftmost");
        assert_eq!(
            super::visual_cell_of(&order, 4),
            5,
            "the space is inside the run, so it travels with it and stays between the words"
        );
    }

    #[test]
    fn the_two_directions_are_inverses_of_each_other() {
        for row in [
            "\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64A}\u{643}\u{645}",
            "ab \u{633}\u{644}\u{627}\u{645}",
            "\u{645} 12",
            "plain ascii",
        ] {
            let order = super::visual_columns(row);
            let cells = row.chars().count();
            assert_eq!(order.len(), cells, "every cell has a place in {row:?}");
            for l in 0..cells {
                assert_eq!(
                    super::logical_of(&order, super::visual_cell_of(&order, l)),
                    l,
                    "row {row:?} cell {l}"
                );
            }
            let mut seen: Vec<usize> = order.iter().map(|&(l, _)| l).collect();
            seen.sort_unstable();
            assert_eq!(
                seen,
                (0..cells).collect::<Vec<_>>(),
                "the map is a bijection on {row:?}"
            );
        }
    }

    #[test]
    fn a_bracket_between_two_arabic_letters_is_drawn_mirrored() {
        let order = super::visual_columns("\u{633}(\u{645})");
        let paren = order
            .iter()
            .find(|&&(l, _)| l == 1)
            .expect("the bracket has a cell of its own");
        assert!(paren.1, "a bracket inside a right-to-left level is mirrored");
        assert_eq!(crate::base::bidi::mirror('('), Some(')'));
        assert_eq!(crate::base::bidi::mirror(')'), Some('('));
    }

    #[test]
    fn the_window_path_still_merges_lam_alef_and_the_cell_path_does_not() {
        assert_eq!(shape_run("لا").chars().count(), 1, "the text path keeps the ligature");
        assert_eq!(shape_run_cells("لا").chars().count(), 2, "the grid keeps two cells");
    }
}
