






























use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::ra_diagnostics::{errors as error_rows, parse, ErrorRow};

pub fn run(args: &[String]) -> i32 {
    let mut fail = false;
    let mut fail_on_errors = false;
    for arg in args {
        match arg.as_str() {
            "--fail" => fail = true,
            "--fail-on-errors" => fail_on_errors = true,
            other => {
                eprintln!("xtask ra-real: unknown argument {other}");
                return 2;
            }
        }
    }
    let Some(root) = crate::repo_root() else {
        eprintln!("ra-real: not inside the repository");
        return 2;
    };
    let version = match Command::new("rust-analyzer").arg("--version").output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => {
            eprintln!("ra-real: rust-analyzer is not installed (rustup component add rust-analyzer)");
            return 2;
        }
    };
    eprintln!("ra-real: running rust-analyzer diagnostics over {} (about 20 s)", root.display());
    let capture = match Command::new("rust-analyzer")
        .arg("diagnostics")
        .arg(".")
        .current_dir(&root)
        .output()
    {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            text
        }
        Err(e) => {
            eprintln!("ra-real: cannot run rust-analyzer: {e}");
            return 1;
        }
    };
    let head = Command::new("git")
        .args(["-C", &root.to_string_lossy(), "rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let (rows, summary) = parse(&root.to_string_lossy(), &capture);
    let mut dropped_inactive = 0usize;
    let mut real_rows: Vec<String> = Vec::new();
    for row in rows {
        if row.split('\t').nth(1) == Some("inactive_code") {
            dropped_inactive += 1;
            continue;
        }
        real_rows.push(row);
    }

    let errors = error_rows(&capture);
    let (path_module_errors, cascade, cascade_files) = split_path_module_errors(&root, &errors);
    let real_errors: Vec<&ErrorRow> = errors
        .iter()
        .filter(|e| !path_module_errors.contains(*e) && !cascade.contains(*e))
        .collect();

    println!(
        "ra-real: {version} over {}{}",
        root.display(),
        if head.is_empty() { String::new() } else { format!(" at {head}") }
    );
    println!("dropped {dropped_inactive:6}  inactive_code, code switched off by #[cfg] on this host");
    println!(
        "dropped {:6}  #[path] modules rust-analyzer cannot resolve (the file exists; {} errors in {} files cascade from them)",
        path_module_errors.len(),
        cascade.len(),
        cascade_files
    );
    println!("dropped {:6}  clippy lints, which depend on the machine's components", summary.clippy);
    println!("real    {:6}  diagnostics about this tree", real_rows.len() + real_errors.len());

    let mut areas: BTreeMap<String, usize> = BTreeMap::new();
    for row in &real_rows {
        if let Some(at) = row.split('\t').nth(2) {
            let top = at.split('/').next().unwrap_or(at).to_string();
            *areas.entry(top).or_insert(0) += 1;
        }
    }
    for e in &real_errors {
        let rel = e.path.strip_prefix(&format!("{}/", root.display())).unwrap_or(&e.path);
        let top = rel.split('/').next().unwrap_or(rel).to_string();
        *areas.entry(top).or_insert(0) += 1;
    }
    if !areas.is_empty() {
        let mut listed: Vec<(String, usize)> = areas.into_iter().collect();
        listed.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let text: Vec<String> = listed.iter().map(|(k, v)| format!("{k} {v}")).collect();
        println!("        by area: {}", text.join(", "));
    }

    if !real_errors.is_empty() {
        println!("\nreal errors:");
        for e in &real_errors {
            let rel = e.path.strip_prefix(&format!("{}/", root.display())).unwrap_or(&e.path);
            println!("  {rel}:{}  {}  {}", e.line, e.code, e.message);
        }
    }
    if !real_rows.is_empty() {
        println!("\nreal lints:");
        for row in &real_rows {
            let parts: Vec<&str> = row.split('\t').collect();
            if parts.len() >= 4 {
                println!("  {}  {} {}  {}", parts[2], parts[0], parts[1], parts[3]);
            } else {
                println!("  {row}");
            }
        }
    }

    if fail && !(real_rows.is_empty() && real_errors.is_empty()) {
        return 1;
    }
    
    
    
    if fail_on_errors && !real_errors.is_empty() {
        return 1;
    }
    0
}










fn split_path_module_errors(
    root: &Path,
    errors: &BTreeSet<ErrorRow>,
) -> (BTreeSet<ErrorRow>, BTreeSet<ErrorRow>, usize) {
    let mut path_module_errors: BTreeSet<ErrorRow> = BTreeSet::new();
    let mut affected: BTreeSet<PathBuf> = BTreeSet::new();
    for e in errors {
        if e.code != "E0583" {
            continue;
        }
        let Some(named) = e.message.split("can't find module file: ").nth(1) else { continue };
        let Some(dir) = Path::new(&e.path).parent() else { continue };
        if dir.join(named.trim()).is_file() {
            affected.insert(normalize(Path::new(&e.path)));
            path_module_errors.insert(e.clone());
        }
    }
    if affected.is_empty() {
        return (path_module_errors, BTreeSet::new(), 0);
    }
    let sources = rust_sources(root);
    loop {
        let mut grew = false;
        for file in &sources {
            if affected.contains(file) {
                continue;
            }
            if declares_affected_module(file, &affected) {
                affected.insert(file.clone());
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let cascade: BTreeSet<ErrorRow> = errors
        .iter()
        .filter(|e| !path_module_errors.contains(*e) && affected.contains(&normalize(Path::new(&e.path))))
        .cloned()
        .collect();
    let mut files: BTreeSet<&str> = BTreeSet::new();
    for e in &cascade {
        files.insert(e.path.as_str());
    }
    let files = files.len();
    (path_module_errors, cascade, files)
}



fn rust_sources(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if matches!(name.as_str(), "target" | ".git" | "node_modules") {
                    continue;
                }
                stack.push(path);
            } else if name.ends_with(".rs") {
                out.push(normalize(&path));
            }
        }
    }
    out
}


fn declares_affected_module(file: &Path, affected: &BTreeSet<PathBuf>) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let Some(dir) = file.parent() else { return false };
    let mut attribute: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("#[path") {
            attribute = rest
                .find('"')
                .and_then(|a| rest[a + 1..].find('"').map(|b| rest[a + 1..a + 1 + b].to_string()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("mod ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let candidates = match attribute.take() {
                Some(path) => vec![dir.join(path)],
                None if name.is_empty() => Vec::new(),
                None => vec![dir.join(format!("{name}.rs")), dir.join(&name).join("mod.rs")],
            };
            if candidates.iter().any(|c| affected.contains(&normalize(c))) {
                return true;
            }
            continue;
        }
        if !line.is_empty() && !line.starts_with("//") && !line.starts_with("#[") {
            attribute = None;
        }
    }
    false
}



fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}
