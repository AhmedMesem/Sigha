//! HTTP/1.1, as much of it as a fetch needs and no more: one request, one
//! reply, a body with a length, a chunked body, or a body that ends when the
//! connection does.
//!
//! The reader is strict where being lenient is how a reply gets two meanings.
//! A header line that folds onto the one before it is refused, because folding
//! is how a request smuggles a second header past a filter. Two different
//! content lengths are refused for the same reason. A reply that says both
//! chunked and content-length is refused: the two framings disagree, and a
//! reader that picks one has picked which of two servers to believe. A reply
//! that announces chunked and then sends bytes that are not chunk framing is
//! refused where the framing stops making sense, and never falls back to
//! reading to the close: the fallback would hand back the bytes it happened to
//! read first, and a body with a chunk size line inside it looks like a file.
//!
//! The limits are part of the protocol, not a nicety: 64 KiB of head and 200
//! headers, so a reply cannot spend the caller's memory before its body starts,
//! and the caller's byte cap then governs the body.

use super::Error;
use super::tcp::Buf;
use super::url::Url;

const MAX_HEAD: usize = 64 * 1024;
const MAX_HEADERS: usize = 200;

pub struct Head {
    pub status: u16,
    pub reason: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

pub struct Body {
    pub framing: &'static str,
    pub chunks: usize,
    pub trailers: usize,
}

/// One GET. `Accept-Encoding: identity` is sent on purpose: it says which coding
/// this client will take, so a reply that arrives in another one did not answer the
/// request that was sent, and `check_encoding` refuses it by name instead of letting
/// it be stored as if it were the page. What is missing is the gzip framing on the
/// reply path, not an inflate: sigha-base carries one, and this crate depends on it.
pub fn send<S: crate::tcp::Stream>(conn: &mut Buf<S>, url: &Url, extra: &[(&str, String)], user_agent: &str) -> Result<(), Error> {
    let mut req = String::with_capacity(256);
    req.push_str("GET ");
    req.push_str(&url.request_target());
    req.push_str(" HTTP/1.1\r\nHost: ");
    req.push_str(&url.host_header());
    req.push_str("\r\nUser-Agent: ");
    req.push_str(user_agent);
    req.push_str("\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n");
    for (name, value) in extra {
        if name.bytes().any(|b| b == b'\r' || b == b'\n' || b == b':') || value.bytes().any(|b| b == b'\r' || b == b'\n') {
            return Err(Error::Protocol {
                at: "the request",
                detail: format!("a header cannot be written as {:?}: {:?}", name, value),
            });
        }
        req.push_str(name);
        req.push_str(": ");
        req.push_str(value);
        req.push_str("\r\n");
    }
    if user_agent.bytes().any(|b| b == b'\r' || b == b'\n') {
        return Err(Error::Protocol { at: "the request", detail: "the user agent carries a line break".into() });
    }
    req.push_str("\r\n");
    conn.write_all(req.as_bytes())
}

/// The head of the reply that matters: a 1xx is interim, and the server will
/// follow it with the one that counts.
pub fn read_head<S: crate::tcp::Stream>(conn: &mut Buf<S>) -> Result<Head, Error> {
    loop {
        let head = read_one_head(conn)?;
        if (100..200).contains(&head.status) {
            continue;
        }
        return Ok(head);
    }
}

fn read_one_head<S: crate::tcp::Stream>(conn: &mut Buf<S>) -> Result<Head, Error> {
    let raw = conn.read_head(MAX_HEAD)?;
    let text = std::str::from_utf8(&raw)
        .map_err(|_| Error::Protocol { at: "the reply head", detail: "the head is not utf-8".into() })?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or("");
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(Error::Protocol {
            at: "the status line",
            detail: format!("not an http reply: {:?}", clip(status_line)),
        });
    }
    let code = parts.next().unwrap_or("");
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Protocol { at: "the status line", detail: format!("{:?} is not a status code", clip(code)) });
    }
    let status: u16 = code
        .parse()
        .map_err(|_| Error::Protocol { at: "the status line", detail: format!("{:?} is not a status code", clip(code)) })?;
    let reason = parts.next().unwrap_or("").trim().to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(Error::Protocol {
                at: "the headers",
                detail: "a header line folds onto the one before it, which this reader does not accept".into(),
            });
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Error::Protocol { at: "the headers", detail: format!("a header line has no colon: {:?}", clip(line)) });
        };
        if name.is_empty() || !name.bytes().all(is_token) {
            return Err(Error::Protocol { at: "the headers", detail: format!("{:?} is not a header name", clip(name)) });
        }
        headers.push((name.to_string(), value.trim().to_string()));
        if headers.len() > MAX_HEADERS {
            return Err(Error::Protocol { at: "the headers", detail: format!("more than {} headers", MAX_HEADERS) });
        }
    }
    Ok(Head { status, reason, version: version.to_string(), headers })
}

/// The codings this client can undo, asked of a reply before its body is taken.
///
/// There is one: identity, which is no coding at all, and the request asks for it in
/// `Accept-Encoding` (see `send`). A server is free to ignore that and compress
/// anyway, and the bytes it sends are then a compressed file that looks exactly like
/// a page: right status, right length, wrong contents. Storing that is worse than
/// refusing it, so a coding this client cannot undo is refused by name, with the one
/// it asked for in the sentence.
pub fn check_encoding(head: &Head) -> Result<(), Error> {
    for (name, value) in &head.headers {
        if !name.eq_ignore_ascii_case("content-encoding") {
            continue;
        }
        for coding in value.split(',') {
            let coding = coding.trim();
            if coding.is_empty() || coding.eq_ignore_ascii_case("identity") {
                continue;
            }
            return Err(Error::Coding {
                detail: format!(
                    "the reply is encoded as {:?} and this client asked for identity, which is the only coding it can undo",
                    coding
                ),
            });
        }
    }
    Ok(())
}

pub fn content_length(head: &Head) -> Result<Option<u64>, Error> {
    let mut got: Option<u64> = None;
    for (name, value) in &head.headers {
        if !name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        let n: u64 = value.trim().parse().map_err(|_| Error::Protocol {
            at: "the content length",
            detail: format!("{:?} is not a length", clip(value)),
        })?;
        match got {
            Some(prev) if prev != n => {
                return Err(Error::Protocol {
                    at: "the content length",
                    detail: format!("two content lengths, {} and {}", prev, n),
                });
            }
            _ => got = Some(n),
        }
    }
    Ok(got)
}

pub fn read_body<S: crate::tcp::Stream>(conn: &mut Buf<S>, head: &Head, cap: u64, out: &mut Vec<u8>) -> Result<Body, Error> {
    let chunked = head
        .get("transfer-encoding")
        .map(|v| v.split(',').any(|t| t.trim().eq_ignore_ascii_case("chunked")))
        .unwrap_or(false);
    if chunked {
        if content_length(head)?.is_some() {
            return Err(Error::Protocol {
                at: "the body framing",
                detail: "the reply gives both a chunked encoding and a content length".into(),
            });
        }
        return read_chunked(conn, cap, out);
    }
    if let Some(len) = content_length(head)? {
        if len > cap {
            return Err(Error::TooLarge { what: "the body".into(), cap });
        }
        let Ok(len) = usize::try_from(len) else {
            return Err(Error::TooLarge { what: "the body".into(), cap });
        };
        conn.read_exact(len, out)?;
        return Ok(Body { framing: "length", chunks: 0, trailers: 0 });
    }
    conn.read_to_close(out, cap)?;
    Ok(Body { framing: "to close", chunks: 0, trailers: 0 })
}

/// Chunk sizes are hex with an optional extension after a semicolon; the last
/// chunk is size zero, and trailers follow it until a blank line. The trailers
/// are counted and dropped: nothing here reads them, and a reply must not be
/// able to keep the reader in the head forever.
fn read_chunked<S: crate::tcp::Stream>(conn: &mut Buf<S>, cap: u64, out: &mut Vec<u8>) -> Result<Body, Error> {
    let mut chunks = 0usize;
    let mut trailers = 0usize;
    loop {
        // The failure this names is the one worth naming: a reply that announced
        // chunked framing and then sent something that is not chunk framing. Left
        // alone, the line reader says the connection closed in the middle of a
        // line, which is true and says nothing about the framing that was wrong.
        let line = conn.read_line(1024).map_err(|e| Error::Protocol {
            at: "a chunk size",
            detail: format!("the reply announced a chunked body, and a chunk size line did not arrive: {e}"),
        })?;
        let text = std::str::from_utf8(&line)
            .map_err(|_| Error::Protocol { at: "a chunk size", detail: "the chunk size line is not ascii".into() })?;
        let size_text = text.split(';').next().unwrap_or("").trim();
        if size_text.is_empty() {
            return Err(Error::Protocol { at: "a chunk size", detail: "an empty chunk size line".into() });
        }
        let size = u64::from_str_radix(size_text, 16).map_err(|_| Error::Protocol {
            at: "a chunk size",
            detail: format!("{:?} is not a hex chunk size", clip(size_text)),
        })?;
        if size == 0 {
            loop {
                if conn.read_line(8192)?.is_empty() {
                    break;
                }
                trailers += 1;
            }
            break;
        }
        if size > cap || out.len() as u64 + size > cap {
            return Err(Error::TooLarge { what: "the body".into(), cap });
        }
        let Ok(size) = usize::try_from(size) else {
            return Err(Error::TooLarge { what: "the body".into(), cap });
        };
        conn.read_exact(size, out)?;
        if !conn.read_line(8)?.is_empty() {
            return Err(Error::Protocol { at: "a chunk", detail: "a chunk is not followed by CRLF".into() });
        }
        chunks += 1;
    }
    Ok(Body { framing: "chunked", chunks, trailers })
}

fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
        )
}

fn clip(s: &str) -> String {
    s.chars().take(60).collect()
}
