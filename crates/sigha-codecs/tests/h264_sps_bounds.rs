//! The sequence parameter set states two log2 fields that later code shifts and
//! casts. Both are bounded by the spec to 4..=16, and a value past that has to be
//! refused where it is read rather than truncating somewhere downstream.

use sigha_codecs::media::video::h264::sps;

/// profile_idc 66, no constraint flags, level 30, sps id 0, then the field under
/// test as an unsigned Exp-Golomb value, then the RBSP stop bit.
fn rbsp(log2_max_frame_num_minus4: u32) -> Vec<u8> {
    let mut bits: Vec<u8> = Vec::new();
    let push = |v: u32, bits_out: &mut Vec<u8>| {
        let mut coded = v + 1;
        let mut width = 32 - coded.leading_zeros();
        for _ in 0..width - 1 {
            bits_out.push(0);
        }
        while width > 0 {
            bits_out.push((coded >> (width - 1)) as u8 & 1);
            coded &= !(1 << (width - 1));
            width -= 1;
        }
    };
    let mut body = Vec::new();
    push(0, &mut body); // sps id
    push(log2_max_frame_num_minus4, &mut body);
    body.push(1); // rbsp stop bit
    while body.len() % 8 != 0 {
        body.push(0);
    }
    bits.extend_from_slice(&[66, 0, 30]);
    for chunk in body.chunks(8) {
        let mut byte = 0u8;
        for (i, b) in chunk.iter().enumerate() {
            byte |= b << (7 - i);
        }
        bits.push(byte);
    }
    bits
}

#[test]
fn a_log2_max_frame_num_past_sixteen_is_refused() {
    let e = sps::parse(&rbsp(20)).expect_err("24 is outside the 4..=16 the spec allows");
    assert!(
        format!("{e}").contains("log2_max_frame_num 24"),
        "the refusal names the field and its value, got {e}"
    );
}

#[test]
fn a_log2_max_frame_num_inside_the_range_is_not_refused_for_that() {
    // 12 gives the spec's maximum of 16 bits, which is legal.
    let e = sps::parse(&rbsp(12)).expect_err("this stream stops before the rest of the set");
    assert!(
        !format!("{e}").contains("log2_max_frame_num"),
        "16 is inside the range and must not be refused, got {e}"
    );
}

#[test]
fn a_log2_max_frame_num_whose_sum_overflows_is_refused() {
    // `ue()` returns at most u32::MAX - 1, so `v + 4` wraps before a comparison
    // on the sum can see it: a panic in a debug build, and in a release build a
    // value of 0, 1 or 2 that the range check refuses only after the wrap.
    let e = sps::parse(&rbsp(u32::MAX - 3)).expect_err("this field cannot make a bit count");
    assert!(
        format!("{e}").contains("log2_max_frame_num"),
        "the refusal names the field it read, got {e}"
    );
}
