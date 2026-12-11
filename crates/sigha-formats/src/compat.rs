use crate::zip::{Archive, Error, Limits};

pub const LIMITS: Limits = Limits { max_entries: 20_000, max_entry_bytes: 32 << 20, max_total_bytes: 192 << 20 };

const MAX_FILE: u64 = 1 << 30;

fn load(path: &str) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {}", path, e))?;
    if meta.len() > MAX_FILE {
        return Err(format!("{}: larger than {} bytes", path, MAX_FILE));
    }
    std::fs::read(path).map_err(|e| format!("{}: {}", path, e))
}

pub struct Zip {
    path: String,
    archive: Archive<'static>,
}

impl Zip {
    pub fn open(path: &str) -> Result<Zip, String> {
        let archive = Archive::open_owned(load(path)?, LIMITS).map_err(|e| format!("{}: bad zip: {}", path, e))?;
        Ok(Zip { path: path.to_string(), archive })
    }

    pub fn names(&self) -> Vec<String> {
        self.archive.entries().iter().filter(|e| !e.is_dir()).map(|e| e.name.clone()).collect()
    }

    pub fn read_part(&mut self, what: &str, name: &str) -> Result<Option<String>, String> {
        match self.archive.read_by_name(name) {
            Ok(Some(buf)) => Ok(Some(String::from_utf8_lossy(&buf).to_string())),
            Ok(None) => Ok(None),
            
            Err(e @ Error::AmbiguousName { .. }) => Err(format!("{} part {}: {}", what, name, e)),
            Err(e) => Err(format!("{} part {}: {}", what, name, e)),
        }
    }

    pub fn warnings(&self) -> &[String] {
        self.archive.warnings()
    }

    pub fn path(&self) -> &str {
        &self.path
    }
}

pub fn read_part_warn(path: &str, name: &str) -> Result<(Option<String>, Vec<String>), String> {
    let mut z = Zip::open(path)?;
    let text = z.read_part("docx", name)?;
    Ok((text, z.warnings().to_vec()))
}

pub fn read_part(path: &str, name: &str) -> Result<Option<String>, String> {
    Zip::open(path)?.read_part("docx", name)
}

/// The names in the archive, or `None` when the file is not an archive this
/// reader can open.
///
/// An archive past a ceiling is not one that could not be read: its names are
/// there, and answering `None` says "not a zip, look at the bytes instead". The
/// refusal is a `String` like every other error in this module, but it is only
/// produced for the ceilings, so a caller can tell the two apart by asking for
/// it at all.
pub fn zip_names(path: &str, max: usize) -> Result<Option<Vec<String>>, String> {
    let Ok(bytes) = load(path) else {
        return Ok(None);
    };
    match Archive::open_owned(bytes, LIMITS) {
        Ok(archive) => Ok(Some(
            archive.entries().iter().filter(|e| !e.is_dir()).map(|e| e.name.clone()).take(max).collect(),
        )),
        Err(e) if e.is_limit() => Err(format!("{path}: {e}")),
        Err(_) => Ok(None),
    }
}
