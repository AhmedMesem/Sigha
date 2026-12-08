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
//!   cargo run --release -p harness --bin audio_diff -- tracks <file>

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
        Some("diff") if a.len() >= 3 => diff(&a[1], &a[2]),
        Some("enc") if a.len() >= 3 => enc(&a[1], &a[2]),
        Some("tracks") if a.len() >= 2 => tracks(&a[1]),
        Some("dec") if a.len() >= 3 => dec(&a[1], &a[2]),
        _ => {
            eprintln!("usage: audio_diff diff <ours.wav> <ref.wav> | enc <in.wav> <wav|flac|aac|ogg> | tracks <file>");
            std::process::exit(2);
        }
    }
}

fn diff(ours: &str, refp: &str) {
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
    println!("frames ours {} reference {} compared {} at zero offset", x.frames(), y.frames(), n);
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
