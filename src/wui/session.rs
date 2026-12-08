




















use std::path::{Path, PathBuf};


#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    
    
    
    pub panel_width: Option<f32>,
    
    pub files: Vec<PathBuf>,
}

const HEADER: &str = "sigha-session 1";

impl Session {
    
    
    
    pub fn path() -> Option<PathBuf> {
        let base = match std::env::var_os("XDG_CONFIG_HOME") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir),
            _ => {
                let home = std::env::var_os("HOME")?;
                PathBuf::from(home).join(".config")
            }
        };
        Some(base.join("sigha").join("session"))
    }

    
    pub fn load(min: f32, max: f32) -> Session {
        match Self::path() {
            Some(p) => Self::load_at(&p, min, max),
            None => Session::default(),
        }
    }

    
    
    
    pub fn load_at(path: &Path, min: f32, max: f32) -> Session {
        match std::fs::read_to_string(path) {
            Ok(text) => Session::parse(&text, min, max),
            Err(_) => Session::default(),
        }
    }

    
    
    pub fn parse(text: &str, min: f32, max: f32) -> Session {
        let mut out = Session::default();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(HEADER) {
            
            return out;
        }
        for line in lines {
            let Some((key, value)) = line.split_once(' ') else {
                continue;
            };
            match key {
                "width" => {
                    if let Ok(w) = value.trim().parse::<f32>() {
                        if w.is_finite() {
                            out.panel_width = Some(w.clamp(min, max));
                        }
                    }
                }
                "file" => {
                    let path = unescape(value);
                    if !path.is_empty() {
                        out.files.push(PathBuf::from(path));
                    }
                }
                _ => {}
            }
        }
        out
    }

    
    pub fn render(&self) -> String {
        let mut s = String::with_capacity(64 + self.files.len() * 64);
        s.push_str(HEADER);
        s.push('\n');
        if let Some(w) = self.panel_width {
            s.push_str(&format!("width {w:.1}\n"));
        }
        for f in &self.files {
            s.push_str("file ");
            s.push_str(&escape(&f.to_string_lossy()));
            s.push('\n');
        }
        s
    }

    
    
    
    
    
    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        self.save_at(&path);
    }

    
    
    pub fn save_at(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            if std::fs::create_dir_all(dir).is_err() {
                return;
            }
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, self.render()).is_err() {
            return;
        }
        let _ = std::fs::rename(&tmp, path);
    }

    
    
    pub fn save_if_changed(&self, last: &Session) {
        if self != last {
            self.save();
        }
    }
}




fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            
            
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

