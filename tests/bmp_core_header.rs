//! A bitmap with the twelve-byte header that OS/2 1.x wrote, built here
//! because the image tool in this sandbox still writes one and nothing in this
//! tree does: the header's width and height are sixteen bits each and sit at
//! different offsets from the ones in the forty-byte header every other bitmap
//! carries. A reader that assumes the longer header reads the plane count and
//! the bit depth as the picture's size.

use fileconv::pix::Pix;

const W: u32 = 40;
const H: u32 = 24;

fn colour(x: u32, y: u32) -> [u8; 3] {
    [(x * 5) as u8, (y * 7) as u8, 200]
}

fn core_header_bmp() -> Vec<u8> {
    let row = ((W * 3 + 3) / 4) * 4;
    let data_at = 14 + 12;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((data_at + row * H) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data_at as u32).to_le_bytes());
    out.extend_from_slice(&12u32.to_le_bytes());
    out.extend_from_slice(&(W as u16).to_le_bytes());
    out.extend_from_slice(&(H as u16).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    assert_eq!(out.len(), data_at as usize, "the header is not twelve bytes long");
    for y in (0..H).rev() {
        let mut line: Vec<u8> = Vec::with_capacity(row as usize);
        for x in 0..W {
            let [r, g, b] = colour(x, y);
            line.extend_from_slice(&[b, g, r]);
        }
        while line.len() < row as usize {
            line.push(0);
        }
        out.extend_from_slice(&line);
    }
    out
}

/// The size in the header is the first thing every caller asks for, before it
/// will decode anything, so reading it from the wrong offsets turns a valid
/// file into one that claims a picture of fifteen million pixels.
#[test]
fn a_bitmap_with_a_twelve_byte_header_reports_the_size_it_holds() {
    let file = core_header_bmp();
    assert_eq!(
        fileconv::bmp_read::dimensions(&file),
        Some((W, H)),
        "the header's own width and height were not read from the twelve-byte layout"
    );
}

#[test]
fn a_bitmap_with_a_twelve_byte_header_decodes_to_its_pixels() {
    let file = core_header_bmp();
    let pix: Pix = fileconv::bmp_read::decode(&file).expect("a core-header bitmap decodes");
    assert_eq!(pix.dimensions(), (W, H), "the picture is not the size the header says");
    let rgb = pix.to_rgba8();
    let mut differ = 0usize;
    for y in 0..H {
        for x in 0..W {
            let want = colour(x, y);
            let got = rgb.get_pixel(x, y);
            if got[0] != want[0] || got[1] != want[1] || got[2] != want[2] {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} pixels are not the ones the file holds", W * H);
}
