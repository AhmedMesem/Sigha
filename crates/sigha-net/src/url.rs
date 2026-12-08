//! A url, parsed once, into the parts a request needs.
//!
//! This is where a name written in Arabic becomes the ascii name the resolver
//! can ask about, and it happens exactly once: [`Url::parse`] calls
//! [`super::punycode::to_ascii`], keeps the ascii form in `host`, and keeps the
//! form a person typed in `display_host` for the report line. Nothing
//! downstream re-encodes, because a name encoded twice is a name that resolves
//! never.
//!
//! Absolute urls only: `http://` or `https://` and a host. A relative
//! reference is resolved against a base by [`Url::resolve`], which is what a
//! redirect needs and the only reason this file carries the RFC 3986 merge and
//! the dot-segment walk.

use std::fmt;

use super::Error;
use super::punycode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

impl Scheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Scheme::Http => "http",
            Scheme::Https => "https",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Scheme::Http => 80,
            Scheme::Https => 443,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub scheme: Scheme,
    /// The ascii form, lower case: what the resolver is asked about and what
    /// goes in the Host header. Already punycode when the name was not ascii.
    pub host: String,
    /// The form to show a person. Equal to `host` unless the name came in
    /// non-ascii, in which case this is the name as typed.
    pub display_host: String,
    pub port: u16,
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

impl Url {
    pub fn parse(raw: &str) -> Result<Url, Error> {
        let s = raw.trim_matches(|c: char| c.is_ascii_whitespace() || c.is_control());
        let Some((scheme, rest)) = s.split_once("://") else {
            return Err(url_err(s, "no scheme: an absolute url starts with http:// or https://"));
        };
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "http" => Scheme::Http,
            // A route this program does not have yet, said as a route and not
            // as a failure: the caller can show "not yet" instead of "broke".
            "https" => {
                return Err(Error::NoRoute {
                    what: "https".into(),
                    detail: "the secure layer is not written yet, so http is the only route today".into(),
                });
            }
            other => {
                return Err(Error::NoRoute {
                    what: format!("scheme {:?}", other),
                    detail: "this program speaks http only".into(),
                });
            }
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, after) = rest.split_at(end);
        if authority.is_empty() {
            return Err(url_err(s, "no host"));
        }
        if authority.contains('@') {
            return Err(url_err(s, "a user name or password inside the url is not supported"));
        }
        let (raw_host, port) = split_authority(authority, scheme, s)?;
        let (ascii, display) = name_forms(&raw_host)?;
        let (before_fragment, fragment) = match after.split_once('#') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (after, None),
        };
        let (path, query) = match before_fragment.split_once('?') {
            Some((p, q)) => (p.to_string(), Some(q.to_string())),
            None => (before_fragment.to_string(), None),
        };
        let path = if path.is_empty() { "/".to_string() } else { path };
        Ok(Url { scheme, host: ascii, display_host: display, port, path, query, fragment })
    }

    /// A relative reference against this url, for a redirect's Location.
    pub fn resolve(base: &Url, reference: &str) -> Result<Url, Error> {
        let r = reference.trim();
        if r.contains("://") {
            return Url::parse(r);
        }
        if let Some(rest) = r.strip_prefix("//") {
            return Url::parse(&format!("{}://{}", base.scheme.as_str(), rest));
        }
        if let Some(f) = r.strip_prefix('#') {
            let mut u = base.clone();
            u.fragment = Some(f.to_string());
            return Ok(u);
        }
        let (before_fragment, fragment) = match r.split_once('#') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (r, None),
        };
        if let Some(q) = before_fragment.strip_prefix('?') {
            let mut u = base.clone();
            u.query = Some(q.to_string());
            u.fragment = fragment;
            return Ok(u);
        }
        let (path, query) = match before_fragment.split_once('?') {
            Some((p, q)) => (p, Some(q.to_string())),
            None => (before_fragment, None),
        };
        let mut u = base.clone();
        u.fragment = fragment;
        if path.is_empty() {
            if query.is_some() {
                u.query = query;
            }
            return Ok(u);
        }
        let merged = if path.starts_with('/') { path.to_string() } else { merge(base, path) };
        u.path = remove_dot_segments(&merged);
        u.query = query;
        Ok(u)
    }

    /// The host as a request puts it in brackets when it is an ipv6 literal.
    pub fn host_display(&self) -> String {
        if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() }
    }

    /// The Host header's value: the port is named only when it is not the
    /// scheme's own, which is what a server expects and what keeps two
    /// hostnames with a default port the same header.
    pub fn host_header(&self) -> String {
        if self.port == self.scheme.default_port() {
            self.host_display()
        } else {
            format!("{}:{}", self.host_display(), self.port)
        }
    }

    /// The request target: path and query, percent-encoded, fragment dropped
    /// because a fragment is the client's business and never crosses the wire.
    pub fn request_target(&self) -> String {
        let mut out = encode(&self.path);
        if let Some(q) = &self.query {
            out.push('?');
            out.push_str(&encode(q));
        }
        out
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}", self.scheme.as_str(), shown_host(self))?;
        if self.port != self.scheme.default_port() {
            write!(f, ":{}", self.port)?;
        }
        write!(f, "{}", encode(&self.path))?;
        if let Some(q) = &self.query {
            write!(f, "?{}", encode(q))?;
        }
        if let Some(x) = &self.fragment {
            write!(f, "#{}", encode(x))?;
        }
        Ok(())
    }
}

fn shown_host(u: &Url) -> String {
    let h = &u.display_host;
    if h.contains(':') { format!("[{}]", h) } else { h.clone() }
}

fn url_err(what: &str, detail: impl Into<String>) -> Error {
    Error::Url { what: format!("{:?}", what), detail: detail.into() }
}

fn name_forms(raw_host: &str) -> Result<(String, String), Error> {
    if raw_host.is_empty() {
        return Err(url_err(raw_host, "no host"));
    }
    if raw_host.parse::<std::net::IpAddr>().is_ok() {
        let lower = raw_host.to_ascii_lowercase();
        return Ok((lower.clone(), lower));
    }
    let ascii = punycode::to_ascii(raw_host)?;
    let ok = ascii.split('.').all(|label| {
        !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    if !ok {
        return Err(Error::Host {
            what: format!("{:?}", ascii),
            detail: "a host name may hold letters, digits, hyphens and underscores".into(),
        });
    }
    let display = if raw_host.is_ascii() {
        ascii.clone()
    } else {
        match punycode::to_unicode(&ascii) {
            Ok(u) => u,
            Err(_) => raw_host.to_string(),
        }
    };
    Ok((ascii, display))
}

fn split_authority(authority: &str, scheme: Scheme, whole: &str) -> Result<(String, u16), Error> {
    let (raw_host, raw_port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(url_err(whole, "an ipv6 host needs a closing ]"));
        };
        let Some(host) = rest.get(..close) else {
            return Err(url_err(whole, "an ipv6 host needs a closing ]"));
        };
        let after = rest.get(close..).unwrap_or("]");
        let after = after.strip_prefix(']').unwrap_or(after);
        let port = if after.is_empty() {
            None
        } else if let Some(p) = after.strip_prefix(':') {
            Some(p)
        } else {
            return Err(url_err(whole, "unexpected text after the ipv6 host"));
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    let port = match raw_port {
        Some(p) => {
            let p: u16 = p.parse().map_err(|_| url_err(whole, format!("{:?} is not a port", p)))?;
            if p == 0 {
                return Err(url_err(whole, "port 0 is not a port"));
            }
            p
        }
        None => scheme.default_port(),
    };
    Ok((raw_host.to_string(), port))
}

fn merge(base: &Url, path: &str) -> String {
    match base.path.rfind('/') {
        Some(i) => match base.path.get(..=i) {
            Some(dir) => format!("{}{}", dir, path),
            None => format!("/{}", path),
        },
        None => format!("/{}", path),
    }
}

fn remove_dot_segments(path: &str) -> String {
    let absolute = path.starts_with('/');
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    let mut s = String::new();
    if absolute {
        s.push('/');
    }
    s.push_str(&out.join("/"));
    if trailing && !s.ends_with('/') {
        s.push('/');
    }
    if s.is_empty() {
        s.push('/');
    }
    s
}

/// Percent-encode the bytes a request target may not carry, and leave
/// everything else alone. `%` is left as it is on purpose: a target that
/// already holds `%20` is holding an escape, and encoding it again would send
/// the server the letters `%2520`.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = (0x21..=0x7e).contains(&b)
            && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}');
        if keep {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{:02X}", b));
        }
    }
    out
}
