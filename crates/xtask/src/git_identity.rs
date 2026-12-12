use std::path::Path;
use std::process::Command;

/// The exit code for a range with no commits in it: the check ran and verified
/// nothing, which is neither success nor failure and must not look like either.
pub const EMPTY_RANGE: i32 = 3;

/// The owner's identity: the author line is the person this repository is his,
/// and the lane that did the work is recorded in the `Lane:` and `Checked-by:`
/// trailers rather than in the author. It was `Instinct <agent@instinct.com>`
/// until 2026-12-11, when he asked for his name on the commits.
pub const NAME: &str = "AhmedMesem";
pub const EMAIL: &str = "54547158+AhmedMesem@users.noreply.github.com";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut trailers = false;
    let mut range: Option<String> = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--trailers" => trailers = true,
            "--range" => match args.next() {
                Some(value) => range = Some(value.clone()),
                None => {
                    eprintln!("git-identity: --range needs a value, e.g. origin/main..HEAD");
                    return 2;
                }
            },
            other => {
                eprintln!("xtask git-identity: unknown argument {other}");
                return 2;
            }
        }
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("git-identity: not inside the repository");
        return 2;
    };
    if trailers {
        return check_trailers(&root, range.as_deref());
    }
    if check {
        let name = read(&root, "user.name");
        let email = read(&root, "user.email");
        println!("{}", describe(&root, &name, &email));
        return if name.as_deref() == Some(NAME) && email.as_deref() == Some(EMAIL) {
            0
        } else {
            eprintln!("git-identity: run `cargo xtask git-identity` to write it");
            1
        };
    }
    for (key, value) in [("user.name", NAME), ("user.email", EMAIL)] {
        match Command::new("git")
            .args(["config", "--local", key, value])
            .current_dir(&root)
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                eprintln!("git-identity: git config {key} exited {status}");
                return 1;
            }
            Err(e) => {
                eprintln!("git-identity: cannot run git: {e}");
                return 1;
            }
        }
    }
    let name = read(&root, "user.name");
    let email = read(&root, "user.email");
    println!("{}", describe(&root, &name, &email));
    if name.as_deref() != Some(NAME) || email.as_deref() != Some(EMAIL) {
        eprintln!("git-identity: the values did not read back as written");
        return 1;
    }
    0
}

/// Rules 3 and 5 in `CONTRIBUTING.md`: a commit names the checker that is not
/// its author and the lane that owns the paths it touched.
///
/// The range is `origin/main..HEAD`, so a commit that was already on main
/// before this check existed is not covered by it. Thirteen commits of the
/// laws-limits landing predate it and carry no trailers; they are not a break,
/// and rewriting main to add them is not allowed. The range defaults to
/// what is ahead of the main this clone last fetched, which is the set of commits
/// a handover is made of. Commits already on main are not checked, because the
/// rules apply from the next patch and are not retrofitted.
///
/// A range whose start `git` cannot walk, rewritten to one it can.
///
/// A push that creates a branch sends `0000...0` as `before`, and the workflow
/// hands that straight to `--range`: `git rev-list 0000..<sha>` exits 128, so
/// the first push of every new branch failed the trailers check for a reason
/// that had nothing to do with its commits. Measured on run 48877691780.
///
/// The zero start means "there was nothing here before", so the commits that
/// belong to the branch are the ones not on the main this clone fetched, and
/// that is what `origin/main..<end>` says. When there is no `origin/main` to
/// compare against the range becomes the end commit alone, which is the one
/// commit such a push can be trusted to have.
fn without_a_zero_base(root: &Path, range: &str) -> String {
    let zeros = "0000000000000000000000000000000000000000";
    let Some((start, end)) = range.split_once("..") else {
        return range.to_string();
    };
    let unknown = start.trim() == zeros
        || Command::new("git")
            .args(["rev-parse", "--verify", "--quiet", &format!("{start}^{{commit}}")])
            .current_dir(root)
            .status()
            .map(|s| !s.success())
            .unwrap_or(true);
    if !unknown {
        return range.to_string();
    }
    for base in ["origin/main", "main"] {
        if reaches(root, &format!("{base}..{end}")) {
            return format!("{base}..{end}");
        }
    }
    format!("{end}~1..{end}")
}

/// The commit a dispatch is asking about: there is no pushed range to read it
/// from, and `HEAD` is what the runner checked out.
fn head_sha(root: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err("cannot read HEAD".to_string());
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() {
        return Err("git rev-parse HEAD printed nothing".to_string());
    }
    Ok(sha)
}

fn check_trailers(root: &Path, range: Option<&str>) -> i32 {
    const KEYS: [&str; 2] = ["Checked-by:", "Lane:"];
    let range = match range {
        Some(given) => given.to_string(),
        None => {
            let ahead = if reaches(root, "origin/main..HEAD") {
                "origin/main..HEAD"
            } else if reaches(root, "main..HEAD") {
                "main..HEAD"
            } else {
                eprintln!(
                    "git-identity: no origin/main or main here to compare against; \
                     pass --range A..B"
                );
                return 2;
            };
            ahead.to_string()
        }
    };
    let range = without_a_zero_base(root, &range);
    let out = match Command::new("git")
        .args(["rev-list", "--reverse", &range])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            eprintln!("git-identity: git rev-list {range} exited {}", out.status);
            return 2;
        }
        Err(e) => {
            eprintln!("git-identity: cannot run git: {e}");
            return 1;
        }
    };
    let mut commits: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if commits.is_empty() {
        // A dispatch has no pushed range: the workflow hands it `main..main` and
        // `git rev-list` answers with nothing, so the commit under review is
        // still `HEAD`. That one commit is what a dispatch is asking about, and
        // checking it is a real answer, not a pass by default.
        //
        // A push keeps the failure: there the empty range means the range the
        // push described did not exist, and nothing was verified.
        if std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("workflow_dispatch") {
            match head_sha(root) {
                Ok(head) => {
                    println!(
                        "git-identity: the range {range} is empty on a workflow_dispatch, so this checks {head} instead"
                    );
                    commits.push(head);
                }
                Err(e) => {
                    eprintln!("git-identity: {e}");
                    return 1;
                }
            }
        } else {
            // An empty range verified nothing, and exit 0 made that identical to a
            // range whose commits all carried their trailers. The distinct code is
            // how a caller tells the two apart; the gate's step treats it as an
            // allowed state and says so in its summary rather than passing quietly.
            println!("git-identity: checked 0 commits in {range} (the range is empty; nothing was verified)");
            return EMPTY_RANGE;
        }
    }
    // A tool killed in the middle of a move leaves the file it moved in the
    // tree, and the next commit picks it up without asking. A handover starts
    // from a tree with nothing uncommitted in it, so a dirty tree here is a
    // finding, not a detail: it names the files and stops before anything is
    // committed on top of them.
    let dirty = match Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => {
            eprintln!("git-identity: cannot read `git status --porcelain`");
            return 1;
        }
    };
    if !dirty.trim().is_empty() {
        for line in dirty.lines() {
            eprintln!("git-identity: uncommitted: {line}");
        }
        eprintln!(
            "git-identity: the tree has {} uncommitted path(s) before a commit is made. Commit them on purpose or discard them; a file a killed tool left behind reads as a change nobody made.",
            dirty.lines().count()
        );
        return 1;
    }
    // A `Gates:` trailer names the tree the push was checked on. It does not prove
    // the gates ran - nothing on the machine can prove that - but a commit without
    // one is a push nobody said was checked, and on 11 December thirty-one lines
    // went into main behind a red gate because a push was silent about it.
    //
    // The rule starts from the commit that adds it: a commit that does not descend
    // from `RULE_LANDED` was written before it and the rule does not reach it. This
    // was `gates/gates-trailer-legacy.txt`, 91 shas of the pull requests that were
    // open that night; a list of commits in the tree is a copy of what git already
    // holds, and the boundary says the same thing without going stale, because a
    // commit rebased onto main becomes a descendant and the rule reaches it - which
    // is what the list did when a sha stopped matching.
    let mut missing = Vec::new();
    let mut unexpected: Vec<String> = Vec::new();
    for sha in &commits {
        let body = match Command::new("git")
            .args(["log", "-1", "--format=%B", sha])
            .current_dir(root)
            .output()
        {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
            _ => {
                eprintln!("git-identity: cannot read the message of {sha}");
                return 1;
            }
        };
        let mut lacks: Vec<&str> = KEYS
            .into_iter()
            .filter(|key| !body.lines().any(|line| line.starts_with(key)))
            .collect();
        let before_rule = match predates_rule(root, sha) {
            Ok(before) => before,
            Err(e) => {
                eprintln!("git-identity: {e}");
                return 1;
            }
        };
        if !before_rule {
            // The trailer is only evidence when the tree it names is the tree
            // that lands. A `--amend` that edits the message keeps the tree, so
            // it stays true; one that edits code does not, and that is the
            // shape of the mistake that put a stale sha in a message on 11
            // December. The commit cannot name its own sha, so the comparison
            // is by tree, which is what the gates actually measured.
            match gates_trailer(&body) {
                Gates::Missing => lacks.push("Gates:"),
                Gates::Unreadable(line, why) => {
                    lacks.push("Gates:");
                    eprintln!(
                        "git-identity: {} has `{line}`, which cannot be checked: {why}",
                        short(sha)
                    );
                }
                Gates::Named(named) => {
                    // The gate names are read from the list `xtask push` runs,
                    // not from a string typed here: a sixth gate added to that
                    // list must be enforced the day it lands, and a trailer
                    // that names four of five gates is a push where one gate
                    // was optional.
                    let want: Vec<String> =
                        crate::push::GATES.iter().map(|g| g.split(' ').next().unwrap_or(g).to_string()).collect();
                    let have: Vec<String> = named.split(',').map(|n| n.trim().to_string()).collect();
                    let missing: Vec<&String> =
                        want.iter().filter(|g| !have.iter().any(|h| h == *g)).collect();
                    if !missing.is_empty() {
                        lacks.push("Gates:");
                        eprintln!(
                            "git-identity: {} cites gates {:?} and not {:?}; the trailer names the gates that ran, and every one of them runs on a push",
                            short(sha), have, missing
                        );
                    }
                }
            }
        }
        if lacks.is_empty() {
            println!("git-identity: {} names its checker and its lane", short(sha));
            for path in unexpected_paths(root, sha, &body) {
                unexpected.push(format!("{} touches {path}, which its message does not name", short(sha)));
            }
        } else {
            missing.push(format!("{} has no {}", short(sha), lacks.join(" and no ")));
        }
    }
    if missing.is_empty() && unexpected.is_empty() {
        println!(
            "git-identity: checked {} commit(s) in {range}, every one names a checker and a lane, and none of them carries a file its message does not name",
            commits.len()
        );
        return 0;
    }
    for line in &unexpected {
        eprintln!("git-identity: {line}");
    }
    if !unexpected.is_empty() {
        eprintln!(
            "git-identity: a commit carries a file it does not account for. A tool killed in the middle of a move leaves the file it moved in the tree, and `git add -A` puts it in the next commit, where it reads as a change nobody made. Name the file in the message."
        );
        if missing.is_empty() {
            return 1;
        }
    }
    for line in &missing {
        eprintln!("git-identity: {line}");
    }
    eprintln!(
        "git-identity: checked {} commit(s) in {range}, {} missing a trailer",
        commits.len(),
        missing.len()
    );
    eprintln!(
        "git-identity: rule 3 wants `Checked-by: <lane> (<command>)` and rule 5 wants \
         `Lane: <lane>` in CONTRIBUTING.md, on every commit a lane hands over, and \
         `Gates: laws,matrix,fixtures,checks-wired,warnings,casts` names the gates the push ran - \
         `cargo xtask push` writes that line, and it names no sha: a tree written at push time \
         stops existing when a merge rewrites the commit"
    );
    1
}


/// The files a commit touches, with renames shown as both sides.
fn touched_paths(root: &Path, sha: &str) -> Vec<String> {
    let out = match Command::new("git")
        .args(["show", "--name-only", "--no-renames", "--format=", sha])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => out,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The paths this commit carries that its message does not name.
///
/// It used to accept a path the lane's row in `.github/LANES.md` listed, and that
/// was not a check. Measured on 11 December: 91 of the 273 paths the page names
/// belong to more than one lane, so a commit from almost any lane could touch
/// almost any file and be accepted by the row - and the row is a file the same
/// pull request edits, so the commit and the thing judging it moved together.
/// What it caught in a night of merges was conflicts in itself. The message is
/// the record now, and the page is generated from the `Lane:` trailers for a
/// reader rather than consulted for a verdict.
fn unexpected_paths(root: &Path, sha: &str, body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for path in touched_paths(root, sha) {
        if body.contains(path.as_str()) {
            continue;
        }
        out.push(path);
    }
    out
}

/// What a `Gates:` line says, and whether it can be checked.
enum Gates {
    /// No `Gates:` line at all.
    Missing,
    /// A `Gates:` line with nothing readable after it. "Cannot check" is not
    /// "checked": an empty line and a typo look the same here, and both are a
    /// trailer nobody can rely on.
    Unreadable(String, String),
    /// The gate names the line lists. There is no sha: a tree sha written at
    /// push time stops existing the moment a merge rewrites the commit, and a
    /// trailer that cites it then fails on the tree it landed on. Measured on
    /// 11 December: #230 landed through a rebase and `linux-gnu` went red on
    /// `git has no object`, on a tree the gates had measured.
    Named(String),
}

fn gates_trailer(body: &str) -> Gates {
    let Some(line) = body.lines().find(|l| l.starts_with("Gates:")) else {
        return Gates::Missing;
    };
    let named = line.trim_start_matches("Gates:").trim();
    if named.is_empty() {
        return Gates::Unreadable(line.to_string(), "no gate names".to_string());
    }
    if named.contains('@') {
        return Gates::Unreadable(
            line.to_string(),
            "it names a sha, and a sha written at push time stops existing when a merge \
             rewrites the commit; the line names the gates only"
                .to_string(),
        );
    }
    Gates::Named(named.to_string())
}

/// The commit that added the `Gates:` rule - `tools: cargo xtask push, and a
/// Gates: trailer on every new commit` - which is where the rule starts.
///
/// One sha, and not a list of them: the list was 91 shas of the pull requests that
/// were open that night, and a copy of commits in the tree is a copy of what git
/// already holds. The boundary cannot go stale either. A commit that does not
/// descend from it was written before the rule; a commit that does - including a
/// rebased copy of an old one - is the rule's business.
const RULE_LANDED: &str = "e587eb2262e3b2a906126570faaeeff21543e2ff";

/// Whether a commit was written before the rule landed.
///
/// A shallow clone cannot answer, and an answer nobody can read is not a pass: the
/// commit is treated as the rule's business and the error is printed with it, so
/// the failure is a red gate rather than 91 exemptions nobody checked.
pub(crate) fn predates_rule(root: &Path, sha: &str) -> Result<bool, String> {
    let out = Command::new("git")
        .args(["merge-base", "--is-ancestor", RULE_LANDED, sha])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git merge-base: {e}"))?;
    match out.status.code() {
        // The rule landed before this commit: it descends from it.
        Some(0) => Ok(false),
        // It does not: the commit was written first.
        Some(1) => Ok(true),
        _ => Err(format!(
            "git merge-base --is-ancestor {} {sha} could not answer, so whether this commit predates the rule is unknown: {}",
            &RULE_LANDED[..7],
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

pub(crate) fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn reaches(root: &Path, range: &str) -> bool {
    Command::new("git")
        .args(["rev-list", "--max-count=1", range])
        .current_dir(root)
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn describe(root: &Path, name: &Option<String>, email: &Option<String>) -> String {
    format!(
        "git-identity: {} commits as {} <{}>",
        root.display(),
        name.as_deref().unwrap_or("<unset>"),
        email.as_deref().unwrap_or("<unset>")
    )
}

fn read(root: &Path, key: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["config", "--get", key])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
