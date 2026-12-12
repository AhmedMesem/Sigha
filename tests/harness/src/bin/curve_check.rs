//! Development harness: X25519 against the vectors RFC 7748 publishes.
//!
//! Not part of the app. The hex below is the RFC's own, lifted out of the text
//! by a script and recomputed with a separate python implementation of the
//! ladder written from the document's pseudocode before any of it was written
//! here. That implementation is a measuring instrument outside the tree.
//!
//! The negative that matters is on the output, not the input: a point of small
//! order makes every scalar produce an all-zero secret, so the function refuses
//! that answer. It is tested with the canonical small-order point and with the
//! same point written the long way round (p + 1), which no list of canonical bad
//! points would catch, and with the same scalar against a good point, which must
//! still work, proving the refusal is about the answer and not the key.
//!
//!   cargo run -p harness --features checks --bin curve_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::curve25519;

// RFC 7748 vectors, lifted from the RFC text and recomputed independently.
// rfc7748.txt sha256 279ca0ecc5e92e2962e27b846986aeb74729d9dd34bd4a04a362f80dcb596ad3

// Section 5.2: (scalar, u-coordinate, the u-coordinate that comes out)
const X25519: &[(&str, &str, &str)] = &[
    ("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4",
     "e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c",
     "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"),
    ("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d",
     "e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493",
     "95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957"),
];

// Section 6.1: a whole exchange. (a, X25519(a, 9), b, X25519(b, 9), the shared secret)
const EXCHANGE: (&str, &str, &str, &str, &str) = (
    "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
    "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a",
    "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
    "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f",
    "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742",
);

// Section 5.2, the iterated test: k and u start at the base point and each
// round sets k to the function's answer and u to the old k.
const ITERATED_ONE: &str = "422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079";
const ITERATED_THOUSAND: &str = "684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51";
// The document also gives the millionth iteration; it is not run here.
const ITERATED_MILLION: &str = "7c3911e0ab2586fd864497297e575e6f3bc601c0883c30df5f4dd2d24f665424";

// Not in the document: the base point, and two inputs whose point has small
// order, so every scalar produces the all-zero secret. The second is 1 written
// the long way round (p + 1), which no list of canonical low-order points would
// catch, which is the point of checking the output instead of the input.
const BASE_POINT: &str = "0900000000000000000000000000000000000000000000000000000000000000";
const ZERO_U: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const NONCANONICAL_ONE_U: &str = "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f";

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

fn key_of(hexed: &str) -> [u8; curve25519::KEY] {
    let mut key = [0u8; curve25519::KEY];
    if let Some(first) = unhex(hexed).get(..curve25519::KEY) {
        key.copy_from_slice(first);
    }
    key
}

fn main() {
    let mut t = Tally::new();
    single_vectors(&mut t);
    exchange(&mut t);
    iterated(&mut t);
    negatives(&mut t);
    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}

fn single_vectors(t: &mut Tally) {
    for (index, (scalar, point, want)) in X25519.iter().enumerate() {
        match curve25519::shared(&key_of(scalar), &key_of(point)) {
            Ok(got) => t.is(&format!("RFC 7748 5.2: vector {}", index + 1), &hex(&got), want),
            Err(e) => t.yes(&format!("RFC 7748 5.2: vector {}", index + 1), false, &e.to_string()),
        }
    }
}

fn exchange(t: &mut Tally) {
    let (a, public_a, b, public_b, want) = EXCHANGE;
    t.is(
        "RFC 7748 6.1: Alice's public key",
        &hex(&curve25519::public(&key_of(a))),
        public_a,
    );
    t.is(
        "RFC 7748 6.1: Bob's public key",
        &hex(&curve25519::public(&key_of(b))),
        public_b,
    );
    match curve25519::shared(&key_of(a), &key_of(public_b)) {
        Ok(got) => t.is("RFC 7748 6.1: the secret Alice computes", &hex(&got), want),
        Err(e) => t.yes("RFC 7748 6.1: the secret Alice computes", false, &e.to_string()),
    }
    match curve25519::shared(&key_of(b), &key_of(public_a)) {
        Ok(got) => t.is("RFC 7748 6.1: the secret Bob computes", &hex(&got), want),
        Err(e) => t.yes("RFC 7748 6.1: the secret Bob computes", false, &e.to_string()),
    }
}

fn iterated(t: &mut Tally) {
    let mut k = key_of(BASE_POINT);
    let mut u = key_of(BASE_POINT);
    for round in 1..=1000 {
        let next = match curve25519::shared(&k, &u) {
            Ok(v) => v,
            Err(e) => {
                t.yes("RFC 7748 5.2: the iterated test", false, &e.to_string());
                return;
            }
        };
        u = k;
        k = next;
        if round == 1 {
            t.is("RFC 7748 5.2: after one iteration", &hex(&k), ITERATED_ONE);
        }
    }
    t.is(
        "RFC 7748 5.2: after 1,000 iterations",
        &hex(&k),
        ITERATED_THOUSAND,
    );
    println!("     (the document's millionth iteration {} is not run here)", &ITERATED_MILLION[..16]);
}

fn negatives(t: &mut Tally) {
    // Alice's private key from 6.1: a real scalar, used against bad points.
    let scalar = key_of(EXCHANGE.0);
    let bad = [
        ("a small-order point (u = 0)", ZERO_U),
        ("the same point written the long way round (u = p + 1)", NONCANONICAL_ONE_U),
    ];
    for (name, point) in bad {
        match curve25519::shared(&scalar, &key_of(point)) {
            Ok(got) => t.yes(
                &format!("{name} is refused"),
                false,
                &format!("it produced the secret {}", hex(&got)),
            ),
            Err(e) => {
                let said = e.to_string();
                t.yes(
                    &format!("{name} is refused by name"),
                    said.contains("all zero"),
                    &format!("the refusal did not say why: {said}"),
                );
            }
        }
    }
    t.yes(
        "the same scalar against the base point still produces a secret",
        curve25519::shared(&scalar, &key_of(BASE_POINT)).is_ok(),
        "a good point was refused, so the refusal is not about the output",
    );
}
