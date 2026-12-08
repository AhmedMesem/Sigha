//! A group 3 fax written by an image tool, embedded whole: forty columns by
//! twenty-four rows of one-bit samples, one strip, no predictor.
//!
//! The file sets the fax options tag to 4 and nothing else. The format's own
//! bit assignment for that tag is:
//!
//!   bit 0 (value 1): two-dimensional coding is in use
//!   bit 1 (value 2): uncompressed mode is in use
//!   bit 2 (value 4): fill bits are added before the end-of-line codes
//!
//! so a file that carries 4 is a one-dimensional file whose lines happen to be
//! padded to a byte boundary. Read as two-dimensional it decodes to nothing
//! usable, which is what this test pins.
//!
//! The picture itself is white across its first twelve rows and black across
//! its last twelve, and every one of the 960 pixels is asserted, so a decoder
//! that gets the first row right and then loses its place in the strip cannot
//! pass this.

const FILE: &[u8] = &[
    0x49, 0x49, 0x2a, 0x00, 0x5c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06,
    0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06,
    0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06,
    0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x35, 0x06, 0xc0, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01,
    0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29,
    0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x00, 0x01, 0x29, 0x0e, 0x00, 0x00, 0x01,
    0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x01, 0x01, 0x03, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x02, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x03, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x06, 0x01,
    0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0a, 0x01, 0x03, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x11, 0x01, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x08, 0x00,
    0x00, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x15, 0x01,
    0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x16, 0x01, 0x03, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x17, 0x01, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x54, 0x00,
    0x00, 0x00, 0x1c, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x24, 0x01,
    0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x29, 0x01, 0x03, 0x00, 0x02, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The value of one entry in the file's own tag table, so the test can say what
/// shape the fixture has instead of trusting the comment above it.
fn tag(file: &[u8], want: u16) -> u32 {
    let ifd = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
    let count = u16::from_le_bytes([file[ifd], file[ifd + 1]]) as usize;
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        let id = u16::from_le_bytes([file[at], file[at + 1]]);
        if id != want {
            continue;
        }
        let kind = u16::from_le_bytes([file[at + 2], file[at + 3]]);
        let raw = &file[at + 8..at + 12];
        return if kind == 3 {
            u16::from_le_bytes([raw[0], raw[1]]) as u32
        } else {
            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
        };
    }
    panic!("the fixture has no tag {want}");
}

#[test]
fn a_one_dimensional_fax_that_sets_fill_bits_is_not_read_as_two_dimensional() {
    assert_eq!(FILE.len(), 266, "the fixture is the file this test was written against");
    assert_eq!(tag(FILE, 256), 40, "columns");
    assert_eq!(tag(FILE, 257), 24, "rows");
    assert_eq!(tag(FILE, 258), 1, "bits per sample");
    assert_eq!(tag(FILE, 259), 3, "compression: group 3 fax");
    assert_eq!(tag(FILE, 262), 1, "photometric: zero is black");
    assert_eq!(tag(FILE, 273), 8, "the one strip starts here");
    assert_eq!(tag(FILE, 279), 84, "the one strip is this many bytes");
    assert_eq!(tag(FILE, 278), 24, "rows in the strip");
    assert_eq!(
        tag(FILE, 292),
        4,
        "the options tag carries fill bits only; bit 0, two-dimensional coding, is clear"
    );

    let pix = fileconv::tiff_read::decode(FILE).expect("a valid group 3 fax decodes");
    assert_eq!(pix.dimensions(), (40, 24), "the picture is the size the header says");
    let raw = pix.to_rgba8();
    let bytes = raw.as_raw();
    let first: Vec<u8> = (0..40).map(|x| bytes[x * 4]).collect();
    assert!(
        first.iter().all(|&v| v == 255),
        "the first row is white paper across its whole width, and reading a one-dimensional          file as two-dimensional paints it solid black instead: {first:?}"
    );
    let mut wrong = 0usize;
    for y in 0..24u32 {
        let want = if y < 12 { 255u8 } else { 0u8 };
        for x in 0..40u32 {
            if bytes[((y * 40 + x) * 4) as usize] != want {
                wrong += 1;
            }
        }
    }
    assert_eq!(
        wrong, 0,
        "{wrong} of 960 pixels are not the paper and ink this file holds"
    );
}

/// The same file with its one strip cut short. The strip holds eighty-four
/// bytes for twenty-four rows; forty bytes cannot reach the end of the picture.
fn with_strip_of(file: &[u8], keep: usize) -> Vec<u8> {
    const STRIP_AT: usize = 8;
    const STRIP_LEN: usize = 84;
    let shift = STRIP_LEN - keep;
    let mut out = Vec::new();
    out.extend_from_slice(&file[..STRIP_AT + keep]);
    out.extend_from_slice(&file[STRIP_AT + STRIP_LEN..]);
    let ifd = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
    out[4..8].copy_from_slice(&((ifd - shift) as u32).to_le_bytes());
    let count = u16::from_le_bytes([out[ifd - shift], out[ifd - shift + 1]]) as usize;
    let mut saw_count = false;
    for i in 0..count {
        let at = ifd - shift + 2 + i * 12;
        let id = u16::from_le_bytes([out[at], out[at + 1]]);
        if id == 279 {
            out[at + 8..at + 12].copy_from_slice(&(keep as u32).to_le_bytes());
            saw_count = true;
        }
    }
    assert!(saw_count, "the fixture has a strip byte count to shorten");
    out
}

/// A strip that ends in the middle of the picture is a picture with rows
/// missing. The decoder must say so, because the alternative is a page that
/// looks decoded and is not, and the person reading it has no way to tell.
#[test]
fn a_fax_strip_that_ends_early_says_that_rows_are_missing() {
    use fileconv::formats::warn::Warning;

    let cut = with_strip_of(FILE, 40);
    assert_eq!(tag(&cut, 279), 40, "the shortened strip says how long it is");
    assert_eq!(tag(&cut, 257), 24, "the file still asks for twenty-four rows");
    let (_pix, notes) =
        fileconv::tiff_read::decode_with_notes(&cut).expect("a short strip still decodes");
    assert!(
        notes.contains(&Warning::ImageIncomplete),
        "the picture is short of rows and nothing said so: {notes:?}"
    );
}
