use crate::codecs::media::audio::{self, flac};
use crate::codecs::media::container::{mkv, mp4};
use std::time::Instant;

fn die(m: &str) -> ! { eprintln!("mconv: {m}"); std::process::exit(1) }



fn audio_tracks_any(d: &[u8]) -> Vec<(String, Vec<(u64, u32)>)> {
    if mp4::is_mp4(d) {
        mp4::audio_tracks(d).unwrap_or_else(|e| die(&e.to_string())).iter()
            .map(|t| (format!("mp4 codec={} ch={} sr={} dur={:.3}s", t.codec_name(), t.channels, t.sample_rate, t.seconds()), t.packets.clone()))
            .collect()
    } else if mkv::is_mkv(d) {
        mkv::audio_tracks(d).unwrap_or_else(|e| die(&e.to_string())).iter()
            .map(|t| (format!("mkv codec={} ch={} sr={:.0}", t.codec_id, t.channels, t.sample_rate), t.packets.clone()))
            .collect()
    } else {
        die("not an MP4 or MKV")
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 { die("usage: mconv info|convert|decode-raw|bench <in> [out]"); }
    let cmd = a[1].as_str();
    let inp = &a[2];
    match cmd {
        "info" => {
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            if d.starts_with(b"fLaC") {
                let r = flac::decode_full(&d).unwrap_or_else(|e| die(&e.to_string()));
                println!("flac sr={} ch={} bits={} samples={} frames={} streaminfo_md5_match={:?}", r.info.sample_rate, r.info.channels, r.info.bits, r.audio.frames(), r.frames, r.md5_ok);
            } else {
                let b = audio::read_bytes(&d).unwrap_or_else(|e| die(&e.to_string()));
                println!("sr={} ch={} bits={} samples_per_channel={}", b.stream.sample_rate, b.stream.channels(), b.stream.source_bits, b.frames());
            }
        }
        "convert" => {
            
            if a.len() < 4 { die("convert needs <in> <out> [start] [duration]"); }
            let start: Option<f64> = a.get(4).and_then(|s| s.parse().ok());
            let dur: Option<f64> = a.get(5).and_then(|s| s.parse().ok());
            audio::convert_file_range(inp, &a[3], start, dur).unwrap_or_else(|e| die(&e.to_string()));
        }
        "decode-raw" => {
            
            
            if a.len() < 4 { die("decode-raw needs <in> <out.raw>"); }
            let mut src = audio::open_source(inp).unwrap_or_else(|e| die(&e.to_string()));
            let f = src.format();
            use std::io::Write;
            let file = std::fs::File::create(&a[3]).unwrap_or_else(|e| die(&e.to_string()));
            let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
            let sh = 32 - f.source_bits as u32;
            let mut buf: Vec<i32> = Vec::new();
            let mut frames = 0u64;
            loop {
                let n = src.read_block(&mut buf, 65536).unwrap_or_else(|e| die(&e.to_string()));
                if n == 0 { break; }
                let mut out: Vec<u8> = Vec::with_capacity(buf.len() * 4);
                for &s in &buf { out.extend_from_slice(&(((s as i64) << sh) as i32).to_le_bytes()); }
                w.write_all(&out).unwrap_or_else(|e| die(&e.to_string()));
                frames += n as u64;
            }
            w.flush().unwrap_or_else(|e| die(&e.to_string()));
            println!("sr={} ch={} bits={} frames={}", f.sample_rate, f.channels(), f.source_bits, frames);
        }
        "decode-f32" => {
            
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let gapless = !a.iter().any(|x| x == "--no-gapless");
            let m = crate::codecs::media::audio::mp3::decode_f32(&d, gapless).unwrap_or_else(|e| die(&e.to_string()));
            { use std::io::Write; let f = std::fs::File::create(&a[3]).unwrap_or_else(|e| die(&e.to_string()));
              let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
              for s in &m.samples { w.write_all(&s.to_le_bytes()).unwrap_or_else(|e| die(&e.to_string())); }
              w.flush().unwrap_or_else(|e| die(&e.to_string())); }
            println!("sr={} ch={} frames={} skipped_start={} trimmed_end={} gapless_tag={} samples_per_ch={}", m.sample_rate, m.channels, m.frames, m.skipped_start, m.trimmed_end, m.gapless_tag, m.samples.len() / m.channels as usize);
        }
        "bench" => {
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let reps: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(5);
            let mut best = f64::MAX; let mut n = 0;
            for _ in 0..reps {
                let t = Instant::now();
                let b = audio::read_bytes(&d).unwrap_or_else(|e| die(&e.to_string()));
                best = best.min(t.elapsed().as_secs_f64()); n = b.samples.len();
            }
            println!("decoded {} samples (all channels) in {:.4}s best of {} = {:.1} Msamples/s", n, best, reps, n as f64 / best / 1e6);
            if !d.starts_with(b"fLaC") { return; }
            let mut b2 = f64::MAX;
            for _ in 0..reps {
                let t = Instant::now();
                let b = flac::decode_no_md5(&d).unwrap_or_else(|e| die(&e.to_string()));
                b2 = b2.min(t.elapsed().as_secs_f64()); n = b.samples.len();
            }
            println!("no MD5, with CRC16: {} samples in {:.4}s best of {} = {:.1} Msamples/s", n, b2, reps, n as f64 / b2 / 1e6);
            let mut b3 = f64::MAX;
            for _ in 0..reps {
                let t = Instant::now();
                let b = flac::decode_fast(&d).unwrap_or_else(|e| die(&e.to_string()));
                b3 = b3.min(t.elapsed().as_secs_f64()); n = b.samples.len();
            }
            println!("decode only (no MD5, no CRC): {} samples in {:.4}s best of {} = {:.1} Msamples/s", n, b3, reps, n as f64 / b3 / 1e6);
        }
        "tracks" => {
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            if mp4::is_mp4(&d) {
                for (i, t) in mp4::tracks(&d).unwrap_or_else(|e| die(&e.to_string())).iter().enumerate() {
                    println!("track {} id={} handler={} codec={} entry={} ch={} bits={} sr={} dur={:.3}s samples={} bytes={}",
                        i, t.id, String::from_utf8_lossy(&t.handler), t.codec_label(), t.codec_name(), t.channels, t.bits,
                        t.sample_rate, t.seconds(), t.packets.len(), t.total_bytes());
                }
            } else if mkv::is_mkv(&d) {
                let (ts, dur) = mkv::tracks(&d).unwrap_or_else(|e| die(&e.to_string()));
                for (i, t) in ts.iter().enumerate() {
                    println!("track {} number={} type={} codec={} ch={} bits={} sr={:.0} dur={:.3}s frames={} bytes={}",
                        i, t.number, t.track_type, t.codec_id, t.channels, t.bits, t.sample_rate, dur,
                        t.packets.len(), t.packets.iter().map(|p| p.1 as u64).sum::<u64>());
                }
            } else {
                die("not an MP4 or MKV");
            }
        }
        "video-frames" => {
            
            
            
            
            
            if a.len() < 4 { die("video-frames needs <in> <out.raw>"); }
            use crate::codecs::media::video::sequence::VideoSource;
            let mut src = match VideoSource::open(inp) {
                Ok(s) => s,
                Err(e) => die(&format!("{e}")),
            };
            let (w, h) = (src.width(), src.height());
            let (pw, _ph) = crate::codecs::media::video::mpeg4_decode::plane_dims(w, h);
            let cw = pw / 2;
            use std::io::Write;
            let f = std::fs::File::create(&a[3]).unwrap_or_else(|e| die(&e.to_string()));
            let mut out = std::io::BufWriter::with_capacity(1 << 20, f);
            let mut n = 0usize;
            while let Some((_pts, fr)) = src.next_frame().unwrap_or_else(|e| die(&e.to_string())) {
                for row in 0..h {
                    out.write_all(&fr.y[row * pw..row * pw + w]).unwrap_or_else(|e| die(&e.to_string()));
                }
                for row in 0..(h / 2) {
                    out.write_all(&fr.u[row * cw..row * cw + w / 2]).unwrap_or_else(|e| die(&e.to_string()));
                }
                for row in 0..(h / 2) {
                    out.write_all(&fr.v[row * cw..row * cw + w / 2]).unwrap_or_else(|e| die(&e.to_string()));
                }
                n += 1;
            }
            out.flush().unwrap_or_else(|e| die(&e.to_string()));
            println!("width={w} height={h} pix_fmt=yuv420p frames={n}");
        }
        "packets" => {
            
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let idx: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let ts = audio_tracks_any(&d);
            let t = ts.get(idx).unwrap_or_else(|| die("no such audio track"));
            use std::io::Write;
            let f = std::fs::File::create(a.get(4).map(|s| s.as_str()).unwrap_or("/dev/stdout")).unwrap_or_else(|e| die(&e.to_string()));
            let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
            for &(o, s) in &t.1 { writeln!(w, "{o},{s}").unwrap_or_else(|e| die(&e.to_string())); }
            w.flush().unwrap_or_else(|e| die(&e.to_string()));
        }
        "extract-audio" => {
            if a.len() < 4 { die("extract-audio needs <in> <out>"); }
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            if mp4::is_mp4(&d) {
                let ts = mp4::audio_tracks(&d).unwrap_or_else(|e| die(&e.to_string()));
                let t = ts.first().unwrap_or_else(|| die("no audio track"));
                let raw = mp4::extract(&d, t).unwrap_or_else(|e| die(&e.to_string()));
                
                let (out, how) = if t.codec_label() == "aac" && t.object_type == 0x40 {
                    let cfg = mp4::aac_config(&t.asc).unwrap_or_else(|e| die(&e.to_string()));
                    (mp4::adts_wrap(&raw, &t.packets, cfg).unwrap_or_else(|e| die(&e.to_string())),
                     format!("adts profile={} freq_index={} ch={}", cfg.object_type, cfg.freq_index, cfg.channels))
                } else { (raw, "raw".to_string()) };
                std::fs::write(&a[3], &out).unwrap_or_else(|e| die(&e.to_string()));
                println!("codec={} frames={} bytes={} framing={}", t.codec_label(), t.packets.len(), out.len(), how);
            } else {
                let ts = mkv::audio_tracks(&d).unwrap_or_else(|e| die(&e.to_string()));
                let t = ts.first().unwrap_or_else(|| die("no audio track"));
                let raw = mkv::extract(&d, t).unwrap_or_else(|e| die(&e.to_string()));
                let (out, how) = if t.codec_id == "A_AAC" && t.codec_private.len() >= 2 {
                    let cfg = mp4::aac_config(&t.codec_private).unwrap_or_else(|e| die(&e.to_string()));
                    (mp4::adts_wrap(&raw, &t.packets, cfg).unwrap_or_else(|e| die(&e.to_string())),
                     format!("adts profile={} freq_index={} ch={}", cfg.object_type, cfg.freq_index, cfg.channels))
                } else { (raw, "raw".to_string()) };
                std::fs::write(&a[3], &out).unwrap_or_else(|e| die(&e.to_string()));
                println!("codec={} frames={} bytes={} framing={}", t.codec_id, t.packets.len(), out.len(), how);
            }
        }
        "aac-info" => {
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let i = audio::aac::adts_info(&d).unwrap_or_else(|e| die(&e.to_string()));
            println!("adts object_type={} sr={} ch={} frames={} samples_per_channel={} seconds={:.3}",
                i.object_type, i.sample_rate, i.channels, i.frames, i.samples_per_channel,
                i.samples_per_channel as f64 / i.sample_rate as f64);
        }
        "aac-pcm16" => {
            use std::io::Write;
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let f = std::fs::File::create(&a[3]).unwrap_or_else(|e| die(&e.to_string()));
            let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
            let mut n = 0usize;
            let mut bytes: Vec<u8> = Vec::new();
            let (sr, ch) = audio::aac_dec::decode_stream_pcm16(&d, |b| {
                bytes.clear();
                for s in b { bytes.extend_from_slice(&s.to_le_bytes()); }
                n += b.len();
                w.write_all(&bytes).map_err(|e| crate::codecs::media::util::MediaError(e.to_string()))
            }).unwrap_or_else(|e| die(&e.to_string()));
            w.flush().unwrap_or_else(|e| die(&e.to_string()));
            println!("sr={} ch={} samples_per_ch={}", sr, ch, n / ch as usize);
        }
        "aac-dec" => {
            
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            if let Ok(o) = std::env::var("AAC_ONLY") { let _ = o; }
            use std::io::Write;
            let frames = audio::aac::adts_frames(&d).unwrap_or_else(|e| die(&e.to_string()));
            let f0 = frames.first().unwrap_or_else(|| die("no frames"));
            let ch = f0.channels as usize;
            let mut dec = audio::aac_dec::AacDecoder::new(f0.sample_rate, ch).unwrap_or_else(|e| die(&e.to_string()));
            let f = std::fs::File::create(&a[3]).unwrap_or_else(|e| die(&e.to_string()));
            let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
            let mut n = 0usize;
            let mut bytes: Vec<u8> = Vec::with_capacity(1024 * ch * 4);
            for fr in &frames {
                let s = dec.decode_frame(&d[fr.start..fr.end]).unwrap_or_else(|e| die(&e.to_string()));
                bytes.clear();
                for v in &s { bytes.extend_from_slice(&v.to_le_bytes()); }
                w.write_all(&bytes).unwrap_or_else(|e| die(&e.to_string()));
                n += s.len();
            }
            w.flush().unwrap_or_else(|e| die(&e.to_string()));
            println!("sr={} ch={} samples_per_ch={}", f0.sample_rate, ch, n / ch);
        }
        "aac-walk" => {
            
            let d = std::fs::read(inp).unwrap_or_else(|e| die(&e.to_string()));
            let fs = audio::aac::adts_frames(&d).unwrap_or_else(|e| die(&e.to_string()));
            let (mut ok, mut bad, mut first_err) = (0usize, 0usize, String::new());
            let mut slack_max = 0usize;
            let mut hist: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
            let only: Option<usize> = std::env::var("AAC_ONLY").ok().and_then(|v| v.parse().ok());
            for (i, f) in fs.iter().enumerate() {
                if let Some(o) = only { if i != o { continue; } }
                match audio::aac::parse_frame(f, &d[f.start..f.end]) {
                    Ok(s) => { let slack = s.payload_bits - s.bits_used; if slack < 8 { ok += 1; } else { bad += 1; if first_err.is_empty() { first_err = format!("frame {i}: used {} of {} bits", s.bits_used, s.payload_bits); } } slack_max = slack_max.max(slack); }
                    Err(e) => { bad += 1; let m = format!("{e}"); let k = m.split('(').next().unwrap_or(&m).trim().to_string(); *hist.entry(k).or_insert(0) += 1; if first_err.is_empty() { first_err = format!("frame {i}: {e}"); } }
                }
            }
            println!("frames={} accounted_ok={} bad={} max_slack_bits={} {}", fs.len(), ok, bad, slack_max, first_err);
            let mut hv: Vec<(String, usize)> = hist.into_iter().collect();
            hv.sort_by(|a, b| b.1.cmp(&a.1));
            for (k, n) in hv.iter().take(8) { println!("  {n}x {k}"); }
        }
        _ => die("unknown command"),
    }
}
