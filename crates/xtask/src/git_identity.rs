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
    let commits: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if commits.is_empty() {
        // An empty range verified nothing, and exit 0 made that identical to a
        // range whose commits all carried their trailers. The distinct code is
        // how a caller tells the two apart; the gate's step treats it as an
        // allowed state and says so in its summary rather than passing quietly.
        println!("git-identity: checked 0 commits in {range} (the range is empty; nothing was verified)");
        return EMPTY_RANGE;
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
    // The rule starts from the commit that adds it. Every commit that was already
    // open when the rule landed is listed in `gates/gates-trailer-legacy.txt`, and
    // that list only shrinks: a commit that is rebased gets a new sha, and the new
    // one is not in the file.
    let legacy = legacy_shas(root);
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
        if !legacy.iter().any(|s| s == sha) {
            // The trailer is only evidence when the tree it names is the tree
            // that lands. A `--amend` that edits the message keeps the tree, so
            // it stays true; one that edits code does not, and that is the
            // shape of the mistake that put a stale sha in a message on 11
            // December. The commit cannot name its own sha, so the comparison
            // is by tree, which is what the gates actually measured.
            match gates_trailer(root, &body) {
                Gates::Missing => lacks.push("Gates:"),
                Gates::Unreadable(line, why) => {
                    lacks.push("Gates:");
                    eprintln!(
                        "git-identity: {} has `{line}`, which cannot be checked: {why}",
                        short(sha)
                    );
                }
                Gates::Tree(sha_in_trailer, named) => {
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
                    if !same_tree(root, &sha_in_trailer, sha) {
                        lacks.push("Gates:");
                        eprintln!(
                            "git-identity: {} cites `{sha_in_trailer}`, which is not the tree this commit lands",
                            short(sha)
                        );
                    }
                }
            }
        }
        if lacks.is_empty() {
            println!("git-identity: {} names its checker and its lane", short(sha));
            for path in unexpected_paths(root, sha, &body) {
                unexpected.push(format!("{} touches {path}, which neither its message nor its lane row names", short(sha)));
            }
        } else {
            missing.push(format!("{} has no {}", short(sha), lacks.join(" and no ")));
        }
    }
    if missing.is_empty() && unexpected.is_empty() {
        println!(
            "git-identity: checked {} commit(s) in {range}, every one names a checker and a lane, and none of them carries a file its message and lane row do not name",
            commits.len()
        );
        return 0;
    }
    for line in &unexpected {
        eprintln!("git-identity: {line}");
    }
    if !unexpected.is_empty() {
        eprintln!(
            "git-identity: a commit carries a file it does not account for. A tool killed in the middle of a move leaves the file it moved in the tree, and `git add -A` puts it in the next commit, where it reads as a change nobody made. Name the file in the message, or list it in the lane's row in .github/LANES.md."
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
         `Gates: laws,matrix,fixtures,checks-wired,warnings @ <sha>` names the tree the push was \
         checked on - `cargo xtask push` writes that line"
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

/// The paths a lane's row in `.github/LANES.md` lists, read from the backticked
/// tokens that look like paths. A row is `| date | lane | paths |`.
fn lane_row_paths(root: &Path, lane: &str) -> Vec<String> {
    if lane.is_empty() {
        return Vec::new();
    }
    let text = match std::fs::read_to_string(root.join(".github/LANES.md")) {
        Ok(text) => text,
        Err(_) => return Vec::new(),
    };
    let mut paths = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('|').collect();
        if cells.len() < 4 || cells[2].trim() != lane {
            continue;
        }
        let mut rest = String::new();
        for cell in &cells[3..] {
            rest.push_str(cell);
        }
        let mut in_tick = false;
        let mut token = String::new();
        for ch in rest.chars() {
            match ch {
                '`' => {
                    if in_tick {
                        if looks_like_a_path(&token) {
                            paths.push(token.clone());
                        }
                        token.clear();
                    }
                    in_tick = !in_tick;
                }
                c if in_tick => token.push(c),
                _ => {}
            }
        }
    }
    paths
}

fn looks_like_a_path(token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() || token.contains(' ') {
        return false;
    }
    token.contains('/') || token.ends_with(".rs") || token.ends_with(".toml") || token.ends_with(".md") || token.ends_with(".txt") || token.ends_with(".lock")
}

/// Whether a path a row lists covers a path a commit touched: the same path, a
/// directory that holds it, or a file inside a directory the commit touched.
fn covers(listed: &str, touched: &str) -> bool {
    let listed = listed.trim_end_matches('/');
    if listed == touched {
        return true;
    }
    if let Some(rest) = touched.strip_prefix(listed)
        && rest.starts_with('/')
    {
        return true;
    }
    if let Some(rest) = listed.strip_prefix(touched)
        && rest.starts_with('/')
    {
        return true;
    }
    false
}

/// The paths this commit carries that its message does not name and its lane row
/// does not list.
fn unexpected_paths(root: &Path, sha: &str, body: &str) -> Vec<String> {
    let lane = body
        .lines()
        .find_map(|line| line.strip_prefix("Lane:"))
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    let listed = lane_row_paths(root, &lane);
    let mut out = Vec::new();
    for path in touched_paths(root, sha) {
        if body.contains(path.as_str()) {
            continue;
        }
        if listed.iter().any(|entry| covers(entry, &path)) {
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
    /// A `Gates:` line whose sha could not be read, or whose sha `git` does not
    /// have. "Cannot check" is not "checked": a shallow clone and a typo look
    /// the same here, and both are a trailer nobody can rely on.
    Unreadable(String, String),
    /// The sha the line cites, which has to name the same tree as the commit,
    /// and the gate names it lists.
    Tree(String, String),
}

fn gates_trailer(root: &std::path::Path, body: &str) -> Gates {
    let Some(line) = body.lines().find(|l| l.starts_with("Gates:")) else {
        return Gates::Missing;
    };
    let Some(sha) = line.rsplit('@').next().map(str::trim).filter(|s| !s.is_empty()) else {
        return Gates::Unreadable(line.to_string(), "no `@ <sha>`".to_string());
    };
    let named = line
        .trim_start_matches("Gates:")
        .split('@')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Gates::Unreadable(line.to_string(), format!("`{sha}` is not a sha"));
    }
    if tree_of(root, sha).is_none() {
        return Gates::Unreadable(line.to_string(), format!("git has no object `{sha}`"));
    }
    Gates::Tree(sha.to_string(), named)
}

fn tree_of(root: &std::path::Path, sha: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "--verify", &format!("{sha}^{{tree}}")])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn same_tree(root: &std::path::Path, cited: &str, commit: &str) -> bool {
    match (tree_of(root, cited), tree_of(root, commit)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The commits that predate the `Gates:` trailer, one full sha per line.
fn legacy_shas(root: &Path) -> Vec<String> {
    let path = root.join("gates/gates-trailer-legacy.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn short(sha: &str) -> &str {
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

#[cfg(test)]
mod tests {
    use super::{EMAIL, NAME};

    /// The document that says which identity commits here carry and the constant
    /// this tool compares against disagreed once: the tool expected a personal
    /// address while the landing workflow set another, so `--check` failed on a
    /// correct tree and told the reader to rewrite the identity.
    #[test]
    fn the_identity_this_tool_checks_is_the_one_the_document_names() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.github/COMMIT-IDENTITY.md");
        let doc = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let expected = format!("{NAME} <{EMAIL}>");
        assert!(
            doc.contains(&expected),
            "the document does not name {expected}, which is the identity \
             `cargo xtask git-identity --check` compares against"
        );
    }
}
