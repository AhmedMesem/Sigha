//! `laws`: the named-site lists the gate holds by name.
//!
//! A counter lets a new site in when an old one leaves. A named list does not:
//! every site is written down in `gates/laws/*.txt`, and the check compares the
//! tree against the file in both directions. A site that appears and is not in
//! the list fails, and a listed site that is no longer in the tree also fails,
//! because a list that keeps a dead entry stops being a record of the tree.
//!
//! Two lists are wired into the gate, and both are the shape the laws audit
//! found mechanically decidable:
//!
//! - `castwrite`: a narrowing `as` in a writer, where the field width is the
//!   writer's contract and the row either checks it or does not.
//! - `catchall`: a `match` on an enum with more than two variants whose `_` arm
//!   answers `Ok(..)` or `None` without naming what it skipped.
//!
//! The third shape the audit named, an arm whose body does nothing, is not here
//! on purpose: its rule cannot tell "not mine to handle" from "cannot happen",
//! and a law that fails on a correct arm gets deleted in its first week. It
//! stays a documented list for review.
//!
//! The extractors are a port of `laws_list.py`, which cut the two lists. The
//! port and the Python agree site for site on the tree the lists were cut on;
//! that agreement is the only reason either can be trusted as a spec.

use std::collections::{HashMap, HashSet};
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
}

impl Site {
    fn key(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// One list's result: how many sites the tree has, and how the list disagrees.
pub struct LawResult {
    pub name: &'static str,
    pub checked: usize,
    pub new: Vec<String>,
    pub dead: Vec<String>,
}

impl LawResult {
    fn ok(&self) -> bool {
        self.new.is_empty() && self.dead.is_empty()
    }
}

// ---------------------------------------------------------------- the scanner

/// Comments and string or character literals become spaces, so a `<<` inside a
/// doc comment is not a shift. Length is preserved, so line numbers survive.
fn blank(src: &str) -> String {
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

fn test_spans(src: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = src.split('\n').collect();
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
        return Some((name, defs[0].1.len()));
    }
    if named.is_empty() && !bare.is_empty() {
        // The more-than-two rule is no longer the law's premise - the law names
        // every catch-all arm whose match names an enum, whatever its size. It
        // survives here, for disambiguation only: a bare set of variant names is
        // a name match against the whole tree, and a small enum shares its names
        // with half of it (Ok/Err, Some/None, Text/El), so a set that fits more
        // than one enum is not evidence of any of them.
        let mut hits: Vec<(String, usize)> = Vec::new();
        for (name, defs) in index.iter() {
            let Some(d) = defs.iter().find(|d| d.1.len() > 2) else {
                continue;
            };
            if bare.iter().all(|b| d.1.iter().any(|v| v == b)) {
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

/// The two lists' sites for one file's tokens.
fn sites_in(rel: &str, src: &str, index: &EnumIndex,
            castwrite: &mut Vec<Site>, catchall: &mut Vec<Site>) {
    let code = blank(src);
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
    let lines: Vec<&str> = src.split('\n').collect();

    for (start, _end, aa) in match_blocks(&toks) {
        let pats: Vec<&str> = aa.iter().map(|a| a.pat.as_str()).collect();
        // A match that names an enum is in scope whatever the enum's size: the
        // arm swallows a variant nobody has written yet, and a two-variant enum
        // is the likeliest place for that. The size rule lives in the bare-name
        // disambiguation, where it belongs.
        let Some((_name, _count)) = enum_for_arm(&pats, index, rel) else { continue };
        let line = toks[start].line;
        for a in aa.iter() {
            let wild = a.pat == "_" || a.pat == "other" || a.pat == "rest" || a.pat.ends_with("(_)");
            if !wild {
                continue;
            }
            let b = a.body.as_str();
            let head: String = b.chars().take(12).collect();
            if ERROR_BODY.iter().any(|x| b.starts_with(x) || head.contains(x)) {
                continue;
            }
            let named = b.contains("format!") || b.contains("Err(");
            if OK_BODY.iter().any(|x| b.starts_with(x)) && !named {
                catchall.push(Site { file: rel.to_string(), line });
            }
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
        }
        let Some(src_ty) = src_ty else { continue };
        let Some(sw) = width(src_ty) else { continue };
        if dw >= sw {
            continue;
        }
        let text = lines.get(toks[i].line - 1).copied().unwrap_or("");
        if writer_file || WRITE_MARKERS.iter().any(|m| text.contains(m)) {
            castwrite.push(Site { file: rel.to_string(), line: toks[i].line });
        }
    }
}

fn tree_files(root: &Path) -> Vec<(String, String)> {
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
pub fn extract(root: &Path) -> (Vec<Site>, Vec<Site>) {
    let files = tree_files(root);
    let mut index: EnumIndex = HashMap::new();
    for (rel, src) in files.iter() {
        for (k, v) in enum_variants(&tokenize(&blank(src))) {
            index.entry(k).or_default().push((rel.to_string(), v));
        }
    }
    let mut castwrite = Vec::new();
    let mut catchall = Vec::new();
    for (rel, src) in files.iter() {
        sites_in(rel, src, &index, &mut castwrite, &mut catchall);
    }
    castwrite.sort();
    castwrite.dedup();
    catchall.sort();
    catchall.dedup();
    (castwrite, catchall)
}

fn read_list(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// Check one list against the tree.
fn check_one(name: &'static str, now: &[Site], path: &Path) -> LawResult {
    let old = read_list(path);
    let now_keys: HashSet<String> = now.iter().map(|s| s.key()).collect();
    let old_keys: HashSet<String> = old.iter().cloned().collect();
    let mut new: Vec<String> = now_keys.difference(&old_keys).cloned().collect();
    let mut dead: Vec<String> = old_keys.difference(&now_keys).cloned().collect();
    new.sort();
    dead.sort();
    LawResult { name, checked: now.len(), new, dead }
}

/// The gate's view: check both lists and return the results, printing the
/// number each law counted. A law without a number is a slogan.
pub fn check(root: &Path) -> Vec<LawResult> {
    let (castwrite, catchall) = extract(root);
    vec![
        check_one("castwrite", &castwrite, &root.join("gates/laws/castwrite.txt")),
        check_one("catchall", &catchall, &root.join("gates/laws/catchall.txt")),
    ]
}

pub fn report(results: &[LawResult]) -> bool {
    let mut ok = true;
    for r in results {
        println!(
            "xtask gates: [5c] {}: {} sites checked, {} not in the list, {} dead entries",
            r.name, r.checked, r.new.len(), r.dead.len()
        );
        for s in &r.new {
            eprintln!("xtask gates: laws: new    {s}");
        }
        for s in &r.dead {
            eprintln!("xtask gates: laws: gone   {s}");
        }
        if !r.ok() {
            ok = false;
        }
    }
    if !ok {
        eprintln!(
            "xtask gates: [5c] a site that is not in gates/laws is a decision nobody wrote down; \
             a site in gates/laws that the tree no longer has is a list that stopped being true"
        );
    }
    ok
}

/// `cargo xtask laws [--check] [--list castwrite|catchall] [--root DIR]`
pub fn run(args: &[String]) -> i32 {
    let mut check_mode = false;
    let mut list: Option<String> = None;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check_mode = true,
            "--list" => {
                i += 1;
                if i < args.len() {
                    list = Some(args[i].clone());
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
                eprintln!("usage: cargo xtask laws [--check] [--list castwrite|catchall] [--root DIR]");
                return 2;
            }
        }
        i += 1;
    }
    let (castwrite, catchall) = extract(&root);
    if let Some(which) = list {
        let sites = match which.as_str() {
            "castwrite" => &castwrite,
            "catchall" => &catchall,
            other => {
                eprintln!("laws: no list named `{other}`");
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
