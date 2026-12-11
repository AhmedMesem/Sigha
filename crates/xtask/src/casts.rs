//! `casts`: every **proven narrowing cast** - each one clippy can prove can lose
//! bits - by name.
//!
//! `castwrite` counts the narrowings in the writers, and `limits` counts the
//! ceilings that guard them. Neither sees the cast in the middle of a reader
//! that nobody wrote a reason beside, and there are 1831 of those. The point of
//! this list is not to fix them: it is that the number is written down, the
//! count may only go down, and a cast that appears tomorrow has to say why it
//! is safe - with a ceiling that makes it safe, or with the reason it cannot
//! lose a bit at all.
//!
//! The sites come from clippy and not from `laws`' scanner on purpose. The
//! scanner reads tokens and has no types: `count_ones() as u16` and `n as u16`
//! look the same to it. Clippy has the types, so `cast_possible_truncation` is
//! a fact about the program rather than a guess about its text.
//!
//! ```text
//! cargo xtask casts            check the tree against gates/laws/casts.txt
//! cargo xtask casts --write    rewrite the list from the tree, keeping reasons
//! cargo xtask casts --log F    check a captured clippy run instead of running one
//! ```
//!
//! A row is `path::fn | the code on the line` and a reason, one of:
//!
//! - `limit: <the ceiling>` - a guard makes it safe, and this names the guard.
//! - `cannot: <why>` - it cannot lose a bit, and this says why in a sentence
//!   somebody can check: "a u16 has 16 bits" and not "it is fine".
//! - `pending: <what is missing>` - nobody has looked, and this says what would
//!   have to be known first. Allowed, and counted. A guard that only covers a
//!   different variable, a lower bound, or a check on the cast's own line is
//!   `pending:` and not safe: "the guard is the cast's own line" means there is
//!   no guard.
//! - `not-a-cast-risk: <why>` - clippy sees it and it cannot lose a bit: a cast
//!   on a constant, or a widening. Not the same claim as `pending:`, and not
//!   allowed to be written as one.
//! - `legacy: not examined` - it was here when the list was cut and nobody has
//!   looked. The count of these may only go down.
//!
//! The line text is part of the key, so a row whose line changed at all shows up
//! as one `new` and one `dead`, not as an edit. That is deliberate: the key is
//! the statement, not the place. It also means a `rustfmt` run that re-wraps a
//! line prints a new/dead pair that is not a change in what the code does - when
//! the noise shows up, it is that, and the fix is to re-key the row.

use std::collections::{BTreeMap, BTreeSet};

const LINT: &str = "clippy::cast_possible_truncation";
const LIST: &str = "gates/laws/casts.txt";

/// The rows that say nobody has looked. Measured on `ee5c246`: 2012 sites
/// clippy names, 1970 rows once the casts that share a function and a line are
/// one row, and all of them legacy. The number may only go down, and lowering
/// it is a repair while raising it is a decision that has to be written here.
/// The first pass down is the 172 rows `castwrite` already holds and the 9 that
/// `limits` does: they get their reasons, and this pin follows them to 1789.
const LEGACY_PIN: usize = 1772;

const USAGE: &str = "usage: cargo xtask casts [--check] [--write] [--log FILE]";

/// One cast, as the tree has it: the key it is written down under, and the
/// reason the list gives, if any.
struct Site {
    key: String,
}

pub fn run(args: &[String]) -> i32 {
    let mut write = false;
    let mut log: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--write" => write = true,
            "--log" => {
                i += 1;
                match args.get(i) {
                    Some(v) => log = Some(v.clone()),
                    None => {
                        eprintln!("{USAGE}");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("casts: unknown argument `{other}`");
                eprintln!("{USAGE}");
                return 2;
            }
        }
        i += 1;
    }
    let text = match log {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("casts: could not read {path}: {e}");
                return 2;
            }
        },
        None => match capture() {
            Ok(t) => t,
            Err(code) => return code,
        },
    };
    let sites = sites(&text);
    let root = crate::repo_root().unwrap_or_else(|| ".".into());
    let path = root.join(LIST);
    let rows = read_rows(&path);
    if write {
        return write_list(&path, &rows, &sites);
    }
    check(&rows, &sites)
}

/// Run clippy with the one lint this list is about.
///
/// `clippy-sites`' capture runs the default set, and `cast_possible_truncation`
/// is pedantic: a run without the flag below finds zero of them, which on a warm
/// `target/` looks exactly like a tree with no casts. The flag is also what makes
/// cargo re-check the crates - diagnostics are emitted when a crate is built, not
/// replayed from a cache - so this command costs a clippy pass every time it runs.
fn capture() -> Result<String, i32> {
    // The cache is keyed by the tree. Cargo's diagnostics are replayed from the
    // target directory, and a target directory shared between worktrees answers
    // for whichever tree last built it: measured on 11 December, the same tree
    // with the same shared CARGO_TARGET_DIR gave 1926 rows and 48 dead (a
    // refusal), and after `touch crates/sigha-base/src/lib.rs` on the same tree it
    // gave 1972 and zero dead. The number was another worktree's. So the target
    // directory is the one inside this repository and nothing else, and an
    // inherited value is named rather than obeyed.
    let root = crate::repo_root().unwrap_or_else(|| ".".into());
    let own = root.join("target");
    if let Ok(inherited) = std::env::var("CARGO_TARGET_DIR")
        && std::path::Path::new(&inherited) != own
    {
        eprintln!(
            "casts: ignoring CARGO_TARGET_DIR={inherited}; clippy replays diagnostics from the target directory, and a shared one answers for another worktree. Using {}",
            own.display()
        );
    }
    let out = std::process::Command::new("cargo")
        .args([
            "clippy",
            "--offline",
            "--workspace",
            "--all-targets",
            "--message-format=json",
            "--",
            "--cap-lints",
            "warn",
            "-W",
            "clippy::cast_possible_truncation",
        ])
        .current_dir(&root)
        .env("CARGO_TARGET_DIR", &own)
        .output();
    match out {
        Ok(o) => {
            if !o.status.success() {
                eprintln!("casts: clippy exited {} - the count is from a failed run", o.status.code().unwrap_or(-1));
                return Err(1);
            }
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        }
        Err(e) => {
            eprintln!("casts: could not run cargo: {e}");
            Err(2)
        }
    }
}

/// Every site clippy named, deduped on the line it is on, keyed the way the list
/// writes it down. Two casts with the same key are one row with a count: they
/// are the same statement, and two rows would say there are two places.
fn sites(text: &str) -> Vec<Site> {
    let mut seen: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut out: Vec<Site> = Vec::new();
    for (file, line, code, _body) in crate::clippy_sites::collect(text, &[]) {
        if code != LINT {
            continue;
        }
        if !seen.insert((file.clone(), line)) {
            continue;
        }
        // No `as usize`: a cast here would be a row in the list this command
        // writes, and a list that has to record its own tool is a list nobody
        // can read.
        let Some(at) = usize::try_from(line).ok() else { continue };
        let src = std::fs::read_to_string(&file).unwrap_or_default();
        let lines: Vec<&str> = src.split('\n').collect();
        let text_of = lines.get(at - 1).copied().unwrap_or("").trim();
        let key = match crate::laws::enclosing_fn(&src, at) {
            Some(f) => format!("{file}::{f} | {text_of}"),
            // No function around it: the line is the only name it has. The
            // rewrite prints these rather than inventing a name for them.
            None => format!("{file}:{line}"),
        };
        out.push(Site { key });
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for s in &out {
        *counts.entry(s.key.clone()).or_insert(0) += 1;
    }
    for s in out.iter_mut() {
        if counts[&s.key] > 1 {
            s.key = format!("{} x{}", s.key, counts[&s.key]);
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    // The two rows of a repeated key say the same thing; keeping both would put
    // the same line in the file twice and count it twice.
    out.dedup_by(|a, b| a.key == b.key);
    out
}

/// Whether a row is test code: a path under `tests/`, a `_tests.rs` file, or a
/// module marked `#[cfg(test)]`.
fn is_test(key: &str) -> bool {
    let file = key.split("::").next().unwrap_or(key).split(':').next().unwrap_or(key);
    if file.starts_with("tests/") || file.contains("/tests/") || file.ends_with("_tests.rs") || file.ends_with("_test.rs") {
        return true;
    }
    let src = std::fs::read_to_string(file).unwrap_or_default();
    match (src.find("#[cfg(test)]"), key.find(" | ")) {
        (Some(at), Some(_)) => {
            // The function name in the key is enough to place it: everything
            // after the `#[cfg(test)]` marker is the test module.
            let name = key.split("::").nth(1).unwrap_or("").split(" |").next().unwrap_or("");
            !name.is_empty() && src[at..].contains(&format!("fn {name}"))
        }
        _ => false,
    }
}

/// Whether a `cannot:` names something a reader can go and check: a source
/// line, or an identifier in backticks.
fn names_a_place(reason: &str) -> bool {
    let body = reason.trim_start_matches("cannot:");
    let mut word = String::new();
    let mut words: Vec<String> = Vec::new();
    for c in body.chars() {
        if c.is_ascii_alphanumeric() || "/._-".contains(c) {
            word.push(c);
        } else {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    let file_line = words.iter().any(|w| match w.rsplit_once(':') {
        Some((f, n)) => f.ends_with(".rs") && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()),
        None => false,
    });
    let invariant = body.contains('`') && body.matches('`').count() >= 2;
    file_line || invariant
}

/// The list, as rows of (key, reason).
fn read_rows(path: &std::path::Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let l = line.trim_end();
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let mut it = l.splitn(2, '\t');
        let key = it.next().unwrap_or("").trim().to_string();
        let reason = it.next().unwrap_or("").trim().to_string();
        if !key.is_empty() {
            out.insert(key, reason);
        }
    }
    out
}

fn check(rows: &BTreeMap<String, String>, sites: &[Site]) -> i32 {
    let now: BTreeSet<&str> = sites.iter().map(|s| s.key.as_str()).collect();
    let new: Vec<&&str> = now.iter().filter(|k| !rows.contains_key(**k)).collect();
    let dead: Vec<&String> = rows.keys().filter(|k| !now.contains(k.as_str())).collect();
    let legacy = rows.values().filter(|r| r.starts_with("legacy:")).count();
    let bad: Vec<(&String, &String)> = rows
        .iter()
        .filter(|(_, r)| {
            !(r.starts_with("limit:")
                || r.starts_with("cannot:")
                || r.starts_with("pending:")
                || r.starts_with("not-a-cast-risk:")
                || r.starts_with("legacy:"))
        })
        .collect();
    // `cannot:` is the one reason that turns "nobody looked" into "this cannot
    // happen", and it is only worth writing when it names the place the claim
    // can be checked: the guard, the invariant, or the line. A `cannot:` with no
    // name is a slogan with a colon after it.
    let vague: Vec<(&String, &String)> = rows
        .iter()
        .filter(|(_, r)| r.starts_with("cannot:") && !names_a_place(r))
        .collect();
    // Production and test counted apart: 669 of the rows are test code, and a
    // number that mixes them cannot show production getting better. The test
    // rows stay in the list on purpose - a test that computes a wrong value in
    // silence is worse than a test that is not there - but they are not allowed
    // to hide the production count behind their own.
    let test = sites.iter().filter(|s| is_test(&s.key)).count();
    println!(
        "casts: {} proven narrowing casts ({} production, {} test), {} in the list, {} not in the \
         list, {} dead, {} legacy (pin {LEGACY_PIN})",
        sites.len(),
        sites.len() - test,
        test,
        rows.len(),
        new.len(),
        dead.len(),
        legacy
    );
    for k in &new {
        eprintln!("casts: new    {k}");
    }
    for k in &dead {
        eprintln!("casts: gone   {k}");
    }
    for (k, r) in &bad {
        eprintln!(
            "casts: reason {k} says `{r}`; a row says limit:, cannot:, pending: or legacy:"
        );
    }
    for (k, r) in &vague {
        eprintln!(
            "casts: reason {k} says `{r}`; a `cannot:` names the place it can be checked - a \
             `file.rs:123` or an invariant in backticks"
        );
    }
    let mut ok = true;
    // A count of zero is a failure, not a clean tree. The first version of this
    // command ran clippy without `-W clippy::cast_possible_truncation` and found
    // zero sites, which reads exactly like a tree with no casts: a measurement
    // of nothing, dressed as a measurement. There is no legitimate zero here.
    if sites.is_empty() {
        ok = false;
        eprintln!(
            "casts: zero sites. The rule did not fire, so nothing was measured - the lint is \
             probably not enabled in the run that produced this. A gate that counts zero is a \
             gate that counted nothing"
        );
    }
    if !new.is_empty() || !dead.is_empty() || !bad.is_empty() || !vague.is_empty() {
        ok = false;
        eprintln!(
            "casts: a cast that is not in gates/laws/casts.txt is a cast nobody said why it is \
             safe; a row the tree no longer has is a list that stopped being true"
        );
        eprintln!("casts: the list is rewritten by: cargo xtask casts --write");
    }
    if legacy > LEGACY_PIN {
        ok = false;
        eprintln!(
            "casts: {legacy} rows say nobody has looked, past the pin of {LEGACY_PIN}; a new cast \
             has to say why it is safe"
        );
    }
    if legacy < LEGACY_PIN {
        // A ceiling that stays where it was while the tree moved measures
        // nothing. A row that stopped being legacy is a repair, and the repair
        // lowers the pin in the same change.
        ok = false;
        eprintln!(
            "casts: {legacy} rows say nobody has looked, below the pin of {LEGACY_PIN}; the pin \
             comes down with the rows, in the same change"
        );
    }
    if ok {
        0
    } else {
        1
    }
}

/// Rewrite the list from the tree. A key that is still there keeps the reason it
/// had; a key that is new gets `legacy: not examined` and is printed, so the
/// diff says which rows arrived; a key that is gone is printed and dropped.
fn write_list(
    path: &std::path::Path,
    rows: &BTreeMap<String, String>,
    sites: &[Site],
) -> i32 {
    let now: BTreeSet<&str> = sites.iter().map(|s| s.key.as_str()).collect();
    let mut out = String::from(
        "# Every cast clippy can prove can lose bits, and why it is safe.\n\
         #\n\
         # A row says `limit:` with the ceiling that makes it safe, `cannot:` with the reason it\n\
         # cannot lose a bit, or `legacy: not examined` for one nobody has looked at. The legacy\n\
         # count may only go down. Rewritten by `cargo xtask casts --write`.\n",
    );
    let mut arrived = 0usize;
    let mut left = 0usize;
    for k in rows.keys() {
        if !now.contains(k.as_str()) {
            left += 1;
            eprintln!("casts: gone   {k}");
        }
    }
    for key in &now {
        match rows.get(*key) {
            Some(r) => {
                out.push_str(key);
                out.push('\t');
                out.push_str(r);
                out.push('\n');
            }
            None => {
                arrived += 1;
                eprintln!("casts: new    {key}");
                out.push_str(key);
                out.push_str("\tlegacy: not examined\n");
            }
        }
    }
    if let Err(e) = std::fs::write(path, out) {
        eprintln!("casts: cannot write {}: {e}", path.display());
        return 2;
    }
    println!(
        "casts: {} rows written, {arrived} new, {left} gone",
        now.len()
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LEGACY_PIN` rows that say nobody has looked, and the same set of casts
    /// on the tree: the one shape `check` calls green.
    fn green() -> (BTreeMap<String, String>, Vec<Site>) {
        let mut rows = BTreeMap::new();
        for i in 0..LEGACY_PIN {
            rows.insert(format!("src/x.rs:{}::f", i), "legacy: not examined".to_string());
        }
        let sites = rows.keys().map(|k| Site { key: k.clone() }).collect();
        (rows, sites)
    }

    /// A cast the list does not have is a cast nobody said why it is safe, and a
    /// row the tree no longer has is a list that stopped being true. Both refuse.
    /// The green case runs too, because a check that refuses everything passes
    /// the first two assertions and fails this one.
    #[test]
    fn an_unlisted_cast_and_a_dead_row_are_both_refused() {
        let (rows, sites) = green();
        assert_eq!(check(&rows, &sites), 0, "the tree the list describes was refused");

        let mut more = sites.iter().map(|s| Site { key: s.key.clone() }).collect::<Vec<_>>();
        more.push(Site { key: "src/x.rs:9999::g".to_string() });
        assert_eq!(check(&rows, &more), 1, "an unlisted narrowing cast was accepted");

        let fewer = sites[1..].iter().map(|s| Site { key: s.key.clone() }).collect::<Vec<_>>();
        assert_eq!(check(&rows, &fewer), 1, "a row the tree no longer has was accepted");

        let mut vague = rows.clone();
        vague.insert("src/x.rs:0::f".to_string(), "because it is fine".to_string());
        assert_eq!(check(&vague, &sites), 1, "a reason that is not one was accepted");
    }
}
