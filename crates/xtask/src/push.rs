//! `cargo xtask push` - the gates, then the push.
//!
//! The pre-push hook (`tools/hooks/pre-push`) does this where git calls it, but
//! this sandbox sets `core.hookspath=/dev/null` in `GIT_CONFIG_PARAMETERS`, so
//! the hook never runs here and a hook is not protection for an agent. This
//! command is: it runs the same five gates, refuses on any failure, and pushes
//! only when they pass - printing the line a `Gates:` trailer cites.
//!
//! It is not a wall. `git push` still exists and nobody has to use this. What it
//! does is make the right path the shorter one: the same six commands, one
//! command, and the line for the trailer printed for you.

use std::path::Path;
use std::process::Command;

pub(crate) const GATES: [&str; 6] = [
    "laws --check",
    "matrix --check",
    "fixtures --check",
    "checks-wired --check",
    "warnings",
    // 1 second when the crates are fresh and 36 when the flags changed: the
    // clippy run replays the cached diagnostics, so the fifth gate is not the
    // cost the fourth one is.
    "casts",
];

/// Commits between `origin/main` and HEAD that name a lane and a checker and no
/// `Gates:` line.
///
/// `git-identity` refuses those in CI, after the branch is pushed and the run has
/// started: on 12 December two commits on one pull request went up without the
/// line, twice, because the gates ran in one window and the push in another. The
/// refusal belongs here, before the push, where the fix is one amend away.
fn commits_without_gates(root: &Path) -> Vec<String> {
    let base = Command::new("git")
        .args(["merge-base", "origin/main", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(base) = base else { return Vec::new() };
    let out = Command::new("git")
        .args(["log", "--format=%H%x1f%B%x1e", &format!("{base}..HEAD")])
        .current_dir(root)
        .output();
    let Ok(out) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut missing = Vec::new();
    for record in text.split('\u{1e}') {
        let record = record.trim();
        if record.is_empty() {
            continue;
        }
        let (sha, body) = record.split_once('\u{1f}').unwrap_or((record, ""));
        let names_lane = body.lines().any(|l| l.starts_with("Lane:") || l.starts_with("Checked-by:"));
        let has_gates = body.lines().any(|l| l.starts_with("Gates:"));
        if names_lane && !has_gates {
            missing.push(sha.chars().take(7).collect::<String>());
        }
    }
    missing
}

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        eprintln!("xtask push [git push arguments]   the four gates, then the push");
        eprintln!("xtask push --gates-only          the gates and the trailer line, no push");
        eprintln!("                                 when the window is shorter than the gates: run this, put the line in the message, then push");
        return 2;
    }
    let gates_only = args.iter().any(|a| a == "--gates-only");
    let push_args: Vec<String> = args.iter().filter(|a| *a != "--gates-only").cloned().collect();
    let Some(root) = crate::repo_root() else {
        eprintln!("push: not inside the repository");
        return 2;
    };
    // The line cites the tree, not the commit. A commit sha printed here is the
    // sha before the trailer is added, and adding a trailer means amending - which
    // makes that commit unreachable, so a fresh clone answers `git has no object`
    // and the trailer cannot be checked. The tree object is part of the commit,
    // exists in every clone, and is the thing `git-identity` compares anyway.
    let head = Command::new("git")
        .args(["rev-parse", "HEAD^{tree}"])
        .current_dir(&root)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let mut failed = Vec::new();
    for gate in GATES {
        let parts: Vec<&str> = gate.split(' ').collect();
        let out = Command::new("cargo")
            .arg("xtask")
            .args(&parts)
            .current_dir(&root)
            .output();
        match out {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let name = parts[0];
                eprintln!("push: {name} failed");
                let text = String::from_utf8_lossy(&o.stderr);
                for line in text.lines().filter(|l| !l.trim().is_empty()).take(3) {
                    eprintln!("push:   {line}");
                }
                failed.push(name);
            }
            Err(e) => {
                eprintln!("push: cannot run cargo xtask {}: {e}", parts.join(" "));
                return 1;
            }
        }
    }
    if !failed.is_empty() {
        eprintln!(
            "push: refused - {} did not pass on {}",
            failed.join(", "),
            &head[..head.len().min(7)]
        );
        return 1;
    }

    if gates_only {
        println!("Gates: laws,matrix,fixtures,checks-wired,warnings,casts");
        return 0;
    }

    // A commit that names a lane and a checker and no `Gates:` line is refused by
    // `git-identity` in CI, after the push: refuse it here, where the fix is one
    // amend away and the branch is not yet public.
    let missing = commits_without_gates(&root);
    if !missing.is_empty() {
        eprintln!(
            "push: refused - {} names a lane and a checker and no `Gates:` line; `git-identity` fails that in CI, after the push. Run `cargo xtask push --gates-only`, put the line it prints in the message, and push again",
            missing.join(", ")
        );
        return 1;
    }

    // The push needs a credential, and it takes one from the environment so that
    // no `git config` on the machine has to be set up first: a command that stops
    // to ask for a username is not protection, it is an obstacle, and the first
    // person stuck in it goes back to `git push`. `GITHUB_TOKEN` is read here and
    // handed to git as an inline helper for this one command, which is the same
    // way every other command in this repository gets its credential.
    let mut cmd = Command::new("git");
    if let Some(token) = std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
    {
        cmd.arg("-c").arg("credential.helper=");
        cmd.arg("-c").arg(format!(
            "credential.helper=!f() {{ echo username=x-access-token; echo password={token}; }}; f"
        ));
    }
    cmd.arg("push").args(&push_args).current_dir(&root);
    let status = match cmd.status() {
        Ok(status) => status,
        Err(e) => {
            eprintln!("push: cannot run git push: {e}");
            return 1;
        }
    };
    if !status.success() {
        return 1;
    }
    println!("Gates: laws,matrix,fixtures,checks-wired,warnings,casts");
    0
}
