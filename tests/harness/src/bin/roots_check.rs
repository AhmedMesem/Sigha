//! Development harness: the bundled root set, and the sentences a chain that does
//! not reach it gets.
//!
//! Not part of the app. Every certificate below came from openssl, and one chain
//! came off the wire: `openssl s_client -connect example.com:443 -showcerts` on
//! 8 December 2026 returned a leaf of CN=example.com, then Cloudflare TLS Issuing
//! ECC CA 3, then SSL.com TLS Transit ECC CA R2, and the root it ends at is
//! SSL.com TLS ECC Root CA 2022, which is in the bundled set. That chain is the
//! only test here that matters for the set: everything else tests a refusal.
//!
//! Five things are checked, and each is a decision rather than a happy path:
//!
//!   the set loads, and its file agrees with the date compiled in beside it;
//!   a real chain of three links walks from the leaf to a bundled root;
//!   a chain ending at an issuer the set does not carry, whose certificates all
//!     predate the set, is told a newer set would not change the answer;
//!   a chain issued after the set was taken is told the date, because there the
//!     age could be the reason;
//!   and a chain whose issuer is on a curve this build does not verify is refused
//!     with the curve, and with no date, because the set is current and the key is
//!     the problem.
//!
//! The last one is also counted over the set itself: exactly one of the bundled
//! roots has a key this build refuses, and it is the P-521 one.
//!
//!   cargo run -p harness --features checks --bin roots_check
//!
//! Exit code is 1 if anything failed.

use sigha_net::crypto::roots;
use sigha_net::crypto::x509;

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

/// The real chain: leaf, intermediate, the intermediate above it. The root is not
/// here because it is in the set, which is the point.
const LEAF: &str = concat!(
    "308203e83082038ea003020102021077288510df7e2b1d5b1ebc349a11db61300a06082a8648ce3d0403023051310b30",
    "0906035504061302555331183016060355040a0c0f53534c20436f72706f726174696f6e3128302606035504030c1f43",
    "6c6f7564666c61726520544c532049737375696e67204543432043412033301e170d3236313132343233343833345a17",
    "0d3237303232323233353330385a30163114301206035504030c0b6578616d706c652e636f6d3059301306072a8648ce",
    "3d020106082a8648ce3d030107034200042b55c796a7bc4ff5f9eaa7ee97a70e607a3f6f394d374b4dd2263ac988ff1b",
    "ff86f605fceae55bc3b0491efc9b19a82d641c2a1e23b6d41247a005f04e845df7a38202813082027d300c0603551d13",
    "0101ff04023000301f0603551d230418301680148303fde7f6f54a4d1541f4ed2216d3320a3eca66306c06082b060105",
    "050701010460305e303906082b06010505073002862d687474703a2f2f692e63662d692e73736c2e636f6d2f436c6f75",
    "64666c6172652d544c532d492d45332e636572302106082b060105050730018615687474703a2f2f6f2e63662d692e73",
    "736c2e636f6d30250603551d11041e301c820b6578616d706c652e636f6d820d2a2e6578616d706c652e636f6d302306",
    "03551d20041c301a3008060667810c010201300e060c2b0601040182a9300103010130130603551d25040c300a06082b",
    "0601050507030130530603551d1f044c304a3048a046a0448642687474703a2f2f632e63662d692e73736c2e636f6d2f",
    "616538303165643163353562623537396437393230386230643737326163666238636333613230382e63726c300e0603",
    "551d0f0101ff040403020780300f06092b0601040182da4b2c0402050030820105060a2b06010401d6790204020481f6",
    "0481f300f100760046a23967c60db64687c66f3df999947693a6a611208457d555e7e3d0a1d9b646000001a20fff3d81",
    "00000403004730450221009a315c410943abd71a4b0c81685f9f9825a17e8d2be92363117cf49c40272e2902201f94d0",
    "a5bc2d76f292cef29764f4d6a64448bf3b1f15e38f80c2e1332311f5db0077001c9f682ce9faf0456950f81b968a87dd",
    "db3210d84ce6c8b2e382524ac4cf599f000001a20fff3d980000040300483046022100d49df94a653cda1ae3bb2bc9d2",
    "3dd804ff82fddfba4f78fb95da8ea88cfd382f022100be6e4ff3dce92e4dd3ac01c647185135d21cab07f71a118b0dd8",
    "c02b5228718b300a06082a8648ce3d040302034800304502206866bd6fe16e3c7a544489e588d692250726f1a43960fb",
    "4c76ddb245bb46e44a022100efb265cfb4e80777707cd25aac57efe8ca61fe22d01cc6a04a95d3311c79ebe5",
);
const INT1: &str = concat!(
    "308202e230820269a003020102021031eee88afb87cd9ef8336604743f9b27300a06082a8648ce3d040303304f310b30",
    "0906035504061302555331183016060355040a0c0f53534c20436f72706f726174696f6e3126302406035504030c1d53",
    "534c2e636f6d20544c53205472616e73697420454343204341205232301e170d3235303532393139343934355a170d33",
    "35303532373139343934345a3051310b300906035504061302555331183016060355040a0c0f53534c20436f72706f72",
    "6174696f6e3128302606035504030c1f436c6f7564666c61726520544c532049737375696e6720454343204341203330",
    "59301306072a8648ce3d020106082a8648ce3d03010703420004fd1d14148e23429326cf70d089d7b11e72ac3e5d5952",
    "81df1cf5d625b9d67707850b8d12b12b3f40b91f7206e0ff40520a9349f8c971b07eeee0a34551184474a38201233082",
    "011f30120603551d130101ff040830060101ff020100301f0603551d2304183016801432a2c7d8588bff7fc03cf25569",
    "33eccecc1fbc97304806082b06010505070101043c303a303806082b06010505073002862c687474703a2f2f63657274",
    "2e73736c2e636f6d2f53534c2e636f6d2d544c532d542d4543432d52322e63657230110603551d20040a300830060604",
    "551d2000301d0603551d250416301406082b0601050507030206082b06010505070301303d0603551d1f043630343032",
    "a030a02e862c687474703a2f2f63726c732e73736c2e636f6d2f53534c2e636f6d2d544c532d542d4543432d52322e63",
    "726c301d0603551d0e041604148303fde7f6f54a4d1541f4ed2216d3320a3eca66300e0603551d0f0101ff0404030201",
    "86300a06082a8648ce3d04030303670030640230645bf7604c0ae5dfaa71e8b54c5b37c72efd29143f8ff41a0e6338ab",
    "676692d88c2c40f1dbd2b41d64c6393608534e4e023028b00d4ef57e1b58551ba551ce7be4726ba0b5e08fe064a6406e",
    "6dd1e76f6f9a3e9087ecb3fa40d43f5e6f4d8aa77103",
);
const INT2: &str = concat!(
    "30820334308202b9a0030201020210604d8af8d00ba8748b955853172c5f2e300a06082a8648ce3d040303304e310b30",
    "0906035504061302555331183016060355040a0c0f53534c20436f72706f726174696f6e3125302306035504030c1c53",
    "534c2e636f6d20544c532045434320526f6f742043412032303232301e170d3232313032313137303232335a170d3337",
    "313031373137303232325a304f310b300906035504061302555331183016060355040a0c0f53534c20436f72706f7261",
    "74696f6e3126302406035504030c1d53534c2e636f6d20544c53205472616e7369742045434320434120523230763010",
    "06072a8648ce3d020106052b810400220362000464e77d9903535c911eeaf8d823ada1bf2ce26389ef2868f6edd7f0ec",
    "ab68ae772be476971b50ebdb59282d6fb836b9ab8d97ca4c229eee89d9023ffd7a733a908d2bcc2f3a3783da0db42d45",
    "1b737209655f78213de78b663f47fd0929d6140fa38201593082015530120603551d130101ff040830060101ff020101",
    "301f0603551d23041830168014898f2fa3e82ba014547bf356b8265f67380b9cd0304c06082b06010505070101044030",
    "3e303c06082b060105050730028630687474703a2f2f636572742e73736c2e636f6d2f53534c636f6d2d544c532d526f",
    "6f742d323032322d4543432e636572303f0603551d200438303630340604551d2000302c302a06082b06010505070201",
    "161e68747470733a2f2f7777772e73736c2e636f6d2f7265706f7369746f7279301d0603551d250416301406082b0601",
    "050507030206082b0601050507030130410603551d1f043a30383036a034a0328630687474703a2f2f63726c732e7373",
    "6c2e636f6d2f53534c636f6d2d544c532d526f6f742d323032322d4543432e63726c301d0603551d0e0416041432a2c7",
    "d8588bff7fc03cf2556933eccecc1fbc97300e0603551d0f0101ff040403020186300a06082a8648ce3d040303036900",
    "3066023100b84a423e7b672db359d337d30246297def3eb6e16c4b029f78853eed35918f64b7bd6222c8cb380aa96fdb",
    "1346f687d0023100af5795cc45cba703295068241ce09fc6c11d69ef2acf0b40d15967b22c09105a2e5896d6bd0f1957",
    "ef8405164b0508fd",
);

/// A root and a leaf it signed, both made today, so the newest certificate in the
/// chain is after the set was taken and the root is not in the set.
const P384_ROOT: &str = concat!(
    "3082021a308201a0a0030201020214141e256c864f0565620845ff26c69e33dfa7e8f7300a06082a8648ce3d04030330",
    "3c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f5369",
    "676861205033383420526f6f74301e170d3236313230383036323633325a170d3336313230353036323633325a303c31",
    "0b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f53696768",
    "61205033383420526f6f743076301006072a8648ce3d020106052b81040022036200049fb8c1a5bceacdf5c818b15511",
    "ae6b43c5ae097d1cdd84ed1eb076dd857d6553903a05a39d47e0dc7f9a34798081da43f821075699b5c35d443076307a",
    "1a980fcffde52c815f08473a52cc82834040ed93c2c6d1640b0290bc3191f5c33ed112a3633061301d0603551d0e0416",
    "04144243f1b2b7afa23373fcddf877babf12cdb1216a301f0603551d230418301680144243f1b2b7afa23373fcddf877",
    "babf12cdb1216a300f0603551d130101ff040530030101ff300e0603551d0f0101ff040403020204300a06082a8648ce",
    "3d04030303680030650230493e5202d15b495c56e445bedf31ef3e26b1a88fe12f1e89bb0567c5a35e2779b4762cf23a",
    "1a58d55a7b7fcdb61fcdac023100a3d93da37b215422143f130d5bacaf08de2136d8dfa4ec1920ba180eea08551f64e4",
    "0a5f72b24e504ff1e0499880fac2",
);
const P384_LEAF: &str = concat!(
    "308201e330820169a00302010202020fa1300a06082a8648ce3d040303303c310b300906035504061302454731133011",
    "060355040a0c0a536967686120546573743118301606035504030c0f5369676861205033383420526f6f74301e170d32",
    "36313230383036323633325a170d3237313230383036323633325a301a3118301606035504030c0f6c6561663338342e",
    "6578616d706c653076301006072a8648ce3d020106052b81040022036200041e4c7cee34e3a2d97d352809c52325dd29",
    "b24847bcb5c8c14aa70d810f0bffe8ddfa40efa03eee819e54b425a30fdae201e8730c380023847e4b8c6fd812d3cbf0",
    "def5458437b7f631479efad5009f55968fbcb6d1504cc2b071b74718e99d5aa360305e300c0603551d130101ff040230",
    "00300e0603551d0f0101ff040403020780301d0603551d0e041604149db63ec6f071031285bf3951d7170a7cded56d1f",
    "301f0603551d230418301680144243f1b2b7afa23373fcddf877babf12cdb1216a300a06082a8648ce3d040303036800",
    "3065023028539697ef860e21f71fb1b400d064b663f32585da1f23a3168ba30efe8df1910f13972ba51b2808cdf3dfc9",
    "9a241851023100e06a13fb224b55f740494c5f63127db1a73be1df74910c52b679f0d8a973ec0c4bc88cbb5848471b87",
    "25df38574f4841",
);

/// The same shape on secp521r1, the curve the set's own e-Szigno root is on and the
/// one this build refuses. Nothing here is the e-Szigno root: that one's private key
/// is not ours to sign with, and the refusal happens where the key is read, so a
/// chain of our own reaches it the same way.
const P521_ROOT: &str = concat!(
    "3082023030820191a00302010202146ac0180a30ab039d0b8d8ce425797f9808b738c4300a06082a8648ce3d04030230",
    "323118301606035504030c0f5369676861205035323120526f6f7431163014060355040a0c0d5369676861206861726e",
    "657373301e170d3236313230383036343230305a170d3336313230353036343230305a30323118301606035504030c0f",
    "5369676861205035323120526f6f7431163014060355040a0c0d5369676861206861726e65737330819b301006072a86",
    "48ce3d020106052b81040023038186000401da9c128798ff071c67a93f5e3e72eb8a01479c00d003ce8cceb8dc8fc307",
    "47b405de09eee6358781ffcf8aec37f01244f263c6715caa9654517458cdea8b9fee06011b2896328b3dddb340c97df6",
    "596bc1f4b4131d1d9ee9652d0ed1e9e7967de50506628a5486e524d81d4a0b954d7a4cce6d98019e20bd76f30bf277bf",
    "664bcc1f35a3423040300f0603551d130101ff040530030101ff300e0603551d0f0101ff040403020106301d0603551d",
    "0e0416041403bdcc330b12b10788e4a4b4c321504a3b4632e1300a06082a8648ce3d04030203818c003081880242012e",
    "fa646a8550541fabdb0c4cae689ae40efac4da405b1b22cfc62da5d175233a49e4abcf30a1a1903e6a0e7e1c15931658",
    "e72105901a45a4f4581ac6814bd1c04a0242018ffcf339a359b5eb54cc7b4eb7127550249441bf0789eaf917d2fcad2e",
    "36726e135ddaf5ac553b1bd83fb6b1de2065dcc194ceb8be5a72a9729c6f37bb34e9ec5a",
);
const P521_LEAF: &str = concat!(
    "30820270308201d1a00302010202143610bb24eb0f3384e1c4f4d070d593d7606f38f1300a06082a8648ce3d04030230",
    "323118301606035504030c0f5369676861205035323120526f6f7431163014060355040a0c0d5369676861206861726e",
    "657373301e170d3236313230383036343230305a170d3237313230383036343230305a3035311b301906035504030c12",
    "703532312e73696768612e696e76616c696431163014060355040a0c0d5369676861206861726e65737330819b301006",
    "072a8648ce3d020106052b810400230381860004017cf0a07c49a2c04fc279b3f992cbf9b8883d3b9b37a9ca22136291",
    "cac80a8ab3f88f6cfb5b2b27b727ece52e1add25ea823192d3f11ea2e0ad639e308c27f2260e01225a584da689dd4ee3",
    "cedb0a45fd3612c0f31fb134fd4904794df42ad9a5440f7713f943f9c37e78f2608e47af2871a33c50e71302008dde87",
    "2c38e2ec0f11c4f8a37f307d300c0603551d130101ff04023000300e0603551d0f0101ff040403020780301d0603551d",
    "11041630148212703532312e73696768612e696e76616c6964301d0603551d0e04160414ec259980cb5349c1969afd0a",
    "65faf451dbb95c78301f0603551d2304183016801403bdcc330b12b10788e4a4b4c321504a3b4632e1300a06082a8648",
    "ce3d04030203818c0030818802420093fc6228331a461be57655e5fb7b2472dde52d084d3b4126273b159cf7af22919f",
    "eb4d8c2c8891e7667b8aa3c8887eba644398f4cabcab629188f4dde12f9480b8024200fe6c7b25096392375b15535942",
    "9b7bd11b5a176fb798a2539d0c6f31e40ae5d0bec044c22d7037f5b10c1b9ebb2b80dd16053b9019dbe3f24a7f5adb6c",
    "e6019fdc",
);

/// The one curve this build does not verify, by the name a refusal gives it.
const P521: &str = "1.3.132.0.35";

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

    fn accepts(&mut self, name: &str, got: Result<usize, sigha_net::Error>) {
        self.checks += 1;
        match got {
            Ok(links) => println!("ok   {} ({} links)", name, links),
            Err(e) => {
                self.failed += 1;
                println!("FAIL {}: refused a chain that reaches the set: {}", name, e);
            }
        }
    }

    fn refuses_with(&mut self, name: &str, got: Result<usize, sigha_net::Error>, wanted: &[&str], unwanted: &[&str]) {
        self.checks += 1;
        match got {
            Err(e) => {
                let text = e.to_string();
                let missing: Vec<&str> = wanted.iter().copied().filter(|w| !text.contains(w)).collect();
                let extra: Vec<&str> = unwanted.iter().copied().filter(|w| text.contains(w)).collect();
                if missing.is_empty() && extra.is_empty() {
                    println!("ok   {} (refused: {})", name, text);
                } else {
                    self.failed += 1;
                    if !missing.is_empty() {
                        println!("FAIL {}: the refusal did not say {:?}: {}", name, missing, text);
                    } else {
                        println!("FAIL {}: the refusal said {:?}, which does not belong there: {}", name, extra, text);
                    }
                }
            }
            Ok(links) => {
                self.failed += 1;
                println!("FAIL {}: accepted a chain that should have been refused ({} links)", name, links);
            }
        }
    }
}

fn main() {
    let mut r = Report::new();

    let set = match roots::bundled() {
        Ok(s) => s,
        Err(e) => {
            println!("FAIL the bundled set does not load: {}", e);
            std::process::exit(1);
        }
    };
    r.ok("the bundled set holds 113 certificates", set.len() == 113);
    r.ok(
        "the date compiled in beside the set agrees with the set's own header",
        roots::header_date().as_deref() == Some(roots::TAKEN),
    );

    // The set's own unverifiable root, found the way the walk finds it.
    let mut refused_keys = Vec::new();
    for c in set.iter() {
        if let Err(e) = c.spki.key() {
            refused_keys.push((c.subject.text(), e.to_string()));
        }
    }
    r.ok("exactly one root in the set has a key this build refuses", refused_keys.len() == 1);
    match refused_keys.first() {
        Some((subject, why)) => {
            println!("     the refused root is {}: {}", subject, why);
            r.ok("and the refusal names secp521r1", why.contains(P521));
        }
        None => r.ok("and the refusal names secp521r1", false),
    }

    let leaf = x509::parse(&hex(LEAF)).expect("the captured leaf parses");
    let int1 = x509::parse(&hex(INT1)).expect("the first intermediate parses");
    let int2 = x509::parse(&hex(INT2)).expect("the second intermediate parses");
    r.ok("the captured leaf is CN=example.com", leaf.subject.text().contains("example.com"));
    let now = leaf.not_before + 1;

    r.accepts(
        "a real chain of three links walks from the leaf to a root in the bundled set",
        x509::verify_chain_bundled(&leaf, &[int1.clone(), int2.clone()], now),
    );

    // The same chain with the top intermediate left out: the terminal issuer is then
    // a certificate the set does not carry, and every certificate in the chain
    // predates the set, so the age cannot be the reason.
    r.refuses_with(
        "a chain that ends at an issuer the set does not carry, issued before the set was taken",
        x509::verify_chain_bundled(&leaf, std::slice::from_ref(&int1), now),
        &["does not contain it", "would not change the answer"],
        &["may carry it"],
    );

    // A chain made today, whose root is not in the set: here the age could be the
    // reason, so the refusal carries the date and says so.
    let p_root = x509::parse(&hex(P384_ROOT)).expect("the P-384 root parses");
    let p_leaf = x509::parse(&hex(P384_LEAF)).expect("the P-384 leaf parses");
    r.refuses_with(
        "a chain issued after the set was taken, ending at a root the set does not carry",
        x509::verify_chain_bundled(&p_leaf, std::slice::from_ref(&p_root), p_leaf.not_before + 1),
        &["may carry it", roots::TAKEN],
        &["would not change the answer"],
    );

    // A root on a curve this build does not verify. The chain is otherwise well
    // formed, so the curve is the whole reason, and a date would point the reader at
    // the wrong thing.
    let q_root = x509::parse(&hex(P521_ROOT)).expect("the P-521 root parses");
    let q_leaf = x509::parse(&hex(P521_LEAF)).expect("the P-521 leaf parses");
    r.refuses_with(
        "a chain whose issuer is on secp521r1 is refused with the curve and no date",
        x509::verify_chain_bundled(&q_leaf, std::slice::from_ref(&q_root), q_leaf.not_before + 1),
        &[P521, "refused"],
        &[roots::TAKEN],
    );

    println!("\n{} checks, {} failed", r.checks, r.failed);
    if r.failed > 0 {
        std::process::exit(1);
    }
}
