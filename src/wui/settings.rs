












use super::strings::Lang;
use std::path::{Path, PathBuf};



const HEADER: &str = "sigha-settings 1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    
    
    
    pub lang: Option<Lang>,
}

impl Settings {
    
    
    pub fn path() -> Option<PathBuf> {
        let base = match std::env::var_os("XDG_CONFIG_HOME") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir),
            _ => {
                let home = std::env::var_os("HOME")?;
                PathBuf::from(home).join(".config")
            }
        };
        Some(base.join("sigha").join("settings"))
    }

    
    
    
    pub fn load() -> Settings {
        match Self::path() {
            Some(p) => Self::load_at(&p),
            None => Settings::default(),
        }
    }

    
    
    
    pub fn load_at(path: &Path) -> Settings {
        match std::fs::read_to_string(path) {
            Ok(text) => Settings::parse(&text),
            Err(_) => Settings::default(),
        }
    }

    
    
    pub fn parse(text: &str) -> Settings {
        let mut out = Settings::default();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(HEADER) {
            
            return out;
        }
        for line in lines {
            let Some((key, value)) = line.split_once(' ') else {
                continue;
            };
            if key == "lang" {
                
                
                
                
                out.lang = super::strings::ALL
                    .iter()
                    .find(|l| l.code == value.trim())
                    .map(|l| l.lang);
            }
        }
        out
    }

    
    
    
    
    pub fn save(&self) -> std::io::Result<()> {
        match Self::path() {
            Some(p) => self.save_at(&p),
            None => Ok(()),
        }
    }

    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = String::from(HEADER);
        text.push('\n');
        if let Some(l) = self.lang {
            text.push_str("lang ");
            text.push_str(l.info().code);
            text.push('\n');
        }
        std::fs::write(path, text)
    }
}








pub fn resolve(saved: Option<Lang>, env: &str) -> Lang {
    match saved {
        Some(l) => l,
        None => Lang::resolve(env),
    }
}


pub fn ui_lang() -> Lang {
    resolve(
        Settings::load().lang,
        &std::env::var("SIGHA_UI_LANG").unwrap_or_default(),
    )
}

