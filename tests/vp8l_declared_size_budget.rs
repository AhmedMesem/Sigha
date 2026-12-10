//! A vp8l header that claims more pixels than the limit is refused before the
//! picture is allocated.
//!
//! `MAX_PIXELS` is asked twice in `src/webp/lossless.rs`: at `:37` in `decode`,
//! where it picks the sentence, and at `:72` at the top of `stream`, where the
//! same numbers arrive again because `decode` hands its own width and height to
//! it. Either one alone refuses this file, which is why the recorded fault below
//! takes both out.
//!
//! The file is 28 bytes: the RIFF and VP8L headers and eight bytes of bitstream -
//! no transform, no colour cache, one Huffman group of single-symbol codes, so
//! every pixel is the literal zero. It declares 16384 by 4884, which is 80,019,456
//! pixels, nineteen thousand past the eighty megapixel limit, and decoding it
//! means a 320,077,824 byte vector of pixels and a 320,077,824 byte rgba copy.
//! A five byte header alone - the signature and the dimensions - reaches none of
//! that: with both checks out it is refused by the bitstream being one bit short,
//! and reserves nothing. The reservation needs a stream that decodes, which is
//! why this one does.
//!
//! Call path: `fileconv in.webp out.png` -> `src/lib.rs` -> `imgconv::decode` ->
//! `webp::pixels` -> `lossless::decode` -> `stream` -> `read_pixels`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 32 * 1024 * 1024;

/// Nineteen thousand pixels past the limit, so the fixture is the smallest kind
/// of file that is over it and the reservation is the smallest one it prevents.
const SIDE_W: u32 = 16384;
const SIDE_H: u32 = 4884;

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

/// Bits go into the stream least significant first, which is the order the
/// format reads them in.
fn put(value: u32, width: u32, acc: &mut u32, n: &mut u32, out: &mut Vec<u8>) {
    for i in 0..width {
        *acc |= ((value >> i) & 1) << *n;
        *n += 1;
        if *n == 8 {
            out.push(*acc as u8);
            *acc = 0;
            *n = 0;
        }
    }
}

/// A vp8l bitstream that decodes to `w` by `h` of one colour.
fn flat_vp8l(w: u32, h: u32) -> Vec<u8> {
    let mut bits: Vec<u8> = Vec::new();
    let (mut acc, mut n) = (0u32, 0u32);
    put(0x2f, 8, &mut acc, &mut n, &mut bits); // the signature
    put(w - 1, 14, &mut acc, &mut n, &mut bits);
    put(h - 1, 14, &mut acc, &mut n, &mut bits);
    put(0, 1, &mut acc, &mut n, &mut bits); // no alpha
    put(0, 3, &mut acc, &mut n, &mut bits); // version 0
    put(0, 1, &mut acc, &mut n, &mut bits); // no transform
    put(0, 1, &mut acc, &mut n, &mut bits); // no colour cache
    put(0, 1, &mut acc, &mut n, &mut bits); // one Huffman group
    for _ in 0..5 {
        put(1, 1, &mut acc, &mut n, &mut bits); // a simple code
        put(0, 1, &mut acc, &mut n, &mut bits); // one symbol
        put(0, 1, &mut acc, &mut n, &mut bits); // a one bit symbol
        put(0, 1, &mut acc, &mut n, &mut bits); // symbol 0
    }
    if n > 0 {
        bits.push(acc as u8);
    }
    bits
}

fn riff_vp8l(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    let pad = payload.len() % 2;
    out.extend_from_slice(&((4 + 8 + payload.len() + pad) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8L");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if pad == 1 {
        out.push(0);
    }
    out
}

#[test]
fn a_vp8l_header_past_the_megapixel_limit_is_refused_before_the_picture_is_allocated() {
    let file = riff_vp8l(&flat_vp8l(SIDE_W, SIDE_H));
    assert_eq!(file.len(), 28, "the file is not the size this test says it is");

    let before = peak_vm_bytes();
    let made = fileconv::webp::pixels(&file);
    let grew = peak_vm_bytes().saturating_sub(before);

    let why = match made {
        Ok(picture) => panic!(
            "a {} by {} vp8l was decoded: {} bytes",
            picture.width,
            picture.height,
            picture.rgba.len()
        ),
        Err(e) => e,
    };
    assert!(
        why.contains("claims 16384 x 4884 pixels") && why.contains("megapixel limit"),
        "the refusal is not the megapixel limit's: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
