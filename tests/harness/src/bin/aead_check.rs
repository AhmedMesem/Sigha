//! Development harness: ChaCha20, Poly1305, and the AEAD the two make together,
//! against the vectors RFC 8439 publishes whole.
//!
//! Not part of the app. The hex below is the RFC's own, lifted out of the text
//! by a script and recomputed independently with a short python implementation
//! of the same three constructions before it was written here, so a wrong
//! constant would have failed there rather than passing here. That python is a
//! measuring instrument outside the tree, never a dependency of it.
//!
//! Every group carries negatives, and one of them is the point of the whole
//! file: the AEAD must refuse a message whose tag is one bit wrong, and the
//! check says so after showing that the tag it computed is still the published
//! one, which is what proves the comparison is what fails rather than something
//! earlier.
//!
//!   cargo run -p harness --bin aead_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::{aead, chacha, poly1305};

// RFC 8439 vectors, lifted from the RFC text and recomputed independently.
// rfc8439.txt sha256 25bef70fbf7a07ff45c2fe4cb7c6ce954eac687413d8610603268b4e4415324c

// Section 2.3.2: the block function. (key, nonce, counter, the 64 bytes out)
const CHACHA_BLOCK: (&str, &str, u32, &str) = (
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    "000000090000004a00000000",
    1,
    "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e",
);

// Section 2.4.2: the keystream, which is block 1 and block 2 in order, cut
// to the length of the plaintext.
const CHACHA_KEYSTREAM: (&str, &str, &str) = (
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    "000000000000004a00000000",
    "224f51f3401bd9e12fde276fb8631ded8c131f823d2c06e27e4fcaec9ef3cf788a3b0aa372600a92b57974cded2b9334794cba40c63e34cdea212c4cf07d41b769a6749f3f630f4122cafe28ec4dc47e26d4346d70b98c73f3e9c53ac40c5945398b6eda1a832c89c167eacd901d7e2bf363",
);

// Section 2.4.2: the cipher. (key, nonce, counter, plaintext, ciphertext)
const CHACHA_CIPHER: (&str, &str, u32, &str, &str) = (
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    "000000000000004a00000000",
    1,
    "4c616469657320616e642047656e746c656d656e206f662074686520636c617373206f66202739393a204966204920636f756c64206f6666657220796f75206f6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73637265656e20776f756c642062652069742e",
    "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8eedf2785e42874d",
);

// Section 2.5.2: Poly1305 on its own. (key, message, tag)
const POLY1305_TAG: (&str, &str, &str) = (
    "85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b",
    "43727970746f6772617068696320466f72756d2052657365617263682047726f7570",
    "a8061dc1305136c6c22b8baf0c0127a9",
);

// Section 2.6.2: the one-time key, the first 32 bytes of block 0.
const POLY1305_OTK: (&str, &str, &str) = (
    "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
    "000000000001020304050607",
    "8ad5a08b905f81cc815040274ab29471a833b637e3fd0da508dbb8e2fdd1a646",
);

// Section 2.8.2: the whole AEAD construction.
struct Aead {
    key: &'static str,
    nonce: &'static str,
    aad: &'static str,
    plaintext: &'static str,
    ciphertext: &'static str,
    tag: &'static str,
}

const AEAD: Aead = Aead {
    key: "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
    nonce: "070000004041424344454647",
    aad: "50515253c0c1c2c3c4c5c6c7",
    plaintext: "4c616469657320616e642047656e746c656d656e206f662074686520636c617373206f66202739393a204966204920636f756c64206f6666657220796f75206f6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73637265656e20776f756c642062652069742e",
    ciphertext: "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116",
    tag: "1ae10b594f09e26a7e902ecbd0600691",
};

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

fn key_of(hexed: &str) -> [u8; chacha::KEY] {
    let mut key = [0u8; chacha::KEY];
    if let Some(first) = unhex(hexed).get(..chacha::KEY) {
        key.copy_from_slice(first);
    }
    key
}

fn nonce_of(hexed: &str) -> [u8; chacha::NONCE] {
    let mut nonce = [0u8; chacha::NONCE];
    if let Some(first) = unhex(hexed).get(..chacha::NONCE) {
        nonce.copy_from_slice(first);
    }
    nonce
}

fn flip_last(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if let Some(last) = out.last_mut() {
        *last ^= 1;
    }
    out
}

fn main() {
    assert!(false, "DIAGNOSTIC: if this binary was built from this commit, harness-checks must fail");

    let mut t = Tally::new();
    chacha_checks(&mut t);
    poly_checks(&mut t);
    aead_checks(&mut t);
    aead_negatives(&mut t);
    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}

fn chacha_checks(t: &mut Tally) {
    let (key, nonce, counter, want) = CHACHA_BLOCK;
    let key = key_of(key);
    let nonce = nonce_of(nonce);
    t.is(
        "RFC 8439 2.3.2: the block function",
        &hex(&chacha::block(&key, counter, &nonce)),
        want,
    );

    let (key, nonce, want) = CHACHA_KEYSTREAM;
    let key = key_of(key);
    let nonce = nonce_of(nonce);
    let mut stream = Vec::new();
    stream.extend_from_slice(&chacha::block(&key, 1, &nonce));
    stream.extend_from_slice(&chacha::block(&key, 2, &nonce));
    let cut = want.len() / 2;
    t.is(
        "RFC 8439 2.4.2: the keystream is block one and block two",
        &hex(stream.get(..cut).unwrap_or_default()),
        want,
    );

    let (key, nonce, counter, plaintext, want) = CHACHA_CIPHER;
    let key = key_of(key);
    let nonce = nonce_of(nonce);
    let mut data = unhex(plaintext);
    chacha::xor(&key, counter, &nonce, &mut data);
    t.is("RFC 8439 2.4.2: the cipher", &hex(&data), want);
    chacha::xor(&key, counter, &nonce, &mut data);
    t.is(
        "RFC 8439 2.4.2: the cipher run twice gives the plaintext back",
        &hex(&data),
        plaintext,
    );
}

fn poly_checks(t: &mut Tally) {
    let (key, message, want) = POLY1305_TAG;
    let key = key_of(key);
    let message = unhex(message);
    let tag = poly1305::tag(&key, &message);
    t.is("RFC 8439 2.5.2: the tag", &hex(&tag), want);
    t.yes(
        "RFC 8439 2.5.2: the tag verifies",
        poly1305::verify(&key, &message, &tag),
        "the tag it just computed did not verify",
    );
    // The comparison is what has to fail here: the tag below is the published
    // one, so the only thing that changed is the byte handed to the comparison.
    t.is(
        "RFC 8439 2.5.2: the tag is still the published one",
        &hex(&poly1305::tag(&key, &message)),
        want,
    );
    t.yes(
        "a tag one bit wrong does not verify, and it is the comparison that fails",
        !poly1305::verify(&key, &message, &flip_last(&tag)),
        "a tag with its last bit flipped verified",
    );

    let (key, nonce, want) = POLY1305_OTK;
    let block = chacha::block(&key_of(key), 0, &nonce_of(nonce));
    t.is(
        "RFC 8439 2.6.2: the one-time key is the front of block zero",
        &hex(block.get(..32).unwrap_or_default()),
        want,
    );
}

fn aead_checks(t: &mut Tally) {
    let key = key_of(AEAD.key);
    let nonce = nonce_of(AEAD.nonce);
    let aad = unhex(AEAD.aad);
    let plaintext = unhex(AEAD.plaintext);
    let sealed = match aead::seal(&key, &nonce, &aad, &plaintext) {
        Ok(s) => s,
        Err(e) => {
            t.yes("RFC 8439 2.8.2: seal", false, &e.to_string());
            return;
        }
    };
    let split = sealed.len().saturating_sub(poly1305::TAG);
    let (ciphertext, tag) = sealed.split_at(split);
    t.is("RFC 8439 2.8.2: the ciphertext", &hex(ciphertext), AEAD.ciphertext);
    t.is("RFC 8439 2.8.2: the tag", &hex(tag), AEAD.tag);
    t.is(
        "RFC 8439 2.8.2: the sealed bytes are the ciphertext then the tag",
        &hex(&sealed),
        &format!("{}{}", AEAD.ciphertext, AEAD.tag),
    );
    match aead::open(&key, &nonce, &aad, &sealed) {
        Ok(opened) => t.is("RFC 8439 2.8.2: open gives the plaintext", &hex(&opened), AEAD.plaintext),
        Err(e) => t.yes("RFC 8439 2.8.2: open gives the plaintext", false, &e.to_string()),
    }

    // The empty message is still a message: sixteen bytes of tag and nothing
    // else, and it opens to nothing.
    match aead::seal(&key, &nonce, &aad, &[]) {
        Ok(only_tag) => {
            t.is(
                "an empty plaintext seals to a tag alone",
                &only_tag.len().to_string(),
                &poly1305::TAG.to_string(),
            );
            match aead::open(&key, &nonce, &aad, &only_tag) {
                Ok(opened) => t.yes(
                    "an empty plaintext opens to nothing",
                    opened.is_empty(),
                    "it opened to bytes",
                ),
                Err(e) => t.yes("an empty plaintext opens to nothing", false, &e.to_string()),
            }
        }
        Err(e) => t.yes("an empty plaintext seals to a tag alone", false, &e.to_string()),
    }
}

fn aead_negatives(t: &mut Tally) {
    let key = key_of(AEAD.key);
    let nonce = nonce_of(AEAD.nonce);
    let aad = unhex(AEAD.aad);
    let plaintext = unhex(AEAD.plaintext);
    let sealed = match aead::seal(&key, &nonce, &aad, &plaintext) {
        Ok(s) => s,
        Err(e) => {
            t.yes("the negatives have something to attack", false, &e.to_string());
            return;
        }
    };

    // The tag one bit wrong, with everything else untouched: the ciphertext,
    // the key, the nonce and the additional data are the ones that sealed, so
    // the tag the construction computes is unchanged and the comparison is the
    // only thing that can fail.
    match aead::open(&key, &nonce, &aad, &flip_last(&sealed)) {
        Ok(_) => t.yes(
            "a sealed message with one bit flipped in the tag is refused",
            false,
            "it opened",
        ),
        Err(e) => {
            let said = e.to_string();
            t.yes(
                "a sealed message with one bit flipped in the tag is refused",
                said.contains("tag does not match"),
                &format!("the refusal did not name the tag: {said}"),
            );
        }
    }
    // And the same bytes minus the flip still open, which is what shows the
    // failure above came from the comparison.
    t.yes(
        "the same bytes without the flip still open",
        aead::open(&key, &nonce, &aad, &sealed).is_ok(),
        "the untouched sealed message stopped opening",
    );

    let mut tampered = sealed.clone();
    if let Some(first) = tampered.first_mut() {
        *first ^= 1;
    }
    t.yes(
        "one bit flipped in the ciphertext is refused",
        aead::open(&key, &nonce, &aad, &tampered).is_err(),
        "a tampered ciphertext opened",
    );

    t.yes(
        "other additional data is refused",
        aead::open(&key, &nonce, b"PQRS\xc0\xc1\xc2\xc3\xc4\xc5\xc6\xc8", &sealed).is_err(),
        "the tag verified with different additional data",
    );

    let other = nonce_of("070000004041424344454648");
    t.yes(
        "another nonce is refused",
        aead::open(&key, &other, &aad, &sealed).is_err(),
        "the tag verified under another nonce",
    );

    let short = sealed.get(..poly1305::TAG - 1).unwrap_or_default();
    match aead::open(&key, &nonce, &aad, short) {
        Ok(_) => t.yes("a message shorter than its tag is refused", false, "it opened"),
        Err(e) => {
            let said = e.to_string();
            t.yes(
                "a message shorter than its tag is refused by name",
                said.contains("shorter than"),
                &format!("the refusal did not say why: {said}"),
            );
        }
    }
}
