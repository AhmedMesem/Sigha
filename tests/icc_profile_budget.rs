//! A colour profile is inflated under a fixed ceiling, and its own declared size
//! is what says whether it is a profile at all.
//!
//! `crate::zlib::unzlib` hands every caller a gigabyte whatever it is
//! decompressing (`src/zlib.rs:11`), and `png_icc` used to take it: a hundred
//! byte png could make the program reserve a gigabyte for a profile that is
//! kilobytes in every real file. The ceiling is `ICC_MAX` (four megabytes) and
//! it is asked before the inflate; the profile's own first four bytes then say
//! how much of what came out is the profile.
//!
//! The fixture is built here, not committed: a png with an iCCP chunk whose
//! image data is one deflate block of 2,400,000 length-258 copies - 619,200,001
//! bytes once inflated, from a 3.9 megabyte file. Under the ceiling the inflate
//! stops at four megabytes; under the gigabyte it used to take, it would hold
//! all 619 million.
//!
//! Call path: `fileconv in.png out.jpg` -> `src/lib.rs` -> `imgconv::read_meta`
//! (`src/imgconv.rs:193`) -> `meta::read` -> `png_icc`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 32 * 1024 * 1024;

/// Length-258 copies in the profile: 619,200,001 bytes once inflated.
const COPIES: usize = 2_400_000;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    let mut c = 0xffff_ffffu32;
    for b in bytes {
        c = table[((c ^ u32::from(*b)) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

fn adler32_zeros(n: usize) -> u32 {
    let a = 1u32;
    let b = (n % 65_521) as u32;
    (b << 16) | a
}

/// A zlib stream of `copies` length-258 copies of the byte before them, after a
/// single literal zero. Fixed Huffman, one final block: 13 bits a copy, so 258
/// bytes of output for under two bytes of input.
fn zlib_of_copies(copies: usize) -> Vec<u8> {
    let mut bits: Vec<u8> = Vec::new();
    let mut acc: u32 = 0;
    let mut n: u32 = 0;
    let put = |value: u32, width: u32, acc: &mut u32, n: &mut u32, bits: &mut Vec<u8>| {
        for i in (0..width).rev() {
            *acc |= ((value >> i) & 1) << *n;
            *n += 1;
            if *n == 8 {
                bits.push(*acc as u8);
                *acc = 0;
                *n = 0;
            }
        }
    };
    put(1, 1, &mut acc, &mut n, &mut bits); // final block
    // BTYPE is a plain two-bit number, least significant bit first: 1 is fixed
    // Huffman. A Huffman code is the other way round, which is why this is two
    // single-bit writes and not one two-bit one.
    put(1, 1, &mut acc, &mut n, &mut bits);
    put(0, 1, &mut acc, &mut n, &mut bits);
    put(0x30, 8, &mut acc, &mut n, &mut bits); // literal 0
    for _ in 0..copies {
        put(0b1100_0101, 8, &mut acc, &mut n, &mut bits); // length 258
        put(0, 5, &mut acc, &mut n, &mut bits); // distance code 0, which is distance 1
    }
    put(0, 7, &mut acc, &mut n, &mut bits); // end of block
    if n > 0 {
        bits.push(acc as u8);
    }
    let mut out = vec![0x78, 0x01];
    out.extend_from_slice(&bits);
    out.extend_from_slice(&adler32_zeros(1 + 258 * copies).to_be_bytes());
    out
}

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let mut crc = Vec::with_capacity(4 + body.len());
    crc.extend_from_slice(kind);
    crc.extend_from_slice(body);
    out.extend_from_slice(&crc32(&crc).to_be_bytes());
    out
}

/// A png carrying `profile` as its iCCP chunk, and nothing else: `meta::read`
/// walks the chunks and never touches the picture.
fn png_with_profile(profile: &[u8]) -> Vec<u8> {
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut iccp = Vec::new();
    iccp.extend_from_slice(b"sigha");
    iccp.push(0); // end of the profile name
    iccp.push(0); // the compression method the spec defines
    iccp.extend_from_slice(profile);
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    out.extend_from_slice(&chunk(b"IHDR", &ihdr));
    out.extend_from_slice(&chunk(b"iCCP", &iccp));
    out.extend_from_slice(&chunk(b"IEND", &[]));
    out
}

/// A profile whose header says one size and which holds another: 200 bytes of
/// bytes that declare 500.
fn cut_short_profile() -> Vec<u8> {
    let mut profile = vec![0u8; 200];
    profile[..4].copy_from_slice(&500u32.to_be_bytes());
    profile
}

#[test]
fn a_colour_profile_is_inflated_under_a_ceiling_and_measured_against_its_own_size() {
    use fileconv::meta::{IccRefusal, ICC_MAX};

    // A profile that declares more than it holds is refused by its own header,
    // before any question about size.
    let cut = fileconv::meta::read(&png_with_profile(&fileconv::zlib::zlib(&cut_short_profile())));
    assert_eq!(cut.icc_refusal, Some(IccRefusal::CutShort { declared: 500, held: 200 }));
    assert!(cut.icc.is_none(), "a profile that is cut short was kept anyway");
    let sentence = fileconv::imgconv::Dropped::IccRefused(IccRefusal::CutShort { declared: 500, held: 200 })
        .text("png");
    assert!(
        sentence.contains("declares 500 bytes") && sentence.contains("holds 200"),
        "the sentence is {sentence:?}"
    );

    // The bomb. Under the ceiling the inflate stops at four megabytes.
    let bomb = png_with_profile(&zlib_of_copies(COPIES));
    let before = peak_vm_bytes();
    let meta = fileconv::meta::read(&bomb);
    let grew = peak_vm_bytes().saturating_sub(before);

    assert_eq!(meta.icc_refusal, Some(IccRefusal::TooLarge), "the bomb was not refused by the ceiling");
    assert!(meta.icc.is_none(), "a profile that hit the ceiling was kept anyway");
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
    let sentence = fileconv::imgconv::Dropped::IccRefused(IccRefusal::TooLarge).text("png");
    assert!(
        sentence.contains(&ICC_MAX.to_string()),
        "the sentence does not name the ceiling: {sentence:?}"
    );

    // And a profile a real producer wrote still comes back whole: this is
    // ghostscript's, 2,576 bytes, in the png a foreign writer produced.
    let real = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/type1c.png"))
        .expect("the foreign fixture reads");
    let meta = fileconv::meta::read(&real);
    assert_eq!(meta.icc_refusal, None, "a real profile was refused");
    assert_eq!(meta.icc.as_deref().map(<[u8]>::len), Some(2_576), "the real profile is not whole");
}
