//! The claims matrix, checked in both directions.
//!
//! A cell is a `cell!` declaration in `crates/burhan`: the row, the column, the
//! state, the evidence, a risk, a shape and a note, written beside the theorem it
//! is about. `gates/matrix/unclaimed.tsv` is one line per theorem of the crate
//! that no cell names, with the reason it is not a cell, and
//! `gates/matrix/unbound-tests.tsv` is the same for a test. This command reads
//! all three and checks them against the tree.
//!
//! Why the cells are read out of the source and not out of a data file: the
//! matrix was `gates/matrix/burhan.tsv`, 66 cells in one file, and every theorem
//! pull request edited it. Measured on 12 December, every merge conflict across
//! the 34 open pull requests was in a shared data file - that tsv,
//! `gates/laws/*.txt`, `docs/lanes.md` - and none was in code. Collecting the
//! declarations at run time would take `inventory` or `linkme` and this tree
//! takes no third-party code, so the reader is this scan.
//!
//! A scan can lose a cell without saying so, which is what the rules below are
//! for, and each one exists because the other direction is invisible:
//!
//! - A declaration must be readable. The reader refuses a `cell!` it cannot
//!   parse, a field it does not know, a word that is not one of the vocabulary's,
//!   and a state whose shape or risk contradicts it. It never skips: a scan that
//!   skips what it does not understand reports a table it did not see.
//! - A cell is one claim. The same `(row, column)` declared twice is refused, and
//!   so is a place in the grid - `ROWS` by `COLUMNS` - that nobody declared,
//!   because the page would print `undefined` there and nobody would have decided
//!   it.
//! - A declaration the page does not carry is refused. The page check names the
//!   cell, so a renderer that drops a row, a column or a mark is a failure and not
//!   a page that looks complete.
//! - A cell's evidence must resolve. A `proved` cell names a theorem and the
//!   file it is in; a `refuted` cell names a test, because a counterexample
//!   nobody asserts is a claim and not a finding. A theorem that moved to
//!   another line is not a failure - the line is printed and the cell stands.
//! - A theorem's fingerprint must match the function it names. The evidence
//!   carries the digest of that function's own text, comments and whitespace
//!   removed, and the check recomputes it from the tree: a proof edited into
//!   proving something else fails the cell that claimed it, by name. A name and
//!   a line say a function is there; they say nothing about what it proves.
//!   `--print-digests` prints the fingerprint the tree has, and it is the same
//!   function the check compares with.
//! - Every function a proof is built out of carries a fingerprint: the cells'
//!   theorems in the declaration, and the helpers - the steps, rewrites and
//!   bridges no cell names - in `gates/matrix/helpers.tsv`. A helper with no row
//!   is a failure, because a function nobody fingerprinted can change and nothing
//!   is asked about it. The helpers are where most of the edges are: measured on
//!   this tree, a change to `le_elim` puts six cells on the suspect list and
//!   seven of the nine lines are one call away.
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
//! generated files resolved took the clean ones from 1 to 14. The two lists stay
//! in git - a reason is written by a person - and the two generated files are
//! written to `target/matrix/` and published by the run that checked them.
//!
//! `--check` therefore verifies what it just produced instead of comparing it with
//! a copy that every branch had to regenerate by hand. What that gives up is the
//! diff against the last commit: a renderer that changed its prose without
//! changing a cell is no longer refused, and it is visible in the published page
//! instead. What it keeps is every rule below, and the page itself: every row, one
//! mark per column, and each mark the state the declaration gives that cell.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::graph;

const CELL_TREE: &str = "crates/burhan";
const RECORDS: &str = "gates/matrix/burhan-records.tsv";
const UNCLAIMED: &str = "gates/matrix/unclaimed.tsv";
const UNBOUND: &str = "gates/matrix/unbound-tests.tsv";
/// The fingerprints of the functions no cell names: the helpers a proof is built
/// out of. One row per function, `name<TAB>file<TAB>fingerprint`.
const HELPERS: &str = "gates/matrix/helpers.tsv";
const TESTS: &str = "crates/burhan/tests";
const SRC: &str = "crates/burhan/src";
const PAGE: &str = "target/matrix/burhan-matrix.md";
const STATEMENTS: &str = "target/matrix/burhan-statements.tsv";

/// The rows, in the order the page prints them. A row a declaration names and
/// this list does not is a row nobody decided where to put.
const ROWS: [&str; 6] = ["add", "mul", "le", "divmod", "pow", "z"];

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

/// The risks: the three a cell that is not proved can carry, and `-` on every
/// cell that is not `unwritten`. A risk on a proved cell is a number nobody
/// reads, and the page would not print it, so the reader refuses it.
const RISKS: [&str; 4] = ["1", "2", "3", "-"];

/// The records a proof leaves about a cell, in `gates/matrix/burhan-records.tsv`:
/// what an estimate said before the proof read it, what a statement said, and the
/// wording a proof has not yet had to read.
const RECORD_KINDS: [&str; 3] = ["wrong-estimate", "wrong-statement", "wording-review"];

/// The three category errors a cell can be. An `undefined` cell that does not
/// say which one it is has not been read, and a cell that is not `undefined`
/// cannot be any of them.
const SHAPES: [&str; 3] = ["order", "operation", "second-operation"];

/// One cell, as a `cell!` declaration wrote it.
///
/// The fields are text: the reader is a source scan, so the words arrive as the
/// author wrote them, and each one is checked against the vocabulary before it
/// reaches the page. `at` is where the declaration is, for a message that has to
/// point at one of two.
#[derive(Debug)]
struct Cell {
    row: String,
    column: String,
    state: String,
    evidence: String,
    risk: String,
    note: String,
    shape: String,
    at: String,
}

impl Cell {
    /// The name every message uses. A cell is `row/column` everywhere: in the
    /// declaration, in the generated page, and in a failure.
    fn name(&self) -> String {
        format!("{}/{}", self.row, self.column)
    }

    /// Everything the declaration said, in one line, for the fingerprint: two
    /// cell sets that differ anywhere must hash differently. The line the
    /// declaration is on is left out - a line moves and a cell does not.
    fn canonical(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            self.name(),
            self.state,
            self.evidence,
            self.risk,
            self.shape,
            self.note
        )
    }
}

/// The seven fields a declaration carries, in the order a message lists them.
const FIELD_NAMES: [&str; 7] = ["row", "column", "state", "evidence", "risk", "shape", "note"];

/// A reader over the inside of one `cell!`.
///
/// It is not a Rust parser: it reads the one shape a declaration is written in,
/// and it answers an error for anything else rather than skipping to the next
/// field. Skipping is the failure this whole module exists to refuse - a scan
/// that walks past what it does not understand reports a table it did not see.
struct Fields<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Fields<'a> {
    fn new(text: &'a str) -> Self {
        Fields { text, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Whitespace, `//` to the end of the line, and `/* */` including the nesting
    /// Rust allows. A comment between two fields is not a field, and anything else
    /// ends the trivia: it is the next field's name, a brace, or the end.
    fn trivia(&mut self) -> Result<(), String> {
        loop {
            let Some(b) = self.peek() else { return Ok(()) };
            let next = self.text.as_bytes().get(self.at + 1).copied();
            if b.is_ascii_whitespace() {
                self.at += 1;
            } else if b == b'/' && next == Some(b'/') {
                self.at = past_line_comment(self.text.as_bytes(), self.at);
            } else if b == b'/' && next == Some(b'*') {
                self.at = past_block_comment(self.text.as_bytes(), self.at)?;
            } else {
                return Ok(());
            }
        }
    }

    fn ident(&mut self) -> Option<String> {
        let start = self.at;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.at += 1;
            } else {
                break;
            }
        }
        if self.at == start {
            None
        } else {
            Some(self.text[start..self.at].to_string())
        }
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.at;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.at += 1;
            } else {
                break;
            }
        }
        if self.at == start {
            None
        } else {
            self.text[start..self.at].parse().ok()
        }
    }

    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, b: u8, what: &str) -> Result<(), String> {
        if self.eat(b) {
            Ok(())
        } else {
            Err(format!("expected {what}, and the declaration has {}", self.found()))
        }
    }

    /// What is here, for a message: the next few bytes, or the end.
    fn found(&self) -> String {
        if self.peek().is_none() {
            return "nothing left".to_string();
        }
        let end = (self.at + 12).min(self.text.len());
        format!("`{}`", String::from_utf8_lossy(&self.text.as_bytes()[self.at..end]))
    }

    /// A string literal, unescaped. The four escapes are the four a declaration
    /// needs; anything else is refused rather than passed through, because a
    /// value the reader guesses is a value the page prints wrong.
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"', "a string literal")?;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err("a string literal is never closed".to_string()),
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    match self.peek() {
                        Some(b'n') => {
                            out.push('\n');
                            self.at += 1;
                        }
                        Some(b't') => {
                            out.push('\t');
                            self.at += 1;
                        }
                        Some(b'\\') => {
                            out.push('\\');
                            self.at += 1;
                        }
                        Some(b'"') => {
                            out.push('"');
                            self.at += 1;
                        }
                        _ => {
                            return Err(
                                "a string literal carries an escape the reader does not know; it knows \\n, \\t, \\\\ and \\\""
                                    .to_string(),
                            );
                        }
                    }
                }
                Some(_) => {
                    let ch = match self.text[self.at..].chars().next() {
                        Some(c) => c,
                        None => return Err("a string literal ends early".to_string()),
                    };
                    out.push(ch);
                    self.at += ch.len_utf8();
                }
            }
        }
    }
}

/// Every `.rs` file under `dir`, sorted, with `target/` left out.
///
/// The population is the whole crate and not a list of files: a declaration in a
/// file the reader was not told about is a cell the page would not carry, and a
/// list of files is a thing to forget.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut here: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    here.sort();
    for path in here {
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("target") {
                continue;
            }
            rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// The index just past a `//` comment that starts at `at`: the newline, or the
/// end of the file.
fn past_line_comment(bytes: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

/// The index just past a `/* */` comment that starts at `at`, nesting included.
fn past_block_comment(bytes: &[u8], at: usize) -> Result<usize, String> {
    let mut i = at + 2;
    let mut nest = 1usize;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            nest += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            nest -= 1;
            i += 2;
            if nest == 0 {
                return Ok(i);
            }
        } else {
            i += 1;
        }
    }
    Err("a `/*` comment is never closed".to_string())
}

/// The index just past a string literal that starts at `at`.
fn past_string(bytes: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

/// Every `cell!` invocation in one file's text, with the line each one starts on.
///
/// The reader finds the token `cell!` in code and not in a comment or a string,
/// takes the braces that follow it, and hands the inside to `parse_cell`. A
/// `cell!` in code with no braces after it is a failure and not a skip: it is a
/// declaration somebody wrote that this reader could not see.
fn invocations(text: &str) -> Result<Vec<(usize, String)>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => i = past_line_comment(bytes, i),
            b'/' if bytes.get(i + 1) == Some(&b'*') => i = past_block_comment(bytes, i)?,
            b'"' => i = past_string(bytes, i),
            b'c' if bytes[i..].starts_with(b"cell!") => {
                let before = if i == 0 { b' ' } else { bytes[i - 1] };
                if before.is_ascii_alphanumeric() || before == b'_' {
                    i += 1;
                    continue;
                }
                let line = 1 + bytes[..i].iter().filter(|b| **b == b'\n').count();
                let mut skip = Fields::new(text);
                skip.at = i + 5;
                skip.trivia().map_err(|e| format!("line {line}: {e}"))?;
                if bytes.get(skip.at) != Some(&b'{') {
                    return Err(format!(
                        "line {line}: `cell!` is not followed by `{{`, and the reader takes the braces that follow it"
                    ));
                }
                let (body, after) = braced(text, skip.at).map_err(|e| format!("line {line}: {e}"))?;
                out.push((line, body));
                i = after;
            }
            _ => i += 1,
        }
    }
    Ok(out)
}

/// The text between the brace at `at` and the one that closes it, and where that
/// closing brace ends. Strings and comments are walked over, so a brace in a note
/// is not a brace.
fn braced(text: &str, at: usize) -> Result<(String, usize), String> {
    let bytes = text.as_bytes();
    let mut i = at;
    let mut depth = 0usize;
    let start = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Ok((text[start..i - 1].to_string(), i));
                }
            }
            b'"' => i = past_string(bytes, i),
            b'/' if bytes.get(i + 1) == Some(&b'/') => i = past_line_comment(bytes, i),
            b'/' if bytes.get(i + 1) == Some(&b'*') => i = past_block_comment(bytes, i)?,
            _ => i += 1,
        }
    }
    Err("a `cell!` is never closed: the braces that follow it do not balance".to_string())
}

/// One `cell!` body, as a `Cell`.
///
/// Every field is required and no field may be written twice. The words are
/// checked against the vocabulary the page can print, and the three pairs that
/// have to agree do: `undefined` with a shape and only `undefined` with one,
/// `unwritten` with a risk and only `unwritten` with one. A word outside the
/// vocabulary is refused here even though the crate would not compile either -
/// the page is what this command produces, and a page with a state it cannot
/// render is a page that says something nobody decided.
fn parse_cell(rel: &str, line: usize, body: &str) -> Result<Cell, String> {
    let at = |m: String| format!("{rel}:{line}: {m}");
    let mut f = Fields::new(body);
    let mut got: BTreeMap<String, String> = BTreeMap::new();
    let mut evidence: Vec<String> = Vec::new();
    f.trivia().map_err(at)?;
    while f.peek().is_some() {
        let name = match f.ident() {
            Some(n) => n,
            None => {
                return Err(at(format!(
                    "a field name is expected, and the declaration has {}",
                    f.found()
                )));
            }
        };
        if !FIELD_NAMES.contains(&name.as_str()) {
            return Err(at(format!(
                "`{name}` is not a field of a cell; the seven are {}",
                FIELD_NAMES.join(", ")
            )));
        }
        if got.contains_key(&name) {
            return Err(at(format!("`{name}` is written twice")));
        }
        f.trivia().map_err(at)?;
        f.expect(b':', "`:` after a field name").map_err(at)?;
        f.trivia().map_err(at)?;
        if name == "evidence" {
            f.expect(b'[', "`[` after `evidence:`").map_err(at)?;
            loop {
                f.trivia().map_err(at)?;
                if f.eat(b']') {
                    break;
                }
                let kind = match f.ident() {
                    Some(k) => k,
                    None => {
                        return Err(at(format!(
                            "an evidence piece is `theorem(..)` or `test(..)`, and the declaration has {}",
                            f.found()
                        )));
                    }
                };
                f.trivia().map_err(at)?;
                f.expect(b'(', "`(` after an evidence kind").map_err(at)?;
                match kind.as_str() {
                    "theorem" => {
                        f.trivia().map_err(at)?;
                        let tname = f.string().map_err(at)?;
                        f.trivia().map_err(at)?;
                        f.expect(b',', "`,` between a theorem's name and its file")
                            .map_err(at)?;
                        f.trivia().map_err(at)?;
                        let file = f.string().map_err(at)?;
                        f.trivia().map_err(at)?;
                        f.expect(b',', "`,` between a theorem's file and its line")
                            .map_err(at)?;
                        f.trivia().map_err(at)?;
                        let number = match f.number() {
                            Some(n) => n,
                            None => return Err(at("a theorem's line is a number".to_string())),
                        };
                        f.trivia().map_err(at)?;
                        // The fingerprint is the fourth argument and it is read
                        // here but judged in the rule below: a declaration that
                        // predates the field still parses, so the tree can be
                        // measured before every cell has one.
                        let mut digest = String::from("-");
                        if f.eat(b',') {
                            f.trivia().map_err(at)?;
                            digest = f.string().map_err(at)?;
                            f.trivia().map_err(at)?;
                        }
                        f.expect(
                            b')',
                            "`)` after a theorem's line and its fingerprint",
                        )
                        .map_err(at)?;
                        if digest == "-" {
                            evidence.push(format!("theorem {tname} {file}:{number}"));
                        } else {
                            evidence.push(format!("theorem {tname} {file}:{number} {digest}"));
                        }
                    }
                    "test" => {
                        f.trivia().map_err(at)?;
                        let path = f.string().map_err(at)?;
                        f.trivia().map_err(at)?;
                        f.expect(b')', "`)` after a test's path").map_err(at)?;
                        evidence.push(format!("test {path}"));
                    }
                    other => {
                        return Err(at(format!(
                            "`{other}` is not an evidence kind; the two are theorem and test"
                        )));
                    }
                }
                f.trivia().map_err(at)?;
                if f.eat(b',') {
                    continue;
                }
                f.expect(b']', "`,` or `]` after an evidence piece").map_err(at)?;
                break;
            }
            got.insert(name, String::new());
        } else {
            let value = f.string().map_err(at)?;
            got.insert(name, value);
        }
        f.trivia().map_err(at)?;
        if f.eat(b',') {
            f.trivia().map_err(at)?;
            continue;
        }
        break;
    }
    f.trivia().map_err(at)?;
    if f.peek().is_some() {
        return Err(at(format!(
            "the declaration carries {} after its last field",
            f.found()
        )));
    }
    let missing: Vec<&str> = FIELD_NAMES
        .iter()
        .copied()
        .filter(|n| !got.contains_key(*n))
        .collect();
    if !missing.is_empty() {
        return Err(at(format!(
            "a cell carries {}; this one has no {}",
            FIELD_NAMES.join(", "),
            missing.join(", ")
        )));
    }
    let row = got["row"].clone();
    let column = got["column"].clone();
    let state = got["state"].clone();
    let risk = got["risk"].clone();
    let shape = got["shape"].clone();
    let note = got["note"].clone();
    if !ROWS.contains(&row.as_str()) {
        return Err(at(format!("`{row}` is not a row; the six are {}", ROWS.join(", "))));
    }
    if !COLUMNS.contains(&column.as_str()) {
        return Err(at(format!(
            "`{column}` is not a column; the eleven are {}",
            COLUMNS.join(", ")
        )));
    }
    if !STATES.contains(&state.as_str()) {
        return Err(at(format!(
            "`{state}` is not a state; the four are {}",
            STATES.join(", ")
        )));
    }
    if !RISKS.contains(&risk.as_str()) {
        return Err(at(format!(
            "`{risk}` is not a risk; the four are {}",
            RISKS.join(", ")
        )));
    }
    if shape != "-" && !SHAPES.contains(&shape.as_str()) {
        return Err(at(format!(
            "`{shape}` is not a shape; the three are {}, and every cell that is not undefined says -",
            SHAPES.join(", ")
        )));
    }
    if state == "undefined" && shape == "-" {
        return Err(at(
            "an `undefined` cell says which category error it is; this one says `-`".to_string(),
        ));
    }
    if state != "undefined" && shape != "-" {
        return Err(at(format!(
            "`{state}` carries the shape `{shape}`, and only an `undefined` cell has one"
        )));
    }
    if state == "unwritten" && risk == "-" {
        return Err(at(
            "an `unwritten` cell carries the risk it would be: 1, 2 or 3".to_string(),
        ));
    }
    if state != "unwritten" && risk != "-" {
        return Err(at(format!(
            "`{state}` carries the risk `{risk}`, and only an `unwritten` cell has one"
        )));
    }
    if note.trim().is_empty() {
        return Err(at("a cell's note is at least `-`".to_string()));
    }
    Ok(Cell {
        row,
        column,
        state,
        evidence: if evidence.is_empty() {
            "-".to_string()
        } else {
            evidence.join("; ")
        },
        risk,
        note,
        shape,
        at: format!("{rel}:{line}"),
    })
}

/// Every cell one file's text declares.
fn cells_in_text(rel: &str, text: &str) -> Result<Vec<Cell>, String> {
    let mut out = Vec::new();
    for (line, body) in invocations(text).map_err(|e| format!("{rel}: {e}"))? {
        out.push(parse_cell(rel, line, &body)?);
    }
    Ok(out)
}

/// Every cell the crate declares, from every `.rs` file under it.
fn scan_cells(root: &Path) -> Result<Vec<Cell>, String> {
    let mut files = Vec::new();
    rs_files(&root.join(CELL_TREE), &mut files)?;
    files.sort();
    let mut out = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        out.extend(cells_in_text(&rel, &text)?);
    }
    if out.is_empty() {
        return Err(format!(
            "{CELL_TREE}: no `cell!` declaration in the crate, and the matrix is the whole of it"
        ));
    }
    // The page's order is the order of `ROWS` and `COLUMNS`, not the order of the
    // files and not the order the declarations were written in: a cell that moves
    // between files, or a theorem that gains its cell later, does not move on the
    // page. Sorting here is what makes every table below it stable.
    let row_of = |name: &str| ROWS.iter().position(|r| *r == name).unwrap_or(ROWS.len());
    let column_of = |name: &str| COLUMNS.iter().position(|c| *c == name).unwrap_or(COLUMNS.len());
    out.sort_by_key(|c| (row_of(&c.row), column_of(&c.column)));
    Ok(out)
}

/// The rules that need the whole set: one cell per place in the grid, and no
/// place declared twice.
///
/// The grid is `ROWS` by `COLUMNS` and every place in it is a claim, so a place
/// nobody declared is a cell the page would print as `undefined` without anyone
/// having decided it. That is the direction a scan loses without saying so, and
/// it is why this is a failure and not a note.
fn grid_failures(cells: &[Cell]) -> Vec<String> {
    let mut out = Vec::new();
    let mut places: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for c in cells {
        places.entry(c.name()).or_default().push(c.at.as_str());
    }
    for (name, at) in &places {
        if at.len() > 1 {
            out.push(format!(
                "{name}: declared {} times, at {}, and a cell is one claim",
                at.len(),
                at.join(" and ")
            ));
        }
    }
    for row in ROWS {
        for column in COLUMNS {
            let name = format!("{row}/{column}");
            if !places.contains_key(&name) {
                out.push(format!(
                    "{name}: the grid is {} rows by {} columns and this cell is not declared",
                    ROWS.len(),
                    COLUMNS.len()
                ));
            }
        }
    }
    out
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

/// One record a proof left about a cell.
///
/// A record is not a cell: it says what an estimate or a statement said before a
/// proof read it, and it belongs to a cell rather than describing one. It stays in
/// git because it is written by a person, and it is read strictly so that a record
/// about a cell that does not exist is refused instead of printed under a heading
/// that has lost its subject.
struct Record {
    kind: String,
    cell: String,
    text: String,
}

impl Record {
    /// The line the page prints. A wording review reads as a sentence about the
    /// cell (`pow/identity: ...`); a record of what an estimate said already
    /// begins with a verb (`le/cancellation said it needed a lemma`).
    fn line(&self) -> String {
        if self.kind == "wording-review" {
            format!("{}: {}", self.cell, self.text)
        } else {
            format!("{} {}", self.cell, self.text)
        }
    }
}

/// `kind<TAB>cell<TAB>text` for every record, in the order the file writes them.
fn read_records(path: &Path) -> Result<Vec<Record>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 3 {
            return Err(format!(
                "{}:{}: a record is kind, cell and text; this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        if !RECORD_KINDS.contains(&f[0]) {
            return Err(format!(
                "{}:{}: `{}` is not a record kind; the three are {}",
                path.display(),
                n + 1,
                f[0],
                RECORD_KINDS.join(", ")
            ));
        }
        if f[1].trim().is_empty() || f[2].trim().is_empty() {
            return Err(format!(
                "{}:{}: a record names a cell and says something about it",
                path.display(),
                n + 1
            ));
        }
        out.push(Record {
            kind: f[0].to_string(),
            cell: f[1].to_string(),
            text: f[2].trim().to_string(),
        });
    }
    Ok(out)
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
    // cell), the test names (they are what `unbound-tests.tsv` counts) and the
    // cells (they are the page). If a future reading is added, it goes in here, or
    // the stamp passes a change that matters - which is worse than re-measuring
    // too often.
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
        // The cells are the page now, so a cell that changes is a change of the
        // thing the stamp is about. The declaration's text and not its line: a
        // cell that moved is the same cell.
        for cell in cells_in_text(&name, &text).unwrap_or_default() {
            for b in cell.canonical().bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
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
///
/// It reads the declarations main carries, not a data file: `git ls-tree` names
/// the crate's files on main and `git show` gives each one's text. Until the
/// declarations landed on main this answers with no cells, which makes the rule
/// silent for exactly the patch that moves them; the floor and the grid check are
/// what hold that patch.
fn main_states(root: &Path) -> Option<BTreeMap<String, String>> {
    let listing = git(root, &["ls-tree", "-r", "--name-only", "origin/main", CELL_TREE])?;
    let mut out = BTreeMap::new();
    for path in listing.lines() {
        if !path.ends_with(".rs") {
            continue;
        }
        let text = git(root, &["show", &format!("origin/main:{path}")])?;
        for cell in cells_in_text(path, &text).ok()? {
            out.insert(cell.name(), cell.state);
        }
    }
    Some(out)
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

/// The text of `pub fn <name>` in `src`, from the signature to the closing brace
/// that ends its body, with comments dropped and every run of whitespace
/// collapsed to one space.
///
/// This is the thing a cell's fingerprint is taken of, so it is the definition of
/// "the proof changed": a comment does not change it, a line that was split does
/// not change it, and one token inside the body does.
///
/// The scan knows the places a brace is not a brace. `burhan` formats into `{..}`
/// inside string literals and carries raw strings, byte strings and character
/// literals, so a scan over raw bytes would end a function at the first `}` of a
/// message and call the rest of the file a body.
fn theorem_text(src: &str, name: &str) -> Option<String> {
    let b = src.as_bytes();
    let needle = format!("pub fn {name}");
    let mut at = 0;
    let start = loop {
        let p = src.get(at..)?.find(&needle)?;
        let s = at + p;
        let rest = &src[s + needle.len()..];
        let line_start = src[..s].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if (rest.starts_with('(') || rest.starts_with('<'))
            && src[line_start..s].trim().is_empty()
        {
            break s;
        }
        at = s + needle.len();
    };

    let mut out = String::new();
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut i = start;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                out.push(' ');
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                let mut nest = 1;
                while i < b.len() && nest > 0 {
                    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                        nest += 1;
                        i += 2;
                    } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                        nest -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                out.push(' ');
            }
            b'r' if is_raw_string_start(b, i) => {
                let mut hashes = 0;
                let mut j = i + 1;
                while b.get(j) == Some(&b'#') {
                    hashes += 1;
                    j += 1;
                }
                // `j` is the opening quote.
                j += 1;
                let mut closed = false;
                while j < b.len() {
                    if b[j] == b'"' {
                        let mut k = 0;
                        while k < hashes && b.get(j + 1 + k) == Some(&b'#') {
                            k += 1;
                        }
                        if k == hashes {
                            j += 1 + hashes;
                            closed = true;
                            break;
                        }
                    }
                    j += 1;
                }
                out.push_str(&src[i..j.min(b.len())]);
                if !closed {
                    return None;
                }
                i = j;
            }
            b'"' => {
                let mut j = i + 1;
                let mut closed = false;
                while j < b.len() {
                    match b[j] {
                        b'\\' => j += 2,
                        b'"' => {
                            j += 1;
                            closed = true;
                            break;
                        }
                        _ => j += 1,
                    }
                }
                out.push_str(&src[i..j.min(b.len())]);
                if !closed {
                    return None;
                }
                i = j;
            }
            b'\'' => {
                // A character literal is three bytes of payload at most; anything
                // else is a lifetime and the quote stands for itself.
                let escaped = b.get(i + 1) == Some(&b'\\');
                let close = if escaped {
                    let mut j = i + 2;
                    while j < b.len() && b[j] != b'\'' {
                        j += 1;
                    }
                    Some(j)
                } else if b.get(i + 2) == Some(&b'\'') {
                    Some(i + 2)
                } else {
                    None
                };
                match close {
                    Some(j) if j < b.len() => {
                        out.push_str(&src[i..=j]);
                        i = j + 1;
                    }
                    _ => {
                        out.push('\'');
                        i += 1;
                    }
                }
            }
            b'{' => {
                depth += 1;
                opened = true;
                out.push('{');
                i += 1;
            }
            b'}' => {
                depth -= 1;
                out.push('}');
                i += 1;
                if opened && depth == 0 {
                    break;
                }
            }
            c => {
                out.push(c as char);
                i += 1;
            }
        }
    }
    if !opened || depth != 0 {
        return None;
    }
    Some(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Whether `b[i]` opens a raw string: an `r`, not the tail of an identifier,
/// followed by any number of `#` and a `"`.
fn is_raw_string_start(b: &[u8], i: usize) -> bool {
    let before_is_ident = i > 0
        && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    if before_is_ident {
        return false;
    }
    let mut j = i + 1;
    while b.get(j) == Some(&b'#') {
        j += 1;
    }
    b.get(j) == Some(&b'"')
}

/// The fingerprint of a function's text: FNV-1a over its bytes, sixteen
/// lowercase hex digits.
///
/// One function computes every fingerprint in the tree, and the gate and the
/// command that prints them both call it. Two implementations of the same sum
/// would eventually disagree, and a gate that compares a value with a value
/// computed differently is a gate that says green about nothing.
fn digest_of(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Every theorem a cell names, with the fingerprint the tree has for it, one
/// `NAME<TAB>FILE<TAB>LINE<TAB>FINGERPRINT` line each.
fn print_digests(root: &Path, cells: &[Cell], all: bool) {
    let dir = root.join(SRC);
    let named: BTreeSet<String> = cells
        .iter()
        .flat_map(|c| evidence_theorems(&c.evidence))
        .collect();
    if all {
        // Every function a proof is built out of, including the ones no cell
        // names: a helper carries most of the edges a blast radius walks.
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        for path in &files {
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(path) else {
                continue;
            };
            let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            for name in pub_fns_in(&src) {
                if named.contains(&name) {
                    continue;
                }
                match theorem_text(&src, &name) {
                    Some(text) => println!("{name}\t{file}\t{}", digest_of(&text)),
                    None => println!("{name}\t{file}\t-"),
                }
            }
        }
        return;
    }
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for cell in cells {
        for piece in cell.evidence.split(';') {
            let piece = piece.trim();
            let Some(rest) = piece.strip_prefix("theorem ") else {
                continue;
            };
            let mut it = rest.split_whitespace();
            let (Some(tname), Some(where_)) = (it.next(), it.next()) else {
                continue;
            };
            let (file, line) = match where_.rsplit_once(':') {
                Some((f, l)) => (f, l),
                None => (where_, ""),
            };
            if !seen.insert((tname.to_string(), file.to_string())) {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(dir.join(file)) else {
                continue;
            };
            match theorem_text(&src, tname) {
                Some(text) => println!("{tname}\t{file}\t{line}\t{}", digest_of(&text)),
                None => println!("{tname}\t{file}\t{line}\t-"),
            }
        }
    }
}

/// Every `pub fn` in this file, by name, in the order they are written.
fn pub_fns_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("pub fn ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The helper fingerprints: one row per function no cell names.
fn read_helpers(path: &Path) -> Result<Vec<(String, String, String)>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 3 {
            return Err(format!(
                "{}:{}: a row is name, file, fingerprint; this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        out.push((f[0].to_string(), f[1].to_string(), f[2].to_string()));
    }
    Ok(out)
}

/// The cells that lean on a function, appended to `into`.
fn blast_radius(
    root: &Path,
    cells: &[Cell],
    callers: &mut Option<graph::Callers>,
    file: &str,
    name: &str,
    into: &mut Vec<String>,
) {
    if callers.is_none() {
        *callers = graph::Callers::of_tree(root);
    }
    let Some(index) = callers.as_ref() else {
        return;
    };
    for (qualified, hops) in index.callers_of(Path::new(file), name) {
        let leaning = qualified.rsplit("::").next().unwrap_or("");
        for other in cells {
            if evidence_theorems(&other.evidence).iter().any(|n| n == leaning) {
                into.push(format!(
                    "{} leans on `{leaning}`, which is {hops} call(s) from `{name}`",
                    other.name()
                ));
            }
        }
    }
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
fn counts(
    root: &Path,
    cells: &[Cell],
    records: &[Record],
) -> (String, usize, usize, Vec<String>, Vec<String>, Vec<String>) {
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
    let of_kind = |kind: &str| -> Vec<String> {
        records
            .iter()
            .filter(|r| r.kind == kind)
            .map(|r| r.line())
            .collect()
    };
    (
        tree,
        not_called,
        not_reported,
        of_kind("wrong-estimate"),
        of_kind("wrong-statement"),
        of_kind("wording-review"),
    )
}

pub fn run(args: &[String]) -> i32 {
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut write = false;
    let mut print_digests_wanted = false;
    let mut all = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--write" => write = true,
            "--print-digests" => print_digests_wanted = true,
            "--all" => all = true,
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
                eprintln!(
                    "usage: cargo xtask matrix [--check | --write | --print-digests [--all]] [--root DIR]"
                );
                return 2;
            }
        }
        i += 1;
    }

    let cells = match scan_cells(&root) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };
    if print_digests_wanted {
        print_digests(&root, &cells, all);
        return 0;
    }
    // The rules that need the whole set, before either mode does anything with
    // it: a cell declared twice, and a place in the grid nobody declared. A page
    // written from a broken grid is a page that says `undefined` where nobody
    // decided anything.
    let grid = grid_failures(&cells);
    if !grid.is_empty() {
        for g in &grid {
            eprintln!("matrix: {g}");
        }
        return 1;
    }
    let records = match read_records(&root.join(RECORDS)) {
        Ok(r) => r,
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
        let (tree, not_called, not_reported, wrong, wrong_statements, wording) =
        counts(&root, &cells, &records);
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
    // The cells that lean on a theorem whose fingerprint moved, and the index
    // that answers it. Built on the first mismatch and not before: it costs a
    // second of scan and a tree with nothing to report has nothing to ask.
    let mut suspects: Vec<String> = Vec::new();
    let mut callers: Option<graph::Callers> = None;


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
                let (tname, where_, digest) = match (it.next(), it.next()) {
                    (Some(a), Some(b)) => (a, b, it.next().unwrap_or("-")),
                    _ => {
                        failures.push(format!(
                            "{name}: `{piece}` is not `theorem NAME file.rs:LINE FINGERPRINT`"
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
                        // The name says a function is there; the fingerprint says
                        // it is still the function the cell was written about. A
                        // proof edited into proving something else kept its cell
                        // `proved` until this check existed.
                        if digest == "-" {
                            failures.push(format!(
                                "{name}: `{tname}` carries no fingerprint; a theorem's evidence is `theorem NAME file.rs:LINE FINGERPRINT`, and `cargo xtask matrix --print-digests` prints the one the tree has"
                            ));
                        } else {
                            match theorem_text(&src, tname) {
                                None => failures.push(format!(
                                    "{name}: `{tname}` is at {file}:{found}, and its body cannot be read from there"
                                )),
                                Some(text) => {
                                    let now = digest_of(&text);
                                    if now != digest {
                                        failures.push(format!(
                                            "{name}: `{tname}` changed since the cell was written: the declaration carries `{digest}` and {file} hashes to `{now}`. If the cell is still true of the new proof, write `{now}`; if it is not, the cell's state is what has to change"
                                        ));
                                        blast_radius(
                                            &root,
                                            &cells,
                                            &mut callers,
                                            file,
                                            tname,
                                            &mut suspects,
                                        );
                                    }
                                }
                            }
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

    // Rule one and a half: every function a proof is built out of carries a
    // fingerprint, and the tree still hashes to it. The cells' theorems carry
    // theirs in the declaration; the helpers carry theirs here, because a helper
    // is where most of the edges in a proof actually are.
    let named_by_cell: BTreeSet<String> = cells
        .iter()
        .flat_map(|c| evidence_theorems(&c.evidence))
        .collect();
    let helper_rows = match read_helpers(&root.join(HELPERS)) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("matrix: {e}");
            return 2;
        }
    };
    let mut recorded: BTreeSet<(String, String)> = BTreeSet::new();
    for (hname, hfile, hdigest) in &helper_rows {
        recorded.insert((hname.clone(), hfile.clone()));
        let path = dir.join(hfile);
        let src = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => {
                failures.push(format!(
                    "helper `{hname}`: {hfile} is not in {SRC}, so its fingerprint is a row about nothing"
                ));
                continue;
            }
        };
        match theorem_text(&src, hname) {
            None => failures.push(format!(
                "helper `{hname}`: {hfile} has no `pub fn {hname}`, so its fingerprint is a row about nothing"
            )),
            Some(text) => {
                let now = digest_of(&text);
                if now != *hdigest {
                    failures.push(format!(
                        "helper `{hname}` in {hfile} changed since its fingerprint was written: the file carries `{hdigest}` and the tree hashes to `{now}`. If nothing that proves anything through it moved, write `{now}`"
                    ));
                    blast_radius(&root, &cells, &mut callers, hfile, hname, &mut suspects);
                }
            }
        }
    }
    // A function nobody fingerprinted is a hole in the same wall: it can change
    // and nothing is asked about it.
    for path in &files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        for name in pub_fns_in(&src) {
            if named_by_cell.contains(&name) || recorded.contains(&(name.clone(), file.to_string())) {
                continue;
            }
            failures.push(format!(
                "`{name}` in {file} has no fingerprint; `cargo xtask matrix --print-digests --all` prints the rows {HELPERS} is missing"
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

    let (tree, not_called, not_reported, wrong, wrong_statements, wording) =
        counts(&root, &cells, &records);

    // A record belongs to a cell, so a record about a cell that is not declared is
    // a line under a heading that has lost its subject.
    for r in &records {
        if !cells.iter().any(|c| c.name() == r.cell) {
            failures.push(format!(
                "{RECORDS}: a `{}` record names `{}`, and no cell has that name",
                r.kind, r.cell
            ));
        }
    }

    // A proved cell's statement is the theorem's, read from the crate. A record
    // that still calls the wording wrong is a record about a statement the cell no
    // longer holds, and it hides the cells that do still need one.
    for r in records.iter().filter(|r| r.kind == "wording-review") {
        if let Some(c) = cells.iter().find(|c| c.name() == r.cell)
            && c.state == "proved"
        {
            failures.push(format!(
                "{}: proved, so its statement is the theorem's; the `wording-review` record in {RECORDS} is stale",
                r.cell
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
    if let Some(index) = &callers {
        // A theorem two cells name is one function: its mismatch is reported for
        // each cell that wrote it down, and the blast radius is the same list
        // both times.
        suspects.sort();
        suspects.dedup();
        for s in &suspects {
            // A suspect, not an invalid cell: a body that changed under the same
            // statement leaves its callers alone, and the fingerprint cannot tell
            // the two apart. The list says who leans on what, and the hop count
            // says whether it is the cell next door or six calls away.
            println!("matrix: suspect {s}");
        }
        // Always, with the list and without it: three names from a scan that
        // could not see read as three names and complete coverage.
        println!(
            "matrix: suspects: scan limits: {} reference(s) inside crates/burhan named more than one definition and were not followed; calls a macro expands to, calls through a generic parameter or a trait object, and anything outside a function or item body are not followed",
            index.burhan_ambiguous()
        );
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

/// Every declaration the page carries, where the page puts it: one line per row of
/// the grid, one place per column, and each place the mark the declaration's state
/// gives it.
///
/// Both directions, because each one is invisible from the other side. A page that
/// lost a row, a column or a mark says something the data does not; a place the
/// page marks and no declaration fills is a claim that reaches nobody, and that is
/// the direction a scan loses without saying so - the page would print `undefined`
/// where nobody decided anything.
///
/// It is a function so a test can hand it a page that lost a cell: a check nobody
/// has seen refuse is a check nobody knows works.
fn page_is_complete(page: &str, cells: &[Cell]) -> Result<usize, String> {
    let mut checked = 0usize;
    for row in ROWS {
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
            let cell = cells.iter().find(|c| c.row == row && c.column == *column);
            let cell = match cell {
                Some(c) => c,
                None => {
                    return Err(format!(
                        "the page marks `{row}/{column}` and no declaration fills it: the grid is {} rows by {} columns and every place in it is a claim",
                        ROWS.len(),
                        COLUMNS.len()
                    ));
                }
            };
            let want = mark(&cell.state);
            if marks[i + 1] != want {
                return Err(format!(
                    "the page says `{}` for `{row}/{column}` and the declaration says `{want}`",
                    marks[i + 1]
                ));
            }
            checked += 1;
        }
    }
    if checked != cells.len() {
        return Err(format!(
            "{} declarations and {checked} places in the grid: a cell is declared outside it",
            cells.len()
        ));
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
    // The rows come from `ROWS`, not from the declarations, so a row the data
    // forgot is a page that prints the place and the check that refuses it, rather
    // than a row that quietly leaves the page.
    let rows: Vec<&str> = ROWS.to_vec();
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
    out.push("Generated from the `cell!` declarations in `crates/burhan/src` by `cargo xtask".into());
    out.push("matrix --write`; edit a declaration, not this page. The rows are the operations the".into());
    out.push("crate proves things about, the columns are the properties, and one cell is one claim.".into());
    out.push(format!(
        "The tree the declarations were measured on is `{tree}`: the fingerprint of the crate's"
    ));
    out.push("theorem names, test names and cells.".into());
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
        "The tests are the other list. {} tests are in `crates/burhan/tests`, {} of them are not",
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
    out.push("`cargo xtask matrix --write` writes this page from the `cell!` declarations in the".into());
    out.push("crate and the two lists beside them, and `cargo xtask matrix --check` refuses a".into());
    out.push("declaration it cannot read, a cell declared twice, a place in the grid nobody".into());
    out.push("declared, a page that does not carry a declaration, a cell whose theorem or test is".into());
    out.push("gone, a theorem that is neither a cell nor a reason, a reason whose theorem is now a".into());
    out.push("cell, and a count below the floor. A theorem that moved to another line is printed as".into());
    out.push("a rebound and does not fail.".into());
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

    fn cell(row: &str, column: &str, state: &str, at: &str) -> Cell {
        Cell {
            row: row.to_string(),
            column: column.to_string(),
            state: state.to_string(),
            evidence: "-".to_string(),
            risk: if state == "unwritten" { "3" } else { "-" }.to_string(),
            note: "-".to_string(),
            shape: "-".to_string(),
            at: at.to_string(),
        }
    }

    /// The whole grid, so a test can remove one place from it and see what the
    /// check does with the hole.
    fn grid(state: &str) -> Vec<Cell> {
        let mut out = Vec::new();
        for row in ROWS {
            for column in COLUMNS {
                out.push(cell(row, column, state, "test:1"));
            }
        }
        out
    }

    /// The matrix table of a page, built the way `render` builds it, from whatever
    /// cells it is handed: a cell that is not in the list prints the mark of
    /// `undefined`, which is what the renderer does with a place nobody declared.
    fn page_of(cells: &[Cell]) -> String {
        let mut out = String::new();
        for row in ROWS {
            let mut line = format!("| **{row}** |");
            for column in COLUMNS {
                let state = cells
                    .iter()
                    .find(|c| c.row == row && c.column == *column)
                    .map(|c| c.state.as_str())
                    .unwrap_or("undefined");
                line.push_str(&format!(" {} |", mark(state)));
            }
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// A page that lost a cell is a page that lost a claim, a page that moved a mark
    /// is a page that says something the data does not, and a place the page marks
    /// and no declaration fills is a claim that reaches nobody. All of them, because
    /// a check that says "complete" to everything passes the first half of this
    /// test and fails the rest.
    #[test]
    fn a_page_that_lost_a_cell_is_refused_and_a_whole_one_is_not() {
        let cells = grid("unwritten");
        let good = page_of(&cells);
        assert_eq!(
            page_is_complete(&good, &cells),
            Ok(ROWS.len() * COLUMNS.len()),
            "the page the declarations produce is refused"
        );
        assert!(
            page_is_complete("", &cells).is_err(),
            "a page with no rows was accepted"
        );
        let moved = good.replacen(mark("unwritten"), mark("proved"), 1);
        assert!(
            page_is_complete(&moved, &cells).is_err(),
            "a page whose mark disagrees with the declaration was accepted"
        );
        let short = good.replacen(&format!(" {} |", mark("unwritten")), "", 1);
        assert!(
            page_is_complete(&short, &cells).is_err(),
            "a row with a column missing was accepted"
        );
        let lost_row = good.lines().skip(1).collect::<Vec<_>>().join("\n");
        assert!(
            page_is_complete(&lost_row, &cells).is_err(),
            "a page that lost a row was accepted"
        );
        let mut hole = grid("unwritten");
        hole.retain(|c| !(c.row == "z" && c.column == "transport"));
        assert!(
            page_is_complete(&page_of(&hole), &hole).is_err(),
            "a page that marks a place no declaration fills was accepted"
        );
    }

    /// A declaration is read as written, and the defects the scan exists for are
    /// each refused: a field that is missing, a field written twice, a word outside
    /// the vocabulary, and a `cell!` that is never closed. The last one is the
    /// reader's honesty: a scan that skipped what it could not read would report a
    /// table it did not see.
    #[test]
    fn a_declaration_is_read_and_a_broken_one_is_refused() {
        let good = concat!(
            "// a comment before the declaration\n",
            "cell! {\n",
            "    row: \"add\",\n",
            "    column: \"commutative\",\n",
            "    state: \"proved\",\n",
            "    evidence: [theorem(\"add_comm\", \"peano.rs\", 251), test(\"crates/burhan/tests/implication.rs::x\")],\n",
            "    risk: \"-\",\n",
            "    shape: \"-\",\n",
            "    note: \"-\",\n",
            "}\n"
        );
        let cells = cells_in_text("crates/burhan/src/peano.rs", good).expect("a well formed cell");
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].name(), "add/commutative");
        assert_eq!(cells[0].state, "proved");
        assert_eq!(
            cells[0].evidence,
            "theorem add_comm peano.rs:251; test crates/burhan/tests/implication.rs::x"
        );
        assert_eq!(cells[0].at, "crates/burhan/src/peano.rs:2");

        let no_state = good.replace("    state: \"proved\",\n", "");
        let err = cells_in_text("f.rs", &no_state).expect_err("a declaration with no state");
        assert!(err.contains("has no state"), "{err}");

        let twice = good.replace("    note: \"-\",", "    note: \"-\",\n    note: \"-\",");
        let err = cells_in_text("f.rs", &twice).expect_err("a field written twice");
        assert!(err.contains("written twice"), "{err}");

        let bad_column = good.replace("\"commutative\"", "\"commutativ\"");
        let err = cells_in_text("f.rs", &bad_column).expect_err("a column outside the vocabulary");
        assert!(err.contains("is not a column"), "{err}");

        let risk_on_a_proved_cell = good.replace("risk: \"-\"", "risk: \"2\"");
        assert!(
            cells_in_text("f.rs", &risk_on_a_proved_cell).is_err(),
            "a risk on a cell that is not unwritten was accepted"
        );

        let unclosed = &good[..good.len() - 2];
        assert!(
            cells_in_text("f.rs", unclosed).is_err(),
            "a cell! that is never closed was accepted"
        );
    }

    /// The same cell twice, and a place in the grid nobody declared: the two ways a
    /// scan loses a cell or counts one twice. Both name the cell, because a line
    /// moves and a cell does not.
    #[test]
    fn a_cell_declared_twice_or_not_at_all_is_refused() {
        let cells = grid("unwritten");
        assert!(grid_failures(&cells).is_empty(), "a whole grid was refused");

        let mut hole = grid("unwritten");
        hole.retain(|c| !(c.row == "z" && c.column == "transport"));
        let failures = grid_failures(&hole);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].starts_with("z/transport:"), "{failures:?}");
        assert!(failures[0].contains("not declared"), "{failures:?}");

        let mut doubled = grid("unwritten");
        doubled.push(cell("add", "commutative", "unwritten", "crates/burhan/src/peano.rs:9"));
        let failures = grid_failures(&doubled);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].starts_with("add/commutative:"), "{failures:?}");
        assert!(failures[0].contains("declared 2 times"), "{failures:?}");
        assert!(failures[0].contains("peano.rs:9"), "{failures:?}");
    }
}

#[cfg(test)]
mod fingerprint_tests {
    use super::*;

    /// The defect this pins: a cell's evidence named a theorem by file and line,
    /// and nothing read the function. A proof edited into proving something else
    /// kept its cell `proved`, which is the same shape as a gate that runs a
    /// binary an older commit built.
    #[test]
    fn a_comment_does_not_move_the_fingerprint_and_a_token_does() {
        let plain = "pub fn add_comm() -> Result<Thm, Error> {\n    let a = 1;\n    Ok(a)\n}\n";
        let commented = "pub fn add_comm() -> Result<Thm, Error> {\n    // why\n    let a = 1;\n\n    Ok(a)\n}\n";
        let changed = "pub fn add_comm() -> Result<Thm, Error> {\n    let a = 2;\n    Ok(a)\n}\n";
        let d = |s: &str| digest_of(&theorem_text(s, "add_comm").expect("reads"));
        assert_eq!(d(plain), d(commented), "a comment or a blank line moved it");
        assert_ne!(d(plain), d(changed), "a token in the body did not move it");
    }

    /// A brace inside a string literal is not the end of a function. `burhan`
    /// formats into `{..}` inside messages, so a scan over raw bytes ends the
    /// body at the first `}` of a message and hashes the rest of the file.
    #[test]
    fn a_brace_in_a_message_is_not_the_end_of_the_body() {
        let src = "pub fn le_total(t: &Thm) -> Result<Thm, Error> {\n    \
                   let said = format!(\"not a numeral: {t:?}\");\n    \
                   let _ = said;\n    Ok(t.clone())\n}\n\n\
                   pub fn after() -> Result<Thm, Error> { Ok(()) }\n";
        let text = theorem_text(src, "le_total").expect("reads");
        assert!(text.ends_with("Ok(t.clone()) }"), "read past the body: {text}");
        assert!(!text.contains("after"), "read into the next function: {text}");
    }

    /// A raw string and a byte string are one token each, and neither ends the
    /// body at a brace inside it.
    #[test]
    fn raw_and_byte_strings_are_read_whole() {
        let src = "pub fn x() -> Result<Thm, Error> {\n    \
                   let r = r#\"a } b\"#;\n    let b = b\"c } d\";\n    \
                   let _ = (r, b);\n    Ok(())\n}\n";
        let text = theorem_text(src, "x").expect("reads");
        assert!(text.contains("r#\"a } b\"#"), "the raw string was cut: {text}");
        assert!(text.contains("b\"c } d\""), "the byte string was cut: {text}");
        assert!(text.ends_with("Ok(()) }"), "read past the body: {text}");
    }

    /// The one place the sum is written: two runs over the same text agree, and
    /// the value is sixteen hex digits.
    #[test]
    fn the_fingerprint_is_stable_and_hex() {
        let a = digest_of("pub fn x() { 1 }");
        assert_eq!(a, digest_of("pub fn x() { 1 }"));
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, digest_of("pub fn x() { 2 }"));
    }
}
