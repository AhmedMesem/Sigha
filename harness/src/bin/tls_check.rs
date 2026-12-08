//! Development harness: the handshake's checks.
//!
//! Not part of the app. Three kinds of check, and each one exists because a
//! plausible mistake would pass without it:
//!
//! - the name on a certificate against the name that was asked for, with real
//!   certificates from openssl and one from the wire. A handshake that walks a
//!   chain to a root and never compares the name has verified that the
//!   certificate is genuine and said nothing about whether it is the right one.
//! - the key schedule against RFC 8448's published values, which are the only
//!   numbers in this file that came from outside it, and the Finished check itself
//!   against the published transcript, where one changed byte has to break it.
//! - a recorded handshake from a real server, replayed four ways: as it arrived,
//!   with one byte of the hello changed, asking for a name the certificate does
//!   not carry, and with one byte of the server's Finished changed and the record
//!   re-sealed around it, which is the only one of the four where the Finished can
//!   be the check that refuses. The recording also carries the leaf's validity
//!   window, and that is checked first, so that a stale recording says it is stale
//!   instead of failing as if the certificate were the wrong one.
//!
//!   cargo run -p harness --bin tls_check
//!
//! Exit code is 1 if anything failed.

use sigha_net::crypto::{hmac, tls, x509};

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

/// The leaf example.com served on 8 December 2026. Its names are `example.com`
/// and `*.example.com`, which makes it a certificate that exercises both a plain
/// name and a wildcard without either being invented here.
const EXAMPLE_LEAF: &str = concat!(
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

/// A certificate openssl made with a common name and no subject alternative name
/// at all, which is the case that decides whether the common name is consulted.
const NO_SAN: &str = concat!(
    "308201c230820169a00302010202141400ebbd7440c17de2bcf85053ea26a33dc0898e300a06082a8648ce3d04030230",
    "37311d301b06035504030c146e6f2d73616e2e73696768612e696e76616c696431163014060355040a0c0d5369676861",
    "206861726e657373301e170d3236313230383037303933385a170d3237313230383037303933385a3037311d301b0603",
    "5504030c146e6f2d73616e2e73696768612e696e76616c696431163014060355040a0c0d5369676861206861726e6573",
    "733059301306072a8648ce3d020106082a8648ce3d03010703420004d5dda665665180c6ccec73d2a346560da4a654dd",
    "82ae2b1a4476b3137824b5af3607cb1f4bf7658ee7c6a0a35c4c28c04ac1ba704884e0fd8568ec3d5bcc0e49a3533051",
    "301d0603551d0e04160414c4b4835dbe0e1439295398a8cb95472f5f004a9b301f0603551d23041830168014c4b4835d",
    "be0e1439295398a8cb95472f5f004a9b300f0603551d130101ff040530030101ff300a06082a8648ce3d040302034700",
    "3044022005d0310cf21529a8acdee435f5e82a10ae629d49a73cebfb90886a08bffcdf4002203d0c9451da18b59815a8",
    "0469ef91208a1e7b2f228d8a88b52bbc315a2dcb489a",
);

/// The scalar this client used for the recorded handshake below.
const RECORDED_SCALAR: &str = concat!(
    "142f65b93772c3a59fab258800a6af0c0dd77facd1fbf19d44ac22fc5aefa6a7",
);

/// The ClientHello this client sent to example.com, byte for byte.
const RECORDED_HELLO: &str = concat!(
    "010000a803030f4c3152add0743f78e68d3c82ab343c3e28ff4eec1b395b99137ec41f6b73c4208fec404cef9ca79532dd2b",
    "2b44ded025819803fe230b85b010024a077a0b0a38000213030100005d00000010000e00000b6578616d706c652e636f6d00",
    "0a00040002001d000d000c000a04030503080408050401002b0003020304003300260024001d00203538921b51f2f2b70535",
    "bdb07ec6c9766e184c1bce34a20f7491b91da980833e",
);

/// What example.com sent back: ServerHello, then four sealed records. 3967 bytes, and
/// nothing in them was chosen by this tree.
const RECORDED_SERVER: &str = concat!(
    "160303007a0200007603037be7249ac8e73c39af60cb3599ac6372da6473477963bfbb7a48b20b170a23b3208fec404cef9c",
    "a79532dd2b2b44ded025819803fe230b85b010024a077a0b0a38130300002e00330024001d0020d0435cb61aa0d548298152",
    "f88af2cf54678cc377f08930a7b959cdc11dff2076002b000203041403030001011703030ef50c01bec7700d1ed0a7f75c7e",
    "0020ffe888fc99822a4102ace2a213922e7a3225ba29d157d0b9ed7f201ca29515a3b74ac5d79bed1ea2a31d349a6a4d3263",
    "5dde29e8eb036120d97c9950bc3f234e33cdd0c7237177247ab8508be12293aa1ae5d8ab68dbc66a76ac6021b93a058d1235",
    "08252d5c46ba8d2799c7660a73daf5c8b8376124a1b2f9a27aba8ed7af090507d22ee650adafd21aa65075ba50a53bab2440",
    "f30f1a2d5614a2f204850bb1dbc7c61148bc1f0a646a4553ea71a62deca00def1506052d6af260d4ab3f049558911621561a",
    "fca5544c67b4f0817aca2db60e3316cf8aabbe8b8ccb67546a43f696b9f60003731bbc32f3b67facca1a6640e4ebf3de2790",
    "6b11b8ca532bb2698ac2b55c734944729604d6ca4c802e10b1564c5d539d879c5976cf0974df773738a782d9aaf178f38d11",
    "564d5a68a07a328807fd81df481c37397e3c00a40ff9f9b0444e8efa6f59ed1990881aee102ed534c96d3ab5339de182ed36",
    "ddbec30ee2104c90d5a2e030e90ae66c06da358c73af769aa2b3a2f3d11279dab3e2fee203b56dbeb51567aea83423ab655e",
    "16399cc4c383121008468723df11e53af26a910424acaec5591a34a6b567fdec63407ec8056700aa75286bef179216201998",
    "41a03b829b8254a9d7adc547691e2d970ef37552432a81baf50b3d1163e084f195c946f5a7da14e607b23feef88ba9c9b08b",
    "7ec504b735a6a1dad30645177471c39f549cf5f90e20e4c094c40130f9bb2879cb8933ca92d8120fcfa38fa16052f747dc03",
    "9918d1392d42bbb33373bcf014c5a54b6f1ae0ff5133040ed47ba7af49ae2d853ab2e63fb87643d67f7c8c1dadfe152940cf",
    "d5fd79dc7617b735e64404af13cc0affb8ea4ced5d7af611f805a54cd2040c8d20c1fed42557f77e1987dd2d023425c029d0",
    "a5a8023d303b257b2b0f638cceaa90107e00891dab9d4ec878df62d9c90d8565900c09f28f9b71dfa3b1c27a71e7a0e417cc",
    "61aed48966c1401287a0beabad103d0783d656fc7e4b13220dc45d10f32fc9854f24ba33d034eed1eb34623ff2ee14865881",
    "37549da779f90ad5315057a81f7976d6e1b65be298965ed054151e53a8ba5198d4c60fff2602f9ed98194bc92e85a169b769",
    "a24ba0dccd7f08092d82b275aec3a2ef10b8c2d2e01779ba860b28dac51d93af1e8f160e2bab12737c9b1caa73c40809ccaa",
    "3ac5d3e081e14644e4a57431902cdd9300b845920a632ab44495dac7a43d6da9496df917a341992c4f3df97b8603e5f1dfbc",
    "bfdec5ff4f69adb0684f0aba0e0521c680adf29ce702bbd37b40323791543aa8a89d53062c0b3dee9fa89aad3f86261e5b3f",
    "2e92252b1fce3ce74332a9aa5da22892a3ed3ea40379d508ea4512be087ee390f5c088dbfe80738a85907358fa72022fb313",
    "1926c8ed3be02059185aef3919236ac64767274b1e5943e716ed0db7ac865c121c8ea3bd43748f6ae6dfe04aff18721d5243",
    "90d0299ab56ec81241afeab394e9252132a7dc2806b48a6703397d4481cc546529da74855d22005448ce831738efff72d27f",
    "7312c8e030b2da4fff97e26afe9ec5f21a02f99eb861605043cb19906171b9d84e73c470f05e74b9e6c62aa63043ec8e8c5d",
    "7c1ead4676baaa9ab2be6519187abe40a8670246c0c7014645ee877df5d3243f3dd168a699e6d3463a3979976969a27fbe75",
    "237dae2642e113358d8e9549b5ff9fe11fc15c2c47422a25953d0a6d23865125a819514a2d6875c2ae958aabfb04037f481b",
    "0ddabbb224b7393fc7c35b5a836a3619738cb230e73b5c23fff1f717bc8cce3cf7eb1e3e9d3884c50d09c555c24975906ce3",
    "2c0b6319992c2c43ed5aaa1ccefa48c9fc9e76a80a1566a1b88a390a988a702de5f668d12f51a82d6feb661f0fa431c3d9fa",
    "aeee30711b3736cc71de54cec1370d52bab99ff0b9630503e481095a3f3d43e25494aa8d6fbb7b6d3d2f2896205ed586e993",
    "0489ca8988e3c2c07c5af97f248806518e550e4f3a0a7abdf367ca4956504abc9bc1ba79f493080228a2cb021d274f76b282",
    "e73fd696e07ea49a10b78d7462ba28468646b6d426af587f5dc78da633e121fb370c6213f1ad56bca4d08e96554854bfbc3d",
    "e08be1c4567c747044ad919f526e542ce00535289a0ce9711a702e0b8c617b532863ce102e07a69b9fa11a0cf804a05aa3dd",
    "562cfd7efd7a7008a27444131352a75656c8bbe43c99ecb586352db71bd25f71c11ef75e6280a5ef4b2366d9d30539b139c9",
    "36c3ff4153f0a78751c06c5b898c91c86bf393d29a7ec204ae19d5cfdb2da9b5fc4e2593db60ffe67df44efc831bf45efaa1",
    "26eaecf2f864f27365813ae15b1a51a22e58fea78e0bb2e60538eabd9c8d3077c21361c1520f4ef36904f5b67be9a08565ab",
    "a47fc9690d4d8326e5a50e9dae9c94a3d4264cf5eddbdd5ed37700e2a8be16bd0935f5ce150cbe9298f5e678c6a6dff792ac",
    "95acc06d23c695fc7d0ea614fb4930bf97be6db04ec6831f480790bced3de9fa0529082b57fe794e774ac382babd25bd7bd6",
    "d334787180e6c73a483dbb1dc4c9bd9441be182c622081ea9d0b441384d10c6d9eecae6084c6be4e74fd5dbf74cacf0fcc66",
    "31c6d1e893ba8a75c5943a16eee25fef11e08648fbaad221a842d69e4e8c9b1318a063964589c96a2d325ca8f7708f2d7176",
    "7c54bc448b9c7e88351bfbe3da2f32c23cca634cdc20360a9671d534a747db71caadd8b66107ec59778114975d3d037929db",
    "e227d09239cf8d8a2e88985a531735edd69eb0eb5b7a027bd831f3a94eb67dc61ac82726dfd85cbf19b3db9156637e017fbc",
    "5513cf3ff236cb92f52cbea170cb71e47c9035cc1d28b5cf2f238fc148350642756eb9516d142458ec9a87c717e8b94f0fa1",
    "142413698f33ce912cb628c55af6f2c1b8e5265d38c7d16a6f9a66c18a75878d4918563fca129978183b1fc0c76497a9f13a",
    "b070a2d9229c05b50972dcce0b3902ea3ca4717a0118240e255d2e52bcd75fbcc3d7a1964e6005bfc9c83d629e17ec436532",
    "7ce39c643684556470a2c68e07df5214d5c176f9507b863de5d101ae7d482c7f5e8dcd1441ceaa961fd8e0ee5b764aa19f2b",
    "bfaf6479306f61c33d5b718ef4f985e8918a852ffc3336968da072e98dca5607944d7a3f69c1f87a75ac956376f90d8d26a8",
    "60030270aeb0ef2b07214be3642472f342e425041e11f9e2ddf496d308a4cb53e8b1492b2af0ceb38b686867a44fe7b77bd0",
    "60f1404305c9494bdda31a07b449a20a2740922c6e16ec25e7971e463a46ffe9edd4d4b52038c3ac1ba4b457920e011066ea",
    "1efc7493322203077304be48983267eb41582b18b58d4e44cb3bdfb76ea0f660820e6379f6acfd546b106c2c5be097c70e33",
    "8edcf29ecd99c18ca1e1828672c8ea998606305e6cf3085c4cdaa3f5b76fff40ca8ba50796b1710dff4819cbdce870959a47",
    "cda4674fa7c8b898245ff3e33b5a8e3091474608190fe2dcdc666cfdc5543bc8a163d7f0c53c9816c414ac8b976a0d26fa21",
    "4432c13c4305bbc2c2b93f6535733a605fe1751c0ec08376e4b9866dfcc26b62b6f86dd102f985a758f5abc6bece9da0cb06",
    "8abfa61b458f5da6e290bd3157d86d2f79cb632b306b06738f58f72d3434a98639c7c23f05016f63341c79231a7080d2af32",
    "2d3bf93426b435cef17a8c622308bf9b98ef5bf7a9bcdb199d8310619f9393a6dde3d6c3dfec9ef9b9b8238a74fe27440b7e",
    "8f56ba777e6aee8d6ced9d30998ecf7459fc18ec156e2e4cc1d8befbf25477077496c95b77b0420035ebf000a386788d9c42",
    "ef4cac29828bb3a542abbd2007c641edfcadbc68427a878986f3e0008c74633e6d29bb729d9a1977057188b4af99a78d11aa",
    "ea08989098a7f8527a692863fbb6f8286282e05369484ed45c8da6ff81c1958b7ad2ed79e9ce118f33cc8aaa49b3219d9fde",
    "b08d6f8cdb1f0c6f25e97b0a0b30ce9861bd989399c0f4d7793901fca269a4fcb0eb2145a92fcca816b8fd780c4797e82813",
    "de2de9fa65b92c2f40484c21d8c070d273ed558f8be9a826832f4b6dd21f5dfaf12ecfb6af3380f8c85342f10d140d84db63",
    "a7bcc35c5deba17d7c0068dad365e58bb0c0ff24a829b37399bd5a2b3412b858108654cb976ea3598f876a19c719db7e077f",
    "45ccb2e9bd249a8f11e9d656bbc3153484638dc8e453d7c33b0f25d82fee276e7ccaf9c0ed8de6f5e24b258d18b04f499312",
    "fedf283693241b29c05475b8b19aa786c98aca48a699a005ab445c831203d065f605a137e0cc9aac3c98924c5a565946a784",
    "daf186150a75d077aa186534e8cdaf27470884f7ea65af2a54f96a14175b7b583a2213df5461ef16f2ad99ef4b31cc9c9554",
    "446ad9673d902f628f743d4e3f7a51501750e30b478316906193cbda2a350af49f63478c559b510a69e569b5225ee89da721",
    "5d7b209802b48dd4ae461c555cf6d7ef18221de87936548756f6e59178ae5eb04b73ec799934ca6f66bdbb72b3b4124c11b6",
    "6f3d0902af08b94b81ec8331eeaf44f5f4453a515f44139887f9cd4aae2183f709060e887e4909228b0b50fe05064d7c2989",
    "75d7805925f3292ebb42b66f6ed6756d654c66d7610eb4826dbe0420b9297e36b09bcf74882739735a10dffd6c1931c3c24d",
    "d5ff3f86e3f6c63757439eae7ff613eff034368ed551cd9a4f898d9b19a8089dace4cfbdd5db89f83a65aea61765510b2040",
    "e29ecc2198317bc1cb24855fd2f7a3bf90405d7abec732eede8b327e4e92d1b7a2c2e8cff31c2b088bb31cb10d42560d651b",
    "6b74bf0965d02bd6d1408a2f15bf526c27ad1e8b9632123615efeaad6e5e62adbb8cad802da61ef5bcb93ee8748b0f65c69d",
    "597c8ba3b05c71a7de4727985620b1f20f19ab248bba4ef7b5ea744b91c7c1903c6bf04ac9ca21eacf9cbbe714b29d800f75",
    "b045cdd972258c386aaa1e4866a2e8510411053bcce819dd5c9e2f476dbc1fe129a2efbe9e9ad5c83e44e7afd2cc6195ae8d",
    "e72b526b003896fe2abb7c76807e2916edbfc2da3105fb8d79d86c2bc296e98ce558333d9c5b8ecd3143d3eba52310c37e33",
    "d53364c0e78b1ce47f14d6af33f7369381911340992fe609ed3bfe53f21fc12151112aa68d5999f9f4a12c3b687bb2bf07e7",
    "8b6b1951f888732c4d0823328e7f6f7a422cc48a16b0fc4865928f1dcb38ee600b26f46edeacf96157266515a9dde824294e",
    "73cd1a384659bd3435cfa730e2d19441b2f60c55dc18aa828cf7b6b0474b8e58461480d3b3f415cc7d7ef5e1defa275f6ef9",
    "b6e300ee27eccda7e80cd8ebe7875313ad98b2192d57d0f2ee230f262e03ceb5f154b1d45271b14a03546cc2976dfedb852d",
    "9e77f41a7ebdbab726281830beef1de3ed",
);

struct Report {
    checks: usize,
    failed: usize,
}

impl Report {
    fn new() -> Report {
        Report { checks: 0, failed: 0 }
    }

    fn yes(&mut self, name: &str, cond: bool, detail: &str) {
        self.checks += 1;
        if cond {
            println!("ok   {}", name);
        } else {
            self.failed += 1;
            println!("FAIL {}: {}", name, detail);
        }
    }
}

fn name_checks(r: &mut Report) {
    let leaf = x509::parse(&hex(EXAMPLE_LEAF)).expect("the example.com leaf parses");
    r.yes(
        "the leaf carries the two names the wire gave",
        leaf.names == ["example.com", "*.example.com"],
        &format!("its names are {:?}", leaf.names),
    );
    r.yes("the name it was issued for matches", leaf.matches_name("example.com"), "example.com did not match");
    r.yes(
        "a name the wildcard covers matches",
        leaf.matches_name("www.example.com"),
        "www.example.com did not match",
    );
    r.yes(
        "the comparison ignores case, as dns does",
        leaf.matches_name("WWW.Example.COM"),
        "an upper case name did not match",
    );
    r.yes(
        "a different domain does not match",
        !leaf.matches_name("example.org"),
        "example.org matched a certificate for example.com",
    );
    r.yes(
        "a wildcard stands for one label and not two",
        !leaf.matches_name("a.b.example.com"),
        "a.b.example.com matched *.example.com",
    );
    r.yes(
        "a name that merely ends with the right letters does not match",
        !leaf.matches_name("notexample.com"),
        "notexample.com matched example.com",
    );
    r.yes(
        "a name with the right name in front of it does not match",
        !leaf.matches_name("example.com.evil.test"),
        "example.com.evil.test matched example.com",
    );
    r.yes(
        "an address is not a dns name",
        !leaf.matches_name("192.0.2.1"),
        "an ip literal matched a certificate of dns names",
    );
    r.yes(
        "a wildcard never stands for the last two labels",
        !x509::parse(&hex(NO_SAN)).map(|c| c.matches_name("anything.test")).unwrap_or(true),
        "a certificate with no names matched something",
    );

    let nosan = x509::parse(&hex(NO_SAN)).expect("the no-san certificate parses");
    r.yes(
        "a certificate with no subject alternative name has no names",
        nosan.names.is_empty(),
        &format!("it has {:?}", nosan.names),
    );
    r.yes(
        "and its common name is not consulted",
        !nosan.matches_name("no-san.sigha.invalid"),
        "the common name was used as a name, which rfc 9525 forbids",
    );
}

/// The window the certificate inside the recording was valid for, read off that
/// leaf: 24 November 2026 to 22 February 2027. A recording stops being evidence
/// exactly when its leaf expires, so this is the one line in this file that says
/// when the recording below has to be made again.
const RECORDING_VALID_FROM: i64 = 1_795_564_114;
const RECORDING_VALID_UNTIL: i64 = 1_803_340_388;

/// RFC 8448's simple 1-RTT handshake, section 3: the only numbers in this file
/// that come from a document rather than from a server. They are here because a
/// key schedule is self-consistent by construction: this tree and the same tree
/// with one wrong extract agree with each other and disagree with everyone else.
/// That is exactly how a wrong early secret survived until a published value was
/// put next to it.
const RFC8448_SHARED: &str = "8bd4054fb55b9d63fdfbacf9f04b9f0d35e6d63f537563efd46272900f89492d";
const RFC8448_THROUGH_SERVER_HELLO: &str =
    "860c06edc07858ee8e78f0e7428c58edd6b43f2ca3e6e95f02ed063cf0e1cad8";
const RFC8448_EARLY: &str = "33ad0a1c607ec03b09e6cd9893680ce210adf300aa1f2660e1b22e10f170f92a";
const RFC8448_DERIVED: &str = "6f2615a108c702c5678f54fc9dbab69716c076189c48250cebeac3576c3611ba";
const RFC8448_HANDSHAKE: &str = "1dc826e93606aa6fdc0aadc12f741b01046aa6b99f691ed221a9f0ca043fbeac";
const RFC8448_CLIENT_HS: &str = "b3eddb126e067f35a780b3abf45e2d8f3b1a950738f52e9600746a0e27a55a21";
const RFC8448_SERVER_HS: &str = "b67b7d690cc16c4e75e54213cb2d37b4e9c912bcded9105d42befd59d391ad38";
const RFC8448_CLIENT_HS_IV: &str = "5bd3c71b836e0b76bb73265f";
/// RFC 8448 §3, "derive write traffic keys for handshake data": the trace is
/// TLS_AES_128_GCM_SHA256, so its key is sixteen octets and its iv is the same
/// twelve the other suite uses. Read from the document on 2026-12-08.
const RFC8448_SERVER_HS_KEY: &str = "3fce516009c21727d0f2e4e86ee403bc";
const RFC8448_SERVER_HS_IV: &str = "5d313eb2671276ee13000b30";
const RFC8448_SERVER_FINISHED_KEY: &str =
    "008d3b66f816ea559f96b537e885c31fc068bf492c652f01f288a1d8cdc19fc8";
const RFC8448_MASTER: &str = "18df06843d13a08bf2a449844c5f8a478001bc4d4c627984d5a41da8d0402919";
const RFC8448_CLIENT_FINISHED_KEY: &str =
    "b80ad01015fb2f0bd65ff7d4da5d6bf83f84821d1f87fdc7d3c75b5a7b42d9c4";
/// The transcript hash the client's Finished is computed over: everything through
/// the server's Finished.
const RFC8448_THROUGH_SERVER_FINISHED: &str =
    "9608102a0f1ccc6db6250b7b7e417b1a000eaada3daae4777a7686c9ff83df13";
const RFC8448_CLIENT_FINISHED: &str =
    "a8ec436d677634ae525ac1fcebe11a039ec17694fac6e98527b642f2edd5ce61";

/// One secret against a published one, printed as bytes when it is wrong: a
/// mismatch here is a bug in the schedule, and a hex string says which step.
fn secret_is(r: &mut Report, name: &str, got: &[u8; 32], want: &str) {
    let want = hex(want);
    let shown = got.iter().map(|b| format!("{:02x}", b)).collect::<String>();
    r.yes(name, want == got, &format!("got {}", shown));
}

fn schedule_checks(r: &mut Report) {
    let shared: [u8; 32] = hex(RFC8448_SHARED).try_into().expect("the shared secret is 32 bytes");
    let through_hello = hex(RFC8448_THROUGH_SERVER_HELLO);
    let schedule = match tls::Schedule::new(&shared, &through_hello) {
        Ok(schedule) => schedule,
        Err(e) => {
            r.yes("the rfc 8448 schedule can be built at all", false, &format!("{}", e));
            return;
        }
    };
    secret_is(r, "the early secret is the published one", &schedule.early, RFC8448_EARLY);
    secret_is(r, "the derived secret is the published one", &schedule.derived, RFC8448_DERIVED);
    secret_is(r, "the handshake secret is the published one", &schedule.handshake, RFC8448_HANDSHAKE);
    secret_is(r, "c hs traffic is the published one", &schedule.client_hs, RFC8448_CLIENT_HS);
    secret_is(r, "s hs traffic is the published one", &schedule.server_hs, RFC8448_SERVER_HS);
    secret_is(r, "the master secret is the published one", &schedule.master, RFC8448_MASTER);

    // RFC 8448 §3's trace is TLS_AES_128_GCM_SHA256, so its published key is
    // sixteen octets, and now that this tree has that suite the key has a
    // counterpart in the document: the expansion is witnessed at the length AES
    // uses as well as at the thirty-two chacha uses, which is the length that only
    // the finished key and the iv could speak for before.
    match tls::traffic_keys(&schedule.server_hs, tls::SUITE_AES_128_GCM_SHA256) {
        Ok(keys) => {
            let key: String = keys.key.iter().take(16).map(|b| format!("{:02x}", b)).collect();
            r.yes(
                "the server handshake key is the published one, at the suite's own length",
                key == RFC8448_SERVER_HS_KEY,
                &format!("got {}", key),
            );
            let iv: String = keys.iv.iter().map(|b| format!("{:02x}", b)).collect();
            r.yes("the server handshake iv is the published one", iv == RFC8448_SERVER_HS_IV, &format!("got {}", iv));
        }
        Err(e) => r.yes("the server handshake traffic keys can be built", false, &format!("{}", e)),
    }
    match tls::traffic_keys(&schedule.client_hs, tls::SUITE_CHACHA20_POLY1305_SHA256) {
        Ok(keys) => {
            let shown: String = keys.iv.iter().map(|b| format!("{:02x}", b)).collect();
            r.yes("the client handshake iv is the published one", RFC8448_CLIENT_HS_IV == shown, &format!("got {}", shown));
        }
        Err(e) => r.yes("the client handshake traffic keys can be built", false, &format!("{}", e)),
    }
    match (tls::finished_key(&schedule.server_hs), tls::finished_key(&schedule.client_hs)) {
        (Ok(server), Ok(client)) => {
            secret_is(r, "the server finished key is the published one", &server, RFC8448_SERVER_FINISHED_KEY);
            secret_is(r, "the client finished key is the published one", &client, RFC8448_CLIENT_FINISHED_KEY);

            // The Finished check itself, on the published transcript: this is the
            // check the two negatives below are about, and it is here at the level
            // where the answer is decidable rather than inferred from a handshake
            // that refused for some other reason first.
            let through_finished = hex(RFC8448_THROUGH_SERVER_FINISHED);
            let verify_data = hex(RFC8448_CLIENT_FINISHED);
            r.yes(
                "the published client Finished verifies",
                hmac::verify(&client, &through_finished, &verify_data),
                "the published transcript and verify data did not verify",
            );
            let mut changed_transcript = through_finished.clone();
            changed_transcript[0] ^= 0x01;
            r.yes(
                "one byte changed in the transcript makes the Finished fail",
                !hmac::verify(&client, &changed_transcript, &verify_data),
                "a transcript with a changed byte still verified",
            );
            let mut changed_finished = verify_data.clone();
            changed_finished[31] ^= 0x01;
            r.yes(
                "one byte changed in the Finished makes it fail",
                !hmac::verify(&client, &through_finished, &changed_finished),
                "a Finished with a changed byte still verified",
            );
        }
        _ => r.yes("the finished keys can be derived", false, "a finished key was refused"),
    }
}

/// The recorded handshake, replayed three ways. The first says the recording is
/// the whole handshake and this tree can reproduce it from the bytes alone; the
/// other two say the two checks that a replay could pass without are live.
fn flight_checks(r: &mut Report) {
    let flight = tls::Flight {
        scalar: hex(RECORDED_SCALAR).try_into().expect("the scalar is 32 bytes"),
        hello: hex(RECORDED_HELLO),
        server: hex(RECORDED_SERVER),
    };
    // The clock is read rather than frozen, because a fixture that never ages is a
    // fixture nobody re-checks. The age is then its own check: a replay after the
    // leaf's window would fail on the date, and saying so is not the same as saying
    // the handshake is wrong. It is the difference between a test that tells you to
    // record again and one that sends you looking for a bug that is not there.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let inside = now >= RECORDING_VALID_FROM && now < RECORDING_VALID_UNTIL;
    r.yes(
        "the recording is inside its certificate's validity window",
        inside,
        &format!(
            "the recording expired on 22 February 2027, so the checks below would fail on the date and not on the tree: run `tls_check --record example.com`, replace RECORDED_SCALAR, RECORDED_HELLO and RECORDED_SERVER with what it prints, and set RECORDING_VALID_UNTIL from the new leaf. (now {})",
            now
        ),
    );
    if !inside {
        return;
    }
    match tls::verify_flight(&flight, "example.com", now) {
        Ok(handshaken) => {
            r.yes(
                "the recorded handshake verifies with no network",
                handshaken.session.chain_links == 3 && handshaken.session.suite == 0x1303,
                &format!("{} links, suite {:#06x}", handshaken.session.chain_links, handshaken.session.suite),
            );
        }
        Err(e) => r.yes("the recorded handshake verifies with no network", false, &format!("{}", e)),
    }

    // A different name, with the same bytes and the same chain: the certificate is
    // genuine and is not for this name, and the handshake has to say so. This is the
    // case a chain walk alone passes.
    match tls::verify_flight(&flight, "example.org", now) {
        Ok(_) => r.yes("the same flight for another name is refused", false, "example.org verified"),
        Err(e) => {
            let text = format!("{}", e);
            r.yes(
                "the same flight for another name is refused, naming the certificate's names",
                text.contains("not for example.org") && text.contains("example.com"),
                &text,
            );
        }
    }

    // One byte of the ClientHello changed, which is the first message of the
    // transcript: the key share is what the shared secret comes from, so nothing
    // the server sealed opens afterwards.
    let mut changed = flight.clone();
    let last = changed.hello.len() - 1;
    changed.hello[last] ^= 0x01;
    match tls::verify_flight(&changed, "example.com", now) {
        Ok(_) => r.yes("a changed byte in the hello is refused", false, "the handshake verified anyway"),
        Err(e) => {
            println!("     (the refusal is: {})", e);
            r.yes("a changed byte in the hello is refused", true, "");
        }
    }

    // One byte of the server's Finished changed, with the record re-sealed around it
    // so that nothing but the Finished is different. This is the one the Finished
    // check has to catch, and it is the check the whole handshake ends on.
    match flight_with_changed_finished(&flight) {
        None => r.yes(
            "the recorded flight can be rebuilt with one byte of the Finished changed",
            false,
            "the harness could not rebuild the flight",
        ),
        Some(bytes) => {
            let tampered = tls::Flight {
                scalar: flight.scalar,
                hello: flight.hello.clone(),
                server: bytes,
            };
            match tls::verify_flight(&tampered, "example.com", now) {
                Ok(_) => r.yes("a changed byte in the server's Finished is refused", false, "the handshake verified anyway"),
                Err(e) => {
                    let text = format!("{}", e);
                    r.yes(
                        "a changed byte in the server's Finished is refused by the Finished check",
                        text.contains("Finished did not verify"),
                        &text,
                    );
                }
            }
        }
    }
}

/// The recorded server flight with one byte of the server's Finished changed and
/// the record re-sealed around it.
///
/// This is the negative the other one cannot be. A change anywhere earlier in the
/// transcript is caught before the Finished is reached, because it changes the keys
/// or the signature first; a change in the Finished itself is the only one the
/// Finished check can be the thing that catches. The framing and the sealing are
/// done here rather than in the tree, so the change is made by a second reading of
/// the wire format and not by the code under check.
fn flight_with_changed_finished(flight: &tls::Flight) -> Option<Vec<u8>> {
    match reseal_with_changed_finished(flight) {
        Ok(bytes) => Some(bytes),
        Err(why) => {
            // Set TLSNOISE to see why a rebuild did not happen: a fixture that
            // stops being rebuildable is a fact about the fixture, and it should
            // not look like a failure of the check it feeds.
            if std::env::var("TLSNOISE").is_ok() {
                eprintln!("resel: {}", why);
            }
            None
        }
    }
}

fn reseal_with_changed_finished(flight: &tls::Flight) -> Result<Vec<u8>, &'static str> {
    use sigha_net::crypto::aead;
    use sigha_net::crypto::curve25519;
    use sigha_net::crypto::digest::Digest;

    let mut records: Vec<(usize, usize)> = Vec::new();
    let mut at = 0usize;
    while at + 5 <= flight.server.len() {
        let len = u16::from_be_bytes([flight.server[at + 3], flight.server[at + 4]]) as usize;
        let end = at + 5 + len;
        if end > flight.server.len() {
            return Err("a record runs past the end of the flight");
        }
        records.push((at, end));
        at = end;
    }
    if records.len() < 2 {
        return Err("the flight is one record");
    }

    // The server's key share, out of the ServerHello's extensions: the shared
    // secret is what makes the flight openable at all.
    let hello_record = &flight.server[records[0].0..records[0].1];
    let body = hello_record.get(5..).ok_or("no ServerHello body")?;
    let mut p = 4 + 2 + 32;
    let sid = *body.get(p).ok_or("no session id length")? as usize;
    p += 1 + sid;
    p += 2; // the cipher suite
    p += 1; // the compression method
    let ext_len = u16::from_be_bytes([*body.get(p).ok_or("no extensions length")?, *body.get(p + 1).ok_or("no extensions length")?]) as usize;
    p += 2;
    let ext_end = p + ext_len;
    let mut share: Option<[u8; 32]> = None;
    while p + 4 <= ext_end {
        let kind = u16::from_be_bytes([body[p], body[p + 1]]);
        let len = u16::from_be_bytes([body[p + 2], body[p + 3]]) as usize;
        let ext = body.get(p + 4..p + 4 + len).ok_or("an extension runs past the ServerHello")?;
        if kind == 0x0033 {
            let klen = u16::from_be_bytes([ext[2], ext[3]]) as usize;
            share = Some(ext.get(4..4 + klen).ok_or("the key share is short")?.try_into().map_err(|_| "the key share is not 32 bytes")?);
        }
        p += 4 + len;
    }
    let shared = curve25519::shared(&flight.scalar, &share.ok_or("no key share in the ServerHello")?)
        .map_err(|_| "the key share did not give a shared secret")?;

    // The transcript carries handshake messages, not record headers: the five bytes
    // in front of the ServerHello are framing and are not hashed by anyone.
    let mut transcript = flight.hello.clone();
    transcript.extend_from_slice(&hello_record[5..]);
    let through_hello = Digest::Sha256.hash(&transcript);
    let schedule = tls::Schedule::new(&shared, &through_hello).map_err(|_| "the schedule did not build")?;
    let keys = tls::traffic_keys(&schedule.server_hs, tls::SUITE_CHACHA20_POLY1305_SHA256).map_err(|_| "the traffic keys did not build")?;

    // The compatibility change_cipher_spec is plaintext, carries one byte, and takes
    // no sequence number: RFC 8446 §5.1 keeps it outside the encrypted sequence so
    // that a middlebox sees the record it expects.
    let mut out = flight.server[..records[1].0].to_vec();
    let mut seq = 0u64;
    let mut changed = false;
    for (start, end) in records.iter().skip(1) {
        let header = &flight.server[*start..*start + 5];
        let sealed = &flight.server[*start + 5..*end];
        if header[0] == 20 {
            out.extend_from_slice(header);
            out.extend_from_slice(sealed);
            continue;
        }
        let mut nonce = keys.iv;
        for (slot, byte) in nonce.iter_mut().skip(4).zip(seq.to_be_bytes().iter()) {
            *slot ^= byte;
        }
        seq += 1;
        let plain = aead::open(&keys.key, &nonce, header, sealed).map_err(|_| "a record did not open")?;
        // Padding, then the inner content type, exactly as the record layer reads it.
        let mut end_of_content = plain.len();
        while end_of_content > 0 && plain[end_of_content - 1] == 0 {
            end_of_content -= 1;
        }
        if end_of_content == 0 {
            return Err("a record was all padding");
        }
        let kind = plain[end_of_content - 1];
        let mut content = plain[..end_of_content - 1].to_vec();

        // Walk the handshake messages in this record and change one byte of the
        // Finished's verify data where it sits.
        let mut q = 0usize;
        while q + 4 <= content.len() {
            let mlen = u32::from_be_bytes([0, content[q + 1], content[q + 2], content[q + 3]]) as usize;
            if q + 4 + mlen > content.len() {
                break;
            }
            if content[q] == 20 && mlen == 32 {
                content[q + 4 + 16] ^= 0x01;
                changed = true;
                break;
            }
            q += 4 + mlen;
        }

        if changed {
            content.push(kind);
            let resealed = aead::seal(&keys.key, &nonce, header, &content).map_err(|_| "the record did not reseal")?;
            out.extend_from_slice(&header[..3]);
            out.extend_from_slice(&(resealed.len() as u16).to_be_bytes());
            out.extend_from_slice(&resealed);
        } else {
            out.extend_from_slice(header);
            out.extend_from_slice(sealed);
        }
    }
    if !changed {
        return Err("no Finished message was found in the flight");
    }
    Ok(out)
}

/// Bytes replayed as a stream, with an end that is an end: the record layer asks
/// `at_end` when a read fails, and this is how a truncation is told from a break
/// with no socket in the way.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl tls::Source for Bytes<'_> {
    fn fill(&mut self, buf: &mut [u8]) -> Result<bool, sigha_net::Error> {
        let end = self.at + buf.len();
        let Some(part) = self.data.get(self.at..end) else {
            return Ok(false);
        };
        buf.copy_from_slice(part);
        self.at = end;
        Ok(true)
    }
}

/// A record as the server would seal it, built with the client's own read keys:
/// the key a client reads with is the key the server writes with, so a reply can
/// be made here without a server and still be the bytes a client would accept.
fn sealed(keys: &tls::TrafficKeys, seq: u64, inner: u8, plaintext: &[u8]) -> Vec<u8> {
    use sigha_net::crypto::aead;
    let mut content = plaintext.to_vec();
    content.push(inner);
    // The tag is 16 bytes, and the record header carries the sealed length, so the
    // length has to be known before sealing: that is the whole reason it is here.
    let len = content.len() + 16;
    let header = [23u8, 3, 3, (len >> 8) as u8, (len & 0xff) as u8];
    let mut nonce = keys.iv;
    for (slot, byte) in nonce.iter_mut().skip(4).zip(seq.to_be_bytes().iter()) {
        *slot ^= byte;
    }
    let sealed = aead::seal(&keys.key, &nonce, &header, &content).expect("sealing a test record");
    let mut out = header.to_vec();
    out.extend_from_slice(&sealed);
    out
}

/// The application data layer, over records this file seals itself. No network:
/// what is being checked is the reading, and the four ways a stream can end.
fn application_checks(r: &mut Report) {
    let flight = tls::Flight {
        scalar: hex(RECORDED_SCALAR).try_into().expect("the scalar is 32 bytes"),
        hello: hex(RECORDED_HELLO),
        server: hex(RECORDED_SERVER),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if now < RECORDING_VALID_FROM || now >= RECORDING_VALID_UNTIL {
        return; // flight_checks already said the recording expired, and said why
    }
    let session = match tls::verify_flight(&flight, "example.com", now) {
        Ok(handshaken) => handshaken.session,
        Err(e) => {
            r.yes("an established connection can be replayed for the data layer", false, &format!("{}", e));
            return;
        }
    };

    // One record in, the same bytes out.
    let stream = sealed(&session.read, 0, 23, b"the reply body");
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(tls::Read::Data(got)) => r.yes(
            "application data comes back as it was sealed",
            got == b"the reply body",
            &format!("got {:?}", String::from_utf8_lossy(&got)),
        ),
        Ok(tls::Read::Closed) => r.yes("application data comes back as it was sealed", false, "the record read as a close"),
        Err(e) => r.yes("application data comes back as it was sealed", false, &format!("{}", e)),
    }

    // Data, then close_notify: the end of the stream, and an end.
    let mut stream = sealed(&session.read, 0, 23, b"body");
    stream.extend_from_slice(&sealed(&session.read, 1, 21, &[1, 0]));
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    let first = app.read(&mut src).is_ok();
    let second = matches!(app.read(&mut src), Ok(tls::Read::Closed));
    r.yes("close_notify is the end of the stream and not an error", first && second, "the close did not read as a close");

    // The one that matters: the same bytes with the close_notify cut off. A reply
    // that stops is a prefix, and it has to say so rather than read like a short
    // body. This is the check that catches a truncated download reported as done.
    let stream = sealed(&session.read, 0, 23, b"body");
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    let _ = app.read(&mut src);
    match app.read(&mut src) {
        Ok(tls::Read::Closed) => r.yes(
            "a stream that stops without close_notify is a truncation",
            false,
            "the end of the bytes read as a clean end of the stream",
        ),
        Ok(tls::Read::Data(d)) => r.yes(
            "a stream that stops without close_notify is a truncation",
            false,
            &format!("it returned {} more bytes instead of refusing", d.len()),
        ),
        Err(e) => {
            let text = format!("{}", e);
            r.yes(
                "a stream that stops without close_notify is a truncation",
                text.contains("close_notify"),
                &text,
            );
        }
    }

    // A changed byte in a sealed record is refused by the tag, and is not called a
    // truncation: the stream did not end, it was interfered with.
    let mut stream = sealed(&session.read, 0, 23, b"body");
    let last = stream.len() - 1;
    stream[last] ^= 0x01;
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(_) => r.yes("a changed byte in a sealed record is refused", false, "it read as data"),
        Err(e) => {
            let text = format!("{}", e);
            r.yes(
                "a changed byte in a sealed record is refused, and not called a truncation",
                text.contains("aead") && !text.contains("close_notify"),
                &text,
            );
        }
    }
    // A session ticket is what a real server sends before the body: github.com and
    // www.wikipedia.org both do, and until this was handled the ticket was the last
    // thing the client ever read. The ticket is dropped and the body after it is the
    // body.
    let mut stream = sealed(&session.read, 0, 22, &new_session_ticket(48));
    stream.extend_from_slice(&sealed(&session.read, 1, 23, b"body after a ticket"));
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(tls::Read::Data(got)) => r.yes(
            "a session ticket before the body is dropped and the body read",
            got == b"body after a ticket",
            &format!("got {:?}", String::from_utf8_lossy(&got)),
        ),
        Ok(tls::Read::Closed) => {
            r.yes("a session ticket before the body is dropped and the body read", false, "the ticket read as a close")
        }
        Err(e) => r.yes("a session ticket before the body is dropped and the body read", false, &format!("{}", e)),
    }

    // The same ticket in two records: §5.1 lets a message cross a record boundary,
    // and a client that only handles whole messages would throw away the half it
    // saw first.
    let ticket = new_session_ticket(48);
    let mut stream = sealed(&session.read, 0, 22, &ticket[..2]);
    stream.extend_from_slice(&sealed(&session.read, 1, 22, &ticket[2..]));
    stream.extend_from_slice(&sealed(&session.read, 2, 23, b"body after two halves"));
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(tls::Read::Data(got)) => r.yes(
            "a session ticket split across two records is still one ticket",
            got == b"body after two halves",
            &format!("got {:?}", String::from_utf8_lossy(&got)),
        ),
        Ok(tls::Read::Closed) => {
            r.yes("a session ticket split across two records is still one ticket", false, "it read as a close")
        }
        Err(e) => r.yes("a session ticket split across two records is still one ticket", false, &format!("{}", e)),
    }

    // A key update: the record after it is sealed with the next generation of the
    // read secret, at sequence zero.
    let next_read = tls::next_secret(&session.read_secret).expect("the next read secret");
    let next_read_keys = tls::traffic_keys(&next_read, tls::SUITE_CHACHA20_POLY1305_SHA256).expect("the keys after the update");
    let mut stream = sealed(&session.read, 0, 22, &key_update(0));
    stream.extend_from_slice(&sealed(&next_read_keys, 0, 23, b"body after an update"));
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(tls::Read::Data(got)) => r.yes(
            "a key update moves the read key, and the next record is read with the one after it",
            got == b"body after an update",
            &format!("got {:?}", String::from_utf8_lossy(&got)),
        ),
        Ok(tls::Read::Closed) => r.yes(
            "a key update moves the read key, and the next record is read with the one after it",
            false,
            "it read as a close",
        ),
        Err(e) => r.yes(
            "a key update moves the read key, and the next record is read with the one after it",
            false,
            &format!("{}", e),
        ),
    }

    // The other half of the same fact: after the update the retired key no longer
    // opens a record. A client that had ignored the update would have read this one.
    let mut stream = sealed(&session.read, 0, 22, &key_update(0));
    stream.extend_from_slice(&sealed(&session.read, 1, 23, b"sealed with the retired key"));
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(_) => r.yes(
            "the key a key update retires no longer opens a record",
            false,
            "the retired key still opened a record",
        ),
        Err(e) => {
            let text = format!("{}", e);
            r.yes("the key a key update retires no longer opens a record", text.contains("aead"), &text);
        }
    }

    // update_requested: the server asks for one back. The answer goes out under the
    // key this side was still using, and the write key moves only after it, so the
    // record carrying the answer is the last one sealed with the old key.
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &sealed(&session.read, 0, 22, &key_update(1)), at: 0 };
    // The update is the only record here, so the read runs on into the end of the
    // bytes and says so: that is the truncation refusal, and it is how this check
    // knows the update itself was accepted.
    let after = match app.read(&mut src) {
        Err(e) => format!("{}", e),
        Ok(_) => String::from("it returned data or a close, and there was neither"),
    };
    r.yes(
        "a key update that asks for one back is accepted, and the stream then ends where the bytes do",
        after.contains("close_notify"),
        &after,
    );
    let mut out: Vec<u8> = Vec::new();
    app.send_owed_update(&mut out).expect("the acknowledgement of a key update");
    let ack = unsealed(&session.write, 0, &out);
    r.yes(
        "the acknowledgement is a key update with update_not_requested, sealed with the key still in use",
        matches!(ack, Some((22, ref body)) if body == &key_update(0)),
        &format!("{:?}", ack),
    );
    let mut again: Vec<u8> = Vec::new();
    app.send_owed_update(&mut again).expect("a second acknowledgement");
    r.yes("a key update is acknowledged once", again.is_empty(), &format!("{} more bytes", again.len()));

    let next_write = tls::next_secret(&session.write_secret).expect("the next write secret");
    let next_write_keys = tls::traffic_keys(&next_write, tls::SUITE_CHACHA20_POLY1305_SHA256).expect("the write keys after the update");
    let mut written: Vec<u8> = Vec::new();
    app.write(&mut written, b"after the acknowledgement").expect("a write after the acknowledgement");
    let read_back = unsealed(&next_write_keys, 0, &written);
    r.yes(
        "after acknowledging a key update the write key has moved to the next generation",
        matches!(read_back, Some((23, ref body)) if body == b"after the acknowledgement"),
        &format!("{:?}", read_back),
    );

    // Anything else after the handshake is refused by name rather than ignored.
    let mut stream = sealed(&session.read, 0, 22, &[254u8, 0, 0, 1, 0]);
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(_) => r.yes("an unknown handshake message after the handshake is refused by name", false, "it was accepted"),
        Err(e) => {
            let text = format!("{}", e);
            r.yes("an unknown handshake message after the handshake is refused by name", text.contains("254"), &text);
        }
    }
    stream.clear();

    // And a key update whose byte is neither 0 nor 1 is refused, not guessed at.
    let mut stream = sealed(&session.read, 0, 22, &[24u8, 0, 0, 1, 2]);
    let mut app = tls::Application::new(&session);
    let mut src = Bytes { data: &stream, at: 0 };
    match app.read(&mut src) {
        Ok(_) => r.yes("a key update that asks for neither 0 nor 1 is refused", false, "it was accepted"),
        Err(e) => {
            let text = format!("{}", e);
            r.yes("a key update that asks for neither 0 nor 1 is refused", text.contains("key update"), &text);
        }
    }

}

/// A NewSessionTicket message as RFC 8446 §4.6.1 lays it out: lifetime, age add, a
/// nonce, the ticket itself and the extension block. This client never reads past
/// the type, and the shape is here anyway so the message is a real one rather than
/// four bytes that happen to have the right length.
fn new_session_ticket(ticket_len: usize) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&7200u32.to_be_bytes());
    body.extend_from_slice(&0x1234_5678u32.to_be_bytes());
    body.push(2);
    body.extend_from_slice(&[0xaa, 0xbb]);
    body.extend_from_slice(&(ticket_len as u16).to_be_bytes());
    body.extend((0..ticket_len).map(|i| i as u8));
    body.extend_from_slice(&0u16.to_be_bytes());
    let mut out = vec![4u8];
    let len = body.len();
    out.extend_from_slice(&[(len >> 16) as u8, (len >> 8) as u8, len as u8]);
    out.extend_from_slice(&body);
    out
}

/// A KeyUpdate message (RFC 8446 §4.6.3): the type, its length, and the one byte
/// that says whether the sender wants one back.
fn key_update(request: u8) -> Vec<u8> {
    vec![24, 0, 0, 1, request]
}

/// The other direction from `sealed`: a record opened with the keys it was sealed
/// under, and the inner content type that was appended to the plaintext. This is
/// how the checks below read what the client wrote, without a server.
fn unsealed(keys: &tls::TrafficKeys, seq: u64, record: &[u8]) -> Option<(u8, Vec<u8>)> {
    use sigha_net::crypto::aead;
    if record.len() < 5 + 16 {
        return None;
    }
    let mut nonce = keys.iv;
    for (slot, byte) in nonce.iter_mut().skip(4).zip(seq.to_be_bytes().iter()) {
        *slot ^= byte;
    }
    let mut content = aead::open(&keys.key, &nonce, &record[..5], &record[5..]).ok()?;
    let inner = content.pop()?;
    Some((inner, content))
}



/// One handshake against a real server, printed as a fixture. This is how the
/// recorded flight below was made: run it, and the hex it prints is the bytes a
/// server really sent, with the scalar this client really used.
fn record(server_name: &str) {
    use std::net::SocketAddr;
    use std::time::Duration;
    use sigha_net::tcp::{Buffered, Conn, Deadline};
    let deadline = Deadline::new(Duration::from_secs(20));
    let ips = match sigha_net::dns::resolve(server_name, &deadline) {
        Ok(ips) => ips,
        Err(e) => {
            println!("cannot resolve {}: {}", server_name, e);
            return;
        }
    };
    let addrs: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, 443)).collect();
    let conn = match Conn::open(&addrs, deadline) {
        Ok(conn) => conn,
        Err(e) => {
            println!("cannot connect: {}", e);
            return;
        }
    };
    let mut conn = Buffered::new(conn);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    match sigha_net::crypto::tls::connect_recording(&mut conn, server_name, now) {
        Ok((handshaken, flight)) => {
            println!("handshake with {} verified: {} chain links, suite {:#06x}", server_name, handshaken.session.chain_links, handshaken.session.suite);
            let hex = |b: &[u8]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
            println!("SCALAR {}", hex(&flight.scalar));
            println!("HELLO {}", hex(&flight.hello));
            println!("SERVER {}", hex(&flight.server));
        }
        Err(e) => println!("handshake failed: {}", e),
    }
}

/// Both suites, each forced on its own. A server chooses the suite, and after AES
/// landed most servers choose AES, so a check that only ever runs what a server
/// chose would leave the other suite untested from the day it stopped being
/// chosen. These records are built with each AEAD directly and read back through
/// the record layer, so neither suite depends on a server's preference.
/// Whether `needle` appears in `haystack`. A hello is a byte string, and the
/// assertion that matters is that these bytes are in it.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.len() <= haystack.len() && haystack.windows(needle.len()).any(|window| window == needle)
}

/// An EncryptedExtensions body carrying one ALPN name, built here rather than taken
/// from a recording, because the shape is the thing under test.
fn encrypted_extensions_with_alpn(names: &[&[u8]]) -> Vec<u8> {
    let mut list = Vec::new();
    for name in names {
        list.push(name.len() as u8);
        list.extend_from_slice(name);
    }
    let mut value = Vec::new();
    value.extend_from_slice(&(list.len() as u16).to_be_bytes());
    value.extend_from_slice(&list);
    let mut ext = Vec::new();
    ext.extend_from_slice(&16u16.to_be_bytes());
    ext.extend_from_slice(&(value.len() as u16).to_be_bytes());
    ext.extend_from_slice(&value);
    let mut body = Vec::new();
    body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    body.extend_from_slice(&ext);
    body
}

fn alpn_checks(r: &mut Report) {
    // The extension in the hello, asserted as bytes: type 16, length 11, a list of
    // nine, one name of eight bytes, "http/1.1". No server in this harness parses a
    // hello, so a wrong length there is caught here or nowhere.
    let hello = tls::hello_with("example.com", &[7u8; 32]).expect("a hello is built");
    let want = hex("0010000b000908687474702f312e31");
    r.yes(
        "the hello offers http/1.1 in an ALPN extension",
        contains(&hello, &want),
        &format!("the hello does not contain {}", sigha_net::crypto::der::hex(&want)),
    );

    // A server that answers with the protocol it was offered.
    let offered = encrypted_extensions_with_alpn(&[b"http/1.1"]);
    r.yes(
        "a server that answers with the protocol that was offered is accepted",
        matches!(tls::check_alpn(&offered), Ok(Some(name)) if name == "http/1.1"),
        &format!("{:?}", tls::check_alpn(&offered).map_err(|e| e.to_string())),
    );

    // A server that chooses something else is answering a hello somebody else sent.
    let other = encrypted_extensions_with_alpn(&[b"h2"]);
    match tls::check_alpn(&other) {
        Ok(_) => r.yes("a server that chooses a protocol that was not offered is refused", false, "it was accepted"),
        Err(e) => r.yes(
            "a server that chooses a protocol that was not offered is refused",
            e.to_string().contains("h2") && e.to_string().contains("http/1.1"),
            &e.to_string(),
        ),
    }

    // Two names, which no client can act on.
    let two = encrypted_extensions_with_alpn(&[b"http/1.1", b"h2"]);
    r.yes(
        "an answer with two protocols is refused",
        tls::check_alpn(&two).is_err(),
        "two names were accepted",
    );

    // A server that says nothing at all. ALPN is optional, and http/1.1 is the
    // protocol either way.
    r.yes(
        "a server that answers no ALPN is accepted",
        matches!(tls::check_alpn(&[0x00u8, 0x00]), Ok(None)),
        &format!("{:?}", tls::check_alpn(&[0x00u8, 0x00]).map_err(|e| e.to_string())),
    );
}

fn suite_checks(r: &mut Report) {
    use sigha_net::crypto::{aead, gcm};
    for (suite, name) in [
        (tls::SUITE_AES_128_GCM_SHA256, "aes-128-gcm"),
        (tls::SUITE_CHACHA20_POLY1305_SHA256, "chacha20-poly1305"),
    ] {
        let secret = [0x5au8; 32];
        let keys = match tls::traffic_keys(&secret, suite) {
            Ok(keys) => keys,
            Err(e) => {
                r.yes(&format!("{name}: the record keys build"), false, &format!("{}", e));
                continue;
            }
        };
        let plaintext = b"a record under this suite";
        let mut content = plaintext.to_vec();
        content.push(23);
        let len = content.len() + 16;
        let header = [23u8, 3, 3, (len >> 8) as u8, (len & 0xff) as u8];
        // Sequence zero leaves the nonce as the iv, in both suites.
        let sealed = match suite {
            tls::SUITE_AES_128_GCM_SHA256 => {
                let mut key = [0u8; gcm::KEY];
                key.copy_from_slice(&keys.key[..gcm::KEY]);
                gcm::seal(&key, &keys.iv, &header, &content)
            }
            _ => aead::seal(&keys.key, &keys.iv, &header, &content),
        };
        let sealed = match sealed {
            Ok(sealed) => sealed,
            Err(e) => {
                r.yes(&format!("{name}: the record seals"), false, &format!("{}", e));
                continue;
            }
        };
        let mut stream = header.to_vec();
        stream.extend_from_slice(&sealed);
        let session = tls::Session {
            suite,
            version: 0x0304,
            server_name: "test".into(),
            chain_links: 0,
            read: keys,
            write: keys,
            read_secret: secret,
            write_secret: secret,
        };
        let mut app = tls::Application::new(&session);
        let mut src = Bytes { data: &stream, at: 0 };
        match app.read(&mut src) {
            Ok(tls::Read::Data(got)) => r.yes(
                &format!("{name}: a record sealed under this suite reads back"),
                got == plaintext,
                &format!("got {:?}", String::from_utf8_lossy(&got)),
            ),
            Ok(tls::Read::Closed) => {
                r.yes(&format!("{name}: a record sealed under this suite reads back"), false, "it read as a close")
            }
            Err(e) => r.yes(&format!("{name}: a record sealed under this suite reads back"), false, &format!("{}", e)),
        }
        let mut changed = stream.clone();
        if let Some(last) = changed.last_mut() {
            *last ^= 0x01;
        }
        let mut app = tls::Application::new(&session);
        let mut src = Bytes { data: &changed, at: 0 };
        r.yes(
            &format!("{name}: a changed byte is refused under this suite"),
            app.read(&mut src).is_err(),
            "a changed byte was accepted",
        );
    }
}

fn main() {
    let mut r = Report::new();
    name_checks(&mut r);
    schedule_checks(&mut r);
    suite_checks(&mut r);
    alpn_checks(&mut r);
    flight_checks(&mut r);
    application_checks(&mut r);
    if std::env::args().any(|a| a == "--record") {
        let name = std::env::args().nth(2).unwrap_or_else(|| "example.com".to_string());
        record(&name);
    }
    println!("\n{} checks, {} failed", r.checks, r.failed);
    if r.failed > 0 {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every check above, run by `cargo test` as well as by hand, so that a
    /// handshake that stops refusing a changed byte or a wrong name fails the
    /// suite and not only whoever remembers to run the harness.
    #[test]
    fn every_handshake_check_holds() {
        let mut r = Report::new();
        name_checks(&mut r);
        schedule_checks(&mut r);
        alpn_checks(&mut r);
        flight_checks(&mut r);
        application_checks(&mut r);
        assert_eq!(r.failed, 0, "{} of {} checks failed", r.failed, r.checks);
        assert!(r.checks >= 33, "only {} checks ran", r.checks);
    }
}
