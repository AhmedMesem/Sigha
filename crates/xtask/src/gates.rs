//! `cargo xtask gates`: the merge gate as one verb.
//!
//! Before the first step, the bodies of the commits being landed are read: a
//! body that reports a number with nothing predicted before it is refused here,
//! which costs a second rather than the hour the eight steps would spend before
//! reaching the same patch. That read is not one of the eight steps, because it
//! tests no code and leaves no record; it is a refusal, and its reason is rule 9
//! in `CONTRIBUTING.md`.
//!
//! Ten steps in order, each printed before it runs, stopping at the first
//! failure and returning its exit code. It is deliberately thin: it names what
//! the gate is so that "run the gate" means the same thing to everyone, rather
//! than four commands that live in one agent's memory.
//!
//! Three of the steps spawn cargo; the third is a subcommand of this same binary
//! and runs in process. The fourth runs the harness's own checks, which are not
//! `#[test]` cases and so are invisible to `cargo test`: a suite can be green
//! while a harness binary has never been run. Every binary in `harness/src/bin`
//! is named in exactly one of the two lists below, and that is checked before
//! anything runs, because a harness nobody listed is a proof with nothing that
//! runs it.
//!
//! The sixth step is the fuzz sweep: every reader fed files that lie, and every
//! crash ever found replayed. It has a step of its own rather than a place in
//! the harness list because it grows with the readers it covers, and a step that
//! grows should not spend the ceiling of the step that was sized for something
//! else. Its own record says how long it took, on the tree that took it. It
//! begins with the canary, because a sweep that reports nothing is worth nothing
//! if the harness can no longer see: a planted panic, a planted hang and a target
//! that cannot break, each through the same child path the sweep uses.
//!
//! Each step records its own result, with its duration, before the next step
//! starts. The summary line at the end is assembled from those records and
//! claims nothing the file does not contain, so a run cut off by an execution
//! limit leaves the steps it finished behind and the next run starts at the
//! first step with no record. Four results held in memory until the end were
//! four results lost whenever the run was interrupted.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How many steps the gate has. Named once so the progress line, the record
/// check and the summary cannot disagree about the size of the gate.
const STEP_COUNT: usize = 10;

/// The harness binaries the gate runs. Each one exits non-zero on a failed
/// check or panics on an assertion, takes no arguments, and needs no network.
const HARNESS_CHECKS: [&str; 23] = [
    "aead_check",
    "aes_check",
    "annex_b_dispatch",
    "bn_check",
    "cabac_alignment",
    "cabac_i_slice",
    "check_cabac_init",
    "cli_check",
    "crypto_check",
    "curve_check",
    "decoded_size_guard",
    "der_check",
    "ecdsa_check",
    "hevc_intra_refs",
    "mark_cache_two_faces",
    "net_check",
    "pdf_tables_truth",
    "pem_check",
    "repair_writes",
    "roots_check",
    "svg_filter_defaults",
    "tls_check",
    "x509_check",
];

/// The harness binaries the gate does not run, each with the reason it cannot
/// be run here. A name in this list is a declaration, not a skip: the point of
/// writing it down is that the alternative is a binary nobody ever decided
/// about.
const HARNESS_NOT_RUN: [(&str, &str); 26] = [
    (
        "shape_page",
        "an instrument, not a check: it prints a page's shaping time and the mark-attachment counters and asserts nothing, so running it in the gate would report a number as a verdict",
    ),
    (
        "fuzz",
        "run by gate step 6, with its own record and its own ceiling, not inside this list's loop",
    ),
    (
        "color_planes",
        "393,216 pixel triples, 8.6 s: left out for the runner's 119-second ceiling and not for the project, so this is the one check the gate does not run that a person should",
    ),
    (
        "netsrv",
        "the fixture server net_check starts and stops; run directly it blocks",
    ),
    ("audio_diff", "takes two file paths"),
    (
        "dec_nofilter",
        "takes two file paths, an input stream and the yuv to write, so it is a tool for a person reading a decode rather than a check the gate can run",
    ),
    (
        "dec_prefilter",
        "takes a file path and writes the pre-horizontal yuv for a person to compare against another decoder, so it is a tool rather than a check the gate can run",
    ),
    ("avi_remux", "takes an input file"),
    ("avi_streams", "takes an input file"),
    ("axml_manifest", "takes an input file"),
    ("color_probe", "takes an input file and measures rather than checks"),
    ("dec_dump", "takes an input file and dumps rather than checks"),
    ("enc", "takes a raw stream and writes an encode"),
    (
        "make_chirp",
        "takes an output path, and its own usage line says so: `cargo run -p harness --bin make_chirp -- /tmp/chirp.wav`",
    ),
    (
        "make_pdf_fixtures",
        "writes the table fixtures rather than checking anything, and a run has to leave the tree unchanged; run by hand when a page changes",
    ),
    ("mesh_edge_cases", "takes file paths"),
    ("probe", "takes an input file and reports rather than checks"),
    ("psnr", "takes two raw streams"),
    ("roots_probe", "takes an input and measures rather than checks"),
    ("scene_prove", "takes an output directory"),
    ("slice_align", "takes an input file"),
    ("term_probe", "takes an output directory"),
    ("term_replay", "takes a recording directory"),
    ("ts_remux", "takes an input file"),
    (
        "guardfiles",
        "an instrument, not a check: it builds a form chain of the depth it is given, draws it, and prints the resident set at each level, so running it in the gate would report a number as a verdict. It reads /proc/self/statm, so it measures on Linux only",
    ),
    (
        "guardmem",
        "an instrument, not a check: it builds a PDF with N objects, opens it and prints the bytes per object, which is a number to read rather than a verdict. It reads /proc/self/statm, so it measures on Linux only",
    ),
];

/// The directory the two lists above describe.
fn harness_bin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/harness/src/bin")
}

/// Every `.rs` file in `harness/src/bin` named in exactly one list, and every
/// name in a list backed by a file. Returns one line per problem, empty when the
/// lists and the directory agree.
fn harness_coverage() -> Vec<String> {
    let dir = harness_bin_dir();
    let mut problems = Vec::new();
    let mut on_disk: Vec<String> = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) => return vec![format!("cannot read {}: {e}", dir.display())],
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            on_disk.push(stem.to_string());
        }
    }
    on_disk.sort();
    for name in &on_disk {
        let in_checks = HARNESS_CHECKS.contains(&name.as_str());
        let in_not_run = HARNESS_NOT_RUN.iter().any(|(n, _)| n == name);
        if in_checks && in_not_run {
            problems.push(format!("{name}: in both lists"));
        } else if !in_checks && !in_not_run {
            problems.push(format!("{name}: in neither list, so nothing runs it"));
        }
    }
    for name in HARNESS_CHECKS {
        if !on_disk.iter().any(|d| d == name) {
            problems.push(format!("{name}: listed as a check, but no such file"));
        }
    }
    for (name, _) in HARNESS_NOT_RUN {
        if !on_disk.iter().any(|d| d == name) {
            problems.push(format!("{name}: listed as not run, but no such file"));
        }
    }
    problems
}


/// The workspace's warning count, pinned at the number the tree carries today.
///
/// Three rules make this number mean something, and all three were learned by
/// getting it wrong:
///
///   a count is a triple of command, commit and tree;
///   count distinct (file, line, message) tuples, never raw warning lines;
///   and every command starts from its own empty target directory, because two
///   commands sharing one report the cache rather than the tree.
///
/// So the step below compiles into a directory named after the tree, which is
/// empty the first time that tree is gated, and the step does not run again on a
/// tree that already has a passing record.
///
/// The pin is a count and not `-D warnings` on purpose. The root manifest sets
/// `unfulfilled_lint_expectations = "deny"`, so denying warnings outright turns
/// every future `#[expect]` that stops firing into a hard failure - a lint
/// improvement that breaks a build for having improved. A count ratchet has no
/// such property: it fails only when the total rises.
const WARNING_PIN: usize = 0;

/// The clippy count the workspace is pinned to: distinct (file, line, lint,
/// message) diagnostics from
///
/// ```text
/// cargo clippy --offline --workspace --all-targets --message-format=json -- --cap-lints warn
/// ```
///
/// deduped on primary spans, which is the same counter `cargo xtask clippy-sites`
/// prints. The same three rules that make WARNING_PIN mean something apply here:
/// a count is a triple of command, commit and tree; count distinct tuples, never
/// raw diagnostic lines; and every run starts from its own empty target
/// directory, which is why the step below names one after the tree.
///
/// The value is measured cold, on the commit that writes it, with the command
/// above, and a warm run on the same commit has to agree with it. The step fails
/// in both directions: a count above the pin is a regression, and a count below
/// it is a pin nobody lowered. A ratchet whose pin is never lowered is a
/// ceiling, and the tree drifts away from it.
///
/// Numbers from other rules and other trees do not belong on this line. The
/// 855 / 947 / 1106 figures that circulated before this counter existed were
/// taken on different commits, by a rule that includes lints the tree allows in
/// config, and they are not comparable with this constant. The number is the
/// count `cargo xtask clippy-sites` printed, cold in a target directory of its
/// own, on the tree that wrote this line; the commit and the command are the
/// record, and this constant is the only place the digits are written down.
/// Nothing restates it: `cargo xtask clippy-pin-scan`, which step 5b runs, fails
/// on a document that states a count of its own, because a number in two places
/// drifts and the prose is the copy people read.
pub(crate) const CLIPPY_PIN: usize = 228;

/// The crates whose own `lib.rs` denies the four lints below. A pin is measured
/// over these and nothing else: a `unwrap` added to a crate that never denied
/// anything is not a rule this file can hold anyone to, and failing a lane for
/// it would teach people that the gate is noise. The workspace total below
/// still covers every crate, so nothing escapes; it just does not pretend the
/// rule is universal. The four lints are pinned where they are denied, and the
/// total keeps covering everything else.
/// How many paths the exemption scan is allowed to fail to read. Zero is the
/// measurement this tree is pinned at; raising it is a decision that has to be
/// written in a commit, not a number that drifts.
const UNREADABLE_PIN: usize = 0;

/// Five crates open with the same `#![deny(...)]`, and the list held three of
/// them. The two it did not hold were measured on 2026-12-11: a `clippy::panic`
/// probe in `sigha-base` turned the step red by name, and the same shape in
/// `sigha-scene` or `sigha-text` would have arrived as one more entry in the
/// workspace total, where a deleted style warning pays for it. A crate that
/// denies these lints and is not on this list is a rule with no number behind
/// it, so the list is every crate that denies them, and
/// `every_crate_that_denies_the_four_lints_is_in_the_list` reads the attributes
/// rather than trusting the list to stay complete.
const DENIED_IN: &[&str] = &[
    "crates/sigha-base/",
    "crates/sigha-formats/",
    "crates/sigha-net/",
    "crates/sigha-scene/",
    "crates/sigha-text/",
];

/// The four lints those crates deny, pinned where they are denied. That
/// attribute cannot fail this gate: the run above caps every lint to warn, so a
/// deny site arrives as one more entry in the workspace total, and a new
/// `unwrap` can be paid for by deleting an unrelated style warning. The total is
/// a ceiling with as many ways to pay for itself as it has lints; these four
/// pins are not.
///
/// `None` is the state where a number has not been measured on this tree yet,
/// and the step says so instead of reading the regression message, which would
/// tell the reader that raising the pin is not the fix when here raising it is.
/// Every pin below is `Some`: they are measurements of this tree, and two of them
/// are not zero. `expect_used` is 6 and `panic` is 5, all in `sigha-formats`
/// (`html.rs` and `epub.rs`), and `indexing_slicing` is 1, in
/// `sigha-base/src/font_cache.rs`. Those are the sites the cap has been hiding; a
/// pin records them so the patch that removes one lowers it and the patch that
/// adds one fails by name.
const LINT_PINS: [(&str, &[&str], Option<usize>); 4] = [
    ("clippy::unwrap_used", DENIED_IN, Some(0)),
    ("clippy::expect_used", DENIED_IN, Some(6)),
    ("clippy::panic", DENIED_IN, Some(0)),
    // `indexing_slicing` was 1, in `sigha-base/src/font_cache.rs`. That site is
    // gone with the reader it indexed, so the pin follows it down: the rule is
    // that a pin is lowered in the commit that removes the site, and a stale pin
    // fails the same step a regression does.
    ("clippy::indexing_slicing", DENIED_IN, Some(0)),
];

/// The sites a lint's pin is answerable for: that lint, in a crate that denies
/// it. Pulled out of the step so the attribution is testable on its own - the
/// defect this closes was not a wrong number but a list that named three of the
/// five crates whose `lib.rs` denies the lint, and a number cannot show that.
fn blamed_sites<'a>(
    sites: &'a [(String, u64, String, String)],
    lint: &str,
    denied_in: &[&str],
) -> Vec<&'a (String, u64, String, String)> {
    sites
        .iter()
        .filter(|s| s.2 == lint && denied_in.iter().any(|p| s.0.starts_with(p)))
        .collect()
}

/// The ratchet rule, in one place so that it can be tested: a count above the
/// pin is a regression, and a count below it is a pin that nobody lowered. Both
/// fail, and the messages say which one happened, because the two call for
/// opposite work.
fn pin_check(count: usize, pin: usize) -> Result<(), String> {
    if count > pin {
        return Err(format!(
            "{count} clippy sites against a pin of {pin}: the tree got worse, and raising the pin is not the fix"
        ));
    }
    if count < pin {
        return Err(format!(
            "{count} clippy sites against a pin of {pin}: the pin is stale, so lower CLIPPY_PIN to {count} in the commit that removed the sites"
        ));
    }
    Ok(())
}

/// Step 5b: the workspace's clippy count, measured the same way step 5 measures
/// rustc's warnings - from a directory named after the tree, so the run cannot
/// report a cache - and compared with CLIPPY_PIN in both directions.
fn clippy_step(tree: &str) -> i32 {
    // A count is only a count if the tool that produces it is there. A missing
    // component used to arrive as "cargo clippy failed", which reads as a tree
    // full of errors and sent the reader to the code; it is a missing tool, and
    // this says so before anything is compiled.
    match std::process::Command::new("cargo").args(["clippy", "--version"]).output() {
        Ok(o) if o.status.success() => {}
        Ok(o) => {
            eprintln!(
                "xtask gates: clippy is not installed for this toolchain, so step 5b has nothing to measure: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
            return 1;
        }
        Err(e) => {
            eprintln!("xtask gates: could not run cargo to ask clippy for its version: {e}");
            return 1;
        }
    }
    let dir = record_path()
        .parent()
        .map(|p| p.join(format!("clippy-{tree}")))
        .unwrap_or_else(|| PathBuf::from(format!("clippy-{tree}")));
    // --cap-lints warn, so that one deny-level site does not stop the
    // measurement at the first crate that has one. A count that covers only the
    // crates that happen to compile moves for reasons that have nothing to do
    // with the code.
    let out = match std::process::Command::new("cargo")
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
        .env("CARGO_TARGET_DIR", &dir)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask gates: could not run cargo clippy: {e}");
            return 1;
        }
    };
    if !out.status.success() {
        // The step knows the count is not a measurement; what it did not say was
        // why. cargo's own errors are on stderr, and a step that fails without
        // them reads as a mystery in the log: print the first twenty lines, then
        // the exit code.
        eprintln!("xtask gates: cargo clippy failed, so the count is not a measurement");
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        for line in stderr.lines().take(20) {
            eprintln!("xtask gates: clippy: {line}");
        }
        let shown = stderr.lines().count().min(20);
        if stderr.lines().count() > shown {
            eprintln!(
                "xtask gates: clippy: ({} more lines not shown)",
                stderr.lines().count() - shown
            );
        }
        return out.status.code().unwrap_or(1);
    }
    // Diagnostics are JSON on stdout. cargo's own progress lines are on stderr
    // and are not diagnostics, so they are not read.
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let sites = crate::clippy_sites::collect(&text, &[]);
    println!(
        "xtask gates: [5b] {} clippy sites, pinned at {CLIPPY_PIN}",
        sites.len()
    );
    // Per lint before the total, over the crates that deny it. A total that
    // holds still while one lint rises and another falls is the case these pins
    // exist for, and the message has to name the lint that moved rather than the
    // workspace.
    // Every failing number is printed, not just the first: a step that stops at
    // the first one hides the rest behind it, which is how the workspace total
    // moved 37 sites while the step was failing on a single dead method.
    let mut failures = 0usize;
    for (lint, denied_in, pin) in LINT_PINS {
        let blamed = blamed_sites(&sites, lint, denied_in);
        let count = blamed.len();
        let Some(pin) = pin else {
            eprintln!(
                "xtask gates: [5b] {lint}: {count} sites measured in the crates that deny it, and LINT_PINS holds no number yet; write Some({count}) there"
            );
            return 1;
        };
        if let Err(msg) = pin_check(count, pin) {
            for (file, line, _, body) in blamed.iter().take(10) {
                eprintln!("xtask gates: clippy: {body} at {file}:{line} ({lint})");
            }
            eprintln!("xtask gates: [5b] {lint}: {msg}");
            failures += 1;
        }
    }
    // Exemptions after the sites and before the total. An allow is the one thing a
    // count of sites cannot see, so it gets its own number and its own message.
    let (allows, unreadable) = allow_attributes();
    let mut module_lines: Vec<(String, usize)> =
        allows.iter().filter(|a| a.2).map(|a| (a.0.clone(), a.1)).collect();
    module_lines.sort();
    module_lines.dedup();
    let in_test = allows.iter().filter(|a| a.3).count();
    println!(
        "xtask gates: [5b] {} module-level allow attributes, {} (file, lint) allow pairs: {} in test modules, {} in production code, {} paths unreadable",
        module_lines.len(),
        allows.len(),
        in_test,
        allows.len() - in_test,
        unreadable.len()
    );
    // A directory or file this scan could not open is a gap in the count, not a
    // crate with no exemptions: the two printed the same number before this, and
    // a renamed crate would have read as a clean one. The count is pinned so that
    // zero is a measurement and one is a named gap rather than a reader's
    // inference. A genuinely absent directory is legitimate, and it is the pin
    // that says so - lowered in a commit that states why, not silently absorbed.
    if unreadable.len() != UNREADABLE_PIN {
        for path in unreadable.iter().take(10) {
            eprintln!("xtask gates: [5b] could not read {path}");
        }
        eprintln!(
            "xtask gates: [5b] {} paths could not be read against a pin of {UNREADABLE_PIN}: an unreadable path is a gap in the exemption count, not a crate without exemptions",
            unreadable.len()
        );
        return 1;
    }
    // [5c] The source-shape laws over the same tree, each printing the number of
    // sites it checked and the number that are not in its list: a narrowing cast
    // in a write path, and a catch-all arm that answers Ok/None for a shape it
    // does not handle. The list is the baseline, so a site that appears and a
    // site the tree no longer has are the same failure - a deleted file cannot
    // shrink the law by leaving its entry behind.
    let laws_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let laws = crate::laws::check(&laws_root);
    if !crate::laws::report(&laws) {
        return 1;
    }
    // [5b] The pin is a number in one place; a document that restates it is a
    // number nothing re-runs, and the prose is the copy people read. This scan
    // fails on a tracked Markdown line that states a clippy count of its own.
    let docs_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match crate::clippy_sites::doc_pin_sites(&docs_root, CLIPPY_PIN) {
        Ok(sites) if sites.is_empty() => {}
        Ok(sites) => {
            for (file, line, n) in sites.iter().take(20) {
                eprintln!("xtask gates: doc: {file}:{line} states a clippy count of {n}, and the pin is {CLIPPY_PIN}");
            }
            eprintln!(
                "xtask gates: {} document lines state a clippy count of their own; point them at CLIPPY_PIN instead",
                sites.len()
            );
            return 1;
        }
        Err(e) => {
            eprintln!("xtask gates: could not scan the documents for a restated clippy count: {e}");
            return 1;
        }
    }
    match pin_check(sites.len(), CLIPPY_PIN) {
        Ok(()) if failures == 0 => 0,
        Ok(()) => 1,
        Err(msg) => {
            for (file, line, lint, body) in sites.iter().take(20) {
                eprintln!("xtask gates: clippy: {body} at {file}:{line} ({lint})");
            }
            eprintln!("xtask gates: {msg}");
            1
        }
    }
}

/// The distinct (location, message) pairs in cargo's JSON diagnostic stream,
/// together with the packages that stream reported compiling. The second list is
/// what makes the first a measurement: a change to cargo's output format leaves
/// the first empty, and an empty list would otherwise equal a pin of zero and
/// read as a clean tree.
fn warning_stream(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut packages: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let Ok(v) = crate::json::parse(line) else { continue };
        match v.get("reason").and_then(|r| r.as_str()) {
            Some("compiler-artifact") => {
                if let Some(p) = v.get("package_id").and_then(|p| p.as_str()) {
                    packages.push(p.to_string());
                }
            }
            Some("compiler-message") => {
                let Some(msg) = v.get("message") else { continue };
                if msg.get("level").and_then(|l| l.as_str()) != Some("warning") {
                    continue;
                }
                let text = msg.get("message").and_then(|m| m.as_str()).unwrap_or("");
                // "`sigha` (lib) generated 1 warning" summarises warnings
                // already counted, so it is not one of them.
                if text.contains("generated ") {
                    continue;
                }
                let loc = msg
                    .get("spans")
                    .and_then(|s| s.as_arr())
                    .and_then(|a| a.first())
                    .map(|sp| {
                        let file = sp.get("file_name").and_then(|f| f.as_str()).unwrap_or("?");
                        let line = sp.get("line_start").and_then(|l| l.as_f64()).unwrap_or(0.0);
                        let col = sp.get("column_start").and_then(|c| c.as_f64()).unwrap_or(0.0);
                        format!("{file}:{}:{}", line as u64, col as u64)
                    })
                    .unwrap_or_else(|| "?".to_string());
                out.push((loc, text.trim().to_string()));
            }
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    packages.sort();
    packages.dedup();
    (out, packages)
}

#[cfg(test)]
mod warning_count_tests {
    use super::warning_stream;

    const STREAM: &str = concat!(
        "{\"reason\":\"compiler-artifact\",\"package_id\":\"sigha 0.1.0\"}\n",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"unused import `std::fmt`\",\"spans\":[{\"file_name\":\"src/a.rs\",\"line_start\":12,\"column_start\":5}]}}\n",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"unused import `std::fmt`\",\"spans\":[{\"file_name\":\"src/a.rs\",\"line_start\":12,\"column_start\":5}]}}\n",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"`sigha` (lib) generated 1 warning\",\"spans\":[]}}\n",
        "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"dead code\",\"spans\":[{\"file_name\":\"src/b.rs\",\"line_start\":3,\"column_start\":1}]}}\n",
    );

    #[test]
    fn a_warning_that_fires_twice_is_counted_once() {
        let (tuples, packages) = warning_stream(STREAM);
        assert_eq!(tuples.len(), 2, "the same warning in two targets is one warning");
        assert_eq!(packages.len(), 1, "the stream named the package it compiled");
    }

    #[test]
    fn a_summary_line_is_not_a_warning() {
        let (tuples, _) = warning_stream(STREAM);
        assert!(
            !tuples.iter().any(|(_, m)| m.contains("generated ")),
            "a per-crate summary counts warnings already counted"
        );
    }

    #[test]
    fn the_location_is_part_of_the_identity() {
        let stream = concat!(
            "{\"reason\":\"compiler-artifact\",\"package_id\":\"sigha 0.1.0\"}\n",
            "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"unused import\",\"spans\":[{\"file_name\":\"src/a.rs\",\"line_start\":12,\"column_start\":5}]}}\n",
            "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"unused import\",\"spans\":[{\"file_name\":\"src/b.rs\",\"line_start\":12,\"column_start\":5}]}}\n",
        );
        let (tuples, _) = warning_stream(stream);
        assert_eq!(tuples.len(), 2, "the same message at two locations is two warnings");
    }

    #[test]
    fn an_empty_range_is_allowed_and_named() {
        assert_eq!(
            super::trailer_verdict(crate::git_identity::EMPTY_RANGE),
            0,
            "a fresh clone with nothing ahead of main is an allowed state"
        );
        assert_eq!(super::trailer_verdict(1), 1, "a missing trailer is still a failure");
        assert_eq!(super::trailer_verdict(0), 0, "a checked range passes");
    }

    #[test]
    fn a_stream_that_named_no_package_is_not_a_measurement() {
        assert!(
            super::warning_measurement(0).is_err(),
            "zero packages means the parse saw nothing, not that the tree is clean"
        );
        assert!(super::warning_measurement(7).is_ok(), "seven packages is a measurement");
    }

    #[test]
    fn a_stream_in_another_format_names_no_package() {
        // cargo's human format: every line of it is skipped, so the count is zero
        // and the step has to treat that as a broken instrument, not a clean tree.
        let (tuples, packages) = warning_stream("warning: unused import\n  --> src/a.rs:12:5\n");
        assert!(tuples.is_empty(), "a line that is not JSON is not a diagnostic here");
        assert!(packages.is_empty(), "nothing was compiled as far as this parse can see");
    }

    #[test]
    fn a_sweep_the_root_crate_does_not_have_is_named() {
        // `raster_bands` is a test of `lawha`, and naming it as a sweep ran it as
        // a target of `sigha` and failed the step on a message that reads like a
        // broken corpus. The step has to say which name it could not find.
        let targets = vec!["decoder_sweep".to_string(), "tiff_corpus_pin".to_string()];
        assert!(
            super::sweeps_missing_from(&targets).is_empty(),
            "every sweep is a target of the root crate here, so there is nothing to report"
        );
        assert_eq!(
            super::sweeps_missing_from(&targets[1..]),
            vec!["decoder_sweep".to_string()],
            "a sweep with no target in this tree is named, not run as a cargo error"
        );
        assert_eq!(
            super::sweeps_missing_from(&[]),
            vec!["decoder_sweep".to_string()],
            "a tree with no test targets has no sweeps either"
        );
    }
}

/// The tree the gate is being run against. A step's result is only reusable on
/// the tree that produced it, so the tree is the key every record is filed
/// under. When git cannot answer, the key is a literal no real tree equals,
/// which makes every record miss rather than match the wrong one.
fn gate_tree() -> String {
    let committed = match std::process::Command::new("git")
        .args(["rev-parse", "HEAD^{tree}"])
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => return "unknown-tree".to_string(),
    };
    // `HEAD^{tree}` alone was the key, and it cannot see an edit that was not
    // committed: a tree with three files changed read as the tree that had
    // passed, every step said "recorded ok", and the gate printed green over
    // code it had never run. What the working tree changed is hashed into the
    // key, so a dirty run files its results where no clean run will look and a
    // clean run is the only one that can reuse a record.
    let dirty = match std::process::Command::new("git").args(["status", "--porcelain"]).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => return format!("{committed}-unknown-dirt"),
    };
    if dirty.trim().is_empty() {
        return tree_key(&committed, "", "");
    }
    let diff = std::process::Command::new("git")
        .args(["diff", "HEAD"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    tree_key(&committed, &dirty, &diff)
}

/// The key itself, with git taken out of it so that what it does can be read
/// and tested: a clean tree is its own key, and any change in the working tree
/// moves the key somewhere no clean run will look.
fn tree_key(committed: &str, dirty: &str, diff: &str) -> String {
    if dirty.trim().is_empty() {
        return committed.to_string();
    }
    // FNV-1a, not a cryptographic hash: this key only decides whether a local
    // record may be reused, and a collision would have to be found on purpose.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in dirty.bytes().chain(diff.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{committed}-dirty-{h:016x}")
}

/// Where the results are recorded as they happen: under the cargo target
/// directory, so the file is never committed and never mistaken for a source.
fn record_path() -> PathBuf {
    let root = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("target"));
    root.join("xtask-gates.log")
}

/// The seconds a step took when it was recorded as passing on this tree, or
/// `None` when it has no passing record here.
fn recorded(tree: &str, key: &str) -> Option<u64> {
    let text = std::fs::read_to_string(record_path()).ok()?;
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() == 4 && fields[0] == tree && fields[1] == key && fields[2] == "ok" {
            return fields[3].parse().ok();
        }
    }
    None
}

/// One line per step, appended by the step itself as its last act.
fn record(tree: &str, key: &str, ok: bool, secs: u64) {
    let path = record_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            file,
            "{tree}\t{key}\t{}\t{secs}",
            if ok { "ok" } else { "failed" }
        );
    }
}

/// The steps the landing path runs. Everything else still runs, on the pushed
/// commit, in CI: the suite, ra-real, the clippy count, the fuzz sweep and the
/// corpus sweeps are jobs there, and they are required checks on the pull
/// request. The reason is a wall clock, not a judgement: the suite alone is 76 s
/// on the one-core gate box, and a landing that waits for it cannot be under a
/// minute. `SIGHA_GATE_LANDING=1` is the switch that narrows the gate; unset it
/// and the gate is the full nine steps again, which is what a handover or a
/// release runs.
fn landing_path() -> bool {
    std::env::var("SIGHA_GATE_LANDING").map(|v| v == "1").unwrap_or(false)
}

/// Steps that stay on the landing path when `landing_path()` is set: 1 the
/// build, 4 the harness checks. Both are cheap and both catch a tree that does
/// not compile or a harness that disagrees with itself, which is what a push
/// needs before it goes out.
fn on_landing_path(number: usize) -> bool {
    matches!(number, 1 | 4)
}

/// The command that ran the suite, when the caller says this invocation is not the one
/// to run it: `SIGHA_GATE_NO_SUITE`.
///
/// The suite is the largest single thing the gate does, and the job that has a faster
/// runner should be the one to run it. `cargo nextest run` schedules every test rather
/// than every test binary, and measured on 2026-12-11 over the same 1536 tests the
/// difference is 63 s against 29 s on four cores and 157 s against 119 s on one - the
/// one-core number is doctest binaries the workspace compiles and runs nothing in, so
/// the job that skips them runs `cargo test --doc` beside nextest.
///
/// The value is the command, not a flag. A skip that names nothing is a green nobody
/// can check, and this gate has already reported green over code it never ran once
/// (`gate_tree`). A bare `1` is refused for that reason, and the name it is given is
/// printed in the gate's own log rather than being known only to the caller.
fn suite_runner(value: Option<&str>) -> Result<Option<String>, String> {
    match value {
        None => Ok(None),
        Some(v) => {
            let v = v.trim();
            if v.is_empty() || v == "1" || v == "true" {
                return Err(
                    "SIGHA_GATE_NO_SUITE must name the command that ran the suite, not a flag: a skip that names nothing is a green nobody can check"
                        .to_string(),
                );
            }
            Ok(Some(v.to_string()))
        }
    }
}

#[cfg(test)]
mod suite_runner_tests {
    use super::suite_runner;

    #[test]
    fn unset_means_this_run_runs_the_suite() {
        assert_eq!(suite_runner(None), Ok(None));
    }

    #[test]
    fn a_named_command_is_carried_into_the_log() {
        let got = suite_runner(Some("cargo nextest run --workspace"));
        assert_eq!(got, Ok(Some("cargo nextest run --workspace".to_string())));
    }

    #[test]
    fn a_bare_flag_is_refused_because_it_names_nothing() {
        for value in ["", "  ", "1", "true"] {
            let got = suite_runner(Some(value));
            assert!(got.is_err(), "{value:?} was accepted as a reason to skip the suite");
        }
    }
}

/// A numbered step that records its own result. The record is written here,
/// inside the step, rather than by whoever called it, so a run cut off between
/// two steps keeps the result of the step that finished.
struct Step<'a> {
    number: usize,
    label: &'a str,
    tree: &'a str,
}

impl Step<'_> {
    fn run(&self, body: impl FnOnce() -> i32) -> i32 {
        if landing_path() && !on_landing_path(self.number) {
            println!(
                "xtask gates: [{}/{}] {}: not on the landing path (SIGHA_GATE_LANDING=1); CI runs it on the pushed commit",
                self.number, STEP_COUNT, self.label
            );
            return 0;
        }
        let key = self.number.to_string();
        if let Some(secs) = recorded(self.tree, &key) {
            println!(
                "xtask gates: [{}/{}] {}: recorded ok on this tree in {}s, not run again",
                self.number, STEP_COUNT, self.label, secs
            );
            return 0;
        }
        println!("xtask gates: [{}/{}] {}", self.number, STEP_COUNT, self.label);
        let start = Instant::now();
        let code = body();
        let secs = start.elapsed().as_secs();
        record(self.tree, &key, code == 0, secs);
        if code != 0 {
            eprintln!(
                "xtask gates: step {} of {} failed: {} ({}s)",
                self.number, STEP_COUNT, self.label, secs
            );
        }
        code
    }
}

/// Run one cargo subcommand as a step, returning its exit code.
/// Run a shard, keep its output, and count the tests it reported passing.
///
/// The count is the point: the exit code says the tests that ran passed, and
/// says nothing about whether any ran.
fn cargo_step_counting(args: &[&str]) -> (i32, usize) {
    use std::io::Write;
    let out = match std::process::Command::new("cargo").args(args).output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask gates: could not run cargo {}: {e}", args.join(" "));
            return (1, 0);
        }
    };
    let _ = std::io::stdout().write_all(&out.stdout);
    let _ = std::io::stderr().write_all(&out.stderr);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // One parser for cargo's result lines, already tested in `verify`: the
    // count is only worth having if it agrees with the one the report prints.
    let passed = crate::verify::counts(&text).0;
    let code = if out.status.success() { 0 } else { out.status.code().unwrap_or(1) };
    (code, passed)
}

fn cargo_step(args: &[&str]) -> i32 {
    match std::process::Command::new("cargo").args(args).status() {
        Ok(s) if s.success() => 0,
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("xtask gates: could not run cargo {}: {e}", args.join(" "));
            1
        }
    }
}


/// Step 5: the workspace's warning count, measured from an empty directory named
/// after the tree, and compared with the pin.
/// Whether the warning count is a measurement. A count of zero warnings means
/// nothing unless the same stream named the packages it was reading: a change to
/// cargo's output format used to leave the count at zero, which equals the pin,
/// so the step was green having parsed nothing at all.
fn warning_measurement(packages: usize) -> Result<(), String> {
    if packages == 0 {
        return Err(
            "the diagnostic stream named no package, so the warning count is not a measurement: \
             cargo's output format changed or the parse is broken"
                .to_string(),
        );
    }
    Ok(())
}

/// What the gate does with the trailer check's exit code. A range with no commits
/// in it verified nothing, which on a fresh clone is the honest state and is
/// allowed - but it is named in the summary, because a green that means "checked
/// nothing" and a green that means "checked thirty-four commits" must not look
/// alike in the log.
fn trailer_verdict(code: i32) -> i32 {
    if code == crate::git_identity::EMPTY_RANGE {
        println!(
            "xtask gates: [8/8] nothing ahead of main: 0 commits checked, the step verified nothing"
        );
        return 0;
    }
    code
}

fn warning_step(tree: &str) -> i32 {
    let dir = record_path()
        .parent()
        .map(|p| p.join(format!("warn-{tree}")))
        .unwrap_or_else(|| PathBuf::from(format!("warn-{tree}")));
    let out = match std::process::Command::new("cargo")
        .args(["check", "--offline", "--all-targets", "--message-format=json"])
        .env("CARGO_TARGET_DIR", &dir)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask gates: could not run cargo check: {e}");
            return 1;
        }
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        eprintln!("xtask gates: cargo check failed, so the warning count is not a measurement");
        return out.status.code().unwrap_or(1);
    }
    let (tuples, packages) = warning_stream(&text);
    println!(
        "xtask gates: [5/5] {} distinct warnings across {} packages compiled, pinned at {WARNING_PIN}",
        tuples.len(),
        packages.len()
    );
    // A count of zero warnings means nothing unless the parse also saw the
    // packages it was reading. A change to cargo's output format used to leave
    // the count at zero, which equals the pin, so the step was green having
    // parsed nothing at all.
    if let Err(msg) = warning_measurement(packages.len()) {
        eprintln!("xtask gates: [5/5] {msg}");
        return 1;
    }
    if tuples.len() > WARNING_PIN {
        for (loc, msg) in tuples.iter().take(20) {
            eprintln!("xtask gates: warning: {msg} at {loc}");
        }
        eprintln!(
            "xtask gates: {} warnings against a pin of {WARNING_PIN}; the count may only go down",
            tuples.len()
        );
        return 1;
    }
    0
}

/// The fuzz harness can still see a crash.
///
/// Three planted targets, run through the same child path the sweep uses: one
/// that panics on a pattern, one that never returns on a pattern, and one that
/// cannot break. The first two must be found, saved as a reproducer named by
/// their own sha256 and replayed to the same class; the third must report
/// nothing. Any of the three failing fails the step, which is why the tool exits
/// non-zero rather than printing a verdict.
///
/// This is what caught the replay that waited on a hung child with no deadline:
/// the harness had been reporting on breaks it could not have seen.
fn canary_step() -> i32 {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let sibling = exe_dir
        .as_ref()
        .map(|d| d.join("sigha-fuzz"))
        .filter(|p| p.is_file());
    let out = std::env::temp_dir().join("sigha-fuzz-canary");
    let mut command = match &sibling {
        Some(path) => std::process::Command::new(path),
        None => {
            let mut c = std::process::Command::new("cargo");
            c.args(["run", "--quiet", "--offline", "-p", "sigha-fuzz", "--"]);
            c
        }
    };
    command
        .arg("canary")
        .arg("--timeout-ms")
        .arg("400")
        .arg("--batch")
        .arg("500")
        .arg("--out")
        .arg(&out);
    match command.status() {
        Ok(s) if s.success() => 0,
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("xtask gates: the fuzz harness canary could not run: {e}");
            1
        }
    }
}

/// Step 6: every reader that takes a file from a person, fed files that lie.
///
/// The binary exits non-zero when any reader crashed or any crash ever found
/// stopped replaying, and it proves its own detector fires before it reports a
/// clean run. Its cases are fixed, so the gate takes the same work on every
/// machine; `fuzz --deep` is the longer hunt for a person with the time.
///
/// It starts with the canary, for the same reason that binary proves its own
/// detector: a clean sweep means nothing if the harness can no longer see a
/// crash. The canary is a mode of `sigha-fuzz`, not a test case, so `cargo test`
/// never runs it and the gate has to.
fn fuzz_step() -> i32 {
    let code = canary_step();
    if code != 0 {
        return code;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let sibling = exe_dir
        .as_ref()
        .map(|d| d.join("fuzz"))
        .filter(|p| p.is_file());
    let mut command = match &sibling {
        Some(path) => std::process::Command::new(path),
        None => {
            let mut c = std::process::Command::new("cargo");
            c.args(["run", "--offline", "-p", "harness", "--bin", "fuzz"]);
            c
        }
    };
    match command.status() {
        Ok(s) if s.success() => 0,
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("xtask gates: the fuzz sweep could not run: {e}");
            1
        }
    }
}

/// The packages step 2 runs, one shard each, in the order the workspace lists
/// them. A shard that is recorded ok on this tree is not run again, so the
/// suite can be assembled across invocations when one invocation cannot hold
/// it: the log is the record of what actually ran, and a shard with no record
/// is not assumed to have passed.
///
/// A crate that joins the workspace joins this list in the same commit that
/// adds it. A member missing here still builds, still passes review, and its
/// tests never run in the gate at all: that has already happened four times in
/// this tree, and each one was found after a merge rather than by CI.
const TEST_SHARDS: [&str; 23] = [
    "sigha",
    "sigha-base",
    "sigha-codecs",
    "sigha-formats",
    "sigha-net",
    "sigha-ipc",
    "sigha-cli",
    "sigha-ocr",
    "sigha-fuzz",
    "xtask",
    "burhan",
    "sigha-limits",
    "harness",
    "sigha-inflate",
    "sigha-matrix-check",
    "lawha",
    "sigha-raster",
    "sigha-kinds",
    "sigha-squashfs",
    "sigha-text",
    "sigha-scene",
    "sigha-draw",
    // The crate the guard instrument lives in. It holds no `#[test]` yet, so its
    // shard compiles it and runs nothing: that is a crate with no tests, not a
    // shard that is empty by mistake.
    "sigha-guardmax",
];

/// The fewest tests each shard may report passing, measured on this tree.
///
/// A shard that runs nothing used to be a green shard: `cargo test` exits zero
/// when a package has no tests, when every test is filtered out, and when a
/// binary runs none. That is the same shape as a law whose collector stopped
/// matching - the guard reports on a set it can no longer see. A crate with no
/// tests says so here, with the reason, and every other shard has the number it
/// actually ran.
///
/// Measured on 1195481 with `cargo test --offline -p <package>` and, for the
/// root crate, `--lib` and one run per target. A test target of the root crate
/// that is not named here runs at least one test on this tree, which is why one
/// is the floor for those: all forty-seven of them are above zero today.
const TEST_FLOOR: &[(&str, usize, &str)] = &[
    ("sigha --lib", 403, ""),
    ("sigha-base", 37, ""),
    ("sigha-cli", 14, ""),
    ("sigha-codecs", 175, ""),
    ("sigha-draw", 65, ""),
    ("sigha-formats", 125, ""),
    ("sigha-fuzz", 0, "a crate of fuzz targets with no `#[test]`: step 6 runs it, step 2 does not"),
    ("sigha-guardmax", 0, "the guard instrument; it holds no `#[test]` yet"),
    ("sigha-inflate", 15, ""),
    ("sigha-ipc", 62, ""),
    ("sigha-kinds", 0, "a table crate with no behaviour of its own to test"),
    ("sigha-matrix-check", 2, ""),
    ("sigha-net", 8, ""),
    ("sigha-ocr", 4, ""),
    ("sigha-raster", 12, ""),
    ("sigha-scene", 86, ""),
    ("sigha-squashfs", 10, ""),
    ("sigha-text", 43, ""),
    ("burhan", 10, ""),
    ("harness", 21, ""),
    ("lawha", 258, ""),
    ("xtask", 35, ""),
];

fn test_floor(shard: &str) -> (usize, &'static str) {
    match TEST_FLOOR.iter().find(|(n, _, _)| *n == shard) {
        Some((_, floor, why)) => (*floor, why),
        // A target of the root crate: every one of them runs at least one test
        // on this tree, and a new one that runs none is a file that holds no
        // test, which is what the target enumeration is supposed to refuse.
        None => (1, ""),
    }
}

/// The corpus sweeps, measured rather than guessed: every test executable in
/// `target/debug/deps` was run on one core with a 15 s cap, and two hit it
/// (decoder_sweep and raster_bands, both at the cap; the next slowest,
/// tiff_corpus_pin, finished in 10.6 s). Two other slow things turned up in the
/// same sweep and are NOT here, because neither is a test target: image_pareto
/// is an example and fileconv is a binary, so neither is run by `cargo test`,
/// and putting them in this step would have been a step that tested nothing.
///
/// Only the root crate's sweeps are here, because only the root crate is
/// sharded by target: a name in this list is pulled out of step 2's shards and
/// run on its own. `raster_bands` is a test of `lawha`, and `lawha` runs as one
/// whole-package shard that this step cannot take a target out of. Naming it
/// here ran it as a target of `sigha` and the step failed on "no test target
/// named `raster_bands` in `sigha` package" - a step pointed at the wrong crate
/// reads as a broken corpus, not as a step aimed at the wrong package. Measured
/// on run 48684710243: `lawha`'s whole shard, all seven of its test binaries,
/// took 12.6 s, so nothing is left unmeasured by dropping it.
///
/// The sweep keeps a step of its own so it cannot hold every other shard behind
/// it, and it stays in the gate: a decoder change that regresses a corpus is
/// exactly what it exists to catch, and a gate that is fast because it stopped
/// looking is worse than a queue.
const SWEEPS: [&str; 1] = ["decoder_sweep"];

// The root crate's test targets, read out of the tree on every run.
//
// Read rather than listed, because a hand-written list is a control that
// cannot fail: a test file it does not name simply never runs and nobody
// finds out. Every `.rs` file at the top of `tests/` is a target and a
// directory there is not. A crate that declares a test target with its own
// path in Cargo.toml would walk past this enumeration, so that is refused by
// name rather than silently missed.

/// Whether a file in `tests/` is a target of its own: it holds a `#[test]` (in
/// any spelling, with or without the attribute path) or a `fn main`.
fn holds_a_test_or_a_main(text: &str) -> bool {
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with("fn main(") || line.starts_with("pub fn main(") {
            return true;
        }
        if let Some(rest) = line.strip_prefix("#[") {
            let attr = rest.split(']').next().unwrap_or("");
            let attr = attr.trim();
            if attr == "test"
                || attr == "tokio::test"
                || attr.ends_with("::test")
                || attr.starts_with("test(")
                || attr.starts_with("tokio::test(")
            {
                return true;
            }
        }
    }
    false
}

fn root_test_targets() -> Result<Vec<String>, String> {
    let manifest = std::fs::read_to_string("Cargo.toml").map_err(|e| format!("Cargo.toml: {e}"))?;
    if manifest.contains("[[test]]") {
        return Err(
            "Cargo.toml declares a [[test]] target with a path of its own, which reading \
             tests/ cannot see; teach root_test_targets about it before the gate can claim \
             to run every test target"
                .to_string(),
        );
    }
    // A file in `tests/` is a test target only if it holds a test or a `main`.
    // Cargo makes every `.rs` beside them a target of its own, and a helper
    // that holds neither compiles to nothing and is reported as a shard that
    // failed, which reads as a break in the code when it is a file that was
    // never a target. A helper belongs under `tests/common/`, where cargo does
    // not look, and a helper left beside the tests is named here instead.
    let mut names: Vec<String> = Vec::new();
    let mut helpers: Vec<String> = Vec::new();
    for entry in std::fs::read_dir("tests")
        .map_err(|e| format!("tests/: {e}"))?
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() || path.extension().map(|e| e != "rs").unwrap_or(true) {
            continue;
        }
        let stem = match path.file_stem() {
            Some(stem) => stem.to_string_lossy().to_string(),
            None => continue,
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if holds_a_test_or_a_main(&text) {
            names.push(stem);
        } else {
            helpers.push(stem);
        }
    }
    if !helpers.is_empty() {
        println!(
            "xtask gates: tests/ holds {} file(s) with no test and no `main`, so they are not \
             shards: {}",
            helpers.len(),
            helpers.join(", ")
        );
    }
    names.sort();
    if names.is_empty() {
        return Err("tests/ holds no test target, which cannot be right for this crate".to_string());
    }
    Ok(names)
}

/// Step 2, in shards, recorded as `2.N` in the same log and skipped when that
/// key already has a passing record on this tree.
///
/// One shard per package, except the root crate, which is one shard per test
/// target. Its whole suite does not finish inside a command window on one core,
/// and a shard that cannot finish records nothing, so every run starts it again
/// and the gate never completes. Per target, the worst shard is the slowest
/// single binary instead of the sum of forty.
fn test_step(tree: &str) -> i32 {
    let mut shards: Vec<(String, Vec<String>)> = Vec::new();
    for package in TEST_SHARDS {
        if package != "sigha" {
            shards.push((
                package.to_string(),
                vec!["test".into(), "--offline".into(), "-p".into(), package.to_string()],
            ));
            continue;
        }
        shards.push((
            "sigha --lib".to_string(),
            vec!["test".into(), "--offline".into(), "-p".into(), "sigha".into(), "--lib".into()],
        ));
        let targets = match root_test_targets() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("xtask gates: test targets: {e}");
                return 1;
            }
        };
        for target in targets {
            if SWEEPS.contains(&target.as_str()) {
                continue;
            }
            shards.push((
                format!("sigha --test {target}"),
                vec![
                    "test".into(),
                    "--offline".into(),
                    "-p".into(),
                    "sigha".into(),
                    "--test".into(),
                    target,
                ],
            ));
        }
    }
    let total = shards.len();
    let mut ran = 0;
    for (i, (shard, args)) in shards.iter().enumerate() {
        let key = format!("2.{}", i + 1);
        let label = format!("shard {}/{total} {shard}", i + 1);
        if let Some(secs) = recorded(tree, &key) {
            println!("xtask gates: [2/{STEP_COUNT}] {label}: recorded ok in {secs}s, not run again");
            continue;
        }
        println!("xtask gates: [2/{STEP_COUNT}] {label}: cargo {}", args.join(" "));
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let start = Instant::now();
        let (code, passed) = cargo_step_counting(&refs);
        let secs = start.elapsed().as_secs();
        record(tree, &key, code == 0, secs);
        if code != 0 {
            eprintln!("xtask gates: shard failed: {label} ({secs}s)");
            return code;
        }
        let (floor, why) = test_floor(shard);
        if passed < floor {
            eprintln!(
                "xtask gates: shard {shard}: {passed} tests passed, below its floor of {floor}{}",
                if why.is_empty() { String::new() } else { format!(" ({why})") }
            );
            eprintln!("xtask gates: a shard that runs nothing is a shard that proves nothing");
            return 1;
        }
        println!("xtask gates: [2/{STEP_COUNT}] {label}: {passed} tests passed, floor {floor}");
        ran += 1;
    }
    println!("xtask gates: step 2 complete: {total} shards, {ran} run in this invocation");
    0
}

/// The sweeps this tree does not have a target for.
///
/// A sweep is pulled out of the root crate's shards by name, so a name that is
/// not a target of the root crate is a step that runs nothing. Reading the
/// targets out of the tree is what makes that fail here, naming the sweep and
/// the reason, instead of as a cargo error that reads like a broken corpus.
fn sweeps_missing_from(targets: &[String]) -> Vec<String> {
    SWEEPS
        .iter()
        .filter(|name| !targets.iter().any(|t| t == *name))
        .map(|name| name.to_string())
        .collect()
}

/// Step 9: the corpus sweeps, each recorded as `9.N`.
fn sweep_step(tree: &str) -> i32 {
    let targets = match root_test_targets() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("xtask gates: sweep targets: {e}");
            return 1;
        }
    };
    let missing = sweeps_missing_from(&targets);
    if !missing.is_empty() {
        eprintln!(
            "xtask gates: {} is not a test target of the root crate, so this step would run \
             nothing. A sweep that belongs to another package runs in that package's own shard \
             in step 2, and a name that is in neither place is a step that tests nothing.",
            missing.join(", ")
        );
        return 1;
    }
    let mut ran = 0;
    for (i, name) in SWEEPS.iter().enumerate() {
        let key = format!("9.{}", i + 1);
        let label = format!("sweep {}/{} {name}", i + 1, SWEEPS.len());
        if let Some(secs) = recorded(tree, &key) {
            println!("xtask gates: [9/{STEP_COUNT}] {label}: recorded ok in {secs}s, not run again");
            continue;
        }
        println!(
            "xtask gates: [9/{STEP_COUNT}] {label}: cargo test --offline -p sigha --test {name}"
        );
        let start = Instant::now();
        let code = cargo_step(&["test", "--offline", "-p", "sigha", "--test", name]);
        let secs = start.elapsed().as_secs();
        record(tree, &key, code == 0, secs);
        if code != 0 {
            eprintln!("xtask gates: sweep failed: {label} ({secs}s)");
            return code;
        }
        ran += 1;
    }
    println!(
        "xtask gates: step 9 complete: {} sweeps, {ran} run in this invocation",
        SWEEPS.len()
    );
    0
}

/// Step 7: the memory graph on the state branch, kept honest from here.
///
/// The edge list is compiled into this binary, so a list that does not parse is
/// a red gate rather than a diagram that renders as an error box. Where the
/// tree also carries MEMORY.md, the block in it must match what the list
/// renders; where it does not - main has no MEMORY.md, the state branch does -
/// the step says so and passes, and `cargo xtask memory-graph --file PATH
/// --check` is what compares the file that lives there.
///
/// It costs nothing measurable: no cargo, no build, one read of one file.
fn memory_step() -> i32 {
    let graph = match crate::memory::graph() {
        Ok(graph) => graph,
        Err(e) => {
            eprintln!("xtask gates: the memory edge list does not parse: {e}");
            return 1;
        }
    };
    println!(
        "xtask gates: the edge list parses, {} edges, {} nodes",
        graph.edge_count(),
        graph.node_count()
    );
    let path = crate::memory::default_path();
    match crate::memory::check(&path) {
        Ok(Some(edges)) => {
            println!(
                "xtask gates: {} matches the edge list ({edges} edges)",
                path.display()
            );
            0
        }
        Ok(None) => {
            println!(
                "xtask gates: no {} in this tree, nothing to compare here",
                path.display()
            );
            0
        }
        Err(e) => {
            eprintln!("xtask gates: {e}");
            1
        }
    }
}

pub fn run() -> i32 {
    // Resolved once, before anything is printed as a step: if cargo cannot be
    // found, every spawned step would fail to start and the first failure would
    // mask the real one.
    if let Err(e) = std::process::Command::new("cargo").arg("--version").output() {
        eprintln!("xtask gates: could not run: cargo: {e}");
        return 1;
    }
    let tree = gate_tree();
    let steps = [
        Step {
            number: 1,
            label: "cargo build --offline --workspace",
            tree: &tree,
        },
        Step {
            number: 2,
            label: "cargo test, one package per shard",
            tree: &tree,
        },
        Step {
            number: 3,
            label: "ra-real --fail-on-errors",
            tree: &tree,
        },
        Step {
            number: 4,
            label: "the harness checks",
            tree: &tree,
        },
        Step {
            number: 5,
            label: "cargo check --all-targets, distinct warnings",
            tree: &tree,
        },
        Step {
            number: 6,
            label: "the fuzz harness can still see a crash, then the sweep: every reader and every crash ever found",
            tree: &tree,
        },
        Step {
            number: 7,
            label: "the memory graph: the edge list parses, and MEMORY.md matches it",
            tree: &tree,
        },
        Step {
            number: 8,
            label: "the commits ahead of main carry their trailers",
            tree: &tree,
        },
        Step {
            number: 9,
            label: "the corpus sweeps: the root crate's slow targets",
            tree: &tree,
        },
        Step {
            number: 10,
            label: "mutation: one deliberate change at a time, and the tests that should go red",
            tree: &tree,
        },
    ];
    let code = crate::predictions::run();
    if code != 0 {
        return code;
    }
    let code = steps[0].run(|| cargo_step(&["build", "--offline", "--workspace"]));
    if code != 0 {
        return code;
    }
    // The suite is not part of this gate. Owner decision, 11 December 2026: CI owns
    // it. `.github/workflows/verify.yml` runs it on every push to main and to every
    // lane branch - `cargo nextest run --workspace --offline`, with
    // `cargo test --offline --workspace --doc` beside it for the doctests nextest does
    // not run - and running it again here spent the largest share of the gate's wall
    // clock, on one core, minutes after CI had already answered.
    //
    // It is printed every run, not assumed: a green gate that stays silent about a
    // step it did not run reads as "the tests passed", which is the false green
    // `gate_tree` produced over a tree nobody measured. No record is filed either,
    // for the same reason: a record is this gate's claim that this tree's suite
    // passed here, and this invocation did not run it. `SIGHA_GATE_NO_SUITE` is still
    // read, so a caller that names the command that ran the suite gets that name in
    // the log in place of the default sentence.
    let code = match suite_runner(std::env::var("SIGHA_GATE_NO_SUITE").ok().as_deref()) {
        Err(e) => {
            eprintln!("xtask gates: {e}");
            return 1;
        }
        Ok(named) => {
            let runner = named.unwrap_or_else(|| {
                "CI: .github/workflows/verify.yml runs `cargo nextest run --workspace --offline` and `cargo test --offline --workspace --doc`"
                    .to_string()
            });
            println!(
                "xtask gates: [2/{STEP_COUNT}] the suite: NOT RUN in this gate; it is run by: {runner}. Owner decision, 11 December 2026. A green gate below is not a claim that the suite passed here."
            );
            // The step is still here, behind one variable, because the shards and the
            // harness lists are checked against it and a developer with no CI runner to
            // hand may want it. It is off unless asked for, and it says so when it runs.
            if std::env::var("SIGHA_GATE_WITH_SUITE").ok().as_deref() == Some("1") {
                println!(
                    "xtask gates: [2/{STEP_COUNT}] the suite: RUN in this invocation because SIGHA_GATE_WITH_SUITE=1"
                );
                return steps[1].run(|| test_step(&tree));
            }
            0
        }
    };
    if code != 0 {
        return code;
    }
    let code = steps[2].run(|| crate::ra_real::run(&["--fail-on-errors".to_string()]));
    if code != 0 {
        return code;
    }
    let code = steps[3].run(|| {
        // The harness checks are binaries, not test cases, so `cargo test` never
        // runs them. Each exits with the number of failed checks capped at 1,
        // which is why a non-zero exit here is a failure and not a count to
        // read. The lists are checked against the directory first: a harness
        // nobody listed is exactly the state repair_writes sat in.
        let problems = harness_coverage();
        if !problems.is_empty() {
            for problem in &problems {
                eprintln!("xtask gates: harness list: {problem}");
            }
            eprintln!(
                "xtask gates: every harness binary must be named in exactly one list in gates.rs"
            );
            return 1;
        }
        // The checks are siblings of this executable: step 1 built them into
        // the same directory, and re-entering cargo seventeen times to find
        // them costs more on one core than the checks themselves.
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        for (i, name) in HARNESS_CHECKS.iter().enumerate() {
            let sibling = exe_dir
                .as_ref()
                .map(|d| d.join(name))
                .filter(|p| p.is_file());
            let (what, mut command) = match &sibling {
                Some(path) => (path.display().to_string(), std::process::Command::new(path)),
                None => {
                    let args = ["run", "--offline", "-p", "harness", "--bin", name];
                    let mut c = std::process::Command::new("cargo");
                    c.args(args);
                    (format!("cargo {}", args.join(" ")), c)
                }
            };
            println!(
                "xtask gates: [4/4] {}/{} {what}",
                i + 1,
                HARNESS_CHECKS.len()
            );
            match command.status() {
                Ok(s) if s.success() => {}
                Ok(s) => {
                    eprintln!("xtask gates: check failed: {what}");
                    return s.code().unwrap_or(1);
                }
                Err(e) => {
                    eprintln!("xtask gates: check could not run: {what}: {e}");
                    return 1;
                }
            }
        }
        0
    });
    if code != 0 {
        return code;
    }
    let code = steps[4].run(|| {
        let code = warning_step(&tree);
        if code != 0 {
            return code;
        }
        clippy_step(&tree)
    });
    if code != 0 {
        return code;
    }
    let code = steps[5].run(fuzz_step);
    if code != 0 {
        return code;
    }
    let code = steps[6].run(memory_step);
    if code != 0 {
        return code;
    }
    let code = steps[7].run(|| {
        // Rules 3 and 5, on the commits a handover is made of: `--trailers` with
        // no range checks what is ahead of the main this clone last fetched,
        // which is the handover range and nothing older. A range with no commits
        // in it passes, because there is nothing to check; a single commit is
        // checked like any other; a tree with neither origin/main nor main fails,
        // because a check that cannot look must not report success. This is a
        // step and not a note in CONTRIBUTING.md because a rule nobody applies is
        // not a rule, and the commit that adds this step carries both trailers
        // itself, so the first run of the step checks the commit that added it.
        // The definition is a line scan of the body, not git's trailer block:
        // `Patch:` goes last by convention in this repo, so a body that carries
        // a trailer block can never end with one, and a trailer-block parser
        // would call five compliant commits in the known range missing.
        trailer_verdict(crate::git_identity::run(&["--trailers".to_string()]))
    });
    if code != 0 {
        return code;
    }
    let code = steps[8].run(|| sweep_step(&tree));
    if code != 0 {
        return code;
    }
    let code = steps[9].run(|| {
        // The seven defects of 2026-12-11 were one family, and every one of them
        // is a place where a change to a number or a comparison would have left
        // the suite green. This step makes that change on purpose in five files,
        // and `--check` compares the mutants the suite did not notice against
        // `gates/mutants.txt` in both directions: a new survivor is a limit a
        // test stopped driving, and a listed survivor that now dies is a list
        // that stopped being true. It rewrites and restores source files, which
        // is why it is not on the landing path and why it refuses a dirty tree.
        crate::mutate::run(&["--check".to_string()])
    });
    if code != 0 {
        return code;
    }
    // Assembled from the file, not from what this run happened to execute: a
    // step that has no passing record on this tree is a step the gate cannot
    // claim, whether it was skipped by an interruption or never reached.
    let required: Vec<usize> = if landing_path() {
        (1..=STEP_COUNT).filter(|n| on_landing_path(*n)).collect()
    } else {
        (1..=STEP_COUNT).collect()
    };
    let missing: Vec<usize> = required
        .iter()
        .copied()
        .filter(|n| recorded(&tree, &n.to_string()).is_none())
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "xtask gates: no passing record on tree {tree} for step(s) {missing:?}; the gate is not complete"
        );
        return 1;
    }
    let total: u64 = required
        .iter()
        .filter_map(|n| recorded(&tree, &n.to_string()))
        .sum();
    println!(
        "xtask gates: all {} steps passed on tree {tree} ({total}s recorded)",
        required.len()
    );
    0
}

#[cfg(test)]
mod pin_tests {
    use super::{allow_attributes_in, pin_check};

    #[test]
    fn an_unreadable_directory_is_counted_not_skipped() {
        // The rule is the same on every host: a directory the scan cannot open
        // is one entry in the unreadable list and no allow attributes, never a
        // clean empty answer. How a host makes a directory unreadable differs,
        // so the mechanism is behind cfg and the assertions are not.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let base = std::env::temp_dir().join(format!("allow-unreadable-{}", std::process::id()));
            let inner = base.join("crate-src");
            std::fs::create_dir_all(&inner).expect("temp dir");
            std::fs::write(inner.join("a.rs"), "fn f() {}\n").expect("temp file");
            let mut perms = std::fs::metadata(&inner).expect("metadata").permissions();
            perms.set_mode(0o000);
            std::fs::set_permissions(&inner, perms).expect("chmod 000");
            let (allows, unreadable) = allow_attributes_in(&[base.to_str().expect("utf8")]);
            let mut restore = std::fs::metadata(&inner).expect("metadata").permissions();
            restore.set_mode(0o755);
            std::fs::set_permissions(&inner, restore).expect("chmod 755");
            let _ = std::fs::remove_dir_all(&base);
            assert!(allows.is_empty(), "an unreadable directory holds no allow attributes it can see");
            assert_eq!(unreadable.len(), 1, "the scan has to say it could not read the directory: {unreadable:?}");
        }
        // On a host whose permissions cannot be made to refuse a read, the same
        // rule is checked on a directory that is not there: open fails, so the
        // path is counted as unreadable rather than read as a crate with none.
        #[cfg(not(unix))]
        {
            let gone = std::env::temp_dir()
                .join(format!("allow-unreadable-absent-{}", std::process::id()))
                .join("crate-src");
            let (allows, unreadable) = allow_attributes_in(&[gone.to_str().expect("utf8")]);
            assert!(allows.is_empty(), "a directory that cannot be opened holds no allow attributes");
            assert_eq!(unreadable.len(), 1, "the scan has to say it could not open the directory: {unreadable:?}");
        }
    }

    // The two crates the list used to miss. A site in either one used to be
    // paid for out of the workspace total; here it is blamed by name, and a site
    // outside the list is not, so the test says the list is doing the work rather
    // than the total.
    #[test]
    fn a_site_is_blamed_in_every_crate_that_denies_the_lint() {
        let site = |file: &str, lint: &str| (file.to_string(), 1u64, lint.to_string(), "body".to_string());
        let sites = vec![
            site("crates/sigha-scene/src/mesh/obj.rs", "clippy::unwrap_used"),
            site("crates/sigha-text/src/font_cache.rs", "clippy::indexing_slicing"),
            site("src/pdf_read.rs", "clippy::unwrap_used"),
        ];
        assert_eq!(super::blamed_sites(&sites, "clippy::unwrap_used", super::DENIED_IN).len(), 1);
        assert_eq!(super::blamed_sites(&sites, "clippy::indexing_slicing", super::DENIED_IN).len(), 1);
        let scene = super::blamed_sites(&sites, "clippy::unwrap_used", super::DENIED_IN);
        assert_eq!(scene[0].0, "crates/sigha-scene/src/mesh/obj.rs");
    }

    // The list is a copy of a fact that lives in five `lib.rs` files, and a copy
    // drifts: the two crates this commit added were found by reading the
    // attributes, not by reading the list. So the test reads them too.
    #[test]
    fn every_crate_that_denies_the_four_lints_is_in_the_list() {
        let root = crate::repo_root().expect("the repository root");
        let mut denying = 0usize;
        let mut missing: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(root.join("crates")).expect("crates/").flatten() {
            let path = entry.path();
            let Ok(text) = std::fs::read_to_string(path.join("src/lib.rs")) else { continue };
            // Every line, not the first few: `sigha-net` writes its deny
            // attribute on line 28, behind the module's own documentation, so a
            // scan of the first four lines finds four of the five crates and
            // reports a list that is complete when it is not.
            let denies = text.lines().any(|l| {
                l.contains("#![deny(clippy::") && l.contains("unwrap_used") && l.contains("indexing_slicing")
            });
            if !denies {
                continue;
            }
            denying += 1;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let prefix = format!("crates/{name}/");
            if !super::DENIED_IN.iter().any(|p| *p == prefix) {
                missing.push(prefix);
            }
        }
        assert!(
            denying >= 5,
            "the scan found {denying} crates denying the four lints, and five do; it is reading the wrong files"
        );
        assert!(
            missing.is_empty(),
            "these crates deny the four lints and are not in DENIED_IN, so a site in them is paid for out of the workspace total instead of failing by name: {missing:?}"
        );
    }

    #[test]
    fn the_pin_fails_in_both_directions() {
        assert!(pin_check(801, 801).is_ok(), "a count equal to the pin passes");
        assert!(pin_check(802, 801).is_err(), "one more site than the pin is a regression");
        assert!(pin_check(800, 801).is_err(), "one fewer site than the pin is a stale pin");
    }
}

/// (file, line, module-level, inside a `#[cfg(test)]` module, lint), named so the
/// two scans below do not each spell the tuple out.
type AllowSite = (String, usize, bool, bool, &'static str);

/// Every allow attribute under `DENIED_IN` that names one of the four lints, as
/// (file, line, module-level, inside a `#[cfg(test)]` module, lint), together with
/// every directory or file the scan could not open. Module-level is the
/// `#![allow(...)]` form, the one that exempts everything below it in the file
/// rather than one item. The second list exists because a failed read used to be
/// indistinguishable from a crate that has no exemptions.
fn allow_attributes() -> (Vec<AllowSite>, Vec<String>) {
    allow_attributes_in(DENIED_IN)
}

fn allow_attributes_in(roots: &[&str]) -> (Vec<AllowSite>, Vec<String>) {
    const LINTS: [&str; 4] = ["unwrap_used", "expect_used", "indexing_slicing", "panic"];
    let mut out = Vec::new();
    let mut unreadable = Vec::new();
    let mut dirs: Vec<std::path::PathBuf> = roots.iter().map(std::path::PathBuf::from).collect();
    while let Some(dir) = dirs.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                unreadable.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) => {
                    unreadable.push(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            let shown = path.to_string_lossy().into_owned();
            let test_spans = test_module_spans(&text);
            for (i, line) in text.lines().enumerate() {
                if !line.contains("allow(") {
                    continue;
                }
                let at = i + 1;
                let in_test = test_spans.iter().any(|(a, b)| *a <= at && at <= *b);
                for lint in LINTS {
                    if line.contains(&format!("clippy::{lint}")) {
                        out.push((shown.clone(), at, line.contains("#![allow("), in_test, lint));
                    }
                }
            }
        }
    }
    out.sort();
    unreadable.sort();
    (out, unreadable)
}

/// The line ranges of `#[cfg(test)] mod` blocks. A test module is found by its
/// attribute and closed by counting braces from its `mod` line, which is the one
/// thing the split between test and production exemptions needs.
fn test_module_spans(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].contains("#[cfg(test)]") {
            let mut j = i + 1;
            while j < lines.len() && !lines[j].contains("mod ") {
                j += 1;
            }
            let mut depth = 0i64;
            let mut k = j;
            while k < lines.len() {
                depth += lines[k].matches('{').count() as i64;
                depth -= lines[k].matches('}').count() as i64;
                if depth <= 0 {
                    break;
                }
                k += 1;
            }
            spans.push((i + 1, k + 1));
            i = k;
        }
        i += 1;
    }
    spans
}

#[cfg(test)]
mod floor_tests {
    use crate::verify::counts;

    /// The defect: `cargo test` on a crate with no tests prints "0 passed" and
    /// exits zero, so a shard that proves nothing reported success. The count
    /// is what the floor compares, so the count has to read zero as zero.
    #[test]
    fn a_shard_that_ran_nothing_counts_zero() {
        let out = "\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored\n";
        assert_eq!(counts(out).0, 0);
    }

    #[test]
    fn a_shard_that_ran_counts_every_binary() {
        let out = "test result: ok. 402 passed; 0 failed; 3 ignored\ntest result: ok. 1 passed; 0 failed\n";
        assert_eq!(counts(out).0, 403);
    }

    /// A shard whose tests were all filtered out prints the same line as a
    /// shard that has none, which is why the floor cannot be inferred from the
    /// exit code.
    #[test]
    fn a_filtered_out_shard_counts_zero() {
        let out = "test result: ok. 0 passed; 0 failed; 0 filtered out; finished in 0.00s\n";
        assert_eq!(counts(out).0, 0);
    }
}

#[cfg(test)]
mod tree_key_tests {
    use super::tree_key;

    /// The defect this pins: a tree with three files edited read as the tree
    /// that had passed, because the key was `HEAD^{tree}` and an uncommitted
    /// edit is not in it.
    #[test]
    fn a_dirty_tree_is_not_the_tree_that_passed() {
        let committed = "9f2c1ab4";
        let key = tree_key(committed, " M src/pdf.rs\n", "diff --git a/src/pdf.rs b/src/pdf.rs\n");
        assert_ne!(key, committed);
        assert!(key.starts_with("9f2c1ab4-dirty-"), "{key}");
    }

    #[test]
    fn a_clean_tree_keeps_its_key() {
        assert_eq!(tree_key("9f2c1ab4", "", ""), "9f2c1ab4");
    }
}
