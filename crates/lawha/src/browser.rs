use std::path::{Path, PathBuf};

/// Why the browser could not show a folder. The reason is held here and the
/// sentence comes from the interface table when it is drawn, so the message a
/// person reads is in the language they chose rather than in this file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathErr {
    Missing,
    Unreadable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    
    pub accepted: bool,
}

fn ext_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn accepted(name: &str) -> bool {
    fileconv::kind_of(&ext_of(name)) != "unknown"
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Files,
    Folders,
}

pub struct Browser {
    pub mode: Mode,
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    
    pub error: Option<PathErr>,
    pub selected: Vec<usize>,
    pub cursor: usize,
    
    pub field: String,
    pub caret: usize,
    pub editing: bool,
    
    pub show_hidden: bool,
    
    pub dotfiles_hidden: usize,
}

impl Browser {
    pub fn new() -> Browser {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut b = Browser {
            mode: Mode::Files,
            path: cwd.clone(),
            entries: Vec::new(),
            error: None,
            selected: Vec::new(),
            cursor: 0,
            field: String::new(),
            caret: 0,
            editing: false,
            show_hidden: false,
            dotfiles_hidden: 0,
        };
        b.reload();
        b
    }

    pub fn open(&mut self, p: &Path) {
        self.field = p.to_string_lossy().into_owned();
        self.caret = self.field.chars().count();
        if !p.is_dir() {
            self.error = Some(if p.exists() { PathErr::Unreadable } else { PathErr::Missing });
            return;
        }
        let rd = match std::fs::read_dir(p) {
            Ok(r) => r,
            Err(_) => {
                self.error = Some(PathErr::Unreadable);
                return;
            }
        };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        self.dotfiles_hidden = 0;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && !self.show_hidden {
                self.dotfiles_hidden += 1;
                continue;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            
            if self.mode == Mode::Folders && !is_dir {
                continue;
            }
            let entry = Entry {
                accepted: is_dir || accepted(&name),
                name,
                path: e.path(),
                dir: is_dir,
            };
            if is_dir {
                dirs.push(entry);
            } else {
                files.push(entry);
            }
        }
        dirs.sort_by(|a, b| a.name.cmp(&b.name));
        files.sort_by(|a, b| a.name.cmp(&b.name));
        dirs.extend(files);
        self.path = p.to_path_buf();
        self.entries = dirs;
        if self.mode == Mode::Folders {
            
            self.selected.clear();
            self.cursor = 0;
            self.error = None;
            return;
        }
        self.error = None;
        self.selected.clear();
        self.cursor = 0;
    }

    pub fn reload(&mut self) {
        let p = self.path.clone();
        self.open(&p);
    }

    pub fn up(&mut self) {
        if let Some(parent) = self.path.parent() {
            let p = parent.to_path_buf();
            self.open(&p);
        }
    }

    pub fn enter(&mut self) -> Option<Vec<PathBuf>> {
        let cur = self.entries.get(self.cursor).cloned();
        if let Some(e) = &cur
            && e.dir {
                let p = e.path.clone();
                self.open(&p);
                return None;
            }
        let mut picked: Vec<PathBuf> = self
            .selected
            .iter()
            .filter_map(|&i| self.entries.get(i))
            .filter(|e| !e.dir && e.accepted)
            .map(|e| e.path.clone())
            .collect();
        if picked.is_empty()
            && let Some(e) = cur
                && e.accepted {
                    picked.push(e.path);
                }
        if picked.is_empty() {
            None
        } else {
            Some(picked)
        }
    }

    pub fn toggle(&mut self, i: usize) {
        self.cursor = i;
        match self.entries.get(i) {
            Some(e) if !e.dir && e.accepted => {}
            _ => return,
        }
        if let Some(p) = self.selected.iter().position(|&s| s == i) {
            self.selected.remove(p);
        } else {
            self.selected.push(i);
        }
    }

    pub fn move_cursor(&mut self, delta: i32) {
        if self.entries.is_empty() {
            return;
        }
        let n = self.entries.len() as i32;
        self.cursor = (self.cursor as i32 + delta).clamp(0, n - 1) as usize;
    }

    pub fn type_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        let at = self.byte_at(self.caret);
        self.field.insert(at, c);
        self.caret += 1;
    }

    pub fn backspace(&mut self) {
        if self.caret == 0 {
            return;
        }
        let at = self.byte_at(self.caret - 1);
        self.field.remove(at);
        self.caret -= 1;
    }

    pub fn left(&mut self) {
        self.caret = self.caret.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.caret = (self.caret + 1).min(self.field.chars().count());
    }

    pub fn submit_path(&mut self) {
        let p = PathBuf::from(self.field.trim());
        self.open(&p);
    }

    fn byte_at(&self, chars: usize) -> usize {
        self.field
            .char_indices()
            .nth(chars)
            .map(|(i, _)| i)
            .unwrap_or(self.field.len())
    }
}

impl Default for Browser {
    fn default() -> Self {
        Self::new()
    }
}
