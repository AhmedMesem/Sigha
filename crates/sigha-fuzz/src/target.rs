//! The readers the harness drives, and the planted canaries that prove it works.
//!
//! A target is one entry point: bytes in, a result out, and nothing else. No
//! target takes a path or reads the filesystem, so every finding is replayable
//! from the saved bytes alone.

pub enum Outcome {
    /// The reader accepted the bytes and produced this much output.
    Ok(usize),
    /// The reader refused the bytes, by name. A refusal is a pass, not a break.
    Refused(String),
}

pub struct Target {
    pub name: &'static str,
    pub seeds: fn() -> Vec<Vec<u8>>,
    pub run: fn(&[u8], usize) -> Outcome,
}

pub static TARGETS: &[Target] = &[
    Target { name: "inflate", seeds: inflate_seeds, run: inflate_run },
    Target { name: "canary-panic", seeds: canary_panic_seeds, run: canary_panic_run },
    Target { name: "canary-hang", seeds: canary_hang_seeds, run: canary_hang_run },
    Target { name: "canary-clean", seeds: canary_clean_seeds, run: canary_clean_run },
];

pub fn find(name: &str) -> Option<&'static Target> {
    TARGETS.iter().find(|t| t.name == name)
}

/// The patterns the canaries break on. Each seed corpus holds the pattern one
/// bit away from matching, so a single bit flip in the mutator reaches it.
pub const CANARY_PANIC_MAGIC: &[u8] = b"\xde\xad\xbe\xef";
pub const CANARY_HANG_MAGIC: &[u8] = b"\xca\xfe\xba\xbe";

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

// ---- the first real target: inflate ----------------------------------------

/// `inflate` is under every package reader in the tree: zip, docx, xlsx, pptx,
/// odt, epub, 3mf and PDF streams all reach it with bytes a file chose.
fn inflate_run(bytes: &[u8], limit: usize) -> Outcome {
    match sigha_base::deflate::inflate::inflate(bytes, limit) {
        Ok(out) => Outcome::Ok(out.len()),
        Err(e) => Outcome::Refused(e.message().to_string()),
    }
}

fn inflate_seeds() -> Vec<Vec<u8>> {
    let deflate = sigha_base::deflate::deflate::deflate;
    let mut s: Vec<Vec<u8>> = Vec::new();
    s.push(deflate(b""));
    s.push(deflate(b"hello hello hello hello"));
    s.push(deflate(&vec![b'A'; 4096]));
    s.push(deflate("بسم الله الرحمن الرحيم — نص عربي للاختبار".as_bytes()));

    // Noise, so the huffman tables are not all one symbol.
    let mut lcg: u64 = 12_345;
    let noise: Vec<u8> = (0..2048)
        .map(|_| {
            lcg = lcg.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (lcg >> 33) as u8
        })
        .collect();
    s.push(deflate(&noise));

    // A stored block, hand-built: BFINAL=1, BTYPE=00, then LEN and its one's
    // complement. The one block type whose length fields the reader must trust.
    let mut stored = vec![0x01, 0x02, 0x00, 0xfd, 0xff];
    stored.extend_from_slice(b"raw bytes kept as they are");
    s.push(stored);

    // A zlib wrapper: the header pair, a deflate stream, an Adler-32.
    let payload = b"zlib wrapped payload zlib wrapped payload";
    let mut z = vec![0x78, 0x9c];
    z.extend_from_slice(&deflate(payload));
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &x in payload {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    s.push(z);

    // An empty stream with only an end-of-block symbol, and a truncated one.
    s.push(vec![0x03, 0x00]);
    s.push(vec![0x03]);
    s
}

// ---- the canaries ----------------------------------------------------------

/// A reader that panics on one planted pattern. If the harness cannot find this
/// and save the bytes that reached it, no finding it reports is worth believing.
fn canary_panic_run(bytes: &[u8], _limit: usize) -> Outcome {
    if contains(bytes, CANARY_PANIC_MAGIC) {
        panic!("canary: the mutator reached the planted pattern");
    }
    Outcome::Refused("clean".to_string())
}

/// A reader that never returns on one planted pattern. Only the timeout in the
/// parent can end it, which is the whole point: it proves the deadline and the
/// kill work, and that the runner survives both.
fn canary_hang_run(bytes: &[u8], _limit: usize) -> Outcome {
    if contains(bytes, CANARY_HANG_MAGIC) {
        loop {
            std::hint::spin_loop();
        }
    }
    Outcome::Refused("clean".to_string())
}

/// A reader that never breaks: a run against it must report no finding at all.
fn canary_clean_run(_bytes: &[u8], _limit: usize) -> Outcome {
    Outcome::Refused("clean".to_string())
}

fn canary_panic_seeds() -> Vec<Vec<u8>> {
    // The magic with its last byte one bit off: 0xee vs 0xef.
    vec![b"\xde\xad\xbe\xee\x01\x02".to_vec(), b"\xde\xad\xbe\xee".to_vec()]
}

fn canary_hang_seeds() -> Vec<Vec<u8>> {
    // The magic with its last byte one bit off: 0xbf vs 0xbe.
    vec![b"\xca\xfe\xba\xbf\x01\x02".to_vec(), b"\xca\xfe\xba\xbf".to_vec()]
}

fn canary_clean_seeds() -> Vec<Vec<u8>> {
    vec![b"nothing here breaks".to_vec()]
}
