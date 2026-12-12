//! Development harness: the certificate reader, the chain walk, and the five
//! negatives that a handshake failure is actually made of.
//!
//! Not part of the app. The certificates below were made by the openssl binary on
//! this machine, which is a measuring instrument outside the tree: it produces the
//! bytes the reader is tested on and nothing it produces ships. There are seven of
//! them, and the shape is the point:
//!
//!   rootA  self signed, CN=Sigha Test Root, key A
//!   rootB  self signed, the same subject name, key B
//!   int    signed by rootA, CN=Sigha Test Intermediate
//!   leaf   signed by int, CN=leaf.example
//!   leafPss the same leaf, signed by int with RSASSA-PSS over SHA-256
//!   leafB  signed by rootB, so its issuer name is rootA's subject name
//!   leafD  an ordinary leaf signed by rootA, CA:FALSE, so its basicConstraints is
//!          an empty SEQUENCE
//!
//! Two roots with one name and different keys is not a contrivance: it is what a
//! cross signature looks like, and it is what the fourth and fifth negatives need.
//!
//! leafD is here because the first six were unrepresentative: every one of them is
//! either a CA or carries a basicConstraints with a field in it, so the reader was
//! only ever exercised on the shapes its author had in mind. An ordinary leaf says
//! CA:FALSE, which DER writes as an empty SEQUENCE, and the reader refused it at
//! the peek before the first field. Six certificates that all look alike are not
//! coverage, and the seventh is the one that found it.
//!
//! The five negatives, in the order the owner gave them:
//!
//!   1. a signature that verifies over a different TBS than the one presented:
//!      the leaf's own tbs with the PSS certificate's signature on it;
//!   2. a length that claims more bytes than the buffer holds: the certificate
//!      truncated;
//!   3. a length that claims fewer, leaving a second object behind it: the outer
//!      length shortened by two;
//!   4. an issuer name that matches and a signature that does not: leafB against
//!      rootA;
//!   5. a signature that is valid but whose anchor key is not the one that signed
//!      it: the leaf and its intermediate presented with rootB bundled, where the
//!      last link verifies under rootA's key and under nothing else.
//!
//! Each one is refused, and the check asserts which refusal, because a refusal is
//! only worth having if it is the one that was asked for.
//!
//!   cargo run -p harness --features checks --bin x509_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::x509::{self, Certificate};

/// rootA.der, 877 bytes, sha256 25b642152062df3fed18eba92fd9f53ef47877d15422f6eb2bbef8afb585efa6
const ROOT_A: &str = concat!(
    "3082036930820251a003020102021427c07b7639c28463d891b90d3c4644e5ae238e93300d06092a864886f70d01010b",
    "0500303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c",
    "0f5369676861205465737420526f6f74301e170d3236313230383036313933325a170d3336313230353036313933325a",
    "303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f53",
    "69676861205465737420526f6f7430820122300d06092a864886f70d01010105000382010f003082010a0282010100b2",
    "a45e311f1d3ebe74e8d1d85696adfc533564fc25c872473e020c940db2e44b5f78a79c0432367117d6ee823e6f614de7",
    "c09954a12e9e0cc5b4324eec1a7c13d18106ddbffc63fc844e482ddcb4a52094fcaf64cc9c22b8f2a56393684bed79e9",
    "f39d7a544a3b32a29fe5bc4824403de9d1ac648e300552231c890872a472a7e40f23efaf636aab20e5744254b989f401",
    "87c6ab420472ed0ef7a4723a4c4b1ace9724436b28c8f2961fa65f853e60766d81031775ac262ae542e70f100ec66c20",
    "8bfb80c8082839e43a11c143965b8508163616a843b68fbb2e15e43928b018a5f5606fe167987ed0decec3fc9e77b9de",
    "909041c9facc9fa501ae70b96b72a10203010001a3633061301d0603551d0e0416041479ee9b2244a8c013272ddd42bb",
    "ead44d7c80f868301f0603551d2304183016801479ee9b2244a8c013272ddd42bbead44d7c80f868300f0603551d1301",
    "01ff040530030101ff300e0603551d0f0101ff040403020106300d06092a864886f70d01010b050003820101003d6ce9",
    "594990394d13b73ecbe168a10e8dd3c44426a1f222be473255e6d10ebd005c3201d5e29dcffad7238f7f1e29d9dfdbfd",
    "90ac7986fa1919ca54fdae4c16d43d814c566fb008b7e37060f2c355c478d3340af6bb4572f66cf6b8a8275571c7c288",
    "d22a0110f952ec6f28d6e6c72a48c0205924881901feee558de51e778f2bb085d61901d34ed6d90ed8656f56c8775f52",
    "4e8a24527202ad1e09798848488527e588911e4b2d37248e53abab676b212a725945ce8ac2854de9192c5a1eec280807",
    "8ee1f22862c5f1b0fb90ff1a44a37fc8532b35a2f114b5710fd5372fbc6241fc500bb017707ffb5a82ae0b07c341b70d",
    "c4821cb94bb75e06d869843d22",
);

/// rootB.der, 877 bytes, sha256 7fa7240dd4259d6b192ab116c545653f8b640c03706e91a0efe30c1e3f7af344
const ROOT_B: &str = concat!(
    "3082036930820251a00302010202141db5754372273efceb87d825aa48a7b9375f945d300d06092a864886f70d01010b",
    "0500303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c",
    "0f5369676861205465737420526f6f74301e170d3236313230383036313933335a170d3336313230353036313933335a",
    "303c310b300906035504061302454731133011060355040a0c0a536967686120546573743118301606035504030c0f53",
    "69676861205465737420526f6f7430820122300d06092a864886f70d01010105000382010f003082010a02820101009b",
    "14f47f5f982f571303e11c90b49831634108753f4db04e9548301954ef58a24a7d7bdc916cd828135a4c367fb7592fb1",
    "e40906bfd9635b2dc3c4e4ec4ab33a5fa4ade982593820c690b19e00ac57feb8876d65db7ee54b8ff372575c834cf613",
    "8b5d505a38a76d26785c517acea37df89e0f8b0d55d6682017e968c12a8269d6ddcf669b5cb7d2a1966fdbfbd1ff97bb",
    "f55f350c90159cb9fd66b025fb320077844f913719d7aab00691abc93f1d322d3d9b4180a64d0c7f8a0343516297c904",
    "134173e7ff329846de95ad0fe31f3ad0bf50fc05c84d26631332c861fb334dd9b66e56b147fc7632d33de5e10765d25a",
    "6bac6f4cff3947556db0e1dc4396d10203010001a3633061301d0603551d0e041604147a2c311d6945873dd635622991",
    "fa238e0ee8ad2f301f0603551d230418301680147a2c311d6945873dd635622991fa238e0ee8ad2f300f0603551d1301",
    "01ff040530030101ff300e0603551d0f0101ff040403020106300d06092a864886f70d01010b050003820101009a3ed1",
    "aed123023fc5bf9e02c3306fcf582f42a84de2ccca95106e06c5067a6c0ba28062d17ba93c3dd425359c84857836e858",
    "8e23007a8d1324e21babbe881144bd0fa7b55ff61dd66a8ab093e1e0a963fa78c0902051e5f27aeb4e19f6adbec5c5ab",
    "502ce40ea5101278077d2fea755ff8ccc5bc7782f8657897b683a0c08724fdf5b9051d4f037fb857157693998c8220d7",
    "f06e352299394354b478d06c0a3d764838924b81aaf9e5f6676e6d57653eb644fbdc83aa8ac81aa3b44a3ba34f3b5f01",
    "ca8e779c5ead76c8215988327344bd05f4ff9c370d240520297ecb7ea7fbe8af331c4cf1d5eb92a3f2b282921e763fc2",
    "a4294d5c2c6119af778f8647d3",
);

/// int.der, 866 bytes, sha256 84ef570ebcc5ea2182a58481f7f74850fdba1d3af18c8de11a263b16bdebd140
const INT: &str = concat!(
    "3082035e30820246a003020102020102300d06092a864886f70d01010b0500303c310b30090603550406130245473113",
    "3011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205465737420526f6f74301e17",
    "0d3236313230383036313933335a170d3335303232343036313933335a3044310b300906035504061302454731133011",
    "060355040a0c0a536967686120546573743120301e06035504030c175369676861205465737420496e7465726d656469",
    "61746530820122300d06092a864886f70d01010105000382010f003082010a0282010100f1c392199b64b680812cad36",
    "ee18d25b5679e00467ee5390c8dec316e439d356e01f8672166b2fac0e68fcffe91fcfe30b3a444c0b5b86bc87dd1618",
    "864cca90c830533e0cd2bb28e99d07a1937a65f2fde4dfb968c03c54ba320816a22cc70750c099f7a14de4b3b937c390",
    "7a9d125b71f2c674c26a0e43146485af6016a4bf14c08c80fab5f15fbb183f7abf8cb280e56f7ffb2106e49eda87184c",
    "d049c26a71b1f323b986435bb2e37bb54693d6bacfd0332e864dce2663fa397b4969f5ee70c21895762874f7557af520",
    "d3fbc942b1a5ce76fbc5aad3b01c2888d12937dc8ebc84ced6c1cb2cd43c1621aeed8b6f9633ccd94c37d46d8e34773f",
    "43c1264f0203010001a3633061300f0603551d130101ff040530030101ff300e0603551d0f0101ff040403020106301d",
    "0603551d0e041604140b0a98798120452f40682d6f2d7520e4dfddd951301f0603551d2304183016801479ee9b2244a8",
    "c013272ddd42bbead44d7c80f868300d06092a864886f70d01010b0500038201010011bb6352b8d95c0f972fbc746d66",
    "91defe582de5257f7ec0f6edf4d40123cbee1c35b9e7dcbc39419a47b87636f6090ef64c8f6faa6534640a86d3b14bf0",
    "1fa66b8d0152ffb3735d78a3d21a254c66f3b3e20ee0cc2c6dcfe421903c7f399faa3e128e0704a3bad6dc08f2280107",
    "06abaf7ce8d5d8f33790ea3bdda5f1554a396a369b984ec2b7d28dd229bc71eb0a57221dc3ae5fcb5ac22275196d9ea9",
    "a586ce240d2113de80f07cba1178888331369de59c645b61b37d3ca7a3bc7deed8d797d91c014a88b61b5d161d5e84d4",
    "c94494e701bd0ef618b90f8c461f6ac38bb951df6ad83f3d85542b89c003b04fd0281dfb821b80eea647c617edaf7eab",
    "727a",
);

/// leaf.der, 723 bytes, sha256 57af867bde61a1b650afe45585ecebe2bab0539cfe9ac4c97066df69d00cdd11
const LEAF: &str = concat!(
    "308202cf308201b7020107300d06092a864886f70d01010b05003044310b300906035504061302454731133011060355",
    "040a0c0a536967686120546573743120301e06035504030c175369676861205465737420496e7465726d656469617465",
    "301e170d3236313230383036313933335a170d3239303930333036313933335a30173115301306035504030c0c6c6561",
    "662e6578616d706c6530820122300d06092a864886f70d01010105000382010f003082010a0282010100bd198ffb5b4f",
    "e9c8d1069dc9003fa1ec9941d339dbd3cce6673cd80c5cb031233590ae9d512e108975930896e2d3488bfc94efc968d9",
    "4034a196fcc6755b20ca47e4180711d26826a2ca29557190cc267d1a870580ed3caebd6aae40a3a2c8f10f41be4494a8",
    "ced27ffa3e9d10647b94c7de4c9200f377cd69321c16ec85558a292dd1cd5fb848af6204aa22b2d0ea6bafd1268c541d",
    "e896ca843fde284efa9c5b1c796755e826773aa8219cfbb19ab068e26048adb904dd2f5537d8310156c21757cb85786e",
    "b21c3310041dcef1091b31bea18f3da09bf67c17b4f9b01d271e366b237366840d34b5c44bf34bc287bc12fabcd581d5",
    "1704194d7368df54af870203010001300d06092a864886f70d01010b05000382010100cb717d89454e0dba4bfbb314cf",
    "50ba7d94fff037557e11ddaeda220a01f2ef86dbc6af3aa3756080c286347a8f49b495cfe84ba295ba450c10cbb25706",
    "3995e7c9359aa98d5006f6aaab7e56bb61845f96245110c1a68eac19af686f9efd03c191c5e7fe82c51598d626ab7cd2",
    "e5bf985d85a07ce06995cdbd1b43b1439912ed4b653047b0d315c50cce11bf2f75fd8f6bfda5b20c6a381c7fa28eedc5",
    "50dd403ebbfb12f34223231731cf92e96d8cd3aa0df6741c4bdbefbb3ef24885af2157688a69946e787058f6d9c9e8a7",
    "72315c8f3b096d58e68012643541e5a89572e9ca4f964c4b0e3f6ee49a5c72c8b071b760bc12a97ae501cd7f04c869b2",
    "a3c9b7",
);

/// leaf_pss.der, 827 bytes, sha256 f6f48729de46ec9f44a7264f02b02b6037fb00e5242e1014d13a42988f2a62dc
const LEAF_PSS: &str = concat!(
    "30820337308201eb020108304106092a864886f70d01010a3034a00f300d06096086480165030402010500a11c301a06",
    "092a864886f70d010108300d06096086480165030402010500a2030201203044310b3009060355040613024547311330",
    "11060355040a0c0a536967686120546573743120301e06035504030c175369676861205465737420496e7465726d6564",
    "69617465301e170d3236313230383036313933335a170d3239303930333036313933335a30173115301306035504030c",
    "0c6c6561662e6578616d706c6530820122300d06092a864886f70d01010105000382010f003082010a0282010100bd19",
    "8ffb5b4fe9c8d1069dc9003fa1ec9941d339dbd3cce6673cd80c5cb031233590ae9d512e108975930896e2d3488bfc94",
    "efc968d94034a196fcc6755b20ca47e4180711d26826a2ca29557190cc267d1a870580ed3caebd6aae40a3a2c8f10f41",
    "be4494a8ced27ffa3e9d10647b94c7de4c9200f377cd69321c16ec85558a292dd1cd5fb848af6204aa22b2d0ea6bafd1",
    "268c541de896ca843fde284efa9c5b1c796755e826773aa8219cfbb19ab068e26048adb904dd2f5537d8310156c21757",
    "cb85786eb21c3310041dcef1091b31bea18f3da09bf67c17b4f9b01d271e366b237366840d34b5c44bf34bc287bc12fa",
    "bcd581d51704194d7368df54af870203010001304106092a864886f70d01010a3034a00f300d06096086480165030402",
    "010500a11c301a06092a864886f70d010108300d06096086480165030402010500a2030201200382010100e6132c005c",
    "922dd844af105075ec62f2861664916997a8e48726089e574c9e7449ac4f4e62625c5d6847aee86c5c63804cf6311527",
    "b5d3e54f4ff030dcf92c8f53c356fc74c6179d96ce808e34ad2738cf07f13e6976d0feafd589ce3b301e4e0b785a983c",
    "0a1174dc174a0433f37a0e3bbddad3d3d79c6f9c2f23a1998dd702f1a1913c5e30eddefb2ab3f08909d619afecd1cfef",
    "c541c4e3905acc60656102fdc742680d17daa1aeccaaaa000d8b48debf02932f9700f10a8dbfe84dd7d2245a51ae46ab",
    "9c6d756157b41f88633228aec361184d61dc7f410fd9e63205758dbc7a74d768032fbdb2f1bb187b4859476bcf3c38dc",
    "0957e3a038c08ef84b5d2e",
);

/// leafB.der, 715 bytes, sha256 499393965ee13ee80912be95ef5cc42d4221335555db42318d21eb809c4c8ca8
const LEAF_B: &str = concat!(
    "308202c7308201af020109300d06092a864886f70d01010b0500303c310b300906035504061302454731133011060355",
    "040a0c0a536967686120546573743118301606035504030c0f5369676861205465737420526f6f74301e170d32363132",
    "30383036313933335a170d3239303930333036313933335a30173115301306035504030c0c6c6561662e6578616d706c",
    "6530820122300d06092a864886f70d01010105000382010f003082010a0282010100bd198ffb5b4fe9c8d1069dc9003f",
    "a1ec9941d339dbd3cce6673cd80c5cb031233590ae9d512e108975930896e2d3488bfc94efc968d94034a196fcc6755b",
    "20ca47e4180711d26826a2ca29557190cc267d1a870580ed3caebd6aae40a3a2c8f10f41be4494a8ced27ffa3e9d1064",
    "7b94c7de4c9200f377cd69321c16ec85558a292dd1cd5fb848af6204aa22b2d0ea6bafd1268c541de896ca843fde284e",
    "fa9c5b1c796755e826773aa8219cfbb19ab068e26048adb904dd2f5537d8310156c21757cb85786eb21c3310041dcef1",
    "091b31bea18f3da09bf67c17b4f9b01d271e366b237366840d34b5c44bf34bc287bc12fabcd581d51704194d7368df54",
    "af870203010001300d06092a864886f70d01010b05000382010100182ef90981462fd3ea608681ca4b1fc0400d093ac8",
    "f33b12ef1a6351025fa35b2a54d85b7ef3531108ac8927e26e12bc7d7f9cf409f3d2dac06ca6284d0595629228de9a0b",
    "8d1993a800d9bbfa57323ae3cb49aa10b075c57fa9df31af0e12464ec535824d638162dd8b42a2001136dd62ba99cd17",
    "0d3355875e7bdab32a3d6e7ae63202cddf2254b08415e0f3488aeac9291e82147b861743536037a0c909a9d45a1a77e3",
    "f971e9285ec8d629fd8f99a350ee08799ceab5430342be5fe70cd5ec8556a9fdf6abee2f0540b7018571a5861fda5cc2",
    "f432cc26adb496d0366db6cecab8519e0250e23f1862b03b0c69179c721bd1358d37a9467001840c3e4c79",
);

/// leafC.der, 679 bytes, sha256 23d0ef6652b9006aaee6fea52829bd0b1b30774ad5c764d258024e21d9de24fb
/// Signed by the leaf, which is not a CA: a chain that reaches it must stop.
/// leafD.der, 807 bytes, sha256 230325a0fa8229b19ca07927f8245dbab177ae64b039ac971ab0132e97842615
/// An ordinary leaf: basicConstraints critical, CA:FALSE, and therefore an
/// empty SEQUENCE as the value.
const LEAF_D: &str = concat!(
    "308203233082020ba00302010202020bb9300d06092a864886f70d01010b0500303c310b300906035504061302454731",
    "133011060355040a0c0a536967686120546573743118301606035504030c0f5369676861205465737420526f6f74301e",
    "170d3236313230383036323335335a170d3237313230383036323335335a301b3119301706035504030c106f7264696e",
    "6172792e6578616d706c6530820122300d06092a864886f70d01010105000382010f003082010a028201010092248097",
    "4d0841935d729838b8cb5fd480417405527fb601a40fd4e0324cd9cc38243e1efe97f78ae8e2cc4fab4240ab84e641e1",
    "ac04f042ba5a842735f9c005380d6ed887ff9e68b410042409d68d60fa914ea6fe3b5a1faf197bb175f1b46e15905e18",
    "583c4ad1a45484814fff1822a110beb5dcc08954c6c9fefb4924b4375abee7f1d416471f884619f50037e9d4291c1699",
    "f6937c9351ce5801b1595a82c92e48cbf442426bbd83fececaa49d5210376f84181a9e9b825891852dea53c53753f839",
    "8bde2cff965bedb587fb62a1d638eddccf293ec2973400e9c6c8a0c6f1a133da5fb03d1cc5a4070615af0bdfa84eb0b5",
    "516429ba1558b8bbc0b875330203010001a350304e300c0603551d130101ff04023000301d0603551d0e041604140fdf",
    "4b07fa8f5fbe49bd511c20a295db1dbab7bf301f0603551d2304183016801479ee9b2244a8c013272ddd42bbead44d7c",
    "80f868300d06092a864886f70d01010b050003820101006251996f6a5e2f4a6d3f31228f32241923ed70ae9766b2ff0f",
    "d9f880b1d8399e7cec144a50ba3b72180af7a39f0693a7bc2338e66f9c373b08149354da8285a08d719ead5017720966",
    "4b2040ebb5eec656cc22b677594ef0b2df042b6d93fa462e52804f59b4975fc18932442b46f4476ab5b54b33fdaa12ea",
    "ed8c11aaafc020022b16a528fa2fe6ff54113e45bba77b9f11de5cfd7ebccb17ec3c0fcab0ab97ee0a525df29fc4103c",
    "bf5506d21973faf2b9dafa628a1b68d3c0f2f74d78c8cec7514fc2fbc44039c45e97dbe491321f6559e56e4bc29c3989",
    "c5f552b5967de42a2e8e7b02e0e21c317761362c729809daca37db6245d21a6cdf6be82c773506",
);

const LEAF_C: &str = concat!(
    "308202a33082018b02010b300d06092a864886f70d01010b050030173115301306035504030c0c6c6561662e6578616d",
    "706c65301e170d3236313230383036323032325a170d3239303532363036323032325a30183116301406035504030c0d",
    "6c656166632e6578616d706c6530820122300d06092a864886f70d01010105000382010f003082010a0282010100d3d4",
    "7094a178053beb39a3055064d016b72e34ad293fa993dd2158846733a3fb8cf5ca027ae4195bb18f0937d25707a4e742",
    "a071c07798508604d0805024b490770618bc38d2768d492f451dcaddcf5858eac34528109353b5361de425ec9b23cea5",
    "095d47966511f8c1fab057ddc8a36abc97b85d9a3804778e7f738601b55aab63a50f0a41bb9f804392049b22c2126c2b",
    "308e23e53b8842ec0250eb2813db26ff1bf2c6420e02277997656d990d1fd831df88cf138e89bf69749793b79cc11e7a",
    "97c7623da502845f3f6ab8c0ad09e6e034076bf514797c9040313974e6e0993c780e3f23ae6acc53ed0c858786039caa",
    "59481a585afded75533bc72896170203010001300d06092a864886f70d01010b05000382010100a248156cf05c9d8d19",
    "7c9ef70a04f56a581738b9857c6bc3c2a622859954ee3de3b60cd94dc62b878385b0e9b890e2b3534debe411c1f19543",
    "e7b424e665a146fadc2243e9426ef97540d8b235e4cea0cf130e8f727ad83ca3c0e25efe40eb1072c0d9d521fdddf6b7",
    "049030463ee000302806714e6fe5639e5fa3051334f08b10fa67e4b59ff6650b8c8e21b44f74ed95c828b14ef07b0477",
    "b230258fdd805f5880a99cdb18ce783fc1f30768a1cc195501a1d7b1a9ed04e480bfcd89843f02aec9e1c36c6ef47841",
    "60c7f57a9fde175579c2b83048934fa5a39c1445ae725b66649a9d33516053e6ca8cf8a84e687df643de1940485bff29",
    "e52efc2f470833",
);

/// 2026-12-08T06:23:20Z, a moment after these certificates were made and long
/// before any of them expires.
const NOW: i64 = 1796711000;
/// 2050-01-01T00:00:00Z, after every one of them has expired.
const LATER: i64 = 2524608000;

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

    fn refuses<T>(&mut self, name: &str, got: Result<T, sigha_net::Error>, says: Option<&str>) {
        self.checks += 1;
        match got {
            Ok(_) => {
                self.failed += 1;
                println!("FAIL {}: accepted, and it had to be refused", name);
            }
            Err(e) => {
                let text = e.to_string();
                match says {
                    Some(word) if !text.contains(word) => {
                        self.failed += 1;
                        println!("FAIL {}: refused, but not for the reason asked for: {}", name, text);
                    }
                    _ => println!("ok   {} ({})", name, text),
                }
            }
        }
    }
}

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "a hex string of {} digits", s.len());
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

/// The first place these bytes appear, for a mutation that has to land inside the
/// certificate rather than in a copy of it.
fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || bytes.len() < needle.len() {
        return None;
    }
    (0..=bytes.len() - needle.len()).find(|i| bytes.get(*i..*i + needle.len()) == Some(needle))
}

fn main() {
    let mut r = Report::new();

    let root_a_bytes = hex(ROOT_A);
    let root_b_bytes = hex(ROOT_B);
    let int_bytes = hex(INT);
    let leaf_bytes = hex(LEAF);
    let leaf_pss_bytes = hex(LEAF_PSS);
    let leaf_b_bytes = hex(LEAF_B);

    let root_a = parse_or_exit(&root_a_bytes, "rootA", &mut r);
    let root_b = parse_or_exit(&root_b_bytes, "rootB", &mut r);
    let int = parse_or_exit(&int_bytes, "the intermediate", &mut r);
    let leaf = parse_or_exit(&leaf_bytes, "the leaf", &mut r);
    let leaf_pss = parse_or_exit(&leaf_pss_bytes, "the PSS leaf", &mut r);
    let leaf_b = parse_or_exit(&leaf_b_bytes, "leafB", &mut r);
    let leaf_d = parse_or_exit(&hex(LEAF_D), "leafD", &mut r);
    let leaf_c = parse_or_exit(&hex(LEAF_C), "leafC", &mut r);
    r.ok("all six certificates parse", true);

    // What they say about themselves, against what openssl printed.
    r.eq("rootA is a version 3 certificate", root_a.version, 3);
    r.eq("the leaf's subject is the one openssl wrote", leaf.subject.text(), "CN=leaf.example".to_string());
    r.eq(
        "rootA's subject is the one openssl wrote",
        root_a.subject.text(),
        "C=EG, O=Sigha Test, CN=Sigha Test Root".to_string(),
    );
    r.eq(
        "the intermediate's issuer is rootA's subject",
        int.issuer.text(),
        "C=EG, O=Sigha Test, CN=Sigha Test Root".to_string(),
    );
    r.eq("the leaf's serial is 7", sigha_net::crypto::der::hex(&leaf.serial), "07".to_string());
    r.eq("the leaf's signature is 256 bytes", leaf.signature.len(), 256);

    // The tbs is the bytes that arrived, at the offset they arrived at.
    r.eq("the leaf's tbs is the slice at its own offset", leaf.tbs.as_slice(), &leaf_bytes[4..4 + leaf.tbs.len()]);

    // Names: the same name over different keys is the whole shape of four and five.
    r.ok("rootA and rootB carry the same subject name", root_a.subject.equal(&root_b.subject));
    r.ok("and different keys", root_a.spki.key != root_b.spki.key);
    r.ok("so they are not the same key under the same name", !root_a.same_key_as(&root_b));
    r.ok("while rootA is the same key as itself", root_a.same_key_as(&root_a));
    r.eq(
        "a name is folded to lower case when it is parsed",
        root_a.subject.rdns.first().and_then(|d| d.attributes.first()).map(|a| a.normalized.clone()),
        Some(b"eg".to_vec()),
    );

    // Every link verifies under the key above it, over the bytes that arrived.
    r.ok(
        "leafD's empty basicConstraints reads as a certificate that is not a CA",
        leaf_d.basic_constraints.as_ref().map(|b| (b.ca, b.path_len)) == Some((false, None)),
    );
    let root_a_key = root_a.spki.key().expect("rootA has an RSA key");
    r.accepts("leafD's signature verifies under rootA's key", leaf_d.verify_signed_by(&root_a_key));
    let int_key = int.spki.key().expect("the intermediate has an RSA key");
    r.accepts("the leaf's signature verifies under the intermediate's key", leaf.verify_signed_by(&int_key));
    r.accepts("the intermediate's signature verifies under rootA's key", int.verify_signed_by(&root_a_key));
    r.accepts("the PSS leaf's signature verifies under the intermediate's key", leaf_pss.verify_signed_by(&int_key));

    // The chain walk.
    r.accepts("leaf, intermediate, rootA is a chain", x509::verify_chain(&leaf, std::slice::from_ref(&int), std::slice::from_ref(&root_a), NOW));
    r.accepts(
        "and so is the PSS leaf over the same intermediate",
        x509::verify_chain(&leaf_pss, std::slice::from_ref(&int), std::slice::from_ref(&root_a), NOW),
    );
    match x509::verify_chain(&leaf, std::slice::from_ref(&int), std::slice::from_ref(&root_a), NOW) {
        Ok(links) => r.eq("the chain is two links", links, 2),
        Err(e) => r.ok(&format!("the chain is two links ({})", e), false),
    }

    // Negative one: a signature that verifies over a different TBS than the one
    // presented. The unmodified leaf verified a moment ago, so what fails here is
    // the pairing and not something earlier.
    let mut swapped = leaf.clone();
    swapped.signature = leaf_pss.signature.clone();
    r.refuses(
        "negative 1: a signature over a different tbs is refused",
        swapped.verify_signed_by(&int_key),
        None,
    );

    // Negative two: a length that claims more bytes than the buffer holds.
    let truncated = leaf_bytes.get(..leaf_bytes.len().saturating_sub(10)).unwrap_or_default().to_vec();
    r.refuses("negative 2: a certificate truncated is refused", x509::parse(&truncated), Some("bytes wanted"));

    // Negative three: a length that claims fewer, leaving a second object behind.
    let mut short = leaf_bytes.clone();
    if let Some(last) = short.get_mut(3) {
        *last = last.saturating_sub(2);
    }
    r.refuses(
        "negative 3: an outer length two bytes short is refused",
        x509::parse(&short),
        Some("bytes follow the end of the object"),
    );

    // Negative four: the issuer name matches and the signature does not. leafB was
    // signed by rootB, whose subject name is rootA's.
    r.refuses(
        "negative 4: leafB's signature does not verify under rootA's key",
        leaf_b.verify_signed_by(&root_a_key),
        None,
    );
    r.refuses(
        "negative 4: and the chain refuses it, saying a name is not a link",
        x509::verify_chain(&leaf_b, &[], std::slice::from_ref(&root_a), NOW),
        Some("a name is not a link"),
    );

    // Negative five: every link verifies, and the anchor's key is not the one that
    // signed the last of them. The chain below is refused with rootB bundled and
    // accepted with rootA, and nothing else differs.
    r.refuses(
        "negative 5: the same chain under the wrong root is refused",
        x509::verify_chain(&leaf, std::slice::from_ref(&int), std::slice::from_ref(&root_b), NOW),
        Some("a name is not a link"),
    );
    r.accepts(
        "negative 5: and the same chain under the right root is accepted",
        x509::verify_chain(&leaf, std::slice::from_ref(&int), std::slice::from_ref(&root_a), NOW),
    );

    // Two more that a chain will meet: a certificate outside its window, and a
    // certificate whose two algorithm identifiers disagree.
    r.refuses(
        "a chain checked after everything expired is refused",
        x509::verify_chain(&leaf, std::slice::from_ref(&int), std::slice::from_ref(&root_a), LATER),
        Some("outside its validity window"),
    );

    // RFC 5280 4.1.1.2: change the hash inside the tbs and leave the one outside
    // alone, so the two identifiers disagree.
    let oid_sha256 = hex("06092a864886f70d01010b");
    let mut disagreeing = leaf_bytes.clone();
    let mut mutated = false;
    if let Some(at) = find(&disagreeing, &oid_sha256)
        && let Some(b) = disagreeing.get_mut(at + 10) {
            *b = 0x0c;
            mutated = true;
        }
    r.ok("the signature algorithm inside the tbs was found and changed", mutated);
    r.refuses(
        "a certificate whose two algorithm identifiers disagree is refused",
        x509::parse(&disagreeing),
        Some("outside the tbs"),
    );

    // A certificate that signed another and is not a CA. The signature verifies,
    // so this is the basicConstraints check doing the work and nothing else.
    r.ok(
        "rootA says it is a CA",
        root_a.basic_constraints.as_ref().map(|b| b.ca).unwrap_or(false),
    );
    r.ok(
        "the leaf does not say it is a CA",
        !leaf.basic_constraints.as_ref().map(|b| b.ca).unwrap_or(false),
    );
    r.accepts(
        "leafC's signature does verify under the leaf's key",
        leaf_c.verify_signed_by(&leaf.spki.key().expect("the leaf has an RSA key")),
    );
    r.refuses(
        "and leafC is still refused as a chain, because its issuer is not a CA",
        x509::verify_chain(&leaf_c, &[leaf.clone(), int.clone()], std::slice::from_ref(&root_a), NOW),
        Some("does not say it is a CA"),
    );

    // An anchor that is presented as the leaf: a self signed root on its own.
    r.accepts(
        "a bundled root presented as the leaf is a chain of no links",
        x509::verify_chain(&root_a, &[], std::slice::from_ref(&root_a), NOW),
    );
    // And a root that is not bundled is not an anchor.
    r.refuses(
        "a self signed certificate that is not bundled is not an anchor",
        x509::verify_chain(&root_b, &[], std::slice::from_ref(&root_a), NOW),
        Some("a name is not a link"),
    );

    // The refusals a person acts on, each of which has to be its own sentence.
    //
    // explain_no_anchor runs only under the bundled set: it is the refusal a
    // certificate meets in the field, where the set is the one this build carries
    // and not one the caller chose. rootA and rootB are both self signed under the
    // same name and neither is bundled, which is what makes these sentences
    // different from each other: one is a leaf that issued itself, the other is a
    // chain that ends at a root this build does not carry. They read the same
    // before this check existed, and a client that says "untrusted" to both tells
    // a person nothing about which of the two happened.
    let self_issued = reason(x509::verify_chain_bundled(&root_a, &[], NOW));
    r.ok(
        &format!("a leaf that issued itself says so ({self_issued})"),
        self_issued.contains("is its own issuer"),
    );
    r.ok(
        &format!("and it does not offer a newer set, because none would carry it ({self_issued})"),
        !self_issued.contains("newer set"),
    );

    let untrusted = reason(x509::verify_chain_bundled(&leaf, std::slice::from_ref(&int), NOW));
    r.ok(
        &format!("a chain that ends at a root this build does not carry names the issuer ({untrusted})"),
        untrusted.contains("no certificate for the issuer") && untrusted.contains("CN=Sigha Test Root"),
    );
    r.ok(
        &format!("and it says whether a newer set could help ({untrusted})"),
        untrusted.contains("newer set may carry it") || untrusted.contains("newer set would not change the answer"),
    );
    r.ok(
        &format!("the two refusals are not one sentence ({untrusted})"),
        self_issued != untrusted && !untrusted.contains("its own issuer"),
    );

    let expired = reason(x509::verify_chain_bundled(&leaf, std::slice::from_ref(&int), LATER));
    r.ok(
        &format!("an expired chain says it is outside its window ({expired})"),
        expired.contains("outside its validity window"),
    );
    r.ok(
        &format!("and it is not reported as a missing anchor ({expired})"),
        !expired.contains("no certificate for the issuer"),
    );

    r.ok(
        "a name the certificate was not issued for does not match",
        !leaf.matches_name("other.example"),
    );

    finish(&r);
}

fn finish(r: &Report) -> ! {
    println!("\n{} checks, {} failed", r.checks, r.failed);
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}

/// A certificate, or the run stops here: nothing below means anything if the
/// fixtures do not parse.
/// The sentence a refusal carried. A chain that was accepted where a refusal was
/// expected is a failure of the check and not a reason to compare two empty
/// strings, so the placeholder says so and no assertion below can pass on it.
fn reason<T>(got: Result<T, sigha_net::Error>) -> String {
    match got {
        Ok(_) => String::from("<accepted>"),
        Err(e) => e.to_string(),
    }
}

fn parse_or_exit(bytes: &[u8], what: &str, r: &mut Report) -> Certificate {
    match x509::parse(bytes) {
        Ok(c) => c,
        Err(e) => {
            r.ok(&format!("{} parses ({})", what, e), false);
            finish(r)
        }
    }
}
