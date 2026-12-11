//! `cargo xtask hooks install` - the pre-push hook, where the push happens.
//!
//! The remote's required checks were skipped by an exception, and on 11 December
//! five verify runs on main were cancelled in a row while thirty-one lines went
//! in behind a red gate. The gates that can answer in seconds now run in the
//! hook git calls before it sends anything: `tools/hooks/pre-push`, installed by
//! copying it into `.git/hooks/pre-push` and making it executable.
//!
//! `install` is idempotent and `--check` says whether the hook that is there is
//! the one in the tree, so a setup can assert it instead of hoping.

use std::path::{Path, PathBuf};

const HOOK: &str = "tools/hooks/pre-push";

fn git_dir(root: &Path) -> Option<PathBuf> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Some(root.join(dir))
}

pub fn run(args: &[String]) -> i32 {
    let Some(root) = crate::repo_root() else {
        eprintln!("hooks: not inside the repository");
        return 2;
    };
    let source = root.join(HOOK);
    let Some(dir) = git_dir(&root) else {
        eprintln!("hooks: git did not name its own directory");
        return 2;
    };
    let target = dir.join("hooks").join("pre-push");

    match args.first().map(String::as_str) {
        Some("install") => {
            let text = match std::fs::read(&source) {
                Ok(text) => text,
                Err(e) => {
                    eprintln!("hooks: {}: {e}", source.display());
                    return 1;
                }
            };
            if let Err(e) = std::fs::create_dir_all(dir.join("hooks")) {
                eprintln!("hooks: {}: {e}", dir.join("hooks").display());
                return 1;
            }
            if let Err(e) = std::fs::write(&target, text) {
                eprintln!("hooks: {}: {e}", target.display());
                return 1;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Err(e) = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)) {
                    eprintln!("hooks: {}: {e}", target.display());
                    return 1;
                }
            }
            println!("hooks: installed {} at {}", HOOK, target.display());
            0
        }
        Some("--check") => {
            let want = std::fs::read(&source).unwrap_or_default();
            let have = std::fs::read(&target).unwrap_or_default();
            if want.is_empty() {
                eprintln!("hooks: {HOOK} is missing from the tree");
                return 1;
            }
            if want != have {
                eprintln!(
                    "hooks: {} is not the hook in the tree; run `cargo xtask hooks install`",
                    target.display()
                );
                return 1;
            }
            println!("hooks: {} matches {}", target.display(), HOOK);
            0
        }
        _ => {
            eprintln!("xtask hooks install   copy tools/hooks/pre-push into .git/hooks");
            eprintln!("xtask hooks --check   is the installed hook the one in the tree");
            2
        }
    }
}
