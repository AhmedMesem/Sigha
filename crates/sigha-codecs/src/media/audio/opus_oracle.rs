//! The oracle for the Opus decoder: the comparison that decides whether a decode
//! matches samples another decoder produced.
//!
//! The expected samples are a reference decoder's output, produced once outside
//! this tree and never called from a test. The rule is the one every other table
//! in this lane follows: a test that runs the reference measures today's tool,
//! not our decoder, and moves its own expectation when the tool changes.
//!
//! Reading them used to be `expected(name)`, a helper that opened
//! `fixtures/audio/<name>` through this build's own FLAC decoder. Nothing called
//! it, and on 12 December the fixture bytes left the repository, so the helper
//! went with them: a function whose whole body is a path to a file that is not
//! there is a trap for the next person, not an API.
//!
//! The comparison is deliberately dumb - one sample against one sample, in order,
//! no search for a best alignment and no correlation. An Opus decode that is
//! shifted by a frame is a decode that dropped the pre-skip or counted it twice,
//! and a search over offsets would find a plausible alignment and hide exactly
//! that fault. The first sample that differs is reported so a wrong decode is
//! named at the sample it goes wrong, which for a codec written from scratch is
//! usually the first block.

/// What a comparison found. `first_diff` is the whole point: a decoder that
/// diverges at sample 0 and one that diverges at sample 90,000 have the same
/// worst-case difference and completely different faults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub ours: usize,
    pub expected: usize,
    pub compared: usize,
    pub worst: i32,
    pub first_diff: Option<usize>,
    pub differing: usize,
}

/// Compare a decode against the expected samples, sample by sample, from the
/// first sample.
pub fn compare(ours: &[i32], expected: &[i32]) -> Gap {
    let compared = ours.len().min(expected.len());
    let mut worst = 0i32;
    let mut first_diff = None;
    let mut differing = 0usize;
    for i in 0..compared {
        let d = (ours[i] - expected[i]).abs();
        if d > 0 {
            differing += 1;
            if first_diff.is_none() {
                first_diff = Some(i);
            }
            worst = worst.max(d);
        }
    }
    Gap { ours: ours.len(), expected: expected.len(), compared, worst, first_diff, differing }
}

/// A digest of the samples themselves, so the oracle's content is pinned and not
/// only its length.
///
/// A length check catches a decoder that produces the wrong number of samples. It
/// does not catch one that produces the right number of subtly wrong ones, and in
/// that case every comparison downstream is against an oracle that moved and still
/// has the right size. FNV-1a over all thirty-two bits of each sample,
/// little-endian, in order: cheap, order-sensitive, and not a cryptographic claim
/// it cannot keep.
///
/// All thirty-two bits, not the low sixteen: masking to the width the oracle is
/// stored at would make a sample that went from 0x0000_1234 to 0x0001_1234 hash the
/// same, and a decoder producing a value one byte out of range is precisely the
/// fault the digest exists to catch.
pub fn digest(samples: &[i32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &s in samples {
        for b in s.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}
