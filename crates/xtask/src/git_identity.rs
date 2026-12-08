

















use std::path::Path;
use std::process::Command;



pub const NAME: &str = "AhmedMesem";
pub const EMAIL: &str = "54547158+AhmedMesem@users.noreply.github.com";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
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

