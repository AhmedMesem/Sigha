//! A file whose chroma plane is a quarter of the picture's width. Nothing in
//! this tree writes that sampling, and a jpeg's entropy-coded data is not
//! something a test should write by hand, so the file is embedded: 64 by 32,
//! a red to blue gradient, written by an encoder that offers 4:1:1 sampling at
//! quality 92, no interlace, metadata stripped.

use fileconv::pix::Pix;

const FOUR_ONE_ONE: &[u8] = &[
    255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1,
    0, 1, 0, 0, 255, 219, 0, 67, 0, 3, 2, 2, 2, 2, 2, 3,
    2, 2, 2, 3, 3, 3, 3, 4, 6, 4, 4, 4, 4, 4, 8, 6,
    6, 5, 6, 9, 8, 10, 10, 9, 8, 9, 9, 10, 12, 15, 12, 10,
    11, 14, 11, 9, 9, 13, 17, 13, 14, 15, 16, 16, 17, 16, 10, 12,
    18, 19, 18, 16, 19, 15, 16, 16, 16, 255, 219, 0, 67, 1, 3, 3,
    3, 4, 3, 4, 8, 4, 4, 8, 16, 11, 9, 11, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 255, 192,
    0, 17, 8, 0, 32, 0, 64, 3, 1, 65, 0, 2, 17, 1, 3, 17,
    1, 255, 196, 0, 22, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 5, 7, 9, 255, 196, 0, 23, 16, 1, 1,
    1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
    193, 65, 255, 196, 0, 21, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 8, 6, 255, 196, 0, 23, 17, 0, 3,
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6,
    66, 7, 255, 218, 0, 12, 3, 1, 0, 2, 17, 3, 17, 0, 63, 0,
    207, 232, 97, 8, 16, 134, 16, 129, 201, 161, 81, 84, 141, 34, 16, 194,
    17, 225, 8, 16, 134, 3, 26, 21, 140, 148, 105, 33, 240, 194, 16, 33,
    12, 33, 3, 159, 66, 160, 108, 141, 34, 16, 194, 17, 225, 8, 16, 134,
    3, 26, 21, 140, 148, 105, 33, 240, 194, 16, 33, 12, 33, 3, 159, 66,
    160, 108, 141, 34, 16, 194, 17, 225, 8, 16, 134, 3, 26, 21, 140, 148,
    105, 33, 240, 194, 16, 33, 12, 33, 3, 159, 66, 160, 108, 141, 34, 16,
    194, 17, 225, 8, 16, 134, 3, 26, 21, 140, 148, 105, 63, 255, 217,
];

/// The source runs from blue at the left edge to red at the right, so blue has
/// to fall across the whole row. With the chroma read one column for one, the
/// row is painted into its left quarter and the other three quarters repeat the
/// last sample, which is the shape of the defect this pins.
#[test]
fn a_four_one_one_file_keeps_its_gradient_across_the_whole_row() {
    assert_eq!(FOUR_ONE_ONE.len(), 399, "the embedded file is not the file it was built from");
    let pix: Pix = fileconv::jpeg_read::decode(FOUR_ONE_ONE).expect("a 4:1:1 jpeg decodes");
    assert_eq!(pix.dimensions(), (64, 32), "the picture is not the size the file says");
    let rgba = pix.to_rgba8();
    let mut means = Vec::new();
    for g in 0..8u32 {
        let mut sum = 0u64;
        let mut n = 0u64;
        for y in 0..32u32 {
            for x in (g * 8)..(g * 8 + 8) {
                sum += rgba.get_pixel(x, y)[2] as u64;
                n += 1;
            }
        }
        means.push(sum / n);
    }
    assert!(
        means[0] > means[7] + 60,
        "the row does not run blue to red at all: {means:?}"
    );
    assert!(
        means[2] > means[5] + 20,
        "the last three quarters of the row repeat one chroma sample: {means:?}"
    );
}
