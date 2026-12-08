//! `cargo xtask gates`: the merge gate as one verb.
//!
//! Four steps in order, each printed before it runs, stopping at the first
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
//! runs it. Going back out through cargo to find a binary that is already
//! running would be a round trip that can only fail in ways this verb cannot
//! report, so cargo is resolved once up front instead.

use std::path::{Path, PathBuf};

/// The harness binaries the gate runs. Each one exits non-zero on a failed
/// check or panics on an assertion, takes no arguments, and needs no network.
const HARNESS_CHECKS: [&str; 17] = [
    "aead_check",
    "annex_b_dispatch",
    "bn_check",
    "cabac_alignment",
    "check_cabac_init",
    "crypto_check",
    "curve_check",
    "decoded_size_guard",
    "der_check",
    "ecdsa_check",
    "hevc_intra_refs",
    "net_check",
    "pem_check",
    "repair_writes",
    "roots_check",
    "tls_check",
    "x509_check",
];

/// The harness binaries the gate does not run, each with the reason it cannot
/// be run here. A name in this list is a declaration, not a skip: the point of
/// writing it down is that the alternative is a binary nobody ever decided
/// about.
const HARNESS_NOT_RUN: [(&str, &str); 18] = [
    ("color_planes", "measures 393,216 pixel triples and is the one check whose cost is seconds rather than milliseconds; run by hand"),
    ("netsrv", "the fixture server net_check starts and stops; run directly it blocks"),
    ("audio_diff", "takes two file paths"),
    ("avi_remux", "takes an input file"),
    ("avi_streams", "takes an input file"),
    ("axml_manifest", "takes an input file"),
    ("color_probe", "takes an input file and measures rather than checks"),
    ("dec_dump", "takes an input file and dumps rather than checks"),
    ("enc", "takes a raw stream and writes an encode"),
    ("mesh_edge_cases", "takes file paths"),
    ("probe", "takes an input file and reports rather than checks"),
    ("psnr", "takes two raw streams"),
    ("roots_probe", "takes an input and measures rather than checks"),
    ("scene_prove", "takes an output directory"),
    ("slice_align", "takes an input file"),
    ("term_probe", "takes an output directory"),
    ("term_replay", "takes a recording directory"),
    ("ts_remux", "takes an input file"),
];

/// The directory the two lists above describe.
fn harness_bin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness/src/bin")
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

pub fn run() -> i32 {
    // Resolved once, before anything is printed as a step: if cargo cannot be
    // found, every spawned step would fail to start and the first failure would
    // mask the real one.
    if let Err(e) = std::process::Command::new("cargo").arg("--version").output() {
        eprintln!("xtask gates: could not run: cargo: {e}");
        return 1;
    }
    let steps: [&[&str]; 2] = [
        &["build", "--offline", "--workspace"],
        &["test", "--offline", "--workspace"],
    ];
    for (i, args) in steps.iter().enumerate() {
        println!("xtask gates: [{}/4] cargo {}", i + 1, args.join(" "));
        match std::process::Command::new("cargo").args(*args).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("xtask gates: step {} failed: cargo {}", i + 1, args.join(" "));
                return s.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("xtask gates: step {} could not run: {e}", i + 1);
                return 1;
            }
        }
    }
    println!("xtask gates: [3/4] ra-real --fail-on-errors");
    let code = crate::ra_real::run(&["--fail-on-errors".to_string()]);
    if code != 0 {
        eprintln!("xtask gates: step 3 failed: ra-real --fail-on-errors");
        return code;
    }
    // The harness checks are binaries, not test cases, so `cargo test` never
    // runs them. Each exits with the number of failed checks capped at 1, which
    // is why a non-zero exit here is a failure and not a count to read. The
    // lists are checked against the directory first: a harness that nobody
    // listed is exactly the state repair_writes sat in, and this is the step
    // that refuses it.
    let problems = harness_coverage();
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("xtask gates: harness list: {problem}");
        }
        eprintln!(
            "xtask gates: step 4 failed: every harness binary must be named in exactly one list in gates.rs"
        );
        return 1;
    }
    // The gate binary and the harness binaries are built into the same
    // directory by step 1, so a check is a sibling of this executable. Running
    // the sibling directly is the same program `cargo run --bin` would exec,
    // without re-entering cargo eighteen times to find it: on one core that is
    // about a second each, more than the checks themselves cost. The cargo path
    // stays as the fallback for a tree where the sibling is absent.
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
                eprintln!("xtask gates: step 4 failed: {what}");
                return s.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("xtask gates: step 4 could not run: {what}: {e}");
                return 1;
            }
        }
    }
    println!("xtask gates: all 4 steps passed");
    0
}
