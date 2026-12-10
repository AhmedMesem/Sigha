//! What a document reader says when it cannot do what the file asks, and how
//! loud it says it.
//!
//! Both types are primitives on purpose: a drawing, a mesh and a page all refuse
//! in the same words, and the crates that read them sit side by side rather than
//! one inside the other. The collection they land in - the notes, the losses, the
//! counts - belongs to the document type that produced it, not here.

use std::fmt;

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
