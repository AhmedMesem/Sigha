//! Poly1305 (RFC 8439 §2.5), the one-time authenticator.
//!
//! The accumulator is five 26-bit limbs, which is what keeps every product
//! inside a `u128` without a bignum. The clamp on `r` is applied to the key
//! bytes exactly as §2.5 states it, because the limb widths depend on those
//! bits being clear.
//!
//! The last step is written on three 64-bit words rather than by the usual limb
//! trick: the modulus 2^130 - 5 is then three constants that can be read against
//! the document, and the published vector is the judge of whether the reading
//! was right.

/// The tag length.
pub const TAG: usize = 16;

/// Read four bytes as a little-endian word, and nothing past the end.
fn word(bytes: &[u8], at: usize) -> u32 {
    let mut w = [0u8; 4];
    if let Some(four) = bytes.get(at..at + 4) {
        w.copy_from_slice(four);
    }
    u32::from_le_bytes(w)
}

/// The tag for `msg` under the 32-byte one-time `key`.
pub fn tag(key: &[u8; 32], msg: &[u8]) -> [u8; TAG] {
    // §2.5: r has four bytes masked to 0x0f and three to 0xfc. This is what
    // leaves room in the limbs below.
    let mut rb = [0u8; 16];
    if let Some(first) = key.get(..16) {
        rb.copy_from_slice(first);
    }
    for i in [3usize, 7, 11, 15] {
        if let Some(b) = rb.get_mut(i) {
            *b &= 0x0f;
        }
    }
    for i in [4usize, 8, 12] {
        if let Some(b) = rb.get_mut(i) {
            *b &= 0xfc;
        }
    }
    let t0 = word(&rb, 0);
    let t1 = word(&rb, 4);
    let t2 = word(&rb, 8);
    let t3 = word(&rb, 12);
    let r0 = u64::from(t0) & 0x3ffffff;
    let r1 = u64::from((t0 >> 26) | (t1 << 6)) & 0x3ffff03;
    let r2 = u64::from((t1 >> 20) | (t2 << 12)) & 0x3ffc0ff;
    let r3 = u64::from((t2 >> 14) | (t3 << 18)) & 0x3f03fff;
    let r4 = u64::from(t3 >> 8) & 0x00fffff;
    let s1 = r1 * 5;
    let s2 = r2 * 5;
    let s3 = r3 * 5;
    let s4 = r4 * 5;

    let mut h0 = 0u64;
    let mut h1 = 0u64;
    let mut h2 = 0u64;
    let mut h3 = 0u64;
    let mut h4 = 0u64;
    for block in msg.chunks(16) {
        // Each block carries a 1 bit just past its own bytes: a full block gets
        // it at bit 128, a short last block right after its last byte. That bit
        // is what makes the encoding injective.
        let mut m = [0u8; 17];
        if let Some(dst) = m.get_mut(..block.len()) {
            dst.copy_from_slice(block);
        }
        let hibit = if block.len() == 16 { 1u64 << 24 } else { 0 };
        if let Some(last) = m.get_mut(block.len()) {
            *last = 1;
        }
        let w0 = word(&m, 0);
        let w1 = word(&m, 4);
        let w2 = word(&m, 8);
        let w3 = word(&m, 12);
        h0 += u64::from(w0) & 0x3ffffff;
        h1 += u64::from((w0 >> 26) | (w1 << 6)) & 0x3ffffff;
        h2 += u64::from((w1 >> 20) | (w2 << 12)) & 0x3ffffff;
        h3 += u64::from((w2 >> 14) | (w3 << 18)) & 0x3ffffff;
        h4 += u64::from(w3 >> 8) | hibit;

        let d0 = u128::from(h0) * u128::from(r0)
            + u128::from(h1) * u128::from(s4)
            + u128::from(h2) * u128::from(s3)
            + u128::from(h3) * u128::from(s2)
            + u128::from(h4) * u128::from(s1);
        let d1 = u128::from(h0) * u128::from(r1)
            + u128::from(h1) * u128::from(r0)
            + u128::from(h2) * u128::from(s4)
            + u128::from(h3) * u128::from(s3)
            + u128::from(h4) * u128::from(s2);
        let d2 = u128::from(h0) * u128::from(r2)
            + u128::from(h1) * u128::from(r1)
            + u128::from(h2) * u128::from(r0)
            + u128::from(h3) * u128::from(s4)
            + u128::from(h4) * u128::from(s3);
        let d3 = u128::from(h0) * u128::from(r3)
            + u128::from(h1) * u128::from(r2)
            + u128::from(h2) * u128::from(r1)
            + u128::from(h3) * u128::from(r0)
            + u128::from(h4) * u128::from(s4);
        let d4 = u128::from(h0) * u128::from(r4)
            + u128::from(h1) * u128::from(r3)
            + u128::from(h2) * u128::from(r2)
            + u128::from(h3) * u128::from(r1)
            + u128::from(h4) * u128::from(r0);

        let mut carry = (d0 >> 26) as u64;
        h0 = (d0 as u64) & 0x3ffffff;
        let d1 = d1 + u128::from(carry);
        carry = (d1 >> 26) as u64;
        h1 = (d1 as u64) & 0x3ffffff;
        let d2 = d2 + u128::from(carry);
        carry = (d2 >> 26) as u64;
        h2 = (d2 as u64) & 0x3ffffff;
        let d3 = d3 + u128::from(carry);
        carry = (d3 >> 26) as u64;
        h3 = (d3 as u64) & 0x3ffffff;
        let d4 = d4 + u128::from(carry);
        carry = (d4 >> 26) as u64;
        h4 = (d4 as u64) & 0x3ffffff;
        h0 += carry * 5;
        carry = h0 >> 26;
        h0 &= 0x3ffffff;
        h1 += carry;
    }

    // One more carry, so every limb is under 2^26 and the value below is the
    // whole accumulator.
    let mut carry = h1 >> 26;
    h1 &= 0x3ffffff;
    h2 += carry;
    carry = h2 >> 26;
    h2 &= 0x3ffffff;
    h3 += carry;
    carry = h3 >> 26;
    h3 &= 0x3ffffff;
    h4 += carry;
    carry = h4 >> 26;
    h4 &= 0x3ffffff;
    h0 += carry * 5;
    carry = h0 >> 26;
    h0 &= 0x3ffffff;
    h1 += carry;

    // The value in three 64-bit words.
    let mut words = [0u128; 3];
    for (i, limb) in [h0, h1, h2, h3, h4].iter().enumerate() {
        let shift = 26 * i;
        let at = shift / 64;
        let offset = shift % 64;
        if let Some(cell) = words.get_mut(at) {
            *cell += u128::from(*limb) << offset;
        }
    }
    const M64: u128 = 0xffff_ffff_ffff_ffff;
    let [w0, w1, w2] = words;
    let spill = w0 >> 64;
    let w0 = w0 & M64;
    let w1 = w1 + spill;
    let spill = w1 >> 64;
    let w1 = w1 & M64;
    let w2 = w2 + spill;

    // p = 2^130 - 5, and the accumulator is below 2p, so one subtraction is
    // enough whenever the value is at least p.
    const P0: u128 = 0xffff_ffff_ffff_fffb;
    const P1: u128 = 0xffff_ffff_ffff_ffff;
    const P2: u128 = 4;
    let at_least = w2 > P2 || (w2 == P2 && (w1 > P1 || (w1 == P1 && w0 >= P0)));
    let (w0, w1) = if at_least {
        let (d0, borrow0) = w0.overflowing_sub(P0);
        let (d1, borrow1) = w1.overflowing_sub(P1);
        let (d1, borrow1b) = d1.overflowing_sub(u128::from(borrow0));
        // The third word goes to zero: what is left after subtracting p is
        // under five, so nothing above 2^128 survives into the tag.
        let _ = w2.overflowing_sub(P2 + u128::from(borrow1 || borrow1b));
        (d0, d1)
    } else {
        (w0, w1)
    };

    // Add the second half of the key, modulo 2^128.
    let s0 = u128::from(word(key, 16)) | (u128::from(word(key, 20)) << 32);
    let s1 = u128::from(word(key, 24)) | (u128::from(word(key, 28)) << 32);
    let t0 = w0 + s0;
    let carry = t0 >> 64;
    let t1 = (w1 + s1 + carry) & M64;
    let mut out = Vec::with_capacity(TAG);
    out.extend_from_slice(&((t0 & M64) as u64).to_le_bytes());
    out.extend_from_slice(&(t1 as u64).to_le_bytes());
    let mut tag = [0u8; TAG];
    if let Some(dst) = tag.get_mut(..out.len()) {
        dst.copy_from_slice(&out);
    }
    tag
}

/// Does `want` belong to `msg` under `key`? Constant time, for the same reason
/// the HMAC comparison is: a short tag must not leak how much of it was right.
pub fn verify(key: &[u8; 32], msg: &[u8], want: &[u8]) -> bool {
    let mine = tag(key, msg);
    if want.len() != mine.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in mine.iter().zip(want.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
