//! ECDSA over the two NIST prime curves this tree verifies, P-256 and P-384,
//! which are the signatures a certificate with a `prime256v1` or a `secp384r1`
//! key is checked with.
//!
//! A curve is six numbers: the field prime, the curve's a and b, the group order,
//! and the two coordinates of the base point. They are transcribed here from the
//! explicit parameter dumps `openssl ecparam -name <curve> -param_enc explicit
//! -text -noout` prints, which are the same sets FIPS 186-4 publishes. A
//! transcription error in any one of them cannot survive a signature made by a
//! signer that used the real curve, which is why the check verifies real
//! signatures rather than recomputing the parameters from a formula: the formula
//! would be the same arithmetic that is being tested.
//!
//! The arithmetic is one implementation and not two. A coordinate is however many
//! bytes its curve's modulus writes, the `Modulus` from the RSA patch counts its
//! own limbs, and the point formulas below are written over the group rather than
//! over a width. P-256 is 32-byte coordinates and P-384 is 48, and nothing in the
//! doubling, the addition or the scalar walk knows which one it is holding. That
//! is deliberate: a second hand-written path for the second curve is a second set
//! of carries to get wrong, and the third curve becomes a third.
//!
//! Field arithmetic is the `Modulus` from the RSA patch, plus the three
//! operations a curve needs and RSA never did: a sum, a difference, and an inverse
//! by Fermat's a^(n-2), which is an inverse exactly when the modulus is prime.
//! Coordinates are the bytes the modulus writes its answer in, so every operation
//! converts to limbs and back once. That costs a copy per operation and keeps one
//! arithmetic in the tree instead of two, and it is fast enough that a signature
//! check is milliseconds rather than microseconds. Nobody is handshaking with this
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

/// A curve's constant as bytes, at compile time, for a width the caller names.
// A const fn: the iterator forms that would replace these indexes are not
// available in a const context, and the loop bound is W, which is out.len().
#[allow(clippy::indexing_slicing)]
const fn hexn<const W: usize>(s: &str) -> [u8; W] {
    let b = s.as_bytes();
    assert!(b.len() == W * 2, "a field element is twice its width in hex digits");
    let mut out = [0u8; W];
    let mut i = 0;
    while i < W {
        let hi = nibble(b[i * 2]);
        let lo = nibble(b[i * 2 + 1]);
        assert!(hi != 0xff && lo != 0xff, "a field element is hex");
        out[i] = (hi << 4) | lo;
        i += 1;
    }
    out
}

// P-256, from `openssl ecparam -name prime256v1 -param_enc explicit -text`.
// p = 2^256 - 2^224 + 2^192 + 2^96 - 1, and a = p - 3, which is what makes the
// doubling formula below the short one.
const P256_P: [u8; 32] = hexn::<32>("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff");
const P256_A: [u8; 32] = hexn::<32>("ffffffff00000001000000000000000000000000fffffffffffffffffffffffc");
const P256_B: [u8; 32] = hexn::<32>("5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b");
const P256_N: [u8; 32] = hexn::<32>("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551");
const P256_GX: [u8; 32] = hexn::<32>("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296");
const P256_GY: [u8; 32] = hexn::<32>("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5");

// P-384, from `openssl ecparam -name secp384r1 -param_enc explicit -text`.
const P384_P: [u8; 48] =
    hexn::<48>("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff");
const P384_A: [u8; 48] =
    hexn::<48>("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000fffffffc");
const P384_B: [u8; 48] =
    hexn::<48>("b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef");
const P384_N: [u8; 48] =
    hexn::<48>("ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973");
const P384_GX: [u8; 48] =
    hexn::<48>("aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7");
const P384_GY: [u8; 48] =
    hexn::<48>("3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f");

/// A curve's six numbers and the width of a coordinate on it.
struct Params {
    name: &'static str,
    width: usize,
    p: &'static [u8],
    a: &'static [u8],
    b: &'static [u8],
    n: &'static [u8],
    gx: &'static [u8],
    gy: &'static [u8],
}

const P256: Params = Params {
    name: "prime256v1",
    width: 32,
    p: &P256_P,
    a: &P256_A,
    b: &P256_B,
    n: &P256_N,
    gx: &P256_GX,
    gy: &P256_GY,
};

const P384: Params = Params {
    name: "secp384r1",
    width: 48,
    p: &P384_P,
    a: &P384_A,
    b: &P384_B,
    n: &P384_N,
    gx: &P384_GX,
    gy: &P384_GY,
};

/// The curves this tree verifies. A key on any other curve is refused by name
/// where it is read, and the name in the refusal is the curve's object identifier,
/// because that is the only name the certificate itself gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    P256,
    P384,
}

impl Curve {
    fn params(self) -> &'static Params {
        match self {
            Curve::P256 => &P256,
            Curve::P384 => &P384,
        }
    }

    /// The curve's name as the parameters name it, which is what a refusal says.
    pub fn name(self) -> &'static str {
        self.params().name
    }

    /// The length of a coordinate, and of a signature component, on this curve.
    pub fn width(self) -> usize {
        self.params().width
    }

    /// The length of the uncompressed SEC1 point encoding: 0x04 then x then y.
    pub fn point_len(self) -> usize {
        1 + 2 * self.width()
    }
}

/// The field and the group order, as the two moduli the curve computes in.
struct Group {
    params: &'static Params,
    p: Modulus,
    n: Modulus,
}

impl Group {
    /// The two moduli are compile time constants, so the two refusals
    /// `Modulus::from_be` makes cannot fire: they are odd and far longer than eight
    /// bytes. The constructor is still the place that decides, so its error is
    /// passed on rather than unwrapped.
    fn new(curve: Curve) -> Result<Group, Error> {
        let params = curve.params();
        Ok(Group { params, p: Modulus::from_be(params.p)?, n: Modulus::from_be(params.n)? })
    }

    fn width(&self) -> usize {
        self.params.width
    }

    /// Zero, in a coordinate of this curve's width.
    fn zero(&self) -> Vec<u8> {
        vec![0u8; self.width()]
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
    fn infinity(g: &Group) -> Jacobian {
        Jacobian { x: g.zero(), y: g.zero(), z: g.zero() }
    }

    /// An affine point as a Jacobian one, with Z = 1.
    fn affine(g: &Group, x: &[u8], y: &[u8]) -> Jacobian {
        let mut z = g.zero();
        if let Some(last) = z.last_mut() {
            *last = 1;
        }
        Jacobian { x: x.to_vec(), y: y.to_vec(), z }
    }

    fn is_infinity(&self) -> bool {
        is_zero(&self.z)
    }
}

/// Whether a value is zero. Coordinates and scalars are compared this way rather
/// than by converting to limbs, because the question is only ever "is this the
/// zero of the field".
fn is_zero(v: &[u8]) -> bool {
    v.iter().all(|b| *b == 0)
}

/// Double a point, for a curve whose a is -3, which both of these are:
/// "dbl-2001-b" from the explicit formulas database. The three extra subtractions
/// it needs are cheaper than the general doubling's extra multiplications.
fn jdbl(g: &Group, a: &Jacobian) -> Result<Jacobian, Error> {
    if a.is_infinity() || is_zero(&a.y) {
        // Doubling a point with y = 0 gives the point at infinity, which is also
        // the answer for the point already at infinity.
        return Ok(Jacobian::infinity(g));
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
        return if s1 == s2 { jdbl(g, a) } else { Ok(Jacobian::infinity(g)) };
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
    let mut acc = Jacobian::infinity(g);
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

/// An affine point as its two coordinates, each a field element of the curve's
/// width in big-endian bytes.
type Affine = (Vec<u8>, Vec<u8>);

/// The affine point a Jacobian one names, or None for the point at infinity. This
/// is where the one inversion of a scalar multiplication is spent.
fn to_affine(g: &Group, a: &Jacobian) -> Result<Option<Affine>, Error> {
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
    let ax = fmul(g, g.params.a, x)?;
    let rhs = fadd(g, &fadd(g, &x3, &ax)?, g.params.b)?;
    Ok(lhs == rhs)
}

/// The base point of a curve, as a public key. It is on the curve by the same
/// check any key gets, and it is what a caller computing a public key from a
/// private scalar multiplies.
pub fn base_point(curve: Curve) -> Result<PublicKey, Error> {
    let params = curve.params();
    PublicKey::from_sec1(curve, &sec1_of(params.gx, params.gy))
}

/// An affine point in the uncompressed SEC1 form: 0x04 then x then y.
fn sec1_of(x: &[u8], y: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + x.len() + y.len());
    out.push(0x04);
    out.extend_from_slice(x);
    out.extend_from_slice(y);
    out
}

/// A public key: an affine point on a named curve that has been checked to be on
/// it. The curve travels with the key because a signature does not name one.
#[derive(Clone, Debug)]
pub struct PublicKey {
    curve: Curve,
    x: Vec<u8>,
    y: Vec<u8>,
}

impl PublicKey {
    /// A key from the uncompressed SEC1 form on a named curve. The compressed form
    /// is refused by name rather than decompressed: it is a second encoding with
    /// its own edge cases, and nothing in a certificate this tree reads uses it.
    pub fn from_sec1(curve: Curve, bytes: &[u8]) -> Result<PublicKey, Error> {
        let width = curve.width();
        if bytes.len() != curve.point_len() {
            return Err(bad(
                "elliptic curve key",
                format!(
                    "{} bytes where the uncompressed form on {} is {}",
                    bytes.len(),
                    curve.name(),
                    curve.point_len()
                ),
            ));
        }
        let tag = bytes.first().copied().unwrap_or(0);
        if tag == 0x00 {
            return Err(bad("elliptic curve key", "the point at infinity, which is not a key".into()));
        }
        if tag != 0x04 {
            return Err(bad(
                "elliptic curve key",
                format!("the point encoding 0x{:02x}, and only the uncompressed 0x04 is read", tag),
            ));
        }
        let x = bytes.get(1..1 + width).unwrap_or_default().to_vec();
        let y = bytes.get(1 + width..1 + 2 * width).unwrap_or_default().to_vec();
        let g = Group::new(curve)?;
        if !g.p.holds(&x) || !g.p.holds(&y) {
            return Err(bad("elliptic curve key", "a coordinate that is not less than the field prime".into()));
        }
        if !on_curve(&g, &x, &y)? {
            return Err(bad("elliptic curve key", "a point that is not on the curve".into()));
        }
        Ok(PublicKey { curve, x, y })
    }

    pub fn curve(&self) -> Curve {
        self.curve
    }

    pub fn x(&self) -> &[u8] {
        &self.x
    }

    pub fn y(&self) -> &[u8] {
        &self.y
    }

    /// Check a signature over a message digest.
    ///
    /// The digest is the hash the signature algorithm names, already computed. The
    /// rule FIPS 186-4 gives is that the number checked is the leftmost min(N, out)
    /// bits of the digest, where N is the bit length of the group order: a digest
    /// wider than the order is cut to the order's width, which is what makes
    /// ecdsa-with-SHA384 over P-256 the same check with a different hash, and a
    /// digest narrower than the order is used whole, which is what makes
    /// ecdsa-with-SHA512 over P-384 one too.
    pub fn verify(&self, digest: &[u8], signature: &[u8]) -> Result<(), Error> {
        let g = Group::new(self.curve)?;
        let width = g.width();
        let (r, s) = parse_signature(signature, width)?;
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
        let head = if digest.len() > width { digest.get(..width).unwrap_or_default() } else { digest };
        let e = g.n.reduce(head)?;
        let w = g.n.inv(&s)?;
        let u1 = g.n.mul(&e, &w)?;
        let u2 = g.n.mul(&r, &w)?;

        let base = Jacobian::affine(&g, g.params.gx, g.params.gy);
        let q = Jacobian::affine(&g, &self.x, &self.y);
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
fn parse_signature(signature: &[u8], width: usize) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let seq = der::single(signature).map_err(der_bad)?;
    seq.expect(Tag::constructed(universal::SEQUENCE)).map_err(der_bad)?;
    let mut r = seq.content();
    let rt = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
    let st = r.read_tag(Tag::universal(universal::INTEGER)).map_err(der_bad)?;
    r.finish().map_err(der_bad)?;
    Ok((component(&rt, "r", width)?, component(&st, "s", width)?))
}

/// One signature component as a number: leading zeros dropped, the sign bit
/// refused, and anything wider than the order refused rather than truncated.
fn component(tlv: &der::Tlv<'_>, name: &str, width: usize) -> Result<Vec<u8>, Error> {
    let body = der::integer(tlv).map_err(der_bad)?;
    if body.first().copied().unwrap_or(0) & 0x80 != 0 {
        return Err(bad("ecdsa signature", format!("{} is negative", name)));
    }
    let mut start = 0;
    while body.get(start).copied() == Some(0) {
        start += 1;
    }
    let digits = body.get(start..).unwrap_or_default();
    if digits.len() > width {
        return Err(bad(
            "ecdsa signature",
            format!("{} is {} bytes, wider than the order", name, digits.len()),
        ));
    }
    Ok(digits.to_vec())
}
