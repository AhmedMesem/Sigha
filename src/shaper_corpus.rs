







use std::path::Path;
use std::sync::Mutex;


static MISSING: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());


pub fn corpus_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SIGHA_FONT_CORPUS").map(std::path::PathBuf::from)
}


pub fn face_in(dir: Option<&Path>, name: &'static str) -> Option<Vec<u8>> {
    let Some(dir) = dir else {
        record(name, "SIGHA_FONT_CORPUS is not set".to_string());
        return None;
    };
    let path = dir.join(name);
    match std::fs::read(&path) {
        Ok(bytes) if !bytes.is_empty() => Some(bytes),
        Ok(_) => {
            record(name, format!("{} is empty", path.display()));
            None
        }
        Err(e) => {
            record(name, format!("{}: {e}", path.display()));
            None
        }
    }
}


pub fn corpus_face(name: &'static str) -> Option<Vec<u8>> {
    face_in(corpus_dir().as_deref(), name)
}

fn record(name: &'static str, why: String) {
    eprintln!("SKIP face {name}: {why}");
    if let Ok(mut v) = MISSING.lock() {
        v.push((name, why));
    }
}


pub fn missing() -> Vec<(&'static str, String)> {
    MISSING.lock().map(|v| v.clone()).unwrap_or_default()
}


pub fn reset_missing() {
    if let Ok(mut v) = MISSING.lock() {
        v.clear();
    }
}

