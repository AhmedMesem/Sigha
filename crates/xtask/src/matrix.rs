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

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const CELLS: &str = "gates/matrix/burhan.tsv";
const UNCLAIMED: &str = "gates/matrix/unclaimed.tsv";
const SRC: &str = "crates/burhan/src";

/// A matrix that loses cells stopped measuring. The floor is a minimum, not a
/// pin: cells may be added, and a cell may change state, but the two counts
/// below cannot go down without someone changing this line on purpose.
const FLOOR_CELLS: usize = 66;
const FLOOR_PROVED: usize = 22;

/// The reasons a theorem is not a cell. A reason outside this list is a word
/// nobody defined, and the row is refused rather than counted.
const REASONS: [&str; 5] = ["rule", "structural", "instance", "applied", "pending"];

const STATES: [&str; 4] = ["proved", "refuted", "unwritten", "undefined"];

struct Cell {
    row: String,
    column: String,
    state: String,
    evidence: String,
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
        if f.len() != 6 {
            return Err(format!(
                "{}:{}: a cell has six columns (row, column, state, evidence, risk, note); this line has {}",
                path.display(),
                n + 1,
                f.len()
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

/// The line `pub fn NAME` starts on, if the file has that function.
fn theorem_line(src: &str, name: &str) -> Option<usize> {
    let needle = format!("pub fn {name}");
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(&needle) {
            if rest.starts_with('(') || rest.starts_with('<') {
                return Some(i + 1);
            }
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
        if let Some(rest) = piece.strip_prefix("theorem ") {
            if let Some(name) = rest.split_whitespace().next() {
                out.push(name.to_string());
            }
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

pub fn run(args: &[String]) -> i32 {
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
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
                eprintln!("usage: cargo xtask matrix [--check] [--root DIR]");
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
                        if let Some(said) = line {
                            if said != found {
                                rebounds.push(format!(
                                    "{name}: `{tname}` is at {file}:{found}, the data says {file}:{said}"
                                ));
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

    // Rule three: the count cannot shrink.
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

    let mut by_state: Vec<(String, usize)> = STATES
        .iter()
        .map(|s| (s.to_string(), cells.iter().filter(|c| c.state == *s).count()))
        .collect();
    by_state.retain(|(_, n)| *n > 0);
    let states: Vec<String> = by_state
        .iter()
        .map(|(s, n)| format!("{n} {s}"))
        .collect();
    println!(
        "matrix: {} cells ({}), {} theorems in {SRC}, {} of them unclaimed",
        cells.len(),
        states.join(", "),
        theorems.len(),
        unclaimed.len()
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

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "\
pub fn add_comm() -> Result<Thm, Error> { todo!() }
pub fn add_comm_at(a: &Expr) -> Result<Thm, Error> { todo!() }
pub fn mentions(p: &Prop, e: &Expr) -> bool { todo!() }
pub fn subst(t: &Thm) -> Result<Thm, Error> { todo!() }
";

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
}
