//! A socket with a budget, and a buffer over it.
//!
//! The deadline is one number for the whole fetch. It starts when the fetch
//! starts; name resolution spends from it, connecting spends from it, and every
//! read and write asks what is left before it blocks. That is why it is a value
//! passed down rather than a timeout set once on the socket: a socket timeout
//! restarts on every call, so five reads of four seconds each would pass a five
//! second budget and the person waiting would be told the fetch took five
//! seconds when it took twenty. [`Deadline::remaining`] is asked before each
//! operation and answers `Error::Timeout` with the phase in it, so running out
//! of time says what the program was doing when it ran out.
//!
//! The buffer exists for one reason: a reply's head has to be found before its
//! body can be framed, and a read that returns half a header line must not
//! leave the other half to be read again by the body reader. Bytes that arrived
//! with the head stay in the buffer for the body to take.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use super::Error;

#[derive(Clone, Copy, Debug)]
pub struct Deadline {
    start: Instant,
    total: Duration,
}

impl Deadline {
    pub fn new(total: Duration) -> Deadline {
        Deadline { start: Instant::now(), total }
    }

    pub fn total(&self) -> Duration {
        self.total
    }

    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    pub fn remaining(&self, phase: &'static str) -> Result<Duration, Error> {
        match self.total.checked_sub(self.start.elapsed()) {
            Some(d) if d > Duration::ZERO => Ok(d),
            _ => Err(Error::Timeout { phase, ms: self.total.as_millis() as u64 }),
        }
    }
}

pub struct Conn {
    stream: TcpStream,
    deadline: Deadline,
}

impl Conn {
    /// Connect to the first address that answers, spending the same budget on
    /// each attempt. Every address is tried, because a host with an AAAA record
    /// on a machine without a route to it must still be reachable by its A
    /// record; the failures are kept so the error can say which addresses were
    /// tried and why each one refused.
    pub fn open(addrs: &[SocketAddr], deadline: Deadline) -> Result<Conn, Error> {
        let mut attempts: Vec<String> = Vec::new();
        for addr in addrs {
            let left = deadline.remaining("connect")?;
            match TcpStream::connect_timeout(addr, left) {
                Ok(stream) => {
                    let _ = stream.set_nodelay(true);
                    return Ok(Conn { stream, deadline });
                }
                Err(e) => attempts.push(format!("{}: {}", addr, e)),
            }
        }
        if attempts.is_empty() {
            attempts.push("no address to connect to".into());
        }
        Err(Error::Connect { attempts })
    }

    pub fn write_all(&mut self, buf: &[u8]) -> Result<(), Error> {
        let left = self.deadline.remaining("send the request")?;
        self.stream.set_write_timeout(Some(left)).map_err(|e| self.io("set a write timeout", e))?;
        self.stream.write_all(buf).map_err(|e| self.io("send the request", e))
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        loop {
            let left = self.deadline.remaining("read the reply")?;
            self.stream.set_read_timeout(Some(left)).map_err(|e| self.io("set a read timeout", e))?;
            match self.stream.read(buf) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(self.io("read the reply", e)),
            }
        }
    }

    fn io(&self, at: &'static str, e: io::Error) -> Error {
        match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
                Error::Timeout { phase: at, ms: self.deadline.total().as_millis() as u64 }
            }
            _ => Error::Io { at, detail: e.to_string() },
        }
    }
}

pub struct Buffered {
    conn: Conn,
    buf: Vec<u8>,
    at: usize,
    end: usize,
}

impl Buffered {
    pub fn new(conn: Conn) -> Buffered {
        Buffered { conn, buf: Vec::new(), at: 0, end: 0 }
    }

    pub fn write_all(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.conn.write_all(bytes)
    }

    fn fill(&mut self) -> Result<bool, Error> {
        self.buf.clear();
        self.at = 0;
        self.end = 0;
        let mut tmp = [0u8; 8192];
        let n = self.conn.read(&mut tmp)?;
        if n == 0 {
            return Ok(false);
        }
        let Some(got) = tmp.get(..n) else {
            return Ok(false);
        };
        self.buf.extend_from_slice(got);
        self.end = self.buf.len();
        Ok(true)
    }

    fn pending(&self) -> &[u8] {
        self.buf.get(self.at..self.end).unwrap_or(&[])
    }

    /// The head, up to and including the blank line, with whatever arrived
    /// behind it left in the buffer for the body.
    pub fn read_head(&mut self, cap: usize) -> Result<Vec<u8>, Error> {
        let mut out: Vec<u8> = Vec::with_capacity(512);
        loop {
            if self.at >= self.end && !self.fill()? {
                return Err(Error::Protocol {
                    at: "the reply head",
                    detail: "the connection closed before the head ended".into(),
                });
            }
            out.extend_from_slice(self.pending());
            self.at = self.end;
            if let Some(pos) = find_crlf_crlf(&out) {
                let rest = out.split_off(pos + 4);
                self.buf = rest;
                self.at = 0;
                self.end = self.buf.len();
                return Ok(out);
            }
            if out.len() > cap {
                return Err(Error::Protocol {
                    at: "the reply head",
                    detail: format!("the head is longer than {} bytes", cap),
                });
            }
        }
    }

    /// One CRLF-terminated line, without the CRLF. Used for chunk sizes and
    /// trailers, which are short, so this reads a byte at a time rather than
    /// carrying a second buffer.
    pub fn read_line(&mut self, cap: usize) -> Result<Vec<u8>, Error> {
        let mut out: Vec<u8> = Vec::with_capacity(64);
        loop {
            if self.at >= self.end && !self.fill()? {
                return Err(Error::Protocol { at: "a line", detail: "the connection closed in the middle of a line".into() });
            }
            let Some(&b) = self.buf.get(self.at) else {
                return Err(Error::Protocol { at: "a line", detail: "the buffer ended before the line did".into() });
            };
            self.at += 1;
            out.push(b);
            if out.ends_with(b"\r\n") {
                out.truncate(out.len().saturating_sub(2));
                return Ok(out);
            }
            if out.len() > cap {
                return Err(Error::Protocol { at: "a line", detail: format!("a line is longer than {} bytes", cap) });
            }
        }
    }

    pub fn read_exact(&mut self, n: usize, out: &mut Vec<u8>) -> Result<(), Error> {
        let mut left = n;
        while left > 0 {
            if self.at >= self.end && !self.fill()? {
                return Err(Error::Protocol {
                    at: "the body",
                    detail: format!("the connection closed {} bytes early", left),
                });
            }
            let take = left.min(self.end - self.at);
            let Some(part) = self.buf.get(self.at..self.at + take) else {
                return Err(Error::Protocol { at: "the body", detail: "the buffer ended before the body did".into() });
            };
            out.extend_from_slice(part);
            self.at += take;
            left -= take;
        }
        Ok(())
    }

    /// Read until the other end closes, which is how a reply without a length
    /// says where it ends.
    pub fn read_to_close(&mut self, out: &mut Vec<u8>, cap: u64) -> Result<(), Error> {
        loop {
            if self.at >= self.end && !self.fill()? {
                return Ok(());
            }
            let take = self.end - self.at;
            if out.len() as u64 + take as u64 > cap {
                return Err(Error::TooLarge { what: "the body".into(), cap });
            }
            out.extend_from_slice(self.pending());
            self.at = self.end;
        }
    }
}

fn find_crlf_crlf(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n")
}
