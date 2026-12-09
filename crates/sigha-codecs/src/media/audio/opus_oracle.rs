//! The oracle for the Opus decoder: expected PCM checked in beside the fixture,
//! and the comparison that decides whether a decode matches it.
//!
//! The expected samples are a reference decoder's output, produced once with the
//! tool named in the fixture's provenance file and never called from a test. The
//! rule is the one every other table in this lane follows: a test that runs the
//! reference measures today's tool, not our decoder, and moves its own
//! expectation when the tool changes.
//!
//! The comparison is deliberately dumb - one sample against one sample, in order,
//! no search for a best alignment and no correlation. An Opus decode that is
//! shifted by a frame is a decode that dropped the pre-skip or counted it twice,
//! and a search over offsets would find a plausible alignment and hide exactly
//! that fault. The first sample that differs is reported so a wrong decode is
//! named at the sample it goes wrong, which for a codec written from scratch is
//! usually the first block.

use super::{int_samples, read_file};
use crate::media::util::Result;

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

/// The expected samples of a fixture, read through this build's own FLAC decoder
/// so a fault in reading the oracle shows up as a whole-file difference rather
/// than as a one-step one.
pub fn expected(name: &str) -> Result<Vec<i32>> {
    let p = format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"));
    let b = read_file(&p)?;
    Ok(int_samples(&b)?.to_vec())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]
mod tests {
    use super::*;

    fn expected_chirp() -> Vec<i32> {
        expected("chirp_opus.opus.reference.flac").expect("the expected PCM is in the tree")
    }

    /// The comparison has to pass the right decode and fail the wrong one. Both
    /// halves are asserted here, before there is a decoder, because a comparison
    /// nobody has seen fail is not a test.
    #[test]
    fn the_comparison_passes_the_expected_samples_and_reports_its_own_length() {
        let e = expected_chirp();
        let g = compare(&e, &e);
        assert_eq!(g, Gap { ours: e.len(), expected: e.len(), compared: e.len(), worst: 0, first_diff: None, differing: 0 });
    }

    /// One sample changed at the very front is found at the front. This is the
    /// property the harness exists for: a decoder written for a week and tested
    /// afterwards fails somewhere in the middle and the fault is invisible; this
    /// says "sample 0", which is the first block and nothing else.
    #[test]
    fn a_single_changed_sample_is_found_where_it_is() {
        let e = expected_chirp();
        let mut ours = e.clone();
        ours[0] += 1;
        let g = compare(&ours, &e);
        assert_eq!(g.first_diff, Some(0));
        assert_eq!(g.worst, 1);
        assert_eq!(g.differing, 1);

        let mut ours = e.clone();
        ours[4_321] -= 3;
        let g = compare(&ours, &e);
        assert_eq!(g.first_diff, Some(4_321));
        assert_eq!(g.worst, 3);
        assert_eq!(g.differing, 1);
    }

    /// A decode shifted by one sample is reported at sample 0 with a large
    /// difference, not quietly aligned. Dropping or double-counting the 312-sample
    /// pre-skip is exactly this fault, and an alignment search would hide it.
    #[test]
    fn a_shifted_decode_is_reported_at_the_first_sample() {
        let e = expected_chirp();
        let ours = e[1..].to_vec();
        let g = compare(&ours, &e);
        assert_eq!(g.first_diff, Some(0), "a shift is a fault at the front, not a best-fit offset");
        assert!(g.worst > 100, "and a large one: {}", g.worst);
    }

    /// A decode that stops early is reported as a length difference, not as a
    /// clean comparison of the part it produced.
    #[test]
    fn a_short_decode_is_visible_as_a_length_mismatch() {
        let e = expected_chirp();
        let ours = e[..e.len() - 1].to_vec();
        let g = compare(&ours, &e);
        assert_eq!(g.compared, e.len() - 1);
        assert_ne!(g.ours, g.expected, "the lengths differ, which the caller checks");
        assert_eq!(g.first_diff, None, "every sample it did produce is right");
    }
}
