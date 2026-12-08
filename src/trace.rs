








use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static WARNED: AtomicBool = AtomicBool::new(false);


pub fn path() -> PathBuf {
    
    if cfg!(test) && std::env::var_os("SIGHA_LOG").is_none() {
        return std::env::temp_dir().join("sigha-trace-unit-test.log");
    }
    path_from(
        std::env::var_os("SIGHA_LOG"),
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
    )
}


pub fn path_from(log: Option<std::ffi::OsString>, state: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> PathBuf {
    let nonempty = |v: Option<std::ffi::OsString>| v.filter(|s| !s.is_empty());
    if let Some(p) = nonempty(log) {
        return PathBuf::from(p);
    }
    if let Some(s) = nonempty(state) {
        return PathBuf::from(s).join("sigha").join("trace.log");
    }
    if let Some(h) = nonempty(home) {
        return PathBuf::from(h).join(".local").join("state").join("sigha").join("trace.log");
    }
    std::env::temp_dir().join("sigha-trace.log")
}



pub fn format_line(secs: u64, component: &str, msg: &str) -> String {
    let flat: String = msg.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    format!("{secs} {component}: {flat}\n")
}


pub fn append_to(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
    f.write_all(line.as_bytes())
}




pub const FORBIDDEN_NAMES: &[&str] = &[
    "ttf-parser", "ttf_parser", "flate2",
];


pub fn scrub(msg: &str) -> String {
    let mut out = msg.to_string();
    for name in FORBIDDEN_NAMES {
        loop {
            let low = out.to_lowercase();
            
            
            if low.len() != out.len() {
                break;
            }
            match low.find(name) {
                Some(i) => out.replace_range(i..i + name.len(), "internal"),
                None => break,
            }
        }
    }
    out
}


pub fn log(component: &str, msg: &str) {
    let msg = scrub(msg);
    let msg = msg.as_str();
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format_line(secs, component, msg);
    let file = path();
    if let Err(e) = append_to(&file, &line) {
        if !WARNED.swap(true, Ordering::Relaxed) {
            eprintln!("sigha: cannot write the trace log {}: {e}", file.display());
        }
        eprint!("{line}");
    }
}

