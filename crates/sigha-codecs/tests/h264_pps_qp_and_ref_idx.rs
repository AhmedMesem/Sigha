//! Two picture-parameter-set fields that are arithmetic before they are values:
//! the QP the set states is `26 + se()`, and the reference count is `ue() + 1`.
//! `ue()` returns at most u32::MAX - 1 and `se()` reaches i32::MAX - 1, so both
//! sums overflow before a check on the sum could see them: a panic in a debug
//! build, and in a release build a wrapped number that is a QP inside 0..=51 or a
//! reference count nothing refused. Each is refused at the field it came from.

use sigha_codecs::media::video::h264::pps;

/// A bit writer, big-endian, for the fields up to the end of the parameter set.
struct W {
    bits: Vec<u8>,
}

impl W {
    fn new() -> W {
        W { bits: Vec::new() }
    }

    fn bit(&mut self, v: u32) {
        self.bits.push((v & 1) as u8);
    }

    fn u(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit(v >> i);
        }
    }

    fn ue(&mut self, v: u32) {
        let coded = v + 1;
        let width = 32 - coded.leading_zeros();
        for _ in 0..width - 1 {
            self.bit(0);
        }
        for i in (0..width).rev() {
            self.bit(coded >> i);
        }
    }

    /// Signed Exp-Golomb: the code number is `2v - 1` for a positive value and
    /// `-2v` otherwise (7.4.1). `unsigned_abs` keeps it in u32 without a cast.
    fn se(&mut self, v: i32) {
        let m = v.unsigned_abs();
        self.ue(if v > 0 { m.saturating_mul(2) - 1 } else { m.saturating_mul(2) });
    }

    fn rbsp(mut self) -> Vec<u8> {
        self.bit(1); // rbsp stop bit
        while !self.bits.len().is_multiple_of(8) {
            self.bit(0);
        }
        let mut out = Vec::new();
        for chunk in self.bits.chunks(8) {
            let mut byte = 0u8;
            for (i, b) in chunk.iter().enumerate() {
                byte |= b << (7 - i);
            }
            out.push(byte);
        }
        out
    }
}

/// A PPS that ends after `redundant_pic_cnt_present_flag`, so nothing past the
/// fields under test is read and the stop bit is the last thing in the set.
fn pps(ref_l0_minus1: u32, qp_minus26: i32) -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // pic_parameter_set_id
    b.ue(0); // seq_parameter_set_id
    b.bit(0); // entropy_coding_mode_flag
    b.bit(0); // bottom_field_pic_order_in_frame_present_flag
    b.ue(0); // num_slice_groups_minus1
    b.ue(ref_l0_minus1); // num_ref_idx_l0_default_active_minus1
    b.ue(0); // num_ref_idx_l1_default_active_minus1
    b.bit(0); // weighted_pred_flag
    b.u(0, 2); // weighted_bipred_idc
    b.se(qp_minus26); // pic_init_qp_minus26
    b.se(0); // pic_init_qs_minus26
    b.se(0); // chroma_qp_index_offset
    b.bit(0); // deblocking_filter_control_present_flag
    b.bit(0); // constrained_intra_pred_flag
    b.bit(0); // redundant_pic_cnt_present_flag
    b.rbsp()
}

#[test]
fn a_pic_init_qp_past_the_spec_range_is_refused() {
    // The largest `se()` value there is: `26 + 2147483647` overflows i32, so
    // before this guard the parse panicked in a debug build and produced a
    // negative QP in a release one.
    let e = pps::parse(&pps(0, i32::MAX)).expect_err("a QP of i32::MAX is not a QP");
    let text = e.to_string();
    assert!(text.contains("pic_init_qp_minus26"), "the message names the field: {text}");
    assert!(text.contains("2147483647"), "the message names the value it read: {text}");
}

#[test]
fn the_top_of_the_spec_range_is_accepted() {
    let p = pps::parse(&pps(0, 25)).expect("25 makes a QP of 51, which is the spec's ceiling");
    assert_eq!(p.pic_init_qp, 51, "the QP is the field plus 26");
    let p = pps::parse(&pps(0, -26)).expect("-26 makes a QP of 0, which is the floor");
    assert_eq!(p.pic_init_qp, 0, "the QP is the field plus 26");
}

#[test]
fn a_reference_count_past_thirty_two_is_refused() {
    // 32 is `num_ref_idx_l0_default_active_minus1 = 31`, the spec's ceiling; 33
    // is the first count that is not a reference list this decoder can hold, and
    // it is what used to reach `Vec::with_capacity` in the weight table.
    let e = pps::parse(&pps(32, 0)).expect_err("33 reference frames is past the 32 the spec allows");
    let text = e.to_string();
    assert!(
        text.contains("num_ref_idx_l0_default_active_minus1"),
        "the message names the field: {text}"
    );
}

#[test]
fn thirty_two_reference_frames_are_accepted() {
    let p = pps::parse(&pps(31, 0)).expect("31 makes 32 reference frames, which the spec allows");
    assert_eq!(p.num_ref_idx_l0_default, 32);
}

#[test]
fn the_count_refuses_the_value_that_would_size_a_giant_vec() {
    // The same function the slice header's override goes through. u32::MAX - 1
    // is what `ue()` returns for the longest code it accepts, and it is a request
    // for 4 billion weights before the loop reads a bit.
    assert!(pps::ref_idx_count(u32::MAX - 1, "num_ref_idx_l0_active_minus1").is_err());
    assert_eq!(pps::ref_idx_count(0, "num_ref_idx_l0_active_minus1").unwrap(), 1);
    assert_eq!(pps::ref_idx_count(31, "num_ref_idx_l0_active_minus1").unwrap(), 32);
}
