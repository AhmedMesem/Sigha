//! ChaCha20 (RFC 8439 §2.3 and §2.4), the stream cipher under the AEAD.
//!
//! The block function is written the way the document writes it: a state of
//! sixteen 32-bit words, twenty rounds of quarter rounds, and the original state
//! added back. There is no table and nothing is indexed by a secret, which is
//! the property that made this the first AEAD to land here: an implementation
//! with no lookup cannot be attacked through one.
//!
//! The counter is 32 bits and must not wrap. Wrapping would reuse a keystream,
//! so the caller owns the bound: the AEAD refuses any message long enough to
//! reach it, and that is far past the transport's own size cap.

/// The key length this construction takes.
pub const KEY: usize = 32;
/// The nonce length this construction takes.
pub const NONCE: usize = 12;
/// The bytes one block produces.
pub const BLOCK: usize = 64;

/// "expand 32-byte k", the four constants the state starts with.
const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

/// One quarter round, as four variables: `a += b; d ^= a; d <<<= 16`, and so on.
macro_rules! quarter {
    ($a:ident, $b:ident, $c:ident, $d:ident) => {
        $a = $a.wrapping_add($b);
        $d ^= $a;
        $d = $d.rotate_left(16);
        $c = $c.wrapping_add($d);
        $b ^= $c;
        $b = $b.rotate_left(12);
        $a = $a.wrapping_add($b);
        $d ^= $a;
        $d = $d.rotate_left(8);
        $c = $c.wrapping_add($d);
        $b ^= $c;
        $b = $b.rotate_left(7);
    };
}

/// Read four bytes as a little-endian word, and nothing at all past the end.
fn word(bytes: &[u8], at: usize) -> u32 {
    let mut w = [0u8; 4];
    if let Some(four) = bytes.get(at..at + 4) {
        w.copy_from_slice(four);
    }
    u32::from_le_bytes(w)
}

/// The 64 bytes one block of keystream at `counter` produces.
pub fn block(key: &[u8; KEY], counter: u32, nonce: &[u8; NONCE]) -> [u8; BLOCK] {
    let [c0, c1, c2, c3] = SIGMA;
    let k0 = word(key, 0);
    let k1 = word(key, 4);
    let k2 = word(key, 8);
    let k3 = word(key, 12);
    let k4 = word(key, 16);
    let k5 = word(key, 20);
    let k6 = word(key, 24);
    let k7 = word(key, 28);
    let n0 = word(nonce, 0);
    let n1 = word(nonce, 4);
    let n2 = word(nonce, 8);
    let state: [u32; 16] = [c0, c1, c2, c3, k0, k1, k2, k3, k4, k5, k6, k7, counter, n0, n1, n2];
    let [mut x0, mut x1, mut x2, mut x3, mut x4, mut x5, mut x6, mut x7, mut x8, mut x9, mut x10, mut x11, mut x12, mut x13, mut x14, mut x15] =
        state;
    for _ in 0..10 {
        quarter!(x0, x4, x8, x12);
        quarter!(x1, x5, x9, x13);
        quarter!(x2, x6, x10, x14);
        quarter!(x3, x7, x11, x15);
        quarter!(x0, x5, x10, x15);
        quarter!(x1, x6, x11, x12);
        quarter!(x2, x7, x8, x13);
        quarter!(x3, x4, x9, x14);
    }
    let mixed: [u32; 16] = [x0, x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15];
    let mut out = [0u8; BLOCK];
    for (chunk, (sum, start)) in out.chunks_exact_mut(4).zip(mixed.iter().zip(state.iter())) {
        chunk.copy_from_slice(&sum.wrapping_add(*start).to_le_bytes());
    }
    out
}

/// XOR `data` with the keystream that starts at `counter`.
///
/// The counter is added to, not wrapped, by the caller's bound: a message of
/// `n` bytes uses blocks `counter` to `counter + n/64`, and the AEAD above this
/// refuses anything that could reach 2^32.
pub fn xor(key: &[u8; KEY], counter: u32, nonce: &[u8; NONCE], data: &mut [u8]) {
    let mut at = counter;
    for piece in data.chunks_mut(BLOCK) {
        let stream = block(key, at, nonce);
        for (byte, key_byte) in piece.iter_mut().zip(stream.iter()) {
            *byte ^= *key_byte;
        }
        at = at.wrapping_add(1);
    }
}
