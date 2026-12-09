//! Names to addresses, asked the way the system says to ask.
//!
//! /etc/hosts first, because that is the file a person edits when they mean
//! "this name is this address" and it costs nothing to read. Then a query per
//! address family to each nameserver in /etc/resolv.conf, in the order that
//! file lists them, with two attempts each: a dropped udp packet is ordinary
//! and must not become a failed fetch.
//!
//! A and AAAA are both asked, A first, because a machine without a route to
//! ipv6 still has to reach a host that publishes both. The answers come back in
//! the order they were asked for, and the connection tries them in that order.
//!
//! Three things are deliberately not here, and each says so when it is hit
//! rather than pretending: a truncated answer is refused by name, because a
//! half-read answer is a wrong address and DNS over TCP is the next piece of
//! work; the search list in resolv.conf is not applied, so a bare hostname is
//! asked as it was given; and nothing is cached, so every fetch asks again.
//! Caching is a decision for whoever owns the deadline, not a hidden table in
//! the resolver.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::Duration;

use super::tcp::Deadline;

const TYPE_A: u16 = 1;
const TYPE_CNAME: u16 = 5;
const TYPE_AAAA: u16 = 28;

/// Resolve a host to the addresses to try, in the order to try them. The host
/// is expected in its ascii form: [`super::url::Url::parse`] has already turned
/// a name written in Arabic into punycode, and doing it again here would ask
/// for the wrong name.
pub fn resolve(host: &str, deadline: &Deadline) -> Result<Vec<IpAddr>, super::Error> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![ip]);
    }
    if let Some(ips) = from_hosts_file(host) {
        return Ok(ips);
    }
    let servers = nameservers(host)?;
    let mut out: Vec<IpAddr> = Vec::new();
    let mut last = String::new();
    for qtype in [TYPE_A, TYPE_AAAA] {
        match query_every_server(&servers, host, qtype, deadline) {
            Ok(mut ips) => out.append(&mut ips),
            Err(e) => last = e,
        }
    }
    let mut seen: Vec<IpAddr> = Vec::new();
    for ip in out {
        if !seen.contains(&ip) {
            seen.push(ip);
        }
    }
    if seen.is_empty() {
        return Err(super::Error::Dns {
            host: host.to_string(),
            detail: if last.is_empty() { "no A or AAAA record".into() } else { last },
        });
    }
    Ok(seen)
}

fn from_hosts_file(host: &str) -> Option<Vec<IpAddr>> {
    let text = std::fs::read_to_string("/etc/hosts").ok()?;
    let mut out: Vec<IpAddr> = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else { continue };
        let Ok(ip) = first.parse::<IpAddr>() else { continue };
        if words.any(|name| name.eq_ignore_ascii_case(host)) {
            out.push(ip);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn nameservers(host: &str) -> Result<Vec<IpAddr>, super::Error> {
    let text = std::fs::read_to_string("/etc/resolv.conf").map_err(|e| super::Error::Dns {
        host: host.to_string(),
        detail: format!("/etc/resolv.conf cannot be read: {}", e),
    })?;
    let mut out: Vec<IpAddr> = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let mut words = line.split_whitespace();
        if words.next() != Some("nameserver") {
            continue;
        }
        if let Some(addr) = words.next()
            && let Ok(ip) = addr.parse::<IpAddr>()
        {
            out.push(ip);
        }
    }
    if out.is_empty() {
        return Err(super::Error::Dns {
            host: host.to_string(),
            detail: "/etc/resolv.conf lists no nameserver".into(),
        });
    }
    Ok(out)
}

fn query_every_server(servers: &[IpAddr], host: &str, qtype: u16, deadline: &Deadline) -> Result<Vec<IpAddr>, String> {
    let mut last = String::new();
    for ns in servers {
        for _ in 0..2 {
            match query(*ns, host, qtype, deadline) {
                Ok(ips) => return Ok(ips),
                Err(e) => {
                    last = e;
                    if deadline.remaining("resolve the name").is_err() {
                        return Err(last);
                    }
                }
            }
        }
    }
    Err(last)
}

fn query(ns: IpAddr, host: &str, qtype: u16, deadline: &Deadline) -> Result<Vec<IpAddr>, String> {
    let bind: SocketAddr = match ns {
        IpAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
        IpAddr::V6(_) => SocketAddr::from(([0u16; 8], 0)),
    };
    let sock = UdpSocket::bind(bind).map_err(|e| format!("a udp socket cannot be opened: {}", e))?;
    let id = random_id();
    let question = build_query(id, host, qtype)?;
    let target = SocketAddr::new(ns, 53);
    sock.connect(target).map_err(|e| format!("udp connect to {}: {}", target, e))?;
    sock.send(&question).map_err(|e| format!("udp send to {}: {}", target, e))?;
    let mut buf = [0u8; 4096];
    loop {
        let left = deadline.remaining("resolve the name").map_err(|e| e.to_string())?;
        let wait = left.min(Duration::from_secs(2));
        sock.set_read_timeout(Some(wait)).map_err(|e| format!("a read timeout on the udp socket: {}", e))?;
        match sock.recv(&mut buf) {
            Ok(n) => {
                let Some(reply) = buf.get(..n) else { continue };
                if reply.len() < 12 {
                    return Err(format!("{} sent a reply of {} bytes", target, n));
                }
                if u16_at(reply, 0)? != id {
                    continue;
                }
                return parse_reply(reply, host, qtype);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut => {
                return Err(format!("no answer from {} within {} ms", target, wait.as_millis()));
            }
            Err(e) => return Err(format!("udp receive from {}: {}", target, e)),
        }
    }
}

fn build_query(id: u16, host: &str, qtype: u16) -> Result<Vec<u8>, String> {
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() || name.len() > 253 {
        return Err(format!("{:?} is not a name to ask about", host));
    }
    let mut q: Vec<u8> = Vec::with_capacity(32);
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[0x01, 0x00]);
    q.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(format!("a label inside {:?} is not 1 to 63 bytes", host));
        }
        q.push(bytes.len() as u8);
        q.extend_from_slice(bytes);
    }
    q.push(0);
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&1u16.to_be_bytes());
    Ok(q)
}

struct Record {
    name: String,
    kind: u16,
    at: usize,
    len: usize,
}

fn parse_reply(msg: &[u8], qname: &str, qtype: u16) -> Result<Vec<IpAddr>, String> {
    let flags = u16_at(msg, 2)?;
    if flags & 0x8000 == 0 {
        return Err("the reply is not marked as an answer".into());
    }
    if flags & 0x0200 != 0 {
        return Err("the answer was truncated; dns over tcp is not written yet".into());
    }
    let rcode = flags & 0x000f;
    if rcode != 0 {
        return Err(format!("the name server answered {}", rcode_name(rcode)));
    }
    let questions = u16_at(msg, 4)? as usize;
    let answers = u16_at(msg, 6)? as usize;
    let mut at = 12;
    for _ in 0..questions {
        let (_, next) = read_name(msg, at)?;
        at = next + 4;
    }
    let mut records: Vec<Record> = Vec::with_capacity(answers);
    for _ in 0..answers {
        let (name, next) = read_name(msg, at)?;
        at = next;
        if msg.get(at..at + 10).is_none() {
            return Err("a record runs past the reply".into());
        }
        let kind = u16_at(msg, at)?;
        let len = u16_at(msg, at + 8)? as usize;
        let data = at + 10;
        if data + len > msg.len() {
            return Err("a record runs past the reply".into());
        }
        records.push(Record { name, kind, at: data, len });
        at = data + len;
    }
    // A CNAME chain can arrive in any order, so the answers are walked rather
    // than assumed: start at the name that was asked for, follow every record
    // whose owner is on the chain, and stop when a round adds nothing.
    let mut chain: Vec<String> = vec![qname.trim_end_matches('.').to_ascii_lowercase()];
    let mut out: Vec<IpAddr> = Vec::new();
    let mut rounds = 0;
    loop {
        let mut advanced = false;
        for r in &records {
            if !chain.iter().any(|c| c.eq_ignore_ascii_case(&r.name)) {
                continue;
            }
            match (r.kind, r.len) {
                (TYPE_A, 4) => {
                    if let Some(b) = msg.get(r.at..r.at + 4)
                        && let Ok(a) = <[u8; 4]>::try_from(b)
                    {
                        out.push(IpAddr::V4(Ipv4Addr::from(a)));
                    }
                }
                (TYPE_AAAA, 16) => {
                    if let Some(b) = msg.get(r.at..r.at + 16)
                        && let Ok(a) = <[u8; 16]>::try_from(b)
                    {
                        out.push(IpAddr::V6(Ipv6Addr::from(a)));
                    }
                }
                (TYPE_CNAME, _) => {
                    let (target, _) = read_name(msg, r.at)?;
                    if !chain.iter().any(|c| c.eq_ignore_ascii_case(&target)) {
                        chain.push(target);
                        advanced = true;
                    }
                }
                _ => {}
            }
        }
        rounds += 1;
        if !advanced || rounds > 8 {
            break;
        }
    }
    if out.is_empty() {
        return Err(match qtype {
            TYPE_A => "the name has no A record".to_string(),
            _ => "the name has no AAAA record".to_string(),
        });
    }
    Ok(out)
}

fn u16_at(msg: &[u8], at: usize) -> Result<u16, String> {
    let Some(bytes) = msg.get(at..at + 2) else {
        return Err("the reply ends inside a number".into());
    };
    let Ok(pair) = <[u8; 2]>::try_from(bytes) else {
        return Err("the reply ends inside a number".into());
    };
    Ok(u16::from_be_bytes(pair))
}

/// One name, following compression pointers. The second half of the answer is
/// where the pointer goes next in the message; a name that points at itself, or
/// at a name that points back, is refused rather than followed forever.
fn read_name(msg: &[u8], from: usize) -> Result<(String, usize), String> {
    let mut out = String::new();
    let mut at = from;
    let mut after: Option<usize> = None;
    let mut jumps = 0;
    loop {
        let Some(&len) = msg.get(at) else { return Err("a name runs past the reply".into()) };
        if len & 0xc0 == 0xc0 {
            let Some(&low) = msg.get(at + 1) else { return Err("a name runs past the reply".into()) };
            let to = (((len & 0x3f) as usize) << 8) | low as usize;
            if after.is_none() {
                after = Some(at + 2);
            }
            at = to;
            jumps += 1;
            if jumps > 64 {
                return Err("the name compression loops".into());
            }
            continue;
        }
        if len == 0 {
            return Ok((out, after.unwrap_or(at + 1)));
        }
        let size = len as usize;
        if size > 63 {
            return Err("a label is longer than 63 bytes".into());
        }
        let Some(label) = msg.get(at + 1..at + 1 + size) else {
            return Err("a name runs past the reply".into());
        };
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&String::from_utf8_lossy(label));
        at += 1 + size;
    }
}

fn rcode_name(code: u16) -> &'static str {
    match code {
        1 => "FORMERR",
        2 => "SERVFAIL",
        3 => "NXDOMAIN",
        4 => "NOTIMP",
        5 => "REFUSED",
        _ => "an error",
    }
}

/// The query id is the only thing standing between a udp reply and a forged
/// one, so it comes from the system's random source.
///
/// It used to open `/dev/urandom` itself, which on Windows is a path that does not
/// exist: every query there went out with an id made of the clock and the process
/// id, which is a guess an attacker can make. The source is `crypto::random` now,
/// which knows the platform, and the clock below is reachable only if the operating
/// system refuses to give bytes at all - the case the handshake treats as fatal.
fn random_id() -> u16 {
    if let Ok(b) = crate::crypto::random::two() {
        return u16::from_be_bytes(b);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (nanos ^ std::process::id()) as u16
}
