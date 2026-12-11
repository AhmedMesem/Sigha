//! `cargo xtask verify -p PACKAGE [-p PACKAGE ...]`: the tests a change to those
//! packages can actually break, and a number that says what ran.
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
//! `--list` prints that closure and what it leaves out, one package per line, and
//! builds nothing: it is the command a lane reads before deciding whether this is
//! enough or it needs the full gate.
//!
//! Several packages in one call run the union of their closures, built once, so a
//! batch of patches that touch different crates pays for one build instead of one
//! per crate. The total wall time printed at the end is the whole thing: build plus
//! every test run.
//!
//! It runs `cargo test --offline`, so nothing is fetched and the only thing written
//! is the build directory cargo writes anyway. It never touches a source file.

use std::collections::HashMap;
use std::process::Command;
use std::time::Instant;

use crate::map::{self, out};

pub(crate) fn run(args: &[String]) -> i32 {
    // `-p` repeats, and one `-p` may carry a comma-separated list, so a batch of
    // lanes can name their crates in one call.
    let mut wanted: Vec<String> = Vec::new();
    let mut dry_run = false;
    let mut list = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--package" => {
                if let Some(v) = args.get(i + 1) {
                    for name in v.split(',') {
                        let name = name.trim();
                        if !name.is_empty() && !wanted.iter().any(|w| w == name) {
                            wanted.push(name.to_string());
                        }
                    }
                }
                i += 2;
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--list" => {
                list = true;
                i += 1;
            }
            "--root" => i += 2,
            _ => i += 1,
        }
    }
    if wanted.is_empty() {
        eprintln!(
            "usage: cargo xtask verify -p PACKAGE [-p PACKAGE ...] [--list] [--dry-run] [--root DIR]"
        );
        return 2;
    }
    let root = map::root_of(args);
    let (tree, _src) = map::read_tree(&root);
    if tree.packages.is_empty() {
        eprintln!("xtask verify: no Cargo.toml found under {}", root.display());
        return 2;
    }
    let unknown: Vec<&str> = wanted
        .iter()
        .map(|w| w.as_str())
        .filter(|w| !tree.packages.iter().any(|p| p.name == *w))
        .collect();
    if !unknown.is_empty() {
        eprintln!("xtask verify: no package named {}", unknown.join(", "));
        let names: Vec<&str> = tree.packages.iter().map(|p| p.name.as_str()).collect();
        eprintln!("packages: {}", names.join(", "));
        return 2;
    }
    let seeds = wanted.join(", ");

    // Who depends on whom, from the manifests: a change to `from` can reach
    // every package that names it, and everything that names them.
    let mut used_by: HashMap<String, Vec<String>> = HashMap::new();
    for (from, to, _section, _alias) in &tree.edges {
        // `from` names `to` in its manifest, so a change to `to` reaches `from`.
        used_by.entry(to.clone()).or_default().push(from.clone());
    }
    let depth = closure(&wanted, &used_by);
    let mut plan: Vec<(String, usize)> = depth.iter().map(|(k, v)| (k.clone(), *v)).collect();
    plan.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let skipped: Vec<&str> = tree
        .packages
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| !depth.contains_key(*n))
        .collect();

    if list {
        // A listing, not a run: nothing is built, nothing is executed, so the
        // only cost is the scan that read the manifests.
        out!(
            "verify: {seeds} - {} of {} packages are in the closure of a change here",
            plan.len(),
            tree.packages.len()
        );
        out!();
        out!("in the closure ({}):", plan.len());
        for (name, d) in &plan {
            out!("  depth {d}  {name}");
        }
        out!();
        out!("not in the closure ({}):", skipped.len());
        if skipped.is_empty() {
            out!("  none: the closure is the whole workspace");
        } else {
            for name in &skipped {
                out!("  {name}");
            }
        }
        out!();
        out!(
            "the {} package{} not in the closure cannot be reached by a change to {}: {} tests are not run by this command.",
            skipped.len(),
            if skipped.len() == 1 { "" } else { "s" },
            if wanted.len() == 1 { "it" } else { "any of them" },
            if skipped.len() == 1 { "its" } else { "their" }
        );
        out!("nothing was built and nothing was run to produce this list.");
        return 0;
    }

    out!(
        "verify: {seeds} - {} package{} can be affected by a change to {}",
        plan.len(),
        if plan.len() == 1 { "" } else { "s" },
        if wanted.len() == 1 { "it" } else { "any of them" }
    );
    out!(
        "  will run: {}",
        plan.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
    );
    out!("  skipped:  {}", if skipped.is_empty() { "none".to_string() } else { skipped.join(", ") });
    out!(
        "  skipped because they do not depend on {}: a change {} cannot reach them. This run says nothing about their tests.",
        if wanted.len() == 1 { seeds.clone() } else { format!("any of {seeds}") },
        if wanted.len() == 1 { "here" } else { "to any of them" }
    );
    out!();
    if dry_run {
        out!("dry run: nothing executed");
        return 0;
    }

    let started = Instant::now();

    // One build for the whole closure. Every test binary the runs below need is
    // compiled here, so a batch that touches several crates pays for it once.
    let mut build_args: Vec<String> =
        vec!["test".into(), "--offline".into(), "--no-run".into()];
    for (name, _d) in &plan {
        build_args.push("-p".into());
        build_args.push(name.clone());
    }
    out!("building the closure once ...");
    map::flush();
    let build_started = Instant::now();
    let build_secs: f64;
    match Command::new("cargo").args(&build_args).current_dir(&root).output() {
        Ok(o) if o.status.success() => {
            build_secs = build_started.elapsed().as_secs_f64();
            out!("  built in {build_secs:.1} s");
        }
        Ok(o) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            out!(
                "  build failed after {:.1} s; no test was run",
                build_started.elapsed().as_secs_f64()
            );
            for line in tail(&text, 24) {
                out!("    {line}");
            }
            out!();
            out!("result: build failed, 0 of {} packages tested", plan.len());
            out!("this is not a green of any kind: nothing ran");
            return 1;
        }
        Err(e) => {
            out!("  could not run cargo ({e})");
            return 1;
        }
    }
    map::flush();

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut ignored = 0usize;
    let mut red: Vec<String> = Vec::new();
    let mut ran: Vec<String> = Vec::new();
    let mut untested: Vec<String> = Vec::new();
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
                } else if p == 0 && f == 0 {
                    // No tests is not green. Say so, and keep the time it cost.
                    untested.push(name.clone());
                    out!("  {name}: no tests in this package ({secs:.1} s)");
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
        "result: {} of {} packages ran, {passed} tests passed, {failed} failed, {ignored} ignored",
        ran.len(),
        tree.packages.len()
    );
    if !untested.is_empty() {
        out!(
            "no tests in {} of the {} packages run ({}): nothing here proves they work",
            untested.len(),
            ran.len(),
            untested.join(", ")
        );
    }
    out!(
        "total wall time: {secs:.1} s (build {build_secs:.1} s, {} test run{} over {} package{})",
        ran.len(),
        if ran.len() == 1 { "" } else { "s" },
        ran.len(),
        if ran.len() == 1 { "" } else { "s" }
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

/// Everything that can be affected by a change to any seed: each seed at depth 0,
/// then everything that names it in its manifest, transitively. Several seeds give
/// the union, and a package reachable from two seeds keeps the shorter depth.
fn closure(seeds: &[String], used_by: &HashMap<String, Vec<String>>) -> HashMap<String, usize> {
    let mut depth: HashMap<String, usize> = HashMap::new();
    let mut queue: Vec<String> = Vec::new();
    for seed in seeds {
        depth.insert(seed.clone(), 0);
        queue.push(seed.clone());
    }
    let mut i = 0;
    while i < queue.len() {
        let node = queue[i].clone();
        i += 1;
        let d = depth[&node];
        if let Some(dependents) = used_by.get(&node) {
            for dep in dependents {
                match depth.get(dep) {
                    Some(existing) if *existing <= d + 1 => {}
                    _ => {
                        depth.insert(dep.clone(), d + 1);
                        queue.push(dep.clone());
                    }
                }
            }
        }
    }
    depth
}

/// The numbers off cargo's `test result:` lines, summed over every binary a
/// package has.
pub(crate) fn counts(text: &str) -> (usize, usize, usize) {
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
    use super::{closure, counts};
    use std::collections::HashMap;

    #[test]
    fn closure_of_one_seed_is_everything_that_names_it() {
        let mut used_by: HashMap<String, Vec<String>> = HashMap::new();
        used_by.insert("base".into(), vec!["codecs".into()]);
        used_by.insert("codecs".into(), vec!["cli".into()]);
        let d = closure(&["base".to_string()], &used_by);
        assert_eq!(d.get("base"), Some(&0));
        assert_eq!(d.get("codecs"), Some(&1));
        assert_eq!(d.get("cli"), Some(&2));
        assert!(!d.contains_key("ocr"));
    }

    #[test]
    fn closure_of_two_seeds_is_the_union_and_keeps_the_shorter_depth() {
        let mut used_by: HashMap<String, Vec<String>> = HashMap::new();
        used_by.insert("base".into(), vec!["codecs".into()]);
        used_by.insert("codecs".into(), vec!["cli".into()]);
        used_by.insert("ocr".into(), vec!["cli".into()]);
        let d = closure(&["base".to_string(), "ocr".to_string()], &used_by);
        assert_eq!(d.get("base"), Some(&0));
        assert_eq!(d.get("ocr"), Some(&0));
        assert_eq!(d.get("cli"), Some(&1), "cli depends on ocr directly, so depth 1");
        assert_eq!(d.get("codecs"), Some(&1));
    }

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
