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
//! runs it.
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

/// The harness binaries the gate runs. Each one exits non-zero on a failed
/// check or panics on an assertion, takes no arguments, and needs no network.
const HARNESS_CHECKS: [&str; 19] = [
    "aead_check",
    "aes_check",
    "annex_b_dispatch",
    "bn_check",
    "cabac_alignment",
    "check_cabac_init",
    "cli_check",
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
const HARNESS_NOT_RUN: [(&str, &str); 19] = [
    (
        "color_planes",
        "393,216 pixel triples, 8.6 s: left out for the runner's 119-second ceiling and not for the project, so this is the one check the gate does not run that a person should",
    ),
    (
        "netsrv",
        "the fixture server net_check starts and stops; run directly it blocks",
    ),
    ("audio_diff", "takes two file paths"),
    ("avi_remux", "takes an input file"),
    ("avi_streams", "takes an input file"),
    ("axml_manifest", "takes an input file"),
    (
        "cabac_i_slice",
        "takes an Annex B stream and a reference bin trace as arguments, and neither is tracked in the tree",
    ),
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

/// The tree the gate is being run against. A step's result is only reusable on
/// the tree that produced it, so the tree is the key every record is filed
/// under. When git cannot answer, the key is a literal no real tree equals,
/// which makes every record miss rather than match the wrong one.
fn gate_tree() -> String {
    match std::process::Command::new("git")
        .args(["rev-parse", "HEAD^{tree}"])
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "unknown-tree".to_string(),
    }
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
fn recorded(tree: &str, step: usize) -> Option<u64> {
    let text = std::fs::read_to_string(record_path()).ok()?;
    let wanted = step.to_string();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() == 4 && fields[0] == tree && fields[1] == wanted && fields[2] == "ok" {
            return fields[3].parse().ok();
        }
    }
    None
}

/// One line per step, appended by the step itself as its last act.
fn record(tree: &str, step: usize, ok: bool, secs: u64) {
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
            "{tree}\t{step}\t{}\t{secs}",
            if ok { "ok" } else { "failed" }
        );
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
        if let Some(secs) = recorded(self.tree, self.number) {
            println!(
                "xtask gates: [{}/4] {}: recorded ok on this tree in {}s, not run again",
                self.number, self.label, secs
            );
            return 0;
        }
        println!("xtask gates: [{}/4] {}", self.number, self.label);
        let start = Instant::now();
        let code = body();
        let secs = start.elapsed().as_secs();
        record(self.tree, self.number, code == 0, secs);
        if code != 0 {
            eprintln!(
                "xtask gates: step {} failed: {} ({}s)",
                self.number, self.label, secs
            );
        }
        code
    }
}

/// Run one cargo subcommand as a step, returning its exit code.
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
            label: "cargo test --offline --workspace",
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
    ];
    let code = steps[0].run(|| cargo_step(&["build", "--offline", "--workspace"]));
    if code != 0 {
        return code;
    }
    let code = steps[1].run(|| cargo_step(&["test", "--offline", "--workspace"]));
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
    // Assembled from the file, not from what this run happened to execute: a
    // step that has no passing record on this tree is a step the gate cannot
    // claim, whether it was skipped by an interruption or never reached.
    let missing: Vec<usize> = (1..=4).filter(|n| recorded(&tree, *n).is_none()).collect();
    if !missing.is_empty() {
        eprintln!(
            "xtask gates: no passing record on tree {tree} for step(s) {missing:?}; the gate is not complete"
        );
        return 1;
    }
    let total: u64 = (1..=4).filter_map(|n| recorded(&tree, n)).sum();
    println!("xtask gates: all 4 steps passed on tree {tree} ({total}s recorded)");
    0
}
