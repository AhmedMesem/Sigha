//! CELT: the flags a frame opens with, and the order the standard puts them in.
//!
//! RFC 6716 Table 56 lists the symbols of the CELT section in the order they are
//! read, and the order matters more than the probabilities: a decoder that reads
//! the right flag from the wrong place produces sound and is wrong. The frame
//! opens with silence, the post-filter flag, the post-filter's own four
//! parameters when that flag is set, and only then the transient flag. Reading
//! transient straight after the post-filter flag skips four symbols and leaves
//! the decoder nine bits early on a frame that uses the filter, which is what the
//! first cut of this module did.
//!
//! Limit: the flags only. The intra flag, the coarse energy, the band allocation,
//! the PVQ shapes and the inverse MDCT are not here, so a frame parsed by this
//! module cannot be turned into samples yet.

use super::opus_range::RangeDecoder;
use crate::media::util::{err, Result};

/// The pitch post-filter's parameters, which Table 56 puts between the
/// post-filter flag and the transient flag when the flag is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PostFilter {
    /// The octave of the filter's period, uniform over six values.
    pub octave: u32,
    /// The period, read as four raw bits plus one more per octave.
    pub period: u32,
    /// The filter's gain, three raw bits.
    pub gain: u32,
    /// Which of the three tapsets, coded {2, 1, 1}/4.
    pub tapset: u32,
}

/// The flags a CELT frame opens with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameHeader {
    /// Nothing to decode: the frame is silence and the decoder outputs zeros.
    pub silence: bool,
    /// The frame's pitch post-filter, absent when the frame does not ask for one.
    pub post_filter: Option<PostFilter>,
    /// The frame is coded as short blocks: the MDCT is taken in sub-frames and the
    /// band layout changes with it.
    pub transient: bool,
}

/// Read a CELT frame's opening flags, in Table 56's order.
///
/// The probabilities are the format's: 1/32768 for silence, 1/2 for the
/// post-filter, a uniform six for the octave, raw bits for the period and gain,
/// {2, 1, 1}/4 for the tapset and 1/8 for a transient. They are not tunable here,
/// because a decoder that used different ones would read the rest of the frame
/// from the wrong place and still produce sound.
pub fn frame_header(frame: &[u8]) -> Result<FrameHeader> {
    frame_header_and_bits(frame).map(|(header, _)| header)
}

/// The same, with the number of bits the flags took, which is what pins the
/// position the rest of the frame has to be read from.
pub fn frame_header_and_bits(frame: &[u8]) -> Result<(FrameHeader, u32)> {
    if frame.is_empty() {
        return err("celt: a frame of zero bytes states no flags".to_string());
    }
    let mut dec = RangeDecoder::new(frame);
    let silence = dec.bit_logp(15);
    let post_filter = if dec.bit_logp(1) {
        let octave = dec.uint(6)?;
        let period = dec.bits(4 + octave);
        let gain = dec.bits(3);
        // {2, 1, 1}/4: two of the four parts are the first tapset, then one each.
        let tapset = match dec.decode(4) {
            0 | 1 => 0,
            2 => 1,
            _ => 2,
        };
        dec.update(0, 4, 4);
        Some(PostFilter { octave, period, gain, tapset })
    } else {
        None
    };
    let transient = dec.bit_logp(3);
    Ok((FrameHeader { silence, post_filter, transient }, dec.tell()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]
mod tests {
    use super::*;

    fn packet1_frame() -> Vec<u8> {
        let p = format!("{}/../../fixtures/audio/chirp_opus.opus", env!("CARGO_MANIFEST_DIR"));
        let d = std::fs::read(&p).expect("the fixture is in the tree");
        let t = super::super::opus_ogg::read(&d).expect("the fixture reads");
        let pkt = &t.packets[0];
        assert_eq!(pkt[0] & 0x03, 0, "packet 1 is a single-frame packet, so the frame follows the TOC");
        pkt[1..].to_vec()
    }

    /// The fixture's first frame, parsed rather than described, with the position
    /// after the flags pinned. The four post-filter parameters are what the frame
    /// carries, and the position is what proves they were read and not skipped:
    /// three flags alone would leave the decoder at three bits.
    #[test]
    fn the_first_frames_flags_in_table_56s_order() {
        let f = packet1_frame();
        let (h, bits) = frame_header_and_bits(&f).expect("the frame's flags read");
        assert!(!h.silence, "the frame carries a signal, not silence");
        assert!(!h.transient, "and codes one long block, not short ones");
        assert_eq!(
            h.post_filter,
            Some(PostFilter { octave: 0, period: 8, gain: 5, tapset: 0 }),
            "the frame asks for the pitch post-filter, with these parameters"
        );
        assert_eq!(bits, 12, "the flags end twelve bits in, not three");
        assert_eq!(
            h,
            FrameHeader {
                silence: false,
                post_filter: Some(PostFilter { octave: 0, period: 8, gain: 5, tapset: 0 }),
                transient: false,
            }
        );
    }

    /// A frame of no bytes states nothing, and is refused rather than read as
    /// silence.
    #[test]
    fn an_empty_frame_is_refused() {
        let m = frame_header(&[]).unwrap_err().0;
        assert!(m.contains("zero bytes"), "{m}");
    }
}
