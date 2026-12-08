//! Development harness: the base64 decoder in `sigha-base` and the PEM framing in
//! `sigha-net`, against the vectors RFC 4648 publishes and against the one file in
//! the tree that uses them.
//!
//! The RFC's own vectors are the ones in section 10, and they are here in both
//! directions: every one is encoded and decoded, because a decoder checked only
//! against published base64 strings cannot tell a wrong alphabet from a wrong bit
//! order if the encoder that produced the strings is the one being tested.
//!
//! The refusals are the four a lenient decoder would let through: a character
//! outside the alphabet, data after the padding, more padding than a quantum
//! takes, and a body whose bits do not fill a whole number of bytes. Each one
//! would otherwise produce bytes nobody encoded.
//!
//!   cargo run -p harness --bin pem_check
//!
//! Exit code is 1 if anything failed.

use sigha_base::base64;
use sigha_net::crypto::pem;

struct Report {
    checks: usize,
    failed: usize,
}

impl Report {
    fn new() -> Report {
        Report { checks: 0, failed: 0 }
    }

    fn ok(&mut self, name: &str, cond: bool) {
        self.checks += 1;
        if cond {
            println!("ok   {}", name);
        } else {
            self.failed += 1;
            println!("FAIL {}", name);
        }
    }

    fn accepts<T: std::fmt::Debug, E: std::fmt::Debug + std::fmt::Display>(&mut self, name: &str, got: Result<T, E>) {
        self.checks += 1;
        match got {
            Ok(_) => println!("ok   {}", name),
            Err(e) => {
                self.failed += 1;
                println!("FAIL {}: refused something valid: {}", name, e);
            }
        }
    }

    fn refuses<T: std::fmt::Debug, E: std::fmt::Debug + std::fmt::Display>(&mut self, name: &str, got: Result<T, E>) {
        self.checks += 1;
        match got {
            Err(e) => println!("ok   {} (refused: {})", name, e),
            Ok(_) => {
                self.failed += 1;
                println!("FAIL {}: accepted something that had to be refused", name);
            }
        }
    }
}

fn main() {
    let mut r = Report::new();

    // RFC 4648 section 10, both directions.
    let vectors: [(&str, &str); 7] = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (plain, encoded) in vectors {
        r.ok(&format!("{:?} encodes to {:?}", plain, encoded), base64::encode(plain.as_bytes()) == encoded);
        match base64::decode(encoded) {
            Ok(v) => r.ok(&format!("{:?} decodes to {:?}", encoded, plain), v == plain.as_bytes()),
            Err(e) => {
                r.checks += 1;
                r.failed += 1;
                println!("FAIL {:?} did not decode: {}", encoded, e);
            }
        }
    }

    // The same body wrapped the way PEM wraps it, which is the shape that arrives.
    let wrapped = "Zm9v\nYmFy\n";
    r.ok("a body wrapped at a column decodes to the same bytes", base64::decode(wrapped).map(|v| v == b"foobar").unwrap_or(false));

    // The refusals.
    r.refuses("a character outside the alphabet", base64::decode("Zm9v!A=="));
    r.refuses("data after the padding", base64::decode("Zg==Zg=="));
    r.refuses("three padding characters", base64::decode("Zg==="));
    r.refuses("five characters, whose last six bits are not a byte", base64::decode("Zm9vY"));
    r.refuses("a body with no certificate in it", pem::certificates("-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n"));
    r.refuses("a PEM body that is not DER inside", pem::certificates("-----BEGIN CERTIFICATE-----\nZm9vYmFy\n-----END CERTIFICATE-----\n"));

    // And the one file in the tree that uses it.
    let set = pem::certificates(include_str!("../../../crates/sigha-net/src/crypto/roots/mozilla-2026-12-03.pem"));
    match set {
        Ok(set) => {
            r.ok("the bundled set holds 113 certificates", set.len() == 113);
            // Every byte value, through both directions: an alphabet or a bit
            // order that is wrong anywhere shows up here and nowhere else.
            let all: Vec<u8> = (0..=255u8).collect();
            r.ok(
                "all 256 byte values survive encode and decode unchanged",
                base64::decode(&base64::encode(&all)).map(|v| v == all).unwrap_or(false),
            );
        }
        Err(e) => {
            r.checks += 1;
            r.failed += 1;
            println!("FAIL the bundled set does not read: {}", e);
        }
    }

    println!("\n{} checks, {} failed", r.checks, r.failed);
    if r.failed > 0 {
        std::process::exit(1);
    }
}
