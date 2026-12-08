//! A channel mask wider than 24 bits scales without overflowing.
//!
//! The channel scaling multiplies the masked value by 255 and divides by the
//! mask's own maximum. Both numbers come from the file, and a 32-bit bitmap may
//! declare a mask that fills the word, so the multiply has to happen in a wider
//! integer than the value it starts from. Widening at the end of a narrow
//! computation does not help: the overflow is in the multiply.

use fileconv::pix::Pix;

fn le16(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

/// A one pixel, 32 bit bitmap with bit fields whose red mask fills the word, so
/// every bit of the pixel is red.
fn wide_red_mask_bitmap() -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(b"BM");
    d.extend_from_slice(&le32(70));
    d.extend_from_slice(&le32(0));
    d.extend_from_slice(&le32(66));
    d.extend_from_slice(&le32(40));
    d.extend_from_slice(&le32(1));
    d.extend_from_slice(&le32(1));
    d.extend_from_slice(&le16(1));
    d.extend_from_slice(&le16(32));
    d.extend_from_slice(&le32(3));
    d.extend_from_slice(&le32(4));
    d.extend_from_slice(&le32(2835));
    d.extend_from_slice(&le32(2835));
    d.extend_from_slice(&le32(0));
    d.extend_from_slice(&le32(0));
    d.extend_from_slice(&le32(0xffff_ffff));
    d.extend_from_slice(&le32(0));
    d.extend_from_slice(&le32(0));
    d.extend_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    d
}

#[test]
fn a_mask_that_fills_the_word_reads_as_a_full_channel() {
    let data = wide_red_mask_bitmap();
    assert_eq!(data.len(), 70, "the header and the one pixel");
    let pix = fileconv::bmp_read::decode(&data).expect("a one pixel bitmap with bit fields reads");
    let rgba = match pix {
        Pix::Rgba8(p) => p,
        other => {
            let (w, h) = other.dimensions();
            panic!("read a {w} by {h} picture, and a 32 bit bitmap carries four channels");
        }
    };
    assert_eq!(rgba.dimensions(), (1, 1));
    assert_eq!(rgba.get_pixel(0, 0), [255, 0, 0, 255]);
}
