//! HMAC (RFC 2104) over the SHA-256 in `sigha-base`.
//!
//! One hash and one construction, on purpose: the handshake uses SHA-256, and
//! an HMAC that will build over any hash invites one built over a hash nobody
//! reviewed. The block size is a constant here rather than something derived,
//! so the key rule below is visible instead of implied.

use sigha_base::hash::sha2::sha256;

/// SHA-256's block size in bytes: the length every key is folded to.
const BLOCK: usize = 64;

/// The tag length this HMAC produces.
pub const TAG: usize = 32;

/// The tag for `data` under `key`.
///
/// RFC 2104 §2: a key longer than the block size is replaced by its own hash,
/// and a shorter one is padded with zeros. Both cases end up as exactly one
/// block, which is the length of the two pads below.
pub fn mac(key: &[u8], data: &[u8]) -> [u8; TAG] {
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        let digest = sha256(key);
        if let Some(head) = block.get_mut(..TAG) {
            head.copy_from_slice(&digest);
        }
    } else if let Some(head) = block.get_mut(..key.len()) {
        head.copy_from_slice(key);
    }
    let mut inner = [0x36u8; BLOCK];
    let mut outer = [0x5cu8; BLOCK];
    for (pad, byte) in inner.iter_mut().zip(block.iter()) {
        *pad ^= *byte;
    }
    for (pad, byte) in outer.iter_mut().zip(block.iter()) {
        *pad ^= *byte;
    }
    let mut first = Vec::with_capacity(BLOCK + data.len());
    first.extend_from_slice(&inner);
    first.extend_from_slice(data);
    let middle = sha256(&first);
    let mut second = Vec::with_capacity(BLOCK + TAG);
    second.extend_from_slice(&outer);
    second.extend_from_slice(&middle);
    sha256(&second)
}

/// Does `tag` belong to `data` under `key`?
///
/// The comparison is constant time. Returning early on the first differing
/// byte tells an attacker how much of a forged tag was right, and for a short
/// tag that is most of the attack. The length is public, so a tag of the wrong
/// length is refused before any byte is compared.
pub fn verify(key: &[u8], data: &[u8], tag: &[u8]) -> bool {
    let want = mac(key, data);
    if tag.len() != want.len() {
        return false;
    }
    let mut diff = 0u8;
    for (mine, theirs) in want.iter().zip(tag.iter()) {
        diff |= mine ^ theirs;
    }
    diff == 0
}
