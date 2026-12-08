




use crate::formats::xml;
use crate::formats::zip::{self, Archive};

pub const RT_OFFICE_DOCUMENT: &str = "officeDocument";

#[derive(Debug)]
pub enum Error {
    Zip(zip::Error),
    Xml { part: String, error: xml::Error },
    
    Missing(String),
}

impl Error {
    pub fn is_limit(&self) -> bool {
        match self {
            Error::Zip(e) => e.is_limit(),
            Error::Xml { error, .. } => error.is_limit(),
            Error::Missing(_) => false,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Zip(e) => write!(f, "{e}"),
            Error::Xml { part, error } => write!(f, "{part}: {error}"),
            Error::Missing(p) => write!(f, "the package has no {p}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<zip::Error> for Error {
    fn from(e: zip::Error) -> Self {
        Error::Zip(e)
    }
}




pub fn clean(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches('/').to_string()
}

pub fn split_dir(part: &str) -> (&str, &str) {
    let p = part.trim_start_matches('/');
    match p.rfind('/') {
        Some(i) => (p.get(..i).unwrap_or(""), p.get(i + 1..).unwrap_or("")),
        None => ("", p),
    }
}

pub fn rels_path(part: &str) -> String {
    let (dir, file) = split_dir(part);
    if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") }
}


pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        let hex = (c == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}



pub fn resolve(dir: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("").replace('\\', "/");
    let mut segs: Vec<&str> = if target.starts_with('/') { Vec::new() } else { dir.split('/').filter(|s| !s.is_empty()).collect() };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    segs.join("/")
}



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rel {
    pub id: String,
    
    pub kind: String,
    
    pub target: String,
    pub external: bool,
}

impl Rel {
    
    pub fn is(&self, name: &str) -> bool {
        self.kind.rsplit('/').next() == Some(name)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rels(pub Vec<Rel>);

impl Rels {
    
    pub fn parse(bytes: &[u8], source: &str) -> Rels {
        let Ok(root) = xml::parse(bytes) else { return Rels::default() };
        let dir = split_dir(source).0;
        let mut out = Vec::new();
        for e in root.elements().filter(|e| e.local() == "Relationship") {
            let (Some(id), Some(kind), Some(target)) = (e.attr("Id"), e.attr("Type"), e.attr("Target")) else { continue };
            let external = e.attr("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External"));
            let target = if external { target.to_string() } else { percent_decode(&resolve(dir, target)) };
            out.push(Rel { id: id.to_string(), kind: kind.to_string(), target, external });
        }
        Rels(out)
    }

    pub fn first(&self, kind: &str) -> Option<&Rel> {
        self.0.iter().find(|r| !r.external && r.is(kind))
    }

    
    pub fn by_id(&self, id: &str) -> Option<&Rel> {
        self.0.iter().find(|r| r.id == id)
    }

    pub fn all<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Rel> {
        self.0.iter().filter(move |r| !r.external && r.is(kind))
    }
}

#[derive(Clone, Debug, Default)]
pub struct ContentTypes {
    defaults: Vec<(String, String)>,
    overrides: Vec<(String, String)>,
}

impl ContentTypes {
    pub fn parse(bytes: &[u8]) -> ContentTypes {
        let Ok(root) = xml::parse(bytes) else { return ContentTypes::default() };
        let mut ct = ContentTypes::default();
        for e in root.elements() {
            match (e.local(), e.attr("ContentType")) {
                ("Default", Some(t)) => {
                    if let Some(x) = e.attr("Extension") {
                        ct.defaults.push((x.to_ascii_lowercase(), t.to_string()));
                    }
                }
                ("Override", Some(t)) => {
                    if let Some(p) = e.attr("PartName") {
                        ct.overrides.push((clean(p).to_ascii_lowercase(), t.to_string()));
                    }
                }
                _ => {}
            }
        }
        ct
    }

    pub fn of(&self, part: &str) -> Option<&str> {
        let name = clean(part).to_ascii_lowercase();
        if let Some((_, t)) = self.overrides.iter().find(|(p, _)| *p == name) {
            return Some(t);
        }
        let ext = name.rsplit('.').next()?;
        self.defaults.iter().find(|(x, _)| x == ext).map(|(_, t)| t.as_str())
    }
}



#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: u64,
    pub max_part: u64,
    pub max_total: u64,
}

impl Limits {
    
    pub const DOCUMENT: Limits = Limits { max_entries: 20_000, max_part: 64 << 20, max_total: 192 << 20 };
}

pub struct Package<'a> {
    zip: Archive<'a>,
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8], limits: Limits) -> Result<Package<'a>, Error> {
        let zip = Archive::open(bytes, zip::Limits { max_entries: limits.max_entries, max_entry_bytes: limits.max_part, max_total_bytes: limits.max_total })?;
        Ok(Package { zip })
    }

    
    pub fn warnings(&self) -> &[String] {
        self.zip.warnings()
    }

    
    pub fn declared_size(&self, part: &str) -> Option<u64> {
        let i = self.zip.find(part).ok().flatten()?;
        self.zip.entries().get(i).map(|e| e.declared_size())
    }

    pub fn has(&self, part: &str) -> bool {
        
        self.zip.find(part).map(|f| f.is_some()).unwrap_or(true)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.zip.entries().iter().filter(|e| !e.is_dir()).map(|e| e.name.as_str())
    }

    pub fn has_duplicate_names(&self) -> bool {
        self.zip.has_duplicate_names()
    }

    pub fn bytes_used(&self) -> u64 {
        self.zip.bytes_used()
    }

    pub fn get(&mut self, part: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.zip.read_by_name(part)?)
    }

    pub fn xml(&mut self, part: &str) -> Result<Option<xml::El>, Error> {
        match self.get(part)? {
            Some(b) => xml::parse(&b).map(Some).map_err(|error| Error::Xml { part: part.to_string(), error }),
            None => Ok(None),
        }
    }

    pub fn rels(&mut self, part: &str) -> Result<Rels, Error> {
        Ok(self.get(&rels_path(part))?.map(|b| Rels::parse(&b, part)).unwrap_or_default())
    }

    pub fn content_types(&mut self) -> Result<ContentTypes, Error> {
        Ok(self.get("[Content_Types].xml")?.map(|b| ContentTypes::parse(&b)).unwrap_or_default())
    }

    
    pub fn main_part(&mut self) -> Result<Option<String>, Error> {
        Ok(self.rels("")?.first(RT_OFFICE_DOCUMENT).map(|r| r.target.clone()).filter(|t| self.has(t)))
    }
}
