//! `cargo xtask verify -p PACKAGE`: the tests a change to one package can
//! actually break, and a number that says what ran.
//!
//! The whole suite is fast today and will not be at a million lines. What a lane
//! needs before it lands something is the answer to "is my area still green",
//! which is the package's own tests plus the tests of everything that depends on
//! it, transitively: a change to a codec cannot break the OCR crate, and running
//! the OCR crate to prove it costs the time that made this command worth having.
//!
//! What it prints is the point: the packages it ran, the packages it did not,
//! and why. "Green" from this command is a claim about the closure, never about
//! the tree, and the last line says so.
//!
//! It runs `cargo test --offline` per package, so nothing is fetched and the only
//! thing written is the build directory cargo writes anyway. It never touches a
//! source file.

use std::collections::HashMap;
use std::process::Command;
use std::time::Instant;

use crate::map::{self, out};

pub(crate) fn run(args: &[String]) -> i32 {
    let mut wanted: Option<String> = None;
    let mut dry_run = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--package" => {
                wanted = args.get(i + 1).cloned();
                i += 2;
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--root" => i += 2,
            _ => i += 1,
        }
    }
    let Some(wanted) = wanted else {
        eprintln!("usage: cargo xtask verify -p PACKAGE [--dry-run] [--root DIR]");
        return 2;
    };
    let root = map::root_of(args);
    let (tree, _src) = map::read_tree(&root);
    if tree.packages.is_empty() {
        eprintln!("xtask verify: no Cargo.toml found under {}", root.display());
        return 2;
    }
    if !tree.packages.iter().any(|p| p.name == wanted) {
        eprintln!("xtask verify: no package named {wanted}");
        let names: Vec<&str> = tree.packages.iter().map(|p| p.name.as_str()).collect();
        eprintln!("packages: {}", names.join(", "));
        return 2;
    }

    // Who depends on whom, from the manifests: a change to `from` can reach
    // every package that names it, and everything that names them.
    let mut used_by: HashMap<String, Vec<String>> = HashMap::new();
    for (from, to, _section, _alias) in &tree.edges {
        // `from` names `to` in its manifest, so a change to `to` reaches `from`.
        used_by.entry(to.clone()).or_default().push(from.clone());
    }
    let mut depth: HashMap<String, usize> = HashMap::new();
    depth.insert(wanted.clone(), 0);
    let mut queue: Vec<String> = vec![wanted.clone()];
    let mut i = 0;
    while i < queue.len() {
        let node = queue[i].clone();
        i += 1;
        let d = depth[&node];
        if let Some(dependents) = used_by.get(&node) {
            for dep in dependents {
                if !depth.contains_key(dep) {
                    depth.insert(dep.clone(), d + 1);
                    queue.push(dep.clone());
                }
            }
        }
    }
    let mut plan: Vec<(String, usize)> = depth.iter().map(|(k, v)| (k.clone(), *v)).collect();
    plan.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let skipped: Vec<&str> = tree
        .packages
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| !depth.contains_key(*n))
        .collect();

    out!(
        "verify: {wanted} - {} package{} can be affected by a change here",
        plan.len(),
        if plan.len() == 1 { "" } else { "s" }
    );
    out!(
        "  will run: {}",
        plan.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
    );
    out!("  skipped:  {}", if skipped.is_empty() { "none".to_string() } else { skipped.join(", ") });
    out!(
        "  skipped because they do not depend on {wanted}: a change here cannot reach them. This run says nothing about their tests."
    );
    out!();
    if dry_run {
        out!("dry run: nothing executed");
        return 0;
    }

    let started = Instant::now();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut ignored = 0usize;
    let mut red: Vec<String> = Vec::new();
    let mut ran: Vec<String> = Vec::new();
    for (name, _d) in &plan {
        map::flush();
        out!("running {name} ...");
        map::flush();
        let t = Instant::now();
        let result = Command::new("cargo")
            .args(["test", "--offline", "-p", name])
            .current_dir(&root)
            .output();
        let secs = t.elapsed().as_secs_f64();
        match result {
            Ok(o) => {
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                let (p, f, ig) = counts(&text);
                passed += p;
                failed += f;
                ignored += ig;
                ran.push(name.clone());
                if f > 0 || !o.status.success() {
                    red.push(name.clone());
                    out!("  {name}: {p} passed, {f} failed ({secs:.1} s)  FAILED");
                    for line in tail(&text, 24) {
                        out!("    {line}");
                    }
                } else {
                    out!("  {name}: {p} passed, {f} failed ({secs:.1} s)");
                }
            }
            Err(e) => {
                out!("  {name}: could not run cargo ({e})");
                red.push(name.clone());
            }
        }
        map::flush();
    }
    let secs = started.elapsed().as_secs_f64();
    out!();
    out!(
        "result: {} of {} packages ran, {passed} tests passed, {failed} failed, {ignored} ignored, {secs:.1} s",
        ran.len(),
        tree.packages.len()
    );
    out!(
        "green covers {} of {} packages: {}",
        ran.len(),
        tree.packages.len(),
        if skipped.is_empty() { "the whole workspace".to_string() } else { format!("{} not run", skipped.len()) }
    );
    if !red.is_empty() {
        out!("red: {}", red.join(", "));
        return 1;
    }
    if ran.len() != tree.packages.len() {
        out!("this is not a whole-tree green: only the closure above was run");
    }
    0
}

/// The numbers off cargo's `test result:` lines, summed over every binary a
/// package has.
fn counts(text: &str) -> (usize, usize, usize) {
    let (mut p, mut f, mut i) = (0usize, 0usize, 0usize);
    for line in text.lines() {
        let Some(rest) = line.split("test result:").nth(1) else { continue };
        // The first field of a `test result:` line carries the verdict word
        // (`ok.` or `FAILED.`) before the count, so the count is found by
        // looking for a number and the word after it.
        for part in rest.split(';') {
            let words: Vec<&str> = part.split_whitespace().collect();
            for pair in words.windows(2) {
                let Ok(n) = pair[0].replace(',', "").parse::<usize>() else { continue };
                match pair[1] {
                    "passed" => p += n,
                    "failed" => f += n,
                    "ignored" => i += n,
                    _ => {}
                }
            }
        }
    }
    (p, f, i)
}

fn tail(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::counts;

    #[test]
    fn counts_adds_every_test_binary_a_package_has() {
        let text = "running 3 tests\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\nrunning 2 tests\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s\n";
        assert_eq!(counts(text), (4, 1, 0));
    }

    #[test]
    fn counts_ignores_a_line_that_is_not_a_result() {
        let text = "Compiling foo v0.1.0\nerror: could not compile `foo`\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out";
        assert_eq!(counts(text), (0, 0, 0));
    }

    #[test]
    fn counts_handles_thousands_separators() {
        let text = "test result: ok. 1,024 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out";
        assert_eq!(counts(text), (1024, 0, 3));
    }
}
