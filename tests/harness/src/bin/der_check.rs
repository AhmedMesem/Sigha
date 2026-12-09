//! Development harness: the DER reader against X.690's rules, and against a real
//! certificate it did not produce.
//!
//! Not part of the app. The certificate below came out of the openssl binary on
//! this machine, which is a measuring instrument outside the tree and nothing
//! more: it produces the bytes the reader is tested on and none of it ships. The
//! element tree the reader is expected to walk to was produced by a short python
//! walker written from X.690 by hand, sharing no code with the reader it checks,
//! and the two agree element for element, all 66 of them, at the same offsets
//! with the same lengths. That is the discipline the RFC vectors get: the
//! expected answer comes from somewhere other than the code under test.
//!
//! The two negatives at the front are the ones a signature depends on. A length
//! that claims more bytes than the buffer holds must be refused where it is read
//! rather than read as the bytes that happen to be there, and a length that
//! claims fewer, leaving a second object behind it, must be refused rather than
//! read as one object, at the top and inside every element whose content is
//! meant to be one thing. Everything else here is the same problem in smaller
//! pieces: spellings DER does not allow, because a second spelling of an object
//! is a second set of bytes that no signature covers.
//!
//!   cargo run -p harness --bin der_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::der::{self, Class, Error, Tag, universal};

/// The certificate, as openssl wrote it:
///
///   openssl req -x509 -newkey rsa:2048 -nodes -keyout k.pem -out c.pem \
///     -days 3650 -subj "/C=EG/ST=Cairo/O=Sigha Test/CN=der.example" -sha256
///   openssl x509 -in c.pem -outform DER -out c.der
///
/// 885 bytes, sha256 c06698468726aa5630d48b10849041624008421d1e14b2e4fe6a75564d6ff9de
const CERT_HEX: &str = concat!(
    "3082037130820259a00302010202140b93a01c5bf6e1ebba67f4273b93187354aa2c3c300d06092a864886f70d01010b",
    "05003048310b3009060355040613024547310e300c06035504080c05436169726f31133011060355040a0c0a53696768",
    "6120546573743114301206035504030c0b6465722e6578616d706c65301e170d3236313230383036313331385a170d33",
    "36313230353036313331385a3048310b3009060355040613024547310e300c06035504080c05436169726f3113301106",
    "0355040a0c0a536967686120546573743114301206035504030c0b6465722e6578616d706c6530820122300d06092a86",
    "4886f70d01010105000382010f003082010a0282010100d18346ba4eebb9e44d71237c8703a7a54e054a0c13b5d88a67",
    "4a0a8a318130016ea0a382eb1edc3400551d8a696c1c40fb230db50b9292a815e657fcae111ba2fdcf3b89aa07f69a98",
    "d4deeaa0f187e6999b0a68315bc40161a01b3b0f59decf6da25dbbd7cbc115aee5a3b03a410ea53cf8344102991ebe64",
    "888411a9b65e8b9035bb3489eba72ec3975d5dab0156cf7fbdf370d16bd361031a9aaed2bd05c81aa03da2c9415e076f",
    "1037ecca856bd234a4aed8c56cfe54290c1ed34c99ecf2510b0663cb2614de9e3e8368f5f8c6cd624d24cd70be49065a",
    "685a510b769aa8fb57693e011b7226c2617a92211608c778f6e847034458f504d8ad8eca93f8230203010001a3533051",
    "301d0603551d0e041604149dbce9750eb51c6d139be3a760636501aea67e3f301f0603551d230418301680149dbce975",
    "0eb51c6d139be3a760636501aea67e3f300f0603551d130101ff040530030101ff300d06092a864886f70d01010b0500",
    "038201010079ef35156c3b7f5272e7b861dfa61a336906f1f4832358b84610c80fa08bba39e74e939116e8e46f421a45",
    "cd1f369840ace80274ad53db3833ec0aa4c24832917011fe4d717c4b63aeed4149c25dad69022a28da66ccdcba62c988",
    "72dc0f81044673e7a27fe84a09e47db9eed4c1e78a63e0fe2fd9f3ed9b3d25bf7e28104625781c992a300392a8a88204",
    "a4d045bc49faac927e3d0ca5092f333cba83165510d8433e1a0f6dc062be775f3b0675a168d129541ea752df53a4ed56",
    "d08dc42619097c055d3ab80f2f1e80e99ab4a7a1fa07beb640d4f4a94a2ffe2d90937dd2a321d8ac5c99ba622dad5bdf",
    "44ba2d045ed545cc68e540dff435c11ecded877ebc",
);

/// One line per element: depth, offset, header length, class, constructed, tag
/// number, content length. From the python walker, not from this reader.
const CERT_TREE: &str = concat!(
    "0 0 4 0 1 16 881\n",
    "1 4 4 0 1 16 601\n",
    "2 8 2 2 1 0 3\n",
    "3 10 2 0 0 2 1\n",
    "2 13 2 0 0 2 20\n",
    "2 35 2 0 1 16 13\n",
    "3 37 2 0 0 6 9\n",
    "3 48 2 0 0 5 0\n",
    "2 50 2 0 1 16 72\n",
    "3 52 2 0 1 17 11\n",
    "4 54 2 0 1 16 9\n",
    "5 56 2 0 0 6 3\n",
    "5 61 2 0 0 19 2\n",
    "3 65 2 0 1 17 14\n",
    "4 67 2 0 1 16 12\n",
    "5 69 2 0 0 6 3\n",
    "5 74 2 0 0 12 5\n",
    "3 81 2 0 1 17 19\n",
    "4 83 2 0 1 16 17\n",
    "5 85 2 0 0 6 3\n",
    "5 90 2 0 0 12 10\n",
    "3 102 2 0 1 17 20\n",
    "4 104 2 0 1 16 18\n",
    "5 106 2 0 0 6 3\n",
    "5 111 2 0 0 12 11\n",
    "2 124 2 0 1 16 30\n",
    "3 126 2 0 0 23 13\n",
    "3 141 2 0 0 23 13\n",
    "2 156 2 0 1 16 72\n",
    "3 158 2 0 1 17 11\n",
    "4 160 2 0 1 16 9\n",
    "5 162 2 0 0 6 3\n",
    "5 167 2 0 0 19 2\n",
    "3 171 2 0 1 17 14\n",
    "4 173 2 0 1 16 12\n",
    "5 175 2 0 0 6 3\n",
    "5 180 2 0 0 12 5\n",
    "3 187 2 0 1 17 19\n",
    "4 189 2 0 1 16 17\n",
    "5 191 2 0 0 6 3\n",
    "5 196 2 0 0 12 10\n",
    "3 208 2 0 1 17 20\n",
    "4 210 2 0 1 16 18\n",
    "5 212 2 0 0 6 3\n",
    "5 217 2 0 0 12 11\n",
    "2 230 4 0 1 16 290\n",
    "3 234 2 0 1 16 13\n",
    "4 236 2 0 0 6 9\n",
    "4 247 2 0 0 5 0\n",
    "3 249 4 0 0 3 271\n",
    "2 524 2 2 1 3 83\n",
    "3 526 2 0 1 16 81\n",
    "4 528 2 0 1 16 29\n",
    "5 530 2 0 0 6 3\n",
    "5 535 2 0 0 4 22\n",
    "4 559 2 0 1 16 31\n",
    "5 561 2 0 0 6 3\n",
    "5 566 2 0 0 4 24\n",
    "4 592 2 0 1 16 15\n",
    "5 594 2 0 0 6 3\n",
    "5 599 2 0 0 1 1\n",
    "5 602 2 0 0 4 5\n",
    "1 609 2 0 1 16 13\n",
    "2 611 2 0 0 6 9\n",
    "2 622 2 0 0 5 0\n",
    "1 624 4 0 0 3 257\n",
);

// Seconds since 1970 for the instants below, computed outside the tree.
const T_UTCTIME: i64 = 1796710398; // 2026-12-08T06:13:18Z
const T_1950: i64 = -631152000; // 1950-01-01T00:00:00Z, the UTCTime pivot
const T_2050: i64 = 2524608000; // 2050-01-01T00:00:00Z, a GeneralizedTime
const T_NOT_BEFORE: i64 = 1796710398; // 2026-12-08T06:13:18Z
const T_NOT_AFTER: i64 = 2112070398; // 2036-12-05T06:13:18Z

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

    fn eq<T: PartialEq + std::fmt::Debug>(&mut self, name: &str, got: T, want: T) {
        self.checks += 1;
        if got == want {
            println!("ok   {}", name);
        } else {
            self.failed += 1;
            println!("FAIL {}: got {:?}, wanted {:?}", name, got, want);
        }
    }

    /// The reader must refuse, and refuse for this reason. A refusal is only
    /// worth having if it is the refusal that was asked for: a check that only
    /// asks whether something errored passes on a reader that errors for the
    /// wrong reason, which is a reader that is wrong in a different way.
    fn refuses<T>(&mut self, name: &str, got: Result<T, Error>, want: &dyn Fn(&Error) -> bool) {
        self.checks += 1;
        match got {
            Ok(_) => {
                self.failed += 1;
                println!("FAIL {}: accepted, and it had to be refused", name);
            }
            Err(e) => {
                if want(&e) {
                    println!("ok   {} ({})", name, e);
                } else {
                    self.failed += 1;
                    println!("FAIL {}: refused for the wrong reason: {}", name, e);
                }
            }
        }
    }
}

fn hex(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0);
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0);
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    out
}

/// A time element built from its content, so a wrong length in a hand written
/// hex string cannot pass as a wrong time.
fn timed(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut v = vec![tag, content.len() as u8];
    v.extend_from_slice(content);
    v
}

/// One line per element, depth first, at absolute offsets.
fn walk(r: &mut der::Reader<'_>, depth: usize, out: &mut String) {
    while !r.done() {
        let tlv = match r.read() {
            Ok(t) => t,
            Err(_) => return,
        };
        let class = match tlv.tag.class {
            Class::Universal => 0,
            Class::Application => 1,
            Class::Context => 2,
            Class::Private => 3,
        };
        out.push_str(&format!(
            "{} {} {} {} {} {} {}\n",
            depth,
            tlv.at,
            tlv.header,
            class,
            if tlv.tag.constructed { 1 } else { 0 },
            tlv.tag.number,
            tlv.body.len()
        ));
        if tlv.tag.constructed {
            let mut inner = tlv.content();
            walk(&mut inner, depth + 1, out);
        }
    }
}

fn is_length(e: &Error) -> bool {
    matches!(e, Error::Length { .. })
}

fn is_structure(e: &Error) -> bool {
    matches!(e, Error::Structure { .. })
}

fn is_tag(e: &Error) -> bool {
    matches!(e, Error::Tag { .. })
}

fn is_truncated(e: &Error) -> bool {
    matches!(e, Error::Truncated { .. })
}

fn main() {
    let mut r = Report::new();

    // X.690 §8.1.3: the short form carries 0 to 127, the long form everything
    // above it, and the first byte of the long form says how many bytes follow.
    let mut short = vec![0x04, 0x7f];
    short.extend(std::iter::repeat(0x41).take(127));
    match der::single(&short) {
        Ok(t) => {
            r.eq("the short form carries 127 bytes", t.body.len(), 127);
            r.eq("and its header is two bytes", t.header, 2);
        }
        Err(e) => r.ok(&format!("the short form carries 127 bytes ({})", e), false),
    }

    let mut l128 = vec![0x04, 0x81, 0x80];
    l128.extend(std::iter::repeat(0x41).take(128));
    match der::single(&l128) {
        Ok(t) => {
            r.eq("the long form starts at 128, in one byte", t.body.len(), 128);
            r.eq("and its header is three bytes", t.header, 3);
        }
        Err(e) => r.ok(&format!("the long form starts at 128 ({})", e), false),
    }

    let mut l256 = vec![0x04, 0x82, 0x01, 0x00];
    l256.extend(std::iter::repeat(0x41).take(256));
    match der::single(&l256) {
        Ok(t) => {
            r.eq("two length bytes carry 256", t.body.len(), 256);
            r.eq("and its header is four bytes", t.header, 4);
        }
        Err(e) => r.ok(&format!("two length bytes carry 256 ({})", e), false),
    }

    let mut l65536 = vec![0x04, 0x83, 0x01, 0x00, 0x00];
    l65536.extend(std::iter::repeat(0x41).take(65536));
    match der::single(&l65536) {
        Ok(t) => {
            r.eq("three length bytes carry 65536, with zero bytes inside the count", t.body.len(), 65536);
            r.eq("and its header is five bytes", t.header, 5);
        }
        Err(e) => r.ok(&format!("three length bytes carry 65536 ({})", e), false),
    }

    // A sequence of one integer, which is the shape a certificate is.
    let seq = hex("3003020105");
    match der::single(&seq) {
        Ok(t) => {
            let mut inner = t.content();
            let value = inner.read_tag(Tag::universal(universal::INTEGER)).and_then(|i| der::integer_u64(&i));
            r.eq("a sequence of one integer reads as 5", value.unwrap_or(999), 5);
            r.ok("and its content ends where its length said", inner.finish().is_ok());
        }
        Err(e) => r.ok(&format!("a sequence of one integer ({})", e), false),
    }

    // The two negatives the certificate reader rests on.

    // More than the buffer holds: a four byte header and ten content bytes, and
    // a length that says 256. A reader that took the ten would be reporting an
    // object the length does not describe.
    let mut over = vec![0x04, 0x82, 0x01, 0x00];
    over.extend(std::iter::repeat(0x41).take(10));
    r.refuses("a length past the end of the buffer is refused", der::single(&over), &|e| {
        matches!(e, Error::Truncated { at: 4, wanted: 256, left: 10 })
    });

    // Fewer than the encoding holds: one object and a second behind it. This is
    // the one that lets a signature cover one span while the parser reports
    // another, so the top level refuses rather than returning the first.
    let behind = hex("040141040142");
    r.refuses("a length that leaves a second object behind is refused at the top", der::single(&behind), &|e| {
        matches!(e, Error::Structure { at: 3, .. })
    });

    // The same, one level down: a sequence whose content holds an integer and
    // then a second element, where the field says there is one.
    let inner_behind = hex("3006020105040141");
    match der::single(&inner_behind) {
        Ok(t) => {
            let mut inner = t.content();
            let read = inner.read_tag(Tag::universal(universal::INTEGER)).is_ok();
            r.ok(
                "a sequence whose content holds one integer and then a stray element is refused",
                read && inner.finish().is_err(),
            );
        }
        Err(e) => r.ok(&format!("a sequence with a stray element ({})", e), false),
    }

    // Spellings DER forbids. Each one is a second byte string for one object.
    r.refuses("indefinite length is refused", der::single(&hex("30800201050000")), &is_length);

    let mut long_short = vec![0x04, 0x81, 0x7f];
    long_short.extend(std::iter::repeat(0x41).take(127));
    r.refuses(
        "a length in the long form that the short form carries is refused",
        der::single(&long_short),
        &is_length,
    );

    let mut lead_zero = vec![0x04, 0x82, 0x00, 0x80];
    lead_zero.extend(std::iter::repeat(0x41).take(128));
    r.refuses("a length with a leading zero byte is refused", der::single(&lead_zero), &is_length);
    r.refuses(
        "a length written in more than four bytes is refused",
        der::single(&hex("04850100000000")),
        &is_length,
    );
    r.refuses("a header with no length byte is refused", der::single(&hex("30")), &is_truncated);
    r.refuses("a length that ends inside its own bytes is refused", der::single(&hex("048201")), &is_truncated);
    r.refuses("a tag number starting with 0x80 is refused", der::single(&hex("1f800100")), &is_tag);
    r.refuses(
        "a tag number in the long form that the short form carries is refused",
        der::single(&hex("1f1000")),
        &is_tag,
    );

    match der::single(&hex("1f810000")) {
        Ok(t) => r.eq("a high tag number that DER allows reads as 128", t.tag.number, 128),
        Err(e) => r.ok(&format!("a high tag number that DER allows ({})", e), false),
    }

    // Values. X.690 §8.3: an integer is minimal, so the pad byte is there only
    // when the sign needs it.
    let int_pad = hex("02020005");
    r.refuses(
        "an integer with a leading 0x00 the sign does not need is refused",
        der::single(&int_pad).and_then(|t| der::integer(&t)),
        &is_structure,
    );
    let int_pad_neg = hex("0202ff80");
    r.refuses(
        "an integer with a leading 0xff the sign does not need is refused",
        der::single(&int_pad_neg).and_then(|t| der::integer(&t)),
        &is_structure,
    );
    let int_needs_pad = hex("02020080");
    match der::single(&int_needs_pad).and_then(|t| der::integer_u64(&t)) {
        Ok(v) => r.eq("an integer that needs its leading 0x00 reads as 128", v, 128),
        Err(e) => r.ok(&format!("an integer that needs its leading 0x00 ({})", e), false),
    }
    let int_empty = hex("0200");
    r.refuses(
        "an integer with no bytes is refused",
        der::single(&int_empty).and_then(|t| der::integer(&t)),
        &is_structure,
    );

    let bits_bad_count = hex("03020800");
    r.refuses(
        "a bit string with an unused count above seven is refused",
        der::single(&bits_bad_count).and_then(|t| der::bit_string(&t)),
        &is_structure,
    );
    let bits_not_zero = hex("03020101");
    r.refuses(
        "a bit string whose unused bits are not zero is refused",
        der::single(&bits_not_zero).and_then(|t| der::bit_string(&t)),
        &is_structure,
    );
    let bool_one = hex("010101");
    r.refuses("a boolean of 0x01 is refused", der::single(&bool_one).and_then(|t| der::boolean(&t)), &is_structure);
    let null_content = hex("050100");
    r.refuses("a NULL with content is refused", der::single(&null_content).and_then(|t| der::null(&t)), &is_structure);

    let oid_lead = hex("06028001");
    r.refuses(
        "an object identifier component starting with 0x80 is refused",
        der::single(&oid_lead).and_then(|t| der::object_id(&t)),
        &is_structure,
    );
    let oid_cut = hex("06022a86");
    r.refuses(
        "an object identifier that ends inside a component is refused",
        der::single(&oid_cut).and_then(|t| der::object_id(&t)),
        &is_structure,
    );

    // The tag has to be the one asked for: a constructed SEQUENCE is not an
    // INTEGER, and neither is a primitive one.
    let int_ok = hex("020105");
    match der::single(&int_ok) {
        Ok(t) => r.refuses(
            "a tag that is not the one asked for is refused",
            t.expect(Tag::constructed(universal::SEQUENCE)),
            &is_structure,
        ),
        Err(e) => r.ok(&format!("a tag that is not the one asked for ({})", e), false),
    }

    // Object identifiers, X.690 §8.19: the first two components share a byte.
    let sha256_rsa = hex("06092a864886f70d01010b");
    match der::single(&sha256_rsa).and_then(|t| der::object_id(&t)) {
        Ok(parts) => r.eq("1.2.840.113549.1.1.11 parses", der::object_id_text(&parts), "1.2.840.113549.1.1.11".to_string()),
        Err(e) => r.ok(&format!("1.2.840.113549.1.1.11 parses ({})", e), false),
    }
    let common_name = hex("0603550403");
    match der::single(&common_name).and_then(|t| der::object_id(&t)) {
        Ok(parts) => r.eq("2.5.4.3 parses", der::object_id_text(&parts), "2.5.4.3".to_string()),
        Err(e) => r.ok(&format!("2.5.4.3 parses ({})", e), false),
    }
    let long_first = hex("0603883703");
    match der::single(&long_first).and_then(|t| der::object_id(&t)) {
        Ok(parts) => r.eq(
            "2.999.3 parses, with the first two components in one long byte",
            der::object_id_text(&parts),
            "2.999.3".to_string(),
        ),
        Err(e) => r.ok(&format!("2.999.3 parses ({})", e), false),
    }

    // Times. RFC 5280 §4.1.2.5 wants the Z form with seconds present, and
    // nothing else: an offset read as if it were Z moves a validity window.
    let t1 = timed(0x17, b"261208061318Z");
    match der::single(&t1).and_then(|t| der::time(&t)) {
        Ok(v) => r.eq("UTCTime 2026-12-08T06:13:18Z is the instant it says", v, T_UTCTIME),
        Err(e) => r.ok(&format!("UTCTime 2026-12-08T06:13:18Z ({})", e), false),
    }
    let t2 = timed(0x17, b"500101000000Z");
    match der::single(&t2).and_then(|t| der::time(&t)) {
        Ok(v) => r.eq("UTCTime 50 is 1950, not 2050", v, T_1950),
        Err(e) => r.ok(&format!("UTCTime 50 is 1950 ({})", e), false),
    }
    let t3 = timed(0x18, b"20500101000000Z");
    match der::single(&t3).and_then(|t| der::time(&t)) {
        Ok(v) => r.eq("GeneralizedTime 20500101000000Z is the instant it says", v, T_2050),
        Err(e) => r.ok(&format!("GeneralizedTime 20500101000000Z ({})", e), false),
    }
    let t4 = timed(0x17, b"261208061318");
    r.refuses("a UTCTime without the Z is refused", der::single(&t4).and_then(|t| der::time(&t)), &is_structure);
    let t5 = timed(0x17, b"261208061318+0200");
    r.refuses("a UTCTime with an offset is refused", der::single(&t5).and_then(|t| der::time(&t)), &is_structure);
    let t6 = timed(0x17, b"260231000000Z");
    r.refuses("the 31st of February is refused", der::single(&t6).and_then(|t| der::time(&t)), &is_structure);

    // The real file.
    let cert = hex(CERT_HEX);
    r.eq("the certificate is 885 bytes", cert.len(), 885);
    match der::single(&cert) {
        Ok(t) => {
            r.eq("the certificate is one SEQUENCE that fills the buffer", t.body.len(), 881);
            r.eq("with a four byte header", t.header, 4);

            let mut tree = String::new();
            let mut top = der::Reader::new(&cert);
            walk(&mut top, 0, &mut tree);
            r.eq(
                "the walk is the one the independent walker found",
                tree.trim_end().to_string(),
                CERT_TREE.trim_end().to_string(),
            );
            r.eq("and it is 66 elements", tree.trim_end().lines().count(), 66);

            let mut inner = t.content();
            let tbs = inner.read_tag(Tag::constructed(universal::SEQUENCE));
            let alg = inner.read_tag(Tag::constructed(universal::SEQUENCE));
            let sig = inner.read_tag(Tag::universal(universal::BIT_STRING));
            r.ok(
                "the certificate holds a tbs, an algorithm and a signature and nothing else",
                tbs.is_ok() && alg.is_ok() && sig.is_ok() && inner.finish().is_ok(),
            );

            if let (Ok(tbs), Ok(alg), Ok(sig)) = (tbs, alg, sig) {
                // The bytes a signature covers are the ones received. Nothing is
                // re-encoded, so the raw slice is what has to be checked.
                r.eq("the tbs is the bytes received, header and all", tbs.raw.len(), 605);
                r.eq("and starts with its own tag", tbs.raw.first().copied(), Some(0x30));
                r.ok("and is exactly the bytes at its offset in the certificate", tbs.raw == &cert[4..609]);

                let mut tbs_r = tbs.content();
                match tbs_r.read_tag(Tag::context(0, true)).map(|v| v.content().read_tag(Tag::universal(universal::INTEGER))) {
                    Ok(Ok(i)) => r.eq("the version field says v3", der::integer_u64(&i).unwrap_or(99) + 1, 3),
                    Ok(Err(e)) | Err(e) => r.ok(&format!("the version field says v3 ({})", e), false),
                }
                match tbs_r.read_tag(Tag::universal(universal::INTEGER)) {
                    Ok(serial) => r.eq(
                        "the serial number is the one openssl printed",
                        der::hex(serial.body),
                        "0b93a01c5bf6e1ebba67f4273b93187354aa2c3c".to_string(),
                    ),
                    Err(e) => r.ok(&format!("the serial number ({})", e), false),
                }
                match tbs_r
                    .read_tag(Tag::constructed(universal::SEQUENCE))
                    .and_then(|a| a.content().read_tag(Tag::universal(universal::OBJECT_ID)))
                    .and_then(|o| der::object_id(&o))
                {
                    Ok(parts) => r.eq(
                        "the tbs signature algorithm is sha256WithRSAEncryption",
                        der::object_id_text(&parts),
                        "1.2.840.113549.1.1.11".to_string(),
                    ),
                    Err(e) => r.ok(&format!("the tbs signature algorithm ({})", e), false),
                }

                match alg
                    .content()
                    .read_tag(Tag::universal(universal::OBJECT_ID))
                    .and_then(|o| der::object_id(&o))
                {
                    Ok(parts) => r.eq(
                        "the outer signature algorithm is sha256WithRSAEncryption",
                        der::object_id_text(&parts),
                        "1.2.840.113549.1.1.11".to_string(),
                    ),
                    Err(e) => r.ok(&format!("the outer signature algorithm ({})", e), false),
                }

                match der::bit_string(&sig) {
                    Ok((bits, unused)) => {
                        r.eq("the signature value is 256 bytes", bits.len(), 256);
                        r.eq("with no unused bits", unused, 0);
                    }
                    Err(e) => r.ok(&format!("the signature value ({})", e), false),
                }
            }
        }
        Err(e) => r.ok(&format!("the certificate is one SEQUENCE ({})", e), false),
    }

    // The validity window, read from the same bytes: the two instants the
    // certificate carries are the ones openssl wrote.
    match der::single(&cert) {
        Ok(t) => {
            let mut found = Vec::new();
            let mut stack: Vec<der::Tlv<'_>> = vec![t];
            let mut budget = 200;
            while let Some(node) = stack.pop() {
                if budget == 0 {
                    break;
                }
                budget -= 1;
                if node.tag == Tag::universal(universal::UTC_TIME) {
                    if let Ok(v) = der::time(&node) {
                        found.push(v);
                    }
                }
                if node.tag.constructed {
                    let mut inner = node.content();
                    while let Ok(child) = inner.read() {
                        stack.push(child);
                    }
                }
            }
            found.sort_unstable();
            r.eq("the certificate carries two times", found.len(), 2);
            r.eq("notBefore is the instant openssl wrote", found.first().copied().unwrap_or(0), T_NOT_BEFORE);
            r.eq("notAfter is the instant openssl wrote", found.last().copied().unwrap_or(0), T_NOT_AFTER);
            r.ok(
                "and the window runs forwards",
                found.first().copied().unwrap_or(1) < found.last().copied().unwrap_or(0),
            );
        }
        Err(e) => r.ok(&format!("the validity window ({})", e), false),
    }

    println!("\n{} checks, {} failed", r.checks, r.failed);
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}
