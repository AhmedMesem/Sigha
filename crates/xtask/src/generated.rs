//! `cargo xtask generated`: the files that are a function of the tree, and must
//! not be in it.
//!
//! On 12 December three files left git because every pull request that ran the
//! generator rewrote them, and every pull request conflicted with every other one
//! on them: measured across the 50 open pull requests that night, 49 conflicted on
//! rebase and 47 of those conflicted on `.github/LANES.md` alone. Resolving only
//! the generated files took the clean rebases from 1 to 14. The pages are still
//! produced, by the run that made them, and attached to it.
//!
//! Taking them out of git is a decision that decays the same way the conflicts
//! did: the next lane that runs the generator writes the page back, and nothing
//! notices. So the list is explicit, it is in one place, and this check reads it.
//!
//! A path on the list must not be in the tree at all - not committed, not sitting
//! untracked. What the file would say is a function of the commits, the crate or
//! the matrix data, which means git already holds it and the page can be produced
//! on demand. A copy in the tree is a file every branch rewrites, and every branch
//! then conflicts on it, for content nobody had to write.

use std::path::Path;

/// The list. One place, and one path per line.
const LIST: &str = "gates/generated.tsv";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--help" | "-h" => {
                eprintln!(
                    "cargo xtask generated [--check]   the files that are a function of the tree"
                );
                return 2;
            }
            other => {
                eprintln!("generated: unknown argument `{other}`");
                return 2;
            }
        }
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("generated: not inside the repository");
        return 2;
    };
    let paths = match list(&root) {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("generated: {e}");
            return 2;
        }
    };

    let mut failures: Vec<String> = Vec::new();
    for path in &paths {
        if root.join(path).exists() {
            failures.push(format!(
                "{path} is in the tree, and it is a function of the commits: git already holds what it says, and the run that produces it publishes it. Write it to target/ instead, because a committed copy is a file every branch rewrites"
            ));
        }
    }

    println!(
        "generated: {} path(s) a function of the tree, all absent from it",
        paths.len()
    );
    for f in &failures {
        eprintln!("generated: {f}");
    }
    if failures.is_empty() {
        0
    } else if check {
        1
    } else {
        0
    }
}

fn list(root: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(root.join(LIST)).map_err(|e| format!("{LIST}: {e}"))?;
    parse(&text)
}

/// The list, read: one path per line, `#` starts a comment, and a blank line is
/// skipped. An empty list is refused, because a check over nothing is a check
/// that verified nothing and reads as a pass.
fn parse(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains(char::is_whitespace) {
            return Err(format!(
                "{LIST}: `{line}` holds a space, and a row is one path"
            ));
        }
        out.push(line.to_string());
    }
    if out.is_empty() {
        return Err(format!(
            "{LIST} has no rows, and a check over nothing is a check that verified nothing"
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list is read, its comments are not, and the two ways it can verify
    /// nothing are refused: a list with no rows, and a row that is a sentence
    /// rather than a path.
    #[test]
    fn the_list_is_read_and_the_two_empty_shapes_are_refused() {
        let good = "# a comment\n\n.github/LANES.md\ndocs/lanes.md\n";
        assert_eq!(
            parse(good).expect("the list is read"),
            vec![".github/LANES.md".to_string(), "docs/lanes.md".to_string()],
            "the comment or the blank line became a path"
        );
        assert!(
            parse("").is_err(),
            "an empty list was accepted, and it verifies nothing"
        );
        assert!(
            parse("# only a comment\n").is_err(),
            "a list of comments was accepted, and it verifies nothing"
        );
        assert!(
            parse(".github/LANES.md is gone\n").is_err(),
            "a row with a space in it was accepted as a path"
        );
    }
}
