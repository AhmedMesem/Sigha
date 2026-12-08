//! The fixture server the network checks drive.
//!
//! It shares no code with `sigha-net`, on purpose. A check that reuses the
//! implementation it is checking proves only that the code agrees with itself,
//! so here the request is read with plain `std::net`, the `Range` header is
//! picked out with string compares, and every response is written as bytes by
//! hand. Nothing in this file is imported from the crate under test.
//!
//! Port 8931 is fixed because the checks name it in their URLs. Each route
//! exists to make one behaviour observable, and the comment above it says which
//! behaviour, so a failing check points at one line here.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

const PORT: u16 = 8931;

/// A body long enough to span many segments: "0123456789" a hundred times.
fn body() -> Vec<u8> {
    let mut out = Vec::with_capacity(1000);
    for _ in 0..100 {
        out.extend_from_slice(b"0123456789");
    }
    out
}

fn main() {
    let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("netsrv: cannot listen on 127.0.0.1:{PORT}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("netsrv: listening on 127.0.0.1:{PORT}");
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                thread::spawn(move || {
                    let _ = serve(s);
                });
            }
            Err(_) => continue,
        }
    }
}

/// One request, one response, then the socket closes. The checks fetch once per
/// route, so nothing here keeps a connection alive.
fn serve(mut s: TcpStream) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut piece = [0u8; 1024];
    loop {
        let n = s.read(&mut piece)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&piece[..n]);
        // A first byte that cannot start a method name is not a request. A handshake
        // arriving on a plain port looks exactly like this, and a fixture that waits
        // for a blank line it will never get is a fixture that hangs the test.
        if buf.first().is_some_and(|b| !b.is_ascii_uppercase()) {
            s.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")?;
            return Ok(());
        }
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 8192 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split(' ');
    let _method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/").to_string();
    let mut range: Option<(usize, Option<usize>)> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        let (name, value) = match line.split_once(':') {
            Some(kv) => kv,
            None => continue,
        };
        if !name.eq_ignore_ascii_case("range") {
            continue;
        }
        if let Some(rest) = value.trim().strip_prefix("bytes=") {
            // `bytes=A-B` and `bytes=A-` are different questions. The second asks
            // for everything from A on; the first asks for a span, which is what
            // a caller that knows the length sends when it cuts a file into
            // pieces, and answering it with the rest of the file would be an
            // answer to a question nobody asked.
            let (first, last) = match rest.split_once('-') {
                Some((a, b)) => (a, Some(b)),
                None => (rest, None),
            };
            if let Ok(start) = first.trim().parse::<usize>() {
                range = Some((start, last.and_then(|v| v.trim().parse::<usize>().ok())));
            }
        }
    }
    let b = body();
    let path = target.as_str();
    if path.starts_with("/plain") {
        // The ordinary case: a length, then the body.
        head(&mut s, "200 OK", &[("Content-Type", "text/plain")], Some(b.len()))?;
        s.write_all(&b)?;
    } else if path.starts_with("/echo") {
        // What the client put on the wire, reflected: the checks compare this
        // against the target they meant to send, which is how percent encoding
        // and the dropped fragment become visible.
        let mut out = b"target=".to_vec();
        out.extend_from_slice(path.as_bytes());
        head(&mut s, "200 OK", &[], Some(out.len()))?;
        s.write_all(&out)?;
    } else if path.starts_with("/gzip") {
        // A server that compresses although the request asked for identity. The bytes
        // are not gzip: the client must refuse on the header before reading them, so
        // what they are does not matter, and making them not-gzip keeps anyone from
        // mistaking this route for a decoder fixture.
        head(&mut s, "200 OK", &[("Content-Encoding", "gzip")], Some(b.len()))?;
        s.write_all(&b)?;
    } else if path.starts_with("/identity") {
        // The same header, naming the one coding the client can undo: this one is
        // read, and it is here so the refusal above cannot pass by refusing everything.
        head(&mut s, "200 OK", &[("Content-Encoding", "identity")], Some(b.len()))?;
        s.write_all(&b)?;
    } else if path.starts_with("/chunked") {
        // Ten chunks of 100 bytes, a trailer, and a close: chunked framing with
        // a trailer that must not end up in the body.
        head(&mut s, "200 OK", &[("Transfer-Encoding", "chunked")], None)?;
        for i in 0..10 {
            let part = &b[i * 100..(i + 1) * 100];
            write!(s, "{:x}\r\n", part.len())?;
            s.write_all(part)?;
            s.write_all(b"\r\n")?;
            s.flush()?;
        }
        s.write_all(b"0\r\nX-Trailer: yes\r\n\r\n")?;
        s.flush()?;
    } else if path.starts_with("/lying-chunked") {
        // The same thousand bytes the chunked route sends, with the framing it
        // announces left off. A proxy that re-encoded a reply and got the header
        // wrong looks exactly like this, and the only right answer is to refuse:
        // a reader that trusts the header hands back a body with chunk sizes in
        // it, and one that falls back to reading to close hands back whatever it
        // happened to read first.
        head(&mut s, "200 OK", &[("Transfer-Encoding", "chunked")], None)?;
        s.write_all(&b)?;
        s.flush()?;
    } else if path.starts_with("/cut-chunked") {
        // Well formed for one chunk, then a second that promises a hundred bytes
        // and sends fifty before closing: a body truncated inside a framing that
        // was valid when it started.
        head(&mut s, "200 OK", &[("Transfer-Encoding", "chunked")], None)?;
        s.write_all(b"64\r\n")?;
        s.write_all(&b[..100])?;
        s.write_all(b"\r\n64\r\n")?;
        s.write_all(&b[100..150])?;
        s.flush()?;
    } else if path.starts_with("/mislabeled") {
        // The plain body under a content type that describes nothing, and a name
        // that suggests a language this program does not run. Nothing in the
        // reply decides what the bytes are, so the fetch has to return them as
        // they arrived.
        head(
            &mut s,
            "200 OK",
            &[("Content-Type", "application/octet-stream; name=index.php")],
            Some(b.len()),
        )?;
        s.write_all(&b)?;
    } else if path.starts_with("/redirect-chain") {
        head(&mut s, "302 Found", &[("Location", "/redirect2")], Some(0))?;
    } else if path.starts_with("/redirect2") {
        // A relative Location, resolved against the request that got here.
        head(&mut s, "301 Moved Permanently", &[("Location", "plain")], Some(0))?;
    } else if path.starts_with("/norange") {
        // A 200 that ignores Range: the client asked for a middle and got the
        // whole file, and must not append it to a partial one.
        head(&mut s, "200 OK", &[], Some(b.len()))?;
        s.write_all(&b)?;
    } else if path.starts_with("/range") {
        match range {
            Some((start, _)) if start >= b.len() => {
                // Past the end: 416 with the total, and no body.
                let total = format!("bytes */{}", b.len());
                head(&mut s, "416 Range Not Satisfiable", &[("Content-Range", &total)], Some(0))?;
            }
            Some((start, last)) => {
                let end = match last {
                    Some(want) => want.min(b.len() - 1),
                    None => b.len() - 1,
                };
                if end < start {
                    let total = format!("bytes */{}", b.len());
                    head(&mut s, "416 Range Not Satisfiable", &[("Content-Range", &total)], Some(0))?;
                } else {
                    let part = &b[start..=end];
                    let cr = format!("bytes {}-{}/{}", start, end, b.len());
                    head(&mut s, "206 Partial Content", &[("Content-Range", &cr)], Some(part.len()))?;
                    s.write_all(part)?;
                }
            }
            None => {
                head(&mut s, "200 OK", &[], Some(b.len()))?;
                s.write_all(&b)?;
            }
        }
    } else if path.starts_with("/big") {
        // Two mebibytes: enough for a size cap to bite.
        let big = vec![b'x'; 2 << 20];
        head(&mut s, "200 OK", &[], Some(big.len()))?;
        s.write_all(&big)?;
    } else if path.starts_with("/slow") {
        // The length up front, then a hundred bytes every 400 ms: a deadline
        // has to fire in the middle of the body, not between responses.
        head(&mut s, "200 OK", &[], Some(b.len()))?;
        for i in 0..10 {
            s.write_all(&b[i * 100..(i + 1) * 100])?;
            s.flush()?;
            thread::sleep(Duration::from_millis(400));
        }
    } else if path.starts_with("/nolen") {
        // No length and no chunking: the body ends when the connection does.
        head(&mut s, "200 OK", &[("Connection", "close")], None)?;
        s.write_all(b"no length here")?;
        s.flush()?;
    } else if path.starts_with("/short") {
        // Promises a hundred bytes, sends ten, closes: a truncated body that
        // has to be refused rather than handed back as a complete file.
        head(&mut s, "200 OK", &[], Some(100))?;
        s.write_all(b"0123456789")?;
        s.flush()?;
    } else if path.starts_with("/badrange") {
        // Answers 206 but with the whole file and a Content-Range that starts at
        // zero: the resume offset was not honoured even though the status says
        // it was, so the client has to refuse the append.
        head(
            &mut s,
            "206 Partial Content",
            &[("Content-Range", "bytes 0-999/1000")],
            Some(b.len()),
        )?;
        s.write_all(&b)?;
    } else if path.starts_with("/loop") {
        head(&mut s, "302 Found", &[("Location", "/loop")], Some(0))?;
    } else if path.starts_with("/tls") {
        // A plaintext answer that points at https, on the same plain port: the
        // client has to go to the secure route and then refuse this server for not
        // speaking a handshake, rather than retrying in plaintext.
        head(
            &mut s,
            "301 Moved Permanently",
            &[("Location", "https://127.0.0.1:8931/plain")],
            Some(0),
        )?;
    } else {
        head(&mut s, "404 Not Found", &[("Content-Type", "text/plain")], Some(0))?;
    }
    s.flush()?;
    Ok(())
}

/// The status line, any extra headers, the length when there is one, and the
/// blank line. Written by hand so the bytes on the wire are the ones in this
/// file and nothing else.
fn head(s: &mut TcpStream, status: &str, extra: &[(&str, &str)], length: Option<usize>) -> std::io::Result<()> {
    write!(s, "HTTP/1.1 {status}\r\n")?;
    for (name, value) in extra {
        write!(s, "{name}: {value}\r\n")?;
    }
    if let Some(n) = length {
        write!(s, "Content-Length: {n}\r\n")?;
    }
    s.write_all(b"\r\n")
}
