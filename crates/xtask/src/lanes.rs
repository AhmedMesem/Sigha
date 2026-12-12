//! `cargo xtask lanes`: the night's order, generated from the commits.
//!
//! The rows used to be written by hand, one per lane, in `.github/LANES.md`, and
//! every pull request edited that one file. Measured on 11 December: 47 of 59
//! open pull requests conflicted on it, and every merge made the next one worse.
//!
//! The row is a fact about a commit, and the commit already carries it: `Lane:`
//! names the lane, and `git show --name-only` names the paths. So the table below
//! the marker is generated, and the hand-written rows are the record of the lanes
//! that started before this command existed.
//!
//! It is not a gate. The page is a record a person reads.
//!
//! It is not in git either. The command wrote the table into `.github/LANES.md`
//! until 12 December, so every pull request that ran it changed the file and every
//! pull request conflicted with every other one on it: measured that night, 47 of
//! the 50 open pull requests conflicted on that one file, and rebasing them with
//! the generated files resolved took the clean ones from 1 to 14. A file that is a
//! function of the commits belongs where a build output belongs, so `--write`
//! writes it to `target/lanes/LANES.md`, which git ignores, and the workflow that
//! runs the check publishes it with the run that made it. The hand-written rows
//! that predate this command were kept in `docs/lanes.md` for a night, and that
//! file is gone: the rows are in git history, which is where a fact about a commit
//! already lives, and `cargo xtask generated --check` fails if the file comes back.
//!
//! The prose those rows carried - why the lane exists, what it decided - has a
//! home in the commit instead: an optional `Lane-note:` trailer, printed in the row
//! it belongs to. The note was the only thing the hand-written page had that the
//! trailer did not, and a trailer is read where the commit is read.

use std::path::Path;
use std::process::Command;

const PAGE: &str = "target/lanes/LANES.md";

/// What the page says above its table, and where the hand-written rows went.
const HEAD: &str = "\
# The night's order, generated

One row per commit on this branch that carries a `Lane:` trailer, from the trailer
and the paths the commit touched. Written by `cargo xtask lanes --write`. The rows
written by hand before this command existed are in git history; `docs/lanes.md`,
which kept them for a night, is gone, and `cargo xtask generated --check` fails if
it comes back.

| night | lane | paths |
| --- | --- | --- |
";

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        eprintln!("cargo xtask lanes [--write | --check]   the night's order, from the commits");
        return 2;
    }
    let write = args.iter().any(|a| a == "--write");
    let check = args.iter().any(|a| a == "--check");
    if !write && !check {
        eprintln!("lanes: pass --write or --check");
        return 2;
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("lanes: not inside the repository");
        return 2;
    };
    let rows = match generated_rows(&root) {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("lanes: {e}");
            return 2;
        }
    };
    // There is no committed copy to compare the rows with any more, so the check
    // is on the rows themselves: a row the table cannot hold is a row a reader
    // cannot use, and a generation that produced no row at all is a page that says
    // the night was empty.
    let count = match rows_are_well_formed(&rows) {
        Ok(count) => count,
        Err(e) => {
            eprintln!("lanes: {e}");
            return 1;
        }
    };
    let page = format!("{HEAD}{rows}");
    let path = root.join(PAGE);
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("lanes: {}: {e}", dir.display());
            return 2;
        }
    if let Err(e) = std::fs::write(&path, &page) {
        eprintln!("lanes: {}: {e}", path.display());
        return 2;
    }
    if write {
        println!("lanes: wrote {count} generated row(s) to {PAGE}");
        return 0;
    }
    println!("lanes: {count} generated row(s) are well formed, and the page is at {PAGE}");
    0
}

/// Every row the table has to hold: a night, a lane, and the paths in backticks.
///
/// This is the whole of `--check`, and it is a function so a test can hand it a
/// row the table cannot hold: a check nobody has seen refuse is a check nobody
/// knows works.
fn rows_are_well_formed(rows: &str) -> Result<usize, String> {
    let mut count = 0usize;
    for line in rows.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with("| ") || !line.ends_with(" |") {
            return Err(format!("`{line}` is not a table row: a row starts and ends with a cell"));
        }
        let cells: Vec<&str> = line
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() != 3 {
            return Err(format!(
                "`{line}` has {} cells, and a row is a night, a lane and its paths",
                cells.len()
            ));
        }
        if cells[0].is_empty() || cells[1].is_empty() || cells[2].is_empty() {
            return Err(format!("`{line}` has an empty cell"));
        }
        // The cell names its paths in backticks, and a note may follow them: that
        // note is the `Lane-note:` trailer, it is prose, and it holds backticks and
        // parentheses of its own. So the shape asked for is the one that means
        // something - the cell starts with a path, and every backtick it opens it
        // closes - rather than a shape that reads the note's punctuation as
        // structure and refuses a note that mentions a path.
        let ticks = cells[2].matches('`').count();
        if !cells[2].starts_with('`') || ticks < 2 || !ticks.is_multiple_of(2) {
            return Err(format!("`{line}` names no path: a row lists its paths in backticks"));
        }
        count += 1;
    }
    if count == 0 {
        return Err(
            "the commits produced no rows at all, and a page with no rows says the night was empty"
                .to_string(),
        );
    }
    Ok(count)
}

/// One row per commit that carries a `Lane:` trailer, oldest first.
fn generated_rows(root: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(["log", "--reverse", "--no-merges", "--format=%H%x1f%ad%x1f%B%x1e", "--date=short", "HEAD"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git log: {e}"))?;
    if !out.status.success() {
        return Err("git log failed, so the rows would be a guess".to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut rows = String::new();
    for record in text.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.is_empty() {
            continue;
        }
        let mut parts = record.split('\u{1f}');
        let sha = parts.next().unwrap_or_default().trim();
        let date = parts.next().unwrap_or_default().trim();
        let body = parts.next().unwrap_or_default();
        let lane = body
            .lines()
            .find_map(|line| line.strip_prefix("Lane:"))
            .map(str::trim)
            .filter(|l| !l.is_empty());
        let Some(lane) = lane else { continue };
        // The prose the hand-written rows carried, now in the commit that carries
        // the row. A `|` is the one thing it cannot hold, and a note that holds
        // one is refused here rather than silently breaking the table there.
        let note = body
            .lines()
            .find_map(|line| line.strip_prefix("Lane-note:"))
            .map(str::trim)
            .filter(|l| !l.is_empty());
        if let Some(note) = note
            && note.contains('|')
        {
            return Err(format!(
                "{sha}: its `Lane-note:` holds a `|`, and the table cannot print one"
            ));
        }
        let paths: Vec<String> = touched(root, sha);
        if paths.is_empty() {
            continue;
        }
        let listed: Vec<String> = paths.iter().map(|p| format!("`{p}`")).collect();
        let cell = match note {
            Some(note) => format!("{} ({note})", listed.join(", ")),
            None => listed.join(", "),
        };
        rows.push_str(&format!("| {date} | {lane} | {cell} |\n"));
    }
    Ok(rows)
}

fn touched(root: &Path, sha: &str) -> Vec<String> {
    let out = match Command::new("git")
        .args(["show", "--name-only", "--no-renames", "--format=", sha])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => out,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check must accept the rows the commits produce and refuse the shapes
    /// the table cannot hold. Both directions, because a comparison that says
    /// "well formed" to everything passes the first half of this test and fails
    /// the rest.
    #[test]
    fn a_malformed_row_is_refused_and_a_good_one_is_not() {
        let good = "| 2026-12-11 | alpha | `a.rs`, `b.rs` |\n| 2026-12-11 | beta | `c.rs` |\n";
        assert_eq!(
            rows_are_well_formed(good),
            Ok(2),
            "the rows the commits produce are refused"
        );
        assert!(
            rows_are_well_formed("").is_err(),
            "a page with no rows was accepted"
        );
        assert!(
            rows_are_well_formed("| 2026-12-11 | alpha |\n").is_err(),
            "a row with two cells was accepted"
        );
        assert!(
            rows_are_well_formed("| 2026-12-11 |  | `a.rs` |\n").is_err(),
            "a row with no lane was accepted"
        );
        assert!(
            rows_are_well_formed("| 2026-12-11 | alpha | a.rs |\n").is_err(),
            "a row whose paths are not in backticks was accepted"
        );
        assert_eq!(
            rows_are_well_formed("| 2026-12-11 | alpha | `a.rs` (why the row exists) |\n"),
            Ok(1),
            "a row whose note follows its paths is refused"
        );
        assert!(
            rows_are_well_formed("| 2026-12-11 | alpha | a.rs (why) |\n").is_err(),
            "a note with no backticked path was accepted"
        );
    }
}
