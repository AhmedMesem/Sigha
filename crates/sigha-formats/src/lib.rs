#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The rule for these four lints, everywhere they are denied: expect_used and panic
// may be allowed in test code, but only where the failure already says what failed;
// unwrap_used and indexing_slicing are never allowed in tests, and a site that has
// one gets a check or a message instead of an exception.

pub use sigha_compress::deflate::crc;
pub use sigha_compress::deflate::deflate;
pub use sigha_compress::deflate::inflate;

pub mod axml;
pub mod compat;
pub mod docx;
pub mod elf;
pub mod edit;
pub mod docx_model;
pub mod epub;
pub mod html;
pub mod link;
pub mod images;
pub mod odt;
pub mod opc;
pub mod pdf_cff;
pub mod pdf_crypt;
pub mod pdf;
pub mod pdf_image;
pub mod pdf_runs;
pub mod pdf_text;
mod pdf_truetype;
pub mod pe;
pub mod pptx;
pub mod rtf;
pub mod symbol_fonts;
pub mod sniff;
mod tables;
pub mod threemf;
pub mod xlsx;
pub mod warn;
pub mod xml;
pub mod zip;
pub mod zip_write;

pub use sniff::{Family, Kind};

#[derive(Debug)]
pub enum Error {
    
    Unsupported(Option<Kind>),
    Package(opc::Error),
    
    ImageLimit { what: &'static str, limit: u64 },
    
    Limit { what: &'static str, limit: u64 },
    
    Pdf(String),
    
    Encrypted,

    /// A package whose model part could not be read as a model: which part, and
    /// what was wrong with it.
    Model { part: String, message: String },

    /// A file that could not be written: what was being written, and why. A
    /// writer that builds a container fails here, not in the model it built.
    Write { what: String, message: String },
}

impl Error {
    
    pub fn is_limit(&self) -> bool {
        matches!(self, Error::ImageLimit { .. } | Error::Limit { .. }) || matches!(self, Error::Package(e) if e.is_limit())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported(Some(Kind::Zip)) => write!(f, "a ZIP archive that is not a readable Office document"),
            Error::Unsupported(Some(k)) => write!(f, "{} files are not readable yet", k.extension()),
            Error::Unsupported(None) => write!(f, "unrecognised file format"),
            Error::Package(e) => write!(f, "{e}"),
            Error::ImageLimit { what, limit } => write!(f, "the document has more than {limit} {what}"),
            Error::Limit { what, limit } => write!(f, "the file is past the limit of {limit} {what}"),
            Error::Pdf(m) => write!(f, "pdf: {m}"),
            Error::Model { part, message } => write!(f, "3mf: {}: {}", part, message),
            Error::Write { what, message } => write!(f, "{}: {}", what, message),
            Error::Encrypted => write!(f, "this file needs a password"),
        }
    }
}

impl std::error::Error for Error {}

impl From<opc::Error> for Error {
    fn from(e: opc::Error) -> Self {
        Error::Package(e)
    }
}

fn refine_zip(bytes: &[u8]) -> Kind {
    let Ok(mut pkg) = opc::Package::open(bytes, opc::Limits { max_entries: 20_000, max_part: 1 << 20, max_total: 1 << 20 }) else {
        return Kind::Zip;
    };
    
    if let Ok(Some(m)) = pkg.get("mimetype") {
        
        let m = m.as_slice();
        if m.starts_with(b"application/vnd.oasis.opendocument.text") {
            return Kind::Odt;
        }
        if m.starts_with(b"application/vnd.oasis.opendocument.spreadsheet") {
            return Kind::Ods;
        }
        if m.starts_with(b"application/vnd.oasis.opendocument.presentation") {
            return Kind::Odp;
        }
        if m == b"application/epub+zip" {
            return Kind::Epub;
        }
    }
    if pkg.has("[Content_Types].xml") {
        if pkg.has("word/document.xml") {
            return Kind::Docx;
        }
        if pkg.has("xl/workbook.xml") {
            return Kind::Xlsx;
        }
        if pkg.has("ppt/presentation.xml") {
            return Kind::Pptx;
        }
    }
    Kind::Zip
}

pub fn identify(bytes: &[u8]) -> Option<Kind> {
    match sniff::identify(bytes)? {
        Kind::Zip => Some(refine_zip(bytes)),
        k => Some(k),
    }
}

pub fn read_text(bytes: &[u8]) -> Result<String, Error> {
    let kind = identify(bytes);
    match kind {
        Some(Kind::Docx) => {
            let mut pkg = opc::Package::open(bytes, opc::Limits::DOCUMENT)?;
            Ok(docx::extract(&mut pkg)?.to_text())
        }
        Some(Kind::Pdf) => pdf_text::extract(bytes),
        k => Err(Error::Unsupported(k)),
    }
}

#[derive(Debug)]
pub struct Parsed {
    pub doc: sigha_base::model::Doc,
    
    pub warnings: Vec<String>,
}

pub fn read_doc(bytes: &[u8]) -> Result<Parsed, Error> {
    match identify(bytes) {
        Some(Kind::Docx) => docx_model::read(bytes, opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT),
        Some(Kind::Odt) => odt::read(bytes, opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT),
        Some(Kind::Epub) => epub::read(bytes, opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT),
        Some(Kind::Rtf) => rtf::read(bytes, images::ImageLimits::DEFAULT),
        Some(Kind::Xlsx) => xlsx::read_doc(bytes, opc::Limits::DOCUMENT),
        Some(Kind::Pptx) => pptx::read_doc(bytes, opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT),
        k => Err(Error::Unsupported(k)),
    }
}
