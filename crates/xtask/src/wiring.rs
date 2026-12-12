//! Every check in `xtask` is called by a workflow, or it is a document.
//!
//! `matrix --check` existed, `CONTRIBUTING.md` listed it in the table of checks,
//! and no workflow ran it. `#142` merged a checker that reads six columns beside
//! data that has seven, `cargo check` passed because both files build, and `main`
//! was red on a gate that never ran. A check nothing calls is not a weaker gate,
//! it is a sentence.
//!
//! The list of checks is read from the dispatch in `main.rs` and from each
//! module's own source: a subcommand whose module reads `--check` has a check
//! mode. The workflows are read from `.github/workflows/*.yml`. A check whose
//! subcommand appears in no workflow is a failure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SRC: &str = "crates/xtask/src";
/// A check no workflow runs, with the reason written down. A row here whose
/// check *is* wired is stale and fails, so the list cannot outlive its reasons.
const UNWIRED: &str = "gates/wiring.tsv";
const WORKFLOWS: &str = ".github/workflows";

/// The `(subcommand, module)` pairs `main.rs` dispatches.
fn dispatch(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(SRC).join("main.rs");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("Some(\"") else {
            continue;
        };
        let Some((name, after)) = rest.split_once("\")") else {
            continue;
        };
        let Some(call) = after.split_once("std::process::exit(") else {
            continue;
        };
        let Some((module, _)) = call.1.split_once("::") else {
            continue;
        };
        let module = module.trim().to_string();
        if !module.is_empty() && module.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push((name.to_string(), module));
        }
    }
    Ok(out)
}

/// Every subcommand that has a `--check` mode, read from its own module.
fn checks(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (name, module) in dispatch(root)? {
        let path = root.join(SRC).join(format!("{module}.rs"));
        if let Ok(text) = std::fs::read_to_string(&path)
            && text.contains("\"--check\"")
        {
            out.push((name, module));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// The modules a module calls: `crate::<module>::<fn>(` in its own source.
///
/// A command another command runs is reached from CI the same way a command a
/// workflow names is: something that runs in the workflow calls it in process.
/// Without this, `cargo xtask tables --check` calling `laws::run` and the other
/// five would read as six checks nothing runs, and the honest repair would be
/// six declarations in `gates/wiring.tsv` saying "another command runs me",
/// which nothing checks. This reads the call instead of trusting a row.
fn calls(root: &Path, module: &str) -> Result<Vec<String>, String> {
    let path = root.join(SRC).join(format!("{module}.rs"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("crate::") {
        let rest = &text[at + "crate::".len()..];
        let Some((callee, after)) = rest.split_once("::") else {
            continue;
        };
        if callee.is_empty() || !callee.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if callee == module || out.iter().any(|m| m == callee) {
            continue;
        }
        // A call, not a path: `crate::gates::CLIPPY_PIN` names a constant and
        // runs nothing, `crate::laws::run(..)` runs the check.
        if after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && after
                .find('(')
                .is_some_and(|p| after[..p].chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            out.push(callee.to_string());
        }
    }
    out.sort();
    Ok(out)
}

fn workflows(root: &Path) -> Result<String, String> {
    let dir = root.join(WORKFLOWS);
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yml") | Some("yaml")))
        .collect();
    paths.sort();
    let mut out = String::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push_str(&text);
        out.push('\n');
    }
    Ok(out)
}


/// `cargo test ... -p <pkg> --test <name>` in a workflow whose target the tree no
/// longer has.
///
/// The two that made this exist were both green in `verify.yml` and red on the
/// landing: `-p sigha-codecs --test scalar_path` in `macos.yml` (the file was
/// removed with the tests no slice names) and `-p sigha-matrix-check --test
/// audio_rows` in `verify.yml`, where `|| true` meant the step ran nothing and
/// said nothing. A step that names a target the tree does not have is a step
/// that measured nothing, and the wiring gate is where that is a failure.
fn missing_test_targets(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let dir = root.join(WORKFLOWS);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yml") | Some("yaml")))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            if !words.contains(&"test") {
                continue;
            }
            let pkg = words
                .iter()
                .position(|w| *w == "-p")
                .and_then(|i| words.get(i + 1))
                .map(|w| w.trim_matches('"').to_string());
            let target = words
                .iter()
                .position(|w| *w == "--test")
                .and_then(|i| words.get(i + 1))
                .map(|w| w.trim_matches('"').to_string());
            let (Some(pkg), Some(target)) = (pkg, target) else { continue };
            if target.starts_with('$') || pkg.starts_with('$') {
                continue;
            }
            let crate_dir = root.join("crates").join(&pkg);
            let candidates = [
                crate_dir.join("tests").join(format!("{target}.rs")),
                root.join("tests").join(format!("{target}.rs")),
            ];
            if !candidates.iter().any(|c| c.exists()) {
                out.push(format!(
                    "{name}:{} runs `-p {pkg} --test {target}` and the tree has no such test target",
                    n + 1
                ));
            }
        }
    }
    out
}

/// Paths a workflow names that the tree does not have.
///
/// `verify.yml` printed the hash of `crates/sigha-matrix-check/fixtures/audio/
/// m4a.m4a` under `set -euo pipefail`, and the directory went with the tests no
/// slice names: the job failed before a single check ran. A workflow that names
/// a path the tree does not have is a red landing that reads like a broken
/// change.
///
/// Only unquoted words are read. A path inside `echo "..."` is prose a person
/// reads, not a file the step opens, and `$VAR/...` is built at run time, so
/// neither is a claim this can check.
fn missing_workflow_paths(root: &Path) -> Vec<String> {
    const ROOTS: [&str; 9] = [
        "crates/", "tests/", "fixtures/", "gates/", "docs/", "tools/", "examples/", "src/", ".github/",
    ];
    let mut out = Vec::new();
    let dir = root.join(WORKFLOWS);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yml") | Some("yaml")))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let mut bare = String::new();
            let mut quote: Option<char> = None;
            for c in line.chars() {
                match quote {
                    Some(q) if c == q => quote = None,
                    Some(_) => {}
                    None if c == '"' || c == '\'' => quote = Some(c),
                    None => bare.push(c),
                }
            }
            for word in bare.split_whitespace() {
                // `d=crates/...` names the path on the right: the step opens it.
                let word = word.rsplit('=').next().unwrap_or(word);
                let word = word.trim_matches(|c: char| c == ',' || c == ';' || c == ')' || c == '(');
                if !ROOTS.iter().any(|r| word.starts_with(r)) {
                    continue;
                }
                if word.contains('$') || word.contains('*') || word.contains('{') || word.contains('}') {
                    continue;
                }
                let candidate = word.trim_end_matches('/');
                if candidate.is_empty() || candidate.contains(':') {
                    continue;
                }
                if !root.join(candidate).exists() {
                    out.push(format!("{name}:{} names `{candidate}`, which the tree does not have", n + 1));
                }
            }
        }
    }
    out
}

/// The verdict: which `--check` modes no workflow runs, and every disagreement
/// between that set and the declared reasons.
///
/// It is a function so a test can hand it a check no workflow calls: a wiring
/// gate nobody has seen refuse is a gate nobody knows works, and this one had no
/// Who reaches each check: a workflow by name, or another check that calls it.
///
/// `None` is a workflow naming the command; `Some(other)` is the check whose
/// module calls this one.
type Wired = BTreeMap<String, Option<String>>;

/// test at all until it did.
fn verdict(
    checks: &[(String, String)],
    wired: &Wired,
    reasons: &[(String, String)],
) -> (Vec<String>, Vec<String>) {
    let mut missing: Vec<String> = Vec::new();
    for (name, _) in checks {
        if !wired.contains_key(name) {
            missing.push(name.clone());
        }
    }
    let mut failures: Vec<String> = Vec::new();
    for name in &missing {
        if !reasons.iter().any(|(n, _)| n == name) {
            failures.push(format!(
                "`cargo xtask {name} --check` exists and no workflow runs it, and {UNWIRED} gives no reason"
            ));
        }
    }
    for (name, _) in reasons {
        if !checks.iter().any(|(n, _)| n == name) {
            failures.push(format!(
                "{UNWIRED} names `{name}` and `xtask {name}` has no `--check` mode"
            ));
        } else if !missing.contains(name) {
            failures.push(format!(
                "{UNWIRED} names `{name}` as unwired, and something runs it now"
            ));
        }
    }
    (missing, failures)
}

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check = true,
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(d) => root = PathBuf::from(d),
                    None => {
                        eprintln!("wiring: --root needs a directory");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("wiring: unknown argument `{other}`");
                return 2;
            }
        }
        i += 1;
    }

    let checks = match checks(&root) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("wiring: {e}");
            return 2;
        }
    };
    let text = match workflows(&root) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("wiring: {e}");
            return 2;
        }
    };

    // What each module calls, once: the graph below asks this question for every
    // pair of checks.
    let mut invoked: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, module) in &checks {
        if invoked.contains_key(module) {
            continue;
        }
        match calls(&root, module) {
            Ok(v) => {
                invoked.insert(module.clone(), v);
            }
            Err(e) => {
                eprintln!("wiring: {e}");
                return 2;
            }
        }
    }
    let mut wired: Wired = BTreeMap::new();
    for (name, _) in &checks {
        if text.contains(&format!("xtask {name}")) {
            wired.insert(name.clone(), None);
        }
    }
    // The chain is followed to the end: a workflow naming `tables` wires the six
    // checks `tables` calls, and anything one of those calls in turn.
    loop {
        let mut grew = false;
        for (name, module) in &checks {
            if wired.contains_key(name) {
                continue;
            }
            let caller = checks.iter().find(|(other, other_module)| {
                wired.contains_key(other)
                    && invoked
                        .get(other_module)
                        .map(|called| called.iter().any(|m| m == module))
                        .unwrap_or(false)
            });
            if let Some((other, _)) = caller {
                wired.insert(name.clone(), Some(other.clone()));
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }

    let declared = match std::fs::read_to_string(root.join(UNWIRED)) {
        Ok(text) => text,
        Err(_) => {
            eprintln!("wiring: {UNWIRED} is missing; every check that no workflow runs needs a reason");
            return 2;
        }
    };
    let mut reasons: Vec<(String, String)> = Vec::new();
    for line in declared.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 {
            eprintln!("wiring: {UNWIRED}: a row is `name<TAB>reason`: {line}");
            return 2;
        }
        reasons.push((f[0].to_string(), f[1].to_string()));
    }

    let (missing, mut failures) = verdict(&checks, &wired, &reasons);
    failures.extend(missing_test_targets(&root));
    failures.extend(missing_workflow_paths(&root));
    println!(
        "wiring: {} subcommands with a `--check` mode, {} reached by a workflow, {} declared unwired",
        checks.len(),
        checks.len() - missing.len(),
        missing.len()
    );
    for (name, _) in &checks {
        if let Some(Some(caller)) = wired.get(name) {
            println!(
                "wiring: `{name} --check` is reached by `cargo xtask {caller} --check`, which a workflow runs"
            );
        }
    }
    for name in &missing {
        if let Some((_, why)) = reasons.iter().find(|(n, _)| n == name) {
            println!("wiring: `{name} --check` is declared unwired: {why}");
        }
    }
    for f in &failures {
        eprintln!("wiring: {f}");
    }
    if failures.is_empty() {
        return 0;
    }
    if check {
        1
    } else {
        0
    }
}
