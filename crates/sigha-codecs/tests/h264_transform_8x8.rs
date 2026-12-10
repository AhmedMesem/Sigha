//! The 8x8 transform flag: a picture that allows it and codes none of it
//! decodes to the reference, and a macroblock that codes one is refused at the
//! bit that says so.
//!
//! The flag used to be refused in the parameter set, before a slice was read,
//! so a file that allowed the 8x8 transform anywhere was refused whole. Most
//! encoders set that flag whenever the profile allows it and then decide per
//! macroblock, so the refusal covered files that never code an 8x8 block.
//!
//! The pair here is the same frame encoded twice, once with the encoder's 8x8
//! transform on and once with it off. Both decode to the same planes, which is
//! what says the flag-on file codes no 8x8 block: an 8x8 block would change the
//! picture. `flag8x8.yuv` is another decoder's output for both of them.
//!
//! Nothing here is a fixture this build produced: see `make.sh` beside them.

use sigha_codecs::media::video::h264::{decode, nal, pps, sps, transform};

const FLAG_ON: &[u8] = include_bytes!("../../../fixtures/h264/flag8x8.264");
const FLAG_OFF: &[u8] = include_bytes!("../../../fixtures/h264/flag8x8_off.264");
/// The same frame, encoded with the 8x8 transform on, where the encoder does
/// use it: the first macroblock codes an 8x8 luma transform.
const USES_8X8: &[u8] = include_bytes!("../../../fixtures/h264/uses8x8.264");
/// Another decoder's output for `FLAG_ON`, as flat 4:2:0 planes.
const REFERENCE: &[u8] = include_bytes!("../../../fixtures/h264/flag8x8.yuv");
/// The same frame arithmetic-coded (CABAC), with the flag set and with it clear,
/// and another decoder's output for the second.
const CABAC_FLAG_ON: &[u8] = include_bytes!("../../../fixtures/h264/cabac8x8.264");
const CABAC_FLAG_OFF: &[u8] = include_bytes!("../../../fixtures/h264/cabac8x8_off.264");
const CABAC_REFERENCE: &[u8] = include_bytes!("../../../fixtures/h264/cabac8x8_off.yuv");

fn parameter_sets(stream: &[u8]) -> (sps::Sps, pps::Pps) {
    let mut sequence = None;
    let mut picture = None;
    for n in nal::split_annex_b(stream) {
        match n.kind {
            7 => sequence = Some(sps::parse(&n.rbsp()).expect("the sequence parameter set parses")),
            8 => picture = Some(pps::parse(&n.rbsp()).expect("the picture parameter set parses")),
            _ => {}
        }
    }
    let sequence = sequence.expect("the stream carries a sequence parameter set");
    let mut picture = picture.expect("the stream carries a picture parameter set");
    picture.inherit_from(&sequence);
    (sequence, picture)
}

/// A frame as the flat 4:2:0 buffer a reference decoder writes.
fn planes(frame: &sigha_codecs::media::video::h264::frame::Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(frame.width * frame.height * 3 / 2);
    for y in 0..frame.height {
        out.extend_from_slice(&frame.y[y * frame.stride_y..][..frame.width]);
    }
    for plane in [&frame.u, &frame.v] {
        for y in 0..frame.height.div_ceil(2) {
            out.extend_from_slice(&plane[y * frame.stride_c..][..frame.width.div_ceil(2)]);
        }
    }
    out
}

fn same_as_the_reference(stream: &[u8], reference: &[u8], label: &str) {
    let decoded = decode::decode_idr_deblocked(stream).expect("the picture decodes");
    assert_eq!((decoded.frame.width, decoded.frame.height), (64, 64), "{label}: the picture size");
    let got = planes(&decoded.frame);
    assert_eq!(got.len(), reference.len(), "{label}: the picture is the size the reference is");
    for (i, (a, b)) in got.iter().zip(reference.iter()).enumerate() {
        assert_eq!(
            a, b,
            "{label}: byte {i} of the decoded picture is {a} and the reference decode has {b}"
        );
    }
}

#[test]
fn the_flag_on_fixture_really_sets_the_flag_and_the_control_really_clears_it() {
    let (_, on) = parameter_sets(FLAG_ON);
    assert!(
        on.transform_8x8_mode,
        "the fixture has to set transform_8x8_mode_flag, or this test is about nothing"
    );
    let (_, off) = parameter_sets(FLAG_OFF);
    assert!(
        !off.transform_8x8_mode,
        "the control has to clear transform_8x8_mode_flag, so the pair differs in that flag"
    );
    // No scaling list in either, so both resolve to the flat default.
    assert_eq!(on.scaling4[0], [16; 16], "the Intra Y list is the default");
    assert_eq!(on.scaling4[2], [16; 16], "the Intra Cb list is the default");
    assert!(!on.scaling4_present[0], "the picture parameter set states no list of its own");
}

#[test]
fn a_picture_that_allows_the_8x8_transform_and_codes_none_decodes_to_the_reference() {
    same_as_the_reference(FLAG_ON, REFERENCE, "flag on");
}

#[test]
fn the_control_with_the_flag_clear_decodes_to_the_same_reference() {
    same_as_the_reference(FLAG_OFF, REFERENCE, "flag off");
}

#[test]
fn a_macroblock_that_codes_an_8x8_transform_is_refused_at_the_flag() {
    let e = decode::decode_idr(USES_8X8).expect_err("a coded 8x8 transform is not reconstructed here");
    let m = e.to_string();
    assert!(
        m.contains("transform_size_8x8_flag is 1"),
        "the refusal has to name the syntax element that stopped it, and it said: {m}"
    );
    assert!(
        m.contains("8x8") && m.contains("4x4"),
        "the refusal has to name the transform it cannot do and the one it can, and it said: {m}"
    );
    assert!(
        !m.contains("transform_8x8_mode_flag is set"),
        "the refusal is about this macroblock and not about the parameter set, and it said: {m}"
    );
}

#[test]
fn a_scaling_list_that_is_not_flat_changes_the_dequantised_block() {
    // At qp 26 the multiplier is LevelScale[2] and the shift is 0, so every
    // level comes out as level * scaling * LevelScale, with no rounding to
    // argue about. Position 0 is class 0, which is 13; position 1 is class 2,
    // which is 16.
    let mut flat = [1i32; 16];
    transform::dequantise(&mut flat, 26, &[16; 16]);
    assert_eq!(flat[0], 16 * 13, "the flat list leaves the level scale alone");
    assert_eq!(flat[1], 16 * 16, "and the same for the other class");

    let listed: [i32; 16] = std::array::from_fn(|i| if i % 2 == 0 { 32 } else { 16 });
    let mut with_a_list = [1i32; 16];
    transform::dequantise(&mut with_a_list, 26, &listed);
    assert_eq!(with_a_list[0], 32 * 13, "a list of 32 at position 0 doubles the scale");
    assert_eq!(with_a_list[1], 16 * 16, "and position 1 keeps the list's own 16");
    assert_ne!(with_a_list, flat, "a list that is not flat has to change the block");
}

#[test]
fn a_scaling_list_is_read_from_the_deltas_the_bitstream_states() {
    // Sixteen entries of 16: the first delta is +8, which takes the run from
    // 8 to 16, and the fifteen after it are zero, so each entry repeats the one
    // before. se(8) is ue(16), nine bits, and se(0) is a single 1 bit.
    let bytes = [0b0000_1000u8, 0b0111_1111, 0b1111_1111];
    let mut list = [0i32; 16];
    transform::parse_scaling_list(&mut nal::Rbsp::new(&bytes), 16, &mut list)
        .expect("the list parses");
    assert_eq!(list, [16; 16], "a run that starts at 8 and gains 8 is sixteen everywhere");
}

#[test]
fn an_arithmetic_coded_picture_that_allows_the_8x8_transform_is_refused_naming_that_path() {
    let e = decode::decode_idr(CABAC_FLAG_ON).expect_err(
        "the arithmetic-coded path does not read the flag, so it cannot read this picture",
    );
    let m = e.to_string();
    assert!(
        m.contains("CABAC") && m.contains("CAVLC"),
        "the refusal has to name the coding path that stopped and the one that reads the flag, and it said: {m}"
    );
    assert!(
        m.contains("transform_size_8x8_flag"),
        "the refusal has to name the syntax element it cannot read there, and it said: {m}"
    );
    assert!(
        !m.contains("this build decodes the 4x4 transform only"),
        "the refusal is about reading the macroblocks, not about the reconstruction, and it said: {m}"
    );
}

#[test]
fn the_arithmetic_coded_control_without_the_flag_decodes_to_the_reference() {
    same_as_the_reference(CABAC_FLAG_OFF, CABAC_REFERENCE, "arithmetic-coded, flag off");
}
