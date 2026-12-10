//! Round trips: our encoder drives our decoder, at every length and distance the
//! match tables can express.
//!
//! A round trip alone would pass with a decoder that agrees with itself, which
//! is why `tests/corpus.rs` carries streams from elsewhere. What this file adds
//! is coverage: the corpus can only hold a few shapes, and the length and
//! distance codes number 29 and 30 with extra bits up to 13 wide.

use sigha_inflate::{enc, inflate, inflate_used, zlib_inflate};

const LIMIT: usize = 16 << 20;

fn xorshift(n: usize, mut x: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(n);
    out
}

fn both_ways(input: &[u8], what: &str) {
    let stored = enc::stored(input);
    let out = inflate(&stored, LIMIT).unwrap_or_else(|e| panic!("{what}: stored: {e}"));
    assert_eq!(out, input, "{what}: stored blocks");

    let fixed = enc::fixed(input);
    let out = inflate(&fixed, LIMIT).unwrap_or_else(|e| panic!("{what}: fixed: {e}"));
    assert_eq!(out, input, "{what}: fixed Huffman");

    // The stream must end exactly at its own last byte: a decoder that reads
    // past the block would hide a container's next record.
    let (out, used) = inflate_used(&fixed, LIMIT).unwrap_or_else(|e| panic!("{what}: used: {e}"));
    assert_eq!(out, input, "{what}: fixed Huffman via inflate_used");
    assert_eq!(used, fixed.len(), "{what}: consumed input length");

    let wrapped = enc::zlib_wrap(input, &fixed);
    let out = zlib_inflate(&wrapped, LIMIT).unwrap_or_else(|e| panic!("{what}: zlib: {e}"));
    assert_eq!(out, input, "{what}: zlib wrapper");

    let wrapped = enc::zlib_wrap(input, &stored);
    let out = zlib_inflate(&wrapped, LIMIT).unwrap_or_else(|e| panic!("{what}: zlib stored: {e}"));
    assert_eq!(out, input, "{what}: zlib wrapper over stored blocks");
}

#[test]
fn every_length_around_the_block_and_buffer_boundaries() {
    for len in [
        0usize, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255,
        256, 257, 511, 512, 513, 1023, 1024, 1025, 4095, 4096, 4097, 32767, 32768, 32769, 65534,
        65535, 65536, 65537, 131072,
    ] {
        both_ways(&xorshift(len, 0x1234_5678), &format!("random {len}"));
        both_ways(&vec![0u8; len], &format!("zeros {len}"));
        both_ways(&vec![b'a'; len], &format!("one letter {len}"));
    }
}

#[test]
fn every_match_length_the_length_codes_can_express() {
    // A run repeated at its own length exercises one length code per iteration,
    // and a distance equal to the run length.
    for len in 3..=258usize {
        let run = xorshift(len, (len as u32).wrapping_mul(2_654_435_761));
        let mut input = run.clone();
        input.extend_from_slice(&run);
        both_ways(&input, &format!("match length {len}"));
    }
}

#[test]
fn every_distance_code_the_distance_table_can_express() {
    for distance in [
        1usize, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
        1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577, 32768,
    ] {
        let seed = xorshift(distance, distance as u32 | 1);
        let mut input = seed.clone();
        input.extend_from_slice(&seed);
        input.extend_from_slice(&seed[..distance.min(64)]);
        both_ways(&input, &format!("distance {distance}"));
    }
}

#[test]
fn overlapping_runs_expand_the_way_deflate_says() {
    // Distance 1 with the longest match: the copy has to read bytes it is
    // itself writing, one at a time.
    let mut input = vec![b'z'];
    input.extend(std::iter::repeat_n(b'z', 100_000));
    both_ways(&input, "distance 1 run");

    let mut input = b"ab".to_vec();
    input.extend(std::iter::repeat_n(b'a', 1000));
    both_ways(&input, "distance 2 run");
}

#[test]
fn the_encoder_refuses_to_lie_about_its_own_output() {
    // Whatever the encoder emits, a limit below the true length must be caught
    // by the decoder rather than by an allocation.
    let input = xorshift(50_000, 99);
    let fixed = enc::fixed(&input);
    for limit in [0usize, 1, 1024, input.len() - 1] {
        match inflate(&fixed, limit) {
            Err(e) => assert_eq!(e.name(), "LimitExceeded", "limit {limit}: {e}"),
            Ok(out) => panic!("limit {limit}: decoded {} bytes anyway", out.len()),
        }
    }
}
