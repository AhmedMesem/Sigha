//! A frame header that names a sampling factor of zero is refused where it is
//! read, and the refusal names the factor.
//!
//! The factor is read in the frame branch of the segment loop, and three later
//! places assume it is at least one: two subtract one from it to round a block
//! count up, and one indexes a plane whose width came out of it. A check at any
//! one of those three leaves the other two live, and none of them can say which
//! file was refused and why, so the check belongs where the value enters.
//!
//! The assertion is on the words of the refusal, not on there being one. Before
//! this change a three-component frame is already refused, with "jpeg: bad
//! Huffman code", which blames the entropy data for a header the file declared
//! wrong; an is_err() assertion passes there for the wrong reason, and this one
//! does not.

use fileconv::pix::{L8, Pix, Rgba8};

fn frame_header(data: &[u8]) -> usize {
    let mut p = 2;
    while p + 4 <= data.len() {
        assert_eq!(data[p], 0xff, "a segment does not start with 0xff at {p}");
        let marker = data[p + 1];
        if marker == 0xff {
            p += 1;
            continue;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            p += 2;
            continue;
        }
        if marker == 0xc0 || marker == 0xc1 || marker == 0xc2 {
            return p;
        }
        let len = ((data[p + 2] as usize) << 8) | data[p + 3] as usize;
        p += 2 + len;
    }
    panic!("the encoder wrote no frame header");
}

fn refusal(data: &[u8]) -> String {
    match fileconv::jpeg_read::decode(data) {
        Err(e) => e.to_string(),
        Ok(p) => {
            let (w, h) = p.dimensions();
            panic!("read a {w} by {h} picture out of a frame that names a sampling factor of zero")
        }
    }
}

#[test]
fn a_colour_frame_that_names_a_sampling_factor_of_zero_is_refused_by_name() {
    let rgba = Rgba8::from_fn(17, 9, |x, y| [(x * 7) as u8, (y * 11) as u8, 128, 255]);
    let mut jpg = fileconv::jpeg_write::encode_image(&Pix::Rgba8(rgba), &Default::default())
        .expect("the encoder writes a picture");
    let body = frame_header(&jpg) + 4;
    assert_eq!(jpg[body + 5], 3, "the encoder writes three components");
    jpg[body + 7] = 0x00;
    let message = refusal(&jpg);
    assert!(
        message.contains("sampling factor"),
        "the refusal was {message:?}, and it has to name the sampling factor: the frame header is what the file got wrong"
    );
}

#[test]
fn a_grey_frame_that_names_a_sampling_factor_of_zero_is_refused_by_name() {
    let l = L8::from_fn(16, 16, |x, y| [((x * 13 + y * 5) % 256) as u8]);
    let mut jpg = fileconv::jpeg_write::encode_gray(&l, &Default::default());
    let body = frame_header(&jpg) + 4;
    assert_eq!(jpg[body + 5], 1, "the encoder writes one component");
    jpg[body + 7] = 0x00;
    let message = refusal(&jpg);
    assert!(
        message.contains("sampling factor"),
        "the refusal was {message:?}, and it has to name the sampling factor: the frame header is what the file got wrong"
    );
}

#[test]
fn a_frame_with_a_legal_horizontal_factor_and_a_vertical_factor_of_zero_is_refused_by_name() {
    // 0x20 is a sampling factor of two across and zero down. The two witnesses
    // above set the whole byte to zero, so the first half of the guard refuses
    // and the second half is never evaluated; this is the only test that
    // reaches it, and without it a refactor that dropped the vertical check
    // would leave every other test green.
    let rgba = Rgba8::from_fn(17, 9, |x, y| [(x * 5) as u8, (y * 3) as u8, 64, 255]);
    let mut jpg = fileconv::jpeg_write::encode_image(&Pix::Rgba8(rgba), &Default::default())
        .expect("the encoder writes a picture");
    let body = frame_header(&jpg) + 4;
    assert_eq!(jpg[body + 5], 3, "the encoder writes three components");
    jpg[body + 7] = 0x20;
    let message = refusal(&jpg);
    assert!(
        message.contains("sampling factor"),
        "the refusal was {message:?}, and it has to name the sampling factor: the frame header is what the file got wrong"
    );
}
