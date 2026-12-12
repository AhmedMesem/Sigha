//! `cargo xtask test-measurements`: the number every proof test prints, held to
//! the number recorded for it.
//!
//! A proof test that only says `ok` says nothing about what it cost. Each one
//! prints `assumptions=N goal_size=X kernel_steps=Y`, read off the `Thm` it
//! built, and `gates/test-measurements.tsv` holds what the run read. A test whose
//! number moved is a test whose statement or proof moved, and it fails here
//! instead of passing quietly.
//!
//! `--write` records the numbers the run measured. It never computes them: the
//! only source is the line the test printed.

use std::path::Path;

const TABLE: &str = "gates/test-measurements.tsv";
const CRATE: &str = "burhan";

struct Row {
    key: String,
    line: String,
}

/// Every test target of the crate, as (label, cargo args).
fn targets(root: &Path) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    out.push(("src/lib.rs".to_string(), vec!["--lib".to_string()]));
    let dir = root.join("crates").join(CRATE).join("tests");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
            .map(|e| e.path().file_stem().unwrap_or_default().to_string_lossy().to_string())
            .collect();
        names.sort();
        for n in names {
            out.push((format!("tests/{n}.rs"), vec!["--test".to_string(), n]));
        }
    }
    out
}

fn measure(targets: &[(String, Vec<String>)]) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for (label, args) in targets {
        let mut cmd = std::process::Command::new("cargo");
        cmd.arg("test")
            .arg("--offline")
            .arg("-p")
            .arg(CRATE)
            .args(args)
            .arg("--")
            .arg("--nocapture")
            .arg("--test-threads=1");
        let out = cmd.output().map_err(|e| format!("cannot run cargo test: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "cargo test {} failed, so the measurements of that target are not a measurement",
                args.join(" ")
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut seen = 0usize;
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("test ") else { continue };
            let Some((name, tail)) = rest.split_once(" ... ") else { continue };
            if !tail.starts_with("assumptions=") {
                continue;
            }
            let file = if label == "src/lib.rs" {
                format!("crates/{CRATE}/src")
            } else {
                format!("crates/{CRATE}/{label}")
            };
            rows.push(Row { key: format!("{file}::{name}"), line: tail.trim().to_string() });
            seen += 1;
        }
        if seen == 0 && !args.is_empty() {
            return Err(format!(
                "{label}: no test printed a measurement, and every test has to print one"
            ));
        }
    }
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(rows)
}

fn read_table(path: &Path) -> Result<Vec<Row>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some((key, rest)) = line.split_once('\t') else {
            return Err(format!("a row is not `key<TAB>measurement`: {line}"));
        };
        rows.push(Row { key: key.to_string(), line: rest.trim().to_string() });
    }
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(rows)
}

pub fn run(args: &[String]) -> i32 {
    let mut write = false;
    for a in args {
        match a.as_str() {
            "--write" => write = true,
            // The default is the comparison, and `--check` says so out loud: the
            // wiring gate reads a module for `--check` to find the commands that
            // are a verdict, so a check that only has a default is a check no
            // workflow is asked to run.
            "--check" => write = false,
            other => {
                eprintln!("xtask test-measurements: unknown argument `{other}`");
                return 2;
            }
        }
    }
    let root = crate::repo_root().unwrap_or_else(|| std::path::PathBuf::from("."));
    let targets = targets(&root);
    let rows = match measure(&targets) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("xtask test-measurements: {e}");
            return 2;
        }
    };
    if rows.is_empty() {
        eprintln!("xtask test-measurements: no test printed a measurement, so this would compare nothing");
        return 2;
    }
    if write {
        let mut text = String::from(
            "# The number every proof test prints, one row each: `cargo xtask test-measurements`\n\
             # reads it off the run and `--write` records what it read. A row is\n\
             # `file::test<TAB>assumptions=N goal_size=X kernel_steps=Y`, and the gate fails in both\n\
             # directions: a printed number that moved, and a row whose test is gone.\n\
             #\n\
             # The numbers come from `Thm`: `assumptions` is the hypotheses it still carries,\n\
             # `goal_size` the nodes of its conclusion, `kernel_steps` the rule applications\n\
             # that built it. Nothing here is computed by hand.\n",
        );
        for r in &rows {
            text.push_str(&format!("{}\t{}\n", r.key, r.line));
        }
        let path = root.join(TABLE);
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("xtask test-measurements: cannot write {}: {e}", path.display());
            return 2;
        }
        println!("xtask test-measurements: {} rows written to {}", rows.len(), TABLE);
        return 0;
    }
    let recorded = match read_table(&root.join(TABLE)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("xtask test-measurements: {e}");
            return 2;
        }
    };
    let mut failures = 0usize;
    for r in &rows {
        match recorded.iter().find(|x| x.key == r.key) {
            Some(x) if x.line == r.line => {}
            Some(x) => {
                eprintln!(
                    "xtask test-measurements: {} printed `{}` and {} records `{}`",
                    r.key, r.line, TABLE, x.line
                );
                failures += 1;
            }
            None => {
                eprintln!("xtask test-measurements: {} printed `{}` and has no row in {TABLE}", r.key, r.line);
                failures += 1;
            }
        }
    }
    for x in &recorded {
        if !rows.iter().any(|r| r.key == x.key) {
            eprintln!("xtask test-measurements: {} is recorded in {TABLE} and no test printed it", x.key);
            failures += 1;
        }
    }
    if failures > 0 {
        eprintln!(
            "xtask test-measurements: {failures} row(s) disagree with the run; a number that moved is \
             a statement or a proof that moved"
        );
        return 1;
    }
    println!(
        "xtask test-measurements: {} tests printed, all of them match {TABLE}",
        rows.len()
    );
    0
}
