//! Pins what the tiff reader returns, so a change to how it reads bytes
//! cannot change what it returns without this test saying so.
//!
//! A fixed set of tiffs (the crate's own writer, a tiled one, a big-endian one
//! with inline values) is read whole, cut at every length, and changed at
//! seeded bytes. Every outcome (pixels, size, notes, or the refusal text) goes
//! into one hash, along with `dimensions` and `page_count`. The constant below
//! was taken from the reader before its byte reads moved to the shared reader.

//! Where the files come from: `grey(true)`, `grey(false)` and `tiled` are hand-built in this
//! file from the TIFF 6.0 format description, not taken from a real encoder, and nothing
//! else in the tree is a TIFF. The little-endian and big-endian arms of `header` are both
//! read here, and the two byte orders must give the same pixels. A hand-built fixture is
//! only as good as the reading of the spec behind it: a mistake made when building one is a
//! mistake the reader would agree with. Real files from other writers are still missing.

use fileconv::pix::{L8, Pix, Rgb8, Rgba8};
use fileconv::tiff_read;

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

thread_local! {
    /// Every refusal this run produced, in order. The hash is the pin; this is
    /// the evidence behind it, printed for both platforms so a pin that moves on
    /// one of them can be read rather than guessed at.
    static REFUSALS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn outcome(h: &mut u64, data: &[u8]) {
    match tiff_read::decode_with_notes(data) {
        Ok((pix, notes)) => {
            fnv(h, b"ok");
            let (w, hh) = pix.dimensions();
            fnv(h, &w.to_le_bytes());
            fnv(h, &hh.to_le_bytes());
            fnv(h, pix.to_rgba8().as_raw());
            fnv(h, format!("{notes:?}").as_bytes());
        }
        Err(e) => {
            REFUSALS.with(|r| r.borrow_mut().push(e.clone()));
            fnv(h, b"err");
            fnv(h, e.as_bytes());
        }
    }
    fnv(h, format!("{:?}", tiff_read::dimensions(data)).as_bytes());
    fnv(h, &tiff_read::page_count(data).to_le_bytes());
}

fn entry(le: bool, tag: u16, kind: u16, count: u32, value: u32, short_inline: bool) -> Vec<u8> {
    let mut e = Vec::with_capacity(12);
    let p16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let p32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    e.extend_from_slice(&p16(tag));
    e.extend_from_slice(&p16(kind));
    e.extend_from_slice(&p32(count));
    if short_inline {
        e.extend_from_slice(&p16(value as u16));
        e.extend_from_slice(&[0, 0]);
    } else {
        e.extend_from_slice(&p32(value));
    }
    e
}

/// A 3x2 grey 8-bit tiff in either byte order, one strip, values held inline.
fn grey(le: bool) -> Vec<u8> {
    let tags = 9u16;
    let ifd = 8usize;
    let data_at = ifd + 2 + tags as usize * 12 + 4;
    let mut out = Vec::new();
    out.extend_from_slice(if le { b"II" } else { b"MM" });
    out.extend_from_slice(&if le { 42u16.to_le_bytes() } else { 42u16.to_be_bytes() });
    out.extend_from_slice(&if le { (ifd as u32).to_le_bytes() } else { (ifd as u32).to_be_bytes() });
    out.extend_from_slice(&if le { tags.to_le_bytes() } else { tags.to_be_bytes() });
    out.extend(entry(le, 256, 3, 1, 3, true));
    out.extend(entry(le, 257, 3, 1, 2, true));
    out.extend(entry(le, 258, 3, 1, 8, true));
    out.extend(entry(le, 259, 3, 1, 1, true));
    out.extend(entry(le, 262, 3, 1, 1, true));
    out.extend(entry(le, 273, 4, 1, data_at as u32, false));
    out.extend(entry(le, 277, 3, 1, 1, true));
    out.extend(entry(le, 278, 3, 1, 2, true));
    out.extend(entry(le, 279, 4, 1, 6, false));
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&[10, 20, 30, 40, 50, 60]);
    out
}

fn tiled(side: u32, compress: bool) -> Vec<u8> {
    const TILE: u32 = 16;
    let tags: usize = 12;
    let ifd = 8usize;
    let bits_at = ifd + 2 + tags * 12 + 4;
    let src = Pix::Rgba8(Rgba8::from_fn(side, side, |x, y| {
        [(x * 7) as u8, (y * 5) as u8, ((x + y) * 3) as u8, 255]
    }))
    .to_rgba8()
    .as_raw()
    .to_vec();
    let across = side.div_ceil(TILE);
    let total = (across * across) as usize;
    let offsets_at = bits_at + 8;
    let counts_at = offsets_at + 4 * total;
    let tiles_at = counts_at + 4 * total;
    let mut tiles: Vec<Vec<u8>> = Vec::new();
    for ty in 0..across {
        for tx in 0..across {
            let mut t: Vec<u8> = Vec::new();
            for y in 0..TILE {
                for x in 0..TILE {
                    let (sx, sy) = (tx * TILE + x, ty * TILE + y);
                    if sx < side && sy < side {
                        let at = ((sy * side + sx) * 4) as usize;
                        t.extend_from_slice(src.get(at..at + 4).unwrap_or(&[0, 0, 0, 0]));
                    } else {
                        t.extend_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
            if compress {
                t = sigha_base::deflate::zlib::compress(&t);
            }
            tiles.push(t);
        }
    }
    let mut offs = Vec::new();
    let mut cnts = Vec::new();
    let mut at = tiles_at;
    for t in &tiles {
        offs.push(at as u32);
        cnts.push(t.len() as u32);
        at += t.len();
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd as u32).to_le_bytes());
    out.extend_from_slice(&(tags as u16).to_le_bytes());
    for (tag, kind, count, v) in [
        (256u16, 3u16, 1u32, side),
        (257, 3, 1, side),
        (258, 3, 4, bits_at as u32),
        (259, 3, 1, if compress { 8 } else { 1 }),
        (262, 3, 1, 2),
        (277, 3, 1, 4),
        (284, 3, 1, 1),
        (322, 3, 1, TILE),
        (323, 3, 1, TILE),
        (324, 4, total as u32, offsets_at as u32),
        (325, 4, total as u32, counts_at as u32),
        (338, 3, 1, 2),
    ] {
        out.extend(entry(true, tag, kind, count, v, kind == 3 && count == 1));
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..4 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    for o in &offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for c in &cnts {
        out.extend_from_slice(&c.to_le_bytes());
    }
    for t in &tiles {
        out.extend_from_slice(t);
    }
    out
}

fn corpus() -> Vec<Vec<u8>> {
    let rgba = Pix::Rgba8(Rgba8::from_fn(9, 7, |x, y| [(x * 20) as u8, (y * 30) as u8, (x * y) as u8, 255]));
    let rgb = Pix::Rgb8(Rgb8::from_fn(5, 5, |x, y| [(x * 40) as u8, (y * 40) as u8, 7]));
    let l8 = Pix::L8(L8::from_fn(6, 4, |x, y| [(x * 30 + y * 5) as u8]));
    vec![
        fileconv::tiff_write::encode(&rgba),
        fileconv::tiff_write::encode(&rgb),
        fileconv::tiff_write::encode(&l8),
        grey(true),
        grey(false),
        tiled(32, false),
        tiled(30, true),
    ]
}

/// The pin over one corpus entry: the whole file, every cut, and seeded byte changes, all
/// hashed in order. `n` is the entry's index in `corpus()`, which seeds the mutations, so
/// an entry has to keep its index or its hash moves.
///
/// One test per entry, not one test over the list. As a list this was a single 5.3 s test
/// (one core, this box, `cargo nextest run -p sigha -E 'binary(/tiff_corpus_pin/)'`), and a
/// single test is a floor no sharded runner can go under: the shard holding it cannot finish
/// before it does, and the suite's shards average about 1.6 s each. Split, the same work is
/// one test per entry and the floor is the largest entry instead of the sum of all of them.
fn pin_of(n: usize, good: &[u8]) -> (u64, usize, usize) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut reads = 0usize;
    let mut panics = 0usize;
    outcome(&mut h, good);
    reads += 1;
    for len in (0..good.len()).step_by(if good.len() > 400 { 9 } else { 1 }) {
        outcome(&mut h, good.get(..len).unwrap_or(&[]));
        reads += 1;
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64 ^ (n as u64);
    for _ in 0..60 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let at = (seed % good.len() as u64) as usize;
        for v in [0x00u8, 0xff, 0x7f] {
            let mut bad = good.to_vec();
            if let Some(b) = bad.get_mut(at) {
                *b = v;
            }
            match std::panic::catch_unwind(|| {
                let mut hh = 0u64;
                outcome(&mut hh, &bad);
                hh
            }) {
                Ok(x) => fnv(&mut h, &x.to_le_bytes()),
                Err(_) => {
                    panics += 1;
                    fnv(&mut h, b"panic")
                }
            }
            reads += 1;
        }
    }
    (h, reads, panics)
}

/// The hash is printed before it is compared: the printed line is how the number in this
/// file is re-recorded when a change to the reader is meant to move it.
fn assert_pin(name: &str, n: usize, want: u64) {
    let mut all = corpus();
    assert!(n < all.len(), "{name}: the corpus has no entry {n}");
    let good = all.remove(n);
    REFUSALS.with(|r| r.borrow_mut().clear());
    let (got, reads, panics) = pin_of(n, &good);
    eprintln!("PIN {name} {got:016x}, {reads} reads, {panics} panics");
    // Printed on every platform and every run, not only on a mismatch: the
    // comparison between two platforms is only possible if both wrote down what
    // refused the file, and the sentence names the check that did it.
    REFUSALS.with(|r| {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for t in r.borrow().iter() {
            *counts.entry(t.clone()).or_default() += 1;
        }
        eprintln!("REFUSALS {name}: {} distinct", counts.len());
        for (text, n) in counts.iter() {
            eprintln!("  {n}x {text}");
        }
    });
    assert_eq!(panics, 0, "{name}: a changed or cut tiff panicked");
    assert_eq!(got, want, "{name}: {reads} reads");
}

#[test]
fn the_written_rgba_tiff_reads_to_its_pin() {
    assert_pin("written rgba", 0, PINNED[0]);
}

#[test]
fn the_written_rgb_tiff_reads_to_its_pin() {
    assert_pin("written rgb", 1, PINNED[1]);
}

#[test]
fn the_written_l8_tiff_reads_to_its_pin() {
    assert_pin("written l8", 2, PINNED[2]);
}

#[test]
fn the_little_endian_grey_tiff_reads_to_its_pin() {
    assert_pin("grey little-endian", 3, PINNED[3]);
}

#[test]
fn the_big_endian_grey_tiff_reads_to_its_pin() {
    assert_pin("grey big-endian", 4, PINNED[4]);
}

#[test]
fn the_raw_tiled_tiff_reads_to_its_pin() {
    assert_pin("tiled raw", 5, PINNED[5]);
}

#[test]
fn the_deflated_tiled_tiff_reads_to_its_pin() {
    assert_pin("tiled deflated", 6, PINNED[6]);
}

#[test]
fn a_big_endian_tiff_with_inline_values_reads_to_the_pixels_it_holds() {
    // The same picture in both byte orders must read as the same six pixels.
    // Before the inline-value fix the big-endian one was refused as empty.
    let want: Vec<u8> = [10u8, 20, 30, 40, 50, 60].iter().flat_map(|g| [*g, *g, *g, 255]).collect();
    for le in [true, false] {
        let file = grey(le);
        let pix = tiff_read::decode(&file).unwrap_or_else(|e| panic!("le={le}: {e}"));
        assert_eq!(pix.dimensions(), (3, 2), "le={le}");
        assert_eq!(pix.to_rgba8().as_raw(), &want[..], "le={le}");
        assert_eq!(tiff_read::dimensions(&file), Some((3, 2)), "le={le}");
    }
}

// Taken a third time when the reader began refusing a picture whose own data
// cannot fill one row of it. A 355-byte file with one byte moved declared
// 8323081 x 7 pixels, was read as a picture, and cost 455 MB and 8.0 s to come
// back as padding; it is refused before the row buffer exists now, and the pin
// moved with it. 83 of this corpus's 3040 reads changed, measured one entry at a
// time: 32 cuts shorter than the entry's first row (7 of 128 on each grey, 16 of
// 478 on the raw tiled, 2 of 299 on the deflated tiled, none on the three the
// writer produces, whose strip sits behind the IFD and is already refused as
// running past the end), and 51 mutations that move a width or a byte count
// (1 of 180 on the written RGBA - the one this was found by - 10 on the written
// RGB, 6 on the written L8, 14 and 20 on the two greys, none on the tiled pair).
//
// Taken before the inline-value fix, then again before the SamplesPerPixel fix.
// The fifth (big-endian grey) file moved both times and the other six have not
// moved at all. With the inline-value fix it moved from 0xabd5_f92f_ca9f_3e09
// because that file was refused as empty and now reads. With the SamplesPerPixel
// fix it moved from 0x529d_5884_4a17_6448 for one reason, measured: a mutation of
// it sets SamplesPerPixel to 0, and that input used to read as a 3 by 2 picture,
// which is a picture with no channels, and is now refused. Every cut or changed
// copy of the file moves with it, which is why one file's hash carries the change.
const PINNED: [u64; 7] = [
    0x087d_d645_b7ac_e534,
    0x62c7_dc49_60e3_6fe9,
    0x780f_eaa8_136d_0c2e,
    0xe54f_3ddf_a30f_a66f,
    0x5645_2960_1367_c62d,
    0xfb19_03cc_1f33_9520,
    0xf6f1_da19_fac5_e87b,
];
