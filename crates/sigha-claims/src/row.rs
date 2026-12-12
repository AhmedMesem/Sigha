//! A row: what a measurement says when it does not match.
//!
//! A count is not a row. `900 cases, 3 differed` says a measurement happened and
//! something is wrong with it. It does not say which picture was measured, what
//! the writer was supposed to do with it, what it did instead, or where. Without
//! those four a person cannot regenerate the case, so the count is a note that a
//! measurement ran and not a record of anything.
//!
//! A row carries exactly those four, and the last one is a fact rather than a
//! sentence: the command, the commit, and whether the tree the command ran on was
//! clean. A row measured on a tree with uncommitted changes cannot be
//! regenerated from its own text, because the changes are not in the commit it
//! names. That row is not worthless - it is what a deliberate break looks like -
//! but it has to say so, or the next person reads a sha that never had the bug.
//!
//! ```text
//! row: grid:Rgb8 17x1 (one row)
//!   input:    Rgb8 17x1 built by rgb8; samples from sample8(x,y,w,h,c)
//!   expected: the same picture, sample for sample
//!   actual:   3 of 51 samples differ, first at (2,0) channel 0, wrote 74, read 73, off by 1; worst gap 1
//!   measured: cargo test --test tiff_writer_roundtrip, tree 4eeb36a dirty (1 file: src/tiff_write.rs)
//! ```
//!
//! Every row is then filed, and the filing is what the system is for. A row that
//! names a claim is that claim's counterexample: the arithmetic was written down,
//! the world disagreed, and the claim is false until somebody changes one of
//! them. A row that names a bug is a defect nobody has a theory about yet. A row
//! that names neither is a hole: something was measured, the measurement said the
//! tree is wrong, and no claim and no bug accounts for it. The count of those is
//! printed on every run, including the zero.

use std::fmt::Write as _;
use std::sync::OnceLock;

/// What accounts for a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filing {
    /// A claim in the registry, which this row refutes.
    Claim(&'static str),
    /// A defect written down, by id. Whether it is still open is the registry's
    /// answer, not the row's: two copies of one fact drift, and the copy nobody
    /// reads is the one that goes stale.
    Bug { id: &'static str },
    /// Nothing yet: the hole the count is about.
    Unfiled,
}

impl Filing {
    /// The word the report counts this row under.
    pub const fn word(self) -> &'static str {
        match self {
            Filing::Claim(_) => "claim",
            Filing::Bug { .. } => "bug",
            Filing::Unfiled => "neither",
        }
    }

    /// The id the row is filed under, or `-` for a row nothing accounts for.
    pub const fn id(self) -> &'static str {
        match self {
            Filing::Claim(id) => id,
            Filing::Bug { id, .. } => id,
            Filing::Unfiled => "-",
        }
    }
}

/// The tree a measurement ran on.
///
/// `clean` is not decoration. A row from a dirty tree names a commit that does
/// not contain the code that produced it, so the row cannot be regenerated from
/// its own text; `dirty` is what was uncommitted, which is the only thing that
/// makes such a row usable at all.
#[derive(Clone, Debug)]
pub struct Tree {
    /// The commit the tree was at.
    pub sha: String,
    /// Whether the working tree matched the commit. `None` when git could not be
    /// asked, which is not the same answer as clean.
    pub clean: Option<bool>,
    /// Paths that differ from the commit. The row carries all of them; the one
    /// line the report prints carries the first few.
    pub dirty: Vec<String>,
    /// How many paths differ in total, which `dirty` may be shorter than.
    pub dirty_count: usize,
}

impl Tree {
    /// The tree this process is running in.
    pub fn now() -> &'static Tree {
        tree()
    }

    /// The tree in the words a row uses.
    pub fn words(&self) -> String {
        let short: String = self.sha.chars().take(7).collect();
        match (self.clean, self.dirty_count) {
            (Some(true), _) => format!("tree {short} clean"),
            (Some(false), 0) => format!("tree {short} dirty"),
            (Some(false), n) => {
                let mut out = format!("tree {short} dirty ({n} file");
                if n != 1 {
                    out.push('s');
                }
                out.push_str(": ");
                out.push_str(&self.dirty.iter().take(6).cloned().collect::<Vec<String>>().join(", "));
                if n > 6 {
                    let _ = write!(out, " and {} more", n - 6);
                }
                out.push(')');
                out
            }
            (None, _) => format!("tree {short} unknown"),
        }
    }
}

/// Record the tree this process is running in.
///
/// The crate does not go and look. Asking git means starting a program, and this
/// tree's rule is that the code it ships starts none: `tests/no_third_party_code.rs`
/// walks every `src` in the workspace and fails on a `Command::new` it was not
/// given. A dev-only crate is still a `src` to that walk, and a carve-out for it
/// would be a looser rule for everybody. So the measurement's own file asks git -
/// it is a test, it starts what it likes - and hands the answer here.
pub fn set_tree(tree: Tree) {
    let _ = TREE.set(tree);
}

/// The tree this process is running in, as recorded by the measurement, or an
/// honest `unknown` when nothing recorded it.
pub fn tree() -> &'static Tree {
    TREE.get_or_init(|| Tree { sha: "unknown".into(), clean: None, dirty: Vec::new(), dirty_count: 0 })
}

/// The one tree this process recorded, if a measurement recorded one.
static TREE: OnceLock<Tree> = OnceLock::new();

/// One measurement that did not match: the input, what was expected, what
/// happened, and where.
#[derive(Clone, Debug)]
pub struct Row {
    /// The case, tagged with the family it belongs to: `grid:Rgb8 17x1`.
    pub case: String,
    /// The input, as the recipe that regenerates it.
    pub input: String,
    /// What the tree was supposed to do with that input.
    pub expected: String,
    /// What it did.
    pub actual: String,
    /// What accounts for it.
    pub filed: Filing,
}

impl Row {
    /// A row nothing accounts for yet. Filing it is a separate step on purpose:
    /// a row that files itself has not been looked at.
    pub fn new(case: String, input: String, expected: String, actual: String) -> Row {
        Row { case, input, expected, actual, filed: Filing::Unfiled }
    }

    /// File this row as the counterexample to a claim.
    pub fn claim(mut self, id: &'static str) -> Row {
        self.filed = Filing::Claim(id);
        self
    }

    /// File this row as a defect. The id has to be one the bug registry holds,
    /// and `judge` refuses a row that names one it does not.
    pub fn bug(mut self, id: &'static str) -> Row {
        self.filed = Filing::Bug { id };
        self
    }

    /// The row as one line of the report: what was measured, what it was filed
    /// under, and what came out different.
    pub fn line(&self) -> String {
        format!("{} | {} | {} | {}", self.case, self.filed.word(), self.filed.id(), self.actual)
    }

    /// The row as a JSON object, one per line, so a run can be read by something
    /// other than an eye. `file` is the test file the row came from, which is
    /// what turns the binary path in `command` into a command a person can run.
    pub fn json(&self, file: &str) -> String {
        let (kind, id) = match self.filed {
            Filing::Claim(id) => ("claim", id),
            Filing::Bug { id } => {
                return format!(
                    "{{\"case\":{},\"input\":{},\"expected\":{},\"actual\":{},\"filed\":{{\"kind\":\"bug\",\"id\":{}}},\"measured\":{}}}",
                    quote(&self.case),
                    quote(&self.input),
                    quote(&self.expected),
                    quote(&self.actual),
                    quote(id),
                    measured_json(file)
                );
            }
            Filing::Unfiled => ("neither", ""),
        };
        format!(
            "{{\"case\":{},\"input\":{},\"expected\":{},\"actual\":{},\"filed\":{{\"kind\":{},\"id\":{}}},\"measured\":{}}}",
            quote(&self.case),
            quote(&self.input),
            quote(&self.expected),
            quote(&self.actual),
            quote(kind),
            quote(id),
            measured_json(file)
        )
    }
}

/// Where the process that wrote a row was: the command, the file it came from,
/// the tree, the test.
fn measured_json(file: &str) -> String {
    let command = std::env::args().collect::<Vec<String>>().join(" ");
    let tree = Tree::now();
    let dirty: Vec<String> = tree.dirty.iter().map(|p| quote(p)).collect();
    format!(
        "{{\"command\":{},\"file\":{},\"tree_sha\":{},\"tree_clean\":{},\"dirty\":[{}],\"dirty_count\":{},\"nproc\":{}}}",
        quote(&command),
        quote(file),
        quote(&tree.sha),
        match tree.clean {
            Some(c) => c.to_string(),
            None => "null".into(),
        },
        dirty.join(","),
        tree.dirty_count,
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    )
}

/// A JSON string. Nothing here is a document: it is one line per row, and the
/// escaping only has to survive a newline inside a failure message.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What one run of a measurement produced.
#[derive(Debug, Default)]
pub struct Measure {
    /// Cases measured, matched or not.
    pub cases: usize,
    /// Cases that did not match, one row each.
    pub rows: Vec<Row>,
}

impl Measure {
    /// Count a case.
    pub fn case(&mut self) {
        self.cases += 1;
    }

    /// Record a case that did not match.
    pub fn push(&mut self, row: Row) {
        self.rows.push(row);
    }
}

/// What a run amounted to, after filing.
#[derive(Debug)]
pub struct Outcome {
    /// Rows whose case named a claim.
    pub claims: usize,
    /// Rows filed as a defect, open or not.
    pub bugs: usize,
    /// Rows nothing accounts for: the hole count.
    pub neither: usize,
    /// Rows filed as a defect that is marked fixed: these are regressions.
    pub regressions: usize,
    /// Rows filed against a bug id no registry holds: the other half of "a claim
    /// or a bug", and the half a string could satisfy without anything behind it.
    pub unknown_bugs: usize,
    /// Where the rows were written.
    pub path: String,
}

impl Outcome {
    /// Whether every row is accounted for and no claim was refuted.
    pub fn clean(&self) -> bool {
        self.claims == 0 && self.neither == 0 && self.regressions == 0 && self.unknown_bugs == 0
    }
}

/// The rows of one test, and the count at the end.
pub struct Report {
    test: &'static str,
    file: &'static str,
    measure: Measure,
}

impl Report {
    /// A report for one test, in the file it lives in.
    pub fn new(test: &'static str, file: &'static str) -> Report {
        Report { test, file, measure: Measure::default() }
    }

    /// Take the measurement this report is about.
    pub fn of(mut self, measure: Measure) -> Report {
        self.measure = measure;
        self
    }

    /// Print the rows, write them, and say what they added up to. `bugs` is the
    /// registry a row's bug id is held against, and the only place that says
    /// whether a defect is still open.
    pub fn finish(self, bugs: &[crate::Bug]) -> Outcome {
        let dir = std::env::var("SIGHA_ROWS_DIR").unwrap_or_else(|_| "target/rows".to_string());
        let path = format!("{dir}/{}.jsonl", self.test);
        let mut text = String::new();
        let (mut claims, mut bug_rows, mut neither, mut regressions, mut unknown) =
            (0usize, 0usize, 0usize, 0usize, 0usize);
        for row in &self.measure.rows {
            match row.filed {
                Filing::Claim(_) => claims += 1,
                Filing::Bug { id } => {
                    bug_rows += 1;
                    match bugs.iter().find(|b| b.id == id) {
                        Some(b) if !b.open => regressions += 1,
                        Some(_) => {}
                        None => unknown += 1,
                    }
                }
                Filing::Unfiled => neither += 1,
            }
            let _ = writeln!(text, "{}", row.json(self.file));
        }
        // A run that measured nothing and a run that measured a thousand cases
        // both have to write a file: "no rows" is a result, and a missing file is
        // not the same result as an empty one.
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = std::fs::write(&path, &text);
        }
        let cases = self.measure.cases;
        let rows = self.measure.rows.len();
        // The command in every row is the test binary cargo ran; this is the
        // command that runs it again, named once here rather than repeated in
        // every row.
        let stem = self.file.rsplit('/').next().unwrap_or(self.file).trim_end_matches(".rs");
        println!(
            "{}: {} cases measured, {rows} rows (claim: {claims}, bug: {bug_rows}, neither: {neither}) -> {path}",
            self.test, cases
        );
        println!("  reproduce: cargo test --test {stem} -- --nocapture");
        for row in &self.measure.rows {
            println!("  {}", row.line());
        }
        Outcome { claims, bugs: bug_rows, neither, regressions, unknown_bugs: unknown, path }
    }
}
