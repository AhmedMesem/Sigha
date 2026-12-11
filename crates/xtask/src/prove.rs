//! The prover: a limit is only tested if a test notices when the limit moves.
//!
//! `cargo xtask prove limits [--kind assert|cmp] [--limit N] [--dry] [--root DIR]`
//!
//! For each site the limits law recorded, the prover moves the number the site
//! compares against by one, runs the tests of the package the site lives in, and
//! puts the file back. A site whose tests all still pass did not notice: nobody
//! has driven the code to that limit, whatever the registry says. That is the
//! difference between a witness named in a list and a witness that exists.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(args: &[String]) -> i32 {
    let mut kind = String::from("assert");
    let mut limit = 5usize;
    let mut dry = false;
    let mut only: Option<String> = None;
    let mut skip = 0usize;
    let mut record = false;
    let mut consts_only = false;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    if args.first().map(|a| a.as_str()) == Some("limits") {
        i = 1;
    }
    while i < args.len() {
        match args[i].as_str() {
            "--kind" => {
                i += 1;
                if i < args.len() {
                    kind = args[i].clone();
                }
            }
            "--limit" => {
                i += 1;
                if i < args.len() {
                    limit = args[i].parse().unwrap_or(5);
                }
            }
            "--dry" => dry = true,
            "--record" => record = true,
            "--consts-only" => consts_only = true,
            "--skip" => {
                i += 1;
                if i < args.len() {
                    skip = args[i].parse().unwrap_or(0);
                }
            }
            "--match" => {
                i += 1;
                if i < args.len() {
                    only = Some(args[i].clone());
                }
            }
            "--root" => {
                i += 1;
                if i < args.len() {
                    root = PathBuf::from(&args[i]);
                }
            }
            other => {
                eprintln!("prove: unknown argument `{other}`");
                eprintln!("usage: cargo xtask prove limits [--kind assert|cmp] [--limit N] [--dry] [--root DIR]");
                return 2;
            }
        }
        i += 1;
    }
    // First thing: if an earlier run wrote down a move and did not take it
    // back, take it back now. The intent is on disk, so it survives the process
    // being killed.
    undo_intent(&root);
    // The second way back, for a run killed so hard that no `Drop` ran: the
    // bytes it found are in the guard's originals directory, and the tree is
    // repaired before anything here is allowed to call it clean.
    match recover_before_judging(&root) {
        Ok(repaired) if repaired.is_empty() => {}
        Ok(repaired) => {
            println!(
                "prove: put back {} file(s) a killed run left moved: {}",
                repaired.len(),
                repaired.join(", ")
            );
        }
        Err(e) => {
            eprintln!("prove: {e}; refusing to run over a tree it cannot vouch for");
            return 2;
        }
    }
    // A prover that is killed between moving a number and putting it back
    // leaves the tree changed, and a changed constant can ride into a commit
    // unnoticed. It has: a killed run left `SURFACES_MAX` at 0 and `git add -A`
    // carried it into an unrelated commit, and the history had to be rewritten.
    // So it refuses to start on a dirty tree, and it says so when a backup from
    // an earlier run is still lying around.
    let dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&root)
        .output()
        .ok()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    if dirty {
        eprintln!("prove: the tree is not clean; commit or discard first, or a move will ride into the next commit");
        return 2;
    }
    if let Ok(entries) = std::fs::read_dir("/tmp") {
        let stale: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .filter(|n| n.starts_with("prove-restore-"))
            .collect();
        if !stale.is_empty() {
            eprintln!(
                "prove: {} backup(s) from an earlier run are still in /tmp; check those files against the tree before trusting a run",
                stale.len()
            );
        }
    }
    let files = crate::laws::tree(&root);
    let sites: Vec<crate::laws::Site> = crate::laws::limit_sites(&files)
        .into_iter()
        .filter(|s| s.label.split('|').nth(1) == Some(kind.as_str()))
        .filter(|s| only.as_ref().map(|m| s.label.contains(m.as_str())).unwrap_or(true))
        .filter(|s| !consts_only || s.label.splitn(3, '|').nth(2).and_then(named_const).is_some())
        .collect();
    if sites.is_empty() {
        eprintln!("prove: no `{kind}` sites");
        return 2;
    }
    let sites: Vec<crate::laws::Site> = sites.into_iter().skip(skip).collect();
    let take = sites.len().min(limit);
    println!("prove: {kind}: {} sites, trying {take}", sites.len());
    let (mut noticed, mut silent, mut broke) = (0usize, 0usize, 0usize);
    for site in sites.iter().take(take) {
        let parts: Vec<&str> = site.label.splitn(3, '|').collect();
        if parts.len() != 3 {
            continue;
        }
        let (rel, expr) = (parts[0], parts[2]);
        let path = root.join(rel);
        let Ok(original) = std::fs::read_to_string(&path) else {
            println!("{rel}: unreadable");
            continue;
        };
        // A site that names a limit constant has no number on its own line: the
        // number is where the constant is defined, so that is what moves.
        let inline = flip(&original, expr);
        let named = if inline.is_none() {
            named_const(expr).and_then(|name| {
                let (crel, cline, cflipped) = flip_const(&files, &name)?;
                Some((crel, cline, cflipped))
            })
        } else {
            None
        };
        let (target_rel, line, flipped) = match (inline, named) {
            (Some((line, flipped)), _) => (rel.to_string(), line, flipped),
            (None, Some((crel, cline, cflipped))) => (crel, cline, cflipped),
            (None, None) => {
                println!("{rel}: no number to move in `{expr}`");
                continue;
            }
        };
        let path = root.join(&target_rel);
        let Ok(original_target) = std::fs::read_to_string(&path) else {
            println!("{target_rel}: unreadable");
            continue;
        };
        let _ = &original;
        let flipped = flipped;
        let site_rel = rel.to_string();
        let original = original_target;
        let rel = target_rel.as_str();
        if dry {
            println!("{rel}: would run `{line}`");
            continue;
        }
        // The bytes this file had, kept where a run that is killed outright
        // leaves them for the next one, and a guard for the exits this process
        // still controls.
        let mut guard = match move_file(
            &root,
            &crate::guard::originals_dir(&root, crate::guard::target_dir_from_env().as_deref()),
            rel,
            &flipped,
            original.clone(),
        ) {
            Ok(g) => g,
            Err(e) => {
                println!("{rel}: {e}");
                continue;
            }
        };
        // The tests that could notice live where the behaviour is, which is the
        // site's own package: a cap defined in one crate is exercised by the
        // code that applies it.
        let pkg = package(&site_rel);
        let out = Command::new("cargo")
            .args(["test", "--offline", "-q", "-p", &pkg, "--lib"])
            .current_dir(&root)
            .output();
        if let Err(e) = guard.disarm() {
            eprintln!("prove: {e}; stopping with the tree in the state it is in");
            return 2;
        }
        let verdict = match out {
            Ok(o) if o.status.success() => {
                silent += 1;
                "silent"
            }
            Ok(o) => {
                let text = String::from_utf8_lossy(&o.stderr);
                if text.contains("error[") || text.contains("error: could not compile") {
                    broke += 1;
                    "broke"
                } else {
                    noticed += 1;
                    "noticed"
                }
            }
            Err(_) => "unrunnable",
        };
        if record && verdict == "silent" {
            record_untestable(&root, site, &pkg, &guarded_by(&root, &site_rel, expr));
        }
        println!("{verdict}\t{rel}\t{expr}");
    }
    println!("prove: {kind}: {noticed} noticed, {silent} silent, {broke} broke the build");
    0
}

/// The package a site lives in: `crates/<name>/...` is `<name>`, everything else
/// is the root package.
fn package(rel: &str) -> String {
    match rel.strip_prefix("crates/") {
        Some(rest) => rest.split('/').next().unwrap_or("sigha").to_string(),
        None => "sigha".to_string(),
    }
}

/// Move the first number on the line the expression names by one, and return
/// the line and the whole file with it changed.
fn flip(src: &str, expr: &str) -> Option<(String, String)> {
    for line in src.lines() {
        let norm: String = crate::laws::blank(line)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if norm != expr {
            continue;
        }
        // The number that matters is the one the comparison is against, not an
        // index in a field name: `lh.0 > 0.0` moves the 0.0, not the 0.
        let after = [" <= ", " >= ", " < ", " > ", " == ", " != "]
            .iter()
            .filter_map(|op| line.find(op).map(|i| i + op.len()))
            .min();
        let start = match after.and_then(|i| first_number(&line[i..]).map(|j| i + j)) {
            Some(i) => i,
            None => first_number(line)?,
        };
        let end = line[start..]
            .find(|c: char| !c.is_ascii_digit())
            .map(|i| start + i)
            .unwrap_or(line.len());
        let value: u64 = line[start..end].parse().ok()?;
        // Zero, not one more: a test that sits exactly on the boundary is the
        // rare case, and moving the limit by one only catches that. A limit of
        // zero is a limit no input can satisfy, so anything that runs the guard
        // at all will say so.
        let _ = value;
        // Zero tightens a `<=` and loosens a `>=`, so the direction has to
        // follow the operator: a floor is made impossible by raising it.
        let tight = if line[..start].contains(">=") || line[..start].trim_end().ends_with('>') {
            "1000000"
        } else {
            "0"
        };
        let moved = format!("{}{}", &line[..start], tight);
        let new_line = format!("{}{}", moved, &line[end..]);
        let new_src = src.replacen(line, &new_line, 1);
        return Some((line.to_string(), new_src));
    }
    None
}

/// The limit constant a comparison names, if it names one: the last all-caps
/// identifier in the expression.
fn named_const(expr: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for tok in expr.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if tok.len() < 3 || !tok.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
            continue;
        }
        if !tok.chars().any(|c| c.is_ascii_uppercase()) {
            continue;
        }
        best = Some(tok.to_string());
    }
    best
}

/// Move the number in a constant's initializer by one, and return the file, the
/// definition line and the file with the new value.
fn flip_const(files: &[(String, String)], name: &str) -> Option<(String, String, String)> {
    for (rel, src) in files {
        for line in src.lines() {
            let t = line.trim();
            if !(t.starts_with("const ") || t.starts_with("pub const ")) || !t.contains(name) {
                continue;
            }
            if !t.contains(&format!("{name}:")) {
                continue;
            }
            let eq = t.find('=')?;
            let init = &line[line.find('=')?..];
            let start = first_number(init)?;
            let end = init[start..]
                .find(|c: char| !(c.is_ascii_digit() || c == '_'))
                .map(|i| start + i)
                .unwrap_or(init.len());
            let digits: String = init[start..end].chars().filter(|c| c.is_ascii_digit()).collect();
            let value: u64 = digits.parse().ok()?;
            let _ = eq;
            let abs_start = line.len() - init.len() + start;
            let _ = value;
            let tight = if init[..start].contains(">=") { "1000000" } else { "0" };
            let new_line = format!("{}{}{}", &line[..abs_start], tight, &line[line.len() - init.len() + end..]);
            let new_src = src.replacen(line, &new_line, 1);
            return Some((rel.clone(), line.to_string(), new_src));
        }
    }
    None
}

/// The first number that is a value, not a type suffix or part of a name:
/// `u64` and `lh.0` are skipped, `32` in `n <= 32` is not.
fn first_number(t: &str) -> Option<usize> {
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let prev = if i == 0 { ' ' } else { b[i - 1] };
            if prev.is_ascii_alphanumeric() || prev == '_' || prev == '.' {
                i += 1;
                continue;
            }
            return Some(t.char_indices().nth(i).map(|(o, _)| o).unwrap_or(0));
        }
        i += 1;
    }
    None
}

/// The function a site sits in, which is what the limit protects.
fn guarded_by(root: &Path, rel: &str, expr: &str) -> String {
    let Ok(src) = std::fs::read_to_string(root.join(rel)) else {
        return String::new();
    };
    let blanked = crate::laws::blank(&src);
    let target: String = crate::laws::blank(expr)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut name = String::new();
    for line in blanked.lines() {
        let t = line.trim();
        for lead in ["pub fn ", "pub(crate) fn ", "fn "] {
            if let Some(rest) = t.strip_prefix(lead) {
                let ident: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !ident.is_empty() {
                    name = ident;
                }
            }
        }
        let norm: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if norm == target {
            return name;
        }
    }
    name
}

/// Write, next to the site, that no test drives it. The reason says how that was
/// measured, because "untested" and "not tested by the package's own tests" are
/// different claims.
fn record_untestable(root: &Path, site: &crate::laws::Site, pkg: &str, guarded: &str) {
    let path = root.join("gates/laws/limits.txt");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let key = site.key();
    let mut out = String::new();
    for line in text.lines() {
        let this_key = line.split('\t').next().unwrap_or("");
        if this_key.trim() == key {
            let reason = format!(
                "untestable: no test of `{pkg}` reaches {} (proved by moving the limit)",
                if guarded.is_empty() { "this guard" } else { guarded }
            );
            out.push_str(&format!("{key}\t{reason}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    let _ = std::fs::write(&path, out);
}

/// Where a run writes down what it is about to change, before changing it.
/// This exists because a run that was killed mid-move once left `SURFACES_MAX`
/// at 0 in the tree and `git add -A` carried it into an unrelated commit, which
/// had to be rewritten: the note is on disk, so the way back outlives the
/// process that wrote it.
const INTENT: &str = "/tmp/prove-intent.txt";

/// Move one file's bytes and hold the way back open while the tests run.
///
/// The bytes are kept before the write, so a run that is killed outright leaves
/// them for the next one; the guard covers a panic or an early return, which the
/// loop's own put-back would never reach.
fn move_file<'a>(
    root: &'a Path,
    orig_dir: &Path,
    rel: &str,
    flipped: &str,
    original: String,
) -> Result<crate::guard::Restore<'a>, String> {
    crate::guard::record_originals(root, orig_dir, &[rel.to_string()])?;
    let guard = crate::guard::Restore::arm(root, rel, original);
    std::fs::write(root.join(rel), flipped).map_err(|e| format!("cannot write {rel}: {e}"))?;
    Ok(guard)
}

/// Put back anything a killed run left moved, before the tree is judged.
fn recover_before_judging(root: &Path) -> Result<Vec<String>, String> {
    let orig_dir = crate::guard::originals_dir(root, crate::guard::target_dir_from_env().as_deref());
    recover_before_judging_in(root, &orig_dir)
}

/// The same repair, against the directory the caller resolved. The test needs
/// this half: it makes its own scratch root and must not reach into whatever
/// target directory the process happened to be started with.
fn recover_before_judging_in(root: &Path, orig_dir: &Path) -> Result<Vec<String>, String> {
    crate::guard::recover_originals(root, orig_dir)
}

/// Put back every move an earlier run wrote down and did not take back.
fn undo_intent(root: &Path) {
    let Ok(text) = std::fs::read_to_string(INTENT) else { return };
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(backup), Some(rel)) = (parts.next(), parts.next()) else { continue };
        let path = root.join(rel.trim());
        let Ok(original) = std::fs::read_to_string(backup) else { continue };
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        if current != original
            && std::fs::write(&path, &original).is_ok() {
                println!("prove: put back {rel} from an earlier run that was killed mid-move");
            }
    }
    let _ = std::fs::write(INTENT, "");
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-prove-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// The defect this pins: a killed run left `SURFACES_MAX` at 0 in the tree
    /// and `git add -A` carried it into an unrelated commit.
    #[test]
    fn a_move_is_taken_back_when_the_run_leaves_early() {
        let root = scratch("guard");
        let file = root.join("a.rs");
        let original = "const N: usize = 4;\n";
        std::fs::write(&file, original).expect("write");
        {
            let guard = move_file(
                &root,
                &crate::guard::originals_dir(&root, None),
                "a.rs",
                "const N: usize = 0;\n",
                original.to_string(),
            )
            .expect("move");
            assert_eq!(std::fs::read_to_string(&file).expect("read"), "const N: usize = 0;\n");
            drop(guard);
        }
        assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
    }

    #[test]
    fn a_move_an_earlier_run_left_behind_is_put_back_before_the_tree_is_judged() {
        let root = scratch("recover");
        let file = root.join("a.rs");
        let original = "const N: usize = 4;\n";
        std::fs::write(&file, original).expect("write");
        let orig_dir = crate::guard::originals_dir(&root, None);
        crate::guard::record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "const N: usize = 0;\n").expect("killed mid-move");
        let repaired = recover_before_judging_in(&root, &orig_dir).expect("recover");
        assert_eq!(repaired, vec!["a.rs".to_string()]);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
    }
}
