













use std::path::{Path, PathBuf};




pub const MAX_ROWS: usize = 1200;


pub const MAX_DEPTH: u16 = 16;


#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
    
    pub depth: u16,
    
    pub open: bool,
    
    
    pub accepted: bool,
}

pub struct Tree {
    pub root: PathBuf,
    expanded: Vec<PathBuf>,
    pub rows: Vec<Row>,
    
    
    
    
    pub filter: String,
}



pub fn name_matches(filter: &str, name: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    needle.is_empty() || name.to_lowercase().contains(&needle)
}




pub(crate) fn accepted(name: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    crate::kind_of(&ext) != "unknown"
}

impl Tree {
    
    
    pub fn open(root: PathBuf) -> Tree {
        let mut t = Tree {
            expanded: vec![root.clone()],
            root,
            rows: Vec::new(),
            filter: String::new(),
        };
        t.rebuild();
        t
    }

    pub fn is_open(&self, p: &Path) -> bool {
        self.expanded.iter().any(|q| q.as_path() == p)
    }

    
    
    pub fn toggle(&mut self, p: &Path) {
        
        
        
        if !self.filter.trim().is_empty() {
            return;
        }
        if let Some(i) = self.expanded.iter().position(|q| q.as_path() == p) {
            self.expanded.remove(i);
        } else {
            self.expanded.push(p.to_path_buf());
        }
        self.rebuild();
    }

    
    
    pub fn set_filter(&mut self, f: &str) {
        if self.filter == f {
            return;
        }
        self.filter = f.to_string();
        self.rebuild();
    }

    pub fn rebuild(&mut self) {
        let mut out = Vec::new();
        let root = self.root.clone();
        if self.filter.trim().is_empty() {
            self.walk(&root, 0, &mut out);
        } else {
            let filter = self.filter.clone();
            self.walk_matching(&root, 0, &filter, &mut out);
        }
        self.rows = out;
    }

    
    
    
    
    fn walk_matching(
        &self,
        dir: &Path,
        depth: u16,
        filter: &str,
        out: &mut Vec<Row>,
    ) -> bool {
        if out.len() >= MAX_ROWS || depth >= MAX_DEPTH {
            return false;
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => return false,
        };
        let mut dirs: Vec<(String, PathBuf)> = Vec::new();
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                dirs.push((name, e.path()));
            } else {
                files.push((name, e.path()));
            }
        }
        let by_name = |a: &(String, PathBuf), b: &(String, PathBuf)| {
            a.0.to_lowercase().cmp(&b.0.to_lowercase())
        };
        dirs.sort_by(by_name);
        files.sort_by(by_name);
        let mut any = false;
        for (name, path) in dirs {
            if out.len() >= MAX_ROWS {
                return any;
            }
            let at = out.len();
            out.push(Row {
                path: path.clone(),
                name,
                dir: true,
                depth,
                open: true,
                accepted: true,
            });
            let mut kids = Vec::new();
            if self.walk_matching(&path, depth + 1, filter, &mut kids) {
                out.extend(kids);
                any = true;
            } else {
                out.truncate(at);
            }
        }
        for (name, path) in files {
            if out.len() >= MAX_ROWS {
                return any;
            }
            if name_matches(filter, &name) {
                let accepted = accepted(&name);
                out.push(Row {
                    path,
                    name,
                    dir: false,
                    depth,
                    open: false,
                    accepted,
                });
                any = true;
            }
        }
        any
    }

    fn walk(&self, dir: &Path, depth: u16, out: &mut Vec<Row>) {
        if out.len() >= MAX_ROWS {
            return;
        }
        if depth >= MAX_DEPTH {
            return;
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => return,
        };
        let mut dirs: Vec<(String, PathBuf)> = Vec::new();
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                dirs.push((name, e.path()));
            } else {
                files.push((name, e.path()));
            }
        }
        let by_name = |a: &(String, PathBuf), b: &(String, PathBuf)| {
            a.0.to_lowercase().cmp(&b.0.to_lowercase())
        };
        dirs.sort_by(by_name);
        files.sort_by(by_name);
        for (name, path) in dirs {
            if out.len() >= MAX_ROWS {
                return;
            }
            let open = self.is_open(&path);
            out.push(Row {
                path: path.clone(),
                name,
                dir: true,
                depth,
                open,
                accepted: true,
            });
            if open {
                self.walk(&path, depth + 1, out);
            }
        }
        for (name, path) in files {
            if out.len() >= MAX_ROWS {
                return;
            }
            let accepted = accepted(&name);
            out.push(Row {
                path,
                name,
                dir: false,
                depth,
                open: false,
                accepted,
            });
        }
    }

    
    
    pub fn hit_cap(&self) -> bool {
        self.rows.len() >= MAX_ROWS
    }
}













pub fn config_root() -> Option<PathBuf> {
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|b| b.join("sigha"))
    })
    .clone()
}

fn pref_path_in(root: &Path, key: &str) -> PathBuf {
    root.join(key)
}



pub fn load_folder() -> Option<PathBuf> {
    load_folder_in(&config_root()?)
}

pub fn load_folder_in(root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(pref_path_in(root, "folder")).ok()?;
    let path = PathBuf::from(text.trim());
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

pub fn save_folder(p: &Path) {
    if let Some(root) = config_root() {
        save_folder_in(&root, p);
    }
}

pub fn save_folder_in(root: &Path, p: &Path) {
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::write(pref_path_in(root, "folder"), p.to_string_lossy().as_bytes());
}





pub fn load_picker_dir() -> Option<PathBuf> {
    load_picker_dir_in(&config_root()?)
}

pub fn load_picker_dir_in(root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(pref_path_in(root, "picker")).ok()?;
    let path = PathBuf::from(text.trim());
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

pub fn save_picker_dir(p: &Path) {
    if let Some(root) = config_root() {
        save_picker_dir_in(&root, p);
    }
}

pub fn save_picker_dir_in(root: &Path, p: &Path) {
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::write(pref_path_in(root, "picker"), p.to_string_lossy().as_bytes());
}








use super::draw::Cmd;
use super::tree::{Constraints, Ctx, Node, Size, Widget};

pub struct Disclosure {
    pub open: bool,
    pub rtl: bool,
    pub size: f32,
    pub rgb: [u8; 3],
}

impl Widget for Disclosure {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.size.min(c.max_w),
                h: self.size.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (w, h) = (node.size.w, node.size.h);
        let (cx, cy) = (origin.0 + w * 0.5, origin.1 + h * 0.5);
        
        let t = (w.min(h) * 0.3125).max(3.0);
        let p = if self.open {
            
            [(cx - t, cy - t * 0.5), (cx + t, cy - t * 0.5), (cx, cy + t)]
        } else if self.rtl {
            
            [(cx + t * 0.5, cy - t), (cx + t * 0.5, cy + t), (cx - t, cy)]
        } else {
            [(cx - t * 0.5, cy - t), (cx - t * 0.5, cy + t), (cx + t, cy)]
        };
        out.push(Cmd::Tri {
            p,
            color: [
                self.rgb[0] as f32 / 255.0,
                self.rgb[1] as f32 / 255.0,
                self.rgb[2] as f32 / 255.0,
                1.0,
            ],
        });
    }
}

