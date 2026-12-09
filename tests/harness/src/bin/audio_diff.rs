//! Dev harness: how far this build's audio sits from a reference PCM wav.
//!
//! The number the audio lane quotes is the gap in dB against the reference
//! decode, taken sample by sample at zero offset: nothing is shifted to line
//! the two up, so a leading gap or a lost frame shows up as a large number
//! instead of hiding in an alignment search.
//!
//! usage:
//!   cargo run --release -p harness --bin audio_diff -- diff <ours.wav> <ref.wav>
//!   cargo run --release -p harness --bin audio_diff -- enc <in.wav> <wav|flac|aac|ogg>
//!   cargo run --release -p harness --bin audio_diff -- frames <ours.wav> <ref.wav> <frame_len> <tolerance_lsb> [reference_offset_samples]
//!   cargo run --release -p harness --bin audio_diff -- tracks <file>
//!
//! frames walks the two files frame by frame so a divergence is located, not
//! just summed. Its optional offset skips that many samples of the reference
//! first, which is how a known encoder delay is taken out without editing the
//! file; the offset in use is printed with the frame count so a report can
//! never quote a frame result without saying how the two were lined up.
//!
//! Every comparison prints the reference's provenance sidecar. A reference
//! produced by another binary is labelled with that binary and its version; a
//! reference with no sidecar is reported as unlabelled instead of being
//! treated as this build's own output.

use sigha_codecs::media::audio as audio;

fn ints(b: &audio::AudioBuffer) -> Vec<i32> {
    match &b.samples {
        audio::BlockSamples::Int(v) => v.clone(),
        audio::BlockSamples::Float(v) => v.iter().map(|&x| (x * 32768.0).round() as i32).collect(),
    }
}

fn db(x: f64) -> String {
    if x <= 0.0 {
        "-inf".to_string()
    } else {
        format!("{:.1}", 20.0 * x.log10())
    }
}

fn read_wav(p: &str) -> audio::AudioBuffer {
    let d = std::fs::read(p).expect("read");
    audio::read_bytes(&d).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| s.as_str()) {
        Some("diff") if a.len() >= 3 => diff(&a[1], &a[2], a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0)),
        Some("enc") if a.len() >= 3 => enc(&a[1], &a[2]),
        Some("tracks") if a.len() >= 2 => tracks(&a[1]),
        Some("dec") if a.len() >= 3 => dec(&a[1], &a[2]),
        Some("frames") if a.len() >= 4 => frames(
            &a[1],
            &a[2],
            a[3].parse().unwrap_or(960),
            a.get(4).and_then(|v| v.parse().ok()).unwrap_or(0),
            a.get(5).and_then(|v| v.parse().ok()).unwrap_or(0),
        ),
        _ => {
            eprintln!(
                "usage: audio_diff diff <ours.wav> <ref.wav> | frames <ours.wav> <ref.wav> <frame_len> <tolerance_lsb> [reference_offset_samples] | enc <in.wav> <wav|flac|aac|ogg> | tracks <file>"
            );
            std::process::exit(2);
        }
    }
}

fn diff(ours: &str, refp: &str, offset: usize) {
    provenance(refp);
    let (x, y) = (read_wav(ours), read_wav(refp));
    if x.stream.sample_rate != y.stream.sample_rate || x.stream.channels() != y.stream.channels() {
        println!(
            "layout differs: ours {} Hz {} ch, reference {} Hz {} ch",
            x.stream.sample_rate,
            x.stream.channels(),
            y.stream.sample_rate,
            y.stream.channels()
        );
        return;
    }
    let (xi, yi) = (ints(&x), ints(&y));
    let nch = x.stream.channels().max(1) as usize;
    let skip = offset * nch;
    if yi.len() < skip {
        println!(
            "reference holds {} samples, fewer than the requested offset {offset}",
            yi.len() / nch
        );
        return;
    }
    let yi = &yi[skip..];
    let n = xi.len().min(yi.len());
    if n == 0 {
        println!("nothing to compare: {} samples against {}", xi.len(), yi.len());
        return;
    }
    let (mut max, mut sd, mut ss) = (0i64, 0f64, 0f64);
    for i in 0..n {
        let d = xi[i] as i64 - yi[i] as i64;
        max = max.max(d.abs());
        sd += (d * d) as f64;
        ss += (yi[i] as i64 * yi[i] as i64) as f64;
    }
    let rms_d = (sd / n as f64).sqrt();
    let rms_s = (ss / n as f64).sqrt();
    println!(
        "frames ours {} reference {} compared {} at reference offset {offset} samples",
        x.frames(),
        y.frames(),
        n
    );
    println!("peak_diff {max} lsb ({} dBFS)", db(max as f64 / 32768.0));
    println!("rms_diff {} dBFS, {} dB below the signal", db(rms_d / 32768.0), db(rms_d / rms_s));
}

fn enc(inp: &str, fmt: &str) {
    let b = read_wav(inp);
    let f = match fmt {
        "wav" => audio::Format::Wav,
        "flac" => audio::Format::Flac,
        "aac" => audio::Format::Aac,
        "ogg" => audio::Format::OggVorbis,
        other => {
            println!("no such output format in this build: {other}");
            return;
        }
    };
    match audio::encode(&b, f) {
        Ok(v) => println!("encoded {} bytes", v.len()),
        Err(e) => println!("refused: {e}"),
    }
}

// Per-frame report: where the two files stop agreeing, how many frames were
// identical before that, and one line of peak and rms for every frame that
// differs. A decoder that gets the first frame wrong and one that gets frame
// four hundred wrong are different bugs, so the count matters as much as the
// index. Frame length defaults to 960 samples, one 20 ms frame at 48 kHz.
fn provenance(refp: &str) {
    let side = format!("{refp}.provenance");
    match std::fs::read_to_string(&side) {
        Ok(t) => println!("reference {refp} provenance: {}", t.trim()),
        Err(_) => println!(
            "reference {refp} provenance: unrecorded - treat this comparison as unlabelled"
        ),
    }
}

fn frames(ours: &str, refp: &str, len: usize, tol: i64, offset: usize) {
    provenance(refp);
    let (x, y) = (read_wav(ours), read_wav(refp));
    if x.stream.sample_rate != y.stream.sample_rate || x.stream.channels() != y.stream.channels() {
        println!(
            "layout differs: ours {} Hz {} ch, reference {} Hz {} ch",
            x.stream.sample_rate,
            x.stream.channels(),
            y.stream.sample_rate,
            y.stream.channels()
        );
        return;
    }
    let nch = x.stream.channels().max(1) as usize;
    match scan_frames(&ints(&x), &ints(&y), len, nch, tol, offset) {
        Err(ScanError::ShortReference(held)) => println!(
            "reference holds {held} samples, fewer than the requested offset {offset}"
        ),
        Err(ScanError::NoFrame) => println!("no complete {len}-sample frame in the shorter file"),
        Ok(scan) => {
            println!(
                "frame_len {len} samples, frames compared {}, tolerance {tol} lsb, reference offset {offset} samples",
                scan.compared
            );
            for &(f, peak, rms) in &scan.diverging {
                println!(
                    "frame {f} at sample {} peak {peak} lsb ({}) rms {} dBFS",
                    f * len,
                    db(peak as f64 / 32768.0),
                    db(rms / 32768.0)
                );
            }
            match scan.first_diverging {
                Some(f) => println!(
                    "first diverging frame {f} at sample {}; identical frames before it {}",
                    f * len,
                    scan.identical_prefix
                ),
                None => println!(
                    "every frame agrees within {tol} lsb; identical frames {}",
                    scan.identical_prefix
                ),
            }
        }
    }
}

enum ScanError {
    ShortReference(usize),
    NoFrame,
}

struct FrameScan {
    compared: usize,
    identical_prefix: usize,
    first_diverging: Option<usize>,
    diverging: Vec<(usize, i64, f64)>,
}

/// Walks `ours` and `ref` a frame at a time, taking `offset` samples off the
/// front of `ref` first. Split out from the printing so the offset can be
/// tested: a comparison that silently ignored its offset would still print
/// plausible numbers.
fn scan_frames(
    ours: &[i32],
    refr: &[i32],
    len: usize,
    nch: usize,
    tol: i64,
    offset: usize,
) -> Result<FrameScan, ScanError> {
    let per = len * nch;
    let skip = offset * nch;
    if refr.len() < skip {
        return Err(ScanError::ShortReference(refr.len() / nch));
    }
    let refr = &refr[skip..];
    let n = ours.len().min(refr.len()) / per;
    if n == 0 {
        return Err(ScanError::NoFrame);
    }
    let mut scan = FrameScan {
        compared: n,
        identical_prefix: 0,
        first_diverging: None,
        diverging: Vec::new(),
    };
    for f in 0..n {
        let (mut peak, mut sd) = (0i64, 0f64);
        for i in f * per..(f + 1) * per {
            let d = ours[i] as i64 - refr[i] as i64;
            peak = peak.max(d.abs());
            sd += (d * d) as f64;
        }
        if peak <= tol {
            if scan.first_diverging.is_none() {
                scan.identical_prefix += 1;
            }
            continue;
        }
        if scan.first_diverging.is_none() {
            scan.first_diverging = Some(f);
        }
        scan.diverging.push((f, peak, (sd / per as f64).sqrt()));
    }
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference that is the signal delayed by `delay` frames (one sample
    /// per channel) must line up exactly at that offset and nowhere else.
    #[test]
    fn offset_lines_up_a_delayed_reference() {
        let signal: Vec<i32> = (0..4800).map(|i| ((i * 37) % 1000) - 500).collect();
        let delay = 3usize;
        let mut refr = vec![0i32; delay * 2];
        refr.extend_from_slice(&signal);
        let aligned = scan_frames(&signal, &refr, 960, 2, 0, delay).ok().expect("aligned");
        assert_eq!(aligned.compared, 4800 / (960 * 2));
        assert_eq!(aligned.first_diverging, None, "aligned frames must all agree");
        assert_eq!(aligned.identical_prefix, aligned.compared);
        let unaligned = scan_frames(&signal, &refr, 960, 2, 0, 0).ok().expect("unaligned");
        assert_eq!(unaligned.first_diverging, Some(0), "the same pair at offset 0 must diverge");
        let short = scan_frames(&signal, &refr, 960, 2, 0, 100_000);
        assert!(matches!(short, Err(ScanError::ShortReference(_))));
    }
}

fn dec(inp: &str, outp: &str) {
    let d = std::fs::read(inp).expect("read");
    match audio::read_bytes(&d) {
        Ok(b) => {
            let ints: Vec<i32> = match &b.samples {
                audio::BlockSamples::Int(v) => v.clone(),
                audio::BlockSamples::Float(v) => v
                    .iter()
                    .map(|&x| (x as f64 * 32768.0).round().clamp(-32768.0, 32767.0) as i32)
                    .collect(),
            };
            let f = audio::stream_int(b.stream.sample_rate, b.stream.channels(), 16)
                .expect("stream")
                .with_total_frames(b.frames() as u64);
            let blk = audio::AudioBlock::from_int(f, ints).expect("block");
            let w = audio::wav::encode(&blk).expect("wav encode");
            std::fs::write(outp, &w).expect("write");
            println!("decoded {} frames at {} Hz {} ch", b.frames(), b.stream.sample_rate, b.stream.channels());
        }
        Err(e) => println!("refused: {e}"),
    }
}

fn tracks(p: &str) {
    let d = std::fs::read(p).expect("read");
    match audio::track::first_track(&d) {
        Ok(Some(c)) => println!("first audio track: {}", c.name()),
        Ok(None) => println!("no audio track"),
        Err(e) => println!("track read failed: {e}"),
    }
    if let Ok((skip, take)) = audio::track::first_track_edit(&d) {
        println!("edit start {skip} samples, edit length {:?} samples", take);
    }
    match audio::open_source(p) {
        Ok(s) => println!("open_source: ok, {} Hz {} ch", s.format().sample_rate, s.format().channels()),
        Err(e) => println!("open_source: refused: {e}"),
    }
}
