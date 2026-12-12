//! A TIFF whose row is sized by a field the file never has to justify is refused.
//!
//! `SamplesPerPixel` multiplies the row, and the row sizes the buffer the strip
//! stitch allocates. Nothing bounded the field above: only zero was refused. The
//! supplied-bytes check that would catch a huge row runs only where the
//! compression's expansion is known, and compression 2 is not one of those, so a
//! header of 80,000,000 by 1 at compression 2 passed every check and reached
//! `Vec::with_capacity` with a buffer the header chose.
//!
//! The files below are real headers, not hand-written fragments: a little-endian
//! IFD with the nine tags the reader needs, and a strip that points at itself.

/// A little-endian TIFF: `w` by `h`, one bit width for every sample, the
/// compression given, and `strip` as the only strip.
fn tiff(w: u32, h: u32, bits: u32, samples: u32, compression: u32, strip: &[u8]) -> Vec<u8> {
    let entries: u16 = 9;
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
        b.extend_from_slice(&u16::try_from(v).expect("a short tag value fits 16 bits").to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
    };
    let long = |b: &mut Vec<u8>, tag: u16, v: u32| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    };
    long(&mut b, 256, w); // ImageWidth
    long(&mut b, 257, h); // ImageLength
    short(&mut b, 258, bits); // BitsPerSample: one value
    short(&mut b, 259, compression); // Compression
    short(&mut b, 262, 1); // Photometric: BlackIsZero
    long(&mut b, 273, strip_off); // StripOffsets
    short(&mut b, 277, samples); // SamplesPerPixel
    short(&mut b, 278, h); // RowsPerStrip
    long(&mut b, 279, u32::try_from(strip.len()).expect("a strip fits 32 bits")); // StripByteCounts
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(strip);
    b
}

#[test]
fn a_tiff_that_names_more_samples_than_bit_widths_is_refused_at_the_read() {
    // 80,000,000 by 1 is exactly the pixel ceiling, so it passes; compression 2
    // skips the supplied-bytes check; 65,535 samples multiplies the row to a size
    // the file never has to supply.
    let file = tiff(80_000_000, 1, 16, 65_535, 2, &[0u8; 8]);
    let err = fileconv::tiff_read::decode(&file).expect_err("a row the file cannot justify is not a picture");
    assert!(
        err.contains("SamplesPerPixel is 65535") && err.contains("BitsPerSample names 1"),
        "the refusal names the field, its value and the widths it disagrees with: {err}"
    );
}

#[test]
fn a_tiff_whose_picture_buffer_is_past_the_budget_is_refused_before_it_is_allocated() {
    // Four samples is a colour model, not an absurdity: it is the count the check
    // at the read lets through. The row is still 640,000,000 bytes, past the
    // 512 MiB a picture may take, and compression 2 is where nothing else looks.
    let file = tiff(80_000_000, 1, 16, 4, 2, &[0u8; 8]);
    let err = fileconv::tiff_read::decode(&file).expect_err("640 MB from an eight-byte file is not a picture");
    assert!(
        err.contains("640000000") && err.contains("512 MiB"),
        "the refusal names the row, the total and the budget: {err}"
    );
}

#[test]
fn a_file_that_states_one_bit_width_for_three_samples_still_reads() {
    // Some writers state BitsPerSample once for an RGB picture. That is a
    // disagreement with the spec, and it is not the one that sizes a buffer: it
    // stays readable, which is what keeps the check above from refusing files
    // that were never the defect.
    let file = tiff(4, 1, 8, 3, 1, &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]);
    let pix = fileconv::tiff_read::decode(&file).expect("a small RGB file reads");
    assert_eq!((pix.width(), pix.height()), (4, 1));
}
