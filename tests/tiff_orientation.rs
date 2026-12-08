//! The orientation tag, and the turn the conversion applies for it. Nothing in
//! the tree covered this, so a regression would have been silent and would have
//! looked exactly like a picture that comes out sideways.
//!
//! The expected turn is written out here rather than taken from the reader: a
//! test that asks the same code what it meant to do cannot fail.

use fileconv::pix::Pix;

const W: u32 = 3;
const H: u32 = 2;

/// A colour that is different for every pixel, so a turn in the wrong
/// direction is a different picture and not just a different arrangement.
fn colour(x: u32, y: u32) -> [u8; 4] {
    [10 + x as u8 * 40, 20 + y as u8 * 60, 30 + (x * 10 + y) as u8 * 5, 255]
}

/// A three by two tiff, one strip, with the orientation tag set to `o`.
fn tiff_with_orientation(o: u16) -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    let tags = 11usize;
    let ifd = 8usize;
    let after_ifd = ifd + 2 + tags * 12 + 4;
    let bits_at = after_ifd;
    let strip_at = bits_at + 6;
    let data_at = strip_at + 3 * 2 * 3;

    let entry = |tag: u16, kind: u16, count: u32, value: u32| -> Vec<u8> {
        let mut e = Vec::new();
        e.extend_from_slice(&tag.to_le_bytes());
        e.extend_from_slice(&kind.to_le_bytes());
        e.extend_from_slice(&count.to_le_bytes());
        e.extend_from_slice(&value.to_le_bytes());
        e
    };

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd as u32).to_le_bytes());
    out.extend_from_slice(&(tags as u16).to_le_bytes());
    out.extend_from_slice(&entry(256, LONG, 1, W));
    out.extend_from_slice(&entry(257, LONG, 1, H));
    out.extend_from_slice(&entry(258, SHORT, 3, bits_at as u32));
    out.extend_from_slice(&entry(259, SHORT, 1, 1));
    out.extend_from_slice(&entry(262, SHORT, 1, 2));
    out.extend_from_slice(&entry(273, LONG, 1, strip_at as u32));
    out.extend_from_slice(&entry(274, SHORT, 1, o as u32));
    out.extend_from_slice(&entry(277, SHORT, 1, 3));
    out.extend_from_slice(&entry(278, LONG, 1, H));
    out.extend_from_slice(&entry(279, LONG, 1, W * H * 3));
    out.extend_from_slice(&entry(339, SHORT, 1, 1));
    out.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(out.len(), bits_at, "the bits array is not where the tag says");
    for _ in 0..3 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    assert_eq!(out.len(), strip_at, "the strip is not where the tag says");
    for y in 0..H {
        for x in 0..W {
            let c = colour(x, y);
            out.extend_from_slice(&[c[0], c[1], c[2]]);
        }
    }
    assert_eq!(out.len(), data_at, "the strip is not the length the tag says");
    out
}

/// Where a source pixel ends up after the turn the tag asks for, written out
/// from the eight cases the format defines.
fn turned(o: u8) -> (u32, u32, Vec<[u8; 4]>) {
    let (nw, nh) = if o >= 5 { (H, W) } else { (W, H) };
    let mut out = vec![[0u8; 4]; (nw * nh) as usize];
    for y in 0..H {
        for x in 0..W {
            let (dx, dy) = match o {
                1 => (x, y),
                2 => (W - 1 - x, y),
                3 => (W - 1 - x, H - 1 - y),
                4 => (x, H - 1 - y),
                5 => (y, x),
                6 => (H - 1 - y, x),
                7 => (H - 1 - y, W - 1 - x),
                8 => (y, W - 1 - x),
                other => panic!("no such orientation {other}"),
            };
            out[(dy * nw + dx) as usize] = colour(x, y);
        }
    }
    (nw, nh, out)
}

#[test]
fn every_orientation_value_turns_the_picture_the_way_the_format_says() {
    for o in 1..=8u8 {
        let file = tiff_with_orientation(o as u16);
        let tag = fileconv::imgconv::exif_orientation(&file);
        assert_eq!(tag, Some(o), "the tag reader did not find orientation {o}");
        let pix: Pix = fileconv::tiff_read::decode(&file).expect("the file decodes");
        let oriented = pix.orient(o);
        let (nw, nh, want) = turned(o);
        assert_eq!(oriented.dimensions(), (nw, nh), "orientation {o} is the wrong size");
        let got = oriented.to_rgba8();
        let mut differ = 0usize;
        for y in 0..nh {
            for x in 0..nw {
                if got.get_pixel(x, y) != want[(y * nw + x) as usize] {
                    differ += 1;
                }
            }
        }
        assert_eq!(differ, 0, "orientation {o}: {differ} of {} pixels are in the wrong place", nw * nh);
    }
}

/// The control the first test cannot be without. Value one asks for no turn at
/// all, so a turn that did nothing would still satisfy it; and a mirror keeps
/// the picture's size and only moves its contents, so a check on sizes alone
/// cannot see a missing mirror. This fails if the turn is dropped entirely, and
/// it fails separately if the mirroring is dropped while the rotation stays,
/// because each mirrored value is compared against the rotation that would be
/// left.
#[test]
fn the_turn_changes_the_picture_and_the_mirrored_values_are_not_plain_rotations() {
    let file = tiff_with_orientation(1);
    let pix: Pix = fileconv::tiff_read::decode(&file).expect("the file decodes");
    let straight = pix.to_rgba8().as_raw().to_vec();
    for o in 2..=8u8 {
        let moved = pix.orient(o).to_rgba8().as_raw().to_vec();
        assert_ne!(moved, straight, "orientation {o} left the picture exactly as it was");
    }
    for (mirrored, rotation) in [(2u8, 1u8), (4, 1), (5, 6), (7, 8)] {
        let a = pix.orient(mirrored);
        let b = pix.orient(rotation);
        assert_eq!(
            a.dimensions(),
            b.dimensions(),
            "orientation {mirrored} and {rotation} are not the same shape, so this pair proves nothing"
        );
        assert_ne!(
            a.to_rgba8().as_raw(),
            b.to_rgba8().as_raw(),
            "orientation {mirrored} drew the same picture as the rotation {rotation}, so the mirror is missing"
        );
    }
}
