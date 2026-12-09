//! A TIFF header that states no samples per pixel is refused, not walked.
//!
//! The value is impossible: an image has at least one sample per pixel. A reader
//! that carried it through computed rows of no bytes and then handed a zero-length
//! row to the horizontal predictor, which panics on `chunks_mut(0)`. The file below
//! is the 138 bytes that did it: 4 by 1, uncompressed, predictor 2, and
//! SamplesPerPixel 0.

/// The same file with any SamplesPerPixel, so the zero and the fixture can be told
/// apart: everything else in it is identical and decodes.
fn samples_per_pixel_file(samples: u16) -> Vec<u8> {
    let strip: [u8; 4] = [1, 2, 3, 4];
    let entries: u16 = 10;
    let ifd_off: u32 = 8;
    let strip_off = ifd_off + 2 + entries as u32 * 12 + 4;
    let mut b: Vec<u8> = Vec::new();
    b.extend_from_slice(b"II*\0");
    b.extend_from_slice(&ifd_off.to_le_bytes());
    b.extend_from_slice(&entries.to_le_bytes());
    let short = |b: &mut Vec<u8>, tag: u16, v: u32| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    };
    let long = |b: &mut Vec<u8>, tag: u16, v: u32| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    };
    short(&mut b, 256, 4); // ImageWidth
    short(&mut b, 257, 1); // ImageLength
    short(&mut b, 258, 8); // BitsPerSample
    short(&mut b, 259, 1); // Compression: none
    short(&mut b, 262, 1); // Photometric: BlackIsZero
    long(&mut b, 273, strip_off); // StripOffsets
    short(&mut b, 277, samples as u32); // SamplesPerPixel
    short(&mut b, 278, 1); // RowsPerStrip
    long(&mut b, 279, strip.len() as u32); // StripByteCounts
    short(&mut b, 317, 2); // Predictor: horizontal
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&strip);
    b
}

#[test]
fn a_tiff_that_states_no_samples_per_pixel_is_refused_and_not_walked() {
    let file = samples_per_pixel_file(0);
    assert_eq!(file.len(), 138, "the file this was found with is 138 bytes");
    let err = fileconv::tiff_read::decode(&file).expect_err("no samples per pixel is not a picture");
    assert!(
        err.contains("SamplesPerPixel") && err.contains('0'),
        "the refusal names the field and its value: {err}"
    );
    // The same file with one sample decodes, so what is refused is the zero and not
    // the fixture around it.
    let ok = fileconv::tiff_read::decode(&samples_per_pixel_file(1));
    assert!(ok.is_ok(), "one sample per pixel reads: {:?}", ok.err());
}
