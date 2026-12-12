//! `contracts`: the guards the readers rest on, held to the arithmetic behind
//! them.
//!
//! Two halves, and neither is evidence for the other. `gates/contracts.tsv` names
//! a guard, the function it is in, and the two numbers it carries: the bound it
//! admits and the width of the field a value under that bound fits.
//! `crates/burhan/src/contracts.rs` proves that the bound implies the fit, and
//! `burhan-contracts` prints what it proved.
//!
//! This reads the source text of the guard, the table, and that output, and fails
//! when they disagree in either direction:
//!
//! - a row whose guard no longer says the number the row claims;
//! - a guard with a number in one of these functions and no row and no exception;
//! - an exception that names a guard which is not there, or one that has a row;
//! - a contract burhan proves and no row names;
//! - a row with no contract behind it.
//!
//! **What the text scan cannot see, and what it does about it.** `syn` is not a
//! dependency of this workspace, so this reads text and not a parse tree. It
//! counts braces to find a function's end, with string literals, character
//! literals and line comments skipped, which is what makes it survive a `"{"`
//! inside a message.
//!
//! A block comment or a raw string is a different matter: a brace inside one is
//! a brace this cannot count, and a function it stops reading in the wrong place
//! hides every guard after it without a word. So it does not skip them. A
//! function whose body carries a `/*`, a `*/` or a raw string fails the gate with
//! "this scan cannot read", and the person either takes the construct out of that
//! function or moves the guard's row to a scan that can read it. Silence is the
//! one answer this gate does not give.
//!
//! A guard is matched as the exact line the table carries, so a guard rewritten
//! across two lines stops being seen and fails loudly instead of matching
//! something else.

use std::collections::BTreeSet;
use std::path::Path;

const TABLE: &str = "gates/contracts.tsv";
const BIN: &str = "burhan-contracts";

/// One row of `gates/contracts.tsv`.
struct Row {
    file: String,
    function: String,
    guard: String,
    bits: u32,
    bound: u128,
}

/// A guard with a number that is not a bound on a value from the stream, named
/// one by one: file, function, the guard's line, and why it is not a contract.
///
/// A regex would cover the next guard nobody looked at, which is the failure this
/// gate exists to catch, so there is no regex here.
struct Exception {
    file: &'static str,
    function: &'static str,
    guard: &'static str,
    reason: &'static str,
}

const EXCEPTIONS: &[Exception] = &[
    Exception {
        file: "crates/sigha-codecs/src/media/video/h264/cavlc.rs",
        function: "level",
        guard: "if level_prefix >= 15 && *suffix_length == 0 {",
        reason: "level_prefix is stopped at 32 by the first guard in this function; this line picks whether the escape adjustment is added",
    },
    Exception {
        file: "crates/sigha-codecs/src/media/video/h264/cavlc.rs",
        function: "level",
        guard: "if level_prefix >= 16 {",
        reason: "the same bounded value; this line picks whether the 4096 the spec subtracts applies, and the shift it guards is checked by `span < 4096` inside the branch",
    },
    Exception {
        file: "crates/sigha-codecs/src/media/video/h264/cavlc.rs",
        function: "residual_block",
        guard: "if i == trailing_ones && trailing_ones < 3 {",
        reason: "trailing_ones comes from the CAVLC table, whose spec bound is 3; this line picks whether the +2 adjustment applies",
    },
];

/// What burhan proved, as `burhan-contracts` printed it.
struct Proved {
    site: String,
    bits: u32,
    bound: u128,
}

pub fn run(args: &[String]) -> i32 {
    if args != ["--check"] {
        eprintln!("usage: cargo xtask contracts --check");
        return 2;
    }
    match check() {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(failures) => {
            for failure in &failures {
                eprintln!("contracts: {failure}");
            }
            eprintln!("contracts: {} failure(s)", failures.len());
            1
        }
    }
}

fn check() -> Result<String, Vec<String>> {
    let root = crate::repo_root().ok_or_else(|| vec!["not inside the repository".to_string()])?;
    let rows = read_table(&root)?;
    let proved = run_burhan(&root)?;
    let mut failures: BTreeSet<String> = BTreeSet::new();

    // Every row's guard has to still say the number the row claims.
    for row in &rows {
        let text = std::fs::read_to_string(root.join(&row.file))
            .map_err(|error| vec![format!("{}: {error}", row.file)])?;
        let body = match function_body(&text, &row.function) {
            Ok(body) => body,
            Err(reason) => {
                failures.insert(format!("{}::{}: {reason}", row.file, row.function));
                continue;
            }
        };
        if !body.iter().any(|line| line.trim() == row.guard) {
            failures.insert(format!(
                "{}::{}: the guard `{}` is not in the function",
                row.file, row.function, row.guard
            ));
            continue;
        }
        match guard_number(&row.guard, &text) {
            Ok((number, inclusive)) => {
                let admitted = if inclusive { number } else { number.saturating_sub(1) };
                if admitted != row.bound {
                    failures.insert(format!(
                        "{}::{}: the guard `{}` admits {admitted} and the row says {}",
                        row.file, row.function, row.guard, row.bound
                    ));
                }
            }
            Err(reason) => {
                failures.insert(format!(
                    "{}::{}: the guard `{}` has no number this can read: {reason}",
                    row.file, row.function, row.guard
                ));
            }
        }
    }

    // A guard with a number in one of these functions, with no row and no
    // exception, is a claim with no proof behind it. Each function is scanned
    // once, so a function with three rows is not three times as loud.
    let mut scanned: BTreeSet<(String, String)> = BTreeSet::new();
    for row in &rows {
        if !scanned.insert((row.file.clone(), row.function.clone())) {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&row.file))
            .map_err(|error| vec![format!("{}: {error}", row.file)])?;
        let body = match function_body(&text, &row.function) {
            Ok(body) => body,
            Err(reason) => {
                failures.insert(format!("{}::{}: {reason}", row.file, row.function));
                continue;
            }
        };
        for line in &body {
            let trimmed = line.trim();
            if !trimmed.starts_with("if ") || !trimmed.ends_with('{') {
                continue;
            }
            if comparison_of(trimmed).is_none() || guard_number(trimmed, &text).is_err() {
                continue;
            }
            let has_row = rows
                .iter()
                .any(|other| other.file == row.file && other.guard == trimmed);
            let has_exception = EXCEPTIONS.iter().any(|exception| {
                exception.file == row.file
                    && exception.function == row.function
                    && exception.guard == trimmed
            });
            if !has_row && !has_exception {
                failures.insert(format!(
                    "{}::{}: the guard `{trimmed}` carries a number and no row and no exception names it",
                    row.file, row.function
                ));
            }
        }
    }

    // An exception has to name a guard that is there, and one that has no row.
    for exception in EXCEPTIONS {
        let text = std::fs::read_to_string(root.join(exception.file))
            .map_err(|error| vec![format!("{}: {error}", exception.file)])?;
        let body = match function_body(&text, exception.function) {
            Ok(body) => body,
            Err(reason) => {
                failures.insert(format!("{}::{}: {reason}", exception.file, exception.function));
                continue;
            }
        };
        if !body.iter().any(|line| line.trim() == exception.guard) {
            failures.insert(format!(
                "{}::{}: an exception names the guard `{}`, and it is not in the function; \
                 the reason it was written for was: {}",
                exception.file, exception.function, exception.guard, exception.reason
            ));
        }
        if rows
            .iter()
            .any(|row| row.file == exception.file && row.guard == exception.guard)
        {
            failures.insert(format!(
                "{}::{}: `{}` has a row and an exception; it is one or the other",
                exception.file, exception.function, exception.guard
            ));
        }
    }

    // Both directions between the table and what burhan proved.
    for row in &rows {
        let site = site_key(&row.file, &row.function);
        let found = proved
            .iter()
            .any(|p| p.site == site && p.bits == row.bits && p.bound == row.bound);
        if !found {
            failures.insert(format!(
                "{site}: the row says {} bits for a bound of {} and burhan proves no such contract",
                row.bits, row.bound
            ));
        }
    }
    for p in &proved {
        let found = rows.iter().any(|row| {
            site_key(&row.file, &row.function) == p.site
                && row.bits == p.bits
                && row.bound == p.bound
        });
        if !found {
            failures.insert(format!(
                "{}: burhan proves a contract of {} bits for a bound of {} and no row names it",
                p.site, p.bits, p.bound
            ));
        }
    }

    if failures.is_empty() {
        Ok(format!(
            "contracts: {} rows, {} proved, {} exception(s), each guard still says the number its row claims",
            rows.len(),
            proved.len(),
            EXCEPTIONS.len()
        ))
    } else {
        Err(failures.into_iter().collect())
    }
}

/// `file::function` with the crate path shortened the way the table and burhan
/// both write it: `h264/pps.rs::ref_idx_count`.
fn site_key(file: &str, function: &str) -> String {
    let short = file
        .rsplit_once("src/media/video/")
        .map(|(_, rest)| rest)
        .unwrap_or(file);
    format!("{short}::{function}")
}

fn read_table(root: &Path) -> Result<Vec<Row>, Vec<String>> {
    let text = std::fs::read_to_string(root.join(TABLE))
        .map_err(|error| vec![format!("{TABLE}: {error}")])?;
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5 {
            failures.push(format!(
                "{TABLE}:{}: {} fields, and a row is file, function, guard, bits, bound",
                index + 1,
                fields.len()
            ));
            continue;
        }
        let bits = match fields[3].parse() {
            Ok(bits) => bits,
            Err(_) => {
                failures.push(format!("{TABLE}:{}: `{}` is not a width", index + 1, fields[3]));
                continue;
            }
        };
        let bound = match fields[4].parse() {
            Ok(bound) => bound,
            Err(_) => {
                failures.push(format!("{TABLE}:{}: `{}` is not a bound", index + 1, fields[4]));
                continue;
            }
        };
        rows.push(Row {
            file: fields[0].to_string(),
            function: fields[1].to_string(),
            guard: fields[2].to_string(),
            bits,
            bound,
        });
    }
    if failures.is_empty() {
        Ok(rows)
    } else {
        Err(failures)
    }
}

/// The lines of one function, from its `fn` line to the brace that closes it.
///
/// The braces are counted with string literals, character literals and line
/// comments skipped: a message with a `{` in it is a message and not a block, and
/// counting it is what made an earlier version stop at the first `err(format!` in
/// a function. Raw strings and block comments are not skipped, and the module
/// comment says so.
fn function_body<'a>(text: &'a str, function: &str) -> Result<Vec<&'a str>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|line| {
        let trimmed = line.trim_start();
        let after = trimmed
            .strip_prefix("pub fn ")
            .or_else(|| trimmed.strip_prefix("pub(crate) fn "))
            .or_else(|| trimmed.strip_prefix("fn "));
        match after {
            Some(after) => {
                after.starts_with(function) && after[function.len()..].starts_with('(')
            }
            None => false,
        }
    })
    .ok_or_else(|| format!("no function `{function}`"))?;

    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut opened = false;
    for (offset, line) in lines[start..].iter().enumerate() {
        out.push(*line);
        // What this scan cannot read, it refuses: a block comment or a raw string
        // can hold a brace, and a brace it does not count is a function it stops
        // reading in the wrong place - which would hide every guard after it
        // without a word.
        if line.contains("/*") || line.contains("*/") || has_raw_string(line) {
            return Err(format!(
                "line {} is inside a block comment or a raw string, which this scan cannot read, so it cannot say whether a guard is hidden there or where the function ends",
                start + offset + 1
            ));
        }
        for (_, character) in code_characters(line) {
            match character {
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        if opened && depth <= 0 {
            break;
        }
    }
    Ok(out)
}

/// A raw string literal: `r"`, `r#"`, and the same with a `b` in front.
fn has_raw_string(line: &str) -> bool {
    let bytes = line.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'r' {
            continue;
        }
        let mut next = index + 1;
        while bytes.get(next) == Some(&b'#') {
            next += 1;
        }
        if bytes.get(next) == Some(&b'"') {
            let before = if index == 0 { None } else { bytes.get(index - 1) };
            let is_word = matches!(before, Some(b) if b.is_ascii_alphanumeric() || *b == b'_');
            if !is_word {
                return true;
            }
        }
    }
    false
}

/// The characters of a line that are code: what is inside a string literal, a
/// character literal or a line comment is not.
fn code_characters(line: &str) -> Vec<(usize, char)> {
    let mut out = Vec::new();
    let mut characters = line.char_indices().peekable();
    let mut in_string = false;
    let mut in_character = false;
    let mut escaped = false;
    while let Some((index, character)) = characters.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_string || in_character {
            match character {
                '\\' => escaped = true,
                '"' if in_string => in_string = false,
                '\'' if in_character => in_character = false,
                _ => {}
            }
            continue;
        }
        match character {
            '/' if characters.peek().map(|(_, next)| *next) == Some('/') => break,
            '"' => in_string = true,
            '\'' => in_character = true,
            other => out.push((index, other)),
        }
    }
    out
}

/// The number a guard compares against, and whether the guard admits it
/// (`x > N` admits N) or refuses it (`x < N` admits N - 1).
fn guard_number(guard: &str, source: &str) -> Result<(u128, bool), String> {
    let comparison = comparison_of(guard).ok_or_else(|| "no comparison".to_string())?;
    let (operator, right) = comparison;
    let value = resolve(right.trim(), source)?;
    Ok((value, operator == '>'))
}

/// `(operator, right hand side)` of `if a <op> b {`.
fn comparison_of(line: &str) -> Option<(char, &str)> {
    let body = line.strip_prefix("if ")?.strip_suffix('{')?;
    let (index, operator) = body
        .char_indices()
        .find(|(_, c)| *c == '<' || *c == '>')
        .map(|(index, c)| (index, c))?;
    Some((operator, &body[index + 1..]))
}

/// A numeral, or the value of a `const` in the same file.
fn resolve(expression: &str, source: &str) -> Result<u128, String> {
    let expression = expression.trim();
    if let Ok(number) = expression.parse::<u128>() {
        return Ok(number);
    }
    let name = expression
        .trim_start_matches('*')
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .unwrap_or(expression);
    let marker = format!("const {name}");
    let line = source
        .lines()
        .find(|line| line.contains(&marker))
        .ok_or_else(|| format!("`{name}` is not a numeral and no `const {name}` is in the file"))?;
    let value = line
        .split_once('=')
        .map(|(_, rest)| rest.trim().trim_end_matches(';').trim())
        .ok_or_else(|| format!("`{name}` has no value"))?;
    evaluate(value)
}

/// `32`, `6`, `1 << 15`: the two shapes the constants here are written in.
fn evaluate(value: &str) -> Result<u128, String> {
    if let Some((left, right)) = value.split_once("<<") {
        let base = left
            .trim()
            .parse::<u128>()
            .map_err(|_| format!("`{value}` is not a numeral"))?;
        let shift = right
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("`{value}` is not a shift"))?;
        return base
            .checked_shl(shift)
            .ok_or_else(|| format!("`{value}` does not fit"));
    }
    value
        .parse::<u128>()
        .map_err(|_| format!("`{value}` is not a numeral"))
}

/// What `burhan-contracts` printed.
fn run_burhan(root: &Path) -> Result<Vec<Proved>, Vec<String>> {
    let out = std::process::Command::new("cargo")
        .args(["run", "-q", "-p", "burhan", "--bin", BIN])
        .current_dir(root)
        .output()
        .map_err(|error| vec![format!("could not run cargo: {error}")])?;
    if !out.status.success() {
        return Err(vec![format!(
            "{BIN} did not run: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )]);
    }
    let mut proved = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            continue;
        }
        let (Ok(bits), Ok(bound)) = (fields[1].parse(), fields[2].parse()) else {
            continue;
        };
        proved.push(Proved {
            site: fields[0].to_string(),
            bits,
            bound,
        });
    }
    Ok(proved)
}
