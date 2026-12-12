//! `cargo xtask tables --check`: every check that reads the tree against a
//! committed list, in one command.
//!
//! Six checks have the same shape: walk the tree, compare what they found with a
//! file in git, and refuse a disagreement in both directions. They are `laws`
//! (the source-shape lists), `matrix` (the claims and their evidence),
//! `fixtures` (a declared format and its sample), `checks-wired` (a check and the
//! workflow that runs it), `lanes` (the generated lane page) and `generated` (a
//! file that is a function of the tree, and must not be in it).
//!
//! This is a step, not an aggregate. It keeps no per-tree record, resumes
//! nothing, narrows nothing and refuses nothing: each command is still reachable
//! on its own, still prints its own lines under its own name, and still exits
//! with its own code. What it removes is six invocations in a workflow step and a
//! step summary maintained beside them. The verdict line per check is written to
//! `$GITHUB_STEP_SUMMARY` when that is set, so a red check names itself in the
//! run's summary the way a red step used to.
//!
//! They are one command because they cost the same order of time and were
//! already paying it one after another in one step. Measured on one core on
//! 12 December 2026, on `27bf695`: laws 18.0 s, matrix 3.4 s, fixtures 2.3 s,
//! checks-wired 0.9 s, lanes 0.9 s, generated 0.8 s. The checks that cost
//! minutes - `mutate`, `fuzz`, `harness-checks`, `warnings` - are not here and
//! stay commands of their own, because a step that waits on them is a step
//! nobody reads.

const CHECKS: [(&str, &str); 6] = [
    ("laws", "the source-shape lists under gates/laws/"),
    ("matrix", "the claims matrix, and the evidence each cell names"),
    ("fixtures", "every declared format has a real fixture"),
    ("checks-wired", "every --check a workflow runs, or the reason it does not"),
    ("lanes", "the generated lane page is well formed"),
    ("generated", "the files a function of the tree are absent from it"),
];

const USAGE: &str = "usage: cargo xtask tables --check";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--help" | "-h" => {
                eprintln!("{USAGE}");
                return 2;
            }
            other => {
                eprintln!("tables: unknown argument `{other}`");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    if !check {
        eprintln!("tables: --check is the only mode; {USAGE}");
        return 2;
    }

    let mut red: Vec<&str> = Vec::new();
    let mut verdicts: Vec<String> = Vec::new();
    for (name, what) in CHECKS {
        println!("tables: {name}: {what}");
        let code = match name {
            "laws" => crate::laws::run(&["--check".to_string()]),
            "matrix" => crate::matrix::run(&["--check".to_string()]),
            "fixtures" => crate::fixtures::run(&["--check".to_string()]),
            "checks-wired" => crate::wiring::run(&["--check".to_string()]),
            "lanes" => crate::lanes::run(&["--check".to_string()]),
            "generated" => crate::generated::run(&["--check".to_string()]),
            other => {
                eprintln!("tables: `{other}` is in the list and has no command");
                return 2;
            }
        };
        if code == 0 {
            println!("tables: {name}: ok");
            verdicts.push(format!("- {name}: ok - {what}"));
        } else {
            println!("tables: {name}: red (exit {code})");
            verdicts.push(format!("- {name}: **red** (exit {code}) - {what}"));
            red.push(name);
        }
    }

    if red.is_empty() {
        println!("tables: {} checks, all ok", CHECKS.len());
    } else {
        println!(
            "tables: {} checks, {} red: {}",
            CHECKS.len(),
            red.len(),
            red.join(", ")
        );
    }
    summary(&verdicts);
    if red.is_empty() { 0 } else { 1 }
}

/// The verdict lines, in the run's summary when there is one.
///
/// The step this command replaced was read from the job summary, where a red
/// step named itself without anybody opening its log. A command that runs six
/// checks would lose that, so it writes the same lines to the same place. A file
/// it cannot write is not a failure of the check: the lines were printed above.
pub(crate) fn summary(verdicts: &[String]) {
    let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let mut text = String::from("### the tables\n\n");
    for line in verdicts {
        text.push_str(line);
        text.push('\n');
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = file.write_all(text.as_bytes());
    }
}
