//! A url in, the bytes out.
//!
//! One loop: resolve the name, connect to the first address that answers, send
//! the request, read the head, and either take the body or follow the redirect
//! and go round again. The deadline covers the whole loop, so ten redirects
//! cannot spend ten budgets.
//!
//! Resuming is the part worth reading. `resume_from` asks the server for
//! everything from that byte on, and the answer decides what the bytes mean:
//!
//! - 206 with a `Content-Range` that starts where we asked: the body continues
//!   the file, and the caller appends it. If it starts anywhere else the fetch
//!   fails rather than guessing, because the two halves would not meet.
//! - 200: the server ignored the range and sent the whole file from byte zero.
//!   The bytes are a complete file, not a continuation, so the caller must
//!   write them from the start and throw the partial away. `range_ignored` says
//!   so in the result; the entry point rewrites the file instead of appending,
//!   because appending a whole file to half a file is how a download becomes a
//!   corrupt file that looks finished.
//! - 416 with `Content-Range: bytes */n` where n is the offset asked for: there
//!   is nothing left, the file is already complete, and the result is empty.
//!   Any other 416 is a mismatch and fails.
//!
//! The cap is checked twice on purpose: against `Content-Length` before a byte
//! is read, so a 2 GiB body is refused without downloading it, and during the
//! read for a reply that never said how big it was. Nothing is truncated
//! silently: a body over the cap is an error that names the cap.

use std::time::Duration;

use super::http;
use super::tcp::{Buffered, Conn, Deadline};
use super::crypto::tls;
use super::tcp::Buf;
use super::url::Scheme;
use super::{Error, Url, dns};

#[derive(Clone, Debug)]
pub struct Options {
    pub deadline: Duration,
    pub max_bytes: u64,
    /// The first byte wanted. Zero means the file starts at zero.
    pub resume_from: u64,
    /// The last byte wanted, inclusive. With `resume_from` this is the whole
    /// span a caller asks for, which is how a file is cut into pieces: a
    /// downloader that knows the length asks for `0..=n`, `n+1..=2n` and so on,
    /// and each answer is checked against the span it asked for.
    pub until: Option<u64>,
    pub max_redirects: u8,
    pub user_agent: String,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            deadline: Duration::from_secs(30),
            max_bytes: 64 << 20,
            resume_from: 0,
            until: None,
            max_redirects: 10,
            user_agent: format!("sigha/{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fetched {
    pub bytes: Vec<u8>,
    pub status: u16,
    pub reason: String,
    pub url: Url,
    pub redirects: Vec<Url>,
    /// The offset the body continues from, when the server answered a range.
    pub resumed_at: Option<u64>,
    /// The server sent the whole file although a range was asked for. The
    /// bytes start at zero and the partial file behind them is worthless.
    pub range_ignored: bool,
    pub framing: &'static str,
    pub chunks: usize,
    /// How long the resource is, when the reply says. It comes from the total
    /// in a `Content-Range`, or from `Content-Length` on a reply that is the
    /// whole file. None means the reply did not say, and a caller that needs to
    /// cut a file into pieces has to find out some other way rather than
    /// assume the bytes it got are all of it.
    pub total: Option<u64>,
    pub elapsed: Duration,
}

impl Fetched {
    pub fn line(&self) -> String {
        let reason = if self.reason.is_empty() { String::new() } else { format!(" {}", self.reason) };
        let mut s = format!(
            "{}{}, {} bytes ({}) from {} in {} ms",
            self.status,
            reason,
            self.bytes.len(),
            self.framing,
            self.url,
            self.elapsed.as_millis()
        );
        if !self.redirects.is_empty() {
            let plural = if self.redirects.len() == 1 { "" } else { "s" };
            s.push_str(&format!(", {} redirect{}", self.redirects.len(), plural));
        }
        if let Some(at) = self.resumed_at {
            s.push_str(&format!(", resumed at byte {}", at));
        }
        if self.range_ignored {
            s.push_str(", the server ignored the byte range and sent the whole file");
        }
        if let Some(total) = self.total {
            s.push_str(&format!(", the resource is {} bytes", total));
        }
        if self.chunks > 0 {
            s.push_str(&format!(", {} chunks", self.chunks));
        }
        s
    }
}

enum Attempt {
    Body {
        bytes: Vec<u8>,
        status: u16,
        reason: String,
        resumed_at: Option<u64>,
        range_ignored: bool,
        framing: &'static str,
        chunks: usize,
        total: Option<u64>,
    },
    Moved(String),
}

pub fn fetch(raw: &str, opts: &Options) -> Result<Fetched, Error> {
    let deadline = Deadline::new(opts.deadline);
    let mut url = Url::parse(raw)?;
    let mut redirects: Vec<Url> = Vec::new();
    loop {
        match once(&url, opts, &deadline)? {
            Attempt::Body { bytes, status, reason, resumed_at, range_ignored, framing, chunks, total } => {
                return Ok(Fetched {
                    bytes,
                    status,
                    reason,
                    url,
                    redirects,
                    resumed_at,
                    range_ignored,
                    framing,
                    chunks,
                    total,
                    elapsed: deadline.elapsed(),
                });
            }
            Attempt::Moved(location) => {
                if redirects.len() >= opts.max_redirects as usize {
                    return Err(Error::Redirect {
                        detail: format!(
                            "more than {} redirects in a row, the last one from {}",
                            opts.max_redirects, url
                        ),
                    });
                }
                let next = Url::resolve(&url, &location)?;
                redirects.push(url);
                url = next;
            }
        }
    }
}

fn once(url: &Url, opts: &Options, deadline: &Deadline) -> Result<Attempt, Error> {
    let ips = dns::resolve(&url.host, deadline)?;
    let addrs: Vec<std::net::SocketAddr> = ips.iter().map(|ip| std::net::SocketAddr::new(*ip, url.port)).collect();
    let conn = Conn::open(&addrs, *deadline)?;
    if url.scheme == Scheme::Https {
        // The secure route: the handshake first, with the name the url asked for and
        // not the name the certificate offers, and then the same reply reader the
        // plain route uses. One reader is the point: two would drift.
        let mut inner = Buffered::new(conn);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let handshaken = tls::connect(&mut inner, &url.host, now)?;
        let mut conn = Buf::new(tls::Secure::new(&mut inner, &handshaken.session));
        let attempt = exchange(&mut conn, url, opts)?;
        // Said out loud, so that the server knows the reply arrived whole and not
        // merely that this end stopped listening.
        conn.inner_mut().close()?;
        return Ok(attempt);
    }
    let mut conn = Buffered::new(conn);
    exchange(&mut conn, url, opts)
}

/// The request and the reply, over whichever stream got here: a socket, or a
/// connection on the record layer. One implementation, because a second one is how
/// two framings drift apart and then disagree about where a body ends.
fn exchange<S: crate::tcp::Stream>(conn: &mut Buf<S>, url: &Url, opts: &Options) -> Result<Attempt, Error> {
    let mut extra: Vec<(&str, String)> = Vec::new();
    // A span is asked for whenever either end of it is named. `bytes=0-99` is a
    // range request too, and a server that answers it with the whole file has
    // ignored a range even though the range started at zero.
    let wants_range = opts.resume_from > 0 || opts.until.is_some();
    if wants_range {
        let end = match opts.until {
            Some(last) => format!("-{}", last),
            None => "-".to_string(),
        };
        extra.push(("Range", format!("bytes={}{}", opts.resume_from, end)));
    }
    http::send(conn, url, &extra, &opts.user_agent)?;
    let head = http::read_head(conn)?;
    match head.status {
        200 | 203 | 206 => {
            let mut resumed_at = None;
            let mut range_ignored = false;
            let mut total: Option<u64> = None;
            if head.status == 206 {
                let value = head
                    .get("content-range")
                    .ok_or_else(|| Error::Range { detail: "a 206 reply carries no content-range".into() })?;
                let range = parse_content_range(value)?;
                let Some(start) = range.start else {
                    return Err(Error::Range { detail: format!("{:?} does not say where the range starts", value) });
                };
                if start != opts.resume_from {
                    return Err(Error::Range {
                        detail: format!(
                            "asked to resume at byte {} and the server sent from byte {}",
                            opts.resume_from, start
                        ),
                    });
                }
                if let Some(total) = range.total
                    && total > opts.max_bytes
                {
                    return Err(Error::TooLarge {
                        what: format!("the whole file ({} bytes)", total),
                        cap: opts.max_bytes,
                    });
                }
                resumed_at = Some(start);
                total = range.total;
            } else if wants_range {
                range_ignored = true;
            }
            if range_ignored
                && let Some(len) = http::content_length(&head)?
                && len > opts.max_bytes
            {
                return Err(Error::TooLarge {
                    what: format!("the whole file ({} bytes)", len),
                    cap: opts.max_bytes,
                });
            }
            // A reply that is the whole file says how long the file is in its
            // content length; a reply that is part of one said so in the range.
            if total.is_none() {
                total = http::content_length(&head)?;
            }
            // Before the body, and only here: this is where bytes would be kept. A
            // redirect's body is discarded, so a compressed one there costs nothing.
            http::check_encoding(&head)?;
            let mut bytes = Vec::new();
            let body = http::read_body(conn, &head, opts.max_bytes, &mut bytes)?;
            Ok(Attempt::Body {
                bytes,
                status: head.status,
                reason: head.reason.clone(),
                resumed_at,
                range_ignored,
                framing: body.framing,
                chunks: body.chunks,
                total,
            })
        }
        204 | 304 => Ok(Attempt::Body {
            bytes: Vec::new(),
            status: head.status,
            reason: head.reason.clone(),
            resumed_at: None,
            range_ignored: false,
            framing: "none",
            chunks: 0,
            total: None,
        }),
        416 => {
            let total = head.get("content-range").and_then(|v| parse_content_range(v).ok()).and_then(|r| r.total);
            match total {
                Some(t) if t == opts.resume_from => Ok(Attempt::Body {
                    bytes: Vec::new(),
                    status: 416,
                    reason: head.reason.clone(),
                    resumed_at: Some(opts.resume_from),
                    range_ignored: false,
                    framing: "none",
                    chunks: 0,
                    total: Some(t),
                }),
                Some(t) => Err(Error::Range {
                    detail: format!("asked to resume at byte {} but the file is {} bytes", opts.resume_from, t),
                }),
                None => Err(Error::Status { code: 416, reason: head.reason.clone(), url: url.to_string() }),
            }
        }
        301 | 302 | 303 | 307 | 308 => {
            let Some(location) = head.get("location") else {
                return Err(Error::Redirect { detail: format!("a {} reply carries no location", head.status) });
            };
            Ok(Attempt::Moved(location.to_string()))
        }
        other => Err(Error::Status { code: other, reason: head.reason.clone(), url: url.to_string() }),
    }
}

struct ContentRange {
    start: Option<u64>,
    total: Option<u64>,
}

fn parse_content_range(value: &str) -> Result<ContentRange, Error> {
    let text = value.trim();
    let lower = text.to_ascii_lowercase();
    if !lower.starts_with("bytes") {
        return Err(Error::Range { detail: format!("{:?} is not a content-range", text) });
    }
    let rest = text.get(5..).unwrap_or("").trim();
    let Some((range, total)) = rest.split_once('/') else {
        return Err(Error::Range { detail: format!("{:?} is not a content-range", text) });
    };
    let number = |s: &str| -> Result<Option<u64>, Error> {
        let s = s.trim();
        if s.is_empty() || s == "*" {
            return Ok(None);
        }
        s.parse::<u64>().map(Some).map_err(|_| Error::Range { detail: format!("{:?} is not a byte count", s) })
    };
    let total = number(total)?;
    let (start, end) = match range.split_once('-') {
        Some((a, b)) => (number(a)?, number(b)?),
        None => (None, None),
    };
    if let (Some(first), Some(last)) = (start, end)
        && last < first
    {
        return Err(Error::Range { detail: format!("{:?} ends before it starts", text) });
    }
    Ok(ContentRange { start, total })
}
