//! `cargo xtask mutate`: one deliberate change at a time, and the tests that are
//! supposed to go red.
//!
//! The seven defects found by eye on 2026-12-11 were one family: a guard that
//! exists and does not guard, a limit written in two places, a limit that does
//! not bound, a checker that stopped at `#[cfg(test)]`, a counter that read a log
//! instead of measuring, a list keyed by line number, a document check that
//! matched a word and a number. Every one of them is a place where a change to
//! the number or the comparison would leave the suite green. This step makes
//! that change on purpose and asks the suite.
//!
//! What it is not: a framework. The files it mutates are named in `TARGETS`, the
//! four mutators are the four shapes that family takes, and a file that is not in
//! the table is a decision somebody makes on purpose. The alternative - a
//! general tool over the whole tree - costs minutes per run and is not what the
//! defects needed.
//!
//! The identity of a site is `file|mutator|line text`, with the line number left
//! out on purpose: a limit does not stop being the same limit when the file above
//! it grows a line, and a list keyed by line number is the sixth defect.
//!
//! A mutant that leaves the suite green is a **survivor**, and a survivor is the
//! report: it names a limit no test drives. `--check` compares the survivors
//! against `gates/mutants.txt` in both directions, so a new survivor fails the
//! same way a raised pin does, and a listed survivor that now dies fails too,
//! because a list that keeps a dead entry stops being a record of the tree.
//!
//! Two rules the run holds itself to, because both were learned by getting them
//! wrong in this tree:
//!
//! - The tree has to be clean before the first edit. Every mutant is applied by
//!   rewriting one file and restored by writing the original bytes back, and a
//!   dirty tree cannot tell "restored" from "was already different".
//! - A mutant that does not compile is `unviable`, not killed. Counting a build
//!   failure as a kill is a green tick over a test that never ran.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A file this step mutates, with the command whose tests are supposed to
/// protect it. The command is written per file rather than assumed, because the
/// witnesses are not in the same place in every crate: `sigha-formats` keeps its
/// unit witnesses in the modules and its corpus test in `tests/`, and the corpus
/// test alone is 17 s, so the lib tests are what runs here.
struct Target {
    file: &'static str,
    /// Arguments after `cargo test --offline`.
    args: &'static [&'static str],
}

const TARGETS: &[Target] = &[
    Target {
        file: "crates/sigha-formats/src/pdf.rs",
        args: &["-p", "sigha-formats", "--lib"],
    },
    Target {
        file: "crates/sigha-formats/src/xlsx.rs",
        args: &["-p", "sigha-formats", "--lib"],
    },
    Target {
        file: "crates/sigha-scene/src/mesh/gltf.rs",
        args: &["-p", "sigha-scene", "--lib"],
    },
    Target {
        file: "crates/sigha-inflate/src/enc.rs",
        args: &["-p", "sigha-inflate"],
    },
    Target {
        file: "crates/sigha-base/src/deflate/inflate.rs",
        args: &["-p", "sigha-base", "--lib"],
    },
];

/// The lists the fourth mutator deletes a line from. One line out of a list is
/// a site the law no longer has, which is exactly what `cargo xtask laws
/// --check` exists to refuse. `catchall`, `lzw`, `halfmb` and `kinds` are not
/// here: they are declared at the site and have no list, so the mutant that
/// tests them deletes a declaration rather than a row (`declaration_sites`).
/// `castwrite.txt` is not here either: the law is retired, the file is gone, and
/// an entry naming a file that does not exist produced no mutant at all while
/// still reading as one of the six.
const LAW_LISTS: [&str; 2] = [
    "gates/laws/limits.txt",
    "gates/laws/readers.txt",
];

/// Names that read as a limit on a number, the same ten `laws::is_limit_name`
/// uses. Kept as a copy rather than called through, because a mutator that
/// changes what counts as a limit when the law's idea changes is not a control.
const LIMIT_MARKERS: [&str; 10] = [
    "MAX", "MIN", "CAP", "LIMIT", "BUDGET", "THRESH", "BOUND", "CEIL", "FLOOR", "CLAMP",
];

const INT_TYPES: [&str; 7] = ["u8", "u16", "u32", "u64", "usize", "i32", "i64"];

/// The verbs a guard is named with. A call to one of these, standing alone as a
/// statement, is a check somebody meant to be able to fail.
const GUARD_PREFIXES: [&str; 6] = ["check_", "guard_", "verify_", "require_", "ensure_", "note_"];

/// How long one mutant's test command may run before it is called a timeout. A
/// timeout is not a kill: a mutant that hangs the suite has told us nothing
/// about whether a test would have caught it.
const MUTANT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Debug)]
struct Site {
    file: String,
    line: usize,
    /// The function the site sits in, so that two identical lines in two
    /// builders are two sites rather than one. Empty at file scope.
    function: String,
    /// Which of the identical lines in that function this is, and `None` when it
    /// is the only one. Two `check_limit(&out, len, limit)?;` calls in one
    /// function are two places, and a name that cannot tell them apart cannot
    /// say which one a test stopped driving.
    ordinal: Option<usize>,
    kind: &'static str,
    before: String,
    after: String,
}

impl Site {
    /// The name that survives the lines moving: the file, the mutator, the
    /// function and the line's text, and no line number. The function is what
    /// keeps two identical `note_entry(..)` calls in two builders two rows.
    fn key(&self) -> String {
        let function = if self.function.is_empty() { "-" } else { self.function.as_str() };
        let base = format!("{}|{}|{}|{}", self.file, self.kind, function, self.before.trim());
        match self.ordinal {
            Some(n) => format!("{base}#{n}"),
            None => base,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Killed,
    Unviable,
    Survived,
    TimedOut,
}

impl Verdict {
    fn name(self) -> &'static str {
        match self {
            Verdict::Killed => "killed",
            Verdict::Unviable => "unviable",
            Verdict::Survived => "survived",
            Verdict::TimedOut => "timed out",
        }
    }
}

/// A number a limit is made of: three digits or more, or a digit group with an
/// underscore. Two and eight are bit widths and loop bounds, not limits on a
/// user's input. Same rule as `laws::has_big_number`.
fn has_big_number(t: &str) -> bool {
    let mut digits = 0;
    let mut grouped = false;
    for c in t.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if c == '_' && digits > 0 {
            grouped = true;
        } else {
            if digits >= 3 || (digits > 0 && grouped) {
                return true;
            }
            digits = 0;
            grouped = false;
        }
    }
    digits >= 3 || (digits > 0 && grouped)
}

/// The value of a plain decimal literal, underscores allowed. `None` for
/// anything with a shift, a call or a cast in it: `64 << 20` is a number this
/// mutator cannot move without knowing what it means.
fn literal_value(text: &str) -> Option<u64> {
    let t = text.trim().trim_end_matches(';').trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    t.replace('_', "").parse().ok()
}

/// A number with the underscore grouping the source wrote it with: `8_388_608`.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    out
}

/// The limit names a file declares, so a comparison can be recognised as being
/// against one.
fn limit_names(blanked: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in blanked.lines() {
        let t = line.trim();
        if !(t.starts_with("const ") || t.starts_with("pub const ")) {
            continue;
        }
        let Some((head, _)) = t.split_once('=') else { continue };
        let Some((_, rest)) = head.split_once("const ") else { continue };
        let Some((name, ty)) = rest.split_once(':') else { continue };
        let name = name.trim();
        if LIMIT_MARKERS.iter().any(|m| name.contains(m))
            && INT_TYPES.contains(&ty.trim())
        {
            out.push(name.to_string());
        }
    }
    out
}

/// The text from the first `(` after `open` to its matching `)`, over a line
/// that is already known to hold the call. Brackets inside a string are spaces
/// by then, so counting parentheses is enough.
fn call_end(line: &str, open: usize) -> Option<usize> {
    let b: Vec<char> = line.chars().collect();
    let mut depth = 0i32;
    for (i, c) in b.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The name of the function a line sits in, found by walking up to the nearest
/// `fn`. File scope answers an empty string. A limit at file scope is a constant,
/// and its own line names it.
fn enclosing_fn(blanked: &[&str], at: usize) -> String {
    for line in blanked[..at.min(blanked.len())].iter().rev() {
        let t = line.trim();
        if let Some(rest) = t.split_once("fn ") {
            let after = rest.1;
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                return name;
            }
        }
    }
    String::new()
}

/// Every mutation this step knows how to make in one file.
fn sites_in(file: &str, src: &str) -> Vec<Site> {
    let blanked = crate::laws::blank(src);
    let names = limit_names(&blanked);
    let spans = crate::laws::test_spans(src);
    let raw: Vec<&str> = src.split('\n').collect();
    let blank_lines: Vec<&str> = blanked.split('\n').collect();
    let mut out = Vec::new();
    for (i, line) in blanked.split('\n').enumerate() {
        let n = i + 1;
        let function = enclosing_fn(&blank_lines, i);
        if spans.iter().any(|(a, z)| *a <= n && n <= *z) {
            continue;
        }
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let original = raw.get(i).copied().unwrap_or("");
        // 1. a limit constant's number moves by one.
        if t.starts_with("const ") || t.starts_with("pub const ") {
            if let Some((head, value)) = t.split_once('=') {
                let Some((_, rest)) = head.split_once("const ") else { continue };
                let Some((name, ty)) = rest.split_once(':') else { continue };
                let name = name.trim();
                if !LIMIT_MARKERS.iter().any(|m| name.contains(m))
                    || !INT_TYPES.contains(&ty.trim())
                {
                    continue;
                }
                let Some(v) = literal_value(value) else { continue };
                let before = value.trim().trim_end_matches(';').trim().to_string();
                let after = if before.contains('_') {
                    grouped(v + 1)
                } else {
                    format!("{}", v + 1)
                };
                // Replace only the digits, so `= 8_388_607;` keeps its shape.
                if let Some(at) = original.find(&before) {
                    let mut new_line = String::new();
                    new_line.push_str(&original[..at]);
                    new_line.push_str(&after);
                    new_line.push_str(&original[at + before.len()..]);
                    out.push(Site {
                        file: file.to_string(),
                        line: n,
                        function,
                        ordinal: None,
                        kind: "const",
                        before: original.trim().to_string(),
                        after: new_line.trim().to_string(),
                    });
                }
                continue;
            }
            continue;
        }
        // 2. a comparison against a limit moves its boundary by one.
        let is_cmp = [" >= ", " <= ", " > ", " < "]
            .iter()
            .any(|op| t.contains(op))
            && (names.iter().any(|x| t.contains(x.as_str())) || has_big_number(t));
        if is_cmp {
            let (from, to) = if t.contains(" >= ") {
                (" >= ", " > ")
            } else if t.contains(" <= ") {
                (" <= ", " < ")
            } else if t.contains(" > ") {
                (" > ", " >= ")
            } else {
                (" < ", " <= ")
            };
            if let Some(at) = original.find(from) {
                let mut new_line = String::new();
                new_line.push_str(&original[..at]);
                new_line.push_str(to);
                new_line.push_str(&original[at + from.len()..]);
                out.push(Site {
                    file: file.to_string(),
                    line: n,
                    function,
                    ordinal: None,
                    kind: "cmp",
                    before: original.trim().to_string(),
                    after: new_line.trim().to_string(),
                });
                continue;
            }
        }
        // 3. a guard call standing alone as a statement is replaced by `()`.
        let head: String = t.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if GUARD_PREFIXES.iter().any(|p| head.starts_with(p)) && t.starts_with(&head) {
            let Some(open) = t.find('(') else { continue };
            if !t.ends_with("?;") {
                continue;
            }
            let Some(close) = call_end(t, open) else { continue };
            let call = &t[..close + 1];
            let Some(at) = original.find(call) else { continue };
            let mut new_line = String::new();
            new_line.push_str(&original[..at]);
            new_line.push_str("()");
            let rest = &original[at + call.len()..];
            // `guard(..)?;` loses the `?` with the call: `()?` does not compile,
            // and a mutant that cannot compile measures the compiler.
            new_line.push_str(rest.strip_prefix('?').unwrap_or(rest));
            out.push(Site {
                file: file.to_string(),
                line: n,
                function,
                ordinal: None,
                kind: "guard",
                before: original.trim().to_string(),
                after: new_line.trim().to_string(),
            });
        }
    }
    // Identical lines in one function get a number, and only then: a name that
    // carries `#2` on a site that is the only one of its kind is noise.
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for site in &out {
        let base = format!("{}|{}|{}", site.file, site.function, site.before.trim());
        *counts.entry(base).or_insert(0) += 1;
    }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for site in &mut out {
        let base = format!("{}|{}|{}", site.file, site.function, site.before.trim());
        if counts.get(&base).copied().unwrap_or(0) > 1 {
            let n = seen.entry(base).or_insert(0);
            *n += 1;
            site.ordinal = Some(*n);
        }
    }
    out
}

/// The first line of a law list that is a row rather than a comment, as a
/// mutant that deletes it.
/// The files a run over these sites will rewrite, once each, in a stable order.
fn files_a_run_rewrites(sites: &[Site]) -> Vec<String> {
    let mut files: Vec<String> = sites.iter().map(|s| s.file.clone()).collect();
    files.sort();
    files.dedup();
    files
}

fn list_sites(root: &Path) -> Vec<Site> {
    let mut out = Vec::new();
    for rel in LAW_LISTS {
        let path = root.join(rel);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let lines: Vec<&str> = text.split('\n').collect();
        let Some((i, row)) = lines
            .iter()
            .enumerate()
            .find(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        else {
            continue;
        };
        out.push(Site {
            file: rel.to_string(),
            line: i + 1,
            function: String::new(),
            ordinal: None,
            kind: "list",
            before: row.to_string(),
            after: String::new(),
        });
    }
    out
}

/// The line with one `law!(...)` declaration taken out of it, trimmed: `None`
/// when the declaration is the whole statement, `Some("")` is impossible, and
/// `Some(rest)` when the line carries code the mutant has to leave alone.
fn cut_declaration(line: &str, law: &str) -> Option<String> {
    let needle = format!("law!({law}");
    let at = line.find(&needle)?;
    // The path in front of the macro is part of the declaration:
    // `sigha_base::law!(lzw);` is one statement, not a call on `law!`.
    let start = line[..at]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
        .map_or(0, |i| i + 1);
    let open = at + "law!".len();
    let mut depth = 0i32;
    let mut end = None;
    for (i, c) in line[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let mut stop = end;
    if line[end..].starts_with(';') {
        stop += 1;
    }
    let mut out = String::new();
    out.push_str(&line[..start]);
    out.push_str(line[stop..].trim_start());
    Some(out.trim().to_string())
}

/// One declaration per law, deleted, to prove the gate refuses it.
///
/// A law declared at the site has no row to delete, so the list mutator above
/// says nothing about it: the control that would have shown the gate can fail is
/// gone with the file. This is the replacement - it deletes the `law!(...)`
/// statement itself, and the gate has to notice that the site it sits on no
/// longer carries a declaration.
///
/// One per law and not one per site: this is a control on the gate, not a sweep
/// of every place a law is written. There are 134 declarations in the tree, and
/// a mutant each would take this run from three minutes to half an hour without
/// answering a question the four do not - a law's grammar is what can go blind,
/// and there are four grammars.
fn declaration_sites(root: &Path) -> Vec<Site> {
    const LAWS: [&str; 4] = ["catchall", "lzw", "halfmb", "kinds"];
    let mut files = crate::laws::tree_files(root);
    files.sort();
    let mut out = Vec::new();
    for law in LAWS {
        let needle = format!("law!({law}");
        let found = files.iter().find_map(|(rel, src)| {
            src.lines().enumerate().find_map(|(i, line)| {
                let code = line.trim_start();
                // A line inside a comment is an example, not a declaration, and
                // the macro's own doc has one for every arm.
                if !code.starts_with("//") && line.contains(&needle) {
                    Some((rel.clone(), i + 1, line.trim().to_string()))
                } else {
                    None
                }
            })
        });
        if let Some((file, line, before)) = found {
            // A declaration is its own statement in some laws and the first
            // statement of a block in others - `_ => { law!(catchall); Ok(x) }`
            // is one line, and deleting the line would delete the arm with it,
            // which is a different change and a worse mutant: the site would
            // stop existing instead of stopping being declared. So an inline
            // declaration is cut out of the line and the rest of the line stays.
            let cut = cut_declaration(&before, law);
            let (kind, after) = match cut {
                Some(rest) if !rest.is_empty() => ("declaration-inline", rest),
                _ => ("declaration", String::new()),
            };
            out.push(Site {
                file,
                line,
                function: String::new(),
                ordinal: None,
                kind,
                before,
                after,
            });
        }
    }
    out
}

fn write_lines(path: &Path, lines: &[String]) -> std::io::Result<()> {
    std::fs::write(path, lines.join("\n"))
}

/// Apply one mutant to the tree. Returns the original bytes so the caller can
/// put them back.
fn apply(root: &Path, site: &Site) -> Result<String, String> {
    let path = root.join(&site.file);
    let original = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", site.file))?;
    let mut lines: Vec<String> = original.split('\n').map(|l| l.to_string()).collect();
    if site.line == 0 || site.line > lines.len() {
        return Err(format!("{}: no line {}", site.file, site.line));
    }
    if site.kind == "list" || site.kind == "declaration" {
        lines.remove(site.line - 1);
    } else {
        let line = &lines[site.line - 1];
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let replaced = format!("{indent}{}", site.after);
        lines[site.line - 1] = replaced;
    }
    write_lines(&path, &lines).map_err(|e| format!("cannot write {}: {e}", site.file))?;
    Ok(original)
}

/// Run one mutant's test command and say what happened. The child writes to a
/// file rather than a pipe, so a test that prints a lot cannot fill a pipe and
/// block the run.
fn verdict(args: &[&str], root: &Path, out_path: &Path) -> Verdict {
    let file = match std::fs::File::create(out_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("xtask mutate: cannot write {}: {e}", out_path.display());
            return Verdict::TimedOut;
        }
    };
    let file2 = match file.try_clone() {
        Ok(f) => f,
        Err(_) => return Verdict::TimedOut,
    };
    let mut child = match Command::new("cargo")
        .arg("test")
        .arg("--offline")
        .args(args)
        .current_dir(root)
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(file2))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xtask mutate: could not run cargo test: {e}");
            return Verdict::TimedOut;
        }
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > MUTANT_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Verdict::TimedOut;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return Verdict::TimedOut,
        }
    }
    let status = child.wait();
    let mut text = String::new();
    if let Ok(mut f) = std::fs::File::open(out_path) {
        let _ = f.read_to_string(&mut text);
    }
    match status {
        Ok(s) if s.success() => Verdict::Survived,
        _ => {
            if text.contains("error[E")
                || text.contains("could not compile")
                || text.contains("error: expected")
            {
                Verdict::Unviable
            } else {
                Verdict::Killed
            }
        }
    }
}

/// The law lists are a control only if deleting a line from one is refused. This
/// runs the same in-process check the gate's step 5c runs, over the tree with the
/// line gone.
fn law_verdict(root: &Path) -> Verdict {
    let results = crate::laws::check(root);
    if results.iter().all(|r| r.new.is_empty() && r.dead.is_empty()) {
        Verdict::Survived
    } else {
        Verdict::Killed
    }
}

fn dirty_files(root: &Path) -> Option<Vec<String>> {
    let out = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
    )
}

/// The keys in a baseline file, in the order they are written.
///
/// A key written twice is refused, not folded: `--check` compares two sets, and
/// a set cannot see a duplicate, so a row written twice would be a record that
/// reads as two rows and behaves as one. The message names the key and both
/// lines, because the fix is to delete the line that repeats it.
fn baseline_keys(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let key = l.split('\t').next().unwrap_or(l).trim();
        if let Some(first) = seen.insert(key, i + 1) {
            return Err(format!(
                "{}:{first} and {}:{} both hold `{key}`, and a row written twice is not two rows",
                path.display(),
                path.display(),
                i + 1
            ));
        }
        out.push(key.to_string());
    }
    Ok(out)
}

pub fn run(args: &[String]) -> i32 {
    let mut root = crate::repo_root().unwrap_or_else(|| PathBuf::from("."));
    let mut list_only = false;
    let mut check: Option<PathBuf> = None;
    let mut sample: Option<usize> = None;
    let mut only: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--list" => list_only = true,
            "--check" => {
                check = Some(PathBuf::from("gates/mutants.txt"));
                if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    check = Some(PathBuf::from(&args[i]));
                }
            }
            "--sample" => {
                i += 1;
                sample = args.get(i).and_then(|s| s.parse().ok());
            }
            "--only" => {
                i += 1;
                only = args.get(i).cloned();
            }
            "--root" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    root = PathBuf::from(p);
                }
            }
            other => {
                eprintln!("xtask mutate: unknown argument `{other}`");
                return 2;
            }
        }
        i += 1;
    }

    let mut sites: Vec<Site> = Vec::new();
    for target in TARGETS {
        if let Some(needle) = &only
            && !target.file.contains(needle.as_str())
        {
            continue;
        }
        let path = root.join(target.file);
        let src = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("xtask mutate: cannot read {}: {e}", target.file);
                return 2;
            }
        };
        sites.extend(sites_in(target.file, &src));
    }
    if only.is_none() {
        sites.extend(list_sites(&root));
        sites.extend(declaration_sites(&root));
    }
    if sites.is_empty() {
        eprintln!("xtask mutate: no mutation sites in the files it was given, so it would report a clean run over nothing");
        return 2;
    }
    let all = sites.len();
    if let Some(n) = sample
        && n > 0
        && n < all
    {
        let step = all.div_ceil(n);
        let picked: Vec<Site> = sites.iter().step_by(step).cloned().collect();
        println!(
            "xtask mutate: sample: {} of {all} sites, every {step}",
            picked.len()
        );
        sites = picked;
    }

    if list_only {
        for s in &sites {
            println!("{}:{}  {}  {} -> {}", s.file, s.line, s.kind, s.before, s.after);
        }
        println!("xtask mutate: {all} sites in {} files", TARGETS.len());
        return 0;
    }

    let out_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"))
        .join("xtask-mutate");
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        eprintln!("xtask mutate: cannot make {}: {e}", out_dir.display());
        return 2;
    }
    let log_path = out_dir.join("run.log");
    let orig_dir = crate::guard::originals_dir(&root);
    // Every file this run will rewrite, not only the source targets: the law
    // lists are rewritten too, one line deleted at a time, and a run killed in
    // the middle of one leaves it short a line. A repair that knows only the
    // source files refuses the tree the run itself made dirty.
    let files = files_a_run_rewrites(&sites);

    // Before this run records anything of its own, and before the tree is judged
    // clean: a run that was killed holds no guard, so the bytes it left in the
    // originals directory are the only thing that can say what this tree was.
    // Recording first would put this run's bytes in the slot the repair needs,
    // and the mutant would come back as the original.
    match crate::guard::recover_originals(&root, &orig_dir) {
        Ok(repaired) if repaired.is_empty() => {}
        Ok(repaired) => {
            eprintln!(
                "xtask mutate: put back {} file(s) a killed run left mutated: {}",
                repaired.len(),
                repaired.join(", ")
            );
        }
        Err(e) => {
            eprintln!("xtask mutate: {e}; refusing to run over a tree it cannot vouch for");
            return 2;
        }
    }

    // The original of every file this step rewrites, written before the first
    // edit. The restore is per mutant and verified, so this is not the mechanism
    // - it is what is left if the process is killed between the two, and a
    // reader who finds the tree changed can put it back without a git fetch.
    if let Err(e) = crate::guard::record_originals(&root, &orig_dir, &files) {
        eprintln!("xtask mutate: {e}");
        return 2;
    }
    match dirty_files(&root) {
        Some(d) if d.is_empty() => {}
        Some(d) => {
            eprintln!(
                "xtask mutate: the tree is not clean ({} changed paths, first: {}); this step rewrites files and restores them, so it refuses to run over work it cannot tell from its own. A killed run's bytes are kept in {}, and the next run puts them back before it looks at anything",
                d.len(),
                d[0],
                crate::guard::originals_dir(&root).display()
            );
            return 2;
        }
        None => {
            eprintln!("xtask mutate: git could not say whether the tree is clean, so the step cannot promise a restore");
            return 2;
        }
    }

    println!("xtask mutate: {} mutants, one at a time, each restored before the next", sites.len());
    let mut killed = 0usize;
    let mut unviable = 0usize;
    let mut survived: Vec<(String, String, u64)> = Vec::new();
    let mut timed_out = 0usize;
    let started = Instant::now();
    for (n, site) in sites.iter().enumerate() {
        let target_args = TARGETS
            .iter()
            .find(|t| t.file == site.file)
            .map(|t| t.args)
            .unwrap_or(&[]);
        let original = match apply(&root, site) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("xtask mutate: {e}");
                return 2;
            }
        };
        let mut guard = crate::guard::Restore::arm(&root, &site.file, original);
        let t0 = Instant::now();
        let verdict = if site.kind == "list" || site.kind.starts_with("declaration") {
            law_verdict(&root)
        } else {
            verdict(target_args, &root, &out_dir.join("last.log"))
        };
        let secs = t0.elapsed().as_millis() as u64;
        if let Err(e) = guard.disarm() {
            eprintln!("xtask mutate: {e}; stopping with the tree in the state it is in");
            return 2;
        }
        match verdict {
            Verdict::Killed => killed += 1,
            Verdict::Unviable => unviable += 1,
            Verdict::TimedOut => timed_out += 1,
            Verdict::Survived => {
                let command = if site.kind == "list" || site.kind.starts_with("declaration") {
                    "cargo xtask laws --check".to_string()
                } else {
                    format!("cargo test --offline {}", target_args.join(" "))
                };
                survived.push((site.key(), command, secs));
            }
        }
        println!(
            "xtask mutate: [{}/{}] {}:{} {} {}: {}{}",
            n + 1,
            sites.len(),
            site.file,
            site.line,
            site.kind,
            site.before.trim(),
            verdict.name(),
            match site.kind {
                "list" => " (law list)".to_string(),
                k if k.starts_with("declaration") => " (law declaration)".to_string(),
                _ => format!(" in {secs}ms"),
            }
        );
    }
    let elapsed = started.elapsed().as_secs();
    println!(
        "xtask mutate: {} mutants: {} killed, {} unviable, {} survived, {} timed out, {elapsed}s",
        sites.len(),
        killed,
        unviable,
        survived.len(),
        timed_out
    );
    if !survived.is_empty() {
        println!("xtask mutate: survivors, a limit no test drives:");
        for (key, command, secs) in &survived {
            println!("xtask mutate:   {key}\t{command}\t{secs}ms");
        }
    }
    let mut log = String::new();
    for (key, _, _) in &survived {
        log.push_str(key);
        log.push('\n');
    }
    if let Err(e) = std::fs::write(&log_path, log) {
        eprintln!("xtask mutate: cannot write {}: {e}", log_path.display());
        return 2;
    }
    println!("xtask mutate: survivor keys in {}", log_path.display());

    let Some(baseline) = check else { return 0 };
    let known = match baseline_keys(&baseline) {
        Ok(known) => known,
        Err(e) => {
            eprintln!(
                "xtask mutate: {e}; the survivors have nothing to be checked against until the \
                 list is a list"
            );
            return 2;
        }
    };
    let now: Vec<String> = survived.iter().map(|(k, _, _)| k.clone()).collect();
    let mut fresh: Vec<&String> = now.iter().filter(|k| !known.contains(k)).collect();
    let mut stale: Vec<&String> = known.iter().filter(|k| !now.contains(k)).collect();
    fresh.sort();
    stale.sort();
    for key in &fresh {
        eprintln!("xtask mutate: new survivor  {key}");
    }
    for key in &stale {
        eprintln!("xtask mutate: gone survivor {key}");
    }
    if !fresh.is_empty() || !stale.is_empty() {
        eprintln!(
            "xtask mutate: {} survivors the list does not have, {} listed that no longer survive; \
             a new survivor is a limit a test stopped driving, and a listed one that now dies is a \
             list that stopped being true",
            fresh.len(),
            stale.len()
        );
        return 1;
    }
    println!(
        "xtask mutate: {} survivors, all of them in {}, none new",
        now.len(),
        baseline.display()
    );
    0
}

#[cfg(test)]
mod baseline_tests {
    use super::baseline_keys;
    use std::path::PathBuf;

    fn write(name: &str, text: &str) -> PathBuf {
        let p = std::env::temp_dir().join(name);
        std::fs::write(&p, text).expect("the fixture is written");
        p
    }

    #[test]
    fn a_row_written_twice_is_refused_by_name() {
        // The check compares two sets, so a duplicate would be invisible to it:
        // this is the guard that can fail on the file itself.
        let p = write(
            "mutants-a5fac6f3-dup.txt",
            "# a comment\nsrc/a.rs|cmp|f|if x > 1 {\tnone: no test drives it\n\
             src/a.rs|cmp|f|if x > 1 {\tnone: no test drives it\n",
        );
        let e = baseline_keys(&p).expect_err("a row written twice is not two rows");
        assert!(
            e.contains("src/a.rs|cmp|f|if x > 1 {"),
            "the message has to name the key, or the reader cannot find the line: {e}"
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn two_rows_that_differ_are_two_rows() {
        let p = write(
            "mutants-a5fac6f3-ok.txt",
            "src/a.rs|cmp|f|if x > 1 {\tnone\nsrc/a.rs|cmp|f|if x > 2 {\tnone\n",
        );
        let keys = baseline_keys(&p).expect("two different keys are a list");
        assert_eq!(keys.len(), 2, "both rows are kept");
        let _ = std::fs::remove_file(&p);
    }
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-mutate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// The defect this pins: a run killed between the edit and the restore left
    /// the file mutated on disk, and nothing in the process could put it back.
    #[test]
    fn the_guard_puts_the_bytes_back() {
        let root = scratch("guard");
        let file = root.join("a.rs");
        let original = "fn a() {}\n";
        std::fs::write(&file, original).expect("write");
        {
            let guard = crate::guard::Restore::arm(&root, "a.rs", original.to_string());
            std::fs::write(&file, "fn b() {}\n").expect("mutate");
            assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn b() {}\n");
            drop(guard);
        }
        assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
        assert_eq!(std::fs::read_dir(&root).expect("dir").count(), 1);
    }

    /// The defect this pins: the originals are the only record of what a killed
    /// run found, and nothing read them back.
    #[test]
    fn a_killed_run_is_repaired_by_the_next_one() {
        let root = scratch("recover");
        let target = TARGETS.first().expect("a target").file;
        let file = root.join(target);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
        let original = "fn a() {}\n";
        std::fs::write(&file, original).expect("write");
        // Under this test's own root, not under `originals_dir`: that reads
        // `CARGO_TARGET_DIR`, so every test in this process would share one index,
        // and a recovery here would put another test's file into this root and
        // report it as repaired.
        let orig_dir = root.join("target").join("xtask-originals");
        crate::guard::record_originals(&root, &orig_dir, &[target.to_string()]).expect("record");
        std::fs::write(&file, "fn b() {}\n").expect("killed mid-mutant");
        let repaired = crate::guard::recover_originals(&root, &orig_dir).expect("recover");
        assert_eq!(repaired, vec![target.to_string()]);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
    }
}

#[cfg(test)]
mod files_tests {
    use super::*;

    /// The defect this pins: the run recorded the five source targets and not
    /// the law lists, which it also rewrites. A run killed while deleting a line
    /// from one left it short a line, and the next run refused the tree it had
    /// made dirty instead of putting the line back.
    #[test]
    fn the_recorded_files_cover_the_law_lists_too() {
        let root = std::env::temp_dir().join(format!("xtask-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("gates/laws")).expect("laws dir");
        std::fs::write(root.join("gates/laws/readers.txt"), "crates/a.rs:1\n").expect("write");
        let mut sites = list_sites(&root);
        sites.push(Site {
            file: "crates/a.rs".to_string(),
            line: 1,
            function: String::new(),
            ordinal: None,
            kind: "const",
            before: "1".to_string(),
            after: "2".to_string(),
        });
        let files = files_a_run_rewrites(&sites);
        assert!(files.contains(&"crates/a.rs".to_string()), "{files:?}");
        assert!(files.contains(&"gates/laws/readers.txt".to_string()), "{files:?}");
        assert_eq!(files.len(), 2, "each file once: {files:?}");
    }
}
