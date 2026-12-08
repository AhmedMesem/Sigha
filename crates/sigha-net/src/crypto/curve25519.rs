//! X25519 (RFC 7748): the curve the handshake will agree a key on.
//!
//! A field element is five 51-bit limbs in a `u64` each, the shape that keeps
//! every product inside a `u128` without a bignum. The ladder is the document's,
//! and the conditional swap is done with a mask rather than a branch, so the
//! sequence of operations does not depend on the scalar's bits.
//!
//! The refusal that matters here is on the output: a shared secret of all zeros
//! means the input point had small order, and then every scalar produces that
//! same secret. Checking the output is a property of the arithmetic; checking the
//! input against a list of bad points is a list somebody has to maintain, and it
//! would not catch the same point written the long way round. The zero test ORs
//! every byte, so it does not say which byte was nonzero.

use crate::Error;

/// The key and coordinate length.
pub const KEY: usize = 32;
const MASK: u64 = (1 << 51) - 1;
const A24: u64 = 121665;
/// p - 2 = 2^255 - 21, little-endian: the exponent of the inversion.
const P_MINUS_2: [u8; 32] = [
    0xeb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f,
];

#[derive(Clone, Copy)]
struct Fe([u64; 5]);

fn zero() -> Fe {
    Fe([0, 0, 0, 0, 0])
}

fn one() -> Fe {
    Fe([1, 0, 0, 0, 0])
}

/// Fold five wide limbs back into 51 bits each, with the carry out of the top
/// multiplied by 19 because 2^255 = 19 mod p.
fn reduce(h: [u128; 5]) -> Fe {
    let [h0, h1, h2, h3, h4] = h;
    let mut carry = (h0 >> 51) as u64;
    let mut l0 = h0 as u64 & MASK;
    let h1 = h1 + u128::from(carry);
    carry = (h1 >> 51) as u64;
    let mut l1 = h1 as u64 & MASK;
    let h2 = h2 + u128::from(carry);
    carry = (h2 >> 51) as u64;
    let mut l2 = h2 as u64 & MASK;
    let h3 = h3 + u128::from(carry);
    carry = (h3 >> 51) as u64;
    let mut l3 = h3 as u64 & MASK;
    let h4 = h4 + u128::from(carry);
    carry = (h4 >> 51) as u64;
    let mut l4 = h4 as u64 & MASK;
    l0 += carry * 19;
    carry = l0 >> 51;
    l0 &= MASK;
    l1 += carry;
    carry = l1 >> 51;
    l1 &= MASK;
    l2 += carry;
    carry = l2 >> 51;
    l2 &= MASK;
    l3 += carry;
    carry = l3 >> 51;
    l3 &= MASK;
    l4 += carry;
    carry = l4 >> 51;
    l4 &= MASK;
    l0 += carry * 19;
    carry = l0 >> 51;
    l0 &= MASK;
    l1 += carry;
    Fe([l0, l1, l2, l3, l4])
}

fn add(f: Fe, g: Fe) -> Fe {
    let [f0, f1, f2, f3, f4] = f.0;
    let [g0, g1, g2, g3, g4] = g.0;
    reduce([
        u128::from(f0) + u128::from(g0),
        u128::from(f1) + u128::from(g1),
        u128::from(f2) + u128::from(g2),
        u128::from(f3) + u128::from(g3),
        u128::from(f4) + u128::from(g4),
    ])
}

/// f - g, with 2p added first so no limb can borrow.
fn sub(f: Fe, g: Fe) -> Fe {
    let [f0, f1, f2, f3, f4] = f.0;
    let [g0, g1, g2, g3, g4] = g.0;
    reduce([
        u128::from(f0) + 0xf_ffff_ffff_ffda - u128::from(g0),
        u128::from(f1) + 0xf_ffff_ffff_fffe - u128::from(g1),
        u128::from(f2) + 0xf_ffff_ffff_fffe - u128::from(g2),
        u128::from(f3) + 0xf_ffff_ffff_fffe - u128::from(g3),
        u128::from(f4) + 0xf_ffff_ffff_fffe - u128::from(g4),
    ])
}

fn mul(f: Fe, g: Fe) -> Fe {
    let [f0, f1, f2, f3, f4] = f.0;
    let [g0, g1, g2, g3, g4] = g.0;
    // A limb above the fifth comes back in with a factor of 19, because
    // 2^255 = 19 mod p. Every row of the schoolbook product says which terms
    // are above the top and so carry that factor.
    let (f0, f1, f2, f3, f4) = (
        u128::from(f0),
        u128::from(f1),
        u128::from(f2),
        u128::from(f3),
        u128::from(f4),
    );
    let g0 = u128::from(g0);
    let g1 = u128::from(g1);
    let g2 = u128::from(g2);
    let g3 = u128::from(g3);
    let g4 = u128::from(g4);
    let g1_19 = g1 * 19;
    let g2_19 = g2 * 19;
    let g3_19 = g3 * 19;
    let g4_19 = g4 * 19;
    reduce([
        f0 * g0 + f1 * g4_19 + f2 * g3_19 + f3 * g2_19 + f4 * g1_19,
        f0 * g1 + f1 * g0 + f2 * g4_19 + f3 * g3_19 + f4 * g2_19,
        f0 * g2 + f1 * g1 + f2 * g0 + f3 * g4_19 + f4 * g3_19,
        f0 * g3 + f1 * g2 + f2 * g1 + f3 * g0 + f4 * g4_19,
        f0 * g4 + f1 * g3 + f2 * g2 + f3 * g1 + f4 * g0,
    ])
}

fn sq(f: Fe) -> Fe {
    mul(f, f)
}

/// f * (A-2)/4, the constant the ladder multiplies by.
fn mul_a24(f: Fe) -> Fe {
    let [f0, f1, f2, f3, f4] = f.0;
    let a = u128::from(A24);
    reduce([
        u128::from(f0) * a,
        u128::from(f1) * a,
        u128::from(f2) * a,
        u128::from(f3) * a,
        u128::from(f4) * a,
    ])
}

/// z^(p-2), which is z^-1 for every z that has an inverse.
///
/// The exponent is the document's constant, not a secret, so the branch below
/// depends only on public data; the value being inverted never steers it.
fn invert(z: Fe) -> Fe {
    let mut out = one();
    for byte in P_MINUS_2.iter().rev() {
        for bit in (0..8).rev() {
            out = sq(out);
            if (byte >> bit) & 1 == 1 {
                out = mul(out, z);
            }
        }
    }
    out
}

/// Swap `a` and `b` when `swap` is one, by mask: no branch, and no dependence on
/// the values.
fn cswap(swap: u8, a: Fe, b: Fe) -> (Fe, Fe) {
    let mask = 0u64.wrapping_sub(u64::from(swap & 1));
    let [a0, a1, a2, a3, a4] = a.0;
    let [b0, b1, b2, b3, b4] = b.0;
    let t0 = mask & (a0 ^ b0);
    let t1 = mask & (a1 ^ b1);
    let t2 = mask & (a2 ^ b2);
    let t3 = mask & (a3 ^ b3);
    let t4 = mask & (a4 ^ b4);
    (
        Fe([a0 ^ t0, a1 ^ t1, a2 ^ t2, a3 ^ t3, a4 ^ t4]),
        Fe([b0 ^ t0, b1 ^ t1, b2 ^ t2, b3 ^ t3, b4 ^ t4]),
    )
}

fn from_bytes(bytes: &[u8; KEY]) -> Fe {
    let mut words = [0u64; 4];
    for (word, chunk) in words.iter_mut().zip(bytes.chunks_exact(8)) {
        let mut eight = [0u8; 8];
        eight.copy_from_slice(chunk);
        *word = u64::from_le_bytes(eight);
    }
    let [w0, w1, w2, w3] = words;
    // §5: the top bit of the last byte is not part of the coordinate. Dropping
    // it is also what makes every non-canonical spelling of a small-order point
    // decode to the same element.
    Fe([
        w0 & MASK,
        ((w0 >> 51) | (w1 << 13)) & MASK,
        ((w1 >> 38) | (w2 << 26)) & MASK,
        ((w2 >> 25) | (w3 << 39)) & MASK,
        (w3 >> 12) & MASK,
    ])
}

fn to_bytes(f: Fe) -> [u8; KEY] {
    let [mut l0, mut l1, mut l2, mut l3, mut l4] = f.0;
    let mut carry = l0 >> 51;
    l0 &= MASK;
    l1 += carry;
    carry = l1 >> 51;
    l1 &= MASK;
    l2 += carry;
    carry = l2 >> 51;
    l2 &= MASK;
    l3 += carry;
    carry = l3 >> 51;
    l3 &= MASK;
    l4 += carry;
    carry = l4 >> 51;
    l4 &= MASK;
    l0 += carry * 19;
    carry = l0 >> 51;
    l0 &= MASK;
    l1 += carry;
    // Subtract p when the value is at least p: p is [2^51-19, 2^51-1, ...], so
    // adding 19 and carrying out of the top tells us.
    let mut q = (l0 + 19) >> 51;
    q = (l1 + q) >> 51;
    q = (l2 + q) >> 51;
    q = (l3 + q) >> 51;
    q = (l4 + q) >> 51;
    l0 += 19 * q;
    l1 += l0 >> 51;
    l0 &= MASK;
    l2 += l1 >> 51;
    l1 &= MASK;
    l3 += l2 >> 51;
    l2 &= MASK;
    l4 += l3 >> 51;
    l3 &= MASK;
    l4 &= MASK;
    let words = [
        l0 | (l1 << 51),
        (l1 >> 13) | (l2 << 38),
        (l2 >> 26) | (l3 << 25),
        (l3 >> 39) | (l4 << 12),
    ];
    let mut out = [0u8; KEY];
    for (chunk, word) in out.chunks_exact_mut(8).zip(words.iter()) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    out
}

/// The raw function: the u-coordinate that comes out, with no refusal.
fn ladder(scalar: &[u8; KEY], point: &[u8; KEY]) -> [u8; KEY] {
    // §5: the scalar is clamped before use, which fixes its top and bottom bits
    // so the ladder runs a fixed number of meaningful rounds.
    let mut k = *scalar;
    if let Some(first) = k.first_mut() {
        *first &= 248;
    }
    if let Some(last) = k.last_mut() {
        *last &= 127;
        *last |= 64;
    }
    let x1 = from_bytes(point);
    let mut x2 = one();
    let mut z2 = zero();
    let mut x3 = x1;
    let mut z3 = one();
    let mut swap = 0u8;
    for t in (0..255).rev() {
        let bit = k.get(t >> 3).map(|byte| (byte >> (t & 7)) & 1).unwrap_or(0);
        swap ^= bit;
        let (a, b) = cswap(swap, x2, x3);
        x2 = a;
        x3 = b;
        let (a, b) = cswap(swap, z2, z3);
        z2 = a;
        z3 = b;
        swap = bit;
        let a = add(x2, z2);
        let aa = sq(a);
        let b = sub(x2, z2);
        let bb = sq(b);
        let e = sub(aa, bb);
        let c = add(x3, z3);
        let d = sub(x3, z3);
        let da = mul(d, a);
        let cb = mul(c, b);
        x3 = sq(add(da, cb));
        z3 = mul(x1, sq(sub(da, cb)));
        x2 = mul(aa, bb);
        z2 = mul(e, add(aa, mul_a24(e)));
    }
    let (a, _) = cswap(swap, x2, x3);
    let (b, _) = cswap(swap, z2, z3);
    to_bytes(mul(a, invert(b)))
}

/// The public key for a private scalar: the same function against the base
/// point, which is nine followed by thirty-one zeros.
pub fn public(scalar: &[u8; KEY]) -> [u8; KEY] {
    let mut base = [0u8; KEY];
    if let Some(first) = base.first_mut() {
        *first = 9;
    }
    ladder(scalar, &base)
}

/// The shared secret between a private scalar and the other side's public key.
///
/// Refused when the answer is all zeros: that is the point at infinity, which
/// every scalar reaches for a small-order input, and using it as a secret is the
/// one mistake this function exists to prevent.
pub fn shared(scalar: &[u8; KEY], point: &[u8; KEY]) -> Result<[u8; KEY], Error> {
    let secret = ladder(scalar, point);
    let mut any = 0u8;
    for byte in secret.iter() {
        any |= *byte;
    }
    if any == 0 {
        return Err(Error::Crypto {
            what: "x25519".into(),
            detail: "the shared secret is all zero: the public key is a point of small order, so every scalar would produce this same secret".into(),
        });
    }
    Ok(secret)
}
