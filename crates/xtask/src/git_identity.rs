use std::path::Path;
use std::process::Command;

/// The exit code for a range with no commits in it: the check ran and verified
/// nothing, which is neither success nor failure and must not look like either.
pub const EMPTY_RANGE: i32 = 3;

pub const NAME: &str = "Instinct";
pub const EMAIL: &str = "agent@instinct.com";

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
/// its author and the lane that owns the paths it touched. The range defaults to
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
    let mut missing = Vec::new();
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
        let lacks: Vec<&str> = KEYS
            .into_iter()
            .filter(|key| !body.lines().any(|line| line.starts_with(key)))
            .collect();
        if lacks.is_empty() {
            println!("git-identity: {} names its checker and its lane", short(sha));
        } else {
            missing.push(format!("{} has no {}", short(sha), lacks.join(" and no ")));
        }
    }
    if missing.is_empty() {
        println!(
            "git-identity: checked {} commit(s) in {range}, every one names a checker and a lane",
            commits.len()
        );
        return 0;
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
         `Lane: <lane>` in CONTRIBUTING.md, on every commit a lane hands over"
    );
    1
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
