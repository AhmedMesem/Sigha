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
    let from_log = log.is_some();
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

    if !from_log {
        let (fresh, total) = units(&text);
        if fresh > 0 {
            eprintln!(
                "clippy-sites: {fresh} of {total} units were fresh, so this run holds the diagnostics of {} of {total} units and not of the rest. The number this run would print is not a measurement of the tree: it is a measurement of what the target directory had already built. Run it cold: CARGO_TARGET_DIR=$(mktemp -d) cargo xtask clippy-sites",
                total - fresh
            );
            return 1;
        }
    }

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

/// How many units this run compiled, and how many of them cargo reported as
/// fresh.
///
/// A fresh unit is one cargo did not recompile, and cargo does not replay the
/// diagnostics of a unit it did not recompile. So a run with fresh units holds
/// the warnings of the units it rebuilt and none of the others: the same tree
/// reads 230 sites from an empty target directory and 228 from a warm one, and
/// both runs print a number with nothing to say which one they are. A count
/// whose size depends on the cache is not a measurement, so a run that finds a
/// fresh unit refuses to report one at all.
fn units(text: &str) -> (usize, usize) {
    let mut total = 0;
    let mut fresh = 0;
    for line in text.lines() {
        let Ok(parsed) = json::parse(line) else { continue };
        if parsed.get("reason").and_then(Json::as_str) != Some("compiler-artifact") {
            continue;
        }
        total += 1;
        if matches!(parsed.get("fresh"), Some(Json::Bool(true))) {
            fresh += 1;
        }
    }
    (fresh, total)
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
pub(crate) fn capture() -> Result<String, i32> {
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
        let Ok(parsed) = json::parse(line) else {
            continue;
        };
        if parsed.get("reason").and_then(Json::as_str) != Some("compiler-message") {
            continue;
        }
        let Some(message) = parsed.get("message") else {
            continue;
        };
        let Some(code) = message
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(Json::as_str)
        else {
            // No lint code: a summary line, or a rustc error with no lint name.
            // Neither is a site in the burndown.
            continue;
        };
        let Some(body) = message.get("message").and_then(Json::as_str) else {
            continue;
        };
        let Some(spans) = message.get("spans").and_then(Json::as_arr) else {
            continue;
        };
        let Some(span) = spans
            .iter()
            .find(|s| matches!(s.get("is_primary"), Some(Json::Bool(true))))
        else {
            continue;
        };
        let Some(file) = span.get("file_name").and_then(Json::as_str) else {
            continue;
        };
        if excludes.iter().any(|e| file.contains(e.as_str())) {
            continue;
        }
        let line_no = span.get("line_start").and_then(Json::as_f64).unwrap_or(0.0) as u64;
        seen.insert(
            (
                file.to_string(),
                line_no,
                code.to_string(),
                body.to_string(),
            ),
            (),
        );
    }
    seen.into_keys().collect()
}

/// A documentation line mentioning clippy is either a count in the narrow,
/// explicit form below, or it is reported as not being a count. It is never
/// silently ignored: the explanation is part of the scan output.
#[derive(Debug, PartialEq, Eq)]
struct DocCount {
    value: Option<u64>,
    reason: &'static str,
}


/// Recognize only an explicit `clippy count ... currently N` statement. ISO
/// dates are removed before parsing so a year can never be mistaken for the
/// value. Any other clippy-bearing line gets an explicit not-a-count result,
/// except a count-like statement in an unrecognized form, which is an error.
fn parse_doc_count(line: &str) -> Result<DocCount, String> {
    // A table row is data, not a claim. `.github/LANES.md` has rows like
    // `| 2026-12-11 | clippy | crates/xtask/src/gates.rs ... |` where the word
    // clippy is a lane name and the digits are a path; reading that as "a count
    // that does not use the explicit form" failed the whole scan on a line that
    // says nothing about a number of sites.
    if line.trim_start().starts_with('|') {
        return Ok(DocCount {
            value: None,
            reason: "a table row is data, not a claim",
        });
    }
    let lower = line.to_ascii_lowercase();
    if !lower.contains("clippy") {
        return Ok(DocCount {
            value: None,
            reason: "does not mention clippy",
        });
    }

    let without_dates = strip_iso_dates(line);
    let lower_without_dates = without_dates.to_ascii_lowercase();
    let Some(clippy_at) = lower_without_dates.find("clippy") else {
        return Ok(DocCount {
            value: None,
            reason: "only clippy mention was part of a date",
        });
    };
    let after_clippy = &lower_without_dates[clippy_at + "clippy".len()..];
    let count_at = after_clippy.find("count");
    let counted_by = lower_without_dates.contains("counted by");
    let Some(currently_at) = after_clippy.find("currently") else {
        if count_at.is_some() && after_clippy.chars().any(|c| c.is_ascii_digit()) {
            return Err("count-like text uses an unsupported form".to_string());
        }
        if after_clippy.chars().any(|c| c.is_ascii_digit()) {
            return Err(
                "clippy-bearing line with a number does not identify whether it is a count"
                    .to_string(),
            );
        }
        return Ok(DocCount {
            value: None,
            reason: if count_at.is_some() {
                "does not use the explicit `currently N` count form"
            } else {
                "does not state a count"
            },
        });
    };
    if count_at.is_none() && !counted_by {
        if after_clippy.chars().any(|c| c.is_ascii_digit()) {
            return Err(
                "clippy-bearing line with a number does not identify whether it is a count"
                    .to_string(),
            );
        }
        return Ok(DocCount {
            value: None,
            reason: "does not state a count",
        });
    }
    let value_text = after_clippy[currently_at + "currently".len()..].trim_start();
    let digits = value_text
        .trim_start_matches(['*', '`'])
        .trim_start();
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return Err("explicit `currently` count marker must be followed by a number".to_string());
    }
    let trailing = digits[end..].chars().next();
    if matches!(trailing, Some(c) if !(c.is_whitespace() || matches!(c, '.' | ',' | ';' | ')' | '*' | '`')))
    {
        return Err("explicit count is followed by an invalid character".to_string());
    }
    let value = digits[..end]
        .parse::<u64>()
        .map_err(|_| "explicit count is outside the supported integer range".to_string())?;
    Ok(DocCount {
        value: Some(value),
        reason: "explicit count",
    })
}

/// Remove only valid ISO YYYY-MM-DD date tokens, preserving all other digits.
fn strip_iso_dates(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 10 <= bytes.len()
            && bytes[i..i + 4].iter().all(u8::is_ascii_digit)
            && bytes[i + 4] == b'-'
            && bytes[i + 5..i + 7].iter().all(u8::is_ascii_digit)
            && bytes[i + 7] == b'-'
            && bytes[i + 8..i + 10].iter().all(u8::is_ascii_digit)
            && (i == 0 || !bytes[i - 1].is_ascii_digit())
            && (i + 10 == bytes.len() || !bytes[i + 10].is_ascii_digit())
        {
            out.push_str("          ");
            i += 10;
        } else {
            let ch = line[i..].chars().next().expect("valid UTF-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Scan each tracked Markdown line that mentions clippy. Parsed counts are
/// checked against the pin; all other lines carry a reason in `reason`.
/// One documented line: its path, the count it states (if any), the value it
/// was checked against, and why a line without a count was left alone.
type DocLine = (String, u64, Option<u64>, &'static str);

pub(crate) fn doc_pin_sites(
    root: &std::path::Path,
    _pin: usize,
) -> Result<(Vec<DocLine>, Vec<String>), String> {
    let listing = std::process::Command::new("git")
        .args(["ls-files", "*.md"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not list the tracked documents: {e}"))?;
    if !listing.status.success() {
        return Err("git ls-files failed, so the scan measured nothing".to_string());
    }
    let mut out: Vec<DocLine> = Vec::new();
    // A document git lists and the tree does not have: a deletion that is staged
    // and not committed, or a checkout that lost the file. It holds no lines, and
    // it is named rather than counted as a document with nothing in it - a count
    // this scan cannot read is a count that may disagree with the pin, and silence
    // is how it would get away with it.
    let mut missing: Vec<String> = Vec::new();
    for name in String::from_utf8_lossy(&listing.stdout).lines() {
        let path = root.join(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(name.to_string());
                continue;
            }
            Err(e) => return Err(format!("could not read tracked document {name}: {e}")),
        };
        for (i, line) in text.lines().enumerate() {
            if !line.to_ascii_lowercase().contains("clippy") {
                continue;
            }
            let parsed = parse_doc_count(line).map_err(|e| {
                format!("{name}:{}: count-like line could not be parsed: {e}", i + 1)
            })?;
            out.push((name.to_string(), i as u64 + 1, parsed.value, parsed.reason));
        }
    }
    Ok((out, missing))
}

/// The developer entry point for the same scan the step runs.
pub fn pin_scan() -> i32 {
    let root = crate::repo_root().unwrap_or_else(|| std::path::PathBuf::from("."));
    let pin = crate::gates::CLIPPY_PIN;
    match doc_pin_sites(&root, pin) {
        Ok((lines, missing)) => {
            for name in &missing {
                println!(
                    "clippy-pin-scan: {name} is tracked and not in the tree, so it holds no lines and its count is not measured"
                );
            }
            let mut disagree = 0usize;
            for (file, line, value, reason) in &lines {
                match value {
                    Some(n) if *n != pin as u64 => {
                        disagree += 1;
                        println!(
                            "clippy-pin-scan: {file}:{line} states count {n}, and the pin is {pin}"
                        );
                    }
                    Some(n) => println!(
                        "clippy-pin-scan: {file}:{line} states count {n}, matching the pin"
                    ),
                    None => println!("clippy-pin-scan: {file}:{line} not a count ({reason})"),
                }
            }
            if disagree == 0 {
                if missing.is_empty() {
                    println!("clippy-pin-scan: no document count disagrees with the pin ({pin})");
                } else {
                    println!(
                        "clippy-pin-scan: no document count disagrees with the pin ({pin}); {} tracked document(s) are not in the tree and were not measured: {}",
                        missing.len(),
                        missing.join(", ")
                    );
                }
                0
            } else {
                println!("clippy-pin-scan: {disagree} document counts disagree with the pin");
                1
            }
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
        println!(
            "clippy-sites: {} sites, excluding {}",
            sites.len(),
            excludes.join(", ")
        );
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
        assert_eq!(parse_doc_count(line).unwrap().value, Some(798));
        assert!(parse_doc_count("step 5 runs 5b, the clippy count").is_ok());
        assert_eq!(
            strip_iso_dates("--cap-lints warn, 10 December 2026"),
            "--cap-lints warn, 10 December 2026"
        );
    }

    #[test]
    fn pin_scan_excludes_date_years_and_recognizes_explicit_count_lines() {
        let date =
            parse_doc_count("On 2026-12-11 the clippy burndown changed the extractor.").unwrap();
        assert_eq!(date.value, None);
        assert_eq!(date.reason, "does not state a count");

        let count = parse_doc_count("The clippy count is currently 798 sites.").unwrap();
        assert_eq!(count.value, Some(798));
        assert_eq!(count.reason, "explicit count");
        assert_ne!(count.value, Some(228));

        assert!(parse_doc_count("clippy count was 228 in the older notes").is_err());
    }

    #[test]
    fn pin_scan_errors_for_count_like_lines_outside_the_grammar() {
        let err = parse_doc_count("clippy count was 228 in the older notes").unwrap_err();
        assert!(err.contains("unsupported form"), "{err}");
    }

    #[test]
    fn pin_scan_does_not_need_a_count_line_to_be_useful() {
        let (rows, _) = doc_pin_sites(&crate::repo_root().unwrap(), 228).unwrap();
        assert!(rows.is_empty() || rows.iter().all(|(_, _, value, _)| value.is_none()));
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
    fn leaves_excluded_paths_out() {
        let sites = collect(LOG, &["src/held/".to_string()]);
        assert_eq!(sites.len(), 2, "{sites:?}");
        assert!(sites.iter().all(|s| !s.0.contains("held")));
    }
}
