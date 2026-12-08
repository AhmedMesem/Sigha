//! X.509 certificates: what a chain is made of, and the five ways one fails that
//! a happy path never shows.
//!
//! A certificate is three things in a SEQUENCE: the bytes that were signed, the
//! algorithm that signed them, and the signature. The first of those is kept here
//! as the slice it arrived as, and the signature is checked over that slice, never
//! over a re-encoding of the fields that were parsed out of it. That is the whole
//! of the first negative: a signature that verifies over a different TBS than the
//! one presented is refused because there is only one set of bytes to verify over.
//!
//! The second and third negatives belong to the DER reader underneath, and this
//! layer inherits them: a length that claims more bytes than the buffer holds is
//! refused where it is read, and a length that claims fewer is refused because the
//! object must reach the end of the buffer exactly. A certificate is one object
//! and DER gives it no room for a second.
//!
//! The fourth and fifth are about names, and they are the same mistake in two
//! shapes: treating a name match as a link. An issuer name is a string somebody
//! typed, and two certificates can carry the same one with different keys, which
//! is not hypothetical: a cross-signature does it deliberately and a collision
//! does it on purpose. So a link is a signature that verified under the key of the
//! certificate above it, and an anchor is a bundled root whose key verified the
//! link into it. The chain walk below only ever descends through a certificate
//! that verified the one below, and it refuses with a message that says so when
//! names matched and no key did.
//!
//! RSASSA-PSS as a certificate signature algorithm carries its parameters, and a
//! PSS algorithm with no parameters is refused rather than read as its defaults.
//! RFC 4055's defaults are SHA-1, and this tree does not compute SHA-1, so reading
//! them here would be a silent downgrade to a hash nobody chose: the certificate
//! would be checked under an algorithm this reader cannot actually compute.
//!
//! Name comparison itself is deliberately modest. String values compare with ASCII
//! case folded and nothing else: no whitespace folding, no Unicode normalisation,
//! no attempt at the full directory-string rules. That is enough because equality
//! of names is never what makes a chain trustworthy, and a comparison that tries to
//! be clever about names is a comparison with its own bugs.

use super::der::{self, Class, Tag, universal};
use super::digest::Digest;
use super::ecdsa;
use super::rsa;
use crate::Error;

/// The refusal a chain gets when nothing it was given can be its issuer. It is a
/// constant because the wrapper below recognises it by name to replace it with a
/// sentence that says what the bundled set is and how old it is.
const NO_ISSUER: &str = "no certificate for the issuer";

/// How deep a chain may go. The walk is a loop over certificates somebody else
/// supplied, so it has a bound that is not the heap's.
pub const MAX_DEPTH: usize = 8;

fn bad(what: &str, detail: String) -> Error {
    Error::Crypto { what: what.into(), detail }
}

fn der_bad(e: der::Error) -> Error {
    Error::Crypto { what: "certificate".into(), detail: e.to_string() }
}

const OID_RSA_ENCRYPTION: [u64; 7] = [1, 2, 840, 113549, 1, 1, 1];
const OID_SHA256_RSA: [u64; 7] = [1, 2, 840, 113549, 1, 1, 11];
const OID_SHA384_RSA: [u64; 7] = [1, 2, 840, 113549, 1, 1, 12];
const OID_SHA512_RSA: [u64; 7] = [1, 2, 840, 113549, 1, 1, 13];
const OID_SHA1_RSA: [u64; 7] = [1, 2, 840, 113549, 1, 1, 5];
const OID_RSASSA_PSS: [u64; 7] = [1, 2, 840, 113549, 1, 1, 10];
const OID_MGF1: [u64; 7] = [1, 2, 840, 113549, 1, 1, 8];
const OID_ECDSA_SHA256: [u64; 7] = [1, 2, 840, 10045, 4, 3, 2];
const OID_ECDSA_SHA384: [u64; 7] = [1, 2, 840, 10045, 4, 3, 3];
const OID_SECP384R1: [u64; 5] = [1, 3, 132, 0, 34];
const OID_EC_PUBLIC_KEY: [u64; 6] = [1, 2, 840, 10045, 2, 1];
const OID_PRIME256V1: [u64; 7] = [1, 2, 840, 10045, 3, 1, 7];
const OID_BASIC_CONSTRAINTS: [u64; 4] = [2, 5, 29, 19];
const OID_SUBJECT_ALT_NAME: [u64; 4] = [2, 5, 29, 17];

/// An AlgorithmIdentifier: an object identifier and the parameters exactly as
/// they arrived, since some algorithms need them and the rest ignore them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Algorithm {
    pub oid: Vec<u64>,
    pub params: Option<Vec<u8>>,
}

impl Algorithm {
    fn name(&self) -> String {
        let named = match self.oid.as_slice() {
            o if o == OID_RSA_ENCRYPTION => "rsaEncryption",
            o if o == OID_SHA256_RSA => "sha256WithRSAEncryption",
            o if o == OID_SHA384_RSA => "sha384WithRSAEncryption",
            o if o == OID_SHA512_RSA => "sha512WithRSAEncryption",
            o if o == OID_SHA1_RSA => "sha1WithRSAEncryption",
            o if o == OID_RSASSA_PSS => "rsassaPss",
            o if o == OID_ECDSA_SHA256 => "ecdsa-with-SHA256",
            o if o == OID_ECDSA_SHA384 => "ecdsa-with-SHA384",
            o if o == OID_EC_PUBLIC_KEY => "id-ecPublicKey",
            o if o == OID_PRIME256V1 => "prime256v1",
            o if o == OID_SECP384R1 => "secp384r1",
            _ => "",
        };
        if named.is_empty() {
            der::object_id_text(&self.oid)
        } else {
            named.to_string()
        }
    }

    /// The digest, for the PKCS#1 v1.5 signature algorithms that name one.
    fn rsa_digest(&self) -> Option<Digest> {
        match self.oid.as_slice() {
            o if o == OID_SHA256_RSA => Some(Digest::Sha256),
            o if o == OID_SHA384_RSA => Some(Digest::Sha384),
            o if o == OID_SHA512_RSA => Some(Digest::Sha512),
            _ => None,
        }
    }

    /// The digest, for the ECDSA signature algorithms that name one. The curve is
    /// not named by the signature algorithm: it comes from the key, which is why
    /// the key below refuses a curve it does not know rather than guessing one.
    fn ecdsa_digest(&self) -> Option<Digest> {
        match self.oid.as_slice() {
            o if o == OID_ECDSA_SHA256 => Some(Digest::Sha256),
            o if o == OID_ECDSA_SHA384 => Some(Digest::Sha384),
            _ => None,
        }
    }
}

/// A public key a certificate can be checked with: the two algorithms this tree
/// verifies, and no others.
///
/// The type exists so that a key and the signature algorithm are checked against
/// each other at the point of use. An RSA key cannot verify an ECDSA signature
/// whatever the bytes say, and a certificate that names one algorithm and carries
/// a key of the other is refused with that as the reason instead of a signature
/// failure that blames the wrong thing.
#[derive(Clone, Debug)]
pub enum Key {
    Rsa(rsa::PublicKey),
    Ecdsa(ecdsa::PublicKey),
}

/// One attribute of one relative distinguished name. `normalized` is what two
/// names are compared on, `text` is what a person is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub oid: Vec<u64>,
    pub normalized: Vec<u8>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rdn {
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub rdns: Vec<Rdn>,
}

impl Name {
    /// Two names are the same when they have the same structure and the same
    /// values. Case is folded for the string types and nothing else is touched.
    pub fn equal(&self, other: &Name) -> bool {
        self.rdns == other.rdns
    }

    /// How a person reads it: "C=EG, O=Sigha Test, CN=Sigha Test Root".
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        for rdn in &self.rdns {
            for a in &rdn.attributes {
                let key = match a.oid.as_slice() {
                    [2, 5, 4, 3] => "CN",
                    [2, 5, 4, 6] => "C",
                    [2, 5, 4, 7] => "L",
                    [2, 5, 4, 8] => "ST",
                    [2, 5, 4, 10] => "O",
                    [2, 5, 4, 11] => "OU",
                    _ => "",
                };
                if key.is_empty() {
                    parts.push(format!("{}=#{}", der::object_id_text(&a.oid), der::hex(&a.normalized)));
                } else {
                    parts.push(format!("{}={}", key, a.text));
                }
            }
        }
        parts.join(", ")
    }
}

/// Whether a certificate may sign another. RFC 5280 section 4.2.1.9: a
/// certificate that is not a CA cannot issue one, whatever its name is and
/// whatever its key did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasicConstraints {
    pub ca: bool,
    pub path_len: Option<u64>,
}

/// A subject public key: the algorithm and the bits the algorithm reads.
#[derive(Clone, Debug)]
pub struct Spki {
    pub algorithm: Algorithm,
    pub key: Vec<u8>,
}

impl Spki {
    /// The key as an RSA public key, refusing anything else by name. The bits are
    /// a DER `RSAPublicKey ::= SEQUENCE { modulus INTEGER, publicExponent INTEGER }`.
    pub fn rsa(&self) -> Result<rsa::PublicKey, Error> {
        if self.algorithm.oid != OID_RSA_ENCRYPTION {
            return Err(bad(
                "certificate",
                format!("a {} key where an RSA key was needed", self.algorithm.name()),
            ));
        }
        let seq = der::single(&self.key).map_err(der_bad)?;
        seq.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
        let mut r = seq.content();
        let n = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
        let e = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
        r.finish().map_err(der_bad)?;
        let n = der::integer(&n).map_err(der_bad)?;
        let e = der::integer(&e).map_err(der_bad)?;
        rsa::PublicKey::new(n, e)
    }

    /// The key as whichever of the two algorithms this tree verifies, refusing
    /// anything else by name.
    ///
    /// For a curve the parameters must be the object identifier of the curve
    /// itself. A key whose parameters are absent, or are the explicit parameters a
    /// certificate may carry instead, is refused rather than read as the curve its
    /// length suggests: P-256 and any other 256-bit curve have keys of the same
    /// size, and reading the size as the curve is how a key from one curve gets
    /// checked against another.
    pub fn key(&self) -> Result<Key, Error> {
        if self.algorithm.oid == OID_RSA_ENCRYPTION {
            return Ok(Key::Rsa(self.rsa()?));
        }
        if self.algorithm.oid == OID_EC_PUBLIC_KEY {
            let params = self.algorithm.params.as_deref().unwrap_or_default();
            let named = der::single(params)
                .map_err(der_bad)
                .and_then(|tlv| der::object_id(&tlv).map_err(der_bad));
            let named = match named {
                Ok(oid) => oid,
                Err(_) => {
                    return Err(bad(
                        "certificate",
                        "an elliptic curve key whose parameters are not the identifier of a curve".into(),
                    ));
                }
            };
            let curve = if named == OID_PRIME256V1 {
                ecdsa::Curve::P256
            } else if named == OID_SECP384R1 {
                ecdsa::Curve::P384
            } else {
                return Err(bad(
                    "certificate",
                    format!(
                        "a key on the curve {}, and the curves this tree verifies are prime256v1 and secp384r1",
                        der::object_id_text(&named)
                    ),
                ));
            };
            return Ok(Key::Ecdsa(ecdsa::PublicKey::from_sec1(curve, &self.key)?));
        }
        Err(bad(
            "certificate",
            format!("a {} key where a key this tree verifies was needed", self.algorithm.name()),
        ))
    }
}

#[derive(Clone, Debug)]
pub struct Certificate {
    /// The tbsCertificate as it arrived, header and all: the bytes the signature
    /// is over.
    pub tbs: Vec<u8>,
    pub version: u32,
    pub serial: Vec<u8>,
    pub tbs_algorithm: Algorithm,
    pub signature_algorithm: Algorithm,
    pub issuer: Name,
    pub subject: Name,
    pub not_before: i64,
    pub not_after: i64,
    pub spki: Spki,
    pub signature: Vec<u8>,
    pub basic_constraints: Option<BasicConstraints>,
    /// The dNSName entries of the subject alternative name extension, lowercased.
    /// These are the names the certificate is for; the common name is not one of
    /// them, whatever it says.
    pub names: Vec<String>,
}

fn parse_algorithm(tlv: &der::Tlv<'_>) -> Result<Algorithm, Error> {
    tlv.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = tlv.content();
    let oid = der::object_id(&r.read_tag(Tag::universal(universal::OBJECT_ID)).map_err(der_bad)?).map_err(der_bad)?;
    let params = if r.done() { None } else { Some(r.read().map_err(der_bad)?.raw.to_vec()) };
    r.finish().map_err(der_bad)?;
    Ok(Algorithm { oid, params })
}

fn string_of(tlv: &der::Tlv<'_>) -> Result<String, Error> {
    let bytes = der::text(tlv).map_err(der_bad)?;
    let s = match tlv.tag.number {
        universal::BMP_STRING => {
            let mut out = String::new();
            for pair in bytes.chunks(2) {
                let hi = u16::from(*pair.first().unwrap_or(&0));
                let lo = u16::from(*pair.get(1).unwrap_or(&0));
                if let Some(c) = char::from_u32(u32::from((hi << 8) | lo)) {
                    out.push(c);
                }
            }
            out
        }
        universal::UNIVERSAL_STRING => {
            let mut out = String::new();
            for quad in bytes.chunks(4) {
                let mut v: u32 = 0;
                for b in quad {
                    v = (v << 8) | u32::from(*b);
                }
                if let Some(c) = char::from_u32(v) {
                    out.push(c);
                }
            }
            out
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    Ok(s)
}

fn parse_name(tlv: &der::Tlv<'_>) -> Result<Name, Error> {
    tlv.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = tlv.content();
    let mut rdns = Vec::new();
    while !r.done() {
        let set = r.read_tag(Tag::constructed(universal::SET)).map_err(der_bad)?;
        let mut sr = set.content();
        let mut attributes = Vec::new();
        while !sr.done() {
            let seq = sr.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
            let mut ar = seq.content();
            let oid = der::object_id(&ar.read_tag(Tag::universal(universal::OBJECT_ID)).map_err(der_bad)?).map_err(der_bad)?;
            let value = ar.read().map_err(der_bad)?;
            ar.finish().map_err(der_bad)?;
            let bytes = der::text(&value).map_err(der_bad)?;
            // Case is folded for the types that have a case. BMPString and
            // UniversalString are UTF-16 and UTF-32, where folding ASCII bytes
            // would be folding the wrong bytes.
            let normalized = match value.tag.number {
                universal::BMP_STRING | universal::UNIVERSAL_STRING => bytes.to_vec(),
                _ => bytes.to_ascii_lowercase(),
            };
            attributes.push(Attribute { oid, normalized, text: string_of(&value)? });
        }
        rdns.push(Rdn { attributes });
    }
    Ok(Name { rdns })
}

fn parse_spki(tlv: &der::Tlv<'_>) -> Result<Spki, Error> {
    tlv.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = tlv.content();
    let algorithm = parse_algorithm(&r.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?)?;
    let bits = r.read_tag(Tag::universal(universal::BIT_STRING)).map_err(der_bad)?;
    let (key, unused) = der::bit_string(&bits).map_err(der_bad)?;
    if unused != 0 {
        return Err(bad("certificate", "a public key with unused bits".into()));
    }
    r.finish().map_err(der_bad)?;
    Ok(Spki { algorithm, key: key.to_vec() })
}

fn parse_basic_constraints(bytes: &[u8]) -> Result<BasicConstraints, Error> {
    let seq = der::single(bytes).map_err(der_bad)?;
    seq.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = seq.content();
    let mut ca = false;
    let mut path_len = None;
    // An empty basicConstraints is not a malformed one: `CA:FALSE` with no path
    // length is exactly what openssl writes for an ordinary leaf, and it is a
    // SEQUENCE with nothing in it. Asking what the next tag is without first
    // asking whether there is one refused every ordinary leaf certificate there
    // is, which is how this was found: a leaf made for the purpose below would
    // not parse.
    if !r.done() && r.peek().map_err(der_bad)? == Tag::universal(universal::BOOLEAN) {
        ca = der::boolean(&r.read().map_err(der_bad)?).map_err(der_bad)?;
    }
    if !r.done() {
        let i = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
        path_len = Some(der::integer_u64(&i).map_err(der_bad)?);
    }
    r.finish().map_err(der_bad)?;
    Ok(BasicConstraints { ca, path_len })
}

/// The extensions a chain cares about, out of the `[3]` wrapper. Everything else
/// is stepped over: this reader decides whether a chain holds, not whether a
/// certificate is well thought of.
/// What this reader takes from a certificate's extensions: the basic
/// constraints, which decide whether it may sign another, and the subject
/// alternative names, which decide whether it is the certificate for a host.
fn parse_extensions(wrapper: &der::Tlv<'_>) -> Result<Extensions, Error> {
    let seq = wrapper.content().read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = seq.content();
    let mut found = Extensions::default();
    while !r.done() {
        let ext = r.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
        let mut er = ext.content();
        let oid = der::object_id(&er.read_tag(Tag::universal(universal::OBJECT_ID)).map_err(der_bad)?).map_err(der_bad)?;
        if er.peek().map_err(der_bad)? == Tag::universal(universal::BOOLEAN) {
            let _critical = der::boolean(&er.read().map_err(der_bad)?).map_err(der_bad)?;
        }
        let value = der::octet_string(&er.read_tag(Tag::universal(universal::OCTET_STRING)).map_err(der_bad)?).map_err(der_bad)?;
        er.finish().map_err(der_bad)?;
        if oid == OID_BASIC_CONSTRAINTS {
            found.basic_constraints = Some(parse_basic_constraints(value)?);
        } else if oid == OID_SUBJECT_ALT_NAME {
            found.names = parse_subject_alt_names(value)?;
        }
    }
    Ok(found)
}

#[derive(Default)]
struct Extensions {
    basic_constraints: Option<BasicConstraints>,
    names: Vec<String>,
}

/// The dNSName entries of a subjectAltName extension, and nothing else. An
/// iPAddress is not a name this client asks for, and the other GeneralName forms
/// are not names a server is reached by, so they are stepped over rather than
/// guessed at. A name that is not ascii is refused instead of converted: names
/// are compared byte for byte, and a converted one is a different name.
fn parse_subject_alt_names(value: &[u8]) -> Result<Vec<String>, Error> {
    let tlv = der::single(value).map_err(der_bad)?;
    tlv.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = tlv.content();
    let mut names = Vec::new();
    while !r.done() {
        let general = r.read().map_err(der_bad)?;
        if general.tag.class != Class::Context {
            return Err(bad("certificate", format!("{} inside a subjectAltName", general.tag)));
        }
        if general.tag.number != 2 {
            continue;
        }
        let name = std::str::from_utf8(general.body)
            .map_err(|_| bad("certificate", "a dNSName that is not ascii".into()))?;
        names.push(name.to_ascii_lowercase());
    }
    Ok(names)
}

/// RFC 6125 name matching, the strict half of it. The whole leftmost label may be
/// a wildcard and nothing else may be, a wildcard stands for exactly one label,
/// and it never stands for the last two, so `*.com` matches nothing here.
fn dns_name_matches(pattern: &str, host: &str) -> bool {
    if pattern.is_empty() || host.is_empty() {
        return false;
    }
    match pattern.strip_prefix("*.") {
        Some(rest) => {
            if rest.is_empty() || rest.contains('*') || !rest.contains('.') {
                return false;
            }
            match host.split_once('.') {
                Some((label, tail)) => !label.is_empty() && tail == rest,
                None => false,
            }
        }
        None => !pattern.contains('*') && pattern == host,
    }
}

/// One certificate, from the bytes of one DER object and nothing after it.
pub fn parse(bytes: &[u8]) -> Result<Certificate, Error> {
    let outer = der::single(bytes).map_err(der_bad)?;
    outer.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = outer.content();
    let tbs_tlv = r.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let outer_alg = r.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let sig_tlv = r.read_tag(Tag::universal(universal::BIT_STRING)).map_err(der_bad)?;
    r.finish().map_err(der_bad)?;
    let signature_algorithm = parse_algorithm(&outer_alg)?;
    let (signature, unused) = der::bit_string(&sig_tlv).map_err(der_bad)?;
    if unused != 0 {
        return Err(bad("certificate", "a signature with unused bits".into()));
    }

    let mut t = tbs_tlv.content();
    let version = if t.peek().map_err(der_bad)? == Tag::context(0, true) {
        let v = t.read_tag(Tag::context(0, true)).map_err(der_bad)?;
        let mut vr = v.content();
        let i = vr.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
        vr.finish().map_err(der_bad)?;
        u32::try_from(der::integer_u64(&i).map_err(der_bad)? + 1).unwrap_or(0)
    } else {
        1
    };
    let serial = der::integer(&t.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?)
        .map_err(der_bad)?
        .to_vec();
    let tbs_algorithm = parse_algorithm(&t.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?)?;
    let issuer = parse_name(&t.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?)?;
    let validity = t.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut vr = validity.content();
    let not_before = der::time(&vr.read().map_err(der_bad)?).map_err(der_bad)?;
    let not_after = der::time(&vr.read().map_err(der_bad)?).map_err(der_bad)?;
    vr.finish().map_err(der_bad)?;
    let subject = parse_name(&t.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?)?;
    let spki = parse_spki(&t.read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?)?;
    let mut basic_constraints = None;
    let mut names: Vec<String> = Vec::new();
    while !t.done() {
        let extra = t.read().map_err(der_bad)?;
        if extra.tag.class != Class::Context || !(1..=3).contains(&extra.tag.number) {
            return Err(bad("certificate", format!("{} where a version 3 field belongs", extra.tag)));
        }
        if extra.tag.number == 3 {
            let extensions = parse_extensions(&extra)?;
            basic_constraints = extensions.basic_constraints;
            names = extensions.names;
        }
    }

    // RFC 5280 section 4.1.1.2: the algorithm outside and the one inside the tbs
    // must be the same. A certificate where they differ is a certificate with two
    // answers to what was signed, which is the shape of a substitution attack and
    // never a certificate a CA meant to issue.
    if tbs_algorithm != signature_algorithm {
        return Err(bad(
            "certificate",
            format!(
                "the signature algorithm outside the tbs is {}, and inside it is {}",
                signature_algorithm.name(),
                tbs_algorithm.name()
            ),
        ));
    }

    Ok(Certificate {
        tbs: tbs_tlv.raw.to_vec(),
        version,
        serial,
        tbs_algorithm,
        signature_algorithm,
        issuer,
        subject,
        not_before,
        not_after,
        spki,
        signature: signature.to_vec(),
        basic_constraints,
        names,
    })
}

/// The parameters of RSASSA-PSS, when a certificate names it as its signature
/// algorithm. The defaults in RFC 4055 are SHA-1, which this tree does not
/// compute, so a PSS algorithm with no parameters is refused rather than read as
/// the defaults.
struct PssParams {
    digest: Digest,
    mgf_digest: Digest,
    salt_len: usize,
}

impl PssParams {
    fn parse(params: Option<&[u8]>) -> Result<PssParams, Error> {
        let params = params.ok_or_else(|| {
            bad("certificate", "RSASSA-PSS with no parameters, and the defaults are SHA-1".into())
        })?;
        let seq = der::single(params).map_err(der_bad)?;
        seq.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
        let mut r = seq.content();
        let mut digest = None;
        let mut mgf_digest = None;
        let mut salt_len = 20usize;
        let mut trailer = 1u64;
        while !r.done() {
            let field = r.read().map_err(der_bad)?;
            if field.tag.class != Class::Context {
                return Err(bad("certificate", format!("{} inside the PSS parameters", field.tag)));
            }
            match field.tag.number {
                0 => {
                    let inner = field.content().read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
                    let alg = parse_algorithm(&inner)?;
                    digest = Digest::from_oid(&alg.oid);
                    if digest.is_none() {
                        return Err(bad("certificate", format!("PSS over {}, which this tree does not compute", alg.name())));
                    }
                }
                1 => {
                    let inner = field.content().read_tag(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
                    let alg = parse_algorithm(&inner)?;
                    if alg.oid != OID_MGF1 {
                        return Err(bad("certificate", format!("{} as a mask function, and only MGF1 is defined", alg.name())));
                    }
                    let inner_params = alg.params.clone();
                    let inner_seq = der::single(inner_params.as_deref().unwrap_or_default()).map_err(der_bad)?;
                    let hash = parse_algorithm(&inner_seq)?;
                    mgf_digest = Digest::from_oid(&hash.oid);
                    if mgf_digest.is_none() {
                        return Err(bad("certificate", format!("MGF1 over {}, which this tree does not compute", hash.name())));
                    }
                }
                2 => {
                    let mut c = field.content();
                    let i = c.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
                    c.finish().map_err(der_bad)?;
                    salt_len = usize::try_from(der::integer_u64(&i).map_err(der_bad)?).unwrap_or(usize::MAX);
                }
                3 => {
                    let mut c = field.content();
                    let i = c.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
                    c.finish().map_err(der_bad)?;
                    trailer = der::integer_u64(&i).map_err(der_bad)?;
                }
                other => return Err(bad("certificate", format!("[{}] inside the PSS parameters", other))),
            }
        }
        let digest = digest.ok_or_else(|| bad("certificate", "RSASSA-PSS without a hash".into()))?;
        let mgf_digest = mgf_digest.ok_or_else(|| bad("certificate", "RSASSA-PSS without a mask function".into()))?;
        if trailer != 1 {
            return Err(bad("certificate", format!("PSS with trailer field {}, and only 1 is defined", trailer)));
        }
        Ok(PssParams { digest, mgf_digest, salt_len })
    }
}

impl Certificate {
    /// Whether this certificate's own signature verifies under `key`. The bytes
    /// verified are `self.tbs`, the slice that arrived.
    pub fn verify_signed_by(&self, key: &Key) -> Result<(), Error> {
        if let Some(d) = self.tbs_algorithm.rsa_digest() {
            return match key {
                Key::Rsa(k) => k.verify_pkcs1_v1_5(d, &self.tbs, &self.signature),
                Key::Ecdsa(_) => Err(bad(
                    "certificate",
                    format!("a {} signature over an elliptic curve key, and the algorithm and the key are a pair", self.tbs_algorithm.name()),
                )),
            };
        }
        if let Some(d) = self.tbs_algorithm.ecdsa_digest() {
            return match key {
                Key::Ecdsa(k) => k.verify(&d.hash(&self.tbs), &self.signature),
                Key::Rsa(_) => Err(bad(
                    "certificate",
                    format!("a {} signature over an RSA key, and the algorithm and the key are a pair", self.tbs_algorithm.name()),
                )),
            };
        }
        if self.tbs_algorithm.oid == OID_RSASSA_PSS {
            let p = PssParams::parse(self.tbs_algorithm.params.as_deref())?;
            if p.mgf_digest != p.digest {
                return Err(bad(
                    "certificate",
                    format!(
                        "PSS over {} with a mask function over {}",
                        p.digest.name(),
                        p.mgf_digest.name()
                    ),
                ));
            }
            return match key {
                Key::Rsa(k) => k.verify_pss(p.digest, &self.tbs, &self.signature, p.salt_len),
                Key::Ecdsa(_) => Err(bad(
                    "certificate",
                    format!("a {} signature over an elliptic curve key, and the algorithm and the key are a pair", self.tbs_algorithm.name()),
                )),
            };
        }
        if self.tbs_algorithm.oid == OID_SHA1_RSA {
            return Err(bad("certificate", "sha1WithRSAEncryption, and this tree has no SHA-1".into()));
        }
        Err(bad(
            "certificate",
            format!("{} is not a signature algorithm this tree can verify", self.tbs_algorithm.name()),
        ))
    }

    /// Whether this certificate is the same key under the same name as another.
    /// This is how an anchor is recognised, and it is never how a link is made.
    pub fn same_key_as(&self, other: &Certificate) -> bool {
        self.subject.equal(&other.subject) && self.spki.key == other.spki.key
    }

    /// Whether this certificate is the certificate for `host`.
    ///
    /// The subject alternative names decide, and the common name is not consulted
    /// even when there are none: RFC 9525 §6.2 stopped a CN from standing in for a
    /// name, because a CN is a display name a CA does not check the way it checks
    /// a SAN. A certificate with no dNSName therefore matches nothing, which is
    /// the safe direction to be wrong in.
    pub fn matches_name(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
            return false;
        }
        self.names.iter().any(|pattern| dns_name_matches(pattern, &host))
    }

    /// Whether this certificate is its own issuer: the name it carries as issuer is
    /// the name it carries as subject, and the signature on it verifies under the key
    /// it carries. Both halves are needed. A name is a claim; the signature is what
    /// makes the claim true. A certificate that says it issued itself while its own
    /// key did not sign it is broken in a way that belongs to the chain as a
    /// signature that did not verify, not as an anchor nobody carries.
    pub fn self_signed(&self) -> bool {
        if !self.subject.equal(&self.issuer) {
            return false;
        }
        match self.spki.key() {
            Ok(key) => self.verify_signed_by(&key).is_ok(),
            Err(_) => false,
        }
    }

    pub fn valid_at(&self, now: i64) -> bool {
        self.not_before <= now && now <= self.not_after
    }
}

/// Walk from a leaf to a bundled root, verifying every link with the key of the
/// certificate above it. Returns the number of links.
///
/// The only way down is through a certificate whose key verified the signature of
/// the one below: a name match alone never moves the walk, and a chain that ends
/// at a certificate whose name matches a root but whose key did not sign the link
/// is refused with that as the reason.
pub fn verify_chain(leaf: &Certificate, intermediates: &[Certificate], roots: &[Certificate], now: i64) -> Result<usize, Error> {
    let mut current = leaf;
    for depth in 0..MAX_DEPTH {
        if !current.valid_at(now) {
            return Err(bad(
                "chain",
                format!(
                    "{} is outside its validity window at {} ({} to {})",
                    current.subject.text(),
                    now,
                    current.not_before,
                    current.not_after
                ),
            ));
        }
        if roots.iter().any(|r| r.same_key_as(current)) {
            return Ok(depth);
        }
        let mut matched_by_name = 0;
        let mut next: Option<&Certificate> = None;
        let mut key_refused: Option<String> = None;
        for candidate in intermediates.iter().chain(roots.iter()) {
            if !candidate.subject.equal(&current.issuer) {
                continue;
            }
            // A certificate that is issued by itself is not its own issuer here. Its
            // signature verifies under its own key, so following it would walk in a
            // circle until the depth limit and report that as the reason. If it is in
            // the set, the shortcut above has already returned; if it is not, the
            // chain ends at it and the next round says which name it ended at.
            if candidate.tbs == current.tbs && candidate.spki.key == current.spki.key {
                continue;
            }
            matched_by_name += 1;
            let key = match candidate.spki.key() {
                Ok(k) => k,
                Err(e) => {
                    // A key this tree cannot read is not a link either, but the
                    // reason is kept: a chain that fails because the issuer's key
                    // is of an algorithm nobody here verifies should say so rather
                    // than report a signature that did not verify.
                    if key_refused.is_none() {
                        key_refused = Some(e.to_string());
                    }
                    continue;
                }
            };
            if current.verify_signed_by(&key).is_ok() {
                next = Some(candidate);
                break;
            }
        }
        match next {
            Some(candidate) => {
                if roots.iter().any(|r| r.same_key_as(candidate)) {
                    return Ok(depth + 1);
                }
                // A certificate that signed another and is not a CA did not
                // issue it, however well the signature verifies. An anchor is
                // trusted because it is bundled, so this is asked of everything
                // between the leaf and the anchor.
                let is_ca = candidate.basic_constraints.as_ref().map(|b| b.ca).unwrap_or(false);
                if !is_ca {
                    return Err(bad(
                        "chain",
                        format!(
                            "{} signed {}, and it does not say it is a CA",
                            candidate.subject.text(),
                            current.subject.text()
                        ),
                    ));
                }
                current = candidate;
            }
            None if matched_by_name > 0 => {
                return Err(bad(
                    "chain",
                    format!(
                        "the issuer name {} matches a certificate whose key did not sign {}, and a name is not a link{}",
                        current.issuer.text(),
                        current.subject.text(),
                        match key_refused {
                            Some(e) => format!(" (and its key was refused: {e})"),
                            None => String::new(),
                        }
                    ),
                ));
            }
            None => {
                return Err(bad("chain", format!("{} {}", NO_ISSUER, current.issuer.text())));
            }
        }
    }
    Err(bad("chain", format!("deeper than {} links", MAX_DEPTH)))
}

/// Walk from a leaf to the root set this build carries, and when the chain ends at an
/// issuer that is not in it, say what the set is.
///
/// The date is not decoration and it is not offered every time. There are two
/// different facts behind "no anchor" and a person acts differently on each: either
/// the chain was issued after the set was taken, in which case a newer set could
/// carry the issuer and updating is the right move, or every certificate in the
/// chain predates the set, in which case the issuer was never in it and looking for
/// a newer set is wasted effort. So the date appears in the first sentence and the
/// second says plainly that a newer set would not change the answer.
///
/// A root this build carries and cannot verify never reaches this function: the walk
/// refuses it earlier, naming the curve, and no date belongs in that sentence
/// either, because the set is current and the problem is the key.
pub fn verify_chain_bundled(leaf: &Certificate, intermediates: &[Certificate], now: i64) -> Result<usize, Error> {
    let roots = super::roots::bundled()?;
    match verify_chain(leaf, intermediates, roots, now) {
        Ok(links) => Ok(links),
        Err(e) => Err(explain_no_anchor(e, leaf, intermediates)),
    }
}

/// The refusal with the set's age in it, when the age could be the reason.
///
/// The sentence that arrives from the walk names the issuer it ended at, and that
/// name is the only thing in the refusal a person can act on: it says which
/// certificate is missing. So it is kept and the age is appended to it. This
/// function used to replace it with a sentence about the set, which read the same
/// for every chain that ends this way and made a leaf that issued itself
/// indistinguishable from a root this build does not carry. Both said the set does
/// not contain the issuer, and only one of them was asking for a newer set.
///
/// A leaf that is its own issuer gets neither the date nor the suggestion, because
/// no set, now or later, would make it a chain.
fn explain_no_anchor(e: Error, leaf: &Certificate, intermediates: &[Certificate]) -> Error {
    if !e.to_string().contains(NO_ISSUER) {
        return e;
    }
    if leaf.self_signed() {
        return bad(
            "chain",
            format!(
                "{} is its own issuer: the chain ends at the leaf itself, and no set of anchors this build carries would make it a chain",
                leaf.subject.text()
            ),
        );
    }
    // The walk's sentence is reused verbatim, so the wrapper it already carries is
    // dropped and this refusal is built once. Two prefixes on one sentence is what
    // happens when a string is nested instead of composed, and it reads like a
    // machine talking to itself.
    let said = e.to_string();
    let said = said.strip_prefix("refused in chain: ").unwrap_or(&said);
    let taken = super::roots::TAKEN;
    if issued_after_set(leaf, intermediates) {
        return bad(
            "chain",
            format!(
                "{}, and the set this build carries, taken on {}, does not contain it; the newest certificate in the chain was issued after that date, so a newer set may carry it",
                said, taken
            ),
        );
    }
    bad(
        "chain",
        format!(
            "{}, and the set this build carries, taken on {}, does not contain it; every certificate in the chain was issued before that date, so a newer set would not change the answer",
            said, taken
        ),
    )
}

/// Whether the newest certificate in a chain was issued after the set was taken,
/// which is the question that decides whether the date belongs in the refusal.
fn issued_after_set(leaf: &Certificate, intermediates: &[Certificate]) -> bool {
    let newest = intermediates.iter().map(|c| c.not_before).chain(std::iter::once(leaf.not_before)).max();
    match newest {
        Some(t) => t > set_taken_epoch(),
        None => false,
    }
}

/// The set's date as a unix timestamp, midnight UTC on the day it was taken.
fn set_taken_epoch() -> i64 {
    let taken = super::roots::TAKEN;
    let mut parts = taken.split('-');
    let y: i64 = match parts.next().and_then(|v| v.parse().ok()) {
        Some(v) => v,
        None => return 0,
    };
    let m: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let d: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    days_from_civil(y, m, d) * 86400
}

/// Days since 1970-01-01 for a proleptic Gregorian date, by Howard Hinnant's
/// days_from_civil. Written out rather than pulled in, like everything else here.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
