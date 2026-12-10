//! A png's declared size is refused before a byte of its image data is inflated.
//!
//! `check_pixels` at `src/png_read.rs:238` is asked once, after the chunks are read
//! and before `unzlib_within(&idat, most)` at `:254`. The bound there is
//! `MAX_PIXELS`, 80 megapixels (`crates/sigha-base/src/pixels.rs`), and it is the
//! only thing standing between a small file and the inflate: `most` is computed
//! from the file's own claim (`row * height`), so it cannot bound anything by
//! itself.
//!
//! The file this test builds is 1,056,316 bytes. Its IHDR declares 100000 by
//! 100000 - ten billion pixels, forty gigabytes of scanlines - and its IDAT is
//! one deflate block of 650,000 length-258 copies that inflates to 167,700,001
//! bytes, and the same header with an IEND chunk and no image data is 45 bytes.
//! Thirty-three bytes is not enough to reach the guard at all: the reader stops
//! while it is still reading chunks. Forty-five reaches the guard, and with the
//! guard out it is refused one check later by "no IDAT chunk", reserving
//! nothing - the reservation is reachable only through image data that actually
//! inflates, which is why the fixture carries some.
//!
//! Call path: `fileconv in.png out.rgb` -> `src/lib.rs` -> `imgconv::decode`
//! (`src/imgconv.rs:46`) -> `png_read::decode` -> `check_pixels`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 100 * 1024 * 1024;

/// The declared size, which is past `MAX_PIXELS` by a factor of a hundred and
/// twenty five.
const SIDE: u32 = 100_000;

/// Length-258 copies in the image data: 361,200,001 bytes once inflated, from
/// 2,275,009 bytes of zlib stream.
const COPIES: usize = 1_400_000;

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
    // Over `n` zero bytes the running sum `a` never moves from one, and `b` adds
    // that one once per byte.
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

/// A png whose header claims `side` by `side`, with image data when there is any.
fn png_claiming(side: u32, idat: Option<&[u8]>) -> Vec<u8> {
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // eight bits, rgba, deflate, adaptive, no interlace
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    out.extend_from_slice(&chunk(b"IHDR", &ihdr));
    if let Some(idat) = idat {
        out.extend_from_slice(&chunk(b"IDAT", idat));
    }
    out.extend_from_slice(&chunk(b"IEND", &[]));
    out
}

#[test]
fn a_png_that_claims_ten_billion_pixels_is_not_inflated() {
    // The stream has to be a real one, or the mutated build would fail on it
    // instead of reserving. A thousand copies is the same code path at 258,000
    // bytes, which the reader inflates for this check.
    let twin = zlib_of_copies(1_000);
    let inflated = fileconv::zlib::unzlib_within(&twin, 1 << 20).expect("the bomb inflates");
    assert_eq!(inflated.len(), 1 + 258 * 1_000, "the generator does not produce what it says");

    // Three sizes, and the guard is the first thing to refuse only one of them.
    // Thirty-three bytes - the signature and the header, no IEND - is refused
    // while the chunks are still being read, before the guard is asked.
    // Forty-five bytes adds the IEND chunk and reaches the guard. With the guard
    // out, forty-five is refused by the next check, "no IDAT chunk", and
    // reserves nothing: the reservation is reachable only through image data
    // that actually inflates, which is why the fixture below carries some.
    let header_only = png_claiming(SIDE, None);
    assert_eq!(header_only.len(), 45, "the header and IEND are not forty five bytes");
    let why = fileconv::png_read::decode(&header_only[..33]).expect_err("thirty three bytes were accepted");
    assert!(
        why.contains("chunk header runs past the end of the file"),
        "the thirty three byte refusal is {why:?}"
    );
    let why = fileconv::png_read::decode(&header_only).expect_err("a header of ten billion pixels was accepted");
    assert!(why.contains("claims 100000 x 100000 pixels"), "the header-only refusal is {why:?}");

    let file = png_claiming(SIDE, Some(&zlib_of_copies(COPIES)));
    assert_eq!(file.len(), 2_275_066, "the file is not the size this test says it is");

    let before = peak_vm_bytes();
    let made = fileconv::png_read::decode(&file);
    let grew = peak_vm_bytes().saturating_sub(before);

    let why = match made {
        Ok(pix) => panic!("a 100000 by 100000 png was decoded: {:?}", pix.dimensions()),
        Err(e) => e,
    };
    assert!(
        why.contains("claims 100000 x 100000 pixels") && why.contains("too large to open safely"),
        "the refusal is not the declared-size check's: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
