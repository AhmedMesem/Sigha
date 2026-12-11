//! The claims matrix, checked in both directions.
//!
//! `gates/matrix/burhan.tsv` is one line per cell: the row, the column, the
//! state, the evidence, a risk and a note. `gates/matrix/unclaimed.tsv` is one
//! line per theorem of the crate that no cell names, with the reason it is not
//! a cell. This command reads both and checks them against the tree.
//!
//! Three rules, and each one exists because the other direction is invisible:
//!
//! - A cell's evidence must resolve. A `proved` cell names a theorem and the
//!   file it is in; a `refuted` cell names a test, because a counterexample
//!   nobody asserts is a claim and not a finding. A theorem that moved to
//!   another line is not a failure - the line is printed and the cell stands.
//! - A theorem must have a cell or a reason. Every `pub fn` in
//!   `crates/burhan/src` that returns a theorem is either a cell's evidence or
//!   a row in `unclaimed.tsv`, and a row whose theorem is now a cell is a list
//!   that stopped being true.
//! - The count cannot shrink. A matrix that loses cells is a matrix that
//!   stopped measuring.
//!
//! Every failure names the cell, not a line: a line moves, a cell does not.
//!
//! The page and the statements file are generated, and neither is in git. They
//! were, and every pull request regenerated them, so every pull request conflicted
//! with every other one on them. Measured on 12 December: 47 of the 50 open pull
//! requests conflicted on `.github/LANES.md` alone, and rebasing them with the
//! generated files resolved took the clean ones from 1 to 14. The three data files
//! stay in git - a claim is written by a person - and the two generated files are
//! written to `target/matrix/` and published by the run that checked them.
//!
//! `--check` therefore verifies what it just produced instead of comparing it with
//! a copy that every branch had to regenerate by hand. What that gives up is the
//! diff against the last commit: a renderer that changed its prose without
//! changing a cell is no longer refused, and it is visible in the published page
//! instead. What it keeps is every rule below, and the page itself: every row, one
//! mark per column, and each mark the state the data gives that cell.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const CELLS: &str = "gates/matrix/burhan.tsv";
const UNCLAIMED: &str = "gates/matrix/unclaimed.tsv";
const UNBOUND: &str = "gates/matrix/unbound-tests.tsv";
const TESTS: &str = "crates/burhan/tests";
const SRC: &str = "crates/burhan/src";
const PAGE: &str = "target/matrix/burhan-matrix.md";
const STATEMENTS: &str = "target/matrix/burhan-statements.tsv";

/// The columns, in the order the page prints them. A column the data has and
/// this list does not is a column nobody decided where to put.
const COLUMNS: [&str; 11] = [
    "commutative",
    "associative",
    "distributive-left",
    "distributive-right",
    "identity",
    "cancellation",
    "monotone",
    "total",
    "distinct",
    "injective",
    "transport",
];

/// A matrix that loses cells stopped measuring. The floor is a minimum, not a
/// pin: cells may be added, and a cell may change state, but the two counts
/// below cannot go down without someone changing this line on purpose.
const FLOOR_CELLS: usize = 66;
const FLOOR_PROVED: usize = 23;

/// The reasons a theorem is not a cell. A reason outside this list is a word
/// nobody defined, and the row is refused rather than counted.
const REASONS: [&str; 5] = ["rule", "structural", "instance", "applied", "pending"];

/// The reasons a test is not evidence for a cell.
const TEST_REASONS: [&str; 7] = [
    "rule",
    "structural",
    "kernel",
    "applied",
    "incidental",
    "report",
    "pending",
];

const STATES: [&str; 4] = ["proved", "refuted", "unwritten", "undefined"];

/// The three category errors a cell can be. An `undefined` cell that does not
/// say which one it is has not been read, and a cell that is not `undefined`
/// cannot be any of them.
const SHAPES: [&str; 3] = ["order", "operation", "second-operation"];

struct Cell {
    row: String,
    column: String,
    state: String,
    evidence: String,
    risk: String,
    note: String,
    shape: String,
}

impl Cell {
    /// The name every message uses. A cell is `row/column` everywhere: in the
    /// data, in the generated page, and in a failure.
    fn name(&self) -> String {
        format!("{}/{}", self.row, self.column)
    }
}

fn read_cells(path: &Path) -> Result<Vec<Cell>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 7 {
            return Err(format!(
                "{}:{}: a cell has seven columns (row, column, state, evidence, risk, note, shape); this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        if f[2] == "undefined" && !SHAPES.contains(&f[6]) {
            return Err(format!(
                "{}:{}: an `undefined` cell says which category error it is ({}); this one says `{}`",
                path.display(),
                n + 1,
                SHAPES.join(", "),
                f[6]
            ));
        }
        if f[2] != "undefined" && f[6] != "-" {
            return Err(format!(
                "{}:{}: `{}` carries the shape `{}`, and only an `undefined` cell has one",
                path.display(),
                n + 1,
                f[2],
                f[6]
            ));
        }
        if !STATES.contains(&f[2]) {
            return Err(format!(
                "{}:{}: `{}` is not a state; the four are {}",
                path.display(),
                n + 1,
                f[2],
                STATES.join(", ")
            ));
        }
        out.push(Cell {
            row: f[0].to_string(),
            column: f[1].to_string(),
            state: f[2].to_string(),
            evidence: f[3].to_string(),
            risk: f[4].to_string(),
            note: f[5].to_string(),
            shape: f[6].to_string(),
        });
    }
    if out.is_empty() {
        return Err(format!("{}: no cells", path.display()));
    }
    Ok(out)
}

/// `(name, reason, file)` for every theorem no cell names.
fn read_unclaimed(path: &Path) -> Result<Vec<(String, String, String)>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 3 {
            return Err(format!(
                "{}:{}: a row is name, reason, file; this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        if !REASONS.contains(&f[1]) {
            return Err(format!(
                "{}:{}: `{}` is not a reason; the five are {}",
                path.display(),
                n + 1,
                f[1],
                REASONS.join(", ")
            ));
        }
        out.push((f[0].to_string(), f[1].to_string(), f[2].to_string()));
    }
    Ok(out)
}

/// `(key, reason)` for every test no cell names. The key is
/// `crates/burhan/tests/<file>.rs::<test>`, the same shape a cell's evidence
/// uses, so the two files can be compared without translating between them.
fn read_unbound(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 2 {
            return Err(format!(
                "{}:{}: a row is key and reason; this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        if !TEST_REASONS.contains(&f[1]) {
            return Err(format!(
                "{}:{}: `{}` is not a reason; the six are {}",
                path.display(),
                n + 1,
                f[1],
                TEST_REASONS.join(", ")
            ));
        }
        out.push((f[0].to_string(), f[1].to_string()));
    }
    Ok(out)
}

/// Every `#[test]` under this directory, keyed the way a cell names it.
fn tests_in(root: &Path) -> Result<BTreeSet<String>, String> {
    let dir = root.join(TESTS);
    let mut out = BTreeSet::new();
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).collect(),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    files.sort();
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let rel = format!("{TESTS}/{}", path.file_name().and_then(|f| f.to_str()).unwrap_or(""));
        for (n, line) in text.lines().enumerate() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix("fn ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                // A test is a `fn` with an attribute above it. Reading the line
                // above is enough here because the crate writes `#[test]` and
                // then the function, with nothing between them.
                let prev = text.lines().nth(n.wrapping_sub(1)).unwrap_or("");
                if prev.trim_start().starts_with("#[test]") && !name.is_empty() {
                    out.insert(format!("{rel}::{name}"));
                }
            }
        }
    }
    Ok(out)
}

/// The estimates the proofs corrected, from the data file's own header. A
/// record, because a table that only shows what is still wrong teaches nobody
/// how wrong it was.
fn wrong_estimates(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# wrong-estimate ") {
                out.push(rest.trim().to_string());
            }
        }
    }
    out
}

/// The crate has to build before any cell in it is `proved`. A cell says a
/// theorem with that name is in the tree, and a theorem in a crate that does not
/// compile is a name, not a proof.
fn burhan_builds(root: &Path) -> Result<(), String> {
    let out = std::process::Command::new("cargo")
        .args(["build", "-q", "-p", "burhan"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run cargo: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first = stderr
        .lines()
        .find(|l| l.starts_with("error"))
        .unwrap_or("cargo build -p burhan failed");
    Err(first.to_string())
}

/// Every theorem the crate builds, with the statement the kernel gives it. The
/// matrix reads a proved cell's statement from here and not from its own data,
/// so a cell cannot say something the code does not prove.
fn kernel_statements(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let out = std::process::Command::new("cargo")
        .args(["run", "-q", "-p", "burhan", "--bin", "burhan-statements"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run cargo: {e}"))?;
    if !out.status.success() {
        return Err("burhan-statements did not run".to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if let Some((name, statement)) = line.split_once('\t') {
            map.insert(name.to_string(), statement.to_string());
        }
    }
    Ok(map)
}

/// A git answer, or `None` when git could not give one.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A fingerprint of the crate the matrix measures: every file it reads, by name
/// and by content, hashed. The stamp is this and not a commit, because the
/// question is "was the data measured on this content", and a commit answers
/// "where were we" instead. On `main` the two are never the same for long: the
/// merge commit is written after the files it merges, so a stamp that names a
/// commit makes the gate red on every merge that touches nothing.
///
/// The files are the ones the checker reads: the crate's `src/*.rs` (not `bin/`,
/// which holds the matrix's own printer) and its `tests/*.rs`.
fn crate_fingerprint(root: &Path) -> Result<String, String> {
    // The matrix reads names, not bytes: which theorems exist and in what order,
    // and which tests exist. A comment, a rename of a local, a line moved - none
    // of those can change a cell. The fingerprint used to hash the whole crate,
    // so any edit anywhere in it demanded a re-measure: on 11 December that cost
    // a batch of merges at a time, and the number it produced was a statement
    // about a file tree rather than about what the matrix reads.
    //
    // What it must include is everything that can change the output. That is the
    // theorem names (a new or renamed theorem changes `unclaimed` and can claim a
    // cell) and the test names (they are what `unbound-tests.tsv` counts). If a
    // future reading is added, it goes in here, or the stamp passes a change that
    // matters - which is worse than re-measuring too often.
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in [SRC, TESTS] {
        let path = root.join(dir);
        let entries = match std::fs::read_dir(&path) {
            Ok(e) => e,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut here: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("rs"))
            .collect();
        here.sort();
        files.extend(here);
    }
    files.sort();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for path in &files {
        let name = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for b in name.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        for theorem in theorems_in(&text) {
            for b in theorem.bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
            h ^= b'\n' as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        for test in test_names(&text) {
            for b in test.bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
            h ^= b'\t' as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    Ok(format!("{h:016x}"))
}

/// The `#[test]` function names in a file, in the order they appear.
fn test_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = text[at..].find("fn ") {
        let start = at + p + "fn ".len();
        let name: String = text[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let before = &text[..at + p];
        let attributed = before
            .rsplit_once('\n')
            .map(|(_, line)| line.trim_start().starts_with("#[test]"))
            .unwrap_or(false);
        if attributed && !name.is_empty() {
            out.push(name);
        }
        at = start;
    }
    out
}



/// What `origin/main` says each cell is. A branch that turns a `proved` cell back
/// into `unwritten` is not a conflict, it is a regression: the numbers get worse
/// when it lands, and nothing in the diff says so.
fn main_states(root: &Path) -> Option<BTreeMap<String, String>> {
    let text = git(root, &["show", &format!("origin/main:{CELLS}")])?;
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 {
            out.insert(format!("{}/{}", f[0], f[1]), f[2].to_string());
        }
    }
    Some(out)
}

/// The statements the proofs corrected, from the data file's own header.
fn wrong_statements(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# wrong-statement ") {
                out.push(rest.trim().to_string());
            }
        }
    }
    out
}

/// The cells whose wording is not yet a proposition, from the data file's own
/// header. A statement that names a value the relation does not give, or that is
/// false at zero, costs a proof before anyone notices.
fn wording_review(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# wording-review ") {
                out.push(rest.trim().to_string());
            }
        }
    }
    out
}


/// The theorem names a `report()` rebuilds: the three `derived()` lists and
/// `TRUSTED`. A theorem in none of them is rebuilt by nothing.
fn reported(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for file in ["peano.rs", "divmod.rs", "order.rs"] {
        let Ok(text) = std::fs::read_to_string(root.join(SRC).join(file)) else {
            continue;
        };
        if let Some(i) = text.find("pub fn derived()")
            && let Some(j) = text[i..].find("\n}") {
                let body = &text[i..i + j];
                let mut rest = body;
                while let Some(k) = rest.find("(\"") {
                    let after = &rest[k + 2..];
                    let name: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    let len = name.len();
                    if after[len..].starts_with("\", ") {
                        out.insert(name);
                    }
                    rest = &after[len.max(1)..];
                }
            }
    }
    if let Ok(text) = std::fs::read_to_string(root.join(SRC).join("peano.rs"))
        && let Some(i) = text.find("pub const TRUSTED") {
            let body = &text[i..];
            let mut rest = body;
            while let Some(k) = rest.find("\"") {
                let after = &rest[k + 1..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                let len = name.len();
                if !name.is_empty() {
                    out.insert(name);
                }
                rest = &after[len.max(1)..];
            }
        }
    out
}

/// Every test file's text, joined: a name is "called" when some test writes it
/// as a call. This is the count the page reports, and it is a scan, not a
/// judgement - a test that calls a theorem is not a test that asserts it.
fn tests_text(root: &Path) -> String {
    let mut out = String::new();
    if let Ok(rd) = std::fs::read_dir(root.join(TESTS)) {
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        files.sort();
        for path in files {
            if path.extension().and_then(|e| e.to_str()) == Some("rs")
                && let Ok(t) = std::fs::read_to_string(&path) {
                    out.push_str(&t);
                    out.push('\n');
                }
        }
    }
    out
}

/// The line `pub fn NAME` starts on, if the file has that function.
fn theorem_line(src: &str, name: &str) -> Option<usize> {
    let needle = format!("pub fn {name}");
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(&needle)
            && (rest.starts_with('(') || rest.starts_with('<')) {
                return Some(i + 1);
            }
    }
    None
}

/// Every `pub fn` in this file whose return type is a theorem.
fn theorems_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = text[at..].find("pub fn ") {
        let start = at + p + "pub fn ".len();
        let name: String = text[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        match text[start..].find('{') {
            Some(b) => {
                let sig = &text[start..start + b];
                if sig.contains("Result<Thm") && !name.is_empty() {
                    out.push(name);
                }
                at = start + b;
            }
            None => break,
        }
    }
    out
}

/// The theorem names a cell's evidence column carries.
fn evidence_theorems(evidence: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in evidence.split(';') {
        let piece = piece.trim();
        if let Some(rest) = piece.strip_prefix("theorem ")
            && let Some(name) = rest.split_whitespace().next() {
                out.push(name.to_string());
            }
    }
    out
}

fn evidence_tests(evidence: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in evidence.split(';') {
        let piece = piece.trim();
        if let Some(rest) = piece.strip_prefix("test ") {
            out.push(rest.to_string());
        }
    }
    out
}

/// The kernel's own rules: a `pub fn` in `kernel.rs` that builds a theorem. A
/// rule is trusted by construction - it makes the theorem rather than deriving
/// it - so a cell whose only evidence is one of these is proved given a rule,
/// not proved from nothing. `peano::TRUSTED` names 35 of them and not all of
/// them, which is why this reads `kernel.rs` and not the list.
fn kernel_rules(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let path = root.join(SRC).join("kernel.rs");
    if let Ok(text) = std::fs::read_to_string(path) {
        for name in theorems_in(&text) {
            out.insert(name);
        }
    }
    out
}

/// What a proved cell's evidence actually is. `closed` is a theorem the crate
/// derives; `trusted-rule` is a rule the kernel takes as given. They are not the
/// same strength, so they are not the same count.
fn evidence_kind(cell: &Cell, rules: &BTreeSet<String>) -> &'static str {
    let names = evidence_theorems(&cell.evidence);
    if names.is_empty() {
        return "none";
    }
    let trusted = names.iter().filter(|n| rules.contains(*n)).count();
    if trusted == names.len() {
        "trusted-rule"
    } else if trusted == 0 {
        "closed"
    } else {
        "mixed"
    }
}

/// What `peano::TRUSTED` says a rule is, in its own words. The list's entries
/// read `name:  statement (why)`, so the statement is the text after the colon.
fn trusted_says(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let path = root.join(SRC).join("peano.rs");
    if let Ok(text) = std::fs::read_to_string(path) {
        let mut inside = false;
        for line in text.lines() {
            if line.contains("pub const TRUSTED") {
                inside = true;
                continue;
            }
            if inside {
                if line.trim() == "];" {
                    break;
                }
                if let Some(entry) = line.trim().strip_prefix('"')
                    && let Some((name, rest)) = entry.split_once(':') {
                        let statement = rest
                            .trim()
                            .trim_end_matches(['"', ','])
                            .trim()
                            .to_string();
                        out.insert(name.trim().to_string(), statement.to_string());
                    }
            }
        }
    }
    out
}

/// The two numbers the page reports about what the matrix cannot see: how many
/// of its theorem names no test calls, and how many no `report()` rebuilds.
fn counts(root: &Path, cells: &[Cell]) -> (String, usize, usize, Vec<String>, Vec<String>, Vec<String>) {
    let tree = crate_fingerprint(root).unwrap_or_else(|_| "unknown".to_string());
    let text = tests_text(root);
    let reported = reported(root);
    let mut names: BTreeSet<String> = BTreeSet::new();
    for c in cells.iter().filter(|c| c.state == "proved") {
        for n in evidence_theorems(&c.evidence) {
            names.insert(n);
        }
    }
    let not_called = names.iter().filter(|n| !text.contains(&format!("{n}("))).count();
    // A kernel rule is not a theorem a report can rebuild, so counting it as
    // unreported would turn a design decision into a defect.
    let rules = kernel_rules(root);
    let not_reported = names
        .iter()
        .filter(|n| !reported.contains(*n) && !rules.contains(*n))
        .count();
    (
        tree,
        not_called,
        not_reported,
        wrong_estimates(&root.join(CELLS)),
        wrong_statements(&root.join(CELLS)),
        wording_review(&root.join(CELLS)),
    )
}

pub fn run(args: &[String]) -> i32 {
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--write" => write = true,
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(p) => root = PathBuf::from(p),
                    None => {
                        eprintln!("matrix: --root needs a directory");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("matrix: unknown argument `{other}`");
                eprintln!("usage: cargo xtask matrix [--check | --write] [--root DIR]");
                return 2;
            }
        }
        i += 1;
    }

    let cells = match read_cells(&root.join(CELLS)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };
    let unclaimed = match read_unclaimed(&root.join(UNCLAIMED)) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };
    let unbound = match read_unbound(&root.join(UNBOUND)) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };

    let rules = kernel_rules(&root);
    let trusted = trusted_says(&root);

    if write {
        if let Err(e) = burhan_builds(&root) {
            eprintln!("matrix: the crate does not build, so no cell in it is proved: {e}");
            return 1;
        }
        let statements = match kernel_statements(&root) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("matrix: {e}");
                return 2;
            }
        };
        let stamp = match crate_fingerprint(&root) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("matrix: {e}");
                return 2;
            }
        };
        let (tree, not_called, not_reported, wrong, wrong_statements, wording) = counts(&root, &cells);
        let page = render(&cells, &unclaimed, &unbound, &tree, not_called, not_reported, &wrong, &wrong_statements, &wording, &statements, &rules, &trusted);
        if let Err(e) = write_generated(&root, &statements, &page) {
            eprintln!("matrix: {e}");
            return 2;
        }
        println!(
            "matrix: wrote {STATEMENTS} ({} statements) and {PAGE} ({} lines) from {} cells and {} unclaimed theorems, measured on {stamp}",
            statements.len(),
            page.lines().count(),
            cells.len(),
            unclaimed.len()
        );
        return 0;
    }

    // Every theorem in the crate, by name, with the file it is in.
    let mut theorems: Vec<(String, String)> = Vec::new();
    let dir = root.join(SRC);
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).collect(),
        Err(e) => {
            eprintln!("matrix: {}: {e}", dir.display());
            return 2;
        }
    };
    files.sort();
    for path in &files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("matrix: {}: {e}", path.display());
                return 2;
            }
        };
        let file = match path.file_name().and_then(|f| f.to_str()) {
            Some(f) => f.to_string(),
            None => continue,
        };
        for name in theorems_in(&text) {
            theorems.push((name, file.clone()));
        }
    }

    let mut failures: Vec<String> = Vec::new();
    let mut rebounds: Vec<String> = Vec::new();


    // Rule: a branch never moves a claim backwards. `origin/main` is the state the
    // numbers are already measured on, so a cell that is `proved` there and not
    // here makes the matrix worse when it lands, whatever the conflict resolution
    // said. A check that cannot read `main` says so instead of passing.
    match main_states(&root) {
        Some(before) => {
            for cell in &cells {
                if let Some(was) = before.get(&cell.name())
                    && was == "proved" && cell.state != "proved" {
                        failures.push(format!(
                            "{}: proved on origin/main and {} here; a branch does not move a claim backwards",
                            cell.name(),
                            cell.state
                        ));
                    }
            }
        }
        None => failures.push(
            "origin/main could not be read, so the regression check did not run".to_string(),
        ),
    }

    // Rule zero: the crate builds. Everything below says a theorem is in the
    // tree, and a theorem in a crate that does not compile is a name.
    if let Err(e) = burhan_builds(&root) {
        failures.push(format!("burhan does not build: {e}"));
    }
    // The statements are generated from the crate, so there is no committed copy
    // left to compare them with: the check is on the content the crate produced
    // just now, and the file is written where a build output belongs. A statement
    // with no name, with no text, or with a tab in it is a line the file cannot
    // hold, and the page prints every one of them.
    let statements = match kernel_statements(&root) {
        Ok(m) => m,
        Err(e) => {
            failures.push(e);
            BTreeMap::new()
        }
    };
    if let Err(e) = statements_are_well_formed(&statements) {
        failures.push(e);
    }

    // Rule one: a cell's evidence resolves.
    for cell in &cells {
        let name = cell.name();
        let has_evidence = cell.evidence.trim() != "-" && !cell.evidence.trim().is_empty();
        if !has_evidence {
            match cell.state.as_str() {
                "proved" => failures.push(format!(
                    "{name}: proved and names no theorem"
                )),
                "refuted" => failures.push(format!(
                    "{name}: refuted and names no test, and a counterexample nobody asserts is a claim and not a finding"
                )),
                _ => {}
            }
            continue;
        }
        if cell.state == "unwritten" || cell.state == "undefined" {
            failures.push(format!(
                "{name}: {} and carries evidence `{}`; one of the two is wrong",
                cell.state, cell.evidence
            ));
            continue;
        }
        for piece in cell.evidence.split(';') {
            let piece = piece.trim();
            if let Some(rest) = piece.strip_prefix("theorem ") {
                let mut it = rest.split_whitespace();
                let (tname, where_) = match (it.next(), it.next()) {
                    (Some(a), Some(b)) => (a, b),
                    _ => {
                        failures.push(format!(
                            "{name}: `{piece}` is not `theorem NAME file.rs:LINE`"
                        ));
                        continue;
                    }
                };
                let (file, line) = match where_.rsplit_once(':') {
                    Some((f, l)) => (f, l.parse::<usize>().ok()),
                    None => (where_, None),
                };
                let path = dir.join(file);
                let src = match std::fs::read_to_string(&path) {
                    Ok(s) => s,
                    Err(_) => {
                        failures.push(format!(
                            "{name}: `{tname}` is in {file}, which is not in {SRC}"
                        ));
                        continue;
                    }
                };
                match theorem_line(&src, tname) {
                    None => failures.push(format!(
                        "{name}: proved by `{tname}`, and there is no `pub fn {tname}` in {file}"
                    )),
                    Some(found) => {
                        if let Some(said) = line
                            && said != found {
                                rebounds.push(format!(
                                    "{name}: `{tname}` is at {file}:{found}, the data says {file}:{said}"
                                ));
                            }
                    }
                }
            } else if let Some(rest) = piece.strip_prefix("test ") {
                let (path, test) = match rest.split_once("::") {
                    Some(p) => p,
                    None => {
                        failures.push(format!(
                            "{name}: `{piece}` is not `test path::name`"
                        ));
                        continue;
                    }
                };
                let text = match std::fs::read_to_string(root.join(path)) {
                    Ok(t) => t,
                    Err(_) => {
                        failures.push(format!(
                            "{name}: names test `{test}` in {path}, which does not exist"
                        ));
                        continue;
                    }
                };
                let needle = format!("fn {test}");
                let found = text.lines().any(|l| {
                    let t = l.trim_start();
                    t.strip_prefix(&needle)
                        .map(|rest| rest.starts_with('(') || rest.starts_with('<'))
                        .unwrap_or(false)
                });
                if !found {
                    failures.push(format!(
                        "{name}: names test `{test}`, and {path} has no `fn {test}`"
                    ));
                }
            } else {
                failures.push(format!(
                    "{name}: cannot read evidence `{piece}`; it is `theorem NAME file.rs:LINE` or `test path::name`"
                ));
            }
        }
        if cell.state == "refuted" && evidence_tests(&cell.evidence).is_empty() {
            failures.push(format!(
                "{name}: refuted without a test; a cell says `refuted` only when a test asserts the counterexample"
            ));
        }
    }

    // Rule two: a theorem has a cell or a reason, and a reason that is now a
    // cell is a list that stopped being true.
    let claimed: BTreeSet<String> = cells
        .iter()
        .filter(|c| c.state == "proved")
        .flat_map(|c| evidence_theorems(&c.evidence))
        .collect();
    let excepted: BTreeSet<String> = unclaimed.iter().map(|(n, _, _)| n.clone()).collect();
    let known: BTreeSet<String> = theorems.iter().map(|(n, _)| n.clone()).collect();
    for (name, file) in &theorems {
        if claimed.contains(name) || excepted.contains(name) {
            continue;
        }
        failures.push(format!(
            "theorem `{name}` in {file}: no cell names it and {UNCLAIMED} does not carry a reason"
        ));
    }
    for (name, _, file) in &unclaimed {
        if !known.contains(name) {
            failures.push(format!(
                "`{name}` is listed in {UNCLAIMED} as a theorem in {file}, and it is not one any more"
            ));
        }
        if claimed.contains(name) {
            failures.push(format!(
                "`{name}` is a cell's evidence and also carries a reason in {UNCLAIMED}; drop the reason"
            ));
        }
    }

    // Rule three: a test has a cell or a reason. The population is the tests in
    // `crates/burhan/tests`, not the whole tree: every test in the tree would
    // make this a work list rather than a gate, and the crate is where the
    // claims the matrix is about are proven.
    let tests = match tests_in(&root) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };
    let bound: BTreeSet<String> = cells
        .iter()
        .flat_map(|c| evidence_tests(&c.evidence))
        .collect();
    let excepted_tests: BTreeSet<String> = unbound.iter().map(|(k, _)| k.clone()).collect();
    for test in &tests {
        if bound.contains(test) || excepted_tests.contains(test) {
            continue;
        }
        failures.push(format!(
            "test `{test}`: no cell names it and {UNBOUND} does not carry a reason"
        ));
    }
    for (key, _) in &unbound {
        if !tests.contains(key) {
            failures.push(format!(
                "`{key}` is listed in {UNBOUND}, and no test by that name is in the file"
            ));
        }
        if bound.contains(key) {
            failures.push(format!(
                "`{key}` is a cell's evidence and also carries a reason in {UNBOUND}; drop the reason"
            ));
        }
    }

    // Rule four: the count cannot shrink.
    let proved = cells.iter().filter(|c| c.state == "proved").count();
    if cells.len() < FLOOR_CELLS {
        failures.push(format!(
            "{} cells, and the floor is {FLOOR_CELLS}: a matrix that loses cells stopped measuring",
            cells.len()
        ));
    }
    if proved < FLOOR_PROVED {
        failures.push(format!(
            "{proved} proved cells, and the floor is {FLOOR_PROVED}: a theorem that left the matrix left it in silence"
        ));
    }

    let (tree, not_called, not_reported, wrong, wrong_statements, wording) = counts(&root, &cells);

    // A proved cell's statement is the theorem's, read from the crate. A hand
    // line that still calls the wording wrong is a line about a statement the
    // data no longer holds, and it hides the cells that do still need one.
    for line in &wording {
        let named = line.split(':').next().unwrap_or("").trim().to_string();
        if let Some(c) = cells.iter().find(|c| c.name() == named)
            && c.state == "proved" {
                failures.push(format!(
                    "{named}: proved, so its statement is the theorem's; the `# wording-review` line is stale"
                ));
            }
    }

    // The page is what the data produces, and it is no longer a file in git: every
    // pull request regenerated it and conflicted with every other one on it. What
    // stands where the comparison against a committed copy stood is the page this
    // tree produces: every row present, one mark per column, and every mark the
    // state the data gives that cell. A renderer that drops a cell drops a claim,
    // and that is what this refuses.
    let rendered = render(&cells, &unclaimed, &unbound, &tree, not_called, not_reported, &wrong, &wrong_statements, &wording, &statements, &rules, &trusted);
    match page_is_complete(&rendered, &cells) {
        Ok(marks) => println!("matrix: the page carries {marks} marks, one per row and column"),
        Err(e) => failures.push(e),
    }
    // The same data and the same tree render the same page twice: a page that
    // changes between two renders of one tree is a page a reader cannot compare
    // with the one the last run published.
    let again = render(&cells, &unclaimed, &unbound, &tree, not_called, not_reported, &wrong, &wrong_statements, &wording, &statements, &rules, &trusted);
    if again != rendered {
        failures.push(format!(
            "{PAGE} is not the same twice: two renders of one tree disagree"
        ));
    }
    // `--check` writes them too: the run that verified the page is the run that
    // publishes it, so a reader reaches the page without anyone committing it.
    if let Err(e) = write_generated(&root, &statements, &rendered) {
        failures.push(e);
    }

    let mut by_state: Vec<(String, usize)> = STATES
        .iter()
        .map(|s| (s.to_string(), cells.iter().filter(|c| c.state == *s).count()))
        .collect();
    by_state.retain(|(_, n)| *n > 0);
    let states: Vec<String> = by_state
        .iter()
        .map(|(s, n)| format!("{n} {s}"))
        .collect();
    let shapes: Vec<String> = SHAPES
        .iter()
        .map(|sh| {
            format!(
                "{} {sh}",
                cells.iter().filter(|c| c.shape == *sh).count()
            )
        })
        .collect();
    println!(
        "matrix: {} cells ({}; undefined by shape: {}), {} theorems in {SRC} ({} unclaimed), {} tests in {TESTS} ({} unbound)",
        cells.len(),
        states.join(", "),
        shapes.join(", "),
        theorems.len(),
        unclaimed.len(),
        tests.len(),
        unbound.len()
    );
    for r in &rebounds {
        // A moved line is not a failure: the cell still names the theorem it
        // names. It is printed because a data file whose lines are all stale is
        // a data file nobody has read lately.
        println!("matrix: rebound {r}");
    }
    if failures.is_empty() {
        println!("matrix: 0 failures");
        return 0;
    }
    for f in &failures {
        println!("matrix: {f}");
    }
    println!("matrix: {} failure(s)", failures.len());
    1
}


/// The mark a state prints as in the grid.
fn mark(state: &str) -> &'static str {
    match state {
        "proved" => "✓",
        "refuted" => "✗",
        "unwritten" => "—",
        _ => "·",
    }
}

/// The statements, one line per theorem: the name, a tab, the statement.
fn statements_text(statements: &BTreeMap<String, String>) -> String {
    let mut dump = String::new();
    for (name, statement) in statements {
        dump.push_str(&format!("{name}\t{statement}\n"));
    }
    dump
}

/// The two generated files, written where a build output belongs. Both modes write
/// them: neither is a diff against a committed copy any more, and a page only a
/// command can produce has to be produced somewhere a reader can reach.
fn write_generated(
    root: &Path,
    statements: &BTreeMap<String, String>,
    page: &str,
) -> Result<(), String> {
    let files = [(STATEMENTS, statements_text(statements)), (PAGE, page.to_string())];
    for (path, text) in files {
        let full = root.join(path);
        if let Some(dir) = full.parent()
            && let Err(e) = std::fs::create_dir_all(dir) {
                return Err(format!("{}: {e}", dir.display()));
            }
        if let Err(e) = std::fs::write(&full, &text) {
            return Err(format!("{}: {e}", full.display()));
        }
    }
    Ok(())
}

/// Every statement the file can hold: a name, a line of text, no tab in it.
fn statements_are_well_formed(statements: &BTreeMap<String, String>) -> Result<usize, String> {
    if statements.is_empty() {
        return Err(
            "the crate's statements came back empty, and the file would be a page with no lines"
                .to_string(),
        );
    }
    for (name, statement) in statements {
        if name.trim().is_empty() {
            return Err("a statement has no name, and a line with no name cannot be read".to_string());
        }
        if statement.trim().is_empty() {
            return Err(format!("`{name}` has no statement: the crate printed an empty line for it"));
        }
        if statement.contains('\t') || statement.contains('\n') {
            return Err(format!(
                "the statement for `{name}` carries a tab or a newline, and the file is one statement per line"
            ));
        }
    }
    Ok(statements.len())
}

/// Every cell the page was generated from, where the page puts it: one line per
/// row of the matrix, one cell per column, and each cell the mark the data's state
/// gives it.
///
/// This is the whole of the page check now, and it is a function so a test can hand
/// it a page that lost a cell: a check nobody has seen refuse is a check nobody
/// knows works.
fn page_is_complete(page: &str, cells: &[Cell]) -> Result<usize, String> {
    let mut rows: Vec<&str> = Vec::new();
    for c in cells {
        if !rows.contains(&c.row.as_str()) {
            rows.push(&c.row);
        }
    }
    let mut checked = 0usize;
    for row in &rows {
        let head = format!("| **{row}** |");
        let line = page
            .lines()
            .find(|l| l.starts_with(&head))
            .ok_or_else(|| format!("the page has no row for `{row}`"))?;
        let marks: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if marks.len() != COLUMNS.len() + 1 {
            return Err(format!(
                "the row for `{row}` has {} cells and {} columns need {}",
                marks.len(),
                COLUMNS.len(),
                COLUMNS.len() + 1
            ));
        }
        for (i, column) in COLUMNS.iter().enumerate() {
            let want = cells
                .iter()
                .find(|c| c.row == *row && c.column == *column)
                .map(|c| mark(&c.state))
                .unwrap_or(mark("undefined"));
            if marks[i + 1] != want {
                return Err(format!(
                    "the page says `{}` for `{row}/{column}` and the data says `{want}`",
                    marks[i + 1]
                ));
            }
            checked += 1;
        }
    }
    Ok(checked)
}

/// The page, from the two data files and nothing else. `--write` writes this
/// and `--check` compares it: a page that is not what the data produces is a
/// page that stopped being generated.
fn render(
    cells: &[Cell],
    unclaimed: &[(String, String, String)],
    unbound: &[(String, String)],
    tree: &str,
    not_called: usize,
    not_reported: usize,
    wrong: &[String],
    wrong_statements: &[String],
    wording: &[String],
    statements: &BTreeMap<String, String>,
    rules: &BTreeSet<String>,
    trusted: &BTreeMap<String, String>,
) -> String {
    let mut rows: Vec<&str> = Vec::new();
    for c in cells {
        if !rows.contains(&c.row.as_str()) {
            rows.push(&c.row);
        }
    }
    let count = |s: &str| cells.iter().filter(|c| c.state == s).count();
    let proved: Vec<&Cell> = cells.iter().filter(|c| c.state == "proved").collect();
    let closed_cells: Vec<&Cell> = proved
        .iter()
        .copied()
        .filter(|c| evidence_kind(c, rules) == "closed")
        .collect();
    let trusted_cells: Vec<&Cell> = proved
        .iter()
        .copied()
        .filter(|c| evidence_kind(c, rules) == "trusted-rule")
        .collect();
    let mixed_cells: Vec<&Cell> = proved
        .iter()
        .copied()
        .filter(|c| evidence_kind(c, rules) == "mixed")
        .collect();
    let unwritten: Vec<&Cell> = cells.iter().filter(|c| c.state == "unwritten").collect();
    let mut bound_tests = 0usize;
    let mut bound_cells = 0usize;
    for c in cells {
        let n = evidence_tests(&c.evidence).len();
        bound_tests += n;
        if n > 0 {
            bound_cells += 1;
        }
    }
    let total_tests = bound_tests + unbound.len();
    let mut names: Vec<String> = proved
        .iter()
        .flat_map(|c| evidence_theorems(&c.evidence))
        .collect();
    names.sort();
    names.dedup();

    let mut out: Vec<String> = vec![
        "# The claims matrix for `crates/burhan`".to_string(),
        String::new(),
    ];
    out.push("Generated from `gates/matrix/burhan.tsv` by `cargo xtask matrix --write`; edit the".into());
    out.push("data, not this page. The rows are the operations the crate proves things about, the".into());
    out.push("columns are the properties, and one cell is one claim. The tree the data was".into());
    out.push("measured on is the one named in the header of `gates/matrix/burhan.tsv`.".into());
    out.push(String::new());
    out.push("## This page is not coverage".into());
    out.push(String::new());
    let by_shape: Vec<String> = SHAPES
        .iter()
        .map(|sh| format!("{} {sh}", cells.iter().filter(|c| c.shape == *sh).count()))
        .collect();
    let kind_count = |k: &str| {
        cells
            .iter()
            .filter(|c| c.state == "proved" && evidence_kind(c, rules) == k)
            .count()
    };
    out.push(format!(
        "{} cells: **{} proved ({} closed, {} given a trusted rule), {} unwritten, {} undefined ({}), {} refuted**.",
        cells.len(),
        count("proved"),
        kind_count("closed"),
        kind_count("trusted-rule"),
        count("unwritten"),
        count("undefined"),
        by_shape.join(", "),
        count("refuted")
    ));
    out.push(String::new());
    out.push("A `proved` cell says a theorem with that name is in the tree. It does not say a test".into());
    out.push("calls it, and it does not say the theorem is right: every one of them rests on the".into());
    out.push("kernel rules, so a wrong rule makes all of them wrong at once and this page cannot".into());
    out.push("see it.".into());
    out.push(String::new());
    out.push(format!(
        "Read the unwritten column before the proved one. A matrix with {} of its {} cells",
        unwritten.len(),
        cells.len()
    ));
    out.push(format!(
        "empty is a work list, not a certificate. And {} of the crate's theorems are not cells",
        unclaimed.len()
    ));
    out.push("at all: they are in `gates/matrix/unclaimed.tsv` with the reason, listed below.".into());
    out.push(String::new());
    out.push(format!(
        "The tests are the third file. {} tests are in `crates/burhan/tests`, {} of them are not",
        total_tests,
        unbound.len()
    ));
    out.push("evidence for a cell, and each of those carries a reason in".into());
    out.push("`gates/matrix/unbound-tests.tsv`. A test that is neither bound nor accounted for is".into());
    out.push("refused.".into());
    out.push(String::new());
    out.push("## The matrix".into());
    out.push(String::new());
    out.push("`✓` proved, `✗` refuted, `—` unwritten, `·` not a property of that row.".into());
    out.push(String::new());
    out.push(format!("| row | {} |", COLUMNS.join(" | ")));
    out.push(format!("| --- |{}", " --- |".repeat(COLUMNS.len())));
    for row in &rows {
        let mut line = format!("| **{row}** |");
        for col in COLUMNS {
            let state = cells
                .iter()
                .find(|c| c.row == *row && c.column == col)
                .map(|c| c.state.as_str())
                .unwrap_or("undefined");
            line.push_str(&format!(" {} |", mark(state)));
        }
        out.push(line);
    }
    out.push(String::new());
    out.push(format!(
        "## The {} proved cells and the theorem behind each",
        closed_cells.len()
    ));
    out.push(String::new());
    out.push("| cell | theorem | in | what the kernel says | note |".into());
    out.push("| --- | --- | --- | --- | --- |".into());
    for c in &closed_cells {
        let mut thms: Vec<String> = Vec::new();
        let mut files: Vec<String> = Vec::new();
        for piece in c.evidence.split(';') {
            let piece = piece.trim();
            if let Some(rest) = piece.strip_prefix("theorem ") {
                let mut it = rest.split_whitespace();
                if let (Some(n), Some(w)) = (it.next(), it.next()) {
                    thms.push(format!("`{n}`"));
                    files.push(w.to_string());
                }
            }
        }
        let note = if c.note.trim().is_empty() || c.note.trim() == "-" {
            "-".to_string()
        } else {
            c.note.clone()
        };
        let said: Vec<String> = thms
            .iter()
            .zip(&files)
            .map(|(t, _)| {
                let name = t.trim_matches('`');
                match statements.get(name) {
                    Some(s) => format!("`{s}`"),
                    None => "(no report builds it: no statement to read)".to_string(),
                }
            })
            .collect();
        out.push(format!(
            "| `{}` | {} | `{}` | {} | {note} |",
            c.name(),
            thms.join(", "),
            files.join(", "),
            said.join("; ")
        ));
    }
    out.push(String::new());
    out.push(format!(
        "## The {} proved cells that are proved given a trusted rule",
        trusted_cells.len()
    ));
    out.push(String::new());
    out.push("A rule here is not a theorem: the kernel makes it, and nothing derives it. The".into());
    out.push("cell is still a claim about the crate and it still has a test, but it is not as".into());
    out.push("strong as a cell proved from theorems, so it is not counted with them.".into());
    out.push(String::new());
    out.push("| cell | rule, and what the crate says it is | note |".into());
    out.push("| --- | --- | --- |".into());
    for c in &trusted_cells {
        let mut rules_here: Vec<String> = Vec::new();
        for name in evidence_theorems(&c.evidence) {
            let said = match trusted.get(&name) {
                Some(s) => format!("`{s}`"),
                None => "(a kernel rule `peano::TRUSTED` does not name)".to_string(),
            };
            rules_here.push(format!("`{name}`: {said}"));
        }
        let note = if c.note.trim().is_empty() || c.note.trim() == "-" {
            "-".to_string()
        } else {
            c.note.clone()
        };
        out.push(format!(
            "| `{}` | {} | {note} |",
            c.name(),
            rules_here.join("<br>")
        ));
    }
    if !mixed_cells.is_empty() {
        out.push(String::new());
        out.push(format!(
            "## The {} proved cells with a theorem and a trusted rule in one evidence",
            mixed_cells.len()
        ));
        out.push(String::new());
        for c in &mixed_cells {
            out.push(format!("- `{}`: {}", c.name(), c.evidence));
        }
    }
    out.push(String::new());
    out.push(format!(
        "## The {} unwritten cells, by risk",
        unwritten.len()
    ));
    out.push(String::new());
    out.push("The risk column is a judgement, one line of reason each, and it is the only ordering".into());
    out.push("in this file. 1: a number in the program rests on it. 2: it blocks another proof.".into());
    out.push("3: nothing uses it yet.".into());
    if !wording.is_empty() {
        out.push(String::new());
        out.push(format!(
            "### The {} cells whose wording is not yet a proposition",
            wording.len()
        ));
        out.push(String::new());
        out.push("A statement that names a value the relation does not give (`a^b`), or that is".into());
        out.push("false at a case nobody looked at (`c = 0`), or that was never written at all, is".into());
        out.push("work for a proof that has not started. This list is the review that has to happen".into());
        out.push("before the next proof, not after it.".into());
        out.push(String::new());
        for w in wording {
            out.push(format!("- {w}"));
        }
    }
    if !wrong_statements.is_empty() {
        out.push(String::new());
        out.push(format!(
            "### The {} statements that were wrong",
            wrong_statements.len()
        ));
        out.push(String::new());
        for w in wrong_statements {
            out.push(format!("- {w}"));
        }
        out.push(String::new());
        out.push("The wording of a cell is written by intuition about the mathematics, and the proof".into());
        out.push("is the first time anyone reads it carefully. Two statements and three estimates".into());
        out.push("changed after a proof started and not before it.".into());
    }
    if !wrong.is_empty() {
        out.push(String::new());
        out.push(format!(
            "### The {} estimates that were wrong",
            wrong.len()
        ));
        out.push(String::new());
        for w in wrong {
            out.push(format!("- {w}"));
        }
    }
    out.push(String::new());
    out.push("**Every note here is an estimate, not a measurement.** Each one was written by reading".into());
    out.push("the rules that exist, and the proof is the measurement. Three cells said a lemma was".into());
    out.push("missing and the proof found it was not: `le/cancellation` needed no new lemma,".into());
    out.push("`le/distinct` needed no `zero_sum_at`, and `z/total` was not a proof at all. Read a note".into());
    out.push("as \"where to start looking\", never as a size.".into());
    out.push(String::new());
    out.push("| risk | cell | what it would take |".into());
    out.push("| --- | --- | --- |".into());
    let mut sorted: Vec<&Cell> = unwritten.clone();
    sorted.sort_by_key(|c| {
        let risk = c.risk.parse::<u8>().unwrap_or(9);
        let row = rows.iter().position(|r| *r == c.row).unwrap_or(9);
        let col = COLUMNS.iter().position(|x| *x == c.column).unwrap_or(9);
        (risk, row, col)
    });
    for c in &sorted {
        out.push(format!("| {} | `{}` | {} |", c.risk, c.name(), c.note));
    }
    out.push(String::new());
    out.push(format!("## The {} theorems that are not cells", unclaimed.len()));
    out.push(String::new());
    out.push("Every `pub fn` in `crates/burhan/src` that returns a theorem is either a cell above".into());
    out.push("or a row in `gates/matrix/unclaimed.tsv`, and `cargo xtask matrix --check` refuses a".into());
    out.push("theorem that is neither. These are the ones that are not cells, by the reason the file".into());
    out.push("gives:".into());
    out.push(String::new());
    out.push("| reason | count | what it means |".into());
    out.push("| --- | --- | --- |".into());
    for reason in REASONS {
        let n = unclaimed.iter().filter(|(_, r, _)| r == reason).count();
        if n == 0 {
            continue;
        }
        let meaning = match reason {
            "rule" => "a trusted rule or the function behind one: pinned by `tests/trusted_lists.rs`, and a rule is not a property of an operation",
            "structural" => "a rule about the shape of a proof, not about an operation",
            "instance" => "a numeral instance of a theorem that does have a cell",
            "applied" => "a claim about a number the program uses: it belongs in an applied matrix, which does not exist yet",
            _ => "a theorem that should have a cell and does not",
        };
        out.push(format!("| {reason} | {n} | {meaning} |"));
    }
    out.push(String::new());
    for reason in REASONS {
        let list: Vec<String> = unclaimed
            .iter()
            .filter(|(_, r, _)| r == reason)
            .map(|(n, _, _)| format!("`{n}`"))
            .collect();
        if list.is_empty() {
            continue;
        }
        out.push(format!("- **{reason}** ({}): {}", list.len(), list.join(", ")));
    }
    out.push(String::new());
    out.push(format!(
        "## The {} tests that are not evidence for a cell",
        unbound.len()
    ));
    out.push(String::new());
    out.push(format!(
        "A cell's evidence can name a test, and {bound_cells} cells do, over {bound_tests} tests."
    ));
    out.push("The rest of the suite covers".into());
    out.push("rules, the kernel's own machinery, or the certificate about a program constant, and".into());
    out.push("`cargo xtask matrix --check` refuses a test that is neither bound nor listed here:".into());
    out.push(String::new());
    out.push("| reason | count | what it means |".into());
    out.push("| --- | --- | --- |".into());
    for reason in TEST_REASONS {
        let n = unbound.iter().filter(|(_, r)| r == reason).count();
        if n == 0 {
            continue;
        }
        let meaning = match reason {
            "rule" => "the test exercises a trusted rule or pins the trusted base, and a rule is not a cell",
            "structural" => "the test exercises the definition of negation, which is a rule about shape",
            "kernel" => "the test exercises the kernel's own machinery: definitions, chains, the evaluator, the parser",
            "applied" => "the test exercises a certificate about a number the program uses",
            "incidental" => "the test calls a cell's theorem as a step in something else, so binding it would claim it is evidence for a property it is not about",
            _ => "a test that should be evidence for a cell and is not",
        };
        out.push(format!("| {reason} | {n} | {meaning} |"));
    }
    out.push(String::new());
    out.push("## What the four states mean".into());
    out.push(String::new());
    out.push("- **proved** - a theorem with that name is in the tree, at the file named in the data.".into());
    out.push("- **refuted** - the property is false, and a test asserts the counterexample.".into());
    out.push("- **unwritten** - nobody wrote it: no theorem, no test, no counterexample. A claim".into());
    out.push("  that is false and unrecorded is also unwritten, and its note says so.".into());
    out.push("- **undefined** - the property is not a property of that row, and no amount of work".into());
    out.push("  makes it one. `add/distributive-left` is the example: addition does not distribute".into());
    out.push("  over multiplication.".into());
    out.push(String::new());
    out.push("`undefined` is a category error, not a missing proof: the law presupposes something".into());
    out.push("the row does not have. Three shapes cover all of them, and every `undefined` cell carries".into());
    out.push("the shape it is in its note: a law that needs an order where the row has none (`z.rs`".into());
    out.push("has no `<=`), a law that needs an operation where the row is a relation (`DivMod` and".into());
    out.push("`Pow` are relations, so there is no `a/k` or `a^b` to cancel, be injective or be".into());
    out.push("distinct in), and a law that needs a second operation (`*` distributes over `+`, which".into());
    out.push("is `mul`'s row and not `add`'s).".into());
    out.push(String::new());
    out.push("The state that does the most damage is `unwritten` on a property that does not belong".into());
    out.push("to its row: it says a proof is missing, a reader counts it as work, and nobody can ever".into());
    out.push("do it. `add/total` and `mul/total` said exactly that until the matrix was pointed at".into());
    out.push("`907f1d9` - comparability is a property of `<=`, and the note under `add/total` was".into());
    out.push("describing `le/total`. A cell that claims work that cannot exist is worse than an empty".into());
    out.push("one, because it looks like a plan.".into());
    out.push(String::new());
    out.push("## What this page does not say".into());
    out.push(String::new());
    out.push(format!(
        "- It does not say a proved cell is checked. Measured on `{tree}`: {not_called} of the {}",
        names.len()
    ));
    out.push(format!(
        "  theorem names this page lists are called by no test in `crates/burhan/tests/`, and {not_reported} of"
    ));
    out.push("  them are theorems no `report()` rebuilds (a kernel rule is left out of that count:".into());
    out.push("  a rule is not a theorem a report can rebuild). Both counts are read from the tree on".into());
    out.push("  every run,".into());
    out.push("  so they cannot go stale in this file.".into());
    out.push("- It does not say the program uses any of this: no crate depends on `burhan`, and no".into());
    out.push("  non-test code calls it. What connects a proof to a number in the program is a test".into());
    out.push("  that reads the constant, and those live beside the constant.".into());
    out.push("- It does not cover the trusted rules. `peano::TRUSTED` and `tests/trusted_lists.rs`".into());
    out.push("  pin those by name and by count, and a rule is not a cell here.".into());
    out.push("- No cell is `refuted` today. That is not because every property holds:".into());
    out.push("  `le/commutative` is false and is marked unwritten, because a refuted cell needs a".into());
    out.push("  test that asserts the counterexample and no such test exists.".into());
    out.push(String::new());
    out.push("## Regenerating".into());
    out.push(String::new());
    out.push("`cargo xtask matrix --write` writes this page from the three data files, and".into());
    out.push("`cargo xtask matrix --check` refuses a page that is not what they produce, a cell whose".into());
    out.push("theorem or test is gone, a theorem that is neither a cell nor a reason, a reason whose".into());
    out.push("theorem is now a cell, and a count below the floor. A theorem that moved to another".into());
    out.push("line is printed as a rebound and does not fail.".into());
    out.push(String::new());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "\
pub fn add_comm() -> Result<Thm, Error> { todo!() }
pub fn add_comm_at(a: &Expr) -> Result<Thm, Error> { todo!() }
pub fn mentions(p: &Prop, e: &Expr) -> bool { todo!() }
pub fn subst(t: &Thm) -> Result<Thm, Error> { todo!() }
";

    /// The defect this pins: the stamp hashed every byte of `crates/burhan`, so a
    /// comment, a moved line or a renamed local demanded a re-measure, and a batch
    /// of merges could not land because of a file nobody's cell reads. The stamp
    /// hashes the inventory instead - the theorem names and the test names - so a
    /// comment cannot move it and a new theorem must.
    #[test]
    fn the_stamp_is_the_inventory_and_not_the_bytes() {
        let root = std::env::temp_dir().join(format!("xtask-matrix-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("crates/burhan/src")).expect("src");
        std::fs::create_dir_all(root.join("crates/burhan/tests")).expect("tests");
        let file = root.join("crates/burhan/src").join("peano.rs");
        std::fs::write(&file, "pub fn add_comm() -> Result<Thm, Error> { todo!() }\n").expect("write");
        let first = crate_fingerprint(&root).expect("fingerprint");
        std::fs::write(
            &file,
            "// a comment changes no cell\npub fn add_comm() -> Result<Thm, Error> { todo!() }\n",
        )
        .expect("write");
        assert_eq!(crate_fingerprint(&root).expect("fingerprint"), first, "a comment moved the stamp");
        std::fs::write(
            &file,
            "pub fn add_comm() -> Result<Thm, Error> { todo!() }\npub fn mul_comm() -> Result<Thm, Error> { todo!() }\n",
        )
        .expect("write");
        assert_ne!(
            crate_fingerprint(&root).expect("fingerprint"),
            first,
            "a new theorem did not move the stamp"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A name is a whole name: `add_comm` is not a prefix of `add_comm_at`.
    /// The second file has the instance and not the theorem, so a lookup that
    /// matches on `contains` answers with the instance's line and says the
    /// theorem is there. That is the failure this test exists for: it is how a
    /// cell goes on saying `proved` after its theorem was deleted and only the
    /// numeral instance was left.
    #[test]
    fn a_theorem_name_is_not_a_prefix_of_another() {
        assert_eq!(theorem_line(SRC, "add_comm"), Some(1));
        assert_eq!(theorem_line(SRC, "add_comm_at"), Some(2));
        assert_eq!(theorem_line(SRC, "add_comm_at_x"), None);
        let only_the_instance = "pub fn add_comm_at(a: &Expr) -> Result<Thm, Error> { todo!() }\n";
        assert_eq!(theorem_line(only_the_instance, "add_comm"), None);
    }

    /// The population is the functions that return a theorem, not every `pub fn`.
    #[test]
    fn only_the_functions_that_return_a_theorem_are_theorems() {
        assert_eq!(
            theorems_in(SRC),
            vec![
                "add_comm".to_string(),
                "add_comm_at".to_string(),
                "subst".to_string()
            ]
        );
    }

    /// The two kinds of evidence are told apart, and a theorem line carries its
    /// file so the cell can name where the theorem is.
    #[test]
    fn evidence_splits_into_theorems_and_tests() {
        let ev = "theorem add_comm peano.rs:248; theorem add_cancel peano.rs:437";
        assert_eq!(
            evidence_theorems(ev),
            vec!["add_comm".to_string(), "add_cancel".to_string()]
        );
        assert!(evidence_tests(ev).is_empty());
        let ev = "test crates/burhan/tests/or.rs::the_numeral_instance_is_two";
        assert_eq!(
            evidence_tests(ev),
            vec!["crates/burhan/tests/or.rs::the_numeral_instance_is_two".to_string()]
        );
        assert!(evidence_theorems(ev).is_empty());
    }

    /// A page that lost a cell is a page that lost a claim, and a page that moved a
    /// mark is a page that says something the data does not. Both directions: a
    /// check that says "complete" to everything passes the first half of this test
    /// and fails the rest.
    #[test]
    fn a_page_that_lost_a_cell_is_refused_and_a_whole_one_is_not() {
        let cell = |column: &str, state: &str| Cell {
            row: "z".to_string(),
            column: column.to_string(),
            state: state.to_string(),
            evidence: "-".to_string(),
            risk: "3".to_string(),
            note: "-".to_string(),
            shape: "-".to_string(),
        };
        let cells = vec![cell("commutative", "proved"), cell("identity", "unwritten")];
        let mut line = String::from("| **z** |");
        for column in COLUMNS {
            let state = cells
                .iter()
                .find(|c| c.row == "z" && c.column == column)
                .map(|c| c.state.as_str())
                .unwrap_or("undefined");
            line.push_str(&format!(" {} |", mark(state)));
        }
        let good = format!("| row | {} |\n| --- | --- |\n{line}\n", COLUMNS.join(" | "));
        assert!(
            page_is_complete(&good, &cells).is_ok(),
            "the page the data produces is refused"
        );
        assert!(
            page_is_complete("", &cells).is_err(),
            "a page with no rows was accepted"
        );
        let moved = good.replace(mark("unwritten"), mark("proved"));
        assert!(
            page_is_complete(&moved, &cells).is_err(),
            "a page whose mark disagrees with the data was accepted"
        );
        let short = good.replace(&format!(" {} |", mark("undefined")), "");
        assert!(
            page_is_complete(&short, &cells).is_err(),
            "a row with a column missing was accepted"
        );
    }
}
