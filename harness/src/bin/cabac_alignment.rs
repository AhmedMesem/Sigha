use sigha_codecs::media::video::h264::{pps, slice, sps};

fn unhex(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < b.len() {
        let hi = (b[i] as char).to_digit(16).expect("hex");
        let lo = (b[i + 1] as char).to_digit(16).expect("hex");
        out.push((hi * 16 + lo) as u8);
        i += 2;
    }
    out
}

// The first three NAL units of vss.264 (720x480, Main, CABAC), byte for byte:
// the sequence parameter set, the picture parameter set, and the first IDR
// slice, which is five bytes of header and no more.
const SPS: &str = "274d4020965605a1ed080001388000249f1ca0";
const PPS: &str = "28ea818322";
const SLICE: &str = "25b80200040136d44f73";

fn main() {
    let sps_nal = unhex(SPS);
    let pps_nal = unhex(PPS);
    let slice_nal = unhex(SLICE);
    let s = sps::parse(&sps_nal[1..]).expect("the sequence parameter set of vss.264");
    let p = pps::parse(&pps_nal[1..]).expect("the picture parameter set of vss.264");

    assert!(p.cabac, "this file is entropy-coded with CABAC, and the check below is about its header");
    assert!(s.log2_max_frame_num == 8 && s.log2_max_pic_order_cnt_lsb == 8, "the field widths this header was measured at");

    // The header of that slice ends at bit 33 and the seven bits that follow are
    // 0000001. The standard calls them cabac_alignment_one_bit and says they are
    // all 1; this file does not write them that way, and the reference decoder
    // reads the picture anyway because it never looks at them. A parser that
    // judges them rejects a file that decodes, so the requirement is that this
    // header parses and the slice data starts on the byte.
    let h = slice::parse(&slice_nal[1..], &s, &p, 5, 1)
        .expect("a slice whose cabac_alignment_one_bit values are zero must still parse: the reference decoder does not read those bits and decodes this file");
    assert!(h.idr && h.first_mb_in_slice == 0, "the first slice of the first picture");
    assert!(h.slice_type.is_intra(), "and it is an intra slice");
    assert!(h.cabac_padding_nonconforming, "the header must report that it accepted non-conforming padding, so the decode path can warn");

    // The other refusal in the same function must stay, and stay explicit: a
    // picture that codes 8x8 luma transforms is not decoded here yet, and the
    // message has to say so rather than falling through to a wrong picture.
    let mut eight = pps::parse(&pps_nal[1..]).expect("pps");
    eight.cabac = false;
    eight.transform_8x8_mode = true;
    match pps::check_supported(&eight) {
        Ok(()) => panic!("a picture with 8x8 luma transforms must still be refused explicitly"),
        Err(e) => {
            let m = e.to_string();
            assert!(
                m.contains("8x8") && m.contains("4x4"),
                "the 8x8 refusal must name the transform it cannot do, and it said: {m}"
            );
        }
    }
    println!("cabac_alignment: vss.264 header parses with zero alignment bits, 8x8 still refused explicitly");
}
