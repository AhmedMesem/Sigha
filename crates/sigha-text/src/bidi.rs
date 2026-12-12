#[path = "bidi_data.rs"]
mod data;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    L, R, AL, EN, ES, ET, AN, CS, NSM, BN, B, S, WS, ON,
    LRE, LRO, RLE, RLO, PDF, LRI, RLI, FSI, PDI,
}
use Class::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bracket {
    None,
    Open(u32),
    Close(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Ltr,
    Rtl,
    Auto,
}

#[allow(clippy::indexing_slicing)]
pub fn class_of(c: char) -> Class {
    let cp = c as u32;
    if cp < 0x80 {
        
        return match c {
            '\u{0}'..='\u{8}' | '\u{E}'..='\u{1B}' | '\u{7F}' => BN,
            '\t' | '\u{B}' | '\u{1F}' => S,
            '\n' | '\r' | '\u{1C}'..='\u{1E}' => B,
            '\u{C}' | ' ' => WS,
            '0'..='9' => EN,
            '+' | '-' => ES,
            '#' | '$' | '%' => ET,
            ',' | '.' | '/' | ':' => CS,
            'A'..='Z' | 'a'..='z' => L,
            _ => ON,
        };
    }
    let t = data::CLASS_RANGES;
    match t.binary_search_by(|&(a, b, _)| {
        if cp < a {
            std::cmp::Ordering::Greater
        } else if cp > b {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) => t[i].2,
        Err(_) => L,
    }
}

#[allow(clippy::indexing_slicing)]
pub fn bracket_of(c: char) -> Bracket {
    let cp = c as u32;
    match data::BRACKETS.binary_search_by_key(&cp, |e| e.0) {
        Ok(i) => {
            let (_, pair, open) = data::BRACKETS[i];
            if open {
                Bracket::Open(canon_bracket(cp))
            } else {
                Bracket::Close(canon_bracket(pair))
            }
        }
        Err(_) => Bracket::None,
    }
}

fn canon_bracket(cp: u32) -> u32 {
    match cp {
        0x2329 => 0x3008,
        0x232A => 0x3009,
        x => x,
    }
}

#[allow(clippy::indexing_slicing)]
pub fn mirror(c: char) -> Option<char> {
    let cp = c as u32;
    data::MIRROR
        .binary_search_by_key(&cp, |e| e.0)
        .ok()
        .and_then(|i| char::from_u32(data::MIRROR[i].1))
}

fn is_removed(c: Class) -> bool {
    matches!(c, LRE | RLE | LRO | RLO | PDF | BN)
}
fn is_isolate_init(c: Class) -> bool {
    matches!(c, LRI | RLI | FSI)
}
fn is_ni(c: Class) -> bool {
    matches!(c, B | S | WS | ON | FSI | LRI | RLI | PDI)
}

const MAX_DEPTH: usize = 125;

pub struct Resolved {
    pub para_level: u8,
    
    pub levels: Vec<Option<u8>>,
}

#[allow(clippy::indexing_slicing)]
fn match_isolates(cls: &[Class]) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let n = cls.len();
    let mut pdi_of = vec![None; n];
    let mut init_of = vec![None; n];
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..n {
        if is_isolate_init(cls[i]) {
            stack.push(i);
        } else if cls[i] == PDI
            && let Some(s) = stack.pop() {
                pdi_of[s] = Some(i);
                init_of[i] = Some(s);
            }
    }
    (pdi_of, init_of)
}

#[allow(clippy::indexing_slicing)]
fn first_strong(cls: &[Class], pdi_of: &[Option<usize>], start: usize, end: usize) -> Option<u8> {
    debug_assert!(end <= cls.len() && end <= pdi_of.len());
    let mut i = start;
    while i < end {
        match cls[i] {
            L => return Some(0),
            R | AL => return Some(1),
            LRI | RLI | FSI => {
                let p = pdi_of[i]?;
                i = p
            },
            _ => {}
        }
        i += 1;
    }
    None
}

/// The direction P2 and P3 give a paragraph: the first strong character decides,
/// and a paragraph with no strong character is Ltr.
///
/// This is the same decision `resolve` makes when it is handed `Dir::Auto`; it is
/// exposed so a caller that only needs the direction can ask for it instead of
/// running the whole algorithm - or, which is what the window did, counting
/// characters and comparing the totals.
#[allow(clippy::indexing_slicing)]
pub fn paragraph_dir(text: &str) -> Dir {
    strong_dir(text).unwrap_or(Dir::Ltr)
}

/// P2's answer, or `None` when the paragraph has none: a run of numbers,
/// punctuation and spaces has no strong character, and a caller that is
/// deciding something larger than one paragraph - which way a whole document
/// runs, say - has to be able to tell "this paragraph is left to right" from
/// "this paragraph did not say".
#[allow(clippy::indexing_slicing)]
pub fn strong_dir(text: &str) -> Option<Dir> {
    let cls: Vec<Class> = text.chars().map(class_of).collect();
    let (pdi_of, _) = match_isolates(&cls);
    match first_strong(&cls, &pdi_of, 0, cls.len()) {
        Some(1) => Some(Dir::Rtl),
        Some(_) => Some(Dir::Ltr),
        None => None,
    }
}

#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
pub fn resolve(cls: &[Class], br: &[Bracket], dir: Dir) -> Resolved {
    debug_assert_eq!(br.len(), cls.len(), "resolve: one bracket per class");
    let n = cls.len();
    let (pdi_of, init_of) = match_isolates(cls);
    let para = match dir {
        Dir::Ltr => 0,
        Dir::Rtl => 1,
        Dir::Auto => first_strong(cls, &pdi_of, 0, n).unwrap_or(0),
    };

    let mut cur: Vec<Class> = cls.to_vec(); 
    let mut lvl: Vec<u8> = vec![para; n];
    #[derive(Clone, Copy)]
    struct St {
        level: u8,
        ovr: Option<Class>,
        iso: bool,
    }
    // The stack is never empty. The frame below is the paragraph's own state: it
    // is pushed here, the unconditional pop further down is guarded by
    // `stack.len() >= 2`, and the other pops stop at an iso frame that was
    // pushed above it. That is the rule the reads below each rely on: seven of
    // `stack.last()` and two of `seq.last()`, nine in all, counted with
    // `git grep -c 'stack\.last()\.unwrap()' 02c61ec -- '*.rs'` and the same
    // command for `seq`. It was written down nowhere. Naming the frame makes the
    // reads total instead of nine separate bets on the same unwritten habit.
    let base = St { level: para, ovr: None, iso: false };
    let mut stack: Vec<St> = Vec::with_capacity(MAX_DEPTH + 2);
    stack.push(base);
    let (mut ov_iso, mut ov_emb, mut valid_iso) = (0usize, 0usize, 0usize);
    let next_level = |l: u8, rtl: bool| -> u8 {
        if rtl {
            (l + 1) | 1
        } else {
            (l + 2) & !1
        }
    };
    for i in 0..n {
        let c = cls[i];
        match c {
            RLE | LRE | RLO | LRO => {
                let top = stack.last().copied().unwrap_or(base);
                lvl[i] = top.level;
                let nl = next_level(top.level, matches!(c, RLE | RLO));
                if (nl as usize) <= MAX_DEPTH && ov_iso == 0 && ov_emb == 0 {
                    let ovr = match c {
                        RLO => Some(R),
                        LRO => Some(L),
                        _ => { sigha_base::law!(catchall); None },
                    };
                    stack.push(St { level: nl, ovr, iso: false });
                } else if ov_iso == 0 {
                    ov_emb += 1;
                }
            }
            RLI | LRI | FSI => {
                let top = stack.last().copied().unwrap_or(base);
                lvl[i] = top.level;
                if let Some(o) = top.ovr {
                    cur[i] = o;
                }
                let rtl = match c {
                    RLI => true,
                    LRI => false,
                    _ => {
                        let end = pdi_of[i].unwrap_or(n);
                        first_strong(cls, &pdi_of, i + 1, end) == Some(1)
                    }
                };
                let nl = next_level(top.level, rtl);
                if (nl as usize) <= MAX_DEPTH && ov_iso == 0 && ov_emb == 0 {
                    valid_iso += 1;
                    stack.push(St { level: nl, ovr: None, iso: true });
                } else {
                    ov_iso += 1;
                }
            }
            PDI => {
                if ov_iso > 0 {
                    ov_iso -= 1;
                } else if valid_iso > 0 {
                    ov_emb = 0;
                    while !stack.last().copied().unwrap_or(base).iso {
                        stack.pop();
                    }
                    stack.pop();
                    valid_iso -= 1;
                }
                let top = stack.last().copied().unwrap_or(base);
                lvl[i] = top.level;
                if let Some(o) = top.ovr {
                    cur[i] = o;
                }
            }
            PDF => {
                let top = stack.last().copied().unwrap_or(base);
                lvl[i] = top.level;
                if ov_iso > 0 {
                } else if ov_emb > 0 {
                    ov_emb -= 1;
                } else if !top.iso && stack.len() >= 2 {
                    stack.pop();
                }
            }
            B => lvl[i] = para,
            BN => lvl[i] = stack.last().copied().unwrap_or(base).level,
            _ => {
                let top = stack.last().copied().unwrap_or(base);
                lvl[i] = top.level;
                if let Some(o) = top.ovr {
                    cur[i] = o;
                }
            }
        }
    }

    let kept: Vec<usize> = (0..n).filter(|&i| !is_removed(cls[i])).collect();
    
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut s = 0;
    for k in 1..=kept.len() {
        if k == kept.len() || lvl[kept[k]] != lvl[kept[s]] {
            if k > s {
                runs.push((s, k));
            }
            s = k;
        }
    }
    let mut run_starting_at = vec![usize::MAX; n]; 
    for (ri, &(a, _)) in runs.iter().enumerate() {
        run_starting_at[kept[a]] = ri;
    }
    
    let mut kpos = vec![usize::MAX; n];
    for (k, &i) in kept.iter().enumerate() {
        kpos[i] = k;
    }

    let mut out_level: Vec<Option<u8>> = vec![None; n];
    for (ri, &(a, b)) in runs.iter().enumerate() {
        let first = kept[a];
        if cls[first] == PDI && init_of[first].is_some() {
            continue; 
        }
        
        let mut seq: Vec<usize> = Vec::new(); 
        let mut r = ri;
        loop {
            let (ra, rb) = runs[r];
            seq.extend(kept[ra..rb].iter().copied());
            let last = seq.last().copied().unwrap_or(first);
            if is_isolate_init(cls[last])
                && let Some(p) = pdi_of[last]
                    && run_starting_at[p] != usize::MAX && kpos[last] + 1 == rb {
                        r = run_starting_at[p];
                        continue;
                    }
            break;
        }
        let _ = b;
        let level = lvl[seq[0]];
        let before = if kpos[seq[0]] == 0 { para } else { lvl[kept[kpos[seq[0]] - 1]] };
        let last = seq.last().copied().unwrap_or(first);
        let after = if is_isolate_init(cls[last]) || kpos[last] + 1 >= kept.len() {
            para
        } else {
            lvl[kept[kpos[last] + 1]]
        };
        let sos = if level.max(before) & 1 == 1 { R } else { L };
        let eos = if level.max(after) & 1 == 1 { R } else { L };
        resolve_sequence(&seq, cls, &mut cur, br, level, sos, eos);
        for &i in &seq {
            
            let c = cur[i];
            let l = if level & 1 == 0 {
                match c {
                    R => level + 1,
                    AN | EN => level + 2,
                    _ => level,
                }
            } else {
                match c {
                    L | EN | AN => level + 1,
                    _ => level,
                }
            };
            out_level[i] = Some(l);
        }
    }

    let mut trailing = true;
    for i in (0..n).rev() {
        let c = cls[i];
        if c == B || c == S {
            out_level[i] = Some(para);
            trailing = true;
        } else if matches!(c, WS | FSI | LRI | RLI | PDI) {
            if trailing {
                out_level[i] = Some(para);
            }
        } else if is_removed(c) {
            
        } else {
            trailing = false;
        }
    }
    Resolved { para_level: para, levels: out_level }
}

#[allow(clippy::indexing_slicing)]
fn resolve_sequence(
    seq: &[usize],
    orig: &[Class],
    cur: &mut [Class],
    br: &[Bracket],
    level: u8,
    sos: Class,
    eos: Class,
) {
    debug_assert!(seq.iter().all(|&i| i < cur.len() && i < br.len()));
    let m = seq.len();
    let mut t: Vec<Class> = seq.iter().map(|&i| cur[i]).collect();
    let was_nsm: Vec<bool> = t.iter().map(|&c| c == NSM).collect();

    for k in 0..m {
        if t[k] == NSM {
            t[k] = if k == 0 {
                sos
            } else if is_isolate_init(t[k - 1]) || t[k - 1] == PDI {
                ON
            } else {
                t[k - 1]
            };
        }
    }
    
    let mut last_strong = sos;
    for c in t.iter_mut().take(m) {
        match *c {
            L | R | AL => last_strong = *c,
            EN if last_strong == AL => *c = AN,
            _ => {}
        }
    }
    for c in t.iter_mut() {
        if *c == AL {
            *c = R;
        }
    }
    
    for k in 1..m.saturating_sub(1) {
        let (p, n) = (t[k - 1], t[k + 1]);
        if t[k] == ES && p == EN && n == EN {
            t[k] = EN;
        } else if t[k] == CS && p == n && (p == EN || p == AN) {
            t[k] = p;
        }
    }
    
    let mut k = 0;
    while k < m {
        if t[k] == ET {
            let s = k;
            while k < m && t[k] == ET {
                k += 1;
            }
            let adj = (s > 0 && t[s - 1] == EN) || (k < m && t[k] == EN);
            if adj {
                t[s..k].fill(EN);
            }
        } else {
            k += 1;
        }
    }
    
    for c in t.iter_mut() {
        if matches!(*c, ES | ET | CS) {
            *c = ON;
        }
    }
    
    let mut last_strong = sos;
    for c in t.iter_mut().take(m) {
        match *c {
            L | R => last_strong = *c,
            EN if last_strong == L => *c = L,
            _ => {}
        }
    }

    let e = if level & 1 == 1 { R } else { L };
    let strong_of = |c: Class| -> Option<Class> {
        match c {
            L => Some(L),
            R | EN | AN => Some(R),
            _ => None,
        }
    };
    
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    {
        let mut stack: Vec<(u32, usize)> = Vec::new();
        'outer: for k in 0..m {
            if t[k] != ON {
                continue;
            }
            match br[seq[k]] {
                Bracket::Open(id) => {
                    if stack.len() >= 63 {
                        break 'outer;
                    }
                    stack.push((id, k));
                }
                Bracket::Close(id) => {
                    for si in (0..stack.len()).rev() {
                        if stack[si].0 == id {
                            pairs.push((stack[si].1, k));
                            stack.truncate(si);
                            break;
                        }
                    }
                }
                Bracket::None => {}
            }
        }
        pairs.sort();
    }
    for &(o, c) in &pairs {
        let mut found_e = false;
        let mut found_opp = false;
        for &cell in &t[o + 1..c] {
            if let Some(s) = strong_of(cell) {
                if s == e {
                    found_e = true;
                    break;
                }
                found_opp = true;
            }
        }
        let set = if found_e {
            Some(e)
        } else if found_opp {
            let mut ctx = sos;
            for k in (0..o).rev() {
                if let Some(s) = strong_of(t[k]) {
                    ctx = s;
                    break;
                }
            }
            Some(if ctx != e { ctx } else { e })
        } else {
            None
        };
        if let Some(d) = set {
            for &b in &[o, c] {
                t[b] = d;
                let mut k = b + 1;
                while k < m && was_nsm[k] {
                    t[k] = d;
                    k += 1;
                }
            }
        }
    }

    let mut k = 0;
    while k < m {
        if is_ni(t[k]) {
            let s = k;
            while k < m && is_ni(t[k]) {
                k += 1;
            }
            let side = |c: Class| match c {
                L => L,
                _ => R, 
            };
            let lead = if s == 0 { sos } else { side(t[s - 1]) };
            let trail = if k == m { eos } else { side(t[k]) };
            let d = if lead == trail { lead } else { e };
            t[s..k].fill(d);
        } else {
            k += 1;
        }
    }
    let _ = orig;
    for (j, &i) in seq.iter().enumerate() {
        cur[i] = t[j];
    }
}

#[allow(clippy::indexing_slicing)]
pub fn reorder(levels: &[Option<u8>]) -> Vec<usize> {
    
    let mut slots: Vec<(usize, u8)> = (0..levels.len())
        .filter_map(|i| levels[i].map(|l| (i, l)))
        .collect();
    let max = slots.iter().map(|s| s.1).max().unwrap_or(0);
    let min_odd = slots.iter().map(|s| s.1).filter(|l| l & 1 == 1).min();
    let Some(min_odd) = min_odd else {
        return slots.into_iter().map(|s| s.0).collect();
    };
    let mut l = max;
    while l >= min_odd {
        let mut i = 0;
        while i < slots.len() {
            if slots[i].1 >= l {
                let s = i;
                while i < slots.len() && slots[i].1 >= l {
                    i += 1;
                }
                slots[s..i].reverse();
            } else {
                i += 1;
            }
        }
        if l == 0 {
            break;
        }
        l -= 1;
    }
    slots.into_iter().map(|s| s.0).collect()
}

#[allow(clippy::indexing_slicing)]
pub fn resolve_str(text: &str, dir: Dir) -> Vec<(std::ops::Range<usize>, Resolved)> {
    let chars: Vec<char> = text.chars().collect();
    let cls: Vec<Class> = chars.iter().map(|&c| class_of(c)).collect();
    let br: Vec<Bracket> = chars.iter().map(|&c| bracket_of(c)).collect();
    let mut out = Vec::new();
    let mut s = 0;
    for i in 0..chars.len() {
        if cls[i] == B || i + 1 == chars.len() {
            out.push((s..i + 1, resolve(&cls[s..i + 1], &br[s..i + 1], dir)));
            s = i + 1;
        }
    }
    out
}

pub fn visual_runs(text: &str) -> Vec<(bool, String)> {
    visual_runs_dir(text, Dir::Auto)
}

#[allow(clippy::indexing_slicing)]
pub fn visual_runs_dir(text: &str, dir: Dir) -> Vec<(bool, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut res: Vec<(bool, String)> = Vec::new();
    for (range, r) in resolve_str(text, dir) {
        debug_assert!(range.start <= range.end && range.end <= chars.len());
        debug_assert_eq!(
            r.levels.len(),
            range.len(),
            "one level per character of the range"
        );
        
        let mut prev = r.para_level;
        let lv: Vec<u8> = r
            .levels
            .iter()
            .map(|l| {
                if let Some(l) = l {
                    prev = *l;
                }
                prev
            })
            .collect();
        let mut lv = lv;
        merge_numeric_islands(&chars[range.clone()], &mut lv, 0, range.len(), r.para_level);
        
        let mut runs: Vec<(u8, String)> = Vec::new();
        for (k, &c) in chars[range.clone()].iter().enumerate() {
            match runs.last_mut() {
                Some((l, s)) if *l == lv[k] => s.push(c),
                _ => runs.push((lv[k], c.to_string())),
            }
        }

fn is_num(c: char) -> bool {
    matches!(c, '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn is_num_sep(c: char) -> bool {
    matches!(c, ' ' | '\u{00A0}' | ',' | '.' | ':' | '/' | '-' | '\u{066B}' | '\u{066C}' | '\u{060C}')
}

#[allow(clippy::indexing_slicing)]
fn merge_numeric_islands(chars: &[char], lv: &mut [u8], from: usize, to: usize, para: u8) {
    debug_assert!(to <= chars.len() && to <= lv.len(), "merge_numeric_islands: to past an input");
    
    // a number inside a right to left paragraph sits one level above it, and
    // inside a left to right paragraph two levels above it, so the run it forms
    // is lifted out of the surrounding text instead of being folded into it:
    // folding it in leaves the space that separates it from the arabic run on
    // the wrong side, where it is drawn as a gap at the far edge of the line
    // instead of between the number and the word.
    let base = if para & 1 == 1 {
        para.saturating_add(1)
    } else {
        para.saturating_add(2)
    };
    let mut i = from;
    while i < to {
        // the island is the digits and the separators between them. A sign in
        // front of the number is not one of them: it keeps the level the
        // resolver gave it, which is the paragraph's, so it is drawn on the
        // side it was written on instead of being carried to the number's
        // other end with the number's run.
        let start = if is_num(chars[i]) {
            i
        } else {
            i += 1;
            continue;
        };
        let mut j = start;
        let mut digits = 0;
        loop {
            if j < to && is_num(chars[j]) {
                digits += 1;
                j += 1;
            } else if j + 1 < to && is_num_sep(chars[j]) && is_num(chars[j + 1]) {
                j += 1;
            } else {
                break;
            }
        }
        if digits >= 2 {
            lv[start..j].fill(base);
        }
        i = j.max(i + 1);
    }
}

        let levels: Vec<Option<u8>> = runs.iter().map(|r| Some(r.0)).collect();
        for i in reorder(&levels) {
            debug_assert!(i < runs.len());
            let (l, s) = &runs[i];
            res.push((l & 1 == 1, s.clone()));
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every code point the class table covers, against `script::is_rtl`. The
    /// point of the test is that there is one table and one answer: a script
    /// added to Unicode arrives here with no edit to a hand-written list, and a
    /// script missing from `is_rtl` is a range in this table that disagrees.
    #[test]
    fn is_rtl_agrees_with_the_bidi_class_for_every_range() {
        let mut checked = 0;
        for &(a, b, class) in data::CLASS_RANGES {
            let want = matches!(class, R | AL);
            for cp in a..=b {
                let Some(c) = char::from_u32(cp) else { continue };
                assert_eq!(
                    crate::script::is_rtl(c),
                    want,
                    "U+{cp:04X} is class {class:?} and is_rtl says {}",
                    crate::script::is_rtl(c)
                );
                checked += 1;
            }
        }
        assert!(checked > 18_000, "the table was walked: {checked} code points");
    }

    /// The direction of a paragraph is P2's first strong character, and the
    /// right-hand column is what the bidi algorithm says, which is what the
    /// letters of the same paragraph are already ordered by.
    #[test]
    fn a_paragraphs_direction_is_its_first_strong_character() {
        let cases: [(&str, Dir); 8] = [
            ("שלום עולם", Dir::Rtl),
            ("שלום 123", Dir::Rtl),
            ("مرحبا hello world", Dir::Rtl),
            ("hello مرحبا", Dir::Ltr),
            ("تقرير final report 2026.pdf", Dir::Rtl),
            ("مرحبا بالعالم", Dir::Rtl),
            ("السلام عليكم ورحمة الله", Dir::Rtl),
            ("123 456", Dir::Ltr),
        ];
        for (text, want) in cases {
            assert_eq!(paragraph_dir(text), want, "{text:?}");
        }
        // Two questions, two names. `has_rtl` says whether the string holds a
        // right-to-left character at all - the run question, the face question -
        // and `line_rtl` is P2's answer for a line or a paragraph. The single
        // count that used to answer both disagreed with P2 on three of these
        // and put them on the wrong side.
        for text in [
            "\u{645}\u{631}\u{62d}\u{628}\u{627} hello world",
            "hello \u{645}\u{631}\u{62d}\u{628}\u{627}",
            "\u{62a}\u{642}\u{631}\u{64a}\u{631} final report 2026.pdf",
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
        ] {
            assert!(
                crate::script::has_rtl(text),
                "{text:?} holds a right to left character"
            );
            assert_eq!(
                crate::script::line_rtl(text),
                matches!(paragraph_dir(text), Dir::Rtl),
                "{text:?}: the line question and P2 disagree"
            );
        }
    }

    fn runs(text: &str, dir: Dir) -> Vec<(bool, String)> {
        visual_runs_dir(text, dir)
            .into_iter()
            .filter(|(_, s)| !s.is_empty())
            .collect()
    }

    #[test]
    fn a_space_between_an_arabic_run_and_a_following_number_stays_between_them() {
        let text = "\u{0627}\u{0644}\u{0641}\u{0627}\u{062a}\u{0648}\u{0631}\u{0629} 2026.pdf";
        let got = runs(text, Dir::Ltr);
        assert_eq!(
            got,
            vec![
                (false, "2026".to_string()),
                (true, "\u{0627}\u{0644}\u{0641}\u{0627}\u{062a}\u{0648}\u{0631}\u{0629} ".to_string()),
                (false, ".pdf".to_string()),
            ],
            "the number comes first in a left to right paragraph, and the arabic run keeps its \
             trailing space so the space is drawn between the two"
        );
    }

    // The sign in front of a number keeps the level the resolver gave it, so
    // it stays with the arabic run and is drawn on the side it was written.
    // Carried into the number's own run it is drawn at the far end of that
    // run instead, which puts a plus after the digits.
    #[test]
    fn a_sign_in_front_of_a_number_stays_out_of_the_number_run() {
        let got = runs("اتصل على +201000000000 اليوم.", Dir::Auto);
        assert_eq!(
            got,
            vec![
                (true, " اليوم.".to_string()),
                (false, "201000000000".to_string()),
                (true, "اتصل على +".to_string()),
            ]
        );
    }

    #[test]
    fn the_same_name_in_a_right_to_left_paragraph_keeps_the_space_too() {
        let text = "\u{0627}\u{0644}\u{0641}\u{0627}\u{062a}\u{0648}\u{0631}\u{0629} 2026.pdf";
        let got = runs(text, Dir::Rtl);
        assert_eq!(
            got,
            vec![
                (false, "pdf".to_string()),
                (true, ".".to_string()),
                (false, "2026".to_string()),
                (true, "\u{0627}\u{0644}\u{0641}\u{0627}\u{062a}\u{0648}\u{0631}\u{0629} ".to_string()),
            ]
        );
    }
}
