//! Refusals: malformed input ends as a named error, never as a panic, a hang, or
//! an allocation the caller did not agree to.
//!
//! The crafted fixtures in `tests/corpus.rs` pin one refusal each, on purpose.
//! This file is the other half: input nobody crafted, produced by breaking good
//! streams, where the requirement is only that the decoder stays in its lane.

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use sigha_inflate::{inflate, zlib_inflate};

const LIMIT: usize = 8 << 20;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(format!("{name}.bin"));
    fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn a_flipped_bit_never_panics() {
    let good = fixture("text");
    let mut decoded_anyway = 0;
    for at in 0..good.len() {
        for bit in 0..8u32 {
            let mut broken = good.clone();
            broken[at] ^= 1 << bit;
            let run = catch_unwind(AssertUnwindSafe(|| zlib_inflate(&broken, LIMIT)));
            match run {
                Ok(Ok(out)) => {
                    // A flip in a literal's bits decodes to different bytes; a
                    // flip that changes nothing decodes to the same ones. Both
                    // are legitimate, and neither is a panic.
                    assert!(out.len() <= LIMIT);
                    decoded_anyway += 1;
                }
                Ok(Err(_)) => {}
                Err(_) => panic!("a flip of bit {bit} at byte {at} panicked"),
            }
        }
    }
    assert!(decoded_anyway > 0, "no flip produced output, which cannot be right");
}

#[test]
fn every_truncation_ends_as_an_error_not_a_panic() {
    let good = fixture("mixed-200k");
    for cut in (0..good.len()).step_by(997) {
        let broken = &good[..cut];
        let run = catch_unwind(AssertUnwindSafe(|| zlib_inflate(broken, LIMIT)));
        match run {
            Ok(Ok(out)) => panic!("a stream cut at {cut} of {} decoded {} bytes", good.len(), out.len()),
            Ok(Err(_)) => {}
            Err(_) => panic!("a stream cut at {cut} panicked"),
        }
    }
}

#[test]
fn a_limit_stops_a_stream_that_would_expand_a_thousandfold() {
    let bomb = fixture("zeros-1m");
    let err = zlib_inflate(&bomb, 1024).expect_err("a megabyte of zeros under a 1 KiB limit");
    assert_eq!(err.name(), "LimitExceeded");
    match err {
        sigha_inflate::InflateError::LimitExceeded { limit, needed } => {
            assert_eq!(limit, 1024);
            assert!(needed > limit, "the refusal has to say what it would have needed");
        }
        other => panic!("expected LimitExceeded, got {other}"),
    }
    // The same stream with room for it does decode, so the refusal above is the
    // limit doing its job and not a broken stream.
    let out = zlib_inflate(&bomb, 1 << 20).expect("the bomb decodes when allowed");
    assert_eq!(out.len(), 1 << 20);
}

#[test]
fn a_stored_block_that_promises_more_than_it_has() {
    // BFINAL, BTYPE 00, then a stored block claiming 65535 bytes of which the
    // stream carries ten.
    let mut blob = vec![0x01];
    blob.extend_from_slice(&65535u16.to_le_bytes());
    blob.extend_from_slice(&(!65535u16).to_le_bytes());
    blob.extend_from_slice(&[0u8; 10]);
    let err = inflate(&blob, LIMIT).expect_err("a stored block short of its own length");
    assert_eq!(err.name(), "UnexpectedEnd");
}

#[test]
fn a_wrong_checksum_is_refused_by_name() {
    let good = fixture("text");
    // The last four bytes of a zlib stream are the Adler-32 of the output.
    let mut broken = good.clone();
    let last = broken.len() - 1;
    broken[last] ^= 1;
    let err = zlib_inflate(&broken, LIMIT).expect_err("a wrong Adler-32 must be refused");
    assert_eq!(err.name(), "BadAdler", "got {err}");
    // The same bytes with the trailer left alone do decode, so what was refused
    // is the checksum and not the data.
    assert!(zlib_inflate(&good, LIMIT).is_ok(), "the untouched stream decodes");
}

#[test]
fn an_empty_stream_is_an_error_and_an_empty_block_is_not() {
    assert_eq!(inflate(&[], LIMIT).expect_err("no input").name(), "UnexpectedEnd");
    assert_eq!(zlib_inflate(&[], LIMIT).expect_err("no input").name(), "UnexpectedEnd");
    assert_eq!(zlib_inflate(&[0x78], LIMIT).expect_err("half a header").name(), "UnexpectedEnd");
    // Our own empty stream is legal and produces nothing.
    let empty = sigha_inflate::enc::stored(&[]);
    assert_eq!(inflate(&empty, 0).expect("an empty block"), Vec::<u8>::new());
}
