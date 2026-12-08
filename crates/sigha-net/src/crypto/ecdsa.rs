//! ECDSA over NIST P-256, which is the signature a certificate with a
//! `prime256v1` key is checked with.
//!
//! The curve is written out here as the six numbers that define it: the field
//! prime, the curve's a and b, the group order, and the two coordinates of the
//! base point. They are transcribed from the explicit parameter dump
//! `openssl ecparam -name prime256v1 -param_enc explicit -text -noout`, which is
//! the same set FIPS 186-4 publishes for P-256. A transcription error in any one
//! of them cannot survive a signature made by a signer that used the real curve,
//! which is why the check verifies real signatures rather than recomputing the
//! parameters from a formula: the formula would be the same arithmetic that is
//! being tested.
//!
//! Field arithmetic is the `Modulus` from the RSA patch, unchanged: a product and
//! a power modulo a number of limbs. Two operations are added to it here because
//! a curve needs them and RSA never did: a sum and a difference modulo the
//! modulus, and an inverse by Fermat, a^(n-2), which is an inverse only when n is
//! prime and is exactly what a prime field wants. Coordinates are the 32 bytes the
//! modulus writes its answer in, so every operation converts to limbs and back
//! once. That costs a copy per operation and keeps one arithmetic in the tree
//! instead of two, and it is fast enough that a signature check is a few
//! milliseconds rather than a few microseconds. Nobody is handshaking with this
//! yet.
//!
//! Points are held in Jacobian coordinates, where the affine point (x, y) is
//! (X/Z^2, Y/Z^3) and Z = 0 is the point at infinity. The reason is the inversion:
//! adding two affine points needs one, and a scalar multiplication does hundreds
//! of additions, so the affine form would pay hundreds of inversions and the
//! Jacobian form pays one at the end.
//!
//! The scalar walk is a plain double-and-add over the bits, not a constant time
//! ladder, and that is deliberate rather than unfinished: verification takes only
//! public inputs, so there is no secret for the timing to leak. Signing would need
//! the ladder, and signing is not here, because this lane holds no private keys.
//! Every signature this module has ever verified was made by something else, and a
//! reader looking for the other half of ECDSA should know that before they look for
//! it: there is no signing here, no private key, and no scalar the timing of this
//! code could betray.
//!
//! Three refusals belong to the arithmetic and not to the signature: a point that
//! is not on the curve is refused where the key is read, a signature component
//! that is zero or not less than the order is refused before any arithmetic runs,
//! and a sum that comes out as the point at infinity is refused because it has no
//! x coordinate to compare. The fourth refusal is the comparison itself: the
//! signature says a number, the arithmetic produces another, and they are equal or
//! the signature is not over this message with this key.

use super::bignum::Modulus;
use super::der::{self, Tag, universal};
use crate::Error;

fn bad(what: &str, detail: String) -> Error {
    Error::Crypto { what: what.into(), detail }
}

fn der_bad(e: der::Error) -> Error {
    Error::Crypto { what: "ecdsa signature".into(), detail: e.to_string() }
}

/// One hex digit. Anything that is not one becomes 0xff, which the const parser
/// refuses, so a mistyped constant fails at compile time rather than becoming a
/// number that looks plausible.
const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0xff,
    }
}

/// 64 hex digits as 32 bytes, at compile time.
const fn hex32(s: &str) -> [u8; 32] {
    let b = s.as_bytes();
    assert!(b.len() == 64, "a field element is 64 hex digits");
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        let hi = nibble(b[i * 2]);
        let lo = nibble(b[i * 2 + 1]);
        assert!(hi != 0xff && lo != 0xff, "a field element is hex");
        out[i] = (hi << 4) | lo;
        i += 1;
    }
    out
}

/// p = 2^256 - 2^224 + 2^192 + 2^96 - 1, the prime the coordinates live in.
const P: [u8; 32] = hex32("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff");

/// a = p - 3, which is what makes the doubling formula below the short one.
const A: [u8; 32] = hex32("ffffffff00000001000000000000000000000000fffffffffffffffffffffffc");

/// b, the constant term of y^2 = x^3 + a*x + b.
const B: [u8; 32] = hex32("5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b");

/// n, the order of the base point and the modulus the scalar arithmetic runs in.
const N: [u8; 32] = hex32("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551");

/// The base point, G.
const GX: [u8; 32] = hex32("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296");
const GY: [u8; 32] = hex32("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5");

/// A coordinate or a signature component, 32 bytes, as the modulus writes them.
const WIDTH: usize = 32;

/// One, in the coordinate encoding.
fn one() -> Vec<u8> {
    let mut v = vec![0u8; WIDTH];
    if let Some(last) = v.last_mut() {
        *last = 1;
    }
    v
}

/// Whether a 32-byte value is zero. Coordinates and scalars are compared this way
/// rather than by converting to limbs, because the question is only ever "is this
/// the zero of the field".
fn is_zero(v: &[u8]) -> bool {
    v.iter().all(|b| *b == 0)
}

/// The field and the group order, as the two moduli the curve computes in.
struct Group {
    p: Modulus,
    n: Modulus,
}

impl Group {
    /// Both moduli are compile time constants, so the two refusals
    /// `Modulus::from_be` makes cannot fire: they are odd and far longer than eight
    /// bytes. The constructor is still the place that decides, so its error is
    /// passed on rather than unwrapped.
    fn new() -> Result<Group, Error> {
        Ok(Group { p: Modulus::from_be(&P)?, n: Modulus::from_be(&N)? })
    }
}

fn fadd(g: &Group, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
    g.p.add(a, b)
}

fn fsub(g: &Group, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
    g.p.sub(a, b)
}

fn fmul(g: &Group, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
    g.p.mul(a, b)
}

/// `a` added to itself `k` times, for the small constants the curve formulas
/// carry: 2, 3, 4 and 8. Written as a shift and add so the numbers in the formulas
/// below stay readable as the numbers they are.
fn ftimes(g: &Group, a: &[u8], k: u32) -> Result<Vec<u8>, Error> {
    let mut acc: Option<Vec<u8>> = None;
    let mut base = a.to_vec();
    let mut k = k;
    while k > 0 {
        if k & 1 == 1 {
            acc = Some(match acc {
                Some(v) => fadd(g, &v, &base)?,
                None => base.clone(),
            });
        }
        base = fadd(g, &base, &base)?;
        k >>= 1;
    }
    acc.ok_or_else(|| bad("ecdsa", "a multiple of zero, which no curve formula asks for".into()))
}

/// A point in Jacobian coordinates.
#[derive(Clone)]
struct Jacobian {
    x: Vec<u8>,
    y: Vec<u8>,
    z: Vec<u8>,
}

impl Jacobian {
    fn infinity() -> Jacobian {
        Jacobian { x: vec![0u8; WIDTH], y: vec![0u8; WIDTH], z: vec![0u8; WIDTH] }
    }

    /// An affine point as a Jacobian one, with Z = 1.
    fn affine(x: &[u8], y: &[u8]) -> Jacobian {
        Jacobian { x: x.to_vec(), y: y.to_vec(), z: one() }
    }

    fn is_infinity(&self) -> bool {
        is_zero(&self.z)
    }
}

/// Double a point, for a curve whose a is -3: "dbl-2001-b" from the explicit
/// formulas database. The three extra subtractions it needs are cheaper than the
/// general doubling's extra multiplications.
fn jdbl(g: &Group, a: &Jacobian) -> Result<Jacobian, Error> {
    if a.is_infinity() || is_zero(&a.y) {
        // Doubling a point with y = 0 gives the point at infinity, which is also
        // the answer for the point already at infinity.
        return Ok(Jacobian::infinity());
    }
    let delta = fmul(g, &a.z, &a.z)?;
    let gamma = fmul(g, &a.y, &a.y)?;
    let beta = fmul(g, &a.x, &gamma)?;
    let t1 = fsub(g, &a.x, &delta)?;
    let t2 = fadd(g, &a.x, &delta)?;
    let alpha = ftimes(g, &fmul(g, &t1, &t2)?, 3)?;
    let x3 = fsub(g, &fmul(g, &alpha, &alpha)?, &ftimes(g, &beta, 8)?)?;
    let yz = fadd(g, &a.y, &a.z)?;
    let z3 = fsub(g, &fsub(g, &fmul(g, &yz, &yz)?, &gamma)?, &delta)?;
    let four_beta = ftimes(g, &beta, 4)?;
    let inner = fsub(g, &four_beta, &x3)?;
    let eight_gamma2 = ftimes(g, &fmul(g, &gamma, &gamma)?, 8)?;
    let y3 = fsub(g, &fmul(g, &alpha, &inner)?, &eight_gamma2)?;
    Ok(Jacobian { x: x3, y: y3, z: z3 })
}

/// Add two points, "add-2007-bl", with the three cases the formula cannot express:
/// either input at infinity, the two inputs equal (which is a doubling), and the
/// two inputs opposite (which is the point at infinity).
fn jadd(g: &Group, a: &Jacobian, b: &Jacobian) -> Result<Jacobian, Error> {
    if a.is_infinity() {
        return Ok(b.clone());
    }
    if b.is_infinity() {
        return Ok(a.clone());
    }
    let z1z1 = fmul(g, &a.z, &a.z)?;
    let z2z2 = fmul(g, &b.z, &b.z)?;
    let u1 = fmul(g, &a.x, &z2z2)?;
    let u2 = fmul(g, &b.x, &z1z1)?;
    let s1 = fmul(g, &fmul(g, &a.y, &b.z)?, &z2z2)?;
    let s2 = fmul(g, &fmul(g, &b.y, &a.z)?, &z1z1)?;
    let h = fsub(g, &u2, &u1)?;
    if is_zero(&h) {
        // The same x: either the same point, which doubles, or its negation,
        // which has no sum in the group.
        return if s1 == s2 { jdbl(g, a) } else { Ok(Jacobian::infinity()) };
    }
    let two_h = ftimes(g, &h, 2)?;
    let i = fmul(g, &two_h, &two_h)?;
    let j = fmul(g, &h, &i)?;
    let r = ftimes(g, &fsub(g, &s2, &s1)?, 2)?;
    let v = fmul(g, &u1, &i)?;
    let x3 = fsub(g, &fsub(g, &fmul(g, &r, &r)?, &j)?, &ftimes(g, &v, 2)?)?;
    let y3 = fsub(g, &fmul(g, &r, &fsub(g, &v, &x3)?)?, &ftimes(g, &fmul(g, &s1, &j)?, 2)?)?;
    let zsum = fadd(g, &a.z, &b.z)?;
    let z3 = fmul(g, &fsub(g, &fsub(g, &fmul(g, &zsum, &zsum)?, &z1z1)?, &z2z2)?, &h)?;
    Ok(Jacobian { x: x3, y: y3, z: z3 })
}

/// `k` times a point, by doubling and adding over the bits of `k` most significant
/// first. Starting from the point at infinity means the leading zeros need no
/// special case: doubling infinity is infinity and adding a point to infinity is
/// that point.
fn mul_point(g: &Group, k: &[u8], base: &Jacobian) -> Result<Jacobian, Error> {
    let mut acc = Jacobian::infinity();
    for byte in k {
        for bit in (0..8).rev() {
            acc = jdbl(g, &acc)?;
            if (byte >> bit) & 1 == 1 {
                acc = jadd(g, &acc, base)?;
            }
        }
    }
    Ok(acc)
}

/// The affine point a Jacobian one names, or None for the point at infinity. This
/// is where the one inversion of a scalar multiplication is spent.
fn to_affine(g: &Group, a: &Jacobian) -> Result<Option<(Vec<u8>, Vec<u8>)>, Error> {
    if a.is_infinity() {
        return Ok(None);
    }
    let zinv = g.p.inv(&a.z)?;
    let zinv2 = fmul(g, &zinv, &zinv)?;
    let x = fmul(g, &a.x, &zinv2)?;
    let y = fmul(g, &fmul(g, &a.y, &zinv2)?, &zinv)?;
    Ok(Some((x, y)))
}

/// Whether an affine point satisfies y^2 = x^3 + a*x + b. A key that does not is
/// not a point on this curve, and arithmetic on it would produce answers for a
/// curve nobody chose.
fn on_curve(g: &Group, x: &[u8], y: &[u8]) -> Result<bool, Error> {
    let lhs = fmul(g, y, y)?;
    let x2 = fmul(g, x, x)?;
    let x3 = fmul(g, &x2, x)?;
    let ax = fmul(g, &A, x)?;
    let rhs = fadd(g, &fadd(g, &x3, &ax)?, &B)?;
    Ok(lhs == rhs)
}

/// The base point, as a public key. It is on the curve by the same check any key
/// gets, and it is what a caller computing a public key from a private scalar
/// multiplies.
pub fn base_point() -> Result<PublicKey, Error> {
    PublicKey::from_sec1(&sec1_of(&GX, &GY))
}

/// An affine point in the uncompressed SEC1 form: 0x04 then x then y.
fn sec1_of(x: &[u8], y: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(PublicKey::SEC1_LEN);
    out.push(0x04);
    out.extend_from_slice(x);
    out.extend_from_slice(y);
    out
}

/// A P-256 public key: an affine point that has been checked to be on the curve.
#[derive(Clone, Debug)]
pub struct PublicKey {
    x: Vec<u8>,
    y: Vec<u8>,
}

impl PublicKey {
    /// The length of the uncompressed SEC1 form, which is what a certificate's
    /// subjectPublicKey holds for this curve.
    pub const SEC1_LEN: usize = 65;

    /// A key from the uncompressed SEC1 form. The compressed form is refused by
    /// name rather than decompressed: it is a second encoding with its own edge
    /// cases, and nothing in a certificate this tree reads uses it.
    pub fn from_sec1(bytes: &[u8]) -> Result<PublicKey, Error> {
        if bytes.len() != Self::SEC1_LEN {
            return Err(bad(
                "p-256 key",
                format!("{} bytes where the uncompressed form is {}", bytes.len(), Self::SEC1_LEN),
            ));
        }
        let tag = bytes.first().copied().unwrap_or(0);
        if tag == 0x00 {
            return Err(bad("p-256 key", "the point at infinity, which is not a key".into()));
        }
        if tag != 0x04 {
            return Err(bad(
                "p-256 key",
                format!("the point encoding 0x{:02x}, and only the uncompressed 0x04 is read", tag),
            ));
        }
        let x = bytes.get(1..33).unwrap_or_default().to_vec();
        let y = bytes.get(33..65).unwrap_or_default().to_vec();
        let g = Group::new()?;
        if !g.p.holds(&x) || !g.p.holds(&y) {
            return Err(bad("p-256 key", "a coordinate that is not less than the field prime".into()));
        }
        if !on_curve(&g, &x, &y)? {
            return Err(bad("p-256 key", "a point that is not on the curve".into()));
        }
        Ok(PublicKey { x, y })
    }

    pub fn x(&self) -> &[u8] {
        &self.x
    }

    pub fn y(&self) -> &[u8] {
        &self.y
    }

    /// Check a signature over a message digest.
    ///
    /// The digest is the hash the signature algorithm names, already computed. A
    /// digest longer than the order is cut to its leftmost 32 bytes, which is the
    /// rule FIPS 186-4 gives for a hash wider than the group, and that is what
    /// makes ecdsa-with-SHA384 over P-256 the same check with a different hash. A
    /// digest shorter than 32 bytes is refused rather than shifted up: this tree
    /// computes SHA-256 and longer, so a short digest here would be a hash from
    /// somewhere else arriving without its rule.
    pub fn verify(&self, digest: &[u8], signature: &[u8]) -> Result<(), Error> {
        let (r, s) = parse_signature(signature)?;
        let g = Group::new()?;
        if is_zero(&r) {
            return Err(bad("ecdsa signature", "r is zero".into()));
        }
        if is_zero(&s) {
            return Err(bad("ecdsa signature", "s is zero".into()));
        }
        if !g.n.holds(&r) {
            return Err(bad("ecdsa signature", "r is not less than the order of the group".into()));
        }
        if !g.n.holds(&s) {
            return Err(bad("ecdsa signature", "s is not less than the order of the group".into()));
        }
        if digest.len() < WIDTH {
            return Err(bad(
                "ecdsa signature",
                format!(
                    "a {} byte digest, and this curve is checked with the leftmost 32 bytes of a digest that is at least 32",
                    digest.len()
                ),
            ));
        }
        let e = g.n.reduce(digest.get(..WIDTH).unwrap_or_default())?;
        let w = g.n.inv(&s)?;
        let u1 = g.n.mul(&e, &w)?;
        let u2 = g.n.mul(&r, &w)?;

        let base = Jacobian::affine(&GX, &GY);
        let q = Jacobian::affine(&self.x, &self.y);
        let p1 = mul_point(&g, &u1, &base)?;
        let p2 = mul_point(&g, &u2, &q)?;
        let sum = jadd(&g, &p1, &p2)?;
        let (x, _y) = match to_affine(&g, &sum)? {
            Some(point) => point,
            None => {
                return Err(bad(
                    "ecdsa signature",
                    "u1*G + u2*Q is the point at infinity, which no signature names".into(),
                ));
            }
        };
        let v = g.n.reduce(&x)?;
        if v != r {
            return Err(bad("ecdsa signature", "the signature is not over this message with this key".into()));
        }
        Ok(())
    }
}

/// The two components of a signature: a DER `SEQUENCE { INTEGER r, INTEGER s }`.
/// The reader underneath refuses a non-minimal integer, an integer that does not
/// fit the length it claims, and anything after the second one, which is most of
/// what the published negative vectors are.
fn parse_signature(signature: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let seq = der::single(signature).map_err(der_bad)?;
    seq.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = seq.content();
    let rt = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
    let st = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
    r.finish().map_err(der_bad)?;
    Ok((component(&rt, "r")?, component(&st, "s")?))
}

/// One signature component as a number: leading zeros dropped, the sign bit
/// refused, and anything wider than the order refused rather than truncated.
fn component(tlv: &der::Tlv<'_>, name: &str) -> Result<Vec<u8>, Error> {
    let body = der::integer(tlv).map_err(der_bad)?;
    if body.first().copied().unwrap_or(0) & 0x80 != 0 {
        return Err(bad("ecdsa signature", format!("{} is negative", name)));
    }
    let mut start = 0;
    while body.get(start).copied() == Some(0) {
        start += 1;
    }
    let digits = body.get(start..).unwrap_or_default();
    if digits.len() > WIDTH {
        return Err(bad(
            "ecdsa signature",
            format!("{} is {} bytes, wider than the order", name, digits.len()),
        ));
    }
    Ok(digits.to_vec())
}
