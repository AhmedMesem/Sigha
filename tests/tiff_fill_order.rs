//! A one-bit tiff that stores its bits low-to-high inside each byte, which the
//! fill order tag says with the value 2. Sixteen columns by four rows, one
//! strip, no compression, so nothing else can be blamed for the pixels.
//!
//! The first row's first byte is 0x0f: four one bits then four zero bits. Read
//! the way the tag asks, the byte's bits are stored reversed, so the picture
//! opens with four paper pixels and continues with ink. Read the byte as it
//! lies, the row opens with four ink pixels instead, and the whole picture
//! comes back with every group of eight mirrored. That is the difference this
//! test pins, and it is the difference a person would see as a page of text
//! that is not quite the text they scanned.

const FILE: &[u8] = &[
    0x49, 0x49, 0x2a, 0x00, 0x08, 0x00, 0x00, 0x00, 0x0b, 0x00, 0x00, 0x01, 0x04, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x01, 0x01, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00,
    0x00, 0x00, 0x02, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x03, 0x01,
    0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0a, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00,
    0x00, 0x00, 0x11, 0x01, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x92, 0x00, 0x00, 0x00, 0x15, 0x01,
    0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x16, 0x01, 0x04, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x17, 0x01, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x08, 0x00,
    0x00, 0x00, 0x1c, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x0f, 0x00, 0xf0, 0x00, 0x00, 0x0f, 0x00, 0xf0,
];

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

/// The four rows of the picture, as paper (true) and ink (false), which is what
/// the file's bytes hold once its own tag is honoured.
const ROWS: [&str; 4] = [
    "....############",
    "####....########",
    "########....####",
    "############....",
];

#[test]
fn a_one_bit_file_that_stores_its_bits_reversed_reads_the_way_its_tag_says() {
    assert_eq!(FILE.len(), 154, "the fixture is the file this test was written against");
    assert_eq!(tag(FILE, 256), 16, "columns");
    assert_eq!(tag(FILE, 257), 4, "rows");
    assert_eq!(tag(FILE, 258), 1, "bits per sample");
    assert_eq!(tag(FILE, 259), 1, "no compression, so only the tag decides the bit order");
    assert_eq!(tag(FILE, 266), 2, "fill order: bits are stored low-to-high in each byte");
    assert_eq!(tag(FILE, 273), 146, "the one strip starts here");
    assert_eq!(tag(FILE, 279), 8, "two bytes a row for four rows");
    assert_eq!(
        &FILE[146..154],
        &[0x0f, 0x00, 0xf0, 0x00, 0x00, 0x0f, 0x00, 0xf0],
        "the strip holds the four rows the file was written with"
    );

    let pix = fileconv::tiff_read::decode(FILE).expect("a valid one-bit tiff decodes");
    assert_eq!(pix.dimensions(), (16, 4), "the picture is the size the header says");
    let raw = pix.to_rgba8();
    let bytes = raw.as_raw();
    for (y, want) in ROWS.iter().enumerate() {
        let got: String = (0..16)
            .map(|x| if bytes[(y * 16 + x) * 4] == 255 { '.' } else { '#' })
            .collect();
        assert_eq!(&got, want, "row {y} of the picture");
    }
}
