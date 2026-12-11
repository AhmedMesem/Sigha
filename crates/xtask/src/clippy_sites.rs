//! One count of clippy sites, for the burndown and for `CLIPPY_PIN`.
//!
//! Three different parsers produced three different totals for the same tree
//! before this existed: a text parse keyed on file:line:col, a JSON parse keyed
//! on file:line:col, and a JSON parse keyed on file:line:lint:message. They
//! disagree by about a dozen on the same tree, and a patch that removed six
//! sites was reported as a drop of one. This is the one count: it runs the
//! command below, parses the JSON, dedupes on (file, line_start, lint code,
//! message) and prints the total with a per-lint table.
//!
//! ```text
//! cargo xtask clippy-sites                 the whole workspace
//! cargo xtask clippy-sites --by-file       with a per-file table
//! cargo xtask clippy-sites --exclude PATH  leave PATH out, repeatable
//! cargo xtask clippy-sites --log FILE      count a captured run instead
//! cargo xtask clippy-pin-scan              documentation against CLIPPY_PIN
//! ```
//!
//! The whole-workspace run is the only one the pin can be compared against: a
//! captured log and an excluded path are counts of something smaller than the
//! tree. That run fails in both directions. Above the pin is a site the tree
//! gained and nobody wrote down; below it is a pin that stayed where it was
//! while the tree moved, and a pin above the tree measures nothing. Until this
//! comparison lived in the command, the count and the pin disagreed and the
//! command exited 0 anyway, so the pin was enforced by nothing that ran.

use crate::json::{self, Json};
use std::collections::BTreeMap;

const USAGE: &str = "usage: cargo xtask clippy-sites [--by-file] [--exclude PATH]... [--log FILE]";

pub fn run(args: &[String]) -> i32 {
    let mut by_file = false;
    let mut excludes: Vec<String> = Vec::new();
    let mut log: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--by-file" => by_file = true,
            "--exclude" => {
                i += 1;
                match args.get(i) {
                    Some(v) => excludes.push(v.clone()),
                    None => {
                        eprintln!("{USAGE}");
                        return 2;
                    }
                }
            }
            "--log" => {
                i += 1;
                match args.get(i) {
                    Some(v) => log = Some(v.clone()),
                    None => {
                        eprintln!("{USAGE}");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("clippy-sites: unknown argument `{other}`");
                eprintln!("{USAGE}");
                return 2;
            }
        }
        i += 1;
    }

    let pinned_run = log.is_none() && excludes.is_empty();
    let text = match log {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("clippy-sites: could not read {path}: {e}");
                return 2;
            }
        },
        None => match capture() {
            Ok(t) => t,
            Err(code) => return code,
        },
    };

    let sites = collect(&text, &excludes);
    report(&sites, &excludes, by_file);
    if pinned_run {
        if let Err(msg) = pin_verdict(sites.len(), crate::gates::CLIPPY_PIN) {
            eprintln!("clippy-sites: {msg}");
            return 1;
        }
        println!("clippy-sites: {} sites, the pin is {}", sites.len(), crate::gates::CLIPPY_PIN);
    }
    0
}

/// The whole workspace, and nothing subtracted from it, is what the pin counts.
///
/// `--log` counts a captured run, and `--exclude` counts the tree without a
/// path in it. Both are legitimate questions and neither is the number the pin
/// is written from, so neither is compared against it.
fn pin_verdict(count: usize, pin: usize) -> Result<(), String> {
    if count > pin {
        return Err(format!(
            "{count} sites against a pin of {pin}; the count may only go down"
        ));
    }
    if count < pin {
        return Err(format!(
            "{count} sites against a pin of {pin}; the pin has to be lowered to {count}, because a pin above the tree measures nothing"
        ));
    }
    Ok(())
}

/// Run the command the count is defined over, and return its stdout.
fn capture() -> Result<String, i32> {
    let out = std::process::Command::new("cargo")
        .args([
            "clippy",
            "--offline",
            "--workspace",
            "--all-targets",
            "--message-format=json",
            "--",
            "--cap-lints",
            "warn",
        ])
        .current_dir(crate::repo_root().unwrap_or_else(|| ".".into()))
        .output();
    match out {
        Ok(o) => {
            if !o.status.success() {
                eprintln!(
                    "clippy-sites: clippy exited {} - the count below is from a failed run and is not the burndown",
                    o.status.code().unwrap_or(-1)
                );
                return Err(1);
            }
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        }
        Err(e) => {
            eprintln!("clippy-sites: could not run cargo: {e}");
            Err(2)
        }
    }
}

/// A site is one (file, line, lint, message). Two diagnostics on one line are
/// two sites; the same diagnostic reported twice for one line, which happens
/// when a crate is built more than once in one run, is one site.
type Site = (String, u64, String, String);

pub(crate) fn collect(text: &str, excludes: &[String]) -> Vec<Site> {
    let mut seen: BTreeMap<Site, ()> = BTreeMap::new();
    for line in text.lines() {
        let Ok(parsed) = json::parse(line) else { continue };
        if parsed.get("reason").and_then(Json::as_str) != Some("compiler-message") {
            continue;
        }
        let Some(message) = parsed.get("message") else { continue };
        let Some(code) = message.get("code").and_then(|c| c.get("code")).and_then(Json::as_str) else {
            // No lint code: a summary line, or a rustc error with no lint name.
            // Neither is a site in the burndown.
            continue;
        };
        let Some(body) = message.get("message").and_then(Json::as_str) else { continue };
        let Some(spans) = message.get("spans").and_then(Json::as_arr) else { continue };
        let Some(span) = spans
            .iter()
            .find(|s| matches!(s.get("is_primary"), Some(Json::Bool(true))))
        else {
            continue;
        };
        let Some(file) = span.get("file_name").and_then(Json::as_str) else { continue };
        if excludes.iter().any(|e| file.contains(e.as_str())) {
            continue;
        }
        let line_no = span.get("line_start").and_then(Json::as_f64).unwrap_or(0.0) as u64;
        seen.insert((file.to_string(), line_no, code.to_string(), body.to_string()), ());
    }
    seen.into_keys().collect()
}

/// Documentation that restates a clippy count is a number nothing re-runs.
///
/// A count written in two places drifts: the constant moves, the sentence beside
/// it does not, and the sentence is what people read. So the rule is that a
/// tracked Markdown file may name the command and the constant, and may not
/// state a count of its own. A line that mentions clippy and carries an integer
/// of 100 or more is a restatement, unless the integer is a year; if it is not
/// the pin, the scan fails and names the file and the line.
///
/// The floor of 100 is what keeps step numbers and `--cap-lints` literals out of
/// the scan, and `count_candidates` keeps dates out. A clippy count in the
/// hundreds is the only shape this is looking for, and a tree that gets the
/// count under 100 will want a different rule rather than a lower floor.
pub(crate) fn doc_pin_sites(
    root: &std::path::Path,
    pin: usize,
) -> Result<Vec<(String, u64, u64)>, String> {
    let listing = std::process::Command::new("git")
        .args(["ls-files", "*.md"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not list the tracked documents: {e}"))?;
    if !listing.status.success() {
        return Err("git ls-files failed, so the scan measured nothing".to_string());
    }
    let mut out: Vec<(String, u64, u64)> = Vec::new();
    for name in String::from_utf8_lossy(&listing.stdout).lines() {
        let path = root.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for (i, line) in text.lines().enumerate() {
            if !line.to_ascii_lowercase().contains("clippy") {
                continue;
            }
            for n in count_candidates(line) {
                if n != pin as u64 {
                    out.push((name.to_string(), i as u64 + 1, n));
                }
            }
        }
    }
    Ok(out)
}

/// The numbers on a line that could be a restated count.
///
/// The floor of 100 keeps step numbers and `--cap-lints` literals out. The year
/// range keeps dates out: every lane row in `.github/LANES.md` opens with one,
/// and a row that names clippy therefore carried a four-digit number that was
/// not a count. The scan reported four of those as disagreements with the pin,
/// which is the shape of check this repository keeps paying for: it fired on
/// something that was not the thing it was looking for, so the answer to it was
/// to ignore it.
///
/// The cost of the range is a clippy count that lands between 1900 and 2100: the
/// scan would not see it. A tree with two thousand clippy sites has a problem
/// that a document scan is not the tool for, and `CLIPPY_PIN` still holds the
/// number.
fn count_candidates(line: &str) -> Vec<u64> {
    integers(line)
        .into_iter()
        .filter(|n| *n >= 100 && !(1900..=2100).contains(n))
        .collect()
}

fn integers(line: &str) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let mut cur = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse() {
                out.push(v);
            }
            cur.clear();
        }
    }
    if !cur.is_empty()
        && let Ok(v) = cur.parse() {
            out.push(v);
        }
    out
}

/// The developer entry point for the same scan the step runs.
pub fn pin_scan() -> i32 {
    let root = crate::repo_root().unwrap_or_else(|| std::path::PathBuf::from("."));
    let pin = crate::gates::CLIPPY_PIN;
    match doc_pin_sites(&root, pin) {
        Ok(sites) if sites.is_empty() => {
            println!("clippy-pin-scan: no document states a clippy count of its own (pin {pin})");
            0
        }
        Ok(sites) => {
            for (file, line, n) in &sites {
                println!("clippy-pin-scan: {file}:{line} states {n}, and the pin is {pin}");
            }
            println!("clippy-pin-scan: {} document lines disagree with the pin", sites.len());
            1
        }
        Err(e) => {
            eprintln!("clippy-pin-scan: {e}");
            1
        }
    }
}

fn report(sites: &[Site], excludes: &[String], by_file: bool) {
    if excludes.is_empty() {
        println!("clippy-sites: {} sites", sites.len());
    } else {
        println!("clippy-sites: {} sites, excluding {}", sites.len(), excludes.join(", "));
    }

    let mut per_lint: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, _, code, _) in sites {
        *per_lint.entry(code.as_str()).or_default() += 1;
    }
    let mut lints: Vec<(&str, usize)> = per_lint.into_iter().collect();
    lints.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    println!("  by lint:");
    for (code, n) in &lints {
        println!("  {n:>5}  {code}");
    }

    if by_file {
        let mut per_file: BTreeMap<&str, usize> = BTreeMap::new();
        for (file, _, _, _) in sites {
            *per_file.entry(file.as_str()).or_default() += 1;
        }
        let mut files: Vec<(&str, usize)> = per_file.into_iter().collect();
        files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        println!("  by file:");
        for (file, n) in &files {
            println!("  {n:>5}  {file}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = concat!(
        r#"{"reason":"compiler-message","message":{"code":{"code":"clippy::needless_range_loop"},"message":"the loop variable `k` is used to index `t`","spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":10}]}}"#,
        "\n",
        // The same diagnostic again, as a second build of the same crate in one
        // run reports it: one site, not two.
        r#"{"reason":"compiler-message","message":{"code":{"code":"clippy::needless_range_loop"},"message":"the loop variable `k` is used to index `t`","spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":10}]}}"#,
        "\n",
        // A different lint on the same line is a second site.
        r#"{"reason":"compiler-message","message":{"code":{"code":"clippy::too_many_arguments"},"message":"this function has too many arguments","spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":10}]}}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"code":{"code":"clippy::manual_div_ceil"},"message":"manual div ceil","spans":[{"is_primary":true,"file_name":"src/held/b.rs","line_start":3}]}}"#,
        "\n",
        // A summary line carries no code and is not a site.
        r#"{"reason":"compiler-message","message":{"code":null,"message":"3 warnings emitted","spans":[]}}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n",
    );

    #[test]
    fn counts_one_site_per_file_line_lint_and_message() {
        let sites = collect(LOG, &[]);
        assert_eq!(sites.len(), 3, "{sites:?}");
    }

    #[test]
    fn a_documented_count_is_found_and_a_command_is_not() {
        let line = "counted by `cargo xtask clippy-sites` against `CLIPPY_PIN`, currently **798**.";
        assert_eq!(integers(line), vec![798]);
        assert!(integers("step 5 runs 5b, the clippy count").iter().all(|n| *n < 100));
        assert_eq!(integers("--cap-lints warn, 10 December 2026"), vec![10, 2026]);
    }

    #[test]
    fn the_pin_fails_in_both_directions() {
        assert_eq!(pin_verdict(237, 237), Ok(()));
        let over = pin_verdict(238, 237).unwrap_err();
        assert!(over.contains("238 sites against a pin of 237"), "{over}");
        assert!(over.contains("may only go down"), "{over}");
        let under = pin_verdict(236, 237).unwrap_err();
        assert!(under.contains("236 sites against a pin of 237"), "{under}");
        assert!(under.contains("lowered to 236"), "{under}");
    }

    #[test]
    fn a_date_is_not_a_count_and_a_count_beside_one_still_is() {
        // The four lines the scan used to report, in their shapes: a lane row and
        // a dated sentence, each naming clippy.
        let row = "| 2026-12-11 | clippy | `crates/xtask/src/gates.rs` (the list) |";
        assert_eq!(count_candidates(row), Vec::<u64>::new());
        let dated = "Step 5c counts the sites the laws extractor emits. On 2026-12-11 the clippy";
        assert_eq!(count_candidates(dated), Vec::<u64>::new());
        // A count on a dated line is still a count. The pin is compared by the
        // caller, so the helper returns it too.
        let both = count_candidates("on 2026-12-11 the clippy count was 654 against a pin of 228");
        assert!(both.contains(&654), "{both:?}");
        assert!(!both.contains(&2026), "{both:?}");
    }

    #[test]
    fn leaves_excluded_paths_out() {
        let sites = collect(LOG, &["src/held/".to_string()]);
        assert_eq!(sites.len(), 2, "{sites:?}");
        assert!(sites.iter().all(|s| !s.0.contains("held")));
    }
}
