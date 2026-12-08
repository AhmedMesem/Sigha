//! A tiff whose colour samples live in separate planes, built here because
//! nothing else in the tree writes that layout: the crate's own writer writes
//! chunky files, so PlanarConfiguration 2 is reached by no other test.
//!
//! The control comes first. The hand-built file is checked against its own
//! offset table before the reader is asked for pixels, so a builder that wrote
//! the strips in the wrong place cannot be mistaken for a reader defect.

use fileconv::pix::Pix;

const W: u32 = 4;
const H: u32 = 3;
const SAMPLES: usize = 3;

/// The value of sample `s` at a pixel, which is what the file holds and what
/// the decoded picture must come back as.
fn sample(s: usize, x: u32, y: u32) -> u8 {
    (s as u32 * 50 + y * 10 + x) as u8
}

fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
    let mut e = Vec::with_capacity(12);
    e.extend_from_slice(&tag.to_le_bytes());
    e.extend_from_slice(&kind.to_le_bytes());
    e.extend_from_slice(&count.to_le_bytes());
    e.extend_from_slice(&value.to_le_bytes());
    e
}

/// A 4x3 eight-bit RGB tiff with one strip per plane, little endian.
fn planar_rgb_tiff() -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    let tags = 11usize;
    let ifd = 8usize;
    let after_ifd = ifd + 2 + tags * 12 + 4;
    let bits_at = after_ifd;
    let offsets_at = bits_at + 6;
    let counts_at = offsets_at + 4 * SAMPLES;
    let data_at = counts_at + 4 * SAMPLES;
    let plane_bytes = (W * H) as usize;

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
    out.extend_from_slice(&entry(273, LONG, 3, offsets_at as u32));
    out.extend_from_slice(&entry(277, SHORT, 1, SAMPLES as u32));
    out.extend_from_slice(&entry(278, LONG, 1, H));
    out.extend_from_slice(&entry(279, LONG, 3, counts_at as u32));
    out.extend_from_slice(&entry(284, SHORT, 1, 2));
    out.extend_from_slice(&entry(339, SHORT, 1, 1));
    out.extend_from_slice(&0u32.to_le_bytes());

    assert_eq!(out.len(), bits_at, "the bits array is not where the tag says");
    for _ in 0..SAMPLES {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    assert_eq!(out.len(), offsets_at, "the strip offsets are not where the tag says");
    for p in 0..SAMPLES {
        out.extend_from_slice(&((data_at + p * plane_bytes) as u32).to_le_bytes());
    }
    assert_eq!(out.len(), counts_at, "the strip counts are not where the tag says");
    for _ in 0..SAMPLES {
        out.extend_from_slice(&(plane_bytes as u32).to_le_bytes());
    }
    assert_eq!(out.len(), data_at, "the strips do not start where the offsets say");
    for p in 0..SAMPLES {
        for y in 0..H {
            for x in 0..W {
                out.push(sample(p, x, y));
            }
        }
    }
    out
}

#[test]
fn a_tiff_with_one_strip_per_plane_reads_as_the_samples_it_holds() {
    let file = planar_rgb_tiff();
    let pix = fileconv::tiff_read::decode(&file).expect("a planar rgb tiff reads");
    assert_eq!(pix.dimensions(), (W, H), "the picture is the size the header says");
    let got = pix.to_rgba8();
    let mut differ = 0usize;
    for y in 0..H {
        for x in 0..W {
            let want = [sample(0, x, y), sample(1, x, y), sample(2, x, y), 255];
            let at = ((y * W + x) * 4) as usize;
            let have = &got.as_raw()[at..at + 4];
            if have != want {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} pixels are not the samples the file holds", W * H);
}

/// The same layout at four bits per sample: three planes, each holding the
/// picture's samples packed two to a byte. The reader moves whole bytes
/// between planes, which cannot express that, so it must say so rather than
/// hand back a picture made of half-samples.
fn planar_packed_tiff() -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    let tags = 11usize;
    let ifd = 8usize;
    let after_ifd = ifd + 2 + tags * 12 + 4;
    let bits_at = after_ifd;
    let offsets_at = bits_at + 6;
    let counts_at = offsets_at + 4 * SAMPLES;
    let data_at = counts_at + 4 * SAMPLES;
    let plane_bytes = ((W * 4) as usize).div_ceil(8) * H as usize;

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
    out.extend_from_slice(&entry(273, LONG, 3, offsets_at as u32));
    out.extend_from_slice(&entry(277, SHORT, 1, SAMPLES as u32));
    out.extend_from_slice(&entry(278, LONG, 1, H));
    out.extend_from_slice(&entry(279, LONG, 3, counts_at as u32));
    out.extend_from_slice(&entry(284, SHORT, 1, 2));
    out.extend_from_slice(&entry(339, SHORT, 1, 1));
    out.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..SAMPLES {
        out.extend_from_slice(&4u16.to_le_bytes());
    }
    for p in 0..SAMPLES {
        out.extend_from_slice(&((data_at + p * plane_bytes) as u32).to_le_bytes());
    }
    for _ in 0..SAMPLES {
        out.extend_from_slice(&(plane_bytes as u32).to_le_bytes());
    }
    for p in 0..SAMPLES {
        for y in 0..H {
            for x in (0..W).step_by(2) {
                let hi = ((p as u32 + x + y) & 0xf) as u8;
                let lo = ((p as u32 + x + 1 + y) & 0xf) as u8;
                out.push((hi << 4) | lo);
            }
        }
    }
    out
}

/// Packed samples in separate planes is a layout this reader cannot unpack, so
/// it says so. Before it was refused, it returned a picture built out of bytes
/// that hold two samples each, which is not a wrong pixel here and there but a
/// wrong picture everywhere.
#[test]
fn a_packed_tiff_with_separate_planes_is_refused_rather_than_decoded_wrong() {
    let file = planar_packed_tiff();
    let got = fileconv::tiff_read::decode(&file);
    let msg = match got {
        Ok(pix) => panic!(
            "a four-bit three-plane file decoded to a {} by {} picture instead of being refused",
            pix.width(),
            pix.height()
        ),
        Err(e) => e,
    };
    assert!(
        msg.contains("separate planes") && msg.contains("4 bits"),
        "the refusal does not say what it cannot do: {msg}"
    );
}

/// The same separate-plane layout in tiles: three planes, one 16x16 tile each,
/// which is the shape a tiled scan of colour samples in separate planes has.
fn planar_tiled_tiff() -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    const SIDE: u32 = 16;
    let tags = 12usize;
    let ifd = 8usize;
    let after_ifd = ifd + 2 + tags * 12 + 4;
    let bits_at = after_ifd;
    let offsets_at = bits_at + 6;
    let counts_at = offsets_at + 4 * SAMPLES;
    let data_at = counts_at + 4 * SAMPLES;
    let tile_bytes = (SIDE * SIDE) as usize;

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd as u32).to_le_bytes());
    out.extend_from_slice(&(tags as u16).to_le_bytes());
    out.extend_from_slice(&entry(256, LONG, 1, SIDE));
    out.extend_from_slice(&entry(257, LONG, 1, SIDE));
    out.extend_from_slice(&entry(258, SHORT, 3, bits_at as u32));
    out.extend_from_slice(&entry(259, SHORT, 1, 1));
    out.extend_from_slice(&entry(262, SHORT, 1, 2));
    out.extend_from_slice(&entry(277, SHORT, 1, SAMPLES as u32));
    out.extend_from_slice(&entry(284, SHORT, 1, 2));
    out.extend_from_slice(&entry(322, LONG, 1, SIDE));
    out.extend_from_slice(&entry(323, LONG, 1, SIDE));
    out.extend_from_slice(&entry(324, LONG, 3, offsets_at as u32));
    out.extend_from_slice(&entry(325, LONG, 3, counts_at as u32));
    out.extend_from_slice(&entry(339, SHORT, 1, 1));
    out.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(out.len(), bits_at, "the bits array is not where the tag says");
    for _ in 0..SAMPLES {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    assert_eq!(out.len(), offsets_at, "the tile offsets are not where the tag says");
    for p in 0..SAMPLES {
        out.extend_from_slice(&((data_at + p * tile_bytes) as u32).to_le_bytes());
    }
    assert_eq!(out.len(), counts_at, "the tile counts are not where the tag says");
    for _ in 0..SAMPLES {
        out.extend_from_slice(&(tile_bytes as u32).to_le_bytes());
    }
    assert_eq!(out.len(), data_at, "the tiles do not start where the offsets say");
    for p in 0..SAMPLES {
        for y in 0..SIDE {
            for x in 0..SIDE {
                out.push(((p as u32 * 60 + y * 3 + x) & 0xff) as u8);
            }
        }
    }
    out
}

/// Tiled separate planes is the other layout the stitch cannot walk: it reads
/// the chunk list as one plane's worth of tiles and treats each tile as
/// chunky, so the first plane's bytes become the whole picture and the other
/// two planes are never read. It has to say so.
#[test]
fn a_tiled_tiff_with_separate_planes_is_refused_rather_than_decoded_wrong() {
    let file = planar_tiled_tiff();
    let got = fileconv::tiff_read::decode(&file);
    let msg = match got {
        Ok(pix) => panic!(
            "a tiled three-plane file decoded to a {} by {} picture instead of being refused",
            pix.width(),
            pix.height()
        ),
        Err(e) => e,
    };
    assert!(
        msg.contains("separate planes"),
        "the refusal does not say what it cannot do: {msg}"
    );
}
