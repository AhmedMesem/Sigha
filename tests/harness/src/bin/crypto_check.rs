//! Development harness: the secure layer's primitives against the vectors their
//! own standards publish.
//!
//! Not part of the app. Each group names the document it comes from: RFC 4231
//! for HMAC-SHA-256, RFC 5869 appendix A for HKDF-SHA-256. The hex below is
//! those documents' own, lifted out of the RFC text mechanically rather than
//! typed, and every value was recomputed independently with python's hmac and
//! hashlib before it was written here, so a wrong constant would have failed
//! there instead of passing here. That recomputation is a measuring instrument
//! outside the tree, never a dependency of it.
//!
//! A vector proves arithmetic. It does not prove the primitive refuses what it
//! should, so each group also carries negatives: a tag with one bit flipped, a
//! tag of the wrong length, another key, another message, and an expansion past
//! what one pseudorandom key can produce. A primitive that matched every vector
//! and accepted those would still be broken.
//!
//!   cargo run -p harness --features checks --bin crypto_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::{hkdf, hmac};

// Extracted from RFC 4231 and RFC 5869 as published; each value below is the
// RFC's own hex, and python's hmac/hashlib reproduced every one of them.
// RFC 4231 sha256sum 72178527ce93500e730bc8eb182b857e583096d652b64ece0879c52ba1df973b
// RFC 5869 sha256sum 7a40eb3835b35fc947eb12a2ed614db079d43b26e50dbc537c31fba16397089c

// RFC 4231 section 4.2 to 4.8, the HMAC-SHA-256 line of each case:
// (name, key, data, HMAC-SHA-256)
const HMAC_VECTORS: &[(&str, &str, &str, &str)] = &[
    ("RFC 4231 4.2",
     "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b",
     "4869205468657265",
     "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"),
    ("RFC 4231 4.3",
     "4a656665",
     "7768617420646f2079612077616e7420666f72206e6f7468696e673f",
     "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"),
    ("RFC 4231 4.4",
     "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
     "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
     "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"),
    ("RFC 4231 4.5",
     "0102030405060708090a0b0c0d0e0f10111213141516171819",
     "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
     "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b"),
    ("RFC 4231 4.6",
     "0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c",
     "546573742057697468205472756e636174696f6e",
     "a3b6167473100ee06e0c796c2955552b"),
    ("RFC 4231 4.7",
     "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
     "54657374205573696e67204c6172676572205468616e20426c6f636b2d53697a65204b6579202d2048617368204b6579204669727374",
     "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"),
    ("RFC 4231 4.8",
     "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
     "5468697320697320612074657374207573696e672061206c6172676572207468616e20626c6f636b2d73697a65206b657920616e642061206c6172676572207468616e20626c6f636b2d73697a6520646174612e20546865206b6579206e6565647320746f20626520686173686564206265666f7265206265696e6720757365642062792074686520484d414320616c676f726974686d2e",
     "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2"),
];

// RFC 5869 appendix A, the SHA-256 cases (A.4 to A.7 are SHA-1 and are not used):
struct Hkdf {
    name: &'static str,
    ikm: &'static str,
    salt: &'static str,
    info: &'static str,
    len: usize,
    prk: &'static str,
    okm: &'static str,
}

const HKDF_VECTORS: &[Hkdf] = &[
    Hkdf {
        name: "RFC 5869 A.1",
        ikm: "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b",
        salt: "000102030405060708090a0b0c",
        info: "f0f1f2f3f4f5f6f7f8f9",
        len: 42,
        prk: "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5",
        okm: "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
    },
    Hkdf {
        name: "RFC 5869 A.2",
        ikm: "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f",
        salt: "606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf",
        info: "b0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff",
        len: 82,
        prk: "06a6b88c5853361a06104c9ceb35b45cef760014904671014a193f40c15fc244",
        okm: "b11e398dc80327a1c8e7f78c596a49344f012eda2d4efad8a050cc4c19afa97c59045a99cac7827271cb41c65e590e09da3275600c2f09b8367793a9aca3db71cc30c58179ec3e87c14c01d5c1f3434f1d87",
    },
    Hkdf {
        name: "RFC 5869 A.3",
        ikm: "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b",
        salt: "",
        info: "",
        len: 42,
        prk: "19ef24a32c717b167f33a91d6f648bdf96596776afdb6377ac434c1c293ccb04",
        okm: "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8",
    },
];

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
            self.pass += 1;
            println!("ok   {name}");
        } else {
            self.fail += 1;
            println!("FAIL {name}\n       want: {want}\n       got:  {got}");
        }
    }

    fn yes(&mut self, name: &str, ok: bool, why: &str) {
        if ok {
            self.pass += 1;
            println!("ok   {name}");
        } else {
            self.fail += 1;
            println!("FAIL {name}\n       {why}");
        }
    }
}

/// The hex in the vectors, back to bytes. Anything that is not a hex digit is
/// skipped, so the values above can keep the spacing the RFCs use.
fn unhex(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut high: Option<u8> = None;
    for c in s.chars() {
        let digit = match c.to_digit(16) {
            Some(d) => d as u8,
            None => continue,
        };
        match high {
            None => high = Some(digit),
            Some(h) => {
                out.push(h << 4 | digit);
                high = None;
            }
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn main() {
    let mut t = Tally::new();
    hmac_vectors(&mut t);
    hmac_negatives(&mut t);
    hkdf_vectors(&mut t);
    hkdf_negatives(&mut t);
    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}

fn hmac_vectors(t: &mut Tally) {
    for (name, key, data, want) in HMAC_VECTORS {
        let key = unhex(key);
        let data = unhex(data);
        let got = hex(&hmac::mac(&key, &data));
        if want.len() == got.len() {
            t.is(name, &got, want);
            t.yes(
                &format!("{name}: its own tag verifies"),
                hmac::verify(&key, &data, &unhex(want)),
                "the tag the vector names did not verify",
            );
        } else {
            // 4.6 is the case that truncates the output to 128 bits: the vector
            // is the first half of what the construction produces.
            let short = got.get(..want.len()).unwrap_or_default().to_string();
            t.is(&format!("{name}: the tag truncated"), &short, want);
        }
    }
}

fn hmac_negatives(t: &mut Tally) {
    let key = b"a key";
    let data = b"the message";
    let tag = hmac::mac(key, data);
    let mut flipped = tag;
    if let Some(first) = flipped.first_mut() {
        *first ^= 1;
    }
    // The comparison is what has to fail here: the tag below is the one the
    // construction produces for this key and this message, so the only thing
    // that differs is the byte handed to the comparison.
    t.is(
        "the tag it computes is still the one for this key and message",
        &hex(&hmac::mac(key, data)),
        &hex(&tag),
    );
    t.yes(
        "a tag with one bit flipped does not verify",
        !hmac::verify(key, data, &flipped),
        "a flipped tag verified",
    );
    t.yes(
        "a tag of the wrong length does not verify",
        !hmac::verify(key, data, tag.get(..16).unwrap_or_default()),
        "a 16-byte tag verified against a 32-byte one",
    );
    t.yes(
        "another key does not verify",
        !hmac::verify(b"another key", data, &tag),
        "the tag verified under another key",
    );
    t.yes(
        "another message does not verify",
        !hmac::verify(key, b"the message.", &tag),
        "the tag verified for another message",
    );
}

fn hkdf_vectors(t: &mut Tally) {
    for v in HKDF_VECTORS {
        let ikm = unhex(v.ikm);
        let salt = unhex(v.salt);
        let info = unhex(v.info);
        let prk = hkdf::extract(&salt, &ikm);
        t.is(&format!("{}: the pseudorandom key", v.name), &hex(&prk), v.prk);
        let mut okm = vec![0u8; v.len];
        match hkdf::expand(&prk, &info, &mut okm) {
            Ok(()) => t.is(&format!("{}: the output", v.name), &hex(&okm), v.okm),
            Err(e) => t.yes(&format!("{}: the output", v.name), false, &e.to_string()),
        }
        let mut whole = vec![0u8; v.len];
        match hkdf::derive(&salt, &ikm, &info, &mut whole) {
            Ok(()) => t.is(&format!("{}: extract and expand together", v.name), &hex(&whole), v.okm),
            Err(e) => t.yes(&format!("{}: extract and expand together", v.name), false, &e.to_string()),
        }
    }
}

fn hkdf_negatives(t: &mut Tally) {
    let prk = hkdf::extract(b"salt", b"input key material");

    let mut none = [0u8; 0];
    t.yes(
        "asking for no bytes is allowed",
        hkdf::expand(&prk, b"info", &mut none).is_ok(),
        "an empty request was refused",
    );

    let mut a = [0u8; 32];
    let mut b = [0u8; 32];
    let _ = hkdf::expand(&prk, b"info", &mut a);
    let _ = hkdf::expand(&prk, b"info", &mut b);
    t.yes("the same inputs give the same bytes", a == b, "two expansions disagreed");

    let mut other = [0u8; 32];
    let _ = hkdf::expand(&prk, b"another info", &mut other);
    t.yes("another context string gives other bytes", a != other, "the context string did not enter");

    let mut ceiling = vec![0u8; hkdf::MAX_OUT];
    let at = hkdf::expand(&prk, b"info", &mut ceiling);
    t.yes(
        "exactly the ceiling is allowed",
        at.is_ok() && ceiling.get(..32) == Some(&a[..]),
        "the last whole output was refused, or its first block is not the first block",
    );
    t.yes(
        "the last block is not a repeat of the first",
        ceiling.get(hkdf::MAX_OUT - 32..) != ceiling.get(..32),
        "the counter wrapped and repeated the first block",
    );

    let mut past = vec![0u8; hkdf::MAX_OUT + 1];
    match hkdf::expand(&prk, b"info", &mut past) {
        Ok(()) => t.yes("one byte past the ceiling is refused", false, "it was allowed"),
        Err(e) => {
            let said = e.to_string();
            t.yes(
                "one byte past the ceiling is refused by name",
                said.contains("8160"),
                &format!("the refusal did not name the limit: {said}"),
            );
        }
    }
}
