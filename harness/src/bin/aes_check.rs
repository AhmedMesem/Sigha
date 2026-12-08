//! AES-128 and AES-128-GCM against the published vectors.
//!
//! The block cipher is checked against FIPS-197's own examples (Appendix B and
//! C.1) and its S-box against the first row the document prints. GCM is checked
//! against NIST SP 800-38D's test cases 2, 3 and 4: an empty message, one block,
//! and a message with additional data whose length is not a block.
//!
//! These are the numbers a real server cannot give you. A wrong GHASH agrees with
//! itself, and a record sealed and opened by the same wrong code reads back fine;
//! the only thing that catches it is a value somebody else computed.

use sigha_net::crypto::{aes, gcm};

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

fn hex(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    let mut at = 0;
    while at + 1 < bytes.len() {
        let pair = std::str::from_utf8(&bytes[at..at + 2]).unwrap_or("00");
        out.push(u8::from_str_radix(pair, 16).unwrap_or(0));
        at += 2;
    }
    out
}

fn shown(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn main() {
    let mut t = Tally::new();

    // FIPS-197 Appendix B: one block, one key.
    let key: [u8; 16] = hex("2b7e151628aed2a6abf7158809cf4f3c").try_into().unwrap_or([0u8; 16]);
    let block: [u8; 16] = hex("3243f6a8885a308d313198a2e0370734").try_into().unwrap_or([0u8; 16]);
    let out = aes::Aes128::new(&key).encrypt(&block);
    t.is("FIPS-197 Appendix B", &shown(&out), "3925841d02dc09fbdc118597196a0b32");

    // FIPS-197 Appendix C.1: the same example with a different key and block.
    let key: [u8; 16] = hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap_or([0u8; 16]);
    let block: [u8; 16] = hex("00112233445566778899aabbccddeeff").try_into().unwrap_or([0u8; 16]);
    let out = aes::Aes128::new(&key).encrypt(&block);
    t.is("FIPS-197 Appendix C.1", &shown(&out), "69c4e0d86a7b0430d8cdb78070b4c55a");

    // The S-box's first row, as FIPS-197 §5.1.1 prints it. A computed S-box that
    // is wrong anywhere is a cipher that is wrong everywhere, and this is the row
    // the document shows.
    let row: Vec<u8> = (0u8..16).map(aes::sbox).collect();
    t.is("the S-box's first row is FIPS-197's", &shown(&row), "637c777bf26b6fc53001672bfed7ab76");

    // NIST SP 800-38D, test case 2: an empty message with an empty iv of zeros.
    let zero_key = [0u8; 16];
    let zero_iv = [0u8; 12];
    match gcm::seal(&zero_key, &zero_iv, &[], &[]) {
        Ok(sealed) => t.is("SP 800-38D test case 2, the tag", &shown(&sealed), "58e2fccefa7e3061367f1d57a4e7455a"),
        Err(e) => t.yes("SP 800-38D test case 2, the tag", false, &format!("{}", e)),
    }

    // Test case 3: one block of zeros.
    match gcm::seal(&zero_key, &zero_iv, &[], &[0u8; 16]) {
        Ok(sealed) => {
            let (ciphertext, tag) = sealed.split_at(16);
            t.is("SP 800-38D test case 3, the ciphertext", &shown(ciphertext), "0388dace60b6a392f328c2b971b2fe78");
            t.is("SP 800-38D test case 3, the tag", &shown(tag), "ab6e47d42cec13bdf53a67b21257bddf");
        }
        Err(e) => t.yes("SP 800-38D test case 3", false, &format!("{}", e)),
    }

    // Test case 4: sixty bytes of message, twenty of additional data.
    let key: [u8; 16] = hex("feffe9928665731c6d6a8f9467308308").try_into().unwrap_or([0u8; 16]);
    let iv: [u8; 12] = hex("cafebabefacedbaddecaf888").try_into().unwrap_or([0u8; 12]);
    let plaintext = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
    let aad = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
    match gcm::seal(&key, &iv, &aad, &plaintext) {
        Ok(sealed) => {
            let (ciphertext, tag) = sealed.split_at(plaintext.len());
            t.is(
                "SP 800-38D test case 4, the ciphertext",
                &shown(ciphertext),
                "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091",
            );
            t.is("SP 800-38D test case 4, the tag", &shown(tag), "5bc94fbc3221a5db94fae95ae7121a47");
        }
        Err(e) => t.yes("SP 800-38D test case 4", false, &format!("{}", e)),
    }

    // And the round trip, with the negative that a changed byte is refused.
    let sealed = gcm::seal(&key, &iv, &aad, &plaintext).unwrap_or_default();
    match gcm::open(&key, &iv, &aad, &sealed) {
        Ok(got) => t.yes("a message opens with the key that sealed it", got == plaintext, "the plaintext differs"),
        Err(e) => t.yes("a message opens with the key that sealed it", false, &format!("{}", e)),
    }
    let mut tampered = sealed.clone();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0x01;
    }
    t.yes("a changed tag byte is refused", gcm::open(&key, &iv, &aad, &tampered).is_err(), "it opened");
    let mut other_aad = aad.clone();
    other_aad.push(0);
    t.yes("a changed additional data is refused", gcm::open(&key, &iv, &other_aad, &sealed).is_err(), "it opened");

    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}
