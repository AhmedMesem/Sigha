//! Development harness: the transport's own checks, one line each.
//!
//! Not part of the app. Three kinds of check, because no single server can be
//! all of them at once:
//!
//! - punycode, against the sample labels in RFC 3492 §7.1 and against the
//!   A-labels an independent implementation produces. That implementation was
//!   python's `punycode` and `idna` codecs, run once; the results are recorded
//!   here as constants. It is a measuring instrument, never a dependency, so it
//!   stays outside the tree.
//! - the local server, `harness/src/bin/netsrv.rs`, started and stopped here.
//!   It performs what a public server will not do on request: a body cut short
//!   of its own content-length, a range the server drops, a redirect loop, a
//!   body with no length at all. It is a sibling binary in this package and
//!   shares no code with sigha-net, so a passing check is not the code agreeing
//!   with itself.
//! - with `--real`, live public servers. Every live check names the server it
//!   contacts in its own label, and the label and the request are built from the
//!   same const, so a label cannot name a server the request does not go to.
//!   What each live check is for is written beside the check, not counted here:
//!   an inventory in this paragraph was wrong twice, and a list of servers is a
//!   fact that drifts every time one is added, while the rule above cannot.
//!
//!   cargo run -p harness --features checks --bin net_check
//!   cargo run -p harness --features checks --bin net_check -- --real
//!
//! Live checks are third-party endpoints, so they sit behind the flag: the
//! default run must not need a network to be green.
//!
//! The four certificates that are deliberately wrong (expired, for another name,
//! self-signed, chained to a root nobody carries) are not here and cannot be. They
//! are at badssl.com, which does not speak TLS 1.3 to any client, so a check against
//! those names fails in the handshake and never reaches a certificate. The four
//! sentences are proven against fixtures in x509_check instead, which is where a
//! person reads them.
//!
//! `cargo build -p harness` builds both binaries; the local half needs
//! `netsrv` next to `net_check`. Exit code is the number of failed checks,
//! capped at 1, so a gate can read it.

use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use sigha_net::crypto::digest::Digest;
use sigha_net::url::{Scheme, Url};
use sigha_net::{Options, fetch, punycode};

const PORT: u16 = 8931;

fn body() -> Vec<u8> {
    let mut v = Vec::with_capacity(1000);
    for _ in 0..100 {
        v.extend_from_slice(b"0123456789");
    }
    v
}

struct Tally {
    pass: usize,
    fail: usize,
}

impl Tally {
    fn new() -> Tally {
        Tally { pass: 0, fail: 0 }
    }

    fn is(&mut self, name: &str, got: &str, want: &str) {
        if got == want {
            println!("ok   {name}");
            self.pass += 1;
        } else {
            println!("FAIL {name}\n       want: {want}\n       got:  {got}");
            self.fail += 1;
        }
    }

    fn has(&mut self, name: &str, got: &str, part: &str) {
        if got.contains(part) {
            println!("ok   {name}");
            self.pass += 1;
        } else {
            println!("FAIL {name}\n       want it to hold: {part}\n       got: {got}");
            self.fail += 1;
        }
    }

    fn yes(&mut self, name: &str, cond: bool, why: &str) {
        if cond {
            println!("ok   {name}");
            self.pass += 1;
        } else {
            println!("FAIL {name}: {why}");
            self.fail += 1;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let real = args.iter().any(|a| a == "--real");
    let mut t = Tally::new();

    punycode_checks(&mut t);

    let mut server = match start_server() {
        Some(child) => child,
        None => {
            eprintln!("net_check: the local server did not start");
            std::process::exit(1);
        }
    };
    local_checks(&mut t);
    let _ = server.kill();

    if real {
        real_checks(&mut t);
    }

    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}

/// RFC 3492 §7.1's sample labels, with the A-labels python's `idna` codec
/// produced for the same strings. The Arabic pair `مثال` and `إختبار` is the
/// IDN test domain, which is also what a person typing a name expects to see
/// come back.
fn punycode_checks(t: &mut Tally) {
    let samples: &[(&str, &str)] = &[
        ("ليهمابتكلموشعربي؟", "xn--egbpdaj6bu4bxfgehfvwxn"),
        ("他们为什么不说中文", "xn--ihqwcrb4cv8a8dqg056pqjye"),
        ("почемужеонинеговорятпорусски", "xn--b1abfaaepdrnnbgefbadotcwatmq2g4l"),
        ("なぜみんな日本語を話してくれないのか", "xn--n8jok5ay5dzabd5bym9f0cm5685rrjetr6pdxa"),
        ("Pročprostěnemluvíčesky", "xn--proprostnemluvesky-uyb24dma41a"),
        ("Τιδενμιλάτεελληνικά", "xn--hxaawebaokcelgdaipj6ii"),
        ("مثال", "xn--mgbh0fb"),
        ("إختبار", "xn--kgbechtv"),
    ];
    for (text, want) in samples {
        let got = match punycode::to_ascii(text) {
            Ok(got) => got,
            Err(e) => format!("error: {e}"),
        };
        t.is(&format!("punycode {:?}", text), &got, want);
    }

    let hosts: &[(&str, &str)] = &[
        ("مثال.إختبار", "xn--mgbh0fb.xn--kgbechtv"),
        ("الجزيرة.نت", "xn--mgbeiue0iwb.xn--pgb9c"),
        ("موقع.وزارة-الاتصالات.مصر", "xn--4gbrim.xn----ymcbaaajlc6dj7bxne2c.xn--wgbh1c"),
    ];
    for (text, want) in hosts {
        let got = punycode::to_ascii(text).unwrap_or_else(|e| format!("error: {e}"));
        t.is(&format!("host {:?}", text), &got, want);
    }

    for (text, _) in hosts {
        let ascii = punycode::to_ascii(text).unwrap_or_default();
        let back = punycode::to_unicode(&ascii).unwrap_or_else(|e| format!("error: {e}"));
        t.is(&format!("round trip {:?}", text), &back, text);
    }

    let passthrough = punycode::to_ascii("xn--mgbh0fb.example").unwrap_or_default();
    t.is("an A-label is not encoded twice", &passthrough, "xn--mgbh0fb.example");

    let long = "ا".repeat(60);
    let refused = match punycode::to_ascii(&long) {
        Ok(got) => format!("encoded to {}", got.len()),
        Err(e) => e.to_string(),
    };
    t.has("a label too long is refused", &refused, "63 is the most a label may be");
}

fn local_checks(t: &mut Tally) {
    let base = format!("http://127.0.0.1:{PORT}");
    let body = body();
    let body_len = body.len();

    match fetch(&format!("{base}/plain"), &Options::default()) {
        Ok(got) => {
            t.is("plain: status", &got.status.to_string(), "200");
            t.is("plain: bytes", &got.bytes.len().to_string(), &body_len.to_string());
            t.yes("plain: same bytes", got.bytes == body, "the body differs");
            t.is("plain: framing", got.framing, "length");
            t.is("plain: the resource length", &format!("{:?}", got.total), "Some(1000)");
        }
        Err(e) => t.yes("plain", false, &e.to_string()),
    }

    match fetch(&format!("{base}/chunked"), &Options::default()) {
        Ok(got) => {
            t.is("chunked: bytes", &got.bytes.len().to_string(), &body_len.to_string());
            t.yes("chunked: same bytes", got.bytes == body, "the body differs");
            t.is("chunked: chunks", &got.chunks.to_string(), "10");
            t.is("chunked: no length is claimed", &format!("{:?}", got.total), "None");
        }
        Err(e) => t.yes("chunked", false, &e.to_string()),
    }

    // The chunked route's bytes with the framing left off. A reply that says
    // chunked and then sends the body as it is must be refused, and the bytes
    // read before the refusal must not come back as a body: half a file that
    // looks whole is the failure this guards against.
    let got = fetch(&format!("{base}/lying-chunked"), &Options::default())
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    t.has("chunked claimed, body unframed: refused", &got, "a chunk size line did not arrive");

    let got = fetch(&format!("{base}/cut-chunked"), &Options::default())
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    t.has("a chunk cut short: refused", &got, "closed 50 bytes early");

    // Nothing on the reply says what the bytes are, and the path suggests a
    // language this program does not run. What arrives is what comes back.
    match fetch(&format!("{base}/mislabeled"), &Options::default()) {
        Ok(got) => {
            t.yes("a content type that describes nothing: same bytes", got.bytes == body, "the body differs");
            t.is("a content type that describes nothing: framing", got.framing, "length");
        }
        Err(e) => t.yes("a content type that describes nothing", false, &e.to_string()),
    }

    match fetch(&format!("{base}/redirect-chain"), &Options::default()) {
        Ok(got) => {
            t.is("redirect: hops", &got.redirects.len().to_string(), "2");
            t.is("redirect: lands on", &got.url.path, "/plain");
            t.yes("redirect: same bytes", got.bytes == body, "the body differs");
        }
        Err(e) => t.yes("redirect", false, &e.to_string()),
    }

    let resume = Options { resume_from: 500, ..Options::default() };
    match fetch(&format!("{base}/range"), &resume) {
        Ok(got) => {
            t.is("range: status", &got.status.to_string(), "206");
            t.is("range: resumed at", &format!("{:?}", got.resumed_at), "Some(500)");
            t.is("range: bytes", &got.bytes.len().to_string(), "500");
            t.yes("range: continues the file", got.bytes == body.get(500..).unwrap_or(&[]), "the tail differs");
        }
        Err(e) => t.yes("range", false, &e.to_string()),
    }

    // A span asked for from the start, `bytes=0-99`, which is how a downloader
    // that knows the length cuts a file into pieces. The reply has to be the
    // hundred bytes asked for, and it has to say how long the whole resource is
    // or the caller cannot ask for the next piece.
    let span = Options { until: Some(99), ..Options::default() };
    match fetch(&format!("{base}/range"), &span) {
        Ok(got) => {
            t.is("span: status", &got.status.to_string(), "206");
            t.is("span: resumed at", &format!("{:?}", got.resumed_at), "Some(0)");
            t.is("span: bytes", &got.bytes.len().to_string(), "100");
            t.yes("span: the bytes asked for", got.bytes == body.get(..100).unwrap_or(&[]), "the span differs");
            t.is("span: the resource length", &format!("{:?}", got.total), "Some(1000)");
        }
        Err(e) => t.yes("span", false, &e.to_string()),
    }

    // A span in the middle, which is what a piece of a file looks like once the
    // first one has arrived.
    let middle = Options { resume_from: 500, until: Some(599), ..Options::default() };
    match fetch(&format!("{base}/range"), &middle) {
        Ok(got) => {
            t.is("span in the middle: status", &got.status.to_string(), "206");
            t.is("span in the middle: resumed at", &format!("{:?}", got.resumed_at), "Some(500)");
            t.is("span in the middle: bytes", &got.bytes.len().to_string(), "100");
            t.yes(
                "span in the middle: the bytes asked for",
                got.bytes == body.get(500..600).unwrap_or(&[]),
                "the span differs",
            );
            t.is("span in the middle: the resource length", &format!("{:?}", got.total), "Some(1000)");
        }
        Err(e) => t.yes("span in the middle", false, &e.to_string()),
    }

    // The negative the caller has to survive: a server that answers a range
    // request with 200 and the whole file. The bytes are a complete file and not
    // a piece, so they are handed back as they came and the result says the
    // range was ignored, rather than being trimmed to the span that was asked
    // for and passed off as that piece.
    match fetch(&format!("{base}/norange"), &span) {
        Ok(got) => {
            t.is("a range ignored from byte zero: status", &got.status.to_string(), "200");
            t.yes("a range ignored from byte zero: said so", got.range_ignored, "range_ignored is false");
            t.is("a range ignored from byte zero: not trimmed", &got.bytes.len().to_string(), "1000");
            t.is("a range ignored from byte zero: the resource length", &format!("{:?}", got.total), "Some(1000)");
        }
        Err(e) => t.yes("a range ignored from byte zero", false, &e.to_string()),
    }

    match fetch(&format!("{base}/norange"), &resume) {
        Ok(got) => {
            t.is("range ignored: status", &got.status.to_string(), "200");
            t.yes("range ignored: said so", got.range_ignored, "range_ignored is false");
            t.yes("range ignored: whole file", got.bytes == body, "the body is not the whole file");
        }
        Err(e) => t.yes("range ignored", false, &e.to_string()),
    }

    let at_end = Options { resume_from: 1000, ..Options::default() };
    match fetch(&format!("{base}/range"), &at_end) {
        Ok(got) => {
            t.is("range at the end: status", &got.status.to_string(), "416");
            t.is("range at the end: nothing left", &got.bytes.len().to_string(), "0");
            t.is("range at the end: the resource length", &format!("{:?}", got.total), "Some(1000)");
        }
        Err(e) => t.yes("range at the end", false, &e.to_string()),
    }

    let capped = Options { max_bytes: 100_000, ..Options::default() };
    let got = fetch(&format!("{base}/big"), &capped).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("cap: refused", &got, "larger than the 100000 byte cap");

    let quick = Options { deadline: Duration::from_millis(1200), ..Options::default() };
    let got = fetch(&format!("{base}/slow"), &quick).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("deadline: ran out", &got, "the deadline ran out after 1200 ms");

    let got = fetch(&format!("{base}/404"), &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("404: named", &got, "answered 404 Not Found");

    let got = fetch(&format!("{base}/short"), &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("short body: refused", &got, "closed 90 bytes early");

    match fetch(&format!("{base}/nolen"), &Options::default()) {
        Ok(got) => {
            t.is("to close: framing", got.framing, "to close");
            t.is("to close: body", String::from_utf8_lossy(&got.bytes).as_ref(), "no length here");
        }
        Err(e) => t.yes("to close", false, &e.to_string()),
    }

    match fetch(&format!("{base}/echo/a b?x=1&y=%2F"), &Options::default()) {
        Ok(got) => t.is(
            "target encoding",
            String::from_utf8_lossy(&got.bytes).as_ref(),
            "target=/echo/a%20b?x=1&y=%2F",
        ),
        Err(e) => t.yes("target encoding", false, &e.to_string()),
    }

    match fetch(&format!("{base}/echo?x=1#frag"), &Options::default()) {
        Ok(got) => t.is(
            "the fragment never crosses the wire",
            String::from_utf8_lossy(&got.bytes).as_ref(),
            "target=/echo?x=1",
        ),
        Err(e) => t.yes("the fragment never crosses the wire", false, &e.to_string()),
    }

    // https used to be a route this program did not have. It has one now, and the
    // check that says so is the parse: scheme, default port, and the host a server
    // is told to expect. The handshake itself is checked in tls_check.
    let parsed = Url::parse("https://example.com/");
    let named = match &parsed {
        Ok(url) => url.scheme == Scheme::Https && url.port == 443 && url.host_header() == "example.com",
        Err(_) => false,
    };
    t.yes(
        "https is a route, and its port defaults to 443",
        named,
        &format!("{:?}", parsed.as_ref().map(|u| (u.scheme, u.port, u.host_header()))),
    );

    // A redirect into https now goes to the secure route instead of being refused as
    // a scheme, and the server at the other end is plain http: what comes back has to
    // be the handshake refusing it, not a scheme refusal and not a silent retry.
    let got = fetch(&format!("{base}/tls"), &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("a redirect into https goes to the secure route, and a plain server cannot answer a handshake", &got, "the handshake");

    let got = fetch(&format!("{base}/loop"), &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("redirect loop: stopped", &got, "more than 10 redirects");

    let bad = Options { resume_from: 500, ..Options::default() };
    let got = fetch(&format!("{base}/badrange"), &bad).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("a range from the wrong place: refused", &got, "sent from byte 0");

    let got = fetch("http://[::1]:8931/plain", &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("an ipv6 literal is parsed and tried", &got, "[::1]:8931");

    let got = fetch("http://no-such-host.invalid/", &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("a name that does not exist", &got, "NXDOMAIN");

    let got = fetch("example.com/x", &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("no scheme", &got, "no scheme");

    // The reply side of what the request asked for. `send` writes
    // `Accept-Encoding: identity`, so a reply encoded as anything else is a server
    // ignoring an explicit request, and the bytes it sends are a compressed file that
    // looks like a page: right status, right length, wrong contents.
    let got = fetch(&format!("{base}/gzip"), &Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
    t.has("a reply encoded as gzip is refused", &got, "gzip");
    t.has("and the refusal names the coding the request asked for", &got, "identity");

    match fetch(&format!("{base}/identity"), &Options::default()) {
        Ok(got) => t.is("a reply that names identity is read", &got.bytes.len().to_string(), "1000"),
        Err(e) => t.yes("a reply that names identity is read", false, &e.to_string()),
    }
}

fn real_checks(t: &mut Tally) {
    // The labels name the server they measure. A number whose subject is only in
    // this file gets read as a missing check: `real chunked: status` said what was
    // measured and not what it was measured against, and a reader counting the
    // servers in the output came up one short of the ones actually contacted. Each
    // host is one const here, and the request and the label are both built from it,
    // so a label cannot name a server the request does not go to.
    const CHUNKED: &str = "example.com";
    const CERN: &str = "info.cern.ch";

    // A public server that answers in chunked framing, which is the framing a
    // real server uses and the one the local routes have to imitate. The sha256
    // was recorded separately, on 8 December 2026, with
    // `curl -sS http://example.com/ | sha256sum`, and it came back the same on a
    // second fetch. curl is an instrument here and not a dependency, so the
    // value lives in this file and the check compares against it: if the page
    // changes, this fails and someone records the new value on purpose.
    const EXAMPLE_SHA256: &str = "25ddf2c883e0d1958ea971d279a7e4f0fd446724ee3db7db19dadabd4a62e484";
    let chunked = format!("http://{CHUNKED}/");
    match fetch(&chunked, &Options { deadline: Duration::from_secs(20), ..Options::default() }) {
        Ok(got) => {
            t.is(&format!("real chunked {CHUNKED}: status"), &got.status.to_string(), "200");
            t.is(&format!("real chunked {CHUNKED}: framing"), got.framing, "chunked");
            t.yes(&format!("real chunked {CHUNKED}: chunks"), got.chunks > 0, "the reply was not read as chunks");
            t.is(&format!("real chunked {CHUNKED}: bytes"), &got.bytes.len().to_string(), "577");
            let hex: String = Digest::Sha256.hash(&got.bytes).iter().map(|b| format!("{b:02x}")).collect();
            t.is(&format!("real chunked {CHUNKED}: sha256 of the body"), &hex, EXAMPLE_SHA256);
        }
        Err(e) => t.yes(&format!("real chunked {CHUNKED}"), false, &e.to_string()),
    }

    let url = format!("http://{CERN}/hypertext/WWW/TheProject.html");
    let whole = match fetch(&url, &Options { deadline: Duration::from_secs(20), ..Options::default() }) {
        Ok(got) => {
            t.is(&format!("real {CERN}: status"), &got.status.to_string(), "200");
            t.yes(&format!("real {CERN}: bytes"), !got.bytes.is_empty(), "the page came back empty");
            t.yes(&format!("real {CERN}: the server says how long the page is"), got.total.is_some(), "the reply gave no length");
            got.bytes
        }
        Err(e) => {
            t.yes(&format!("real {CERN}: fetch"), false, &e.to_string());
            return;
        }
    };
    let resumed = Options { deadline: Duration::from_secs(20), resume_from: 400, ..Options::default() };
    match fetch(&url, &resumed) {
        Ok(got) => {
            t.is(&format!("real {CERN}: 206"), &got.status.to_string(), "206");
            let mut joined = whole.get(..400).unwrap_or(&[]).to_vec();
            joined.extend_from_slice(&got.bytes);
            t.yes(&format!("real {CERN}: the resume rejoins into one file"), joined == whole, "the joined file differs from the whole");
        }
        Err(e) => t.yes(&format!("real {CERN}: resume"), false, &e.to_string()),
    }

    // The secure route against a real server: the handshake, the name check, and the
    // reply read over the record layer. example.com answers the same page on port 80,
    // so the two bodies have to be the same bytes, and that is the check that says the
    // record layer did not lose or invent anything on the way.
    let plain = fetch(&chunked, &Options { deadline: Duration::from_secs(20), ..Options::default() })
        .map(|got| got.bytes)
        .unwrap_or_default();
    match fetch(&format!("https://{CHUNKED}/"), &Options { deadline: Duration::from_secs(20), ..Options::default() }) {
        Ok(got) => {
            t.is(&format!("real https {CHUNKED}: status"), &got.status.to_string(), "200");
            t.yes(&format!("real https {CHUNKED}: bytes"), !got.bytes.is_empty(), "the page came back empty");
            t.yes(
                &format!("real https {CHUNKED}: the page over the record layer is the same bytes as over the socket"),
                !plain.is_empty() && plain == got.bytes,
                &format!("{} bytes over tls, {} over the socket", got.bytes.len(), plain.len()),
            );
        }
        Err(e) => t.yes(&format!("real https {CHUNKED}"), false, &e.to_string()),
    }

    live_certificate_checks(t);
    live_ticket_checks(t);
}

/// The two servers that send a handshake message after the handshake before they
/// send the body: github.com and www.wikipedia.org both answer with a session
/// ticket, and until the ticket was handled neither could be fetched at all.
///
/// They are the live half of the ticket checks in tls_check. A recorded ticket says
/// the client reads the record it arrives in; these two say a real server stops
/// refusing the connection, which is the thing a person notices.
fn live_ticket_checks(t: &mut Tally) {
    let deadline = || Options { deadline: Duration::from_secs(20), ..Options::default() };
    for host in ["github.com", "www.wikipedia.org"] {
        match fetch(&format!("https://{host}/"), &deadline()) {
            Ok(got) => {
                t.is(&format!("live {host}: status, a ticket before the body"), &got.status.to_string(), "200");
                t.yes(&format!("live {host}: bytes, a ticket before the body"), !got.bytes.is_empty(), "the page came back empty");
            }
            Err(e) => t.yes(&format!("live {host}: accepted, a ticket before the body"), false, &e.to_string()),
        }
    }
}

/// The two chains example.com does not have: leaves with rsa keys.
///
/// Measured on 2026-12-08 with `openssl s_client -tls1_3 -ciphersuites
/// TLS_CHACHA20_POLY1305_SHA256` against each name: both leaves are
/// rsaEncryption, both issued by a Let's Encrypt intermediate under ISRG Root
/// X1, and both served over chacha20-poly1305, which is the one suite this
/// client offers. A 200 from either of them means the walk verified an rsa
/// signature in the chain and an rsa_pss_rsae signature in the
/// CertificateVerify. example.com, above, is the ecdsa half of the same
/// question, and a validator that has only ever walked one of the two shapes
/// has never walked the other.
///
/// The four names that are deliberately wrong (expired, wrong.host, self-signed,
/// untrusted-root) are not here, and the reason was measured rather than guessed:
/// badssl.com does not speak TLS 1.3 to any client. Pinned to 1.3, openssl and curl
/// both get alert 40; curl's default run falls back to 1.2 and gets 200; the server
/// answers as nginx/1.10.3. A check against those names fails in the handshake and
/// never reaches a certificate, which says nothing about certificates. The four
/// sentences are proven against fixtures in x509_check instead.
fn live_certificate_checks(t: &mut Tally) {
    let deadline = || Options { deadline: Duration::from_secs(20), ..Options::default() };

    for host in ["www.rust-lang.org", "www.mozilla.org"] {
        match fetch(&format!("https://{host}/"), &deadline()) {
            Ok(got) => {
                t.is(&format!("live {host}: status, an rsa leaf"), &got.status.to_string(), "200");
                t.yes(&format!("live {host}: bytes, an rsa leaf"), !got.bytes.is_empty(), "the page came back empty");
            }
            Err(e) => t.yes(&format!("live {host}: accepted, an rsa leaf"), false, &e.to_string()),
        }
    }
}

/// The server is a sibling binary, so the check drives the same program the
/// gate does: no interpreter and no script path to get wrong.
fn start_server() -> Option<Child> {
    let server = std::env::current_exe().ok()?.with_file_name(if cfg!(windows) { "netsrv.exe" } else { "netsrv" });
    if !server.is_file() {
        eprintln!(
            "net_check: {} is missing; build it with `cargo build -p harness --features checks --bin netsrv`",
            server.display()
        );
        return None;
    }
    let mut child = Command::new(&server)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if TcpStream::connect(("127.0.0.1", PORT)).is_ok() {
            return Some(child);
        }
        if let Ok(Some(_)) = child.try_wait() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}
