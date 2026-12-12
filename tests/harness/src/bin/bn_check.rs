//! Development harness: the modular arithmetic and the two RSA signature schemes,
//! against published vectors, a real signature and the negatives that a
//! certificate chain actually produces.
//!
//! Not part of the app. Three outside instruments produced the numbers below and
//! none of them is a dependency:
//!
//!   Wycheproof, the C2SP copy of the Google test vectors, which is where the
//!   adversarial cases come from. They are published vectors for exactly this,
//!   including the cases no happy path reaches: a PSS signature verified as
//!   PKCS#1 v1.5 and the other way round, a signature that is not reduced, a
//!   salt length that is off by one, the top bit of maskedDB left set, and
//!   DigestInfo encodings with a changed tag, a missing NULL or an indefinite
//!   length. One case in the file is marked "acceptable" rather than "invalid":
//!   a DigestInfo with no NULL in the algorithm identifier. This reader refuses
//!   it, because it compares the whole encoding against the canonical one, and
//!   the check says so instead of quietly counting it as a pass.
//!
//!   openssl, which made a key and signed one message three ways: SHA-256 and
//!   SHA-384 in PKCS#1 v1.5, and SHA-256 in PSS with a 32 byte salt. Those are
//!   the two negatives the owner asked for, and they need a block that is
//!   genuinely well formed, which is why they are real signatures rather than
//!   constructed bytes.
//!
//!   python, for the modular arithmetic: a and b and their product mod n, and a
//!   raised to an exponent mod n, computed with python's own integers on moduli
//!   of 2048 and 4096 bits. The 4096 bit one is there so a fixed limb count
//!   cannot pass.
//!
//! The expected block for the first Wycheproof case is built here from the
//! message and the DER DigestInfo rather than taken from the signature, so the
//! comparison against what RSAVP1 recovers is a check of the modular
//! exponentiation against an independent construction, byte for byte.
//!
//!   cargo run -p harness --features checks --bin bn_check
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use sigha_net::crypto::bignum::Modulus;
use sigha_net::crypto::digest::Digest;
use sigha_net::crypto::rsa::PublicKey;

// ---- generated: Wycheproof, openssl and python, none of it by hand ----
struct Case { name: &'static str, msg: &'static str, sig: &'static str, verdict: &'static str }

const WY_PKCS1_N: &str = "00a2b451a07d0aa5f96e455671513550514a8a5b462ebef717094fa1fee82224e637f9746d3f7cafd31878d80325b6ef5a1700f65903b469429e89d6eac8845097b5ab393189db92512ed8a7711a1253facd20f79c15e8247f3d3e42e46e48c98e254a2fe9765313a03eff8f17e1a029397a1fa26a8dce26f490ed81299615d9814c22da610428e09c7d9658594266f5c021d0fceca08d945a12be82de4d1ece6b4c03145b5d3495d4ed5411eb878daf05fd7afc3e09ada0f1126422f590975a1969816f48698bcbba1b4d9cae79d460d8f9f85e7975005d9bc22c4e5ac0f7c1a45d12569a62807d3b9a02e5a530e773066f453d1f5b4c2e9cf7820283f742b9d5";
const WY_PKCS1_E: &str = "010001";
const WY_PSS_N: &str = "00a2b451a07d0aa5f96e455671513550514a8a5b462ebef717094fa1fee82224e637f9746d3f7cafd31878d80325b6ef5a1700f65903b469429e89d6eac8845097b5ab393189db92512ed8a7711a1253facd20f79c15e8247f3d3e42e46e48c98e254a2fe9765313a03eff8f17e1a029397a1fa26a8dce26f490ed81299615d9814c22da610428e09c7d9658594266f5c021d0fceca08d945a12be82de4d1ece6b4c03145b5d3495d4ed5411eb878daf05fd7afc3e09ada0f1126422f590975a1969816f48698bcbba1b4d9cae79d460d8f9f85e7975005d9bc22c4e5ac0f7c1a45d12569a62807d3b9a02e5a530e773066f453d1f5b4c2e9cf7820283f742b9d5";
const WY_PSS_E: &str = "010001";

/// The block the first valid case must recover to, built here from the
/// message and the DER DigestInfo, not from the signature.
const WY_PKCS1_EM: &str = "0001ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff003031300d060960864801650304020105000420e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

const WY_PKCS1: &[Case] = &[
    Case { name: "tc 1: valid signature", msg: "", sig: "840f5dac53106dd1f9c57219224cf51289290c42f20466875ba8e830ac5690e541536fcc8ab03b731f82bf66d83f194e7e180b3963ec7a2f3f7904a7ce49aed47da4d4b79421eaf937d301b3e696169297b797c32c076a12be4de0b58e003c5123051a84a10c62f8dac2f42a8640008eb3c7cccd6760ff5b51b689763922582845f048fb8150e5a7a6ca2eccc7bdc85349ad5b26c52137a79fa3fe5c29ab5cd7615013219c1941b6708e9c3c23feff5febaf0c8ebca5750b54e3e6e99a3e876b396f27860b7f3ec4e9191703c6332d944f6f69751167680c79c4f6b57f1cc8755d24b6ec158ccdbacdb23107a33cb6b332516c13274d1f9dccc21dced869e486", verdict: "valid" },
    Case { name: "tc 2: valid signature", msg: "0000000000000000000000000000000000000000", sig: "8a1b220cb2ab415dc760eb7f5bb10335a3cca269d7dbbf7d0962ba79f9cf7b43a5fc09c99a1584f07403473d6c189a836897a5b6f8ea9fa22d601e6ba5f7411fe27c638b81b1a22363583a80fce8c7df3e40fb51bd0e60d0a6653f79f3bcb7ec3e9dc14cfb5b31ab1735bca692d50ac03f979dda92747c6430f8045efa3513ba6e0ce3e9e35570e1c30c8ebe589b44192e1344ca83dfa576fc6fdc7bf1cd7cee875b001c8c02ce8d602769e4bd9d241c4857182a0089a8b67644e73eef105c550efa47a40874289395ac0c4e02fd4ba98e130a4c2d1b95521c6af4a002ac3bdc6e52122ae4c08cc3da1c896e059acbddec574ac0432f6103dd97273d8803c102", verdict: "valid" },
    Case { name: "tc 255: RSASSA-PSS signature", msg: "313233343030", sig: "5e91b5dcbf02d6f19621d41a83dc8f15ea83c0edb83765ef029b0acac2e1ec8918b1d2afe1fadf11c48d27594cb9c01fed79d90e5d5a8085c438450111aa7d9fa39c2345b14fc3c2cb34128f86db5eb00bdf8dfe38d61f29a41fe31342e7aaefcb4b122eb5d63c2f5c263c8df8450e9428ffef974d535818d51dc03a7d60c8b2d16c999ae46d73ab40515fe601d9b89b1d09c6d60cd51639a97c1d211e097609ba5e8c319c6fbd21b34a634ec8fb8971c5aae21c70b847a4539cc10dc314ddd8a9629e8a0e51c66c0cb61fd1f7228c01c6769190abe9bac9a3897800050014358594e0fb20dbb458b12aa1346826cc9f7e9c5352b073d62853dafe77c848cb1f", verdict: "invalid" },
    Case { name: "tc 244: the signature is not reduced", msg: "313233343030", sig: "ba0d3d34d59915be6351725300fff4617210fa767b6c48522900ce2e2c8f88b3f855bc9de7609603f2f405a81d3d6c1b8ac05a79fd278bb9c6af6dc90a6323c5d77c0562cded072bb63e9ce533d9ca497479ecf7d75e6b6a4d4a86418909b86521c5d6c7d5d634352d2ed6b15b16873f26b918e31b81e9363ad0ab373e7ac982e6aa3eccaa4cb6dbc1a807b73082dfac6a5d7b2abbb0a8d3f12f3c8aac976fe66b44350a2b7a8840f53bcd1fe76d9a0bdec6c6eacfc2081b58c3e818f2e40bb8d07b360c5fce83ece59267d39141c87807fdbee5b4ed5fc86e51111a57020211a593e4d91a6dd0ebde6317ebc12f52f405415527e7df07ba8af42ecbefc41d7d", verdict: "invalid" },
    Case { name: "tc 8: Missing NULL in the ASN encoding", msg: "313233343030", sig: "095dad1fd82bcd36652a381b7f4dd656bd89b40aa58b56da4f6aa8247874b935e65d2b86752d537df7103884d39dd9ad3d65f87404526b09094c5615c6249979b0dc58d2199ae8696a5b76b4bb03eaf08c2ab6aec686c6b1b289c9b44f648bd30cb1ac6a64a73d68e59cd05e7aa1b780f4bfd7b83dfe3b884ec11821a93dc5bbb47a00eea4557b6b96b5656276001f1f295ddbbbc511a99b9a665b9c2674c8af0d812286d0be3ce74817ba2cad283757de35dfb149f2835f60cb03ff155524a57f78b148feceb84cd20b0ae22e3e48f433fbd9bfd60be8afec93165ee0310be961d3695f309d031320c830aa6ba08b5a51d943797097c57630be391bd23736cc", verdict: "acceptable" },
    Case { name: "tc 236: The message is not hashed.", msg: "313233343030", sig: "891f1354e36c2b7faca0981c64f249f73940ae03da86f0a413a971031b00c2bed14489345225fea317d9d551cced9c6c6f6f7134cb6bdca1b0319d931a1d7a1e24a744eb98fcb0d3254660066f688531fde00822917d07deb9d78aa337bdc2ca3a4a050d8debb6c1283cb90e6991429887311f72b95bf3b18d1c5cd68f65f8ed934d9e516e2a8503613fc4dc2e786c36d77ea2d5dff75c26dced572298f27de39459c55c6bec73295f20cf1c6e876b345c6fbb2ff23adf52d9d4ece53877a2bd6e7cf3a4eae08b1b3ce8dc0468614e119ffb7547f1a765d9d9b5d9d8624ecf3b836dce490c8a36a6a60e689c0bdcbdf774eb60fc552bc3e27fc9abeb2c905ddb", verdict: "invalid" },
    Case { name: "tc 50: indefinite length", msg: "313233343030", sig: "054582c86eb3bac23c330ebe275884ec6c740b477ff69795681bbd88d9da5369ee5d15fa2dd64910947cc4b3a713520716ac747834058f50852233fff1465b4c582ddfa2411ee43d26abe6a26aedd5bb79384b44a45d24b1a374cc9d193c3686fcf7290569173b07b5a698ca75653eb83ce3feecc40767680f6253fbd0d7151b42c82ed7126e6a2d73cd1c64378294932eb790f5997746af7cf87dc5292058c2ae575f5929426fefe7d78867b725fdf6cf2e40c052b69fd8104fec8c017561737e02651aee89c11327f866875dba4cc6a6e69a5f2ab612b4e72671c8206d22c2a9d69dbf1dd29eaf06745bf2267ec2cd89552338136a8981da13b4223d79abe1", verdict: "invalid" },
    Case { name: "tc 28: prepending garbage to digestInfo", msg: "313233343030", sig: "5e97f3122d202fc0c7688f28a0eba5f5ae8795438b09f6532a2bc3e75a164075146f72e0b3397bf086ec8e7299b67f5c54e4263aa0111f4ff3c16de9aa06682d63be4d8e82b5e2b3c15d913093e29ad844c70f9ff9b3a084d41648e322a2212463ec758823591117e03d90997d6264e5bfcc15b834ce7ae785bf22399a85fc454f6fe9cacae568e0d9bfead7ba998cfa1f25a1b7392edda3115801eb31c9bd0eaf6b5c070224fed09fdb071f87266a6247cc4e3c72c591c5a88a6b41241c491215512a810efa993b0c77e9d3ea4fd78fe9ed4baae8cd8d41196efa3d5f2fa2b4fa6c027f4c385f98c88a296cbc5c6459f91dee01bbdfa059c50b42639641b29f", verdict: "invalid" },
];

const WY_PSS: &[Case] = &[
    Case { name: "tc 1: valid signature", msg: "", sig: "4f01e0c12b08625ecac89a69231906edf826380f37c959a96690d046316d68ffce9d5c471694fcebfc6b45534864689256e4fc81c78e583f675d0c94b449647451e81beff01a11a516d5e5ce3f1a910437cb8a3a5096b19fb15f4524a35b23d89cdba12cf5b71aac1047b28c562df7c5542c34ce23a182cf7e0e231934b17294799d44877a1d68ef1b8f073619b7618e6b7c22db20030d98cf591ffc3d4da5f58613ecd5ecfc3b40a1d02f40891ca43695cd4c088b05a8054c89c595a47e274816f35384226f74459ee63e25a1bfc03c360490552ec38343f8ace502f065303b00bc0ec320711b211fde92e57feb9013c3609342495ec0d7cabdec21e54acc38", verdict: "valid" },
    Case { name: "tc 108: PKCS #1 v1.5 signature with SHA-256", msg: "313233343030", sig: "1758eb94588e6fc4f50c1be1afcaa41027869f304cad513b1fb12c2f446d63cdc05c4830a7e3e630da7b2da4f7867cc173bf6420f9732277282596de41ded32e21d0cc31441174da8765f57419c7764ea758f55bc17646eb100c435d1ac0eed6fc7ba6de5f832094ee2f479979765e05ac9976788db3c241a9e32a0da864f0019a87646ba623d63f4411af5dee1be9ec488c7e3e1b231479de70b9ac5f78a17b1f4120aece45f26c07e7bb345fdfeb05e14bcaacc614672a465fc523624cb19f66f9c6c3f642b832ca44cb25176d679f0e05606c3fed022cac24c2bf960a406d48818e3eb7ed53b0446032469047dfed95fc18088c92d91d93722c47f88163a8", verdict: "invalid" },
    Case { name: "tc 102: signature is n", msg: "313233343030", sig: "a2b451a07d0aa5f96e455671513550514a8a5b462ebef717094fa1fee82224e637f9746d3f7cafd31878d80325b6ef5a1700f65903b469429e89d6eac8845097b5ab393189db92512ed8a7711a1253facd20f79c15e8247f3d3e42e46e48c98e254a2fe9765313a03eff8f17e1a029397a1fa26a8dce26f490ed81299615d9814c22da610428e09c7d9658594266f5c021d0fceca08d945a12be82de4d1ece6b4c03145b5d3495d4ed5411eb878daf05fd7afc3e09ada0f1126422f590975a1969816f48698bcbba1b4d9cae79d460d8f9f85e7975005d9bc22c4e5ac0f7c1a45d12569a62807d3b9a02e5a530e773066f453d1f5b4c2e9cf7820283f742b9d5", verdict: "invalid" },
    Case { name: "tc 106: truncated signature", msg: "313233343030", sig: "68caf07e71ee654ffabf07d342fc4059deb4f7e5970746c423b1e8f668d5332275cc35eb61270aebd27855b1e80d59def47fe8882867fd33c2308c91976baa0b1df952caa78db4828ab81e79949bf145cbdfd1c4987ed036f81e8442081016f20fa4b587574884ca6f6045959ce3501ae7c02b1902ec1d241ef28dee356c0d30d28a950f1fbc683ee7d9aad26b048c13426fe3975d5638afeb5b9c1a99d162d3a5810e8b074d7a2eae2be52b577151f76e1f734b0a956ef4f22be64dc20a81ad1316e4f79dff5fc41fc08a20bc612283a88415d41595bfea66d59de7ac12e230f72244ad9905aef0ead3fa41ed70bf4218863d5f041292f2d14ce0a7271c", verdict: "invalid" },
    Case { name: "tc 70: s_len changed to 31", msg: "313233343030", sig: "5d8c3644e0e18da9d81ba3fd33436e4379d3c3fa8127b41f2eb901836b31a78f0954d3287d452887ee3a285701a920b0f6fb8da0e017c7bcbe59cb9bf5d5aacb1032cdc4ddd85492c0638519a4694f686e77305d138b9d3491460f408abb8abfd7e3622aff5a4a96b383ff87560e9be962aa4696be3668645e6a43b460b18c93af0578a8de3b4d2fc657376c7ec9a23c473a81ac57da1262b47204c13f5befc0ce2b4339b83999cbedafa334ddc73624eae8b7002c082d8ca7064b6963b443ae32b2a16fcdb4ad5e8c9b8073305ac4c14fe0c29514320d09b6e48ddea9f3e02cf3273f5cb5871a0bb81a935606b7fe56bebe410c5afea5a8af3c426b72cd291a", verdict: "invalid" },
    Case { name: "tc 94: bit 7 of masked_db not cleared", msg: "313233343030", sig: "9c13d877ac2bd8c02c11e29ffcc0c1046dbc9870177e843c30b499c2bf7fd09daa43469caf2b8c3e955ded95e4d62209f7571bb45593f4cd8b0c7bc9470a8a693837248b5a7854dc8e37e752d949479272642994182061d7af80b0ac6f6e984874c8cdc6a5d7d17dc9e9de5ad12120cdb9f6c0d09c0e11b87b3423e37ba9437a4f76cc1e6124579e5f79832b89710de1968ce46e3e69fa185c0a924e8cb5f996ee5963f6826dd37714de264d75545e8509caf8735330cde7ed4228e5779471827b83757c466022117c45d598f5a4a7fed7be4e1b4d320f894879061a75d1a41efd8dcaf3c61733ed8ca2cc2f83714f8fdbc7a97cd6d6b97ea3d36ebd69890633", verdict: "invalid" },
    Case { name: "tc 96: last byte in em modified", msg: "313233343030", sig: "2b46a0aab5f573e32ffbcb411cd99d2f90aa9b1abbc600b0cda0d824f79020aab47a2494caea20fc93017e77b99eb73a1f8a550b611e2747ad29207772629c2ec40918c07adef1c90c99a15cddb9eac88955b4093a9e743d2420b4647e167bff8ddb07ce197db89d8a7d3f327058a41cc459ed4f6d5d23dfc015479d95e195da37f5b1fc318a3f74a0ac5fe2b9569c7fd99b8eb3ed3967a5eda1d246a3b225548f67ff860202033e7164d4b99dcf95f4232d18a7913f7258a33179133a6fb4ab5a4937b642eacb92908cf79495745abc583524cb0236fbfadd2c7e8b0a6597017912b4737fc01432625a508355869670bef25d32afe6753c38cfd96ec38953fb", verdict: "invalid" },
    Case { name: "tc 85: hash of salt missing", msg: "313233343030", sig: "83d3f4b18d2653189572e75e9b4464292ca649591a82b1569ce13838c245da67371b1ea78e4215eba8de713411ff060a980405f0bad99546989153017a380f9c7b566500fdd5a15830eb0c5f4723e341391268933a41311e9832b340efbc2cffb4baa9c5dd47783eac81a41e3d6336572d38b034dfe5ef4b94e5c3f903cf3e8e0a3c2c59cfd13f99f696b0fbfe71368cda5a1d28bad1af3c8976e3f6c1bac08707d2684f6d55c2ed4b433c9efde91b206e0842e534be7e88fa219763b960d9d5a43a479990aa9732661693b9e4da89a7bb5dda878ae43f5e1a11944f7a5c6efad600ddd13a148c1fc8fd2574b9667342c73f2a8b96511a5f75cb1ce486b9df81", verdict: "invalid" },
    Case { name: "tc 104: prepending 0's to signature", msg: "313233343030", sig: "000068caf07e71ee654ffabf07d342fc4059deb4f7e5970746c423b1e8f668d5332275cc35eb61270aebd27855b1e80d59def47fe8882867fd33c2308c91976baa0b1df952caa78db4828ab81e79949bf145cbdfd1c4987ed036f81e8442081016f20fa4b587574884ca6f6045959ce3501ae7c02b1902ec1d241ef28dee356c0d30d28a950f1fbc683ee7d9aad26b048c13426fe3975d5638afeb5b9c1a99d162d3a5810e8b074d7a2eae2be52b577151f76e1f734b0a956ef4f22be64dc20a81ad1316e4f79dff5fc41fc08a20bc612283a88415d41595bfea66d59de7ac12e230f72244ad9905aef0ead3fa41ed70bf4218863d5f041292f2d14ce0a7271c6d36", verdict: "invalid" },
];

const OSSL_N: &str = "00c8bbbf8d927d77a777a939d147cc7aa0f2ca243223bb7c2f897ed2560a2ec56675e7521e7a8df72f78b2337f4278e2936cdef1552fa54aa1d0428a5e5a8cd27622dfe341c399f7ba4256d928ac53c4829ed513ef5eb0724906e8b641243041063c325d63b3807eee3d6422a64d48b829a6a419a839c1704d276e1f3a333b03b5926ef93072e51dda6c3a3444acfbaa2cad89ce1eccbae2962bc66b9332872388d5023393138c516a7aa69627fff43666c001a97b6ec62b3b5cfbb2c3ec32d2c11579e658d6acfa23a5a17a2664a8c48fc12a2a7051cd4b83f1d20e2ac5363d51da8ef39c2fbb088e413f1372f88ef06add011d8924730437423895289b80ed3f";
const OSSL_E: &str = "010001";
const OSSL_MSG: &str = "73696768613a20612063657274696669636174652072656164657220766572696669657320776861742074686520697373756572207369676e6564";
const OSSL_SIG256: &str = "58c82083176e1135af3b401461c18b06ba3e8196fcf81e46f30dbe208c83746deee73cc0ea5257185791d33b25257fbf3767c1bc158863046edbe92b9bc2b49f19b717cdaa6a3fecd27a53561a677e51db4d4ec135e26f51fb31b3a8e7ec2785ccd18374b73fb2ec76c327681d91b4c6acac40b69227260f3b4477f48ab719712f5ed2fa3f1b3b96a79d3099ce658584e61b5837f5cac63485382e11902b24176ad45d3320701c12aac93676bb1edfc9bc65bb5ce3f1aee94ba5e3f0a032f4069d8072ee0ea63470d9dce900a74c082913a812ffd1582db215971b9f010fa2560a4ae9d0a35fa4174d2f701da8a78a14af820e2241ad492bf828a7299232f409";
const OSSL_SIG384: &str = "75997181d8b17556830c1de20063f363f5c778129183232419266184d2f606ed01772c37ab5cc212951a1c4bd4c72584aced7d50d9faff5927a48bc716e90623613ad2bb0db2aac9400a6254601e0c57d2f7182b9465c29fc3b38fa699e6c9987e686b6a93f0dfce4569317c398693f8d1e32e26933b9860ea1b37048f16adcf6f5e4275ec8ff22e894b796bb98bf7b52bc4452d1f5f429c716333dda95fca3defbf75ff85ea2f2246aa77f4a0ceb18d49dfb307a1487acc046d64886d47652a6043e956a5d64e561e74b5ede82130c0d734da8c325012b46a454b60c05aaf7051b6f5e5fd9431cafc6e3e0da7e0c200a0d0d33198c0106291bfeb4201094b36";
const OSSL_PSS256: &str = "9a4b14648f169a5b725de4af196fbdc5b200e1f2ac3856bb9c0833883f5e5bce93efb49c09dfaa1c1246f0de330f3f53bf75dd89660ad0c00a5589da30f433b23f3c426250b5cedf81ddde7221918edc4023801f682da6c3662c6d78e1b5f29fec8fbba3a147ca221bd971c199abdd8a9fac247ed54b47b731045cafcb42a9663f991ec600a6fd21b77da4d379ecb4abc30199309d13f2b046af1ad1f3050f639ae2cc0b5387428af64cd794e3518c4f5f69d6b61356ed2d6ba0dbbea97f4b628ba30f367f7e67491c4617bd9d3291cd5cb491bd51c5ee6eb1bcc199dcd05103048e1ef5f98ce6b137dcf9365c23d1c1526295f8f93720417af2d819b5cfabd2";
const OSSL_EM256: &str = "0001ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff003031300d0609608648016503040201050004203133a1ec690fa6d6e8009cbd63e7242f51e536da15057c424224019849f03b70";

struct Mul { bits: usize, n: &'static str, a: &'static str, b: &'static str, prod: &'static str, e: &'static str, pow: &'static str }
const MULS: &[Mul] = &[
    Mul { bits: 2048, n: "87c8dc352bb988efda4d0e6d1611db8430087e57d3aec37d2737af75bb00b297376ccd2d56c8ba332c0da108076e57692c95daff0e4eed1f27d05ef7a85dd668b616c29f97f49c83515c89f5c6fe67ac72499e5011fa0f7cb1dec06fd973ec23177e723d54725488b7590f4320ff6e137a42074f34d0e0328484f61d0eb5bcd1110696fa5eabcdfd64659fa1a1c86f7fef9547d297f6d12fe886babd7005a4d8e16c60039217062643b0757c9ea47e53a7b202aba508d235dc97c25799782590871d8dc284a41d1f99d52a4e3be2e87c72b4b28b9df68e691e00f1ee51001add5d605a2bacde99cdd6427b268923acd9080f7e03ac5029492acae79f82d3099f", a: "549bf84f59ca583929b1381baf8e46c11a106083bebccc7b6f498be7c3895a91a24093d9677f456248b3dd60b51f6ffd540d845588584d4d8a0016b4ccd9d033b2ee207b8d7e61600b2cdc5b9141091609099fcf8296df1c7c9d0d5c5fc65deda5ccca327b0fa9eadb8aed4d4a1e1c6da64247b91061a748e57550bcd56bbc31b0f6c219cbdd50a8542e1f6b34f29ed723a05b159c32db0e58dabface0372867d85392c67296d93a5a822fe070d40eef52bf6c4b1676ed1ae1f3543dae03af11d8ee3110a0859944e2bfcb3abcb2a70ed997f459b5e873074ad448a59b2a2d94f547fe08f981c0706f1556ac67eec9baf99fd18892c5f0051687b1fde67810f5", b: "004c4b2e31fe000e552009648a84f6ed8f0217d18b7f1ccbe5cc4f76770781aff680e5b8824108c702004a17577fa9d8ca3dea3f77bd2d4bb46d898b92f83019a8addb483e491d02af2c84b3ded210e1269161bb6de4e59212718127f1964f1ae9bb196a136ebfbd00bc3bc39f0269c3aa6f70f0b7ffdf3db12a6afab2fd5ee42f649697c7a638ee2863bd5549e13485e00b2e259099f83d0aefc7193bb747f1db76855fad20a420ad4c7c04cfb06f92bc0c44c587d4f236e590b36eaa94cf12dbc15970fe1c78215a0cb02225313519cd2b9e48d4adf9549f19cd44ee2ed314e7ce65af13e1c72d83cb661ff1e77908460fdbf2a7a911584722edec6cad8234", prod: "71b46d89df7abe4a3bfa30008d122eaaaf8e12482ac8bcbba1bb8d2e099cce7d228362886a6d81d2cb854da9c9145e8ee78cb3de67fb6c3db13860b66a410cb2c1a854ccfc751f1b456f373e088566c30deb8450f741838679ed57f07e04dd2c4bc17cc27626967ae029b7974ceca537c67d63344739a21d5ebe16c552f962bd32c4744f729bd0ae5c8a117ea66f2e1f1982179166750dfb96187b1c4e4c276441a1aedc86995757c2d6472914c59c6f73e85a63b800ad705628b7ca0e8ecff7166c0ae423b6a8eea0554b7925a3ee752991391ee50e733a87801ed7a2eeab02f055cd855d72b18062b04f4050a806abae7828e49e38277689e67bc93f7a5801", e: "010001", pow: "55bdfee45f5deb6f4a576a81adafaeda9a58ba0039a6ffe93527edaf078a43d471a9a2fa3ba463b776939357462d437aca1931fd0616f2e5ea7348c06f974acd699a99a628d279fef27fd0f807a544276f36f4820bdbca03024f257817f4a1d8c20f61d3e430d3967843fdc21d8e605b9984283fdd1ca3cc15ed44336beb95de1a06accf6a1fb7aa387f31333dc91b031ec17151dd3a7b31a24a1d85dad945e038387ecb065c2f62f495d47438e671763770275b07aee41df8c1c0687a8591e15c6c0c5df7228c62778bdc7ff67003becf6d3cd8ea91c835c237a5e8faf62e87f070a67ce56e2364e62a8449b845cf4120ed21df6ed9bb970a3741d7e682373b" },
    Mul { bits: 4096, n: "a4d8ce56323ab8b40454c3cd07e3483782b478acafb5de229b1d63f7f72a38e2e59514e47ca471247ed70e9cc38fdad8718bccb8504be0212ff945f3311def9f6d0561278915a699d2f956ca5d45b5e9b4194d76b1f7b405a2214f5d56ad3041f0e4e63aaaa92442ec5ffac09bb14ee74779d745b8f4704daf5c8edc2b5f395c04d712269981164071737931df6dbaee5f31a6d5dcc80992241f1f603df06e601a18325b5afc51f6f68ae64458f64f44bdced4fec507cd94049bdf503270e7d50a3c2c94160b7ded4ba73e258a89746a87c6e0371c4fc9d92b74456f99529643365390841d0669757ba5940f2a6acb35824c59e03c0d8f4df71f582a452bd77d7070e40daa393a37eae38e27934fcde5ade0e7c2ca54f29376dc3ae90afbfbce4e0ba0802888dd05fd6d496886166536ccbed99bb7e5e5a612a7a27499b05f4bc8ad96c454074d30337e7beecf3373b9fd5754da247f188976dc255d0292a0f683b3165467dbfbc75b00acf62467541f2ef2be3d1d4b6e0928451e9ee65dd8766f88575ee7af8ea71e42efd551eb05f4ebd4573b48ebd3938cdb3c3a13becb083adc3240f7ecd1c7ca4b94a005e8ebb05ef697bb7b49e5ad0f0c357153b00bca626f2b731ff1bb03d4c1dbb20004400517f6d6ca388cb89dc0f5e256f327953a23a6feea22930255ad8c656a24ca2ca8ce2fed1ca7a48d4690c07ddda8985b5f", a: "17cf86d5f4db355cbeed482caf2a048897f003d48caff7b7fe0b1635e648ca9e7d223a7ee79b4718c46f31332fe4c979d2eb5856c6189f0830092285332085dae4cf51315d06ae3b5b1928adf28e0f851c65a8b12c118262efc0be1b511e98b1b647a03962802e7c6999a2cb0462cfee02a8985c382aac0cde3e1e2e0a9b116b912436966cb19fd6172fad5ae2099b9835c6caf20e9cef4eb422a9ae81034e26f1b447d21bb460227876dfd22d9a62c74507272921faf3c2f99d4f6b59a9ef66959d07500edd3facdad10d37315c8e33920bb80836e53b72e7208e16476ca0e4187f4bda295eb5083e0da9df044f781301f65a4d06b430df2940ba46222cb4f93f0e00b007031646c36c200403f6be345b856f48900fa708f6e7f631e38687a70c90da4d16bccb6fd3172cb57967ec1b5d2510e5c8d11f82dcfccfdb926ac4f0fbedc02f4cb0196dfed964b05f1892522a16628e2db8928a5e8c6d978e7758c193c24825c67c76b2bc14c4d10642a6b71cfba1f4dcc4fb76038248e2e057f9f2cfa2e1e090f23234d2c7a6fd0f46050cbb22739d85ec1f50e2d19b202a05892539a4bde4bcf0bb659c1e79a8d37cbe497838569a830fc290d4c98102fb773707154c86bb8b9e429dae7235b1e59df13fe98439fc5448240b85d14ce6377ee78380240f9730930b12e314f39915a7ab35db5e06e64f5348afdf45c93f24f28def", b: "00afe9634cd2faea6cf56db456c44001f9f09dd6de3ad80e45d24daf0bb65aefb1c3569baf5e403c9e09deb24a80190b44a920388553b043f7bc9d0e3fa738c8b5349e007733e9710aa474f38b123697807350669d1c8a32ef63b83d28d4f297a6abaaf3b16836e2ac1252e9a6f66f59fb240e8544bf1a70c7d1781f74000235def82feee101533bb399592a8c218dd81a38810cabfe418ac2840c4b44fc5fdfa48746fe0956a7129dab05880fa0428654e6378b31c0f79d559a4024f341bb099edd9a1fcb8fa4462afde0090bc92e370a640d77f33b768316c6deec1c540d6b72710af2195c23091b35b91c619f872aac15553b1a579557ac22f8c0018033e20638c12c1f98212bd310a8ffbc3ea64056f221e6790295ef42e8d15a79621d4ba6c52c54e53a4e4f2b4c016aef7274f6a73536f7dde0ea33d03848b3131723f69bf7a9f4bc61873bdabb9829955de586a42f11bfdf9e84e73a201c6aab2d22e9d9cac7bcc67ce3788924f473d2145fd2ca433c03181c34d82f1f659963a6433f725e8ae2ba002fcdf939492d170953fd6d5263944e16284b18b03191fc46160cc27852a494ef3f6c0ea03918145d355500e71a20c728724a34bc6ba88c1169c4dcadaaac18a9e4f6eae885f18b271415796604ffd435d06bfae01d7c6759a68aca377a96ea80162a85d3559618518ae2e7e38bbdcd5604dcd771945463789199", prod: "2c40d27667de8b9e3d9431922ee3d2fe2ed5e063245da077425c9651fa0567a7932adb201b52a4812271384f3a2d41410d73fb6365a41db527d83100bfa1680d5cc1dffea53e84a902ea50b1f3b672709972c5b077154feefa4ce7cf487b4130a81e6023acfcc47fc86bab4e7565cc1e1aa9ec15bebfe75ef5ff880f9dfd0658b5da77a1ce27032a1b9caa097872d356177f0252c347464fc68a220a802f157023deb65124c76f5d0c2f48d398b9e192b95580967d8fb9910a16cd3d61a8774dae2831c9706789e2fc560b022c6ff480bab461dce125b8e94f51501ac45523aafed4683aec73f5fac9b625ac2295cccf002cd7ccc2c530506dce1101097b7648fae070ff8335305f43c455a07299f2da0eb0f032fa1fa933f79127a2b6328e0648e0938784fe9c3e66e5ea94c1eaacefa72e0ae2236dde32400727c8e647a7e4c47c7c1c16e686741d9abc990c4091ea02aa4486d662cc3b3089e3c3f0471a00265f1cf88e993ead78ee96869b8235ea5e9699eedd28bc9f6d4e2b0e71a330e7f7a50cb3a835dc02044f546c9013e49750be77b0cbf119d381b857b64476f7bfcfa538c4ed6cd5301a4871bb2c14a1d0dd8cbd1e81b043d324d3f951c6a98a6c5b0915ec734c06dc2e8a39c98b2df421c641888882ead36a80c1ba30b58169238a80a691362855afa628ad23438353b453dad3e558633d5b83eaf79788eb3b4c", e: "010001", pow: "83894573e4da1f275316fbf0585c4179fa5aec261babacd97ef49fd0a4c7a7f9b3f5b9bb042836eeb4dc30f8bc4fb4bdd0dd1c96ce79665033d9b4a0e681886ab0c5f64cd3c2805a18f54257db5fd8bd8507e0d1ded226ea76a326c902f6c4309e461fdf646243d1af3961fa010c462719e8a705786ef1db91488c5f4276e0a65463b5d78f549ce3a2e33053a67da6c8db7f40fff5e0366f0b4bf3268fcb99f1329d19add05d5f16f6ab66850d2c6970cedb4979b56a497b86c4fc1e35a669dea5dbdf04c6a26c2eebe23f1da001ad5793b23153558dc7d2a3ef3382802da17b46799e77b190dabd0242daff8bf4e07d3029f094134e4db22a28e036546995c485ad0bbce17294307dab7295b5e8d68db00509b5e134c55d1d78038ce7b60cf9e9d874ac93984245a3a1551d9ef91dc5d6d19b9ac51f5d3942d8239d1f3da656d9dfb676fb8483cfa5f4f59abedc3b6e330389d0937a1e924b5ffce991ce272dc32c8dfa749aeaf38f8fcc8142dd23cf5edeadfe6dc753b2fb5e6493ce289f5cee623eafe7c09f92b5c0a0d11bae5f0f243fb6d464e2caec82d89a4959f69c9ab4e425ba408ea5d3fee59f11bbef129605938571c30cd6bc563a21d8c2d7806e29757e40edd82ad43f07db78cbd8e73ee0f9f6521ce448379a09237f78e603b8889f2f29d6911ff9fcd8803310dbee34440331b7903265fdae42a31e01196f37" },
    Mul { bits: 2048, n: "87a186652e8fb0bfb39a64fd403f4e3452b01b36106073ae66afbf035d43bb3369460430beed36611eef2db56902651d17012d5ac29d8c5de39e720f66d847fb549ddd1f84afb6c94bd0034bebd6de4fed7c8a7ffe1691347d34e442b3961e593091328a3554c059b0956480353893728ac80026bef9cfc21395c1801b1066f5f2b553912432409c29bfb3637935767a28b49614051bb258af02fa841f40d210e258d839f6d010d49a8d0af420b7b0b53437277a0b1045db8bf9bc02f96e0aa8d7c2a554dcaf5607701051425ff9834a6a7d14440974d7570b6414b5b201e0273e5e068f0f824077ac1fd235dc8ec1c3096bb43ef0c628d1734c5cc09b62c951", a: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ef339d850b1a859d9e7a3b3b01d37e9a86076abe867f607b726ff964b33a1b90996510bedb895673aa5ad6c290c23c92d3acc14b8c0d918ff07bbe42ecbcf92f54fb02d67005ccee87f378ec9a3d56ceb9309e75ce72f330007381f31bc98a90fbbe12072986025d9c4fbfd06d4c54879b4ab3b33f704bf0b36433f38d75aeb8", b: "00396b745b60fd9ba36a5617aa78fe0c9119cf7c19a0e006bde85dc5cc1246b34ef0786d9334abd57dd5bbf6e853540a967b198a871cd0dae0efcc0ffd0abe7002799c4e7200a8bebb279c3c62f872a84f4aefb8dffa44b9a3d076bbae25d4fd209a503066dce19d3895e97212bfada311992a7ea5c4eac40cfbd82b6ce0f6c6f74429c8e286b4b6041703bf79a152c8cdbe602f9e1636196d10659f154140d7534b69cc3a9ff8c8a75ccb087d96a9f31b9bd58e06483d00f966e5330fd84e42e469f8b8478f9ef9a709dd6792b5d1f4bd649972cb28c701d103f77ee9d788a3fdb30b53dbb1fe763b165d69aa10c06b5b269cf5c738ff67c8bc0a3cc63a32d4", prod: "1f1cbdb9b5d4ba1497b0ca785e5ff2fff20f5f80b2d1182f4aa436d69a25f9ce1acc2e6951698d674d128ecb1b547e83733ebdd3856bd1ff779f3bbe6575472d56a00beb6ea249420000ba433980e1d7103f8e45ef2ebe6fbfbdf5eec7b9e277f0258cb941c5f69d054918cd7a3e5f61a3cfd21356bc3b2af8d8dac51560b1cbbc67b535be74f8cb1f94ccbd97435f7c732d13af99f2960c88458138ffd055ce9362d7f3edd9bc43baea1a9aa2eb90b441eb6fe9631d76c6ca8c153407c61e7a6aef1892d6e131f1eacd3d60e8897603d8f4ff2a92517ab9f76dbd3a7a491d9016cbbb4756dbb3fbcd0fddc2d0a0ebbe553159a12727f0001462a33981274b89", e: "03", pow: "6100018e6a8e6ac8ed3495f6c6e73e46628268308b18d235396918ff97bbc5c4c595cc8031b6bb4877964b6fb1337fb1af8e197b288a43c3eadad839d8614f433276eb7bf2e3fb7ed7fa37efa81b60d3ad928191b3ece452dd3c54771525aa40bf839006f697d07ed935db6eb0118cba637bfc571753827a4abb3b0cee200c08cd369e08fc1575f030dc5f36cf1a9b2d2ce1d356b5af4a5760d70751159681d7d60b503337bff5772a00ad4cdc299d45dd0b25f4b536bd525e8bf9feec3764b809dbc95390e768d8b71fc0bdd577be928520da8dcb4b667f3bf123578b75a054d8eaa04f28b7b73dd5c5e5c03942c8db9db073b737d1c253e3b3daf79b3403ab" },
];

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

    fn accepts(&mut self, name: &str, got: Result<(), sigha_net::Error>) {
        self.checks += 1;
        match got {
            Ok(()) => println!("ok   {}", name),
            Err(e) => {
                self.failed += 1;
                println!("FAIL {}: refused a valid signature: {}", name, e);
            }
        }
    }

    /// A refusal, with the words the refusal used, so a check that says "the
    /// wrong digest algorithm" can prove the reader knew which one it was.
    fn refuses(&mut self, name: &str, got: Result<(), sigha_net::Error>, says: Option<&str>) {
        self.checks += 1;
        match got {
            Ok(()) => {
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
    // An odd number of digits used to be read as if the last one were not there,
    // which made an exponent of 65537 into 4096 and turned a wrong answer into a
    // different wrong answer. It is a mistake in the vector, so it stops here.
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

fn main() {
    let mut r = Report::new();

    // The modular arithmetic, against python's integers.
    for m in MULS {
        let n = hex(m.n);
        let modulus = match Modulus::from_be(&n) {
            Ok(x) => x,
            Err(e) => {
                r.ok(&format!("a {} bit modulus is taken ({})", m.bits, e), false);
                continue;
            }
        };
        r.eq(&format!("a {} bit modulus reports its bit length", m.bits), modulus.bits(), m.bits);
        r.eq(
            &format!("a * b mod n on {} bits", m.bits),
            hex_of(&modulus.mul(&hex(m.a), &hex(m.b)).unwrap_or_default()),
            m.prod.to_string(),
        );
        r.eq(
            &format!("a^e mod n on {} bits, exponent {}", m.bits, m.e),
            hex_of(&modulus.pow(&hex(m.a), &hex(m.e)).unwrap_or_default()),
            m.pow.to_string(),
        );
    }

    // Refusals at the boundary of what a modulus is.
    r.ok("an empty modulus is refused", Modulus::from_be(&[]).is_err());
    r.ok("an even modulus is refused", Modulus::from_be(&hex("00c8bbb7e0d2a1b0")).is_err());
    r.ok("a seven byte modulus is refused", Modulus::from_be(&hex("c8bbb7e0d2a1b0")).is_err());
    let big = hex(WY_PKCS1_N);
    let modulus = Modulus::from_be(&big).expect("the published key must be a modulus");
    r.ok("a base equal to the modulus is refused", modulus.pow(&big, &[0x01, 0x00, 0x01]).is_err());
    let all_ones = vec![0xffu8; 256];
    r.ok("a base above the modulus is refused", modulus.pow(&all_ones, &[0x01, 0x00, 0x01]).is_err());
    r.ok("an exponent of zero is refused", modulus.pow(&hex("01"), &[0x00]).is_err());
    r.ok("an exponent of no bytes is refused", modulus.pow(&hex("01"), &[]).is_err());

    // The DigestInfo constants, against the DER python built from scratch.
    let first = &WY_PKCS1[0];
    let em = hex(WY_PKCS1_EM);
    let info = Digest::Sha256.digest_info(&hex(first.msg));
    r.ok(
        "the SHA-256 digest info is the encoding python built for the same message",
        em.ends_with(&info),
    );

    // RSAVP1 against a block built outside the tree.
    let wy = PublicKey::new(&hex(WY_PKCS1_N), &hex(WY_PKCS1_E)).expect("the published key must parse");
    r.eq("the published key is 2048 bits", wy.bits(), 2048);
    r.eq("and 256 bytes", wy.k(), 256);
    match wy.recover(&hex(first.sig)) {
        Ok(got) => r.eq("RSAVP1 recovers exactly the block built here", hex_of(&got), WY_PKCS1_EM.to_string()),
        Err(e) => r.ok(&format!("RSAVP1 recovers the block built here ({})", e), false),
    }
    r.ok(
        "a signature one byte short is refused",
        wy.recover(hex(first.sig).get(1..).unwrap_or_default()).is_err(),
    );
    r.ok("a signature that is not reduced is refused", wy.recover(&all_ones).is_err());

    // The owner's two negatives, on real signatures from openssl.
    let key = PublicKey::new(&hex(OSSL_N), &hex(OSSL_E)).expect("the openssl key must parse");
    let msg = hex(OSSL_MSG);
    let sig256 = hex(OSSL_SIG256);
    let sig384 = hex(OSSL_SIG384);
    let pss256 = hex(OSSL_PSS256);

    match key.recover(&sig256) {
        Ok(got) => r.eq("the openssl SHA-256 signature recovers the block python built", hex_of(&got), OSSL_EM256.to_string()),
        Err(e) => r.ok(&format!("the openssl SHA-256 signature recovers its block ({})", e), false),
    }
    r.accepts("a SHA-256 PKCS#1 v1.5 signature verifies as SHA-256", key.verify_pkcs1_v1_5(Digest::Sha256, &msg, &sig256));
    r.accepts("a SHA-384 PKCS#1 v1.5 signature verifies as SHA-384", key.verify_pkcs1_v1_5(Digest::Sha384, &msg, &sig384));

    // Negative one of two: a good signature over the wrong digest algorithm.
    r.refuses(
        "a good SHA-384 signature is refused when SHA-256 is asked for, and the refusal names SHA-384",
        key.verify_pkcs1_v1_5(Digest::Sha256, &msg, &sig384),
        Some("SHA-384"),
    );
    r.refuses(
        "a good SHA-256 signature is refused when SHA-384 is asked for",
        key.verify_pkcs1_v1_5(Digest::Sha384, &msg, &sig256),
        Some("SHA-256"),
    );

    r.accepts("a PSS signature verifies as PSS with its own salt length", key.verify_pss(Digest::Sha256, &msg, &pss256, 32));
    // The wrong digest negative for PSS cannot be caught by the hash comparison
    // alone: hLen decides where the block is split, so asking for a hash of a
    // different length moves every field and the block is refused before the
    // last comparison is reached. The comparison itself is exercised by the
    // Wycheproof case where the salt is missing from the hash.
    r.refuses(
        "the same PSS signature is refused when SHA-384 is asked for, which is the wrong digest negative for PSS",
        key.verify_pss(Digest::Sha384, &msg, &pss256, 32),
        None,
    );
    r.refuses(
        "a PSS signature with one byte of salt missing is refused",
        key.verify_pss(Digest::Sha256, &msg, &pss256, 31),
        None,
    );
    r.refuses(
        "a PKCS#1 v1.5 signature is refused when PSS is asked for",
        key.verify_pss(Digest::Sha256, &msg, &sig256, 32),
        None,
    );
    r.refuses(
        "a PSS signature is refused when PKCS#1 v1.5 is asked for",
        key.verify_pkcs1_v1_5(Digest::Sha256, &msg, &pss256),
        None,
    );
    let mut flipped = sig256.clone();
    if let Some(b) = flipped.last_mut() {
        *b ^= 0x01;
    }
    r.refuses("a signature one bit off is refused", key.verify_pkcs1_v1_5(Digest::Sha256, &msg, &flipped), None);

    // The published adversarial set.
    for c in WY_PKCS1 {
        let m = hex(c.msg);
        let s = hex(c.sig);
        let got = wy.verify_pkcs1_v1_5(Digest::Sha256, &m, &s);
        match c.verdict {
            "valid" => r.accepts(&format!("pkcs1 v1.5, {}", c.name), got),
            "invalid" => r.refuses(&format!("pkcs1 v1.5, {}", c.name), got, None),
            other => r.refuses(
                &format!("pkcs1 v1.5, {} (Wycheproof calls this {}, this reader refuses it)", c.name, other),
                got,
                None,
            ),
        }
    }
    let wy_pss = PublicKey::new(&hex(WY_PSS_N), &hex(WY_PSS_E)).expect("the second published key must parse");
    for c in WY_PSS {
        let m = hex(c.msg);
        let s = hex(c.sig);
        let got = wy_pss.verify_pss(Digest::Sha256, &m, &s, 32);
        match c.verdict {
            "valid" => r.accepts(&format!("pss, {}", c.name), got),
            "invalid" => r.refuses(&format!("pss, {}", c.name), got, None),
            other => r.refuses(
                &format!("pss, {} (Wycheproof calls this {}, this reader refuses it)", c.name, other),
                got,
                None,
            ),
        }
    }

    println!("\n{} checks, {} failed", r.checks, r.failed);
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}

fn hex_of(bytes: &[u8]) -> String {
    sigha_net::crypto::der::hex(bytes)
}
