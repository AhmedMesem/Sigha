//! The checks `cargo xtask gates` used to run, one verb each.
//!
//! There is no gate any more. On 11 December 2026 the aggregate was removed: the
//! step list, the per-tree records that let an interrupted run resume, the
//! landing path that narrowed the list for a push, and the exit code that
//! refused a landing over the first red step. Nothing has to pass before a push
//! now. CI's four required checks are the only automatic barrier, and they run
//! after the push rather than before it.
//!
//! What was kept is every check the aggregate ran, reachable on its own, each
//! reporting its own verdict and its own exit code:
//!
//! - `cargo xtask harness-checks` - the harness binaries, which are programs and
//!   not `#[test]` cases, so `cargo test` never runs them. Every binary in
//!   `harness/src/bin` is named in exactly one of the two lists below and that is
//!   checked before anything runs, because a harness nobody listed is a proof
//!   with nothing that runs it.
//! - `cargo xtask warnings` - `cargo check --all-targets` in a directory of its
//!   own, distinct warnings counted against `WARNING_PIN`.
//! - `cargo xtask fuzz` - the canary first, then every reader fed files that
//!   lie and every crash ever found replayed. The canary plants a panic, a hang
//!   and a target that cannot break, because a sweep that reports nothing is
//!   worth nothing if the harness can no longer see.
//! - `cargo xtask sweeps` - the root crate's slow corpus targets, run one at a
//!   time so one of them cannot hold the others behind it.
//! - `cargo xtask laws --check` - the source-shape laws, each printing the sites
//!   it checked and the sites that are not in its list.
//! - `cargo xtask mutate --check` - one deliberate change at a time in named
//!   files, and the mutants the suite did not notice, checked both ways against
//!   `gates/mutants.txt`. It rewrites source files and so refuses a dirty tree.
//! - `cargo xtask git-identity --trailers` - the trailers on the commits ahead
//!   of main, which are rules 3 and 5 in `CONTRIBUTING.md`.
//! - `cargo xtask memory-graph --check` - the edge list parses and `MEMORY.md`
//!   matches it.
//! - `cargo xtask ra-real --fail-on-errors` and `cargo xtask clippy-sites` with
//!   `cargo xtask clippy-pin-scan` - the bar a landing is measured by, and the
//!   clippy count against `CLIPPY_PIN`.
//!
//! Nothing runs them for you. That is the change: a person or a lane chooses
//! what to run and says which commands it ran, and the command it names is one
//! that can be run again by whoever reads the claim.

use std::path::{Path, PathBuf};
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

/// The siblings a check starts, which have to be built before it runs. The
/// loop below builds only the binary it is about to run, and `cli_check` starts
/// `netsrv` from beside itself. Named rather than discovered: a binary that is
/// a check's server is not itself a check, and running it in the loop would
/// block on a socket nobody closes.
const HARNESS_BUILDS_FIRST: [(&str, &[&str]); 1] = [("cli_check", &["netsrv"])];

/// The harness binaries the gate does not run, each with the reason it cannot
/// be run here. A name in this list is a declaration, not a skip: the point of
/// writing it down is that the alternative is a binary nobody ever decided
/// about.
const HARNESS_NOT_RUN: [(&str, &str); 28] = [
    (
        "stream_scan",
        "an instrument, not a check, and it says so in its own first paragraph: it prints the stream values that reach arithmetic, an index, an allocation, a loop count or a shift before anything bounds them, and a gate at its precision would teach people to ignore it. Its window is 45 lines, so a bound further up the same function is out of sight, and a bound in another file cannot be seen at all - the rows it prints need a hand. Its own tests do run in the suite; this list is about what the gate would make of the binary",
    ),
    (
        "decoded_size_alloc",
        "an instrument, not a check: `alloc <pictures> <width> <height>` builds the pictures through `Frame::new` and prints the plane bytes beside the formula, and `decode <file>` opens a stream through `Source::open`; it takes arguments and asserts nothing, so the numbers it prints are the ones `fixtures/decoded-size/PROVENANCE` records rather than a verdict this list could read",
    ),
    (
        "shape_page",
        "an instrument, not a check: it prints a page's shaping time and the mark-attachment counters and asserts nothing, so running it in the gate would report a number as a verdict",
    ),
    (
        "fuzz",
        "run by gate step 4, with its own record and its own ceiling, not inside this list's loop",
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
/// above. A warm run does not agree with it and cannot: cargo does not replay
/// the diagnostics of a unit it did not recompile, so a warm run on this tree
/// reads 228 where an empty target directory reads 230. `cargo xtask
/// clippy-sites` therefore refuses to print a count from a run that left any
/// unit fresh, and says how many of how many it covered. `cargo xtask
/// clippy-sites` compares the whole-workspace count against it and fails in both
/// directions: a count above the pin is a regression, and a count below it is a
/// pin nobody lowered. A ratchet whose pin is never lowered is a ceiling, and
/// the tree drifts away from it.
///
/// Nothing else compares it. The comparison was step 5b of the gate, and the
/// gate left; after that the command printed the count and exited 0, so for as
/// long as the pin and the tree disagreed nothing that ran noticed. The check
/// belongs where the count is printed, because that is the command a person and
/// a lane actually run.
///
/// Numbers from other rules and other trees do not belong on this line. The
/// 855 / 947 / 1106 figures that circulated before this counter existed were
/// taken on different commits, by a rule that includes lints the tree allows in
/// config, and they are not comparable with this constant. The number is the
/// count `cargo xtask clippy-sites` printed, cold in a target directory of its
/// own, on the tree that wrote this line; the commit and the command are the
/// record, and this constant is the only place the digits are written down.
/// Nothing restates it: `cargo xtask clippy-pin-scan` fails on a document that
/// states a count of its own, because a number in two places drifts and the
/// prose is the copy people read.
/// The clippy sites the tree has now.
///
/// It was 228 from `20b9154` until the twenty-eight sites that tree gained were
/// reviewed: eighteen were fixed by the lint's own suggestion, ten by hand, and
/// one - the negated comparison on a partial order in `src/video.rs` - needed a
/// line that says NaN out loud rather than a comparison that lets it through.
/// The pin comes down with the sites, and it may only go down from here.
/// It was 224. This lane fixes five clippy sites in `lawha` (an unsafe argument
/// it now names, and a constant written with more digits than a `f64` has), so
/// the pin comes down with them, in the same change.
pub(crate) const CLIPPY_PIN: usize = 219;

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

fn cargo_step(args: &[&str]) -> i32 {
    match std::process::Command::new("cargo").args(args).status() {
        Ok(s) if s.success() => 0,
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("xtask: could not run cargo {}: {e}", args.join(" "));
            1
        }
    }
}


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

/// The workspace's distinct warning count against `WARNING_PIN`.
///
/// The count is a triple of command, commit and tree, so it is only a count if
/// the directory it was taken in started empty: a warm directory reports the
/// warnings of a build that already happened. The run gets a directory of its
/// own under the temporary directory, named by this process, and prints it, so
/// the number in the output names where it came from.
fn warning_step() -> i32 {
    let dir = std::env::temp_dir().join(format!("sigha-warnings-{}", std::process::id()));
    let _cleanup = Cleanup(dir.clone());
    println!("xtask warnings: measuring in {}", dir.display());
    let out = match std::process::Command::new("cargo")
        .args(["check", "--offline", "--all-targets", "--message-format=json"])
        .env("CARGO_TARGET_DIR", &dir)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask warnings: could not run cargo check: {e}");
            return 1;
        }
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        eprintln!("xtask warnings: cargo check failed, so the warning count is not a measurement");
        return out.status.code().unwrap_or(1);
    }
    let (tuples, packages) = warning_stream(&text);
    println!(
        "xtask warnings: {} distinct warnings across {} packages compiled, pinned at {WARNING_PIN}",
        tuples.len(),
        packages.len()
    );
    // A count of zero warnings means nothing unless the parse also saw the
    // packages it was reading. A change to cargo's output format used to leave
    // the count at zero, which equals the pin, so the step was green having
    // parsed nothing at all.
    if let Err(msg) = warning_measurement(packages.len()) {
        eprintln!("xtask warnings: {msg}");
        return 1;
    }
    if tuples.len() > WARNING_PIN {
        for (loc, msg) in tuples.iter().take(20) {
            eprintln!("xtask warnings: warning: {msg} at {loc}");
        }
        eprintln!(
            "xtask warnings: {} warnings against a pin of {WARNING_PIN}; the count may only go down",
            tuples.len()
        );
        return 1;
    }
    0
}

/// Removes a directory when it goes out of scope, whatever path the function
/// takes out of it: the early returns are the ones a hand-written cleanup misses.
struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The directory `warning_step` built in, removed once the number is out of it.
///
/// The directory is a whole `target/` - 0.5 GB on this tree - and it was left
/// behind every run. Measured on 11 December: seven of them in sixteen minutes
/// took the machine's temporary filesystem to 96%, and a full disk fails the next
/// build in a way that reads as a code problem. The path is still printed when
/// the run starts, because the number in the output should name where it came
/// from; what changed is that it does not stay there.
///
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
            eprintln!("xtask fuzz: the canary could not run: {e}");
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
            eprintln!("xtask fuzz: the sweep could not run: {e}");
            1
        }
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
/// sharded by target: a name in this list is pulled out of the root crate's tests and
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
    // `[[test]]` blocks are read here rather than refused: with `autotests = false`
    // the blocks are the only list of the crate's test targets, and a gate that
    // only reads `tests/` would claim to run every target while seeing none of
    // them. Each block's `name` is a target; the files are then checked against
    // the blocks, so a test file added without one is named instead of quietly
    // never running.
    let mut declared: Vec<String> = Vec::new();
    let mut in_test_block = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_test_block = line == "[[test]]";
            continue;
        }
        if in_test_block
            && let Some(rest) = line.strip_prefix("name")
            && let Some(value) = rest.trim_start().strip_prefix('=')
        {
            declared.push(value.trim().trim_matches('"').to_string());
        }
    }
    if !declared.is_empty() {
        // The files a merged binary holds are modules of it, not targets: their
        // names are the `mod` lines of the binary that declares them.
        let mut modules: Vec<String> = Vec::new();
        for name in &declared {
            let path = format!("tests/{name}.rs");
            if let Ok(text) = std::fs::read_to_string(&path) {
                for line in text.lines() {
                    let line = line.trim();
                    if let Some(rest) = line.strip_prefix("mod ")
                        && let Some(stem) = rest.strip_suffix(';')
                    {
                        modules.push(stem.trim().to_string());
                    }
                }
            }
        }
        let mut missing: Vec<String> = Vec::new();
        for entry in std::fs::read_dir("tests").map_err(|e| format!("tests/: {e}"))? {
            let path = match entry {
                Ok(e) => e.path(),
                Err(_) => continue,
            };
            if !path.is_file() || path.extension().map(|e| e != "rs").unwrap_or(true) {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if stem.is_empty()
                || stem == "common"
                || declared.contains(&stem)
                || modules.contains(&stem)
            {
                continue;
            }
            // A file with no test and no `main` was never a target; anything else
            // is a test that Cargo.toml has not been told about.
            if let Ok(text) = std::fs::read_to_string(&path)
                && holds_a_test_or_a_main(&text)
            {
                missing.push(stem);
            }
        }
        if !missing.is_empty() {
            missing.sort();
            return Err(format!(
                "tests/ holds {} file(s) with a test or a `main` that Cargo.toml does not declare \
                 as a `[[test]]` target, so they never run: {}",
                missing.len(),
                missing.join(", ")
            ));
        }
        declared.sort();
        return Ok(declared);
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
            "xtask sweeps: tests/ holds {} file(s) with no test and no `main`, so they are not \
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

/// The corpus sweeps, each named in `SWEEPS` and run on its own.
fn sweep_step() -> i32 {
    let targets = match root_test_targets() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("xtask sweeps: sweep targets: {e}");
            return 1;
        }
    };
    let missing = sweeps_missing_from(&targets);
    if !missing.is_empty() {
        eprintln!(
            "xtask sweeps: {} is not a test target of the root crate, so this would run \
             nothing. A sweep that belongs to another package runs in that package's own tests, \
             and a name that is in neither place is a command that tests nothing.",
            missing.join(", ")
        );
        return 1;
    }
    for (i, name) in SWEEPS.iter().enumerate() {
        println!(
            "xtask sweeps: {}/{} {name}: cargo test --offline -p sigha --test {name}",
            i + 1,
            SWEEPS.len()
        );
        let code = cargo_step(&["test", "--offline", "-p", "sigha", "--test", name]);
        if code != 0 {
            eprintln!("xtask sweeps: sweep failed: {name}");
            return code;
        }
    }
    println!("xtask sweeps: {} sweeps ran", SWEEPS.len());
    0
}

// The four verbs the gate's steps became. Each one is the body that step ran,
// with the step's bookkeeping removed: no per-tree record, no resume, no
// numbered line, and no aggregate to be a step of.

/// `cargo xtask harness-checks`: every binary in `harness/src/bin` named in
/// exactly one of the two lists above, then the ones the first list names.
pub(crate) fn harness_checks() -> i32 {
    let problems = harness_coverage();
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("xtask harness-checks: {problem}");
        }
        eprintln!(
            "xtask harness-checks: every harness binary must be named in exactly one list in gates.rs"
        );
        return 1;
    }
    // Every binary the list names is built from this tree before any of them
    // runs. The sibling path below is a `target/` that a CI run restores from a
    // cache whose key is the lockfile, the toolchain and the cargo config - not
    // the commit - so a sibling can be a binary an older commit linked, and
    // running it reports on a tree that is not this one. One `cargo build` over
    // the package relinks what moved; on a warm tree cargo's fingerprint says
    // nothing moved and the build is a no-op.
    {
        let args = ["build", "--offline", "-p", "harness", "--bins"];
        let what = format!("cargo {}", args.join(" "));
        match std::process::Command::new("cargo").args(args).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("xtask harness-checks: build failed: {what}");
                return s.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("xtask harness-checks: build could not run: {what}: {e}");
                return 1;
            }
        }
    }
    // The checks are siblings of this executable when the workspace has been
    // built into the same directory, and re-entering cargo seventeen times to
    // find them costs more on one core than the checks themselves. A cold tree
    // falls through to the cargo path below.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    for (i, name) in HARNESS_CHECKS.iter().enumerate() {
        if let Some((_, needs)) = HARNESS_BUILDS_FIRST.iter().find(|(n, _)| n == name) {
            for need in *needs {
                let built = exe_dir
                    .as_ref()
                    .map(|d| d.join(need))
                    .filter(|p| p.is_file());
                if built.is_some() {
                    continue;
                }
                let args = ["build", "--offline", "-p", "harness", "--bin", need];
                let what = format!("cargo {}", args.join(" "));
                println!("xtask harness-checks: {what}, for {name}");
                match std::process::Command::new("cargo").args(args).status() {
                    Ok(s) if s.success() => {}
                    Ok(s) => {
                        eprintln!("xtask harness-checks: build failed: {what}");
                        return s.code().unwrap_or(1);
                    }
                    Err(e) => {
                        eprintln!("xtask harness-checks: build could not run: {what}: {e}");
                        return 1;
                    }
                }
            }
        }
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
            "xtask harness-checks: {}/{} {what}",
            i + 1,
            HARNESS_CHECKS.len()
        );
        match command.status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("xtask harness-checks: check failed: {what}");
                return s.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("xtask harness-checks: check could not run: {what}: {e}");
                return 1;
            }
        }
    }
    0
}

/// `cargo xtask warnings`: the workspace's distinct warning count against the pin.
pub(crate) fn warnings() -> i32 {
    warning_step()
}

/// `cargo xtask fuzz`: the canary, then every reader and every crash ever found.
pub(crate) fn fuzz() -> i32 {
    fuzz_step()
}

/// `cargo xtask sweeps`: the root crate's slow corpus targets.
pub(crate) fn sweeps() -> i32 {
    sweep_step()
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
