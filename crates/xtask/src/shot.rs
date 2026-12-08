










use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(args: &[String]) -> i32 {
    let Some(out) = args.first() else {
        eprintln!("usage: cargo xtask shot OUT.png [--demo NAME] [-- args...]");
        return 2;
    };
    let bin = std::env::var("SIGHA_BIN").unwrap_or_else(|_| "/tmp/canon-target/release/sigha".to_string());
    let bin = PathBuf::from(bin);
    if !bin.is_file() {
        eprintln!("shot: no binary at {}; build it first", bin.display());
        return 2;
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("shot: not inside the repository");
        return 2;
    };
    if let Some(stale) = newer_source(&root, &bin) {
        eprintln!(
            "shot: {} is older than {} - build before taking a frame",
            bin.display(),
            stale.display()
        );
        return 2;
    }

    let mut demo: Option<String> = None;
    let mut passthrough: Vec<String> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--demo" => {
                i += 1;
                demo = args.get(i).cloned();
            }
            other => passthrough.push(other.to_string()),
        }
        i += 1;
    }

    let mut xvfb: Option<std::process::Child> = None;
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        match Command::new("Xvfb").args([":99", "-screen", "0", "1280x900x24"]).spawn() {
            Ok(child) => {
                xvfb = Some(child);
                std::thread::sleep(std::time::Duration::from_secs(2));
                unsafe { std::env::set_var("DISPLAY", ":99") };
            }
            Err(e) => {
                eprintln!("shot: no display and Xvfb will not start: {e}");
                return 2;
            }
        }
    }

    let mut cmd = Command::new(&bin);
    cmd.arg("--shot").arg(out);
    if let Some(d) = &demo {
        cmd.env("SIGHA_DEMO", d);
    }
    cmd.env("SIGHA_BACKEND", std::env::var("SIGHA_BACKEND").unwrap_or_else(|_| "cpu".to_string()));
    cmd.args(&passthrough);
    let status = cmd.status();
    if let Some(mut child) = xvfb {
        let _ = child.kill();
        let _ = child.wait();
    }
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            eprintln!("shot: the binary exited {s}");
            return 1;
        }
        Err(e) => {
            eprintln!("shot: cannot run {}: {e}", bin.display());
            return 1;
        }
    }
    match std::fs::read(out) {
        Ok(bytes) => {
            let digest = crate::md5::md5(&bytes);
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            println!("{hex}  {out} ({} bytes)", bytes.len());
            0
        }
        Err(e) => {
            eprintln!("shot: the frame was not written: {e}");
            1
        }
    }
}


fn newer_source(root: &Path, bin: &Path) -> Option<PathBuf> {
    let built = std::fs::metadata(bin).ok()?.modified().ok()?;
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for dir in ["src", "crates"] {
        walk(&root.join(dir), &mut |path: &Path| {
            if path.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = std::fs::metadata(path).and_then(|m| m.modified()) {
                    if t > built && newest.as_ref().map(|(n, _)| t > *n).unwrap_or(true) {
                        newest = Some((t, path.to_path_buf()));
                    }
                }
            }
        });
    }
    newest.map(|(_, p)| p)
}

fn walk(dir: &Path, f: &mut impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().map(|n| n == "target").unwrap_or(false) {
                continue;
            }
            walk(&path, f);
        } else {
            f(&path);
        }
    }
}
