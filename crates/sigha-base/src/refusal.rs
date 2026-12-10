use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RepairKind {
    Xref { objects: usize },
    ZipDirectory { entries: usize },
    JpegTail,
    Utf8 { replaced: usize },
    
    Cp1256 { chars: usize },
    
    Utf16 { chars: usize },
    PngCrc { fixed: usize, dropped: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub enum RefusalKind {
    
    InputNotFound,
    
    Unidentified { name_ext: String },
    
    NotImplemented { from_ext: String, from_kind: String, to_ext: String },

    /// The bytes are a format this build recognises and has no reader for.
    ///
    /// This is not `Unidentified`: the file was identified, and saying the name
    /// is not a format this build knows is a claim about the world when the
    /// truth is a claim about this build. It is not `Unreadable` either: that
    /// one says the file may be damaged or not what its name says, and here the
    /// file is exactly what it says it is. Recognition is not reading: nothing
    /// in this build decodes these bytes.
    RecognisedNotCarried { format: String, name_ext: String },
    
    EmptyDocument,
    
    NoTextFound,
    
    ToolMissing { tool: String },
    
    LanguageDataMissing { lang: String },
    
    Unreadable { kind: String },
    
    WriteFailed,
    
    /// The repair worked and the conversion after it did not. Carries where the
    /// repaired copy was saved, because that copy stays on the disk: a person
    /// told their file was repaired needs to know which file, and a window that
    /// reads the kind has no other way to name it.
    RepairFailed { what: RepairKind, inner: Box<RefusalKind>, copy: String },
    
    /// The repair worked and the copy could not be written where the run was
    /// asked to put it. The run stopped because of the folder, not the file: the
    /// person's file has already been repaired and only needs somewhere it can
    /// be written, so this must not be counted among the files that could not be
    /// read. Carries the folder, because a sentence that names the file and
    /// hides the folder sends people to look at the wrong one.
    RepairNotWritten { what: RepairKind, folder: String },
    
    Failed,

    /// The converter itself stopped, rather than failing on the file. Carries
    /// the input it was working on, because a sentence that says something
    /// stopped without saying what it was working on is true and useless.
    ConverterStopped { path: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub kind: RefusalKind,
    
    pub text: String,
}

impl Refusal {
    pub fn new(kind: RefusalKind, text: impl Into<String>) -> Refusal {
        Refusal { kind, text: text.into() }
    }

    pub fn unreadable(kind: &str, e: String) -> Refusal {
        Refusal::new(RefusalKind::Unreadable { kind: kind.to_string() }, e)
    }

    pub fn write_failed(e: String) -> Refusal {
        Refusal::new(RefusalKind::WriteFailed, e)
    }

    pub fn tool_or(e: String, otherwise: RefusalKind) -> Refusal {
        let low = e.to_lowercase();
        
        if let Some((_, rest)) = low.split_once("language data missing:") {
            let lang = rest
                .split(|c: char| c == ',' || c == '\n')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            return Refusal::new(RefusalKind::LanguageDataMissing { lang }, e);
        }
        if low.contains("ffmpeg is not installed") {
            return Refusal::new(RefusalKind::ToolMissing { tool: "ffmpeg".into() }, e);
        }
        
        if low.starts_with("qari: model files not found") || low.starts_with("qari: needs an x86-64") || low.starts_with("qari: this cpu lacks") {
            return Refusal::new(RefusalKind::ToolMissing { tool: "Qari".into() }, e);
        }
        Refusal::new(otherwise, e)
    }

    pub fn message(&self) -> &str {
        &self.text
    }

    pub fn with_suffix(mut self, s: &str) -> Refusal {
        self.text.push_str(s);
        self
    }
}

impl From<&str> for Refusal {
    fn from(e: &str) -> Refusal {
        Refusal::new(RefusalKind::Failed, e)
    }
}

impl From<String> for Refusal {
    fn from(e: String) -> Refusal {
        Refusal::new(RefusalKind::Failed, e)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

pub type Res<T> = Result<T, Refusal>;

/// How loud a note is: information about what was read, or a warning about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Something the reader did, stated because the file did not say it.
    Info,
    /// Something a person should be told without opening the file.
    Warning,
}

/// Why a document could not be read, or could not be written.
#[derive(Debug)]
pub enum Error {
    /// The document asks for something this program does not do.
    Unsupported { feature: String, detail: String },
    /// The document is not what its format says it is, at a stated place.
    Malformed { format: &'static str, location: String, message: String },
    /// A number the format forbids: a NaN or an infinity where a coordinate goes.
    NonFinite { format: &'static str, location: String },
    /// A reference that points outside the file it came in.
    PathEscape(String),
    /// The file could not be read from or written to the disk.
    Io(String),
}

impl Error {
    pub fn io(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
    pub fn unsupported(feature: impl Into<String>, detail: impl Into<String>) -> Error {
        Error::Unsupported { feature: feature.into(), detail: detail.into() }
    }
    pub fn malformed(format: &'static str, location: impl Into<String>, message: impl Into<String>) -> Error {
        Error::Malformed { format, location: location.into(), message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported { feature, detail } => write!(f, "unsupported: {} ({})", feature, detail),
            Error::Malformed { format, location, message } => write!(f, "malformed {} at {}: {}", format, location, message),
            Error::NonFinite { format, location } => write!(f, "non-finite number in {} at {}", format, location),
            Error::PathEscape(p) => write!(f, "refused: resource path escapes the file's directory: {}", p),
            Error::Io(e) => write!(f, "io error: {}", e),
        }
    }
}
impl std::error::Error for Error {}
