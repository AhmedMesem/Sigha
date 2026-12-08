//! A tiled tiff, built here because the crate's writer has no tile path, so
//! the tiled branch of the reader is reached by nothing else in the tree.
//! The control comes first: the hand-built file must read back as the same
//! pixels it was built from, otherwise the fixture is measuring the builder.
//! Then the same file is cut and changed, and none of that may panic.

use fileconv::pix::{Pix, Rgba8};
use std::panic::{self, AssertUnwindSafe};

const SIDE: u32 = 32;
const TILE: u32 = 16;
/// A picture whose edge does not fall on a tile boundary, which is the usual
/// case for a scan: the last tile of each row and column is only partly inside
/// the picture and the rest of it is padding.
const ODD: u32 = 30;

fn pixels_of(side: u32) -> Vec<u8> {
    Pix::Rgba8(Rgba8::from_fn(side, side, |x, y| {
        [
            (x * 7) as u8,
            (y * 5) as u8,
            ((x + y) * 3) as u8,
            if (x + y) % 5 == 0 { 200 } else { 255 },
        ]
    }))
    .to_rgba8()
    .as_raw()
    .to_vec()
}

fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
    let mut e = Vec::with_capacity(12);
    e.extend_from_slice(&tag.to_le_bytes());
    e.extend_from_slice(&kind.to_le_bytes());
    e.extend_from_slice(&count.to_le_bytes());
    e.extend_from_slice(&value.to_le_bytes());
    e
}

/// A tiled tiff of the given size, in 16x16 tiles, little endian, RGBA, with
/// the edge tiles padded to a whole tile on disk. `compress` decides whether
/// each tile goes down as raw bytes or through the deflate encoder, which is
/// what a real tiled scan carries.
fn tiled_tiff_of(side: u32, compress: bool) -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    let tags: usize = 12;
    let ifd = 8usize;
    let after_ifd = ifd + 2 + tags * 12 + 4;
    let bits_at = after_ifd;

    let src = pixels_of(side);
    let across = side.div_ceil(TILE);
    let tiles_total = (across * across) as usize;
    let offsets_at = bits_at + 8;
    let counts_at = offsets_at + 4 * tiles_total;
    let tiles_at = counts_at + 4 * tiles_total;

    let mut tiles: Vec<Vec<u8>> = Vec::with_capacity(tiles_total);
    for ty in 0..across {
        for tx in 0..across {
            let mut tile: Vec<u8> = Vec::with_capacity((TILE * TILE * 4) as usize);
            for y in 0..TILE {
                for x in 0..TILE {
                    let sx = tx * TILE + x;
                    let sy = ty * TILE + y;
                    if sx < side && sy < side {
                        let at = ((sy * side + sx) * 4) as usize;
                        tile.extend_from_slice(&src[at..at + 4]);
                    } else {
                        // Edge padding: a tile is always a whole tile on disk.
                        tile.extend_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
            if compress {
                tile = sigha_base::deflate::zlib::compress(&tile);
            }
            tiles.push(tile);
        }
    }

    let mut offsets: Vec<u32> = Vec::with_capacity(tiles_total);
    let mut counts: Vec<u32> = Vec::with_capacity(tiles_total);
    let mut at = tiles_at;
    for tile in &tiles {
        offsets.push(at as u32);
        counts.push(tile.len() as u32);
        at += tile.len();
    }

    let mut out: Vec<u8> = Vec::with_capacity(at);
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd as u32).to_le_bytes());
    out.extend_from_slice(&(tags as u16).to_le_bytes());
    out.extend(entry(256, SHORT, 1, side));
    out.extend(entry(257, SHORT, 1, side));
    out.extend(entry(258, SHORT, 4, bits_at as u32));
    out.extend(entry(259, SHORT, 1, if compress { 8 } else { 1 }));
    out.extend(entry(262, SHORT, 1, 2));
    out.extend(entry(277, SHORT, 1, 4));
    out.extend(entry(284, SHORT, 1, 1));
    out.extend(entry(322, SHORT, 1, TILE));
    out.extend(entry(323, SHORT, 1, TILE));
    out.extend(entry(324, LONG, tiles_total as u32, offsets_at as u32));
    out.extend(entry(325, LONG, tiles_total as u32, counts_at as u32));
    // Without this the fourth sample is undefined and a reader that assumes
    // three colour samples is right to: the control caught exactly that.
    out.extend(entry(338, SHORT, 1, 2));
    out.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..4 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    for o in &offsets {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for c in &counts {
        out.extend_from_slice(&c.to_le_bytes());
    }
    for tile in &tiles {
        out.extend_from_slice(tile);
    }
    out
}

#[test]
fn a_tiled_tiff_reads_as_the_pixels_it_was_built_from() {
    let good = tiled_tiff_of(SIDE, false);
    let want = pixels_of(SIDE);
    let pix = fileconv::imgconv::decode_bytes("tiled", &good).expect("the tiled file reads");
    assert_eq!(pix.dimensions(), (SIDE, SIDE), "the tiled file reads at the wrong size");
    let got = pix.to_rgba8();
    let got = got.as_raw();
    let differ = want.iter().zip(got.iter()).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} of {} bytes differ from what was built", want.len());

}

#[test]
fn a_damaged_tiled_tiff_never_panics() {
    let good = tiled_tiff_of(SIDE, false);
    let mut reads = 0usize;
    let mut panics = Vec::new();
    for len in 0..=good.len() {
        reads += 1;
        if panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = fileconv::imgconv::decode_bytes("tiled", &good[..len]);
        }))
        .is_err()
        {
            panics.push(format!("cut to {len}"));
        }
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut changed = 0usize;
    for _ in 0..512 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let at = (seed % good.len() as u64) as usize;
        for v in [0x00u8, good[at] ^ 0xff] {
            let mut bad = good.clone();
            bad[at] = v;
            changed += 1;
            if panic::catch_unwind(AssertUnwindSafe(|| {
                let _ = fileconv::imgconv::decode_bytes("tiled", &bad);
            }))
            .is_err()
            {
                panics.push(format!("byte {at} set to {v:02x}"));
            }
        }
    }
    eprintln!("tiled: {} bytes, {reads} lengths, {changed} changed bytes, {} panics", good.len(), panics.len());
    for p in panics.iter().take(10) {
        eprintln!("  PANIC {p}");
    }
    assert!(panics.is_empty(), "{} panics over {reads} truncated and {changed} changed tiled files", panics.len());
}

#[test]
fn a_tiled_tiff_whose_edge_falls_inside_a_tile_reads() {
    let good = tiled_tiff_of(ODD, false);
    let want = pixels_of(ODD);
    let pix = fileconv::imgconv::decode_bytes("tiled", &good).expect("the uneven tiled file reads");
    assert_eq!(pix.dimensions(), (ODD, ODD), "the uneven tiled file reads at the wrong size");
    let got = pix.to_rgba8();
    let differ = want
        .iter()
        .zip(got.as_raw().iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        differ,
        0,
        "{differ} of {} bytes differ on a picture whose edge falls inside a tile",
        want.len()
    );
}

#[test]
fn a_tiled_tiff_with_deflated_tiles_reads_as_the_pixels_it_was_built_from() {
    let good = tiled_tiff_of(SIDE, true);
    let want = pixels_of(SIDE);

    // The builder's own arithmetic first, because a compressed file has a
    // different length per tile and a wrong offset table would fail the pixel
    // comparison for a reason that is not the reader's.
    let le = |at: usize| {
        u32::from_le_bytes([good[at], good[at + 1], good[at + 2], good[at + 3]]) as usize
    };
    let ifd = le(4);
    let entries = u16::from_le_bytes([good[ifd], good[ifd + 1]]) as usize;
    let mut offsets_at = 0usize;
    let mut counts_at = 0usize;
    for i in 0..entries {
        let at = ifd + 2 + i * 12;
        let tag = u16::from_le_bytes([good[at], good[at + 1]]);
        match tag {
            324 => offsets_at = le(at + 8),
            325 => counts_at = le(at + 8),
            _ => {}
        }
    }
    assert!(offsets_at > 0 && counts_at > 0, "the file has no tile table");
    let mut end = 0usize;
    for i in 0..4 {
        let off = le(offsets_at + i * 4);
        let len = le(counts_at + i * 4);
        assert!(len > 0, "tile {i} claims no bytes");
        if i > 0 {
            assert_eq!(off, end, "tile {i} does not start where the last one ended");
        }
        assert!(off + len <= good.len(), "tile {i} runs past the end of the file");
        end = off + len;
    }
    assert_eq!(end, good.len(), "the tiles do not reach the end of the file");
    assert!(
        good.len() < (SIDE * SIDE * 4) as usize,
        "the deflated file is not smaller than the raw one"
    );

    let pix = fileconv::imgconv::decode_bytes("tiled", &good).expect("the deflated tiled file reads");
    assert_eq!(pix.dimensions(), (SIDE, SIDE), "the deflated tiled file reads at the wrong size");
    let got = pix.to_rgba8();
    let differ = want.iter().zip(got.as_raw().iter()).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} of {} bytes differ with deflated tiles", want.len());
}
