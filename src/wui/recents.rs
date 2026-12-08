








use std::path::{Path, PathBuf};




pub const CAP: usize = 12;


#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    pub opened_at: u64,
}




fn pref_path_in(root: &Path) -> PathBuf {
    root.join("recent")
}




pub fn load() -> Vec<Recent> {
    match crate::wui::fs_tree::config_root() {
        Some(root) => load_in(&root),
        None => Vec::new(),
    }
}



pub fn load_in(root: &Path) -> Vec<Recent> {
    let Ok(text) = std::fs::read_to_string(pref_path_in(root)) else {
        return Vec::new();
    };
    let mut out: Vec<Recent> = Vec::new();
    for line in text.lines() {
        let Some((secs, path)) = line.split_once('\t') else {
            continue;
        };
        let Ok(opened_at) = secs.parse::<u64>() else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        out.push(Recent { path: PathBuf::from(path), opened_at });
    }
    out.sort_by(|a, b| b.opened_at.cmp(&a.opened_at));
    out.truncate(CAP);
    out
}





pub fn add(p: &Path) -> Vec<Recent> {
    match crate::wui::fs_tree::config_root() {
        Some(root) => add_at_in(&root, p, now_secs()),
        None => Vec::new(),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn add_at_in(root: &Path, p: &Path, at: u64) -> Vec<Recent> {
    let mut list = load_in(root);
    list.retain(|r| r.path != p);
    list.insert(0, Recent { path: p.to_path_buf(), opened_at: at });
    list.truncate(CAP);
    let file = pref_path_in(root);
    let _ = std::fs::create_dir_all(root);
    let mut text = String::new();
    for r in &list {
        text.push_str(&r.opened_at.to_string());
        text.push('\t');
        text.push_str(&r.path.to_string_lossy());
        text.push('\n');
    }
    let _ = std::fs::write(file, text);
    list
}

