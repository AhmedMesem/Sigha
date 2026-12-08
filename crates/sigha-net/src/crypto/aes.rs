//! AES-128 as FIPS-197 writes it, which is the block cipher behind
//! TLS_AES_128_GCM_SHA256, the suite RFC 8446 §9.1 says every client must
//! implement.
//!
//! Only the encryption direction is here, and that is not a shortcut. GCM never
//! asks a block cipher to run backwards: the counter mode encrypts the keystream
//! blocks and the authentication multiplies in GF(2^128), so a decrypt routine
//! would be code that nothing calls and nobody exercises, sitting next to the
//! code that matters. When something here is wrong, the vector beside it is what
//! says so.
//!
//! The S-box is computed rather than typed in. It is the affine transform of the
//! multiplicative inverse in GF(2^8) (FIPS-197 §5.1.1), and a 256-byte table
//! copied by hand is 256 chances for one wrong byte in the one table everything
//! depends on. Computing it means the table cannot disagree with the field
//! arithmetic, and the check that reads this module compares the first row against
//! the one FIPS-197 prints.

/// The block and key sizes, in bytes. AES-128 has one of each.
pub const BLOCK: usize = 16;
pub const KEY: usize = 16;

/// Multiplication by x in GF(2^8) under FIPS-197's polynomial
/// x^8 + x^4 + x^3 + x + 1, which is 0x1b once the top bit is dropped.
fn xtime(b: u8) -> u8 {
    let shifted = b.wrapping_shl(1);
    if b & 0x80 != 0 {
        shifted ^ 0x1b
    } else {
        shifted
    }
}

/// Multiplication in GF(2^8), by the peasant method: the field is small enough
/// that eight shifts and adds is the whole of it.
fn multiply(mut a: u8, mut b: u8) -> u8 {
    let mut out = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 {
            out ^= a;
        }
        b >>= 1;
        a = xtime(a);
    }
    out
}

/// The multiplicative inverse in GF(2^8), as x^254: the group has order 255, so
/// the 254th power is the inverse. Zero has none, and zero is what this returns
/// for zero, which is what the S-box wants there.
fn inverse(x: u8) -> u8 {
    if x == 0 {
        return 0;
    }
    let mut result = 1u8;
    let mut base = x;
    let mut e = 254u8;
    while e > 0 {
        if e & 1 == 1 {
            result = multiply(result, base);
        }
        base = multiply(base, base);
        e >>= 1;
    }
    result
}

/// One S-box byte: the inverse, then the affine transform, which is the inverse
/// XOR its four rotations XOR 0x63.
pub fn sbox(x: u8) -> u8 {
    let i = inverse(x);
    i ^ i.rotate_left(1) ^ i.rotate_left(2) ^ i.rotate_left(3) ^ i.rotate_left(4) ^ 0x63
}

type State = [u8; BLOCK];

fn add_round_key(state: &mut State, key: &[u8; BLOCK]) {
    for (slot, byte) in state.iter_mut().zip(key.iter()) {
        *slot ^= *byte;
    }
}

fn sub_bytes(state: &mut State) {
    for byte in state.iter_mut() {
        *byte = sbox(*byte);
    }
}

/// ShiftRows: row r moves left by r. The state is column major, so the byte at
/// 4c + r is row r of column c, and it comes from column c + r.
fn shift_rows(state: &mut State) {
    let mut out = [0u8; BLOCK];
    for (at, slot) in out.iter_mut().enumerate() {
        let row = at % 4;
        let column = at / 4;
        let from = ((column + row) % 4) * 4 + row;
        if let Some(byte) = state.get(from) {
            *slot = *byte;
        }
    }
    *state = out;
}

/// MixColumns: each column is multiplied by the fixed polynomial of FIPS-197
/// §5.1.3, written the way the document writes it, as the column XOR its own
/// rotation XOR the doubled differences.
fn mix_columns(state: &mut State) {
    for column in state.chunks_exact_mut(4) {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(column);
        let [a0, a1, a2, a3] = bytes;
        let all = a0 ^ a1 ^ a2 ^ a3;
        let r0 = a0 ^ all ^ xtime(a0 ^ a1);
        let r1 = a1 ^ all ^ xtime(a1 ^ a2);
        let r2 = a2 ^ all ^ xtime(a2 ^ a3);
        let r3 = a3 ^ all ^ xtime(a3 ^ a0);
        column.copy_from_slice(&[r0, r1, r2, r3]);
    }
}

/// The eleven round keys of FIPS-197 §5.2, as 176 bytes: the key, then ten words
/// of it rotated, substituted and XORed with the round constant.
fn expand(key: &[u8; KEY]) -> Vec<u8> {
    let mut schedule = Vec::with_capacity(176);
    schedule.extend_from_slice(key);
    let mut rcon = 1u8;
    // AES-128's key is four words, so the rotate, the substitution and the round
    // constant apply to every fourth word and no other: the other three are the
    // word before them XOR the word a key-length back. Applying the transform to
    // every word is the mistake this made first, and the first four bytes of the
    // second round key are right either way, which is why a vector is what caught
    // it and a reading of the code was not.
    let mut word_index = 4usize;
    while schedule.len() < 176 {
        let mut word = [0u8; 4];
        if let Some(last) = schedule.get(schedule.len() - 4..schedule.len()) {
            word.copy_from_slice(last);
        }
        if word_index % 4 == 0 {
            word.rotate_left(1);
            for byte in word.iter_mut() {
                *byte = sbox(*byte);
            }
            if let Some(first) = word.first_mut() {
                *first ^= rcon;
            }
            rcon = xtime(rcon);
        }
        let back = schedule.len() - 16;
        for at in 0..4 {
            let previous = schedule.get(back + at).copied().unwrap_or(0);
            let mixed = word.get(at).copied().unwrap_or(0);
            schedule.push(previous ^ mixed);
        }
        word_index += 1;
    }
    schedule
}

/// An AES-128 key, expanded once and then used for as many blocks as the caller
/// has. The schedule is the expensive part and a record is many blocks.
pub struct Aes128 {
    schedule: Vec<u8>,
}

impl Aes128 {
    pub fn new(key: &[u8; KEY]) -> Aes128 {
        Aes128 { schedule: expand(key) }
    }

    fn round_key(&self, round: usize) -> Option<[u8; BLOCK]> {
        let mut key = [0u8; BLOCK];
        key.copy_from_slice(self.schedule.get(round * BLOCK..round * BLOCK + BLOCK)?);
        Some(key)
    }

    pub fn encrypt(&self, block: &[u8; BLOCK]) -> [u8; BLOCK] {
        let mut state = *block;
        if let Some(first) = self.round_key(0) {
            add_round_key(&mut state, &first);
        }
        for round in 1..10 {
            sub_bytes(&mut state);
            shift_rows(&mut state);
            mix_columns(&mut state);
            if let Some(key) = self.round_key(round) {
                add_round_key(&mut state, &key);
            }
        }
        sub_bytes(&mut state);
        shift_rows(&mut state);
        if let Some(last) = self.round_key(10) {
            add_round_key(&mut state, &last);
        }
        state
    }
}

