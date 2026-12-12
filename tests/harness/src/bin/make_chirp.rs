//! Writes the chirp source the audio measurements use as their oracle.
//!
//! Why a chirp and not a tone: a sine at 441 Hz repeats every 100 samples, so
//! any measurement that slides one signal against another ties at every
//! multiple of 100 and cannot tell a 576-sample offset from a 476-sample one.
//! That cost three wrong numbers in one night - an MP3 offset sweep, an encoder
//! alignment, and an AAC row - each of which looked like a measurement and was
//! not. This source sweeps 100 Hz to 8 kHz over two seconds, so no offset
//! inside any window we test repeats a value, and a correlation has one
//! minimum instead of a family of them.
//!
//! The samples are computed here, in our own code, so the source can be
//! regenerated without the external tool. The encoded fixtures in
//! fixtures/audio are made from this file by that tool once, and their SOURCES
//! entries name the exact command.
//!
//! Usage: cargo run -p harness --features checks --bin make_chirp -- /tmp/chirp.wav

use std::f64::consts::TAU;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "chirp.wav".into());
    let rate = 44_100u32;
    let seconds = 2.0f64;
    let n = (rate as f64 * seconds).round() as usize;
    let f0 = 100.0f64;
    let f1 = 8_000.0f64;
    // A linear sweep: phase is the integral of the frequency, so
    // phi(t) = 2*pi*(f0*t + (f1-f0)*t^2/(2*T)).
    let t_end = n as f64 / rate as f64;
    let mut pcm = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate as f64;
        let phase = TAU * (f0 * t + (f1 - f0) * t * t / (2.0 * t_end));
        // 0.5 full scale, so a one-step rounding difference is visible.
        let v = (phase.sin() * 0.5 * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        pcm.push(v);
    }
    let mut bytes = Vec::with_capacity(44 + pcm.len() * 2);
    let data_len = (pcm.len() * 2) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for s in &pcm {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(&out, &bytes).expect("write the wav");
    println!("{out}: {n} samples at {rate} Hz, {f0}..{f1} Hz");
}
