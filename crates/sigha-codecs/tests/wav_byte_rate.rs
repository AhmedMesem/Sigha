//! A WAV's byte rate is the product of three numbers the file itself supplies:
//! the sample rate, the channel count and the bytes per sample. The decoder
//! takes the rate straight out of the fmt chunk and bounds nothing but zero, and
//! the writer multiplies the three in `u32`. A file that says 4294967295 with
//! two channels at 16 bits therefore overflows: it panics in a debug build and
//! writes a wrong byte rate in a release one. The neighbouring size check in the
//! same function computes on `u64` with `saturating_mul` and refuses, so the
//! shape of the fix is already in the function.

use sigha_codecs::media::audio::wav;

/// A hand-written 4-frame stereo 16-bit WAV whose fmt chunk claims a sample rate
/// of 4294967295. Nothing else in it is out of range, so a decoder that reads
/// the rate without bounding it will hand it back.
fn a_wav_that_claims_a_rate_no_byte_rate_can_hold() -> Vec<u8> {
    let mut v = Vec::new();
    let data_len: u32 = 16; // four frames, two channels, two bytes
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    v.extend_from_slice(&1u16.to_le_bytes()); // integer PCM
    v.extend_from_slice(&2u16.to_le_bytes()); // two channels
    v.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // the sample rate
    v.extend_from_slice(&0u32.to_le_bytes()); // byte rate: the writer's business
    v.extend_from_slice(&4u16.to_le_bytes()); // block align
    v.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.extend(std::iter::repeat_n(0u8, data_len as usize));
    v
}

#[test]
fn a_byte_rate_that_does_not_fit_in_u32_is_refused() {
    let bytes = a_wav_that_claims_a_rate_no_byte_rate_can_hold();
    let buf = wav::decode(&bytes).expect("the file is readable: only its rate is extreme");

    let why = match wav::encode(&buf) {
        Ok(out) => panic!(
            "a WAV whose byte rate is 4294967295 * 2 * 2 was written as {} bytes instead of refused",
            out.len()
        ),
        Err(e) => format!("{e}"),
    };
    assert!(why.contains("4294967295"), "the refusal names the rate: {why}");
    assert!(why.contains("channels"), "the refusal names the channel count: {why}");
    assert!(why.contains("bytes"), "the refusal names the bytes per sample: {why}");
    assert!(why.contains("u32"), "the refusal names the width it does not fit in: {why}");
}
