//! Development harness: the instrument that measures the bundled root set.
//!
//! A refresh procedure without an instrument is a promise. This reads a PEM bundle
//! and prints what the reader as it stands makes of it: the bundle's own header
//! line and its size, how many certificates it holds, how many parse, how many
//! this build can verify the key of, and the name and curve of every one it cannot.
//! Run it against the set in the tree before and after a refresh, and the diff is
//! the refresh.
//!
//! The numbers for the set as it was taken on 3 December 2026, 189475 bytes from
//! curl.se/ca/cacert.pem, read by the build with 0007 applied: 113 certificates,
//! 113 parse, 0 refused, 112 of them carry a key this build verifies (74 RSA, 3
//! P-256, 35 secp384r1), and one is on secp521r1, which this build does not
//! verify. All 113 say CA:TRUE, none is expired. The three that name SHA-1 in
//! their own signature are refused by name when their own signature is checked,
//! which does not stop them being anchors but does stop anything they signed with
//! SHA-1 from verifying.
//!
//!   cargo run -p harness --features checks --bin roots_probe -- path/to/bundle.pem

use sigha_net::crypto::x509::{self, Key};

fn b64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn bump(map: &mut Vec<(String, usize)>, key: String) {
    for (k, n) in map.iter_mut() {
        if *k == key {
            *n += 1;
            return;
        }
    }
    map.push((key, 1));
}

fn main() {
    // With no argument the instrument measures the set the tree carries, which is
    // the reading that matters after a refresh: the file, the date compiled in
    // beside it, and what the reader makes of them, all from the same copy.
    let arg = std::env::args().nth(1);
    if arg.is_none() {
        println!("bundled set:  {}", sigha_net::crypto::roots::TAKEN);
        println!("header says:  {:?}", sigha_net::crypto::roots::header_date());
        match sigha_net::crypto::roots::bundled() {
            Ok(set) => {
                let mut verifiable = 0;
                let mut refused: Vec<String> = Vec::new();
                for cert in set {
                    match cert.spki.key() {
                        Ok(_) => verifiable += 1,
                        Err(e) => refused.push(format!("{}: {}", cert.subject.text(), e)),
                    }
                }
                println!("certificates: {}", set.len());
                println!("this build can verify the key of: {}", verifiable);
                println!("it cannot verify: {}", refused.len());
                for line in &refused {
                    println!("  {}", line);
                }
            }
            Err(e) => println!("the bundled set does not load: {}", e),
        }
        return;
    }
    let path = arg.expect("a bundle path");
    let text = std::fs::read_to_string(&path).expect("read the bundle");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mut total = 0;
    let mut parsed = 0;
    let mut refusals: Vec<(String, usize)> = Vec::new();
    let mut keys: Vec<(String, usize)> = Vec::new();
    let mut algs: Vec<(String, usize)> = Vec::new();
    let mut ca_true = 0;
    let mut no_bc = 0;
    let mut self_ok = 0;
    let mut self_bad = 0;
    let mut expired = 0;
    let mut not_yet = 0;

    for block in text.split("-----BEGIN CERTIFICATE-----").skip(1) {
        let body = block.split("-----END CERTIFICATE-----").next().unwrap_or("");
        let der = b64(body);
        total += 1;
        let cert = match x509::parse(&der) {
            Ok(c) => c,
            Err(e) => {
                let mut s = e.to_string();
                s.truncate(110);
                bump(&mut refusals, s);
                continue;
            }
        };
        parsed += 1;
        algs.push((sigha_net::crypto::der::object_id_text(&cert.tbs_algorithm.oid), 0));
        bump(&mut algs, sigha_net::crypto::der::object_id_text(&cert.tbs_algorithm.oid));
        match cert.basic_constraints.as_ref() {
            Some(b) if b.ca => ca_true += 1,
            Some(_) => {}
            None => no_bc += 1,
        }
        if !cert.valid_at(now) {
            if now < cert.not_before {
                not_yet += 1;
            } else {
                expired += 1;
            }
        }
        match cert.spki.key() {
            Ok(k) => {
                bump(&mut keys, match &k {
                    Key::Rsa(_) => "rsa".to_string(),
                    Key::Ecdsa(p) => p.curve().name().to_string(),
                });
                match cert.verify_signed_by(&k) {
                    Ok(()) => self_ok += 1,
                    Err(e) => {
                        self_bad += 1;
                        println!("SELFSIG {} : {} : alg {}", cert.subject.text(), e, sigha_net::crypto::der::object_id_text(&cert.tbs_algorithm.oid));
                    }
                }
            }
            Err(e) => {
                let mut s = e.to_string();
                s.truncate(110);
                bump(&mut keys, format!("refused: {}", s));
                if s.contains("curve") {
                    println!("CURVE   {} : {}", cert.subject.text(), s);
                }
            }
        }
    }

    println!("bundle: {}", path);
    println!("size:   {} bytes", std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0));
    for line in text.lines().filter(|l| l.starts_with("##")).take(4) {
        println!("{}", line);
    }
    println!("certificates in the bundle: {}", total);
    println!("parsed:                     {}", parsed);
    println!("refused:                    {}", total - parsed);
    for (k, n) in &refusals {
        println!("   {:3} x {}", n, k);
    }
    println!("keys:");
    for (k, n) in &keys {
        println!("   {:3} x {}", n, k);
    }
    println!("signature algorithms:");
    let mut algs: Vec<(String, usize)> = algs.into_iter().filter(|(_, n)| *n > 0).collect();
    algs.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (k, n) in &algs {
        println!("   {:3} x {}", n, k);
    }
    println!("basicConstraints CA:TRUE:  {}", ca_true);
    println!("basicConstraints absent:    {}", no_bc);
    println!("own signature verifies:     {}", self_ok);
    println!("own signature refused:      {}", self_bad);
    println!("expired now:                {}", expired);
    println!("not yet valid:              {}", not_yet);
}
