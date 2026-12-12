//! The two things a push refuses before it spends the gates.
//!
//! `cargo xtask push` runs six gates that compile the workspace, and CI runs them
//! again on the pushed commit. Both are spent on a commit whose base has already
//! moved: the queue only discovers that at apply time, which is after the run has
//! been paid for. On 12 December it happened to `#271`, `#274` and `#156` - each
//! went through a full run on a base that had moved under it, at about four
//! minutes of CI apiece.
//!
//! So two checks run first, and neither compiles anything:
//!
//! 1. `Base:` names the main the commit was built on, and it must be the tip of
//!    main as the remote has it now. A commit whose base is not that tip is a
//!    tree the queue will have to replay before it lands, and the run on it
//!    measures a tree nobody ships.
//! 2. A commit that carries `Lane:` or `Checked-by:` and no `Gates:` is a push
//!    nobody said was checked. `git-identity --trailers` refuses the same shape
//!    in CI, and CI is the thing this is meant to save.
//!
//! Neither is a wall: `git push` still exists and nobody has to use `push`. What
//! they do is put the refusal where it is cheap - before the gates, before the
//! CI - instead of at the queue, after both.
//!
//! ## The boundary, and why it is a file and not a sha
//!
//! A commit written before this rule cannot carry a `Base:` it never heard of,
//! and the 51 pull requests that were open when the rule landed must not freeze
//! over it. The `Gates:` rule answers the same question with a sha
//! (`RULE_LANDED` in `git_identity.rs`), and that works there because the sha it
//! names is an earlier commit that already existed when it was written. This rule
//! has no such commit: the boundary is the commit that adds it, and a commit
//! cannot name its own sha - it would take a second commit to fill in, and a
//! rebase of the first would make the second a lie.
//!
//! So the boundary is the tree instead. `RULE_FILE` is the file this rule lives
//! in, and a commit whose tree does not have it was made on a tree that could not
//! have known about `Base:`: it is grandfathered, and the run says how many it
//! grandfathered so a rule that stopped judging is visible rather than quiet. A
//! commit made on a tree that has the file is this rule's business - including a
//! rebase of an old commit onto a main that has it, which is the same answer
//! `RULE_LANDED` gives for `Gates:` and for the same reason: a rebase makes the
//! commit a descendant of the tree it is now built on, and its base really did
//! change.
//!
//! A commit that moves `RULE_FILE` must move the string with it. Nothing checks
//! that, and nothing can without the same boundary problem; what the last line of
//! every run gives a reader is the count, and a run that grandfathered everything
//! says so.

use std::path::Path;
use std::process::Command;

/// The file that holds this rule, which is what tells a commit that could have
/// known about `Base:` from one that could not. See the module doc.
const RULE_FILE: &str = "crates/xtask/src/prepush.rs";

/// The shortest prefix of a sha this accepts in a trailer. Seven is what git
/// itself abbreviates to, and a shorter one can name two commits.
const SHORTEST: usize = 7;

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        eprintln!("cargo xtask prepush [--check] [--range A..B] [--remote NAME]");
        eprintln!("  the two refusals `cargo xtask push` makes before its gates: a `Base:`");
        eprintln!("  that is not the tip of main, and a `Lane:`/`Checked-by:` with no `Gates:`");
        return 2;
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("prepush: not inside the repository");
        return 2;
    };
    let mut remote = "origin".to_string();
    let mut range: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--remote" => match args.get(i + 1) {
                Some(value) => {
                    remote = value.clone();
                    i += 1;
                }
                None => {
                    eprintln!("prepush: --remote needs a name, e.g. origin");
                    return 2;
                }
            },
            "--range" => match args.get(i + 1) {
                Some(value) => {
                    range = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("prepush: --range needs a value, e.g. origin/main..HEAD");
                    return 2;
                }
            },
            other => {
                eprintln!("prepush: unknown argument {other}");
                return 2;
            }
        }
        i += 1;
    }
    check(&root, &remote, range.as_deref())
}

/// Both refusals, against the main the remote has right now.
///
/// The range defaults to the commits this clone has that main does not - the set
/// a push adds - and a caller may name it, which is how the four shapes this rule
/// has to answer are exercised without inventing a remote for each one.
pub(crate) fn check(root: &Path, remote: &str, range: Option<&str>) -> i32 {
    let tip = match main_tip(root, remote) {
        Ok(tip) => tip,
        Err(why) => {
            eprintln!("prepush: {why}");
            eprintln!(
                "prepush: refused - a base cannot be compared with a main nobody could read, \
                 and `cannot check` is not `checked`"
            );
            return 1;
        }
    };
    let range = match range {
        Some(given) => given.to_string(),
        None => format!("{tip}..HEAD"),
    };
    let commits = match commits_in(root, &range) {
        Ok(commits) => commits,
        Err(why) => {
            eprintln!("prepush: {why}");
            return 1;
        }
    };
    if commits.is_empty() {
        // An empty range verified nothing. That is not a refusal - there is no
        // commit whose base could be stale - and it is not a pass either, so it
        // says which one it is instead of exiting 0 quietly.
        println!(
            "prepush: checked 0 commits in {range} (nothing is ahead of main {}, so there is no base to judge)",
            short(&tip)
        );
        return 0;
    }

    let mut findings: Vec<String> = Vec::new();
    let mut judged = 0usize;
    let mut grandfathered = 0usize;
    for sha in &commits {
        let body = match message(root, sha) {
            Ok(body) => body,
            Err(why) => {
                eprintln!("prepush: {why}");
                return 1;
            }
        };
        let has = |key: &str| body.lines().any(|line| line.starts_with(key));

        // The `Gates:` rule, at the only point where refusing it saves a run.
        // It is the same rule `git-identity --trailers` holds in CI, and it reads
        // the same boundary: a commit written before that rule landed is not this
        // push's business.
        if (has("Lane:") || has("Checked-by:")) && !has("Gates:") {
            match crate::git_identity::predates_rule(root, sha) {
                Ok(true) => {}
                Ok(false) => findings.push(format!(
                    "{} names a lane and no `Gates:` - the line says the tree was checked, and \
                     a push without one says nothing",
                    short(sha)
                )),
                Err(why) => {
                    eprintln!("prepush: {why}");
                    return 1;
                }
            }
        }

        let in_rule = match tree_has_the_rule(root, sha) {
            Ok(inside) => inside,
            Err(why) => {
                eprintln!("prepush: {why}");
                return 1;
            }
        };
        match base_trailer(&body) {
            Some(value) if value.is_empty() => findings.push(format!(
                "{} has a `Base:` line with no sha after it, which cannot be compared with main {}",
                short(sha),
                short(&tip)
            )),
            Some(value) => {
                judged += 1;
                if !names_tip(&value, &tip) {
                    findings.push(format!(
                        "{} says `Base: {value}` and main is {tip} now - rebase onto {tip}, write \
                         that sha in the trailer, and the run is spent on the tree that lands",
                        short(sha)
                    ));
                }
            }
            None if in_rule => {
                judged += 1;
                findings.push(format!(
                    "{} carries no `Base:` - name the main it was built on, so a base that moved \
                     is refused here instead of at the queue",
                    short(sha)
                ));
            }
            None => grandfathered += 1,
        }
    }

    if findings.is_empty() {
        println!(
            "prepush: {} commit(s) in {range} name the main they were built on, and {} predate the \
             rule and are grandfathered; main is {}",
            judged,
            grandfathered,
            short(&tip)
        );
        return 0;
    }
    for finding in &findings {
        eprintln!("prepush: {finding}");
    }
    eprintln!(
        "prepush: refused - {} of {} commit(s) in {range}, against main {tip}",
        findings.len(),
        commits.len()
    );
    eprintln!(
        "prepush: a lane commit carries `Base: <sha>` of the main it was built on, and `Gates:` \
         when it names a lane; `cargo xtask push` writes the `Gates:` line, and the base is the \
         tip of main at the moment of the push"
    );
    1
}

/// The sha of main as the remote has it, fetched so that the range it starts can
/// be walked: a sha this clone does not have is a range `git rev-list` refuses.
fn main_tip(root: &Path, remote: &str) -> Result<String, String> {
    let out = crate::push::git_carrying_the_token()
        .args(["fetch", "--no-tags", "--quiet", remote, "main"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git fetch {remote} main: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git fetch {remote} main exited {}: {}",
            out.status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into()),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let out = Command::new("git")
        .args(["rev-parse", "FETCH_HEAD"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git rev-parse FETCH_HEAD: {e}"))?;
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || sha.len() != 40 {
        return Err(format!(
            "git rev-parse FETCH_HEAD named `{sha}`, and that is not the sha of a commit"
        ));
    }
    Ok(sha)
}

/// The commits a push adds, oldest first, with merge commits left out: a merge
/// commit carries no work of its own, and the commits it brings are in the range
/// already or are main's.
fn commits_in(root: &Path, range: &str) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .args(["rev-list", "--no-merges", "--reverse", range])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git rev-list {range}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git rev-list {range} exited {}: {}",
            out.status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into()),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect())
}

fn message(root: &Path, sha: &str) -> Result<String, String> {
    let out = Command::new("git")
        .args(["log", "-1", "--format=%B", sha])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git log -1 {sha}: {e}"))?;
    if !out.status.success() {
        return Err(format!("cannot read the message of {sha}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Whether this commit's tree has the rule in it.
///
/// `ls-tree` and not `cat-file -e`: an absent path and an object this clone does
/// not have both exit non-zero from `cat-file -e`, and reading the second as
/// "written before the rule" would grandfather every commit in a shallow clone.
/// `ls-tree` prints nothing for a path that is not there and exits 0, so the two
/// answers stay apart.
fn tree_has_the_rule(root: &Path, sha: &str) -> Result<bool, String> {
    let out = Command::new("git")
        .args(["ls-tree", sha, "--", RULE_FILE])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git ls-tree {sha}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-tree {sha} -- {RULE_FILE} exited {}, so whether this commit was written on a \
             tree that has the rule is unknown: {}",
            out.status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into()),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(!String::from_utf8_lossy(&out.stdout).trim().is_empty())
}

/// The sha a `Base:` line names, or `None` when the commit has no such line.
///
/// The value is the first word after the key. A line that says more than the sha,
/// the way a doc header in this tree does (`Base: 56b00d9 (tree 68ba3c78)`), is
/// read for its sha, and the rest of it is a note rather than a second claim.
fn base_trailer(body: &str) -> Option<String> {
    body.lines()
        .find_map(|line| line.strip_prefix("Base:"))
        .map(|rest| rest.split_whitespace().next().unwrap_or("").to_string())
}

/// Whether a trailer names the tip of main: the whole sha, or a prefix of it long
/// enough to name one commit. Anything else - a sha of some other commit, a word,
/// a sha too short to mean anything - is not this main.
fn names_tip(value: &str, tip: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    (SHORTEST..=40).contains(&value.len())
        && value.chars().all(|c| c.is_ascii_hexdigit())
        && tip.starts_with(&value)
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}
