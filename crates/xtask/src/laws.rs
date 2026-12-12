//! `laws`: the named-site lists the gate holds by name.
//!
//! A counter lets a new site in when an old one leaves. A named list does not:
//! every site is written down in `gates/laws/*.txt`, and the check compares the
//! tree against the file in both directions. A site that appears and is not in
//! the list fails, and a listed site that is no longer in the tree also fails,
//! because a list that keeps a dead entry stops being a record of the tree.
//!
//! Three lists are wired into the gate, each one the shape the laws audit found
//! mechanically decidable:
//!
//! - `castwrite`: a narrowing `as` in a writer, where the field width is the
//!   writer's contract and the row either checks it or does not.
//! - `catchall`: a `match` on an enum with more than two variants whose `_` arm
//!   answers `Ok(..)` or `None` without naming what it skipped.
//! - `kinds`: a row of the format registry that its own bytes cannot name, or an
//!   extension that leads nowhere or leads to two rows.
//!
//! The third shape the audit named, an arm whose body does nothing, is not here
//! on purpose: its rule cannot tell "not mine to handle" from "cannot happen",
//! and a law that fails on a correct arm gets deleted in its first week. It
//! stays a documented list for review.
//!
//! The extractors are a port of `laws_list.py`, which cut the two lists. The
//! port and the Python agree site for site on the tree the lists were cut on;
//! that agreement is the only reason either can be trusted as a spec.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The widths the cast rule needs. usize and isize are 64 here, and the counts
/// are about a narrowing in a field the format fixes, which never turns on the
/// host's pointer width.
const PRIM: [(&str, u32); 12] = [
    ("u8", 8), ("i8", 8), ("u16", 16), ("i16", 16), ("u32", 32), ("i32", 32),
    ("u64", 64), ("i64", 64), ("u128", 128), ("i128", 128), ("usize", 64), ("isize", 64),
];

const WRITE_MARKERS: [&str; 9] = [
    "extend_from_slice", "out.push", "write_all", "to_be_bytes",
    "to_le_bytes", "copy_from_slice", "put_u8", "put_u16", "put_u32",
];
const WRITER_FILES: [&str; 4] = ["_write.rs", "_mux.rs", "/enc/", "write.rs"];
const OK_BODY: [&str; 6] = ["Ok(", "Some(", "None", "return Ok(", "return None", "Ok::<"];
const ERROR_BODY: [&str; 6] = ["Err(", "panic!", "return Err(", "unreachable!", "todo!", "unimplemented!"];

fn width(t: &str) -> Option<u32> {
    PRIM.iter().find(|(n, _)| *n == t).map(|(_, w)| *w)
}

#[derive(Clone, Debug)]
struct Tok {
    kind: u8, // 0 ident, 1 number, 2 operator
    text: String,
    line: usize,
}

#[derive(Clone, Debug)]
struct Arm {
    pat: String,
    body: String,
}

/// A site, as the list holds it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    pub file: String,
    pub line: usize,
    /// What counts as a site is the law's question, and there is no global
    /// answer: `castwrite` is about a narrowing, and a narrowing in an
    /// initialization (`let (w, h) = (src.width as i32, ...)`) or in a boundary
    /// condition (`if px as i32 + 16 <= w`) is the very thing it names, so both
    /// are sites. `halfmb` is about write ordering, so an initialization is not
    /// a site: it sits before the call by construction and would satisfy the
    /// ordering check without a value ever being computed. One global notion of
    /// "the site" produced both bugs, which is why this note is here and not in
    /// the extractor.
    /// A name for the site that survives the lines moving, when the law is
    /// about a shape rather than a place. Empty means the line number is the
    /// site, which is what the two line-list laws want.
    pub label: String,
    /// Whether the site carries the declaration its law asks for at the site.
    /// Only `catchall` is declared in the code today; a list in a file is its
    /// own record and leaves this false.
    pub declared: bool,
    /// How many arms at this site the declaration has to cover. A `match` can
    /// carry more than one `_` arm, and the list held that match as one row;
    /// the declarations are one per arm, so this is the number they are counted
    /// against.
    pub arms: usize,
}

impl Site {
    pub fn key(&self) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        format!("{}:{}", self.file, self.line)
    }
}

/// One list's result: how many sites the tree has, and how the list disagrees.
pub struct LawResult {
    pub name: &'static str,
    pub checked: usize,
    pub new: Vec<String>,
    pub dead: Vec<String>,
    /// Entries that say no test drives them yet: a row somebody looked at and
    /// recorded as having no witness.
    pub unwitnessed: usize,
    /// Rows with no second column at all: nobody has looked at them. Counted
    /// apart from `unwitnessed` on purpose - "examined and found no witness" and
    /// "never examined" are different facts, and a metric that adds them is the
    /// same mistake as stamping `none: unrecorded` on a row nobody opened.
    pub unrecorded: usize,
    /// Entries that say no test can drive them.
    pub untestable: usize,
    /// Entries that say the number is not a limit on input at all.
    /// Keys that appear more than once: in the tree, or in the list. A set
    /// comparison cannot see a duplicate, so a row written twice - or two sites
    /// the list folds into one - was invisible and the gate stayed green.
    pub duplicates: Vec<String>,
    /// Rows whose key still exists but whose line is no longer the line the row
    /// was written for: the key `file:line` survives an edit above it, so the
    /// row can point at a different statement and the list stays green. Column
    /// two of the list holds the text of the line the row was written for.
    pub rebound: Vec<String>,
    /// Rows that carry no line text yet, so the class above cannot see them.
    pub rows_without_text: usize,
    /// The floor this list is held to, and what the tree gave, when the tree
    /// gave less. A collector that stops matching reads zero sites and used to
    /// pass: halfmb sits at zero honestly, and every other list is a number that
    /// can only be explained if it is still counting.
    pub below_floor: Option<(usize, usize)>,
    /// Counts that may only go down: the number, and the pin it must not pass.
    /// Printed numbers nobody watches are the same defect as a guard nobody
    /// runs.
    pub ratchet: Vec<(&'static str, usize, usize)>,
    /// Rows whose second column is not one of the four a cast list accepts.
    /// A column with free text in it is a column nobody can count.
    pub bad_status: Vec<String>,
    /// Rows that claim a test and name one the tree does not have. A list that
    /// says "covered" and points at nothing is worse than an empty column.
    pub missing_tests: Vec<String>,
    /// Rows still keyed by a line instead of by a symbol. They are read, so a
    /// branch cut before the rewrite stays green, but the count may only go
    /// down: a new row that names a line is the defect this list is moving away
    /// from, and adding one is how the move stalls.
    pub legacy: usize,
}

/// The fewest sites each list may find on this tree, measured rather than
/// guessed. A list that drops below its floor has lost its eyes, and that is a
/// failure even when the list and the tree agree with each other.
///
/// `halfmb` is zero on purpose: the law is about the order of two statements in
/// one function and no function on this tree calls the helper after the state it
/// reads. Its collector is proved on a synthetic tree in `halfmb_tests`, which is
/// what separates an honest zero from a collector that stopped matching.
const LAW_FLOOR: &[(&str, usize)] = &[
    ("castwrite", 174),
    ("catchall", 116),
    ("halfmb", 0),
    ("kinds", 1),
    ("lzw", 3),
    ("limits", 581),
    ("limits-shared", 71),
    ("readers", 60),
];

fn floor_of(name: &str) -> usize {
    LAW_FLOOR.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).unwrap_or(0)
}

/// The numbers each list may not grow past: what it says today, with the pin
/// written next to it. Moving a number down is a repair; moving one up is a
/// decision that has to be written here.
const LAW_RATCHET: &[(&str, usize)] = &[
    // The limits list's status column moved to `limits-classes.txt` on 12
    // December, and its three pins came with it. 494 is the tree today: 606
    // sites, 112 of them classified. It replaces the 549 that counted the same
    // thing from inside `limits.txt`.
    // 495 and not 494: main added one limit site in the TIFF pin (606 -> 607),
    // and a site nobody has classified is what this counts. The pin follows the
    // site count, and nothing else moves it up.
    ("limits-classes:sites with no class", 495),
    ("readers:with no recorded foreign fixture", 50),
    ("limits-shared:consts written twice", 1),
    // Two rows name a guard the walk cannot see: the `pdf.rs` object map's
    // limit, which is compared inside `ObjectMap::write`, and the `webp` add,
    // which is a `let` with a saturating add. Lower this when the walk learns
    // to read one of them; it never goes up.
    ("limits-classes:off the walk", 2),
];

/// The rows each list may still key by a line: what it holds today. The number
/// is a ratchet and only goes down, so a new row has to name the symbol.
const LAW_LEGACY: &[(&str, usize)] = &[("castwrite", 175), ("lzw", 3)];

fn legacy_pin_of(name: &str) -> usize {
    LAW_LEGACY.iter().find(|(n, _)| *n == name).map(|(_, p)| *p).unwrap_or(0)
}

fn ratchet_of(name: &str, key: &str, now: usize) -> Option<(&'static str, usize, usize)> {
    let want = format!("{name}:{key}");
    LAW_RATCHET
        .iter()
        .find(|(n, _)| *n == want)
        .map(|(n, pin)| (*n, now, *pin))
}

/// The keys that appear more than once, with their count.
fn duplicates_of(keys: &[String]) -> Vec<String> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for k in keys {
        *counts.entry(k.as_str()).or_insert(0) += 1;
    }
    let mut out: Vec<String> = counts
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(k, n)| format!("{k} (x{n})"))
        .collect();
    out.sort();
    out
}

/// The name of the function a line sits inside, by indentation: the nearest
/// `fn` above it on a line of its own that is less indented than the line
/// itself. `None` when the line is not inside a function, which is the case a
/// symbol cannot name - it is reported, not guessed.
pub(crate) fn enclosing_fn(src: &str, line: usize) -> Option<String> {
    let lines: Vec<&str> = src.split('\n').collect();
    let at = lines.get(line.checked_sub(1)?)?;
    let indent = at.len() - at.trim_start().len();
    for i in (0..line - 1).rev() {
        let l = lines[i];
        if l.len() - l.trim_start().len() >= indent {
            continue;
        }
        let Some(pos) = l.find("fn ") else { continue };
        let name: String = l[pos + 3..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// The key a site is written down under: `path::fn` and the code on the line,
/// so a rebase that moves the line does not move the row. The function name is
/// what survives the move; the code is what changes when the site itself does,
/// which is the change a row is there to raise. An empty key means the site is
/// not inside a function and falls back to `file:line`.
fn symbol_key(rel: &str, fn_name: Option<&str>, line_text: &str) -> String {
    match fn_name {
        Some(f) => format!("{rel}::{f} | {}", line_text.trim()),
        None => String::new(),
    }
}

/// Number the sites that carry the same key: two `_` arms in one match, two
/// identical casts on two lines. A set comparison cannot tell one from two, and
/// identical keys mean identical sites, so which one is `#2` does not matter -
/// losing one still leaves the list short by one, which is the failure the row
/// was there to raise.
fn number_repeats(sites: &mut [Site]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for s in sites.iter_mut() {
        if s.label.is_empty() {
            continue;
        }
        let n = seen.entry(s.label.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            s.label = format!("{} #{}", s.label, n);
        }
    }
}

/// A row keyed by a line: `path.rs:1234` and nothing else.
fn is_line_key(key: &str) -> bool {
    match key.rsplit_once(':') {
        Some((path, n)) => {
            path.ends_with(".rs") && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

/// The key of the site the tree has on the line an old row names.
fn resolve_line_key(key: &str, now: &[Site]) -> Option<String> {
    let (path, n) = key.rsplit_once(':')?;
    let n: usize = n.parse().ok()?;
    now.iter().find(|s| s.file == path && s.line == n).map(|s| s.key())
}

impl LawResult {
    fn ok(&self) -> bool {
        self.new.is_empty()
            && self.dead.is_empty()
            && self.duplicates.is_empty()
            && self.rebound.is_empty()
            && self.below_floor.is_none()
            && self.bad_status.is_empty()
            && self.missing_tests.is_empty()
            && self.legacy <= legacy_pin_of(self.name)
            && self.ratchet.iter().all(|(_, now, pin)| now <= pin)
    }
}

// ---------------------------------------------------------------- the scanner

/// Comments and string or character literals become spaces, so a `<<` inside a
/// doc comment is not a shift. Length is preserved, so line numbers survive.
pub fn blank(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = b.clone();
    let n = b.len();
    let mut i = 0;
    while i < n {
        let c = b[i];
        if c == '/' && i + 1 < n && b[i + 1] == '/' {
            while i < n && b[i] != '\n' {
                out[i] = ' ';
                i += 1;
            }
        } else if c == '/' && i + 1 < n && b[i + 1] == '*' {
            let mut j = i + 2;
            while j + 1 < n && !(b[j] == '*' && b[j + 1] == '/') {
                j += 1;
            }
            let end = if j + 1 < n { j + 2 } else { n };
            while i < end {
                if b[i] != '\n' {
                    out[i] = ' ';
                }
                i += 1;
            }
        } else if c == 'r' && i + 1 < n && (b[i + 1] == '"' || b[i + 1] == '#') {
            // r"..." or r#"..."#
            let mut h = i + 1;
            let mut hashes = 0;
            while h < n && b[h] == '#' {
                hashes += 1;
                h += 1;
            }
            if h < n && b[h] == '"' {
                let mut j = h + 1;
                loop {
                    if j >= n {
                        break;
                    }
                    if b[j] == '"' {
                        let mut k = j + 1;
                        let mut seen = 0;
                        while k < n && seen < hashes && b[k] == '#' {
                            seen += 1;
                            k += 1;
                        }
                        if seen == hashes {
                            j = k;
                            break;
                        }
                    }
                    j += 1;
                }
                while i < j.min(n) {
                    if b[i] != '\n' {
                        out[i] = ' ';
                    }
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else if c == '"' {
            let mut j = i + 1;
            while j < n {
                if b[j] == '\\' {
                    j += 2;
                    continue;
                }
                if b[j] == '"' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            while i < j.min(n) {
                if b[i] != '\n' {
                    out[i] = ' ';
                }
                i += 1;
            }
        } else if c == '\'' {
            // a char literal, not a lifetime
            if i + 2 < n && (b[i + 1] == '\\' || b[i + 2] == '\'') {
                let mut j = i + 1;
                if b[j] == '\\' {
                    j += 2;
                } else {
                    j += 1;
                }
                if j < n && b[j] == '\'' {
                    j += 1;
                }
                while i < j.min(n) {
                    if b[i] != '\n' {
                        out[i] = ' ';
                    }
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn tokenize(code: &str) -> Vec<Tok> {
    let b: Vec<char> = code.chars().collect();
    let n = b.len();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while i < n {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            let hex = c == '0' && i + 1 < n && (b[i + 1] == 'x' || b[i + 1] == 'X');
            let bin = c == '0' && i + 1 < n && (b[i + 1] == 'b' || b[i + 1] == 'B');
            if hex || bin {
                i += 2;
                while i < n && (b[i].is_ascii_alphanumeric() || b[i] == '_') {
                    i += 1;
                }
            } else {
                while i < n && (b[i].is_ascii_digit() || b[i] == '_' || b[i] == '.') {
                    i += 1;
                }
                // a float exponent or a type suffix
                if i < n && (b[i] == 'e' || b[i] == 'E') {
                    i += 1;
                    if i < n && (b[i] == '+' || b[i] == '-') {
                        i += 1;
                    }
                }
                while i < n && b[i].is_ascii_alphanumeric() {
                    i += 1;
                }
            }
            out.push(Tok { kind: 1, text: b[start..i].iter().collect(), line });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < n && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            out.push(Tok { kind: 0, text: b[start..i].iter().collect(), line });
            continue;
        }
        let two: String = b[i..(i + 2).min(n)].iter().collect();
        let three: String = b[i..(i + 3).min(n)].iter().collect();
        let op = if ["<<=", ">>="].contains(&three.as_str()) {
            i += 3;
            three
        } else if ["<<", ">>", "&&", "||", "&=", "|=", "^=", "->", "=>", "::", "==", "!=", "<=", ">="].contains(&two.as_str()) {
            i += 2;
            two
        } else {
            i += 1;
            c.to_string()
        };
        out.push(Tok { kind: 2, text: op, line });
    }
    out
}

pub(crate) fn test_spans(src: &str) -> Vec<(usize, usize)> {
    // The scan reads the source with its comments and string contents blanked. A
    // comment that names the attribute is prose about the code, and read from the
    // raw source it opened a test module at the comment and closed it at the first
    // brace below, so every limit in between was skipped while the list went on
    // saying those sites were covered. `blank` keeps the newlines, so the line
    // numbers it produces are the ones the callers index with.
    let blanked = blank(src);
    let lines: Vec<&str> = blanked.split('\n').collect();
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if !l.contains("#[cfg(test)]") {
            continue;
        }
        let mut depth: i32 = 0;
        let mut opened = false;
        for (j, l2) in lines.iter().enumerate().skip(i) {
            depth += l2.matches('{').count() as i32 - l2.matches('}').count() as i32;
            if l2.contains('{') {
                opened = true;
            }
            if opened && depth <= 0 {
                out.push((i + 1, j + 1));
                break;
            }
        }
    }
    out
}

// ------------------------------------------------------------- the extractors

/// Every enum definition in the tree, by name, in walk order: (file, variants).
/// A name can be defined more than once - `Class` is in bidi.rs and in the draw
/// code - so the index keeps every definition and the match's own file breaks
/// the tie, the same way the Python does.
type EnumIndex = HashMap<String, Vec<(String, Vec<String>)>>;

fn enum_variants(toks: &[Tok]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let n = toks.len();
    for i in 0..n {
        if !(toks[i].kind == 0 && toks[i].text == "enum") || i + 2 >= n {
            continue;
        }
        if toks[i + 1].kind != 0 || toks[i + 2].text != "{" {
            continue;
        }
        let name = toks[i + 1].text.clone();
        let mut depth = 1i32;
        let mut paren = 0i32;
        let mut at_variant = true;
        let mut names: Vec<String> = Vec::new();
        let mut j = i + 3;
        while j < n && depth > 0 {
            let tx = toks[j].text.as_str();
            if tx == "{" {
                depth += 1;
            } else if tx == "}" {
                depth -= 1;
            } else if tx == "(" || tx == "[" {
                paren += 1;
            } else if tx == ")" || tx == "]" {
                paren -= 1;
            } else if depth == 1 && paren == 0 {
                if tx == "," {
                    at_variant = true;
                } else if at_variant && toks[j].kind == 0 && tx != "pub" && tx != "struct" {
                    names.push(tx.to_string());
                    at_variant = false;
                }
            }
            j += 1;
        }
        out.push((name, names));
    }
    out
}

fn arms(toks: &[Tok], lo: usize, hi: usize) -> Vec<Arm> {
    let mut out = Vec::new();
    let mut i = lo;
    while i < hi {
        let mut depth = 0i32;
        let mut pat = String::new();
        while i < hi {
            let tx = toks[i].text.as_str();
            if tx == "(" || tx == "[" || tx == "{" {
                depth += 1;
            } else if tx == ")" || tx == "]" || tx == "}" {
                depth -= 1;
            }
            if tx == "=>" && depth == 0 {
                break;
            }
            pat.push_str(tx);
            i += 1;
        }
        if i >= hi {
            break;
        }
        i += 1; // past =>
        let mut body = String::new();
        if i < hi && toks[i].text == "{" {
            depth = 0;
            while i < hi {
                body.push_str(&toks[i].text);
                if toks[i].text == "{" {
                    depth += 1;
                } else if toks[i].text == "}" {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
        } else {
            depth = 0;
            while i < hi {
                let tx = toks[i].text.as_str();
                if tx == "(" || tx == "[" || tx == "{" {
                    depth += 1;
                } else if tx == ")" || tx == "]" || tx == "}" {
                    depth -= 1;
                }
                if tx == "," && depth == 0 {
                    i += 1;
                    break;
                }
                body.push_str(tx);
                i += 1;
            }
        }
        out.push(Arm { pat: pat.trim().to_string(), body });
    }
    out
}

/// Every match block as (open brace index, close brace index, arms).
fn match_blocks(toks: &[Tok]) -> Vec<(usize, usize, Vec<Arm>)> {
    let mut out = Vec::new();
    let n = toks.len();
    for i in 0..n {
        if !(toks[i].kind == 0 && toks[i].text == "match") {
            continue;
        }
        let mut j = i + 1;
        let mut depth = 0i32;
        while j < n {
            let tx = toks[j].text.as_str();
            if tx == "(" || tx == "[" {
                depth += 1;
            } else if tx == ")" || tx == "]" {
                depth -= 1;
            } else if tx == "{" && depth == 0 {
                break;
            }
            j += 1;
        }
        if j >= n {
            continue;
        }
        let start = j;
        let mut depth = 0i32;
        let mut k = start;
        while k < n {
            if toks[k].text == "{" {
                depth += 1;
            } else if toks[k].text == "}" {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            k += 1;
        }
        if k >= n {
            continue;
        }
        let aa = arms(toks, start + 1, k);
        if !aa.is_empty() {
            out.push((start, k, aa));
        }
    }
    out
}

/// The enum name in an arm pattern: the last capitalised path segment before
/// the variant. `Node::El(e)` names `Node`, `crate::webp::Chunk::Other(tag)`
/// names `Chunk`, `super::Chunk::Vp8` names `Chunk`, and `Ok(Tok::Word(w))`
/// names `Tok`. Reading the text before the first `::` instead gives `Ok(Tok`,
/// `crate` and `super`, which is why every wrapped or module-qualified pattern
/// used to be invisible.
fn head_of(p: &str) -> Option<String> {
    if !p.contains("::") {
        return None;
    }
    let segs: Vec<&str> = p.split("::").collect();
    let mut found: Option<String> = None;
    for seg in segs.iter().take(segs.len().saturating_sub(1)) {
        let chars: Vec<char> = seg.trim().chars().collect();
        let mut start = chars.len();
        while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
            start -= 1;
        }
        if start == chars.len() {
            break;
        }
        let ident: String = chars[start..].iter().collect();
        if ident.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
            found = Some(ident);
        }
    }
    found
}

/// The variant name a pattern ends with, when it has a path at all:
/// `Class::RLO` and `Ok(Class::RLO(x))` both name `RLO`.
fn last_segment(patterns: &[&str]) -> Option<String> {
    for p in patterns {
        if let Some((_, rest)) = p.rsplit_once("::") {
            let v: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn enum_for_arm(
    patterns: &[&str],
    index: &EnumIndex,
    rel: &str,
) -> Option<(String, usize)> {
    let mut named: HashSet<String> = HashSet::new();
    let mut bare: HashSet<String> = HashSet::new();
    for p in patterns {
        if let Some(head) = head_of(p) {
            named.insert(head);
        } else if !p.contains("::") {
            let head: String = p
                .split(['(', '{'])
                .next()
                .unwrap_or("")
                .chars()
                .filter(|c| !"()& ".contains(*c))
                .collect();
            if !head.is_empty() && head != "_" && head.chars().next().map(|c| c.is_alphabetic()).unwrap_or(false) {
                bare.insert(head);
            }
        }
    }
    if named.len() == 1 {
        let name = named.iter().next().unwrap().clone();
        let defs = index.get(&name)?;
        if defs.is_empty() {
            return None;
        }
        if defs.len() == 1 {
            return Some((name, defs[0].1.len()));
        }
        let same: Vec<&(String, Vec<String>)> = defs.iter().filter(|d| d.0 == rel).collect();
        if same.len() == 1 {
            return Some((name, same[0].1.len()));
        }
        // Not in this file, so the file cannot break the tie. Prefer a
        // definition that actually carries the variant the pattern names, and
        // only then the first one: `Class` has five definitions in this tree and
        // the walk order decided which one a site was read against.
        let variant = last_segment(patterns);
        if let Some(d) = defs.iter().find(|d| {
            variant.as_ref().is_some_and(|v| d.1.iter().any(|x| x == v))
        }) {
            return Some((name, d.1.len()));
        }
        return Some((name, defs[0].1.len()));
    }
    if named.is_empty() && !bare.is_empty() {
        // The more-than-two rule is no longer the law's premise - the law names
        // every catch-all arm whose match names an enum, whatever its size. It
        // survives here, for disambiguation only: a bare set of variant names is
        // a name match against the whole tree, and a small enum shares its names
        // with half of it (Ok/Err, Some/None, Text/El), so a set that fits more
        // than one enum is not evidence of any of them.
        let fits = |d: &&(String, Vec<String>)| {
            d.1.len() > 2 && bare.iter().all(|b| d.1.iter().any(|v| v == b))
        };
        let mut hits: Vec<(String, usize)> = Vec::new();
        for (name, defs) in index.iter() {
            // Every definition of the name is a candidate, not only the first
            // one the walk reached: `Class` is defined five times here and only
            // one of those definitions carries RLO and LRO. Testing the first
            // definition alone made a site's visibility depend on where the
            // file holding the right definition sat in the walk order. The file
            // the arm is in breaks the tie, as it does for a named pattern.
            if let Some(d) = defs.iter().find(|d| d.0 == rel && fits(d)) {
                hits.push((name.clone(), d.1.len()));
            }
        }
        if hits.len() == 1 {
            return hits.pop();
        }
    }
    None
}

fn prim_of_type_text(t: &str) -> Option<&'static str> {
    if t.contains('[') || t.contains('<') {
        return None;
    }
    PRIM.iter().map(|(n, _)| n).find(|n| t == **n).copied()
}

fn num_suffix(t: &str) -> Option<&'static str> {
    PRIM.iter().map(|(n, _)| n).find(|n| t.ends_with(*n)).copied()
}

/// The width each struct field is declared with, for the casts that name one.
///
/// `sof.push(c.tbl as u8)` is a narrowing write whatever else the file says; the
/// width lives on `Comp.tbl`, and reading it off a `let ... as usize` somewhere
/// above meant that deleting that local deleted the site with it. A field name
/// declared with two different widths in one file is dropped rather than
/// guessed.
fn field_types(toks: &[Tok]) -> HashMap<String, &'static str> {
    let mut out: HashMap<String, &'static str> = HashMap::new();
    let n = toks.len();
    let mut i = 0;
    while i < n {
        if toks[i].kind != 0 || toks[i].text != "struct" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < n && toks[j].text != "{" && toks[j].text != ";" {
            j += 1;
        }
        if j < n && toks[j].text == "{" {
            let mut k = j + 1;
            while k + 2 < n && toks[k].text != "}" {
                if toks[k].kind == 0 && toks[k + 1].text == ":"
                    && let Some(p) = prim_of_type_text(&toks[k + 2].text) {
                        let name = toks[k].text.clone();
                        match out.get(&name) {
                            Some(old) if *old != p => {
                                // Two structs in one file can declare the same
                                // field name at different widths. Dropping the
                                // name lost a real narrowing cast in
                                // `jpeg_write.rs`, where one struct declares the
                                // field wide and another does not: the site went
                                // with it. The widest declaration wins, because a
                                // cast to a byte from a field that is wide
                                // anywhere is a narrowing cast somewhere.
                                if width(p).unwrap_or(0) > width(old).unwrap_or(0) {
                                    out.insert(name, p);
                                }
                            }
                            Some(_) => {}
                            None => {
                                out.insert(name, p);
                            }
                        }
                    }
                k += 1;
            }
        }
        i = j.max(i + 1);
    }
    out
}

fn name_types(toks: &[Tok]) -> HashMap<String, &'static str> {
    let mut env = HashMap::new();
    let n = toks.len();
    for i in 0..n {
        if toks[i].kind == 0 && toks[i].text == "let" {
            let mut j = i + 1;
            if j < n && toks[j].text == "mut" {
                j += 1;
            }
            if j + 1 < n && toks[j].kind == 0 {
                let name = toks[j].text.clone();
                if toks[j + 1].text == ":" && j + 2 < n {
                    if let Some(p) = prim_of_type_text(&toks[j + 2].text) {
                        env.insert(name, p);
                    }
                } else if toks[j + 1].text == "=" {
                    let mut k = j + 2;
                    while k < n && toks[k].text != ";" && toks[k].text != "}" {
                        if toks[k].text == "as"
                            && k + 1 < n
                            && let Some(p) = prim_of_type_text(&toks[k + 1].text)
                        {
                            env.insert(name.clone(), p);
                        }
                        k += 1;
                    }
                }
            }
        }
        if toks[i].kind == 0 && toks[i].text == "fn" {
            let mut j = i + 1;
            while j < n && toks[j].text != "(" {
                j += 1;
            }
            let mut depth = 0i32;
            while j < n {
                if toks[j].text == "(" {
                    depth += 1;
                } else if toks[j].text == ")" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                } else if toks[j].kind == 0
                    && j + 2 < n
                    && toks[j + 1].text == ":"
                    && toks[j + 2].kind == 0
                    && let Some(p) = prim_of_type_text(&toks[j + 2].text)
                {
                    env.insert(toks[j].text.clone(), p);
                }
                j += 1;
            }
        }
    }
    env
}

/// The type of the expression ending at token i, resolved the same three ways
/// the Python does: a literal's suffix, a `len()` or `count()`, and a trailing
/// `as`, which is what a cast on a cast or a cast on a group needs.
fn type_before(toks: &[Tok], i: isize) -> Option<&'static str> {
    if i < 0 {
        return None;
    }
    let i = i as usize;
    if i >= toks.len() {
        return None;
    }
    let t = &toks[i];
    if t.kind == 1 {
        return num_suffix(&t.text);
    }
    if t.kind == 0 && prim_of_type_text(&t.text).is_some() {
        return prim_of_type_text(&t.text);
    }
    if t.text == ")" {
        let mut depth = 0i32;
        let mut j = i as isize;
        while j >= 0 {
            let tx = toks[j as usize].text.as_str();
            if tx == ")" {
                depth += 1;
            } else if tx == "(" {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            j -= 1;
        }
        if j <= 0 {
            return None;
        }
        let before = toks[(j - 1) as usize].text.as_str();
        if before == "as" && j - 2 >= 0 {
            return type_before(toks, j - 2);
        }
        if j - 2 >= 0 && toks[(j - 2) as usize].text == "."
            && (before == "len" || before == "count") {
            return Some("usize");
        }
        if (i as isize) - 1 > j {
            return type_before(toks, i as isize - 1);
        }
        return None;
    }
    None
}

/// An arm's body with its `sigha_base::law!(catchall)` declaration taken out,
/// and whether it carried one.
///
/// The shape it removes is exactly the one the migration wrote - `{ law!(..);
/// REST }` - so an arm that was already a block is left as it was, and the site
/// count is the same before and after the declarations went in. A declaration
/// anywhere else in the body is not a declaration this law reads, and the arm
/// is counted as carrying none.
fn without_declaration(body: &str) -> (String, bool) {
    let t = body.trim();
    if let Some(rest) = t.strip_prefix('{') {
        let rest = rest.trim_start();
        for decl in ["sigha_base::law!(catchall)", "law!(catchall)"] {
            if let Some(after) = rest.strip_prefix(decl) {
                let after = after.trim_start();
                let after = after.strip_prefix(';').unwrap_or(after).trim();
                if let Some(inner) = after.strip_suffix('}') {
                    return (inner.trim().to_string(), true);
                }
            }
        }
        // No declaration, and the braces are still the arm's block: what the arm
        // answers is inside them. Leaving them on made the arm stop being a site
        // at all the moment its declaration was deleted, and a site that vanishes
        // takes its own absence with it - the count matched and the gate said
        // nothing. Measured: deleting one declaration from
        // `Expr::Var(_) | Expr::Lit(_) => { sigha_base::law!(catchall); Ok(e.clone()) }`
        // left `cargo xtask laws --check` at exit 0.
        if let Some(inner) = rest.strip_suffix('}') {
            return (inner.trim().to_string(), false);
        }
    }
    (t.to_string(), false)
}

/// The two lists' sites for one file's tokens.
fn sites_in(rel: &str, src: &str, index: &EnumIndex,
            castwrite: &mut Vec<Site>, catchall: &mut Vec<Site>,
            declared: &mut Vec<(String, usize)>) {
    let code = blank(src);
    // The declarations in this file, counted in the code and not in a comment:
    // `blank` leaves the offsets alone and takes the prose out, so the example
    // in `sigha_base::laws`' own doc is not a declaration.
    declared.push((rel.to_string(), code.matches("law!(catchall").count()));
    let spans = test_spans(src);
    let toks: Vec<Tok> = tokenize(&code)
        .into_iter()
        .filter(|t| !spans.iter().any(|(a, b)| *a <= t.line && t.line <= *b))
        .collect();
    if toks.is_empty() {
        return;
    }
    let writer_file = WRITER_FILES.iter().any(|m| rel.ends_with(m) || rel.contains(m));
    let env = name_types(&toks);
    let fields = field_types(&toks);
    let lines: Vec<&str> = src.split('\n').collect();

    for (start, _end, aa) in match_blocks(&toks) {
        let pats: Vec<&str> = aa.iter().map(|a| a.pat.as_str()).collect();
        // A match that names an enum is in scope whatever the enum's size: the
        // arm swallows a variant nobody has written yet, and a two-variant enum
        // is the likeliest place for that. The size rule lives in the bare-name
        // disambiguation, where it belongs.
        let Some((_name, _count)) = enum_for_arm(&pats, index, rel) else { continue };
        let line = toks[start].line;
        let mut arms = 0usize;
        let mut declared_here = true;
        for a in aa.iter() {
            let wild = a.pat == "_" || a.pat == "other" || a.pat == "rest" || a.pat.ends_with("(_)");
            if !wild {
                continue;
            }
            // The whole body decides what the arm is. A window of the first
            // twelve characters classified `{ log(); panic!("...") }` as an arm
            // that returns, because the marker fell past the window: the guard
            // was reading a view narrower than the thing it judged. The
            // declaration the arm carries is taken out first, because it is the
            // record and not part of what the arm answers.
            let (body, carries) = without_declaration(&a.body);
            let b = body.as_str();
            if ERROR_BODY.iter().any(|x| b.contains(x)) {
                continue;
            }
            let named = b.contains("format!") || b.contains("Err(");
            if OK_BODY.iter().any(|x| b.starts_with(x)) && !named {
                arms += 1;
                declared_here &= carries;
            }
        }
        if arms > 0 {
            // The key is the match's own line and the function around it, not
            // the arm: one match can carry two `_` arms, and the list has always
            // held that match as one row. The declarations are one per arm, so
            // the site carries how many there are and whether all of them are
            // written.
            let text = lines.get(line - 1).copied().unwrap_or("");
            let label = symbol_key(rel, enclosing_fn(src, line).as_deref(), text);
            catchall.push(Site { file: rel.to_string(), line, label, declared: declared_here, arms });
        }
    }

    for i in 0..toks.len() {
        if !(toks[i].kind == 0 && toks[i].text == "as") || i + 1 >= toks.len() {
            continue;
        }
        let dst = toks[i + 1].text.as_str();
        let Some(dw) = width(dst) else { continue };
        let mut src_ty = type_before(&toks, i as isize - 1);
        if src_ty.is_none() && i >= 1 && toks[i - 1].kind == 0 {
            src_ty = env.get(&toks[i - 1].text).copied();
            if src_ty.is_none() && i >= 2 && toks[i - 2].text == "." {
                src_ty = fields.get(&toks[i - 1].text).copied();
            }
        }
        let Some(src_ty) = src_ty else { continue };
        let Some(sw) = width(src_ty) else { continue };
        if dw >= sw {
            continue;
        }
        let text = lines.get(toks[i].line - 1).copied().unwrap_or("");
        if writer_file || WRITE_MARKERS.iter().any(|m| text.contains(m)) {
            let label = symbol_key(rel, enclosing_fn(src, toks[i].line).as_deref(), text);
            castwrite.push(Site { file: rel.to_string(), line: toks[i].line, label, declared: false, arms: 1 });
        }
    }
}

pub(crate) fn tree_files(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if p.is_dir() {
                if name == "target" || name == ".git" || name == "node_modules" || name == "tests" {
                    continue;
                }
                stack.push(p);
                continue;
            }
            if !name.ends_with(".rs") {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with("tests/") || rel.starts_with("crates/xtask/") {
                continue;
            }
            if let Ok(src) = std::fs::read_to_string(&p) {
                out.push((rel, src));
            }
        }
    }
    out.sort();
    out
}

/// Both lists for the tree under `root`.
// ------------------------------------------------------------------ limits

/// Names that read as a limit on a number, as opposed to a buffer size or a
/// constant of the format being read.
fn is_limit_name(n: &str) -> bool {
    const MARK: [&str; 10] = ["MAX", "MIN", "CAP", "LIMIT", "BUDGET", "THRESH", "BOUND", "CEIL", "FLOOR", "CLAMP"];
    MARK.iter().any(|m| n.contains(m))
}

/// Every numeric limit the shipped code decides a branch on, as
/// `file|kind|expression`, with the line number left out on purpose: a limit
/// does not stop being the same limit when the file above it grows a line.
///
/// Three shapes count, and only these three, because each one is a place where
/// a number in the source is supposed to be able to fail:
///
/// - `checked`: a `checked_*` arithmetic call, whose `None` is the limit firing.
/// - `cmp`: a comparison against a limit constant or against a number written
///   into the expression.
/// - `assert`: an `assert!`/`assert_eq!`/`assert_ne!` that compares.
///
/// Test modules, `tests/`, `examples/` and xtask itself are out of scope: the
/// law is about the code that ships, and a test's own assertions are not limits
/// on a user's input.
pub fn limit_sites(files: &[(String, String)]) -> Vec<Site> {
    let mut names: Vec<String> = Vec::new();
    for (_, src) in files {
        let b = blank(src);
        for line in b.lines() {
            let t = line.trim();
            if !t.starts_with("const ") && !t.starts_with("pub const ") {
                continue;
            }
            let Some((head, _)) = t.split_once('=') else { continue };
            let Some((_, rest)) = head.split_once("const ") else { continue };
            let Some((name, ty)) = rest.split_once(':') else { continue };
            let name = name.trim();
            let ty = ty.trim();
            if !is_limit_name(name) {
                continue;
            }
            if !["u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize", "f32", "f64"].contains(&ty) {
                continue;
            }
            names.push(name.to_string());
        }
    }
    names.sort();
    names.dedup();
    let mut out = Vec::new();
    for (rel, src) in files {
        if rel.starts_with("examples/")
            || rel.starts_with("benches/")
            || rel.contains("/examples/")
            || rel.contains("/benches/")
            || rel == "crates/lawha/src/audit.rs"
            || is_test_only_file(rel, src)
        {
            continue;
        }
        let b = blank(src);
        // A test module's assertions are about the code, not limits on it, so the
        // lines inside one are skipped. The module is found by its braces, not by
        // cutting the file at the first `#[cfg(test)]`: an attribute on one item in
        // the middle of a file used to end the scan there, and every limit below it
        // went unread - nineteen of them, on this tree, while the gate said clean.
        let spans = test_spans(src);
        for (i, line) in b.lines().enumerate() {
            let n = i + 1;
            if spans.iter().any(|(a, z)| *a <= n && n <= *z) {
                continue;
            }
            let t: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
            if t.is_empty() {
                continue;
            }
            // A saturating call is the same decision as a checked one with a
            // different answer at the ceiling: the number stops instead of
            // reporting, and rewriting `checked_add` as `saturating_add` used to
            // take the site out of the law. It is only that decision when a limit
            // is what it is saturating against: `len().saturating_sub(1)` guards
            // an empty list, not a bound on a user's input, and counting every one
            // of them buried the 581 real sites under 251 others.
            // The rule that tells them apart is the ceiling: a saturating call
            // on a line that names a bound (`usize::MAX`, `u32::MAX`, `::MIN`)
            // is the same decision as a checked one with a different answer at
            // the ceiling, and a `saturating_add` there stops at a real limit
            // instead of reporting. A `len().saturating_sub(1)` names no bound,
            // so it stays out. Counting every saturating call instead of only
            // the ones on a named bound took the list from 581 sites to 832,
            // 251 of them empty-list guards, which is why the bound is part of
            // the test and not a detail of it.
            let ceiling = t.contains("::MAX") || t.contains("::MIN");
            let saturating = t.contains("saturating_add(")
                || t.contains("saturating_sub(")
                || t.contains("saturating_mul(");
            let kind = if saturating && ceiling {
                "checked"
            } else if t.contains("checked_mul(")
                || t.contains("checked_add(")
                || t.contains("checked_sub(")
                || t.contains("checked_div(")
                || t.contains("checked_shl(")
                || t.contains("checked_neg(")
            {
                "checked"
            } else if t.contains("assert!(") || t.contains("assert_eq!(") || t.contains("assert_ne!(") {
                // `is_multiple_of` is `% == 0` written as a method, and a law
                // that only knows the operator stops seeing the decision the
                // moment it is spelled differently.
                if !(t.contains(" > ")
                    || t.contains(" >= ")
                    || t.contains(" < ")
                    || t.contains(" <= ")
                    || t.contains("==")
                    || t.contains("is_multiple_of("))
                {
                    continue;
                }
                "assert"
            } else if (t.contains(" > ") || t.contains(" >= ") || t.contains(" < ") || t.contains(" <= "))
                && (names.iter().any(|n| t.contains(n.as_str())) || has_big_number(&t))
            {
                "cmp"
            } else {
                continue;
            };
            let label = format!("{}|{}|{}", rel, kind, t);
            // The line is kept, and the key is still the text: two identical
            // lines in one file are one row, because a row is a decision and the
            // same decision written twice is one decision. The row names the
            // first of them, which is the only one a person can find by reading.
            out.push(Site { file: rel.clone(), line: n, label, declared: false, arms: 1 });
        }
    }
    out.sort_by(|a, b| a.label.cmp(&b.label).then(a.line.cmp(&b.line)));
    out.dedup_by(|a, b| a.label == b.label);
    out
}

/// `crates/lawha/src/audit.rs` walks the interface's own sources and counts what
/// it found: its numbers are an inventory of sentences and capabilities, not
/// limits on what the tool accepts. The rest of lawha is shipped code and stays
/// in scope.
///
/// A file that exists only to hold tests: `route_tests.rs`, or a module that
/// opens with `#![cfg(test)]`. Its asserts are about the code, not limits on
/// what the tool accepts, so it is out of scope the same way `tests/` is.
fn is_test_only_file(rel: &str, src: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name.ends_with("_tests.rs") || name.ends_with("_test.rs") || name == "tests.rs" {
        return true;
    }
    src.lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| l.starts_with("#![cfg(test)]") || l.starts_with("#![cfg(all(test"))
        .unwrap_or(false)
}

/// A number written into the expression, of the size a limit is made of: three
/// digits or more, or a digit group with an underscore. `2` and `8` are loop
/// bounds and bit widths, not limits on a user's input.
fn has_big_number(t: &str) -> bool {
    let mut digits = 0;
    let mut group_underscore = false;
    let mut run = 0;
    for c in t.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            run += 1;
        } else {
            if c == '_' && run > 0 {
                group_underscore = true;
            }
            if !c.is_ascii_digit() && !c.is_ascii_alphabetic() && c != '_' {
                if digits >= 3 || (digits > 0 && group_underscore) {
                    return true;
                }
                digits = 0;
                group_underscore = false;
            }
            run = 0;
        }
    }
    digits >= 3 || (digits > 0 && group_underscore)
}

/// The tree the laws read, for a caller that needs the same file list.
pub fn tree(root: &Path) -> Vec<(String, String)> {
    tree_files(root)
}

// ------------------------------------------------------------------ readers

/// Every reader in the tree, by file: `*_read.rs` and the modules under a
/// `read/` directory. A reader is the half of a format that has to survive
/// somebody else's bytes.
/// What this law counts, and what it does not.
///
/// A reader is recognised by the name of its entry point: `pub fn decode`,
/// `pub fn decode_*`, and `pub fn open*`/`parse*` whose parameters name bytes.
/// That is a spelling, not a type, and a decoder named `unpack` or `decompress`
/// is not counted at all - not as a new site, not as a dead row, not anywhere.
/// The list prints a confident number about a tree it may not be seeing whole.
///
/// The size of that gap is not measured. Two rules that drop the name were
/// tried and neither answers: every `pub fn` returning bytes is 142 in 68 files
/// and is mostly writers (`jpeg_write::encode`, `png_write::encode`); every
/// function taking bytes and returning something else is 378, and that includes
/// helpers like `cstr_field` and `sniff_bytes`. The population this list holds
/// is format decoders, and no name-free rule tried so far lands on it.
///
/// The other direction is worse and is also unmeasured: a row that says "there
/// is a reader here" when there is not. By the same name-free rule eleven files
/// in the list have no function that takes bytes and returns something else -
/// `crates/sigha-base/src/pixels.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`,
/// `crates/sigha-codecs/src/media/video/h264/cabac_p.rs`,
/// `crates/sigha-codecs/src/media/video/hevc/ctu.rs`,
/// `crates/sigha-codecs/src/media/video/hevc/residual.rs`,
/// `crates/sigha-codecs/src/ocr/tok.rs`, `crates/sigha-net/src/crypto/aead.rs`,
/// `crates/sigha-net/src/crypto/gcm.rs`, `src/md_read.rs`, `src/pdf_read.rs`,
/// `src/xlsx_read.rs` - but that rule was not verified against each file, so the
/// eleven are a lead and not a finding.
///
/// A type-aware answer needs `textDocument/hover` over the candidates (the
/// rust-analyzer load is 36 seconds and there are 142 of them), or a definition
/// of "reader" that does not name a function. Neither exists yet.
pub fn readers(files: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .filter(|(rel, src)| {
            if rel.starts_with("examples/")
                || rel.contains("/examples/")
                || rel.ends_with("_write.rs")
                || rel.ends_with("_enc.rs")
            {
                return false;
            }
            // A file that takes bytes apart: the format's own reader file, or a
            // codec that exposes a decode. A writer with no reader beside it is
            // not a reader.
            if rel.ends_with("_read.rs") || rel.contains("/read/") {
                return true;
            }
            if src.contains("pub fn decode(") || src.contains("pub fn decode_") {
                return true;
            }
            // A fourth shape, and only with the qualifier that makes it mean
            // something: an entry point that parses bytes. Without it the rule
            // pulls in every window, socket and URL parser in the tree; with it
            // the answer is the format readers that name their entry point
            // something other than read or decode - the transport stream, the
            // H.264 parameter sets, the OpenType tables.
            takes_bytes(src, "open") || takes_bytes(src, "parse")
        })
        .map(|(rel, _)| rel.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The readers law: a reader whose fixtures were all written by our own writer
/// is a mirror. It agrees with itself and proves nothing about a file a person
/// brings, which is how the GIF reader kept a whole interlace branch that no
/// fixture ever reached, and how the TIFF reader's LZW branch sat on the path
/// users take with nothing covering it.
///
/// `gates/laws/readers.txt` carries one line per reader:
///
///     <reader file>\t<foreign: fixture made elsewhere> | <gap: why none yet>
///
/// A reader with no line fails the gate, a line for a reader that is gone is
/// dead, and a `foreign:` fixture that is not on disk is dead too. The number
/// of `gap:` lines is printed so that it can only go down.
/// A `pub fn open*` or `pub fn parse*` whose parameters name bytes.
fn takes_bytes(src: &str, verb: &str) -> bool {
    let needle = format!("pub fn {verb}");
    let mut rest = src;
    while let Some(at) = rest.find(&needle) {
        rest = &rest[at + needle.len()..];
        let Some(open) = rest.find('(') else { continue };
        let after = &rest[open..];
        let Some(close) = after.find(')') else { continue };
        let params = &after[..close];
        // Only the signature of this function, not the next one.
        if params.contains("&[u8]") || params.contains("&'a [u8]") {
            return true;
        }
        if rest[..open].contains("\n") {
            continue;
        }
    }
    false
}

/// Where the application calls a reader: the first place outside the reader's
/// own file, the tests and xtask that names its module. A fixture for a reader
/// nothing calls is real work on code that does not run, which is why the
/// reader on the path gets the fixture first.
fn call_site(files: &[(String, String)], reader: &str) -> Option<String> {
    let stem = reader
        .rsplit('/')
        .next()
        .unwrap_or(reader)
        .trim_end_matches(".rs");
    let needle = format!("{stem}::");
    for (rel, src) in files {
        // An example or a benchmark is not a caller in production: it is a
        // program somebody ran once to measure something. Counting it made a
        // new file in `crates/sigha-base/examples/` turn `laws` red without
        // touching production code, and the fix a person reaches for then is to
        // delete the example - a gate that stops a measurement is worse than no
        // gate, because it teaches people to hide the work.
        if rel == reader
            || rel.starts_with("tests/")
            || rel.starts_with("examples/")
            || rel.starts_with("benches/")
            || rel.contains("/tests/")
            || rel.contains("/examples/")
            || rel.contains("/benches/")
            || rel.starts_with("crates/xtask/")
            || rel.ends_with("_tests.rs")
            || rel.ends_with("_test.rs")
        {
            continue;
        }
        for (i, line) in src.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") || t.starts_with("///") {
                continue;
            }
            // The first line that names the module is not the call site: a
            // reader called `slice` matched `std::slice::from_raw_parts_mut`
            // first, so the row pointed at the standard library instead of at
            // the reader. A qualified `std::` occurrence is not a call to the
            // reader, and every occurrence on the line is looked at.
            let mut from = 0;
            while let Some(off) = line[from..].find(&needle) {
                let at = from + off;
                if !line[..at].ends_with("std::") {
                    return Some(format!("{}:{}", rel, i + 1));
                }
                from = at + needle.len();
            }
        }
    }
    None
}

/// Rows with a `file.rs:123` reference in a column after the key. The key is not
/// the only place a line number can hide: `readers` keys on the reader's own
/// file and puts the call site in its third column, so the row is stable and the
/// value in it is not - and that is what broke on a rebase. The count may only
/// go down, the same way the line-keyed rows may.
fn line_refs_in_columns(path: &Path) -> usize {
    let mut n = 0usize;
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.split('\t').skip(1).any(|col| {
            col.split_whitespace().any(|tok| match tok.rsplit_once(':') {
                Some((p, d)) => {
                    p.ends_with(".rs") && !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())
                }
                None => false,
            })
        }) {
            n += 1;
        }
    }
    n
}

/// The text of a list with every line-keyed row renamed to the site's symbol
/// key, and the rows the tree has no site for returned unchanged and named. A
/// pure function so a test can hold it to the two things that matter: it reaches
/// the same file twice with the same result, and it drops nothing.
fn rewrite_rows(text: &str, sites: &[Site]) -> (String, usize, Vec<String>) {
    let mut out = String::new();
    let mut changed = 0usize;
    let mut unresolved = Vec::new();
    for line in text.lines() {
        let t = line.trim_end();
        if t.trim().is_empty() || t.trim_start().starts_with('#') {
            out.push_str(t);
            out.push('\n');
            continue;
        }
        let mut parts = t.splitn(2, '\t');
        let key = parts.next().unwrap_or("");
        let rest = parts.next();
        let new_key = if is_line_key(key.trim()) {
            match resolve_line_key(key.trim(), sites) {
                Some(k) => {
                    if k != key {
                        changed += 1;
                    }
                    k
                }
                None => {
                    unresolved.push(key.trim().to_string());
                    key.to_string()
                }
            }
        } else {
            key.to_string()
        };
        out.push_str(&new_key);
        if let Some(r) = rest {
            out.push('\t');
            out.push_str(r);
        }
        out.push('\n');
    }
    (out, changed, unresolved)
}

pub fn check_readers(root: &Path, files: &[(String, String)]) -> LawResult {
    let now = readers(files);
    let path = root.join("gates/laws/readers.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut known: HashSet<String> = HashSet::new();
    let mut new: Vec<String> = Vec::new();
    let mut gaps = 0usize;
    let mut unrecorded = 0usize;
    let mut dead: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let reader = parts.next().unwrap_or("").trim().to_string();
        let status = parts.next().unwrap_or("").trim().to_string();
        if reader.is_empty() {
            continue;
        }
        known.insert(reader.clone());
        if !now.contains(&reader) {
            dead.push(reader.clone());
            continue;
        }
        if status.starts_with("gap:") {
            gaps += 1;
        }
        if status.is_empty() {
            unrecorded += 1;
        }
        let on_path = parts.next().unwrap_or("").trim().to_string();
        match call_site(files, &reader) {
            Some(here) => {
                if on_path != format!("on-path: {here}") {
                    new.push(format!("{reader} -> on-path: {here}"));
                }
            }
            None => {
                if !on_path.starts_with("off-path:") {
                    new.push(format!("{reader} -> off-path: no caller in the tree"));
                }
            }
        }
        if let Some(fixture) = status.strip_prefix("foreign:") {
            let fixture = fixture.trim();
            if !fixture.is_empty() && !root.join(fixture).exists() {
                dead.push(format!("{reader} -> {fixture} (not on disk)"));
            }
        }
    }
    let mut missing: Vec<String> = now.iter().filter(|r| !known.contains(*r)).cloned().collect();
    missing.sort();
    new.extend(missing);
    dead.sort();
    let mut duplicates = duplicates_of(&now);
    duplicates.extend(duplicates_of(&dead));
    duplicates.sort();
    let checked = now.len();
    let floor = floor_of("readers");
    let below_floor = if checked < floor { Some((floor, checked)) } else { None };
    let (rebound, rows_without_text) =
        rebound_rows(root, &root.join("gates/laws/readers.txt"));
    LawResult {
        name: "readers",
        checked,
        new,
        dead,
        unwitnessed: gaps,
        unrecorded,
        untestable: 0,
        duplicates,
        rebound,
        rows_without_text,
        below_floor,
        ratchet: ratchet_of("readers", "with no recorded foreign fixture", gaps)
            .into_iter()
            .chain(std::iter::once((
                "readers:line numbers in a column",
                line_refs_in_columns(&root.join("gates/laws/readers.txt")),
                58,
            )))
            .collect(),
        bad_status: Vec::new(),
        missing_tests: Vec::new(),
        legacy: 0,
    }
}

pub fn extract(root: &Path) -> (Vec<Site>, Vec<Site>, Vec<Site>, Vec<Site>, Vec<Site>, Vec<(String, usize)>) {
    let files = tree_files(root);
    let mut index: EnumIndex = HashMap::new();
    for (rel, src) in files.iter() {
        for (k, v) in enum_variants(&tokenize(&blank(src))) {
            index.entry(k).or_default().push((rel.to_string(), v));
        }
    }
    let mut castwrite = Vec::new();
    let mut catchall = Vec::new();
    let mut declared = Vec::new();
    for (rel, src) in files.iter() {
        sites_in(rel, src, &index, &mut castwrite, &mut catchall, &mut declared);
    }
    castwrite.sort();
    castwrite.dedup();
    catchall.sort();
    catchall.dedup();
    number_repeats(&mut castwrite);
    number_repeats(&mut catchall);
    let halfmb = halfmb_sites(&files);
    let lzw = lzw_sites(&files);
    let limits = limit_sites(&files);
    (castwrite, catchall, halfmb, lzw, limits, declared)
}

// ------------------------------------------------------------------ halfmb

/// The macroblock state the H.264 parser builds, field by field, as it reads a
/// macroblock.
const MB_STATE: &str = "MbState";

/// A function's name, the part of its signature before the body, and its body.
fn functions(src: &str) -> Vec<(String, String, String, usize)> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let Some(pos) = line.find("fn ") else {
            i += 1;
            continue;
        };
        let rest = &line[pos + 3..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            i += 1;
            continue;
        }
        let mut sig = String::new();
        let mut body = String::new();
        let mut depth: i32 = 0;
        let mut opened = false;
        let mut j = i;
        while j < lines.len() {
            // The body starts after the signature's own `{`: a function whose
            // name is the helper's name must not look like a call to it.
            if opened {
                body.push_str(lines[j]);
            } else if let Some(brace) = lines[j].find('{') {
                body.push_str(&lines[j][brace + 1..]);
            }
            body.push('\n');
            if !opened {
                sig.push_str(lines[j]);
                sig.push('\n');
            }
            depth += lines[j].matches('{').count() as i32 - lines[j].matches('}').count() as i32;
            if lines[j].contains('{') {
                opened = true;
            }
            if opened && depth <= 0 {
                break;
            }
            j += 1;
        }
        let sig = sig.split('{').next().unwrap_or("").to_string();
        // `i` is the line of the `fn` itself, and the body begins on that line
        // after its `{`, so body line 1 is source line `i + 1`. Without this a
        // law that binds to an offset cannot say which line it bound to.
        out.push((name, sig, body, i + 1));
        i = j + 1;
    }
    out
}

/// The fields of the macroblock state, read off its definition.
fn mb_state_fields(files: &[(String, String)]) -> Vec<String> {
    for (_, src) in files {
        let b = blank(src);
        let Some(start) = b.find(&format!("struct {MB_STATE}")) else {
            continue;
        };
        let Some(rel) = b[start..].find('{') else {
            continue;
        };
        let bytes: Vec<char> = b.chars().collect();
        let mut i = start + rel;
        let mut depth: i32 = 0;
        let mut word: Option<usize> = None;
        let mut fields = Vec::new();
        while i < bytes.len() {
            let c = bytes[i];
            if c == '{' {
                depth += 1;
                word = None;
                i += 1;
                continue;
            }
            if c == '}' {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return fields;
                }
                continue;
            }
            if depth == 1 {
                if c.is_ascii_alphabetic() || c == '_' {
                    if word.is_none() {
                        word = Some(i);
                    }
                } else if let Some(w) = word.take() {
                    let mut k = i;
                    while k < bytes.len() && (bytes[k] == ' ' || bytes[k] == '\t') {
                        k += 1;
                    }
                    let colon = k < bytes.len()
                        && bytes[k] == ':'
                        && bytes.get(k + 1) != Some(&':');
                    if colon {
                        fields.push(bytes[w..i].iter().collect::<String>());
                    }
                }
            }
            i += 1;
        }
        return fields;
    }
    Vec::new()
}

/// The fields a function reads off the state, following the calls it makes in
/// its own file, because a helper's read is usually one call away: `mvd_inc`
/// reads `mvd_abs` through `abs_mvd`.
fn fields_read(name: &str, fns: &[(String, String, String, usize)], fields: &[String], seen: &mut Vec<String>) -> Vec<String> {
    if seen.iter().any(|s| s == name) {
        return Vec::new();
    }
    seen.push(name.to_string());
    let Some((_, _, body, _)) = fns.iter().find(|(n, _, _, _)| n == name) else {
        return Vec::new();
    };
    let mut out: Vec<String> = fields
        .iter()
        .filter(|f| body.contains(&format!(".{f}")))
        .cloned()
        .collect();
    for (callee, _, _, _) in fns {
        if callee == name {
            continue;
        }
        if body.contains(&format!("{callee}(")) {
            for f in fields_read(callee, fns, fields, seen) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    out
}

/// Whether a function, or anything it calls in its own file, mentions `needle`.
/// The neighbour accessor is what makes a helper a reader of the macroblock
/// state at all: a `cells` helper that never asks for a macroblock is placing
/// motion vectors, not deriving a context.
fn mentions(name: &str, fns: &[(String, String, String, usize)], needle: &str, seen: &mut Vec<String>) -> bool {
    if seen.iter().any(|s| s == name) {
        return false;
    }
    seen.push(name.to_string());
    let Some((_, _, body, _)) = fns.iter().find(|(n, _, _, _)| n == name) else {
        return false;
    };
    if body.contains(needle) {
        return true;
    }
    for (callee, _, _, _) in fns {
        if callee != name && body.contains(&format!("{callee}(")) && mentions(callee, fns, needle, seen) {
            return true;
        }
    }
    false
}

/// Every `.<field> = ...` in `body`: its offset, and whether the right-hand side
/// is an initialization rather than a value the function computed.
///
/// `first_assign` answered "where is the first assignment", and the first
/// assignment is usually the zero-initialization of the state struct. In
/// `cabac_p.rs` that made the site `:484`, an initialization that sits before
/// the call by construction, so the ordering check passed without ever looking
/// at the write the law is about (`:498-499`). An initialization is not a site.
fn assigns(body: &str, field: &str) -> Vec<(usize, bool)> {
    let needle = format!(".{field}");
    let bytes: Vec<char> = body.chars().collect();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = body[from..].find(&needle).map(|p| p + from) {
        let mut i = p + needle.len();
        let boundary = bytes.get(i).map(|c| !(c.is_ascii_alphanumeric() || *c == '_')).unwrap_or(true);
        if boundary {
            loop {
                while i < bytes.len() && (bytes[i] == ' ' || bytes[i] == '\n' || bytes[i] == '\t') {
                    i += 1;
                }
                if bytes.get(i) == Some(&'[') {
                    let mut depth = 0i32;
                    while i < bytes.len() {
                        if bytes[i] == '[' {
                            depth += 1;
                        } else if bytes[i] == ']' {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                    continue;
                }
                break;
            }
            if bytes.get(i) == Some(&'=') && bytes.get(i + 1) != Some(&'=') {
                let rhs: String = bytes[i + 1..]
                    .iter()
                    .take_while(|c| **c != ';' && **c != '\n')
                    .collect();
                out.push((p, is_initializer(&rhs)));
            }
        }
        from = p + 1;
    }
    out
}

/// A right-hand side that puts a field back to its starting value: a zero, an
/// array of zeros, a default, `None`, `false`.
fn is_initializer(rhs: &str) -> bool {
    let r = rhs.trim();
    if r.is_empty() {
        return false;
    }
    let b = r.as_bytes();
    let zero = b[0] == b'0' && (b.len() == 1 || !(b[1].is_ascii_digit() || b[1] == b'.'));
    zero || r.starts_with("[0")
        || r.starts_with("[[0")
        || r.starts_with("0.0")
        || r.starts_with("vec![0")
        || r.starts_with("Default::default()")
        || r == "None"
        || r == "false"
}

/// Whether the byte at `p` sits inside a `for`, `while` or `loop` block.
fn inside_a_loop(body: &str, p: usize) -> bool {
    let mut stack: Vec<bool> = Vec::new();
    let mut loops = 0usize;
    let mut tail = String::new();
    for (i, c) in body.char_indices() {
        if i >= p {
            break;
        }
        match c {
            '{' => {
                let is_loop = tail.contains("for ") || tail.contains("while ") || tail.contains("loop ");
                stack.push(is_loop);
                if is_loop {
                    loops += 1;
                }
                tail.clear();
            }
            '}' => {
                if stack.pop() == Some(true) {
                    loops = loops.saturating_sub(1);
                }
                tail.clear();
            }
            ';' => tail.clear(),
            _ => {
                tail.push(c);
                if tail.len() > 80 {
                    tail.remove(0);
                }
            }
        }
    }
    loops > 0
}

/// `halfmb`: a helper that can look inside the macroblock being parsed must be
/// called only after that macroblock's state holds what the helper reads.
///
/// The `cells` slice is the only way a helper reaches the macroblock under
/// parse. Every other helper reads a neighbour by global coordinate, (x-1, y)
/// or (x, y-1), which belongs to a macroblock already decoded. A helper that
/// takes `cells` maps a partition to a 4x4 cell, and the cell it reads can sit
/// in the same macroblock: that is 9.3.3.1.1.7, where a partition after the
/// first takes its context from the partition decoded immediately beside it.
///
/// So: in a function that calls a `cells` helper, every state field that helper
/// reads must be written before the first such call. A field written after it
/// is a neighbour derived from a half-decoded macroblock, and the symptom is
/// never at the site: a context index one too low consumes the wrong number of
/// bins and the slice desynchronises a few fields later.
///
/// This is a check on the source, not a proof, and the row must not read as one.
/// The kernel has no notion of state and no notion of statement order, so
/// nothing in it can establish an ordering property; what checks this is a walk
/// over the AST. A row here means "no test has shown this ordering is kept",
/// not "this ordering is proven", and the list's second column has to say so.
/// A row that reads like a proven law while nothing proves it is the defect this
/// whole gate exists to catch.
pub fn halfmb_sites(files: &[(String, String)]) -> Vec<Site> {
    let fields = mb_state_fields(files);
    if fields.is_empty() {
        return Vec::new();
    }
    let mut helpers: Vec<(String, Vec<String>)> = Vec::new();
    for (_, src) in files {
        let b = blank(src);
        for (name, sig, _, _) in functions(&b) {
            if !sig.contains("cells: &[") {
                continue;
            }
            let fns = functions(&b);
            if !mentions(&name, &fns, "mb_at(", &mut Vec::new()) {
                continue;
            }
            let read = fields_read(&name, &fns, &fields, &mut Vec::new());
            if !read.is_empty() {
                helpers.push((name, read));
            }
        }
    }
    helpers.sort();
    helpers.dedup();
    let mut out = Vec::new();
    for (rel, src) in files {
        let b = blank(src);
        let fns = functions(&b);
        for (name, _, body, start) in fns.iter() {
            let mut first_call: Option<usize> = None;
            let mut called: Vec<&(String, Vec<String>)> = Vec::new();
            for helper in helpers.iter() {
                if let Some(p) = body.find(&format!("{}(", helper.0)) {
                    called.push(helper);
                    first_call = Some(first_call.map_or(p, |q| q.min(p)));
                }
            }
            let Some(call_at) = first_call else { continue };
            // The line an offset in the body belongs to, counted from the line
            // the function's body starts on.
            let line_of = |p: usize| *start + body[..p].matches('\n').count();
            for (_, read) in called {
                for f in read {
                    let all = assigns(body, f);
                    // The site is the write that carries the value the helper
                    // reads: the last real assignment before the call.
                    if all.iter().any(|(p, init)| !init && *p < call_at) {
                        continue;
                    }
                    // Nothing real was written before the call. The line worth
                    // naming is the write that comes too late, not the
                    // initialization that satisfied the old check.
                    let (p, why) = match all.iter().find(|(p, init)| !init && *p >= call_at) {
                        Some((p, _)) if inside_a_loop(body, *p) => {
                            (*p, "the write is loop-carried and comes after the call")
                        }
                        Some((p, _)) => (*p, "the write comes after the call"),
                        None => match all.iter().rev().find(|(_, init)| *init) {
                            Some((p, _)) => (*p, "only an initialization before the call"),
                            None => (call_at, "no assignment at all"),
                        },
                    };
                    let why = why.to_string();
                    // The line is in the label on purpose: this law's key is a
                    // shape (`file:fn:field`), and while the bound line was
                    // thrown away nothing outside the extractor could tell
                    // whether it bound a write or an initialization.
                    let line = line_of(p);
                    let declared = body.contains("law!(halfmb")
                        && sentence_declarations(src, "halfmb").contains(&why);
                    let label = if why.is_empty() {
                        format!("{rel}:{name}:{f} @{line}")
                    } else {
                        format!("{rel}:{name}:{f} @{line} [{why}]")
                    };
                    out.push(Site { file: rel.clone(), line, label, declared, arms: 1 });
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

// ------------------------------------------------------- limits-classes

/// The classes a row in `limits-classes.txt` may carry. The vocabulary is the
/// point of that file: `provable` is not `proven`, `provable with the bridge`
/// says the theorem it rests on is not registered yet, and `chain` says the
/// bound came from an earlier statement in the same function. A word outside
/// this set is a class nobody defined, and it is refused rather than printed.
const LIMIT_CLASSES: [&str; 11] = [
    "certified",
    "provable",
    "chain",
    "witness",
    "not-a-limit",
    "saturation",
    // The four the limits list carried before its column moved here: a test
    // names the test that witnesses the site, `format` says the number is a
    // field width the format fixes, `untestable` says no test reaches it.
    "test",
    "format",
    "untestable",
    // The two hypothesis families: a proof that still needs something written
    // down. `missing axiom` says the bound the site assumes is not in the kernel
    // yet; `certificate hypothesis` says it is, as a hypothesis the certificate
    // takes. Neither is `provable`, and the difference is the point of the file.
    "missing",
    "certificate",
];

/// A key with the whitespace taken out. The walk prints the code it tokenized
/// and the file has whatever a person wrote - `Error::Numeral( )` against
/// `Error::Numeral()` - so the two are compared without it.
fn key_without_space(k: &str) -> String {
    k.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The classification pass: one row per site in the 25 readers and in
/// `sigha-limits`, with the class that decides what the guard needs before it
/// can be called done.
///
/// Two failures, and a number that is not a failure. A row whose key no site the
/// walk finds is `dead` - unless it is marked `off-walk`, which is the mark for a
/// guard the walk cannot see: a `let` with a saturating add, or a limit passed
/// into a function that compares it. Those are counted and pinned, because a row
/// nothing can check is a debt with a number on it, not a silence. The pin only
/// goes down, so the walk learning to read one of them has to lower it.
/// Every `law!(limits, <class>[, "<why>"])` in the tree, with the line it is on.
/// The class is an identifier, so it survives `blank`; the reason is a string
/// literal, so it is read from the source at the same offset.
fn limit_declarations(files: &[(String, String)]) -> Vec<(String, usize, String, String)> {
    let needle = "law!(limits,";
    let mut out = Vec::new();
    for (rel, src) in files {
        let code: Vec<char> = blank(src).chars().collect();
        let orig: Vec<char> = src.chars().collect();
        let nd: Vec<char> = needle.chars().collect();
        let mut i = 0;
        while i + nd.len() <= code.len() {
            if code[i..i + nd.len()] != nd[..] {
                i += 1;
                continue;
            }
            let line = code[..i].iter().filter(|c| **c == '\n').count() + 1;
            // The class is the next identifier after the comma.
            let mut j = i + nd.len();
            while j < orig.len() && (orig[j] == ' ' || orig[j] == '\n') {
                j += 1;
            }
            let start = j;
            // A class word may carry a hyphen: `not-a-limit` is one of the words the
            // list has always allowed, and the reader has to be able to read it.
            while j < orig.len() && (orig[j].is_alphanumeric() || orig[j] == '_' || orig[j] == '-') {
                j += 1;
            }
            let class: String = orig[start..j].iter().collect();
            // The reason, when there is one: the next string literal before the
            // macro's closing parenthesis.
            let mut why = String::new();
            let mut k = j;
            while k < orig.len() && orig[k] != ')' {
                if orig[k] == '"' {
                    let mut e = k + 1;
                    while e < orig.len() && orig[e] != '"' {
                        e += 1;
                    }
                    why = orig[k + 1..e].iter().collect();
                    break;
                }
                k += 1;
            }
            out.push((rel.clone(), line, class, why));
            i = j.max(i + 1);
        }
    }
    out
}

fn check_limits_classes(root: &Path, limits: &[Site]) -> LawResult {
    let path = root.join("gates/laws/limits-classes.txt");
    let rows = read_rows(&path);
    // The second source: a site can be classified at the site itself. During the
    // migration a site has one record and not two - a row in the file or a
    // declaration beside the code - and a site with both is refused, because two
    // records of one decision is the thing this whole change is removing.
    let files = tree_files(root);
    let decls = limit_declarations(&files);
    let mut at_line: HashMap<(String, usize), (String, String)> = HashMap::new();
    for (f, l, class, why) in decls.iter() {
        at_line.insert((f.clone(), *l), (class.clone(), why.clone()));
    }
    // A site is declared when the declaration is the statement above it: the
    // line before, or the first non-blank, non-comment line before that.
    let mut declared: HashMap<String, (String, String)> = HashMap::new();
    let mut used: HashSet<(String, usize)> = HashSet::new();
    for site in limits.iter() {
        let src = files
            .iter()
            .find(|(rel, _)| *rel == site.file)
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        let lines: Vec<&str> = src.lines().collect();
        let mut probe = site.line;
        let mut found = None;
        for _ in 0..2 {
            if probe == 0 {
                break;
            }
            let idx = probe - 1;
            if let Some((class, why)) = at_line.get(&(site.file.clone(), probe)) {
                found = Some((class.clone(), why.clone(), probe));
                let _ = idx;
                break;
            }
            probe -= 1;
            // skip blank and comment lines going up
            while probe > 0 {
                let t = lines.get(probe - 1).map(|l| l.trim()).unwrap_or("");
                if t.is_empty() || t.starts_with("//") {
                    probe -= 1;
                } else {
                    break;
                }
            }
        }
        // A site that opens a block - a match arm, a function body whose tail
        // expression is the limit - carries its declaration as the first
        // statement inside that block, which is below the line and not above it.
        if found.is_none() {
            let t = lines
                .get(site.line.saturating_sub(1))
                .map(|l| l.trim())
                .unwrap_or("");
            if t.ends_with('{') {
                let mut probe = site.line + 1;
                while probe <= lines.len() {
                    let lt = lines.get(probe - 1).map(|l| l.trim()).unwrap_or("");
                    if lt.is_empty() || lt.starts_with("//") {
                        probe += 1;
                        continue;
                    }
                    if let Some((class, why)) = at_line.get(&(site.file.clone(), probe)) {
                        found = Some((class.clone(), why.clone(), probe));
                    }
                    break;
                }
            }
        }
        if let Some((class, why, line)) = found {
            used.insert((site.file.clone(), line));
            declared.insert(site.key(), (class, why));
        }
    }
    let mut stray_decls: Vec<String> = decls
        .iter()
        .filter(|(f, l, _, _)| !used.contains(&(f.clone(), *l)))
        .map(|(f, l, c, _)| {
            format!("{f}:{l}: `law!(limits, {c})` is not the statement above a site this law finds")
        })
        .collect();
    stray_decls.sort();
    let known: Vec<String> = limits.iter().map(|s| key_without_space(&s.key())).collect();
    let mut off_walk = 0usize;
    let mut dead = Vec::new();
    let mut bad_status = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, &Site> = HashMap::new();
    for site in limits.iter() {
        by_key.insert(site.key(), site);
    }
    for (key, class) in rows.iter() {
        let head = class.split(':').next().unwrap_or("").trim();
        let marked = head.starts_with("off-walk");
        let rest = head.strip_prefix("off-walk").unwrap_or(head).trim();
        let base = rest
            .split(|c: char| c == ' ' || c == ',' || c == '(')
            .next()
            .unwrap_or("");
        if !LIMIT_CLASSES.contains(&base) {
            bad_status.push(format!(
                "{key}: `{head}` is not one of {}",
                LIMIT_CLASSES.join(", ")
            ));
        }
        seen.push(key.clone());
        if declared.contains_key(key) {
            // One decision, two records. The row and the declaration say the
            // same thing in two places, and a site with two records is exactly
            // what this change is removing.
            dead.push(format!(
                "{key}: has a row here and a `law!(limits, ...)` beside the code; a site has one record"
            ));
            continue;
        }
        if marked {
            off_walk += 1;
        } else if !known.contains(&key_without_space(key)) {
            dead.push(format!(
                "{key}: names no site `cargo xtask laws --list limits` finds"
            ));
        }
    }
    // The declarations, for the class word and for the count.
    let mut with_class = 0usize;
    for (key, (class, _why)) in declared.iter() {
        if !LIMIT_CLASSES.contains(&class.as_str()) && class != "unclassified" {
            let at = by_key.get(key).map(|s| format!("{}:{}", s.file, s.line)).unwrap_or_else(|| key.clone());
            bad_status.push(format!(
                "{at}: `law!(limits, {class})` - the class is one of {} or `unclassified`",
                LIMIT_CLASSES.join(", ")
            ));
        }
        // `unclassified` is not a failure and not a missing record: the site is
        // declared, and what it says is that nobody has read it yet. A site with
        // no declaration at all is a different thing - it is not recorded - and
        // during the move that is a number, not a failure, because most sites are
        // still rows. The two are counted apart on purpose: the gain of this
        // change is that every site has a place to be read, not that every site
        // has an answer.
        if class != "unclassified" {
            with_class += 1;
        }
    }
    dead.extend(stray_decls);
    let mut duplicates = duplicates_of(&seen);
    duplicates.sort();
    let checked = rows.len();
    // The other direction, and the number this file exists to bring down: a
    // site the limits list names that no row here has classified. It was 548
    // `none: unrecorded` rows inside `limits.txt` before the column moved; it is
    // one number now, and the ratchet only goes down.
    let named = rows
        .iter()
        .filter(|(k, _)| known.contains(&key_without_space(k)))
        .count()
        + with_class;
    let unclassified = limits.len().saturating_sub(named);
    LawResult {
        name: "limits-classes",
        checked,
        new: Vec::new(),
        dead,
        unwitnessed: unclassified,
        // How many sites have moved from a row to a declaration. Not a failure
        // and not a pin: it is the migration's own counter, and it reaches the
        // site count when the last row is gone.
        unrecorded: declared.len(),
        // A row the walk cannot see is not a failure of the row: it is a row
        // this gate cannot test yet, and the number is pinned below.
        untestable: off_walk,
        duplicates,
        rebound: Vec::new(),
        rows_without_text: 0,
        below_floor: None,
        ratchet: ratchet_of("limits-classes", "off the walk", off_walk)
            .into_iter()
            .chain(ratchet_of(
                "limits-classes",
                "sites with no class",
                unclassified,
            ))
            .collect(),
        bad_status,
        missing_tests: Vec::new(),
        legacy: 0,
    }
}

/// The rows of a list with their second column: the text of the line the row
/// was written for, or empty when the row predates that column.
fn read_rows(path: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
        .map(|l| {
            let mut it = l.splitn(2, '\t');
            let key = it.next().unwrap_or("").trim().to_string();
            let text = it.next().unwrap_or("").trim().to_string();
            (key, text)
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// The text of the line a `file:line` key names, trimmed.
fn line_text(root: &Path, key: &str) -> Option<String> {
    let (rel, n) = key.rsplit_once(':')?;
    let n: usize = n.parse().ok()?;
    let src = std::fs::read_to_string(root.join(rel)).ok()?;
    src.lines().nth(n.checked_sub(1)?).map(|l| l.trim().to_string())
}

/// The rows whose stored line text no longer matches the tree. A row marked
/// `!ack: <reason>` is one somebody looked at and kept.
fn rebound_rows(root: &Path, path: &Path) -> (Vec<String>, usize) {
    // A list with no second column at all has nothing to compare a line
    // against, so this says nothing about it rather than counting every row as
    // missing its text. `limits.txt` is that shape since its class column moved
    // to `limits-classes.txt`.
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if !text.lines().any(|l| l.contains('\t')) {
        return (Vec::new(), 0);
    }
    let mut out = Vec::new();
    let mut no_text = 0usize;
    for (key, stored) in read_rows(path) {
        if stored.is_empty() {
            no_text += 1;
            continue;
        }
        if stored.starts_with("!ack:") {
            continue;
        }
        let Some(now) = line_text(root, &key) else { continue };
        if now != stored {
            out.push(format!("{key} the line is not the one the row was written for: stored `{stored}`, tree `{now}`"));
        }
    }
    out.sort();
    (out, no_text)
}

/// The entries of a list that say, in the second column, that no test drives
/// them yet. A limit nobody tried is not a mistake by itself - saying so is
/// what the list is for - but the number belongs in the gate's output, so that
/// it can only go down.
fn count_status(path: &Path, prefix: &str) -> usize {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
        .filter(|l| l.split('\t').nth(1).map(|w| w.trim().starts_with(prefix)).unwrap_or(false))
        .count()
}

/// The four statuses a cast row may carry, and nothing else.
///
/// A cast is a claim that the value fits the field it is written into. The row
/// records how that claim is answered: a guard that checks it, a test that
/// drives the guard, a reason no test can reach it, or a reason the cast is not
/// a risk at all. Anything else in the column is free text, and a column nobody
/// can count is a column that will drift.
pub const CAST_STATUSES: &[&str] = &["guarded: ", "test: ", "untestable: ", "not-a-cast-risk: "];

/// The rows of a list whose second column is missing, and the rows whose column
/// is not one of `CAST_STATUSES`. Returns `(empty, bad)`.
fn cast_statuses(path: &Path) -> (usize, Vec<String>) {
    let mut empty = 0usize;
    let mut bad = Vec::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let key = parts.next().unwrap_or("").trim();
        let status = parts.next().unwrap_or("").trim();
        if status.is_empty() {
            empty += 1;
            continue;
        }
        if !CAST_STATUSES.iter().any(|p| status.starts_with(p)) {
            bad.push(format!(
                "{key}: status `{status}` is not one of guarded:, test:, untestable:, not-a-cast-risk:"
            ));
        }
    }
    (empty, bad)
}

/// A `test: <file>::<name>` row has to name a test the tree really has.
///
/// The point of the column is that a reader can follow it. A row that says a
/// test covers the cast, and names one that was renamed or never existed, is a
/// claim nobody can check - which is the state the empty column was in, only
/// louder.
fn cast_tests_that_are_missing(root: &Path, path: &Path) -> Vec<String> {
    let mut missing = Vec::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let mut parts = line.split('\t');
        let key = parts.next().unwrap_or("").trim();
        let status = parts.next().unwrap_or("").trim();
        let Some(named) = status.strip_prefix("test: ") else { continue };
        let Some((file, name)) = named.split_once("::") else {
            missing.push(format!("{key}: `test: {named}` is not `<file>::<test name>`"));
            continue;
        };
        let src = std::fs::read_to_string(root.join(file)).unwrap_or_default();
        let needle = format!("fn {name}(");
        if !src.contains(&needle) {
            missing.push(format!("{key}: `test: {named}` names a test the tree does not have"));
        }
    }
    missing
}

fn unwitnessed(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| {
            let w = l.split('\t').nth(1).unwrap_or("").trim();
            w.starts_with("none:")
        })
        .count()
}

/// The rows nobody has written a second column for. These are not sites without
/// a witness: they are sites nobody examined, and the difference is the whole
/// point of the column.
/// Check one list against the tree.

/// The kind registry's law: a row that says how its bytes are recognised must be
/// recognised by the bytes it names, an extension must lead back to the row that
/// claims it, and no extension may name two rows.
///
/// The registry is the table the sniffer, the matrix and the fuzz corpus read,
/// so a row that cannot be reached is a promise the tree cannot keep: the matrix
/// cell says the format exists and the sniffer cannot name a file of it. That is
/// how thirteen rows came to say "no decoder" for formats nothing could name.
///
/// Each site is labelled by the row and the defect, not by a line number: the
/// table is data and its rows move whenever a format is added above them.
fn kinds(root: &Path) -> Vec<Site> {
    let mut out = Vec::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    let file = "crates/sigha-kinds/src/lib.rs";
    // The defects are computed from the table, so the declaration cannot be
    // found by looking around it: it carries the sentence, and the sentence is
    // the key. A defect whose row does not declare it is a site with no
    // declaration, and a sentence no row computes is a declaration about
    // nothing - which is what a row in the old list was, without the check.
    let declared = sentence_declarations(
        &std::fs::read_to_string(root.join(file)).unwrap_or_default(),
        "kinds",
    );
    for row in sigha_kinds::KINDS {
        let site = |what: String| {
            let declared = declared.contains(&what);
            Site { file: file.to_string(), line: 0, label: what, declared, arms: 1 }
        };
        if row.identifiable() == row.probe.is_empty() {
            out.push(site(format!(
                "kinds: {} has {} probe",
                row.format,
                if row.probe.is_empty() { "no" } else { "a" }
            )));
        }
        if row.identifiable() {
            match sigha_kinds::sniff(row.probe) {
                Some(k) if k.format == row.format => {}
                Some(k) => out.push(site(format!(
                    "kinds: {} is named as {} by its own probe",
                    row.format, k.format
                ))),
                None => out.push(site(format!("kinds: {} probe names nothing", row.format))),
            }
        }
        for e in std::iter::once(row.ext).chain(row.aliases.iter().copied()) {
            if let Some(other) = seen.get(e) {
                out.push(site(format!("kinds: .{e} names both {other} and {}", row.format)));
            } else {
                seen.insert(e.to_string(), row.format.to_string());
            }
            match sigha_kinds::by_ext(e) {
                Some(k) if k.has_ext(e) => {}
                _ => out.push(site(format!("kinds: .{e} does not lead back to {}", row.format))),
            }
        }
    }
    out
}

/// The catch-all law, declared at the arm instead of listed in a file.
///
/// Two directions, and the second is the one a file could not do. A `match` on
/// an enum whose `_` arm answers `Ok` or `None` for a shape it does not know is
/// a decision, and every such arm carries `sigha_base::law!(catchall)`: an arm
/// without one is a decision nobody wrote down. And a declaration has to sit in
/// such an arm: one in a file whose arms do not add up to it is a line guarding
/// nothing, which is what a row keyed by `file:line` becomes the moment an edit
/// above it moves the line.
///
/// The site is the `match`, as it was when the list held one row per match.
/// `arms` is how many `_` arms that match answers with, so a match with two of
/// them needs two declarations, and the counts are compared per file: a
/// declaration the site does not cover is the only way to see one that came
/// loose.
/// The sentence a declaration carries: `law!(halfmb, "…")`. The gate computes
/// the same sentence at the site, so the two can be compared, and a declaration
/// whose sentence no site computes is a declaration about nothing.
///
/// The literal is read from the source and not from `blank`ed code, because
/// `blank` takes string literals out along with the prose; the declaration
/// itself is found in the blanked code, so an example in a comment is not one.
fn sentence_declarations(src: &str, law: &str) -> Vec<String> {
    let code: Vec<char> = blank(src).chars().collect();
    let orig: Vec<char> = src.chars().collect();
    let needle: Vec<char> = format!("law!({law},").chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= code.len() {
        if code[i..i + needle.len()] == needle[..] {
            let mut j = i + needle.len();
            while j < orig.len() && orig[j] != '"' {
                j += 1;
            }
            let mut k = j + 1;
            while k < orig.len() && orig[k] != '"' {
                k += 1;
            }
            if j < orig.len() && k < orig.len() {
                out.push(orig[j + 1..k].iter().collect());
            }
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// A law declared at the site, the same shape as `catchall` and the same two
/// failures: a site that carries no declaration, and a declaration that sits
/// where no site is. What differs between the laws is how the two are found;
/// what a person reads is the same sentence either way.
fn declared_list(name: &'static str, sites: &[Site], stray: Vec<String>) -> LawResult {
    let mut new = Vec::new();
    for s in sites {
        if !s.declared {
            new.push(format!("{}:{}: {}", s.file, s.line, s.label));
        }
    }
    let mut duplicates = duplicates_of(&sites.iter().map(|s| s.key()).collect::<Vec<_>>());
    duplicates.sort();
    let checked = sites.len();
    let floor = floor_of(name);
    LawResult {
        name,
        checked,
        new,
        dead: stray,
        unwitnessed: 0,
        unrecorded: 0,
        untestable: 0,
        duplicates,
        rebound: Vec::new(),
        rows_without_text: 0,
        below_floor: if checked < floor { Some((floor, checked)) } else { None },
        ratchet: Vec::new(),
        bad_status: Vec::new(),
        missing_tests: Vec::new(),
        legacy: 0,
    }
}

/// The declarations counted against the sites in the same file: a file that
/// carries two declarations and one site has one declaration about nothing, and
/// a site in a file that carries none is a site nobody decided about.
fn count_strays(name: &str, sites: &[Site], files: &[(String, String)]) -> Vec<String> {
    let needle = format!("law!({name}");
    let mut out = Vec::new();
    for (rel, src) in files {
        let declared = blank(src).matches(needle.as_str()).count();
        let here = sites.iter().filter(|s| &s.file == rel).count();
        if declared != here {
            out.push(format!(
                "{rel}: {declared} declaration(s) and {here} site(s) this law finds; a declaration is about the site it sits in, and a site is decided at the site"
            ));
        }
    }
    out
}

/// The stray half of a law whose declaration carries the sentence the gate
/// computes: every sentence written in the tree, against every sentence the
/// sites computed.
fn sentence_strays(sites: &[Site], files: &[(String, String)], law: &str) -> Vec<String> {
    let labels: Vec<&str> = sites.iter().map(|s| s.label.as_str()).collect();
    let mut out = Vec::new();
    for (rel, src) in files {
        for d in sentence_declarations(src, law) {
            // A site's sentence is the whole label for `kinds`, and the reason
            // in brackets at the end of the label for `halfmb`.
            let named = labels
                .iter()
                .any(|l| *l == d || l.ends_with(&format!("[{d}]")));
            if !named {
                out.push(format!(
                    "{rel}: the declaration `law!({law}, {d:?})` names no site this law finds"
                ));
            }
        }
    }
    out
}

fn catchall_declared(sites: &[Site], declared: &[(String, usize)]) -> LawResult {
    let mut new = Vec::new();
    let mut covered: BTreeMap<&str, usize> = BTreeMap::new();
    for s in sites {
        if s.declared {
            *covered.entry(s.file.as_str()).or_insert(0) += s.arms;
        } else {
            new.push(format!("{}:{}: {}", s.file, s.line, s.label));
        }
    }
    let mut dead = Vec::new();
    for (file, found) in declared {
        let here = covered.get(file.as_str()).copied().unwrap_or(0);
        if *found != here {
            dead.push(format!(
                "{file}: {found} declaration(s) and {here} arm(s) that answer for a shape they do not know; every such arm carries one, and a declaration where no such arm is guards nothing"
            ));
        }
    }
    let mut duplicates = duplicates_of(&sites.iter().map(|s| s.key()).collect::<Vec<_>>());
    duplicates.sort();
    let checked = sites.len();
    let floor = floor_of("catchall");
    LawResult {
        name: "catchall",
        checked,
        new,
        dead,
        unwitnessed: 0,
        unrecorded: 0,
        untestable: 0,
        duplicates,
        rebound: Vec::new(),
        rows_without_text: 0,
        below_floor: if checked < floor { Some((floor, checked)) } else { None },
        ratchet: Vec::new(),
        bad_status: Vec::new(),
        missing_tests: Vec::new(),
        legacy: 0,
    }
}

fn check_one(name: &'static str, now: &[Site], path: &Path) -> LawResult {
    // A row written before its law was keyed by a symbol is `path:line`, and it
    // is resolved here, at read time, against the site the tree has on that
    // line. Resolving rather than rewriting is what keeps a branch cut before
    // the rewrite green: it does not have to touch its list at all. A row whose
    // line the tree no longer has is left as it is and shows up as `dead`,
    // exactly as a line-keyed row did before.
    let mut legacy = 0usize;
    let old: Vec<String> = read_rows(path)
        .iter()
        .map(|(k, _)| {
            if is_line_key(k) {
                legacy += 1;
                resolve_line_key(k, now).unwrap_or_else(|| k.clone())
            } else {
                k.clone()
            }
        })
        .collect();
    let now_keys: HashSet<String> = now.iter().map(|s| s.key()).collect();
    let old_keys: HashSet<String> = old.iter().cloned().collect();
    let mut new: Vec<String> = now_keys.difference(&old_keys).cloned().collect();
    let mut dead: Vec<String> = old_keys.difference(&now_keys).cloned().collect();
    new.sort();
    dead.sort();
    let mut duplicates = duplicates_of(&now.iter().map(|s| s.key()).collect::<Vec<_>>());
    duplicates.extend(duplicates_of(&old));
    duplicates.sort();
    let (rebound, rows_without_text) = match path.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
        Some(root) => rebound_rows(root, path),
        None => (Vec::new(), 0),
    };
    let checked = now.len();
    let floor = floor_of(name);
    let below_floor = if checked < floor { Some((floor, checked)) } else { None };
    let (unwitnessed_n, untestable_n, unrecorded_n) = (
        unwitnessed(path),
        count_status(path, "untestable:"),
        // Only a list that has a status column can have a row with none, and
        // `limits` has none any more: the class of a limit lives in
        // `limits-classes.txt` and nowhere else, and the count of sites nobody
        // has classified is made there, against the sites this list names.
        0,
    );
    let (cast_empty, cast_bad, cast_missing) = if name == "castwrite" {
        let (empty, bad) = cast_statuses(path);
        let missing = match path.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            Some(root) => cast_tests_that_are_missing(root, path),
            None => Vec::new(),
        };
        (empty, bad, missing)
    } else {
        (0, Vec::new(), Vec::new())
    };
    let mut ratchet: Vec<(&'static str, usize, usize)> = Vec::new();
    for (key, n) in [
        ("without a witness", unwitnessed_n),
        ("untestable", untestable_n),

        ("without a status", cast_empty),
    ] {
        if let Some(r) = ratchet_of(name, key, n) {
            ratchet.push(r);
        }
    }
    LawResult {
        name,
        checked,
        new,
        dead,
        unwitnessed: unwitnessed_n,
        unrecorded: unrecorded_n,
        untestable: untestable_n,
        duplicates,
        rebound,
        rows_without_text,
        below_floor,
        ratchet,
        bad_status: cast_bad,
        missing_tests: cast_missing,
        legacy,
    }
}

// ------------------------------------------------------------------ lzw

/// Where LZW is decoded, and nowhere else.
///
/// Three containers in this tree carry an LZW stream: PDF (`/LZWDecode`), TIFF
/// (compression 5) and GIF (the picture data). Each hands its own bit order, its
/// own alphabet and its own early-change rule to the one decoder in
/// `sigha-base`, so the decoder has three callers and this list says which. A
/// fourth caller is a new container, which is a decision somebody makes on
/// purpose, not an edit that slips in.
const LZW_DEFINITION: &str = "crates/sigha-base/src/lzw.rs";

/// The decoder's two entry points. `lzw_decode` is the TIFF and PDF one; the
/// `_with` form is the same decoder for a file that states its own alphabet.
const LZW_CALLS: [&str; 2] = ["lzw_decode(", "lzw_decode_with("];

pub fn lzw_sites(files: &[(String, String)]) -> Vec<Site> {
    let mut out = Vec::new();
    for (rel, src) in files {
        if rel == LZW_DEFINITION {
            continue;
        }
        // A call is declared when the function that makes it carries the
        // declaration. The site is a line, and the line moves; the function is
        // what a person means when they say where the decoder is called from.
        let fns = functions(&blank(src));
        for (i, line) in src.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if LZW_CALLS.iter().any(|c| code.contains(c)) {
                let fname = enclosing_fn(src, i + 1);
                let declared = fname.as_deref().is_some_and(|f| {
                    fns.iter().any(|(n, _, body, _)| n == f && body.contains("law!(lzw"))
                });
                let label = symbol_key(rel, fname.as_deref(), line);
                out.push(Site { file: rel.clone(), line: i + 1, label, declared, arms: 1 });
            }
        }
    }
    out.sort();
    out.dedup();
    number_repeats(&mut out);
    out
}

/// A number written the way a `const` writes it: digits, separators, a hex
/// prefix, and a type suffix that is not part of the value.
fn const_value(text: &str) -> Option<u128> {
    // A type suffix is one of a known list, never "any trailing letters":
    // trimming letters turns 0xffff_ffff into 0x, and the check then compares a
    // number that is not in the file.
    const SUFFIX: [&str; 12] = [
        "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
    ];
    let t: String = text.trim().chars().filter(|c| *c != '_').collect();
    let t = t.trim();
    let t = SUFFIX.iter().find_map(|s| t.strip_suffix(s)).unwrap_or(t);
    if let Some(hex) = t.strip_prefix("0x") {
        return u128::from_str_radix(hex, 16).ok();
    }
    t.parse::<u128>().ok()
}

/// The number a file sets `const NAME` to. `None` when the file has no such
/// declaration; `Some(None)` when it has one this cannot read as a number.
fn declared_number(src: &str, name: &str) -> Option<Option<u128>> {
    let needle = format!("const {name}");
    let mut from = 0usize;
    while let Some(pos) = src[from..].find(&needle) {
        let after = from + pos + needle.len();
        from = after;
        match src[after..].chars().next() {
            Some(c) if c == ':' || c == ' ' || c == '\n' => {}
            _ => continue,
        }
        let rest = &src[after..];
        let Some(eq) = rest.find('=') else { return Some(None) };
        let tail = &rest[eq + 1..];
        let Some(semi) = tail.find(';') else { return Some(None) };
        return Some(const_value(&tail[..semi]));
    }
    None
}

/// The shared-limit law: one number, several sites, every site carrying it.
///
/// A row in `limits.txt` is a statement about one place; a row here is a
/// statement about several places at once, and its subject is their equality.
/// Two independent rows carrying the same number would not catch a drift: the
/// extractor would record the new number at one site and know nothing about the
/// other. This law is the only shape that can.
pub fn check_shared_limits(root: &Path) -> LawResult {
    let text = std::fs::read_to_string(root.join("gates/laws/limits-shared.txt")).unwrap_or_default();
    let mut groups = 0usize;
    let mut sites = 0usize;
    let mut new: Vec<String> = Vec::new();
    let mut dead: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let name = parts.next().unwrap_or("").trim().to_string();
        let value = parts.next().unwrap_or("").trim().to_string();
        let list = parts.next().unwrap_or("").trim().to_string();
        if name.is_empty() || value.is_empty() || list.is_empty() {
            new.push(format!("a row that is not NAME, value, sites: {line}"));
            continue;
        }
        let Some(want) = const_value(&value) else {
            new.push(format!("{name}: `{value}` is not a number"));
            continue;
        };
        groups += 1;
        for site in list.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            sites += 1;
            let Ok(src) = std::fs::read_to_string(root.join(site)) else {
                dead.push(format!("{name}: {site} is not a file"));
                continue;
            };
            match declared_number(&src, &name) {
                Some(Some(got)) if got == want => {}
                Some(Some(got)) => {
                    new.push(format!("{name}: {site} says {got}, the group says {want}"))
                }
                Some(None) => dead.push(format!("{name}: {site} declares it without a number")),
                None => dead.push(format!("{name}: {site} has no `const {name}`")),
            }
        }
    }
    // A group is curated, so this check cannot see a duplicated constant that
    // nobody wrote a group for. Say them out loud: a name written in more than
    // one file, carrying one value, with no group, is either a group nobody cut
    // or two concepts wearing one name. It is a note, not a failure: `MAX_DEPTH`
    // is ten definitions of eight concepts and must not turn the gate red.
    let mut covered: HashSet<String> = HashSet::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if let Some(name) = line.split('\t').next() {
            covered.insert(name.trim().to_string());
        }
    }
    let mut seen: HashMap<String, Vec<u128>> = HashMap::new();
    for (_, src) in tree(root) {
        for line in src.lines() {
            let t = line.trim_start();
            let t = t.strip_prefix("pub ").unwrap_or(t);
            let Some(rest) = t.strip_prefix("const ") else { continue };
            let Some((name, tail)) = rest.split_once(':') else { continue };
            let Some(eq) = tail.find('=') else { continue };
            let Some(semi) = tail[eq..].find(';') else { continue };
            if let Some(v) = const_value(&tail[eq + 1..eq + semi]) {
                seen.entry(name.trim().to_string()).or_default().push(v);
            }
        }
    }
    let mut unknown: Vec<(String, u128, usize)> = seen
        .into_iter()
        .filter(|(name, values)| values.len() > 1 && !covered.contains(name) && values.iter().all(|v| *v == values[0]))
        .map(|(name, values)| (name, values[0], values.len()))
        .collect();
    unknown.sort();
    // A ratchet, not a list of warnings: the number is written down, the gate
    // fails when it grows, and it is lowered when a group is cut. Forty-eight
    // lines printed every run is a line nobody reads.
    let recorded_text = std::fs::read_to_string(root.join("gates/laws/limits-shared-unknown.txt")).unwrap_or_default();
    let recorded = recorded_text
        .lines()
        .find_map(|l| l.trim().strip_prefix("# unknown:"))
        .and_then(|n| n.trim().parse::<usize>().ok());
    match recorded {
        None => new.push("gates/laws/limits-shared-unknown.txt does not record `# unknown: <n>`".to_string()),
        Some(n) if unknown.len() > n => new.push(format!(
            "{} consts are written in more than one file with one value and no group; the file records {n}. Cut a group, or write the new number down",
            unknown.len()
        )),
        Some(n) if unknown.len() < n => dead.push(format!(
            "{} consts are written twice with no group; the file records {n}. Lower the number",
            unknown.len()
        )),
        _ => {}
    }
    println!(
        "xtask laws: limits-shared: {} consts written in more than one file with one value and no group (recorded {})",
        unknown.len(),
        recorded.map(|n| n.to_string()).unwrap_or_else(|| "none".to_string())
    );
    let floor = floor_of("limits-shared");
    let below_floor = if groups < floor { Some((floor, groups)) } else { None };
    let duplicates = duplicates_of(&new);
    LawResult {
        name: "limits-shared",
        checked: groups,
        new,
        dead,
        unwitnessed: sites,
        unrecorded: 0,
        untestable: 0,
        duplicates,
        rebound: Vec::new(),
        rows_without_text: 0,
        below_floor,
        ratchet: ratchet_of("limits-shared", "consts written twice", unknown.len())
            .into_iter()
            .collect(),
        bad_status: Vec::new(),
        missing_tests: Vec::new(),
        legacy: 0,
    }
}

/// The lists that are gone, and what holds what they held.
///
/// `castwrite` counted the narrowings in the writers by `file:line`. `casts` now
/// holds every narrowing clippy can prove can lose bits, with a reason on each,
/// and it holds all 172 of `castwrite`'s rows - and the two that were left over
/// were wrong: `jpeg_write.rs` `n as u16` widens a `u8`, and `shaper_gpos.rs`
/// `value as i16` keeps the width and only changes the sign. A list with no
/// value left is a hazard, because the next person trusts it.
pub const RETIRED: &[(&str, &str)] = &[(
    "castwrite",
    "the `casts` list holds those sites, and the two rows that did not match it were \
     false positives",
)];

/// The gate's view: check every list and return the results, printing the
/// number each law counted. A law without a number is a slogan.
pub fn check(root: &Path) -> Vec<LawResult> {
    let (_castwrite, catchall, halfmb, lzw, limits, declared) = extract(root);
    let files = tree_files(root);
    let kinds = kinds(root);
    vec![
        catchall_declared(&catchall, &declared),
        declared_list("lzw", &lzw, count_strays("lzw", &lzw, &files)),
        declared_list("halfmb", &halfmb, sentence_strays(&halfmb, &files, "halfmb")),
        declared_list("kinds", &kinds, sentence_strays(&kinds, &files, "kinds")),
        check_limits_classes(root, &limits),
        check_one("limits", &limits, &root.join("gates/laws/limits.txt")),
        check_readers(root, &tree(root)),
        check_shared_limits(root),
    ]
}

pub fn report(results: &[LawResult]) -> bool {
    let mut ok = true;
    for (name, why) in RETIRED {
        println!("xtask laws: {name} is retired: {why}");
    }
    for r in results {
        // `new` is a list of sites the law's file does not hold, in every law
        // but one. `limits-shared` counts consts rather than sites, and its
        // `new` carries the sentences that say what is wrong with the count, so
        // the site wording printed its length as "not in the list" - a count of
        // something that law does not have, printed beside the sentence that
        // already says it. That law says what it counted and what it found.
        if r.name == "limits-shared" {
            println!(
                "xtask laws: limits-shared: {} consts grouped, {} problems, {} dead entries",
                r.checked,
                r.new.len(),
                r.dead.len()
            );
        } else if r.name == "catchall" {
            println!(
                "xtask laws: catchall: {} sites checked, {} with an arm that carries no declaration, {} declarations where no such arm is",
                r.checked, r.new.len(), r.dead.len()
            );
        } else if r.name == "limits-classes" {
            println!(
                "xtask laws: limits-classes: {} rows, {} classified against the walk, {} off the walk, {} naming no site this walk finds; {} sites the limits list names have no class",
                r.checked,
                r.checked - r.untestable - r.dead.len(),
                r.untestable,
                r.dead.len(),
                r.unwitnessed
            );
            println!(
                "xtask laws: limits-classes: {} sites carry a declaration beside the code",
                r.unrecorded
            );
        } else if matches!(r.name, "lzw" | "halfmb" | "kinds") {
            println!(
                "xtask laws: {}: {} sites checked, {} carrying no declaration, {} declarations where no site is",
                r.name,
                r.checked,
                r.new.len(),
                r.dead.len()
            );
        } else {
            println!(
                "xtask laws: {}: {} sites checked, {} not in the list, {} dead entries",
                r.name, r.checked, r.new.len(), r.dead.len()
            );
        }
        if r.unrecorded > 0 && r.name != "limits-classes" {
            println!(
                "xtask laws: {}: {} rows with no status recorded (nobody has examined them)",
                r.name, r.unrecorded
            );
        }
        if r.legacy > 0 {
            let pin = legacy_pin_of(r.name);
            println!(
                "xtask laws: {}: {} rows keyed by a line, {pin} allowed; a new row names the symbol, not the line",
                r.name, r.legacy
            );
            if r.legacy > pin {
                eprintln!(
                    "xtask laws: {}: a row keyed by a line was added: {} now, {pin} allowed.                      The row has to name `path::fn` and the code on its line",
                    r.name, r.legacy
                );
            }
        }
        let (undeclared, stray) = if r.name == "catchall" {
            ("no law", "stray ")
        } else {
            ("new    ", "gone   ")
        };
        for s in &r.new {
            eprintln!("xtask laws: {undeclared} {s}");
        }
        for s in &r.dead {
            eprintln!("xtask laws: {stray} {s}");
        }
        if r.name == "readers" {
            println!(
                "xtask laws: readers: {} readers with no recorded foreign fixture",
                r.unwitnessed
            );
        }
        if r.name == "limits-shared" {
            println!(
                "xtask laws: limits-shared: {} groups over {} sites, each site carrying the group's number",
                r.checked, r.unwitnessed
            );
        }
        if r.name == "castwrite" {
            let empty = r
                .ratchet
                .iter()
                .find(|(w, _, _)| *w == "castwrite:without a status")
                .map(|(_, n, _)| *n)
                .unwrap_or(0);
            println!(
                "xtask laws: castwrite: {empty} of {} casts with no status; the column takes guarded:, test:, untestable:, not-a-cast-risk:",
                r.checked
            );
        }
        for b in &r.bad_status {
            eprintln!("xtask laws: status   {b}");
        }
        for m in &r.missing_tests {
            eprintln!("xtask laws: test     {m}");
        }
        for b in &r.rebound {
            eprintln!("xtask laws: {b}");
        }
        if r.rows_without_text > 0 {
            eprintln!(
                "xtask laws: {}: {} rows with no line text, so a row that rebounds is invisible",
                r.name, r.rows_without_text
            );
        }
        for d in &r.duplicates {
            eprintln!("xtask laws: twice    {d}");
        }
        if let Some((floor, found)) = r.below_floor {
            eprintln!(
                "xtask laws: {}: {found} sites, below its floor of {floor}: the collector stopped matching, or the floor is wrong and lowering it is a decision",
                r.name
            );
        }
        for (what, now, pin) in &r.ratchet {
            if now > pin {
                eprintln!("xtask laws: {}: {now} {what}, past the pin of {pin}", r.name);
            }
        }
        if !r.ok() {
            ok = false;
            // The list is the one file the fix touches, and the command that rewrites it is
            // the whole difference between a five-second repair and a fifteen-minute CI round
            // trip. A law whose failure does not say how to satisfy it is a puzzle.
            match r.name {
                // Declared in the code: the fix is at the arm, and there is no
                // file to regenerate.
                "catchall" => eprintln!(
                    "xtask laws: catchall is declared where the arm is: put `sigha_base::law!(catchall);` \
                     as the first statement of the `_` arm's block, and take out a declaration that has no arm"
                ),
                "halfmb" | "kinds" => eprintln!(
                    "xtask laws: {} is declared at the site: the sentence in `law!({}, ...)` has to be the one this gate computes, or the site is not declared and the sentence names nothing",
                    r.name, r.name
                ),
                "lzw" => eprintln!(
                    "xtask laws: lzw is declared in the function that calls the decoder: `law!(lzw);` is a statement in that function, one per call site in the file"
                ),
                "limits-classes" => eprintln!(
                    "xtask laws: limits-classes is keyed by the sites `cargo xtask laws --list limits` prints, with the whitespace taken out. A row whose guard the walk cannot see is marked `off-walk` and counted against the pin; a class word outside the set is refused"
                ),
                // These two carry a column a person writes - the witness for a limit, the
                // provenance for a reader - so the tool prints the keyed rows and the column
                // has to be carried across. A blind redirect would delete those columns.
                _ => eprintln!(
                    "xtask laws: {} is keyed by the rows `cargo xtask laws --list {}` prints; \
                     its second column is written by hand and has to be carried across, so there \
                     is no redirect that rewrites it",
                    r.name, r.name
                ),
            }
        }
    }
    if !ok {
        eprintln!(
            "xtask laws: a site that is not in gates/laws is a decision nobody wrote down; \
             a site in gates/laws that the tree no longer has is a list that stopped being true"
        );
    }
    ok
}

/// `cargo xtask laws [--check] [--list castwrite|catchall] [--root DIR]`
pub fn run(args: &[String]) -> i32 {
    let mut check_mode = false;
    let mut rewrite = false;
    let mut write = false;
    let mut list: Option<String> = None;
    let mut sites_of: Option<String> = None;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check_mode = true,
            "--rewrite-keys" => rewrite = true,
            "--write" => write = true,
            "--list" => {
                i += 1;
                if i < args.len() {
                    list = Some(args[i].clone());
                }
            }
            // Every site a law finds, with the line it found it on. A law whose
            // record moves from a file to the site has to know where each site
            // sits before it can say what the move costs, and the line is the
            // one thing the key does not carry.
            "--sites" => {
                i += 1;
                if i < args.len() {
                    sites_of = Some(args[i].clone());
                }
            }
            "--root" => {
                i += 1;
                if i < args.len() {
                    root = PathBuf::from(&args[i]);
                }
            }
            other => {
                eprintln!("laws: unknown argument `{other}`");
                eprintln!(
                    "usage: cargo xtask laws [--check] [--list castwrite|catchall|halfmb|lzw] \
                     [--rewrite-keys [--write]] [--root DIR]"
                );
                return 2;
            }
        }
        i += 1;
    }
    let (castwrite, catchall, halfmb, lzw, limits, _declared) = extract(&root);
    if rewrite {
        // In place, not through a redirect: `castwrite` carries a second column a
        // person wrote, and `> gates/laws/castwrite.txt` deletes it. A row the
        // tree has no site for is printed and left exactly as it is, because a
        // key nobody could resolve is a question for a person, not a delete.
        let mut unresolved = 0usize;
        for (name, sites) in [
            ("castwrite", &castwrite),
            ("catchall", &catchall),
            ("lzw", &lzw),
        ] {
            let path = root.join(format!("gates/laws/{name}.txt"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                eprintln!("laws: no list at {}", path.display());
                return 2;
            };
            let (out, changed, missing) = rewrite_rows(&text, sites);
            println!(
                "xtask laws: {name}: {changed} rows named a line, {} left as they are",
                missing.len()
            );
            for k in &missing {
                eprintln!("xtask laws: {name}: no site on {k}; the row is left as it is");
            }
            unresolved += missing.len();
            if write
                && let Err(e) = std::fs::write(&path, out) {
                    eprintln!("laws: cannot write {}: {e}", path.display());
                    return 2;
                }
        }
        if !write {
            println!("xtask laws: nothing written; pass --write to rewrite the lists in place");
        }
        return if unresolved > 0 { 1 } else { 0 };
    }
    if let Some(which) = sites_of {
        let sites = match which.as_str() {
            "castwrite" => &castwrite,
            "catchall" => &catchall,
            "halfmb" => &halfmb,
            "lzw" => &lzw,
            "limits" => &limits,
            other => {
                eprintln!("laws: --sites knows castwrite, catchall, halfmb, lzw, limits; not `{other}`");
                return 2;
            }
        };
        for s in sites {
            let src = std::fs::read_to_string(root.join(&s.file)).unwrap_or_default();
            let f = enclosing_fn(&src, s.line).unwrap_or_else(|| "-".to_string());
            println!("{}:{}\t{}\t{}", s.file, s.line, f, s.label);
        }
        return 0;
    }
    if let Some(which) = list {
        // Every one of these lists is a walk over the source, not a proof, and a
        // green list is not a proven property. The header is printed from here
        // rather than written into the file by hand, because
        // `--list X > gates/laws/X.txt` deletes anything a hand put there.
        println!("# {which}: a check on the source, not a proof.");
        println!("# A row here means no test has shown this is broken, not that it is proven.");
        if which == "shared-unknown" {
            let mut seen: HashMap<String, Vec<u128>> = HashMap::new();
            for (_, src) in tree(&root) {
                for line in src.lines() {
                    let t = line.trim_start();
                    let t = t.strip_prefix("pub ").unwrap_or(t);
                    let Some(rest) = t.strip_prefix("const ") else { continue };
                    let Some((name, tail)) = rest.split_once(':') else { continue };
                    let Some(eq) = tail.find('=') else { continue };
                    let Some(semi) = tail[eq..].find(';') else { continue };
                    if let Some(v) = const_value(&tail[eq + 1..eq + semi]) {
                        seen.entry(name.trim().to_string()).or_default().push(v);
                    }
                }
            }
            let covered_text = std::fs::read_to_string(root.join("gates/laws/limits-shared.txt")).unwrap_or_default();
            let covered: HashSet<String> = covered_text
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .filter_map(|l| l.split('\t').next().map(|n| n.trim().to_string()))
                .collect();
            let mut out: Vec<String> = seen
                .into_iter()
                .filter(|(n, v)| v.len() > 1 && v.iter().all(|x| *x == v[0]) && !covered.contains(n))
                .map(|(n, v)| format!("{n}\t{}\t{} files", v[0], v.len()))
                .collect();
            out.sort();
            for l in &out {
                println!("{l}");
            }
            eprintln!("-- {} consts written twice", out.len());
            return 0;
        }
        if which == "readers" {
            let files = tree(&root);
            for reader in readers(&files) {
                let where_ = match call_site(&files, &reader) {
                    Some(here) => format!("on-path: {here}"),
                    None => "off-path: no caller in the tree".to_string(),
                };
                println!("{reader}\t{where_}");
            }
            return 0;
        }
        let sites = match which.as_str() {
            "castwrite" => &castwrite,
            "catchall" => &catchall,
            "halfmb" => &halfmb,
            "lzw" => &lzw,
            "limits" => &limits,
            other => {
                eprintln!("laws: no list named `{other}`");
                eprintln!("laws: the lists are castwrite, catchall, halfmb, lzw");
                return 2;
            }
        };
        for s in sites {
            println!("{}", s.key());
        }
        eprintln!("-- {} sites in {}", sites.len(), which);
        return 0;
    }
    if check_mode || args.is_empty() {
        let results = check(&root);
        let ok = report(&results);
        return if ok { 0 } else { 1 };
    }
    0
}

#[cfg(test)]
mod halfmb_tests {
    use super::halfmb_sites;

    const STATE: &str = "pub struct MbState {\n    pub kind: Option<u8>,\n    pub mvd_abs: [[u32; 16]; 2],\n}\n";

    fn tree(src: &str) -> Vec<(String, String)> {
        vec![
            ("src/mb.rs".to_string(), STATE.to_string()),
            ("src/p.rs".to_string(), src.to_string()),
        ]
    }

    const PARSER: &str = r#"
impl P {
    fn mvd_inc(&self, cells: &[Cell], p: usize) -> usize {
        self.abs_mvd(cells[p].x)
    }

    fn abs_mvd(&self, gx: usize) -> u32 {
        let m = self.mb_at(gx, 0);
        m.mvd_abs[0][0]
    }

    fn parse_inter(&mut self) {
        let cells = vec![Cell { x: 0 }];
        for p in 0..cells.len() {
            let inc = self.mvd_inc(&cells, p);
        }
        st.mvd_abs = [[0; 16]; 2];
    }
}
"#;

    #[test]
    fn a_state_field_written_after_the_helper_call_is_a_site() {
        let sites: Vec<String> = halfmb_sites(&tree(PARSER)).into_iter().map(|s| s.key()).collect();
        assert_eq!(sites.len(), 1, "{sites:?}");
        assert!(sites[0].contains(":parse_inter:mvd_abs"), "{sites:?}");
        assert!(sites[0].contains("@"), "the bound line is not in the label: {sites:?}");
    }

    /// The old check was satisfied by the zero-initialization of the state
    /// struct, which sits before the call by construction. In `cabac_p.rs` that
    /// bound the site to `:484` and never looked at the write at `:498`. An
    /// initialization is not a site, so a fixture whose only assignment before
    /// the call is a zero-init is a site, and the reason says which.
    #[test]
    fn a_zero_initialization_before_the_call_is_not_a_write() {
        let init_only = PARSER.replace(
            "        let cells = vec![Cell { x: 0 }];",
            "        st.mvd_abs = [[0; 16]; 2];\n        let cells = vec![Cell { x: 0 }];",
        );
        assert_ne!(init_only, PARSER);
        let sites: Vec<String> =
            halfmb_sites(&tree(&init_only)).into_iter().map(|s| s.key()).collect();
        assert_eq!(sites.len(), 1, "a zero-init must not satisfy the law: {sites:?}");
        assert!(
            sites[0].contains("only an initialization"),
            "the site should say that nothing but an init was written: {sites:?}"
        );
    }

    #[test]
    fn the_same_field_written_before_the_helper_call_is_not_a_site() {
        let moved = PARSER.replace(
            "        let cells = vec![Cell { x: 0 }];",
            "        st.mvd_abs[0][0] = 1;\n        let cells = vec![Cell { x: 0 }];",
        );
        assert_ne!(moved, PARSER);
        assert!(halfmb_sites(&tree(&moved)).is_empty());
    }

    #[test]
    fn a_cells_helper_that_never_asks_for_a_macroblock_is_not_one() {
        let placer = r#"
impl P {
    fn place_inter(&mut self, cells: &[Cell]) {
        for c in cells { let _ = c.x; }
    }

    fn build(&mut self) {
        self.place_inter(&cells);
        st.mvd_abs = [[0; 16]; 2];
    }
}
"#;
        assert!(halfmb_sites(&tree(placer)).is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row written twice is a set comparison that cannot see the second
    /// write: the list says it covers one site, the file covers two, and both
    /// were green.
    #[test]
    fn a_row_written_twice_is_named() {
        let keys = vec!["a.rs:1".to_string(), "b.rs:2".to_string(), "a.rs:1".to_string()];
        assert_eq!(duplicates_of(&keys), vec!["a.rs:1 (x2)".to_string()]);
    }

    /// The ratchet fires in the direction that matters: one more than the pin.
    #[test]
    fn the_ratchet_names_a_number_past_its_pin() {
        let (what, now, pin) =
            ratchet_of("limits-classes", "sites with no class", 496).expect("pinned");
        assert_eq!(what, "limits-classes:sites with no class");
        assert!(now > pin, "496 is past the pin of {pin}");
    }

    /// A bare set of variant names is matched against every definition of the
    /// name, not only the first one the walk reached.
    ///
    /// `Class` is defined five times in this tree and only one of those
    /// definitions carries RLO and LRO. While that one lived in
    /// crates/sigha-base/src/bidi.rs the walk reached it first and the site was
    /// recorded. When it moved to crates/sigha-text/src/bidi.rs, the walk
    /// reached crates/sigha-base/src/mesh/loss.rs first, tested that definition,
    /// found no RLO in it, and stopped: the site stopped being recorded and its
    /// row in the catch-all list read dead. That list is a declaration at the arm
    /// now, and the same stop would leave an arm that answers for a shape it does
    /// not know with no declaration - which is the same failure, one direction on.
    #[test]
    fn a_bare_variant_set_is_matched_against_every_definition_of_the_name() {
        let mut index: EnumIndex = HashMap::new();
        index.insert(
            "Class".to_string(),
            vec![
                (
                    "crates/sigha-base/src/mesh/loss.rs".to_string(),
                    vec!["NothingLost".to_string(), "TextOnly".to_string(), "ReEncoded".to_string()],
                ),
                (
                    "crates/sigha-text/src/bidi.rs".to_string(),
                    vec!["L".to_string(), "R".to_string(), "RLO".to_string(), "LRO".to_string()],
                ),
            ],
        );
        let got = enum_for_arm(&["RLO", "LRO", "_"], &index, "crates/sigha-text/src/bidi.rs");
        assert_eq!(
            got,
            Some(("Class".to_string(), 4)),
            "the arm names RLO and LRO, which are in the second definition of Class"
        );
    }
}

#[cfg(test)]
mod cast_status_tests {
    use super::{cast_statuses, cast_tests_that_are_missing};

    /// A scratch tree: `root/gates/laws/castwrite.txt` and one test file.
    fn tree(list: &str, test_src: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "laws-cast-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("gates/laws")).unwrap();
        std::fs::create_dir_all(root.join("crates/x/tests")).unwrap();
        std::fs::write(root.join("gates/laws/castwrite.txt"), list).unwrap();
        std::fs::write(root.join("crates/x/tests/casts.rs"), test_src).unwrap();
        root
    }

    /// The four statuses are the column's whole vocabulary, and a row with one
    /// of them is not counted as unexamined.
    #[test]
    fn the_four_statuses_are_accepted() {
        let root = tree(
            "# generated\na.rs:1\tguarded: checked against the field width\n\
             b.rs:2\ttest: crates/x/tests/casts.rs::a_cast_fits\n\
             c.rs:3\tuntestable: the width is a const the test cannot reach\n\
             d.rs:4\tnot-a-cast-risk: the value is a u8 widened to u32\n",
            "fn a_cast_fits() {}\n",
        );
        let path = root.join("gates/laws/castwrite.txt");
        let (empty, bad) = cast_statuses(&path);
        assert_eq!(empty, 0, "every row carries a status");
        assert!(bad.is_empty(), "the four statuses are the vocabulary: {bad:?}");
        assert!(cast_tests_that_are_missing(&root, &path).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Anything else in the column is free text, and free text is what the
    /// column was added to end.
    #[test]
    fn a_status_outside_the_four_is_named() {
        let root = tree("a.rs:1\tlooks fine to me\n", "");
        let path = root.join("gates/laws/castwrite.txt");
        let (empty, bad) = cast_statuses(&path);
        assert_eq!(empty, 0);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("a.rs:1: status `looks fine to me`"), "{bad:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A row that says a test covers the cast has to name a test the tree has.
    #[test]
    fn a_test_row_naming_a_missing_test_is_named() {
        let root = tree(
            "a.rs:1\ttest: crates/x/tests/casts.rs::a_cast_fits\n\
             b.rs:2\ttest: crates/x/tests/casts.rs::a_test_that_was_renamed\n\
             c.rs:3\ttest: crates/x/tests/casts.rs\n",
            "fn a_cast_fits() {}\n",
        );
        let path = root.join("gates/laws/castwrite.txt");
        let missing = cast_tests_that_are_missing(&root, &path);
        assert_eq!(missing.len(), 2, "{missing:?}");
        assert!(missing[0].starts_with("b.rs:2: `test: crates/x/tests/casts.rs::a_test_that_was_renamed`"));
        assert!(missing[1].starts_with("c.rs:3: `test: crates/x/tests/casts.rs` is not"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An empty column is counted, because the count is the ratchet.
    #[test]
    fn an_empty_column_is_counted() {
        let root = tree("a.rs:1\nb.rs:2\n", "");
        let (empty, bad) = cast_statuses(&root.join("gates/laws/castwrite.txt"));
        assert_eq!(empty, 2);
        assert!(bad.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod limits_scan_tests {
    use super::limit_sites;

    /// A limit written below a `#[cfg(test)]` item is a limit the extractor has to
    /// see. Cutting the file at the first `#[cfg(test)]` hid every row under it, and
    /// the gate went on reporting a number for a tree it had not finished reading:
    /// nineteen rows were lost that way.
    #[test]
    fn a_limit_below_a_test_item_is_still_read() {
        let src = r#"
pub const MAX_CANVAS_PIXELS: u64 = 1_000_000;

#[cfg(test)]
fn helper() -> u64 {
    1_000_000
}

pub fn fits(w: u64, h: u64) -> bool {
    w * h <= MAX_CANVAS_PIXELS
}
"#;
        let sites = limit_sites(&[("src/canvas.rs".to_string(), src.to_string())]);
        assert!(
            sites.iter().any(|s| s.label.contains("MAX_CANVAS_PIXELS")),
            "the comparison below a #[cfg(test)] item was not read: {:?}",
            sites.iter().map(|s| &s.label).collect::<Vec<_>>()
        );
    }

    /// The other direction: an assert inside the test module is about the code, not
    /// a limit on what the tool accepts, so it is not a row.
    #[test]
    fn an_assert_inside_the_test_module_is_not_a_row() {
        let src = r#"
pub const MAX_DEPTH: usize = 512;

#[cfg(test)]
mod tests {
    #[test]
    fn deep() {
        assert!(super::MAX_DEPTH > 100);
    }
}
"#;
        let sites = limit_sites(&[("src/deep.rs".to_string(), src.to_string())]);
        assert!(
            !sites.iter().any(|s| s.label.contains("assert")),
            "an assert inside the test module became a row: {:?}",
            sites.iter().map(|s| &s.label).collect::<Vec<_>>()
        );
    }

    /// A comment that names the attribute is prose about the code, not a module.
    /// Read from the raw source, the line below opened a test module at the
    /// comment and closed it at the end of `fits`, so the comparison inside it was
    /// skipped and the law went on saying it had read the file.
    #[test]
    fn a_comment_that_names_the_attribute_does_not_hide_the_limit_below_it() {
        let src = r#"
// Pinned with a `const` assertion outside #[cfg(test)], so a plain cargo check
// reads the number and a test run is not the gate.
pub const MAX_CANVAS_PIXELS: u64 = 1_000_000;

pub fn fits(w: u64, h: u64) -> bool {
    w * h <= MAX_CANVAS_PIXELS
}
"#;
        let sites = limit_sites(&[("src/canvas.rs".to_string(), src.to_string())]);
        assert!(
            sites.iter().any(|s| s.label.contains("MAX_CANVAS_PIXELS")),
            "the comparison below a comment that names the attribute was not read: {:?}",
            sites.iter().map(|s| &s.label).collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    const SOURCE: &str = "\
fn first(a: u32) -> u8 {
    let x = a as u8;
    x
}

impl Thing {
    fn second(&self) -> u8 {
        let y = self.n as u8;
        y
    }
}
";

    fn site(file: &str, line: usize, label: &str) -> Site {
        Site { file: file.to_string(), line, label: label.to_string(), declared: false, arms: 1 }
    }

    fn scratch(name: &str, list: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("laws-key-{name}"));
        let dir = root.join("gates/laws");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        std::fs::write(dir.join("lzw.txt"), list).expect("the list");
        root.join("gates/laws/lzw.txt")
    }

    #[test]
    fn a_line_is_named_by_the_function_around_it() {
        assert_eq!(enclosing_fn(SOURCE, 2).as_deref(), Some("first"));
        assert_eq!(enclosing_fn(SOURCE, 8).as_deref(), Some("second"));
        // A site written on the signature line itself is not inside a function
        // by this rule: the scan only accepts a line less indented than the site,
        // and the signature is the site. It falls back to `file:line` and the
        // rewrite names it, which is the honest answer - there is no site on a
        // signature line in the tree today, so the rule is not stretched for one.
        assert_eq!(enclosing_fn(SOURCE, 1), None);
        // A line at the top of the file is inside nothing, and a key that names
        // nothing is reported rather than guessed.
        assert_eq!(enclosing_fn(SOURCE, 0), None);
    }

    #[test]
    fn a_symbol_key_does_not_move_when_the_line_does() {
        let before = symbol_key("src/a.rs", enclosing_fn(SOURCE, 2).as_deref(), "    let x = a as u8;");
        let shifted = format!("// one\n// two\n// three\n{SOURCE}");
        let after = symbol_key("src/a.rs", enclosing_fn(&shifted, 5).as_deref(), "    let x = a as u8;");
        assert_eq!(before, after, "the key moved with the line");
        assert_eq!(before, "src/a.rs::first | let x = a as u8;");
    }

    #[test]
    fn a_line_key_is_only_a_path_and_a_number() {
        assert!(is_line_key("src/pdf.rs:1507"));
        assert!(!is_line_key("src/pdf.rs::read | let dict = match params {"));
        assert!(!is_line_key("src/a.rs"));
        assert!(!is_line_key("src/a.rs:x"));
    }

    #[test]
    fn a_line_row_resolves_to_the_site_on_that_line() {
        let sites = vec![
            site("src/a.rs", 2, "src/a.rs::first | let x = a as u8;"),
            site("src/a.rs", 8, "src/a.rs::second | let y = self.n as u8;"),
        ];
        assert_eq!(
            resolve_line_key("src/a.rs:8", &sites).as_deref(),
            Some("src/a.rs::second | let y = self.n as u8;")
        );
        // A line the tree no longer has is not resolved, and the row is then
        // left to show up as dead rather than being folded into a neighbour.
        assert_eq!(resolve_line_key("src/a.rs:3", &sites), None);
    }

    #[test]
    fn rewriting_a_list_twice_gives_the_same_file() {
        let sites = vec![
            site("src/a.rs", 2, "src/a.rs::first | let x = a as u8;"),
            site("src/a.rs", 8, "src/a.rs::second | let y = self.n as u8;"),
        ];
        let list = "# a list\n\nsrc/a.rs:2\tguarded: the value fits\nsrc/a.rs:8\n";
        let (once, changed, missing) = rewrite_rows(list, &sites);
        assert_eq!(changed, 2);
        assert!(missing.is_empty(), "{missing:?}");
        // The column a person wrote is still there, and the comment and the
        // blank line are still there.
        assert!(once.contains("src/a.rs::first | let x = a as u8;\tguarded: the value fits"), "{once}");
        assert!(once.starts_with("# a list\n\n"), "{once}");
        let (twice, changed_again, _) = rewrite_rows(&once, &sites);
        assert_eq!(changed_again, 0);
        assert_eq!(once, twice);
    }

    #[test]
    fn a_row_the_tree_has_no_site_for_is_left_where_it_is() {
        let sites = vec![site("src/a.rs", 2, "src/a.rs::first | let x = a as u8;")];
        let (out, changed, missing) = rewrite_rows("src/a.rs:99\n", &sites);
        assert_eq!(out, "src/a.rs:99\n");
        assert_eq!(changed, 0);
        assert_eq!(missing, vec!["src/a.rs:99".to_string()]);
    }

    #[test]
    fn the_same_key_twice_is_numbered() {
        let mut sites = vec![
            site("src/a.rs", 2, "src/a.rs::first | let x = a as u8;"),
            site("src/a.rs", 3, "src/a.rs::first | let x = a as u8;"),
        ];
        number_repeats(&mut sites);
        let keys: Vec<String> = sites.iter().map(|s| s.key()).collect();
        assert_eq!(keys[1], format!("{} #2", keys[0]));
    }

    #[test]
    fn a_symbol_row_is_not_legacy_and_a_line_row_past_the_pin_fails() {
        let sites = vec![
            site("src/a.rs", 2, "src/a.rs::first | let x = a as u8;"),
            site("src/a.rs", 8, "src/a.rs::second | let y = self.n as u8;"),
            site("src/a.rs", 9, "src/a.rs::second | y"),
        ];
        let symbol = sites.iter().map(|s| s.key()).collect::<Vec<_>>().join("\n") + "\n";
        let path = scratch("symbol", &symbol);
        let res = check_one("lzw", &sites, &path);
        assert_eq!(res.legacy, 0, "a symbol row counted as a line row");
        assert!(res.ok(), "{:?} {:?} {:?}", res.new, res.dead, res.duplicates);

        // The pin is what the list holds today; one row past it is a row that
        // named a line when the list had stopped doing that.
        let pin = legacy_pin_of("lzw");
        let rows = (0..pin + 1).map(|_| "src/a.rs:2".to_string()).collect::<Vec<_>>().join("\n") + "\n";
        let path = scratch("line", &rows);
        let res = check_one("lzw", &sites, &path);
        assert_eq!(res.legacy, pin + 1);
        assert!(!res.ok());
    }

    #[test]
    fn a_line_number_in_a_column_is_counted() {
        let root = std::env::temp_dir().join("laws-key-columns");
        let dir = root.join("gates/laws");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let path = dir.join("readers.txt");
        std::fs::write(
            &path,
            "src/a.rs\tgap: none\ton-path: src/b.rs:22\n\
             src/c.rs\tgap: none\toff-path: no caller in the tree\n\
             # src/d.rs\tgap: none\ton-path: src/e.rs:1\n",
        )
        .expect("the list");
        // The commented row is a note, not a row, and does not count.
        assert_eq!(line_refs_in_columns(&path), 1);
    }
}

#[cfg(test)]
mod caller_scope_tests {
    use super::call_site;

    fn tree(caller: &str) -> Vec<(String, String)> {
        vec![
            ("crates/x/src/read.rs".to_string(), "pub fn decode(d: &[u8]) -> u8 { d[0] }".to_string()),
            (caller.to_string(), "fn main() { let _ = x::read::decode(&[1]); }".to_string()),
        ]
    }

    #[test]
    fn an_example_is_not_a_caller() {
        // A benchmark in `crates/x/examples/` used to make `laws` red without a
        // line of production code changing, and the fix a person reaches for
        // then is to delete the benchmark.
        assert_eq!(call_site(&tree("crates/x/examples/bench.rs"), "crates/x/src/read.rs"), None);
        assert_eq!(call_site(&tree("crates/x/benches/bench.rs"), "crates/x/src/read.rs"), None);
        assert_eq!(
            call_site(&tree("crates/y/src/use_it.rs"), "crates/x/src/read.rs").as_deref(),
            Some("crates/y/src/use_it.rs:1")
        );
    }
}
