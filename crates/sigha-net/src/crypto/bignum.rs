//! Modular arithmetic the size of an RSA modulus: a product and a power, modulo
//! a number of up to 4096 bits.
//!
//! A number is a list of 64-bit limbs, least significant first, the top limb
//! non-zero. There is no sign and no subtraction beyond the borrow that a
//! modular reduction needs: everything here is a non-negative integer below the
//! modulus.
//!
//! The multiplication is Montgomery's, in the form that keeps the result inside
//! the limb count at every step. A product a * b is accumulated into a running
//! value while each limb of it is cancelled by adding a multiple of the modulus,
//! chosen so the low limb becomes zero and the whole thing can be shifted down by
//! one limb. The constant that makes that choice is -n^-1 mod 2^64, computed once
//! when the modulus arrives, and R^2 mod n, which is what turns an ordinary
//! number into its Montgomery form and back.
//!
//! The exponentiation is square and multiply over the exponent's bits, most
//! significant first, skipping leading zeros rather than squaring the identity
//! for them. Verification uses the public exponent, which is 65537 in nearly
//! every certificate, so this is seventeen squarings and one multiply for the
//! whole of a signature check.
//!
//! A curve needs three operations RSA never did, and they are here rather than in
//! a second copy of the arithmetic: a sum, a difference and an inverse. The
//! inverse is Fermat's a^(n-2), which is an inverse exactly when the modulus is
//! prime, and both the field prime and the group order of the curve are. `reduce`
//! is the fourth, for the values that arrive at most twice the modulus wide.
//!
//! Two refusals, both at the boundary: a modulus that is even, or shorter than
//! eight bytes, is not a key; and a base that is not less than the modulus is
//! refused rather than reduced, because RSAVP1 defines its input as an integer
//! modulo n and a signature that is not in that range is a signature somebody
//! made up.

use crate::Error;

/// The largest modulus taken, in bytes: 4096 bits. A certificate with a longer
/// key is refused by name rather than by a slow allocation.
const MAX_BYTES: usize = 512;

/// The smallest modulus taken, in bytes. A 64-bit modulus is not a key.
const MIN_BYTES: usize = 8;

const LIMB: usize = 8;

fn bad(what: &str, detail: String) -> Error {
    Error::Crypto { what: what.into(), detail }
}

/// A limb that may be past the end of a slice, which reads as zero. Every loop
/// here runs to a length the buffer has, so this is for the reads that a carry
/// would otherwise index.
#[inline]
fn at(v: &[u64], i: usize) -> u64 {
    v.get(i).copied().unwrap_or(0)
}

#[inline]
fn put(v: &mut [u64], i: usize, x: u64) {
    match v.get_mut(i) {
        Some(slot) => *slot = x,
        None => debug_assert!(false, "a limb written past the end of its buffer"),
    }
}

fn lt(a: &[u64], b: &[u64]) -> bool {
    for i in (0..b.len()).rev() {
        let x = at(a, i);
        let y = at(b, i);
        if x != y {
            return x < y;
        }
    }
    false
}

/// `a` minus `b`, both the same length, with the borrow out of the top dropped.
fn sub_in_place(a: &mut [u64], b: &[u64]) {
    let mut borrow = 0u64;
    for i in 0..b.len() {
        let (d, b1) = at(a, i).overflowing_sub(at(b, i));
        let (d2, b2) = d.overflowing_sub(borrow);
        put(a, i, d2);
        borrow = u64::from(b1 || b2);
    }
}

/// `a` doubled, reduced once. `a` is below the modulus, so twice it is below
/// twice the modulus and one subtraction is enough.
fn double_mod(a: &[u64], n: &[u64]) -> Vec<u64> {
    let mut out = vec![0u64; n.len()];
    let mut carry = 0u64;
    for i in 0..n.len() {
        let v = at(a, i);
        put(&mut out, i, (v << 1) | carry);
        carry = v >> 63;
    }
    if carry != 0 || !lt(&out, n) {
        sub_in_place(&mut out, n);
    }
    out
}

/// -n^-1 mod 2^64, by Newton's iteration on the inverse of the low limb. Each
/// round doubles the number of correct bits, so six rounds take one bit to
/// sixty-four.
fn inverse_low(limbs: &[u64]) -> Result<u64, Error> {
    let n0 = at(limbs, 0);
    if n0 & 1 == 0 {
        return Err(bad("rsa modulus", "even, and no modulus is".into()));
    }
    let mut inv: u64 = 1;
    for _ in 0..6 {
        inv = inv.wrapping_mul(2u64.wrapping_sub(n0.wrapping_mul(inv)));
    }
    Ok(inv.wrapping_neg())
}

/// R^2 mod n, where R is 2 to the limb count: start at one and double, reduced,
/// twice the limb count in bits.
fn r2_mod_n(n: &[u64]) -> Vec<u64> {
    let mut x = vec![0u64; n.len()];
    put(&mut x, 0, 1);
    for _ in 0..(128 * n.len()) {
        x = double_mod(&x, n);
    }
    x
}

#[derive(Clone, Debug)]
pub struct Modulus {
    limbs: Vec<u64>,
    /// -n^-1 mod 2^64.
    n0inv: u64,
    /// The modulus in bytes, which is the key length k that RFC 8017 counts in.
    k: usize,
    /// R^2 mod n, the ordinary form of what converts to and from Montgomery.
    r2: Vec<u64>,
}

impl Modulus {
    /// A modulus from its big-endian bytes. Leading zeros are dropped, since a
    /// DER INTEGER carries one to keep the sign bit clear and it is not part of
    /// the number.
    pub fn from_be(bytes: &[u8]) -> Result<Modulus, Error> {
        let mut start = 0;
        while bytes.get(start).copied() == Some(0) {
            start += 1;
        }
        let v = bytes.get(start..).unwrap_or_default();
        if v.is_empty() {
            return Err(bad("rsa modulus", "no bytes".into()));
        }
        if v.len() < MIN_BYTES {
            return Err(bad("rsa modulus", format!("{} bytes, smaller than any key", v.len())));
        }
        if v.len() > MAX_BYTES {
            return Err(bad(
                "rsa modulus",
                format!("{} bytes, more than the {} this takes", v.len(), MAX_BYTES),
            ));
        }
        if v.last().copied().unwrap_or(0) & 1 == 0 {
            return Err(bad("rsa modulus", "even, and no modulus is".into()));
        }
        let count = v.len().div_ceil(LIMB);
        let mut limbs = vec![0u64; count];
        for (i, chunk) in v.rchunks(LIMB).enumerate() {
            let mut w = 0u64;
            for b in chunk {
                w = (w << 8) | u64::from(*b);
            }
            put(&mut limbs, i, w);
        }
        let n0inv = inverse_low(&limbs)?;
        let r2 = r2_mod_n(&limbs);
        Ok(Modulus { limbs, n0inv, k: v.len(), r2 })
    }

    /// The key length k: the number of bytes the modulus is written in.
    pub fn bytes(&self) -> usize {
        self.k
    }

    /// The number of bits in the modulus, which is modBits in RFC 8017.
    pub fn bits(&self) -> usize {
        let top = at(&self.limbs, self.limbs.len().saturating_sub(1));
        self.limbs.len() * 64 - top.leading_zeros() as usize
    }

    /// `bytes` as limbs, refusing anything that is not less than the modulus.
    fn limbs_of(&self, what: &str, bytes: &[u8]) -> Result<Vec<u64>, Error> {
        let mut start = 0;
        while bytes.get(start).copied() == Some(0) {
            start += 1;
        }
        let v = bytes.get(start..).unwrap_or_default();
        let mut out = vec![0u64; self.limbs.len()];
        if v.len() > self.limbs.len() * LIMB {
            return Err(bad(what, format!("{} bytes, wider than the modulus", v.len())));
        }
        for (i, chunk) in v.rchunks(LIMB).enumerate() {
            let mut w = 0u64;
            for b in chunk {
                w = (w << 8) | u64::from(*b);
            }
            put(&mut out, i, w);
        }
        if !lt(&out, &self.limbs) {
            return Err(bad(what, "not less than the modulus".into()));
        }
        Ok(out)
    }

    /// Limbs back to the k bytes of the key.
    fn to_be(&self, limbs: &[u64]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.limbs.len() * LIMB);
        for i in (0..self.limbs.len()).rev() {
            let w = at(limbs, i);
            for s in (0..8).rev() {
                out.push((w >> (8 * s)) as u8);
            }
        }
        let extra = out.len().saturating_sub(self.k);
        out.split_off(extra)
    }

    /// a * b mod n, with a and b given as big-endian bytes.
    pub fn mul(&self, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
        let x = self.limbs_of("rsa factor", a)?;
        let y = self.limbs_of("rsa factor", b)?;
        let t = self.mont_mul(&x, &y);
        let r = self.mont_mul(&t, &self.r2);
        Ok(self.to_be(&r))
    }

    /// base^exp mod n, as k big-endian bytes.
    pub fn pow(&self, base: &[u8], exp: &[u8]) -> Result<Vec<u8>, Error> {
        if exp.is_empty() || exp.iter().all(|b| *b == 0) {
            return Err(bad("rsa exponent", "zero, which is not an exponent".into()));
        }
        let b = self.limbs_of("rsa base", base)?;
        let mut one = vec![0u64; self.limbs.len()];
        put(&mut one, 0, 1);

        let base_m = self.mont_mul(&b, &self.r2);
        let mut acc = base_m.clone();
        let mut started = false;
        for byte in exp {
            for bit in (0..8).rev() {
                let set = (byte >> bit) & 1 == 1;
                if started {
                    acc = self.mont_mul(&acc, &acc);
                    if set {
                        acc = self.mont_mul(&acc, &base_m);
                    }
                } else if set {
                    acc = base_m.clone();
                    started = true;
                }
            }
        }
        if !started {
            return Err(bad("rsa exponent", "zero, which is not an exponent".into()));
        }
        let out = self.mont_mul(&acc, &one);
        Ok(self.to_be(&out))
    }

    /// Whether a big-endian number is less than the modulus. This is the range
    /// check a curve coordinate and a signature component both need before any
    /// arithmetic runs, and it is the same test `limbs_of` makes on the way in.
    pub fn holds(&self, bytes: &[u8]) -> bool {
        self.limbs_of("", bytes).is_ok()
    }

    /// a + b mod n. Both are below the modulus, so their sum is below twice it and
    /// one subtraction is enough however the top limb carried.
    pub fn add(&self, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
        let x = self.limbs_of("summand", a)?;
        let y = self.limbs_of("summand", b)?;
        let n = self.limbs.len();
        let mut out = vec![0u64; n];
        let mut carry: u128 = 0;
        for i in 0..n {
            let s = u128::from(at(&x, i)) + u128::from(at(&y, i)) + carry;
            put(&mut out, i, s as u64);
            carry = s >> 64;
        }
        if carry != 0 || !lt(&out, &self.limbs) {
            sub_in_place(&mut out, &self.limbs);
        }
        Ok(self.to_be(&out))
    }

    /// a - b mod n, which is a - b when a is the larger and a + n - b when it is
    /// not. The second case adds n first and subtracts after, so the borrow never
    /// leaves the limb count.
    pub fn sub(&self, a: &[u8], b: &[u8]) -> Result<Vec<u8>, Error> {
        let x = self.limbs_of("minuend", a)?;
        let y = self.limbs_of("subtrahend", b)?;
        let n = self.limbs.len();
        let mut out = if lt(&x, &y) {
            let mut t = vec![0u64; n];
            let mut carry: u128 = 0;
            for i in 0..n {
                let s = u128::from(at(&x, i)) + u128::from(at(&self.limbs, i)) + carry;
                put(&mut t, i, s as u64);
                carry = s >> 64;
            }
            t
        } else {
            x
        };
        sub_in_place(&mut out, &y);
        Ok(self.to_be(&out))
    }

    /// a^(n-2) mod n, which is a's inverse when n is prime and Fermat says so, and
    /// which is what a prime field needs. Zero has no inverse and is refused rather
    /// than answered with zero.
    pub fn inv(&self, a: &[u8]) -> Result<Vec<u8>, Error> {
        if a.iter().all(|b| *b == 0) {
            return Err(bad("inverse", "zero, which has no inverse".into()));
        }
        let mut e = self.limbs.clone();
        let mut borrow: u64 = 2;
        let mut i = 0;
        while i < e.len() && borrow != 0 {
            let (v, b) = at(&e, i).overflowing_sub(borrow);
            put(&mut e, i, v);
            borrow = u64::from(b);
            i += 1;
        }
        let exp = self.to_be(&e);
        self.pow(a, &exp)
    }

    /// A number reduced below the modulus, for the values that arrive wider than
    /// it: a digest under the group order, or a coordinate under it. It subtracts
    /// at most twice, and refuses anything that would need more, because the two
    /// callers here are both below twice the modulus and a third subtraction would
    /// mean the caller was not doing what it said.
    pub fn reduce(&self, bytes: &[u8]) -> Result<Vec<u8>, Error> {
        let mut start = 0;
        while bytes.get(start).copied() == Some(0) {
            start += 1;
        }
        let v = bytes.get(start..).unwrap_or_default();
        if v.len() > self.limbs.len() * LIMB {
            return Err(bad("reduce", format!("{} bytes, wider than the modulus", v.len())));
        }
        let mut out = vec![0u64; self.limbs.len()];
        for (i, chunk) in v.rchunks(LIMB).enumerate() {
            let mut w = 0u64;
            for b in chunk {
                w = (w << 8) | u64::from(*b);
            }
            put(&mut out, i, w);
        }
        let mut rounds = 0;
        while !lt(&out, &self.limbs) {
            sub_in_place(&mut out, &self.limbs);
            rounds += 1;
            if rounds > 2 {
                return Err(bad("reduce", "more than twice the modulus".into()));
            }
        }
        Ok(self.to_be(&out))
    }

    /// a * b * R^-1 mod n, both operands the length of the modulus.
    fn mont_mul(&self, a: &[u64], b: &[u64]) -> Vec<u64> {
        let n = self.limbs.len();
        let mut t = vec![0u64; n + 2];
        for i in 0..n {
            let bi = u128::from(at(b, i));
            let mut carry: u128 = 0;
            for j in 0..n {
                let sum = u128::from(at(&t, j)) + u128::from(at(a, j)) * bi + carry;
                put(&mut t, j, sum as u64);
                carry = sum >> 64;
            }
            let sum = u128::from(at(&t, n)) + carry;
            put(&mut t, n, sum as u64);
            put(&mut t, n + 1, (sum >> 64) as u64);

            let m = at(&t, 0).wrapping_mul(self.n0inv);
            let mut carry: u128 = 0;
            for j in 0..n {
                let sum = u128::from(at(&t, j)) + u128::from(m) * u128::from(at(&self.limbs, j)) + carry;
                put(&mut t, j, sum as u64);
                carry = sum >> 64;
            }
            let sum = u128::from(at(&t, n)) + carry;
            put(&mut t, n, sum as u64);
            let top = at(&t, n + 1).wrapping_add((sum >> 64) as u64);
            put(&mut t, n + 1, top);

            // The low limb is zero now, so the division by R is a shift.
            t.copy_within(1..(n + 2), 0);
            put(&mut t, n + 1, 0);
        }
        let mut out = t.get(..n).unwrap_or_default().to_vec();
        if at(&t, n) != 0 || !lt(&out, &self.limbs) {
            sub_in_place(&mut out, &self.limbs);
        }
        out
    }
}
