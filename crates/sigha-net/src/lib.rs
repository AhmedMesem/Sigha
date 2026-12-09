//! The transport: a name resolved, a connection opened, a request spoken, and
//! the bytes that come back.
//!
//! Everything here is written in this tree. The resolver reads /etc/hosts and
//! then asks the nameservers in /etc/resolv.conf; the socket is the operating
//! system's, through std, not a crate's; the request is HTTP/1.1 as this
//! program needs it; and the secure layer, landing primitive by primitive, is
//! built on the hash in `sigha-base` rather than on anything outside.
//!
//! The one function most callers want is [`fetch`]: a url in, the bytes out,
//! with a deadline over the whole operation, a cap on how much will be read,
//! and a resume from a byte offset. Everything under it is public because a
//! caller that needs a head, a range or a resolver should not have to grow its
//! own copy.
//!
//! Two rules hold across the module. A route that does not exist is an error
//! with a name of its own ([`Error::NoRoute`]), never a failure: https is not
//! written yet, and a caller that cannot tell "no route" from "the route
//! failed" will tell the person in front of it the wrong thing. And a host
//! name is converted to its ascii form exactly once, in [`url::Url::parse`],
//! so the resolver, the request and the report all see the same name.
// The Windows random source is the one place in this crate that steps outside Rust: there
// is no generator here to write (see `crypto::random`), and this tree takes no dependency.
// `deny` rather than `forbid` so that exception can be granted to that one module by name;
// every other line of this crate is still checked, and a second one would not compile
// without a visible `allow` beside it.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The rule for these four lints, everywhere they are denied: expect_used and panic
// may be allowed in test code, but only where the failure already says what failed;
// unwrap_used and indexing_slicing are never allowed in tests, and a site that has
// one gets a check or a message instead of an exception.

pub mod crypto;
pub mod dns;
pub mod fetch;
pub mod http;
pub mod punycode;
pub mod tcp;
pub mod url;

use std::fmt;

pub use fetch::{Fetched, Options, fetch};
pub use tcp::Deadline;
pub use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The url's shape is wrong: no scheme, no host, a port that is not a port.
    Url { what: String, detail: String },
    /// The host is not a name: an empty label, a label too long once encoded,
    /// a code point punycode cannot carry.
    Host { what: String, detail: String },
    /// The route exists in the url and not in this program.
    NoRoute { what: String, detail: String },
    Dns { host: String, detail: String },
    Connect { attempts: Vec<String> },
    Timeout { phase: &'static str, ms: u64 },
    TooLarge { what: String, cap: u64 },
    Protocol { at: &'static str, detail: String },
    Redirect { detail: String },
    /// A reply this client will not take: well formed, and carrying something it
    /// cannot undo. Not a protocol error, because nothing was malformed.
    Coding { detail: String },
    Status { code: u16, reason: String, url: String },
    Range { detail: String },
    /// A primitive refused its input: more output than the construction can
    /// produce, or a key that is not a key.
    Crypto { what: String, detail: String },
    Io { at: &'static str, detail: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Url { what, detail } => write!(f, "malformed url {}: {}", what, detail),
            Error::Host { what, detail } => write!(f, "not a host name {}: {}", what, detail),
            Error::NoRoute { what, detail } => write!(f, "no route: {} ({})", what, detail),
            Error::Dns { host, detail } => write!(f, "cannot resolve {}: {}", host, detail),
            Error::Connect { attempts } => write!(f, "cannot connect: {}", attempts.join("; ")),
            Error::Timeout { phase, ms } => {
                write!(f, "the deadline ran out after {} ms while trying to {}", ms, phase)
            }
            Error::TooLarge { what, cap } => write!(f, "refused: {} is larger than the {} byte cap", what, cap),
            Error::Protocol { at, detail } => write!(f, "malformed reply at {}: {}", at, detail),
            Error::Redirect { detail } => write!(f, "redirect: {}", detail),
            Error::Coding { detail } => write!(f, "refused: {}", detail),
            Error::Status { code, reason, url } => write!(f, "the server answered {} {} for {}", code, reason, url),
            Error::Range { detail } => write!(f, "the byte range did not line up: {}", detail),
            Error::Crypto { what, detail } => write!(f, "refused in {}: {}", what, detail),
            Error::Io { at, detail } => write!(f, "io error while trying to {}: {}", at, detail),
        }
    }
}

impl std::error::Error for Error {}

impl From<Error> for String {
    fn from(e: Error) -> String {
        e.to_string()
    }
}
