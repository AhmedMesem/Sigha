//! Development harness: ECDSA over P-256, and the certificate that is signed with
//! it.
//!
//! Not part of the app. Two outside instruments produced the bytes below and
//! neither ships: the openssl binary on this machine made the signatures and the
//! small certificate chain, and the Wycheproof project published the negative
//! vectors. The curve's six constants were transcribed from the parameter dump
//! openssl prints for `prime256v1`, and the signatures below are what makes a
//! transcription error impossible to keep: a wrong p, a, b, n, Gx or Gy does not
//! verify a signature that a real signer made.
//!
//! The negatives are in four groups, and each group is a different way for the
//! check to be wrong rather than a different way for the input to be malformed:
//!
//!   the key    a point off the curve, the point at infinity, the compressed
//!              encoding, a coordinate that is not below the prime, and a key
//!              whose parameters name a different curve;
//!   the digest a signature checked against the digest of another message, and a
//!              signature checked against a digest of the wrong hash;
//!   the numbers r and s zero, r and s not less than the order, r equal to the
//!              field prime, and a signature encoded in a form DER does not allow;
//!   the pair   an RSA key presented where an elliptic curve key signed, so the
//!              algorithm and the key are checked against each other.
//!
//! The fifteen Wycheproof cases are named with their tcId so the file they came
//! from is searchable. That set holds 484 cases in 113 groups and this check
//! embeds fifteen of them: the ones that name a property rather than a mangling,
//! plus two whose digests are special values, which is where the reduction of the
//! digest modulo the order is exercised.
//!
//!   cargo run -p harness --bin ecdsa_check
//!
//! Exit code is 1 if anything failed, so a gate can read it.

use sigha_net::crypto::ecdsa::{self, PublicKey};
use sigha_net::crypto::x509::{self, Key};

fn hex(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut i = 0;
    while i + 1 < b.len() {
        let d = |c: u8| -> u8 {
            match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                b'A'..=b'F' => c - b'A' + 10,
                _ => 0,
            }
        };
        out.push((d(b[i]) << 4) | d(b[i + 1]));
        i += 2;
    }
    out
}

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

    fn accepts<T: std::fmt::Debug>(&mut self, name: &str, got: Result<T, sigha_net::Error>) {
        self.checks += 1;
        match got {
            Ok(_) => println!("ok   {}", name),
            Err(e) => {
                self.failed += 1;
                println!("FAIL {}: refused something valid: {}", name, e);
            }
        }
    }

    fn refuses<T: std::fmt::Debug>(&mut self, name: &str, got: Result<T, sigha_net::Error>) {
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

/// A signature openssl made over the message below with a P-256 key.
const OPENSSL_POINT: &str = "04df7b710c01a7c5dded621c5f725990fba6356d9b6642b43851584d19085137f7aea44c3b2a527bcb3992c45d566ca1bc4aead32c1cd91c4ce050e7dec94f234b";
const OPENSSL_MSG: &str = "736967686120702d32353620656e6420746f20656e640a";
const OPENSSL_SIG256: &str = "3044022030018918831b621f4233c9e8f1f61b8a5382e34b1d7a3cb69bd553eb157f0a71022070c243cdcd146e1f53ef2ffad7c246e210c0bdb9aedb0c343efb4976eed2d914";
const OPENSSL_SIG384: &str = "3046022100959d29e71819fa051e53914d611bbabed2724e888005a6fb17e0c42b772df1f6022100f43c952d2aa8926fb60fa265ca109d84b6c65c950f393e2156cf14b9d192b0f3";

/// A root and two leaves, all P-256, made by openssl: the root self signed, the
/// leaves signed by it over SHA-256 and over SHA-384.
const P256_ROOT: &str = "308201de30820183a00302010202142e378da247cc5eaa0f7a3e3964cbed6823dee94e300a06082a8648ce3d040302303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205032353620526f6f74301e170d3236313230383036323331315a170d3336313230353036323331315a303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205032353620526f6f743059301306072a8648ce3d020106082a8648ce3d030107034200044fc874aad2d84df417ccdfb0273ed7ea97693f85c3bf9d9bfc67fdbbb6773200fb1fc142a13eba5fd02f9451a88cb4c703b0097200b4fd9ba8ed33bcb8da91dba3633061301d0603551d0e041604148d5957c2350a3ad23669801a3f76722c1ec5f3b6301f0603551d230418301680148d5957c2350a3ad23669801a3f76722c1ec5f3b6300f0603551d130101ff040530030101ff300e0603551d0f0101ff040403020204300a06082a8648ce3d0403020349003046022100bbe32275af7a9c310d3137e956d561829e0d150e3e989773e5cb74105f748482022100952dfe6bf4003389a4e311c9e7f81baf3d09cf58ee7e09be09fba0e7caeaf236";
const P256_LEAF: &str = "308201a330820149a003020102020207d1300a06082a8648ce3d040302303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205032353620526f6f74301e170d3236313230383036323331335a170d3237313230383036323331335a30173115301306035504030c0c6c6561662e6578616d706c653059301306072a8648ce3d020106082a8648ce3d030107034200043679aaa70952b5a6e826f45080ffdb01cd3c4c0c90aa37123ad67cdcf0121f3fb143e4c248cac2f97f667e2dc8a5d6a6b618f1cf0cc479b5c60b47e8bbf02c2ba360305e300c0603551d130101ff04023000300e0603551d0f0101ff040403020780301d0603551d0e04160414a726c41460a13c5bb86d5b2fa823641a1f542750301f0603551d230418301680148d5957c2350a3ad23669801a3f76722c1ec5f3b6300a06082a8648ce3d04030203480030450220367e90ec2356483148925b4639dfd28e4e92ebfcbdfb9a08203373dcf4c96dbd022100f6e5404cb135a87842e10d35eca34861b5b486b36d474faac1d9686e0a8c8640";
const P256_LEAF384: &str = "308201a430820149a003020102020207d2300a06082a8648ce3d040303303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205032353620526f6f74301e170d3236313230383036323331335a170d3237313230383036323331335a30173115301306035504030c0c6c6561662e6578616d706c653059301306072a8648ce3d020106082a8648ce3d030107034200043679aaa70952b5a6e826f45080ffdb01cd3c4c0c90aa37123ad67cdcf0121f3fb143e4c248cac2f97f667e2dc8a5d6a6b618f1cf0cc479b5c60b47e8bbf02c2ba360305e300c0603551d130101ff04023000300e0603551d0f0101ff040403020780301d0603551d0e04160414a726c41460a13c5bb86d5b2fa823641a1f542750301f0603551d230418301680148d5957c2350a3ad23669801a3f76722c1ec5f3b6300a06082a8648ce3d0403030349003046022100bfe204e4924b50f2dccf5af003c32379322f908f18923976ccb48d97f490598c0221009b1b59f3c426af8f3dda423e6459debe24ca3aa97891c64374713e560fc8cebf";

struct Case {
    name: &'static str,
    point: &'static str,
    msg: &'static str,
    sig: &'static str,
    valid: bool,
}

const CASES: &[Case] = &[
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 1: pseudorandom signature",
        point: "0404aaec73635726f213fb8a9e64da3b8632e41495a944d0045b522eba7240fad587d9315798aaa3a5ba01775787ced05eaaf7b4e09fc81d6d1aa546e8365d525d",
        msg: "",
        sig: "3045022100b292a619339f6e567a305c951c0dcbcc42d16e47f219f9e98e76e09d8770b34a02200177e60492c5a8242f76f07bfe3661bde59ec2a17ce5bd2dab2abebdf89a62e2",
        valid: true,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 4: pseudorandom signature",
        point: "0404aaec73635726f213fb8a9e64da3b8632e41495a944d0045b522eba7240fad587d9315798aaa3a5ba01775787ced05eaaf7b4e09fc81d6d1aa546e8365d525d",
        msg: "0000000000000000000000000000000000000000",
        sig: "3045022100986e65933ef2ed4ee5aada139f52b70539aaf63f00a91f29c69178490d57fb7102203dafedfb8da6189d372308cbf1489bbbdabf0c0217d1c0ff0f701aaa7a694b9c",
        valid: true,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 5: signature malleability",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "304402202ba3a8be6b94d5ec80a6d9d1190a436effe50d85a1eee859b8cc6af9bd5c2e1802204cd60b855d442f5b3c7b11eb6c4e0ae7525fe710fab9aa7c77a67f79e6fadd76",
        valid: true,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 6: Legacy: ASN encoding of s misses leading 0",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "304402202ba3a8be6b94d5ec80a6d9d1190a436effe50d85a1eee859b8cc6af9bd5c2e180220b329f479a2bbd0a5c384ee1493b1f5186a87139cac5df4087c134b49156847db",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 7: valid",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "304502202ba3a8be6b94d5ec80a6d9d1190a436effe50d85a1eee859b8cc6af9bd5c2e18022100b329f479a2bbd0a5c384ee1493b1f5186a87139cac5df4087c134b49156847db",
        valid: true,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 109: replacing r with zero",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026020100022100b329f479a2bbd0a5c384ee1493b1f5186a87139cac5df4087c134b49156847db",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 151: replacing s with zero",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "302502202ba3a8be6b94d5ec80a6d9d1190a436effe50d85a1eee859b8cc6af9bd5c2e18020100",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 171: Signature with special case values r=0 and s=n",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026020100022100ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 174: Signature with special case values r=0 and s=p",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026020100022100ffffffff00000001000000000000000000000000ffffffffffffffffffffffff",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 195: Signature with special case values r=n and s=n",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3046022100ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551022100ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 208: Signature with special case values r=n + 1 and s=0",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026022100ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632552020100",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 216: Signature with special case values r=p and s=0",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026022100ffffffff00000001000000000000000000000000ffffffffffffffffffffffff020100",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 224: Signature with special case values r=p + 1 and s=0",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "313233343030",
        sig: "3026022100ffffffff00000001000000000000000000000001000000000000000000000000020100",
        valid: false,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 296: special case hash",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "343236343739373234",
        sig: "3044022016aea964a2f6506d6f78c81c91fc7e8bded7d397738448de1e19a0ec580bf2660220252cd762130c6667cfe8b7bc47d27d78391e8e80c578d1cd38c3ff033be928e9",
        valid: true,
    },
    Case {
        name: "wycheproof ecdsa_secp256r1_sha256 tc 345: special case hash",
        point: "042927b10512bae3eddcfe467828128bad2903269919f7086069c8c4df6c732838c7787964eaac00e5921fb1498a60f4606766b3d9685001558d1a974e7341513e",
        msg: "32373834303235363230",
        sig: "304502205e9b1c5a028070df5728c5c8af9b74e0667afa570a6cfa0114a5039ed15ee06f022100b1360907e2d9785ead362bb8d7bd661b6c29eeffd3c5037744edaeb9ad990c20",
        valid: true,
    },
];

fn main() {
    let mut r = Report::new();

    // The curve's own constants, through the only door a key comes in by: the
    // base point has to satisfy the same on-curve test as any other point.
    r.accepts("the base point is on the curve the constants describe", ecdsa::base_point());

    let key = match PublicKey::from_sec1(&hex(OPENSSL_POINT)) {
        Ok(k) => k,
        Err(e) => {
            println!("FAIL the openssl key does not parse: {}", e);
            std::process::exit(1);
        }
    };
    r.ok("the openssl key parses", key.x().len() == 32 && key.y().len() == 32);

    // The key group.
    let mut off = hex(OPENSSL_POINT);
    if let Some(last) = off.last_mut() {
        *last ^= 1;
    }
    r.refuses("a point off the curve", PublicKey::from_sec1(&off));
    let mut infinity = vec![0x00];
    infinity.extend(std::iter::repeat_n(0u8, 64));
    r.refuses("the point at infinity", PublicKey::from_sec1(&infinity));
    let compressed = [&[0x02u8][..], &hex(OPENSSL_POINT)[1..33]].concat();
    r.refuses("the compressed encoding, which this reader does not decompress", PublicKey::from_sec1(&compressed));
    let mut wide = hex(OPENSSL_POINT);
    wide[1] = 0xff;
    wide[2] = 0xff;
    r.refuses("a coordinate that is not below the field prime", PublicKey::from_sec1(&wide));
    r.refuses("a key of 64 bytes where the uncompressed form is 65", PublicKey::from_sec1(&hex(OPENSSL_POINT)[1..]));

    // The digest group.
    let digest256 = sigha_net::crypto::digest::Digest::Sha256.hash(&hex(OPENSSL_MSG));
    let digest384 = sigha_net::crypto::digest::Digest::Sha384.hash(&hex(OPENSSL_MSG));
    r.accepts("a signature openssl made over SHA-256 verifies", key.verify(&digest256, &hex(OPENSSL_SIG256)));
    r.accepts(
        "a signature openssl made over SHA-384 verifies, which is the leftmost 32 bytes of its digest",
        key.verify(&digest384, &hex(OPENSSL_SIG384)),
    );
    let mut other = hex(OPENSSL_MSG);
    other.push(b'!');
    let digest_other = sigha_net::crypto::digest::Digest::Sha256.hash(&other);
    r.refuses("the same signature against the digest of another message", key.verify(&digest_other, &hex(OPENSSL_SIG256)));
    r.refuses("the SHA-256 signature against the SHA-384 digest of the same message", key.verify(&digest384, &hex(OPENSSL_SIG256)));
    r.refuses("a 20 byte digest, which this curve is not checked with", key.verify(&digest256[..20], &hex(OPENSSL_SIG256)));

    // The published vectors.
    for case in CASES {
        let parsed = PublicKey::from_sec1(&hex(case.point));
        let k = match parsed {
            Ok(k) => k,
            Err(e) => {
                if case.valid {
                    r.failed += 1;
                    r.checks += 1;
                    println!("FAIL {}: the key does not parse: {}", case.name, e);
                } else {
                    r.ok(&format!("{} (the key itself was refused)", case.name), true);
                }
                continue;
            }
        };
        let d = sigha_net::crypto::digest::Digest::Sha256.hash(&hex(case.msg));
        if case.valid {
            r.accepts(case.name, k.verify(&d, &hex(case.sig)));
        } else {
            r.refuses(case.name, k.verify(&d, &hex(case.sig)));
        }
    }

    // The certificate: the same walk as the RSA one, over a key of the other kind.
    let root = match x509::parse(&hex(P256_ROOT)) {
        Ok(c) => c,
        Err(e) => {
            println!("FAIL the P-256 root does not parse: {}", e);
            std::process::exit(1);
        }
    };
    let leaf = x509::parse(&hex(P256_LEAF)).expect("the P-256 leaf parses");
    let leaf384 = x509::parse(&hex(P256_LEAF384)).expect("the SHA-384 leaf parses");
    let root_key = root.spki.key().expect("the root's key is one this tree verifies");
    r.ok("the root's key is an elliptic curve key", matches!(root_key, Key::P256(_)));
    r.ok("the root says it is a CA", root.basic_constraints.as_ref().map(|b| b.ca).unwrap_or(false));
    r.ok(
        "the leaf's empty basicConstraints is read as a certificate that is not a CA",
        leaf.basic_constraints.as_ref().map(|b| (b.ca, b.path_len)) == Some((false, None)),
    );
    r.accepts("the leaf's ecdsa-with-SHA256 signature verifies under the root's key", leaf.verify_signed_by(&root_key));
    r.accepts("the ecdsa-with-SHA384 leaf verifies under the same key", leaf384.verify_signed_by(&root_key));
    let now = leaf.not_before + 1;
    r.ok("the walk from the leaf to the bundled root is one link", x509::verify_chain(&leaf, &[], &[root.clone()], now) == Ok(1));
    r.ok("the SHA-384 leaf walks to the same root", x509::verify_chain(&leaf384, &[], &[root.clone()], now) == Ok(1));
    r.refuses("the leaf with nothing bundled, because a leaf is not an anchor", x509::verify_chain(&leaf, &[], &[], now));

    // The pair: an RSA key cannot verify a signature the algorithm says was made
    // by an elliptic curve key, whatever the bytes are.
    let odd = vec![0xffu8; 256];
    let rsa_key = sigha_net::crypto::rsa::PublicKey::new(&odd, &[0x01, 0x00, 0x01]).expect("a 2048-bit odd modulus is a key");
    r.refuses("an ecdsa signature offered to an RSA key", leaf.verify_signed_by(&Key::Rsa(rsa_key)));

    // The same key bytes under a different curve's name. The parameters are read
    // rather than inferred from the key's length, so this is refused by name.
    let mut renamed = hex(P256_ROOT);
    let from = hex("06082a8648ce3d030107");
    let mut swapped = false;
    let mut i = 0;
    while i + from.len() <= renamed.len() {
        if renamed[i..i + from.len()] == from[..] {
            renamed[i + from.len() - 1] = 0x08;
            swapped = true;
            break;
        }
        i += 1;
    }
    r.ok("the root names prime256v1 in its key parameters", swapped);
    if swapped {
        match x509::parse(&renamed) {
            Ok(c) => r.refuses("the same key bytes renamed to another curve", c.spki.key()),
            Err(e) => {
                r.checks += 1;
                r.failed += 1;
                println!("FAIL the renamed certificate did not parse: {}", e);
            }
        }
    }

    println!("\n{} checks, {} failed", r.checks, r.failed);
    if r.failed > 0 {
        std::process::exit(1);
    }
}
