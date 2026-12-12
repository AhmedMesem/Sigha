use crate::refusal::{Refusal, RefusalKind};
use crate::util::{ensure_parent, ext_of, human_size, which, write_new, Res};
use crate::codecs::enc::h264::{Config, Encoder};
use crate::codecs::enc::mkv_write::{self, MkvWriter};
use crate::codecs::media::container::{avi, avi_mux, mpegts, mpegts_mux};
use crate::codecs::enc::mp4_write::{avcc_payload, AudioSample, AudioSpec, Mp4Writer, Sample, VideoSpec};
use crate::codecs::media::video::color;
use crate::codecs::media::video::source::{OpenError, Source};

pub fn cannot_decode(in_ext: &str, out_ext: &str, why: &str) -> Refusal {
    Refusal::new(
        RefusalKind::NotImplemented {
            from_ext: in_ext.to_string(),
            from_kind: why.to_string(),
            to_ext: out_ext.to_string(),
        },
        format!(
            ".{in_ext} -> .{out_ext}: this build cannot decode this stream yet - {why}. \
             Nothing was written."
        ),
    )
}

fn ffmpeg() -> Res<String> {
    which("ffmpeg").ok_or_else(|| {
        "ffmpeg is not installed.\ninstall it with:  sudo apt install ffmpeg\n(or: sudo dnf install ffmpeg / brew install ffmpeg)".to_string()
    })
}

pub fn duration(input: &str) -> Option<f64> {
    let data = std::fs::read(input).ok()?;
    crate::codecs::media::container::duration::seconds(&data)
}


const FFMPEG_LIMIT: std::time::Duration = std::time::Duration::from_secs(3600);

/// Where the tool says it is, as a fraction of `expected` seconds.
///
/// ffmpeg prints `out_time_us=` and `out_time_ms=` on the progress stream, and
/// both carry microseconds: the `_ms` name is its own, not a unit. Anything that
/// is not a number - `N/A` before the first frame, for one - is not a position
/// and is not reported.
fn out_time_fraction(line: &str, expected: f64) -> Option<f32> {
    let us: u64 = line.strip_prefix("out_time_us=")?.trim().parse().ok()?;
    // NaN is the case this line exists for: a frame time that does not parse as
    // a number is not a position, and it has to be refused here rather than
    // compared. `expected <= 0.0` alone would let NaN through as if it were a
    // valid number.
    if expected.is_nan() || expected <= 0.0 {
        return None;
    }
    Some(((us as f64 / 1_000_000.0) / expected).clamp(0.0, 0.999) as f32)
}

/// Run the tool and pass its own account of where it is to `report`.
///
/// `expected` is how long the work should take, in seconds, and it comes from
/// the file: the window the caller asked for, or the length the container
/// states. With no number there is no fraction, and the cell is left alone - a
/// bar that jumps because someone guessed a denominator is worse than a bar
/// that does not move.
fn run_reporting(
    mut cmd: std::process::Command,
    limit: std::time::Duration,
    expected: Option<f64>,
    report: &mut dyn FnMut(f32),
) -> Res<()> {
    use std::io::{BufRead, Read};
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let so = child.stdout.take();
    let se = child.stderr.take();
    let cell = std::sync::Arc::new(std::sync::Mutex::new(0.0f32));
    let seen = cell.clone();
    let t_out = std::thread::spawn(move || {
        let Some(so) = so else { return };
        match expected {
            Some(exp) => {
                for line in std::io::BufReader::new(so).lines().map_while(Result::ok) {
                    if let Some(p) = out_time_fraction(&line, exp)
                        && let Ok(mut g) = seen.lock()
                        && p > *g
                    {
                        *g = p;
                    }
                }
            }
            None => {
                let mut so = so;
                let mut b = Vec::new();
                let _ = so.read_to_end(&mut b);
            }
        }
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(mut se) = se {
            let _ = se.read_to_end(&mut b);
        }
        b
    });
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(e) => return Err(format!("ffmpeg: {e}")),
        }
        if expected.is_some()
            && let Ok(g) = cell.lock()
        {
            let p = *g;
            drop(g);
            report(p);
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let _ = t_out.join();
    let stderr = t_err.join().unwrap_or_default();
    match status {
        Some(st) if st.success() => Ok(()),
        Some(_) => {
            let err = String::from_utf8_lossy(&stderr);
            let tail: Vec<&str> = err.lines().rev().take(6).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            Err(format!("ffmpeg failed:\n{}", tail.join("\n")))
        }
        None => Err(format!(
            "ffmpeg: did not finish within {} seconds and was stopped",
            limit.as_secs()
        )),
    }
}

/// `run_out`, with the tool's progress passed on.
fn run_out_reporting(
    cmd: std::process::Command,
    out: &str,
    limit: std::time::Duration,
    expected: Option<f64>,
    report: &mut dyn FnMut(f32),
) -> Res<()> {
    if let Err(e) = run_reporting(cmd, limit, expected, report) {
        let _ = std::fs::remove_file(out);
        return Err(e);
    }
    wrote_output(out)
}

/// The output has to exist and hold something, whatever the exit code said.
fn wrote_output(out: &str) -> Res<()> {
    let why = match std::fs::metadata(out) {
        Ok(m) if m.len() > 0 => return Ok(()),
        Ok(_) => "the file is empty".to_string(),
        Err(e) => e.to_string(),
    };
    let _ = std::fs::remove_file(out);
    Err(format!(
        "the helper exited successfully without writing its output to {out} ({why}). Nothing was written."
    ))
}

/// What the fallback asks the external tool to write for the picture stream.
///
/// One constant and one reason, because this is temporary: the day this build's
/// decoder reaches High, this is the one thing to delete.
///
/// Left to itself the tool writes High - B slices, CABAC, and the 8x8 transform
/// on - and this build then refuses the file it has just produced at
/// transform_8x8_mode_flag. A person converts a file and cannot open the result
/// in the program that made it. So the fallback asks for the stream this build
/// reads: Constrained Baseline, which by its own definition has no B slices, no
/// arithmetic coding and no 8x8 transform. The encoder is named rather than
/// left to a default, because a default is what produced the unreadable file.
///
/// This is what we ask the tool to write, not a decoder gain: a High file from
/// anywhere else is still refused. The cost is larger files from the fallback,
/// accepted deliberately against our own output reopening in our own program.
const FALLBACK_PICTURE_ARGS: [&str; 10] = [
    "-c:v", "libx264",
    "-profile:v", "baseline",
    "-bf", "0",
    "-coder", "0",
    "-x264-params", "8x8dct=0",
];


pub fn frame_times(count: u32, start: f64, total: f64) -> Vec<f64> {
    let n = count.max(1);
    if n == 1 {
        return vec![start];
    }
    (0..n)
        .map(|i| {
            if total > 0.0 {
                start + (total - start) * (i as f64 + 0.5) / n as f64
            } else {
                start + i as f64
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    
    pub first: usize,
    
    pub count: usize,
    
    pub short_by: f64,
}

pub fn cut_window(times: &[f64], fps: u32, start: f64, dur: Option<f64>) -> Result<Cut, String> {
    let start = start.max(0.0);
    if times.is_empty() {
        return Err("this clip has no frames".to_string());
    }
    let fps = fps.max(1);
    let step = 1.0 / fps as f64;
    
    let end = *times.last().unwrap_or(&0.0) + step;
    let first = times
        .iter()
        .position(|t| *t + 1e-6 >= start)
        .unwrap_or(times.len());
    if first >= times.len() {
        return Err(format!(
            "this clip ends at {:.3}s, so there is no frame at {:.3}s to start from",
            end, start
        ));
    }
    let wanted = match dur {
        Some(d) => (d.max(0.0) * fps as f64).round().max(1.0) as usize,
        None => times.len() - first,
    };
    let available = times.len() - first;
    let count = wanted.min(available);
    let short_by = if count < wanted { (wanted - count) as f64 * step } else { 0.0 };
    Ok(Cut { first, count, short_by })
}

const GIF_MAX_FRAME_BYTES: usize = 512 << 20;

/// The rate a GIF can carry: a frame's delay is a whole number of hundredths of
/// a second, so the only rates a file can hold are 100/delay. 12 fps is not one
/// of them - 8 cs is 12.5 - and the file plays at what it holds, not at what was
/// asked for.
fn gif_rate(fps: u32) -> (u16, f64) {
    let delay_cs = ((100.0 / fps as f64).round() as u16).max(1);
    (delay_cs, 100.0 / delay_cs as f64)
}

/// How many frames the span holds at the rate the file carries. Counting at the
/// requested rate instead is what made a 10 s clip run 9 s: 300 frames at a 3 cs
/// delay is 9.000 s, not 10.
fn gif_frames(span: f64, real_fps: f64) -> usize {
    ((span * real_fps).round() as usize).max(1)
}

/// 12.5 as "12.5", 25 as "25", 33.3333 as "33.33".
fn rate_text(fps: f64) -> String {
    let s = format!("{fps:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn to_gif(
    input: &str,
    out: &str,
    fps: u32,
    width: u32,
    start: Option<f64>,
    dur: Option<f64>,
) -> Result<String, Refusal> {
    let fps = fps.clamp(1, 50);
    ensure_parent(out).map_err(Refusal::write_failed)?;
    let mut src = match Source::open(input) {
        Ok(s) => s,
        Err(OpenError::NotOurs(why)) => return Err(cannot_decode(&ext_of(input), "gif", &why)),
        Err(OpenError::Broken(m)) => {
            return Err(Refusal::unreadable("video", format!("{input}: {m}")))
        }
    };
    let times = src.times();
    let start_t = start.unwrap_or(0.0).max(0.0);
    let end_t = match dur {
        Some(d) => start_t + d.max(0.0),
        None => src.seconds(),
    };
    let span = (end_t - start_t).max(0.0);
    let (delay_cs, real_fps) = gif_rate(fps);
    
    let asked: Vec<f64> = if span > 1e-9 {
        let n = gif_frames(span, real_fps);
        (0..n).map(|k| start_t + k as f64 / real_fps).collect()
    } else {
        times.iter().copied().filter(|t| *t + 1e-9 >= start_t).collect()
    };
    if asked.is_empty() {
        return Err(Refusal::unreadable(
            "video",
            format!("{input}: this clip has no frames to show"),
        ));
    }
    let (sw, sh) = (src.width(), src.height());
    let (dw, dh) = match width as usize {
        0 => (sw, sh),
        w if w < sw => (
            w,
            (((sh as f64) * (w as f64) / (sw as f64)).round() as usize).max(1),
        ),
        _ => (sw, sh),
    };
    
    let pixels = asked.len().saturating_mul(dw).saturating_mul(dh).saturating_mul(3);
    if pixels > GIF_MAX_FRAME_BYTES {
        return Err(Refusal::new(
            RefusalKind::Failed,
            format!(
                ".{} -> .gif: {} frame(s) at {}x{} is {} of pixels, more than this build writes \
                 in one gif ({}). Nothing was written. Ask for fewer frames, a shorter span or a \
                 narrower picture.",
                ext_of(input),
                asked.len(),
                dw,
                dh,
                human_size(pixels as u64),
                human_size(GIF_MAX_FRAME_BYTES as u64)
            ),
        ));
    }
    
    let mut slot_of: Vec<Vec<usize>> = vec![Vec::new(); src.frame_count()];
    for (slot, &t) in asked.iter().enumerate() {
        let mut idx = 0usize;
        for (i, &ft) in times.iter().enumerate() {
            if ft <= t + 1e-6 {
                idx = i;
            } else {
                break;
            }
        }
        if let Some(row) = slot_of.get_mut(idx) {
            row.push(slot);
        }
    }

    let choice = src.color_choice();
    let mut frames: Vec<Option<crate::pix::Pix>> = (0..asked.len()).map(|_| None).collect();
    let mut rgb = vec![0u8; sw * sh * 3];
    let mut made = 0usize;
    for slots in slot_of.iter() {
        let frame = match src.next_frame() {
            Ok(Some((_, f))) => f,
            Ok(None) => break,
            Err(e) => return Err(Refusal::unreadable("video", format!("{input}: {e}"))),
        };
        if slots.is_empty() {
            continue;
        }
        let (stride_y, stride_c) = frame.strides();
        color::yuv420p_to_rgb24(
            &frame.y,
            &frame.u,
            &frame.v,
            sw,
            sh,
            stride_y,
            stride_c,
            choice.matrix,
            choice.range,
            &mut rgb,
        );
        let buf = if (dw, dh) != (sw, sh) {
            crate::resample::lanczos3_rgb(&rgb, sw, sh, dw, dh)
        } else {
            rgb.clone()
        };
        for &slot in slots {
            let pix = crate::pix::Rgb8::from_raw(dw as u32, dh as u32, buf.clone()).ok_or_else(|| {
                Refusal::write_failed(format!("{out}: the frame is not {dw}x{dh} RGB"))
            })?;
            frames[slot] = Some(crate::pix::Pix::Rgb8(pix));
            made += 1;
        }
    }
    if made < frames.len() {
        let missing: Vec<String> = frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_none())
            .map(|(i, _)| format!("{}", i + 1))
            .collect();
        return Err(Refusal::unreadable(
            "video",
            format!(
                "{input}: no frame for gif frame(s) {}; the track ended earlier than its own \
                 timing said",
                missing.join(", ")
            ),
        ));
    }
    let frames: Vec<crate::pix::Pix> = frames.into_iter().map(|f| f.expect("checked above")).collect();
    
    let bytes = crate::gif_write::encode_frames_dithered(&frames, delay_cs)
        .map_err(|e| Refusal::write_failed(format!("{out}: {e}")))?;
    write_new(out, &bytes).map_err(Refusal::write_failed)?;
    let mut line = format!(
        "{} frame(s) at {} fps ({} cs per frame), {}x{}",
        frames.len(),
        rate_text(real_fps),
        delay_cs,
        dw,
        dh
    );
    if (real_fps - fps as f64).abs() > 1e-9 {
        line.push_str(&format!(
            "; asked for {} fps, which a GIF cannot hold: a frame's delay is a whole number of \
             hundredths of a second",
            fps
        ));
    }
    if (dw, dh) != (sw, sh) {
        line.push_str(&format!(
            "; scaled {}x{} to {}x{} with a lanczos3 filter",
            sw, sh, dw, dh
        ));
    }
    if let Some(n) = &choice.note {
        line.push_str(&format!("; {n}"));
    }
    Ok(line)
}

const TRANSCODE_QP: i32 = 26;

/// The encoder's priming, in the nanoseconds Matroska states it in.
///
/// A player is told how much of the first block to throw away so the sound
/// starts on its first sample. MP4 says the same thing in samples, through the
/// edit list; this is the same number in the unit Matroska uses.
fn priming_ns(priming: u32, sample_rate: u32) -> u64 {
    if priming == 0 || sample_rate == 0 {
        return 0;
    }
    (f64::from(priming) * 1e9 / f64::from(sample_rate)).round() as u64
}

#[derive(Debug)]
enum Ours {
    
    NotOurs(String),
    
    NotWritable(String),
    
    Failed(String),
}

/// Which path converted the file, and, when our own path declined it, the
/// refusal it gave.
///
/// The answer comes back to the caller as a value because the run report is
/// built from it. A fallback announced only on a stream is invisible to anyone
/// running the window, which is how "the external tool is not on PATH" and
/// "/usr/bin/ffmpeg did the work" came out as the same report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    /// This build read the file, encoded it and wrote it itself.
    Ours(Made),
    /// Our own path declined the file by name and the external tool converted
    /// it. Carries the refusal our own path gave, in its own words.
    Tool { why: String },
}

/// What our own transcode did, so the report can say it rather than leave the
/// person to find it by looking at the file afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    pub width: usize,
    pub height: usize,
    /// The rate the output carries. This is worked out from the source, not
    /// carried from it: the source states no rate this build reads.
    pub fps: u32,
    pub fps_basis: FpsBasis,
    /// How much of the window the clip could not fill, in milliseconds. Zero
    /// when the window fitted. A cut that stops early is content the person
    /// asked for and did not get, so it is never silent.
    pub cut_short_ms: u32,
}

/// Where the output rate came from. Two different facts, said two ways: a rate
/// worked out from the source is not a rate the source stated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpsBasis {
    /// Taken from the gap between the first two frames of the source.
    TwoFrames,
    /// The source gave no frame timing, so the rate is assumed.
    Assumed,
}

struct Carried {
    frames: Vec<(Vec<u8>, u32)>,
    spec: AudioSpec,
    /// The encoder delay exactly as the source stated it, in nanoseconds.
    ///
    /// Matroska states the delay in nanoseconds and MP4 states it in samples,
    /// so a file that came from Matroska carries a number no whole sample
    /// count can hold: 23,236,083 ns at 44.1 kHz is 1024.7 samples. Rounding
    /// that to 1025 and back would move the sound by a third of a sample, and
    /// a player that honours the delay would start at a different place in the
    /// stream than the file it came from. The number is kept as it was read.
    codec_delay_ns: u64,
}

enum Sound {
    
    None,
    
    Carry(Carried),
    
    Reencode,
}

fn carried_audio(input: &str) -> Result<Sound, Ours> {
    let bytes = std::fs::read(input).map_err(|e| Ours::Failed(format!("read {input}: {e}")))?;
    if !crate::codecs::media::container::mp4::is_mp4(&bytes) {
        // A container this build cannot carry sound out of still has to say
        // whether the file has sound at all. A file with no audio track needs
        // nothing carried, and refusing it here sent the whole conversion to
        // the external tool over an audio track that does not exist.
        if crate::codecs::media::container::mkv::is_mkv(&bytes) {
            let audio = crate::codecs::media::container::mkv::audio_tracks(&bytes)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let Some(a) = audio.first() else {
                return Ok(Sound::None);
            };
            // MP3 or MP2 in a Matroska file is the same case as MP3 in an AVI:
            // this build decodes it, so it is decoded and encoded again into AAC.
            if a.codec_id == "A_MPEG/L3" || a.codec_id == "A_MPEG/L2" {
                return Ok(Sound::Reencode);
            }
            if a.codec_id != "A_AAC" {
                return Err(Ours::NotOurs(format!(
                    "the sound in {input} is {} and this build carries AAC only",
                    a.codec_id
                )));
            }
            if a.codec_private.is_empty() {
                return Err(Ours::Failed(format!(
                    "{input}: the AAC track carries no AudioSpecificConfig, so a decoder cannot start on it"
                )));
            }
            let rate = a.sample_rate.round() as u32;
            let ch = a.channels as u8;
            let all = crate::codecs::media::container::mkv::extract(&bytes, a)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let mut frames = Vec::with_capacity(a.packets.len());
            let mut at = 0usize;
            for &(_, size) in &a.packets {
                let end = at + size as usize;
                if end > all.len() {
                    return Err(Ours::Failed(format!(
                        "{input}: an AAC frame runs past the end of the extracted track at byte {at}"
                    )));
                }
                frames.push((all[at..end].to_vec(), 1024u32));
                at = end;
            }
            // Matroska states the encoder delay in nanoseconds; the MP4 track
            // wants it in samples, and falls back to one AAC frame when the
            // file does not say.
            let priming = if a.codec_delay_ns > 0 {
                (a.codec_delay_ns as f64 * rate as f64 / 1e9).round() as u32
            } else {
                0
            };
            return Ok(Sound::Carry(Carried {
                frames,
                spec: AudioSpec {
                    sample_rate: rate,
                    channels: ch,
                    asc: a.codec_private.clone(),
                    priming,
                },
                codec_delay_ns: a.codec_delay_ns,
            }));
        }
        // An AVI carries its sound as raw AAC frames with the config in the
        // format chunk, the same shape the Matroska branch above handles and the
        // same shape this build writes. A file with no audio stream needs
        // nothing carried and answers None rather than refusing: the refusal
        // that stood here sent every .avi conversion to the external tool over
        // an audio track that did not exist, including the .avi files this
        // build had just written itself.
        if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
            let demux = crate::codecs::media::container::avi::read(&bytes)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let Some(index) = demux
                .streams
                .iter()
                .position(|s| s.kind == crate::codecs::media::container::avi::Kind::Audio)
            else {
                return Ok(Sound::None);
            };
            let a = &demux.streams[index];
            // MP3 in an AVI is the commonest old file there is, and this build
            // decodes MP3: the sound is decoded and encoded again into the AAC
            // every output container here carries, rather than refused by name.
            if a.format_tag == 0x0055 {
                return Ok(Sound::Reencode);
            }
            if a.format_tag != 0x00ff {
                return Err(Ours::NotOurs(format!(
                    "the sound in {input} is format 0x{:04x} and this build carries AAC only",
                    a.format_tag
                )));
            }
            if a.config.is_empty() {
                return Err(Ours::Failed(format!(
                    "{input}: the AAC track carries no AudioSpecificConfig, so a decoder cannot start on it"
                )));
            }
            let frames: Vec<(Vec<u8>, u32)> = demux
                .packets
                .iter()
                .filter(|p| p.stream == index)
                .map(|p| (p.data.clone(), 1024u32))
                .collect();
            if frames.is_empty() {
                return Err(Ours::Failed(format!("{input}: the AAC track carries no frames")));
            }
            return Ok(Sound::Carry(Carried {
                frames,
                spec: AudioSpec {
                    sample_rate: a.sample_rate,
                    channels: a.channels as u8,
                    asc: a.config.clone(),
                    priming: 0,
                },
                // An AVI states no encoder delay: its format chunk holds the
                // sample rate and the channel count and nothing about priming,
                // so the stream is taken to start on its first sample.
                codec_delay_ns: 0,
            }));
        }
        // A transport stream this build wrote has to be readable by this build,
        // and a file with no audio stream needs nothing carried. The refusal
        // below said "not an MP4" for every other container, so a .ts with no
        // sound at all went to the external tool over a track that did not
        // exist. What this build cannot do yet is carry ADTS frames, and that is
        // said by name instead.
        if crate::codecs::media::container::mpegts::detect(&bytes).is_some() {
            let demux = crate::codecs::media::container::mpegts::read(&bytes)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let Some((index, a)) = demux
                .streams
                .iter()
                .enumerate()
                .find(|(_, s)| s.kind == crate::codecs::media::container::mpegts::Kind::Audio)
            else {
                return Ok(Sound::None);
            };
            // A transport stream puts a header on every AAC frame and states the
            // config nowhere; the file that receives the sound wants the frames
            // bare with the config stated once. The headers are read rather than
            // guessed, because each one carries the length of the frame after it,
            // and the config is built from the values they state so it cannot
            // describe a different track from the frames it is written beside.
            // MPEG audio in a transport stream is the case MP3 in an AVI is:
            // this build decodes it, so it is decoded and encoded again into
            // the AAC every output container here carries, rather than refused
            // by name.
            if a.stream_type == 0x03 || a.stream_type == 0x04 {
                return Ok(Sound::Reencode);
            }
            let mut all: Vec<u8> = Vec::new();
            for p in demux.packets.iter().filter(|p| p.stream == index) {
                all.extend_from_slice(&p.data);
            }
            if !crate::codecs::media::audio::aac::is_adts(&all) {
                return Err(Ours::NotOurs(format!(
                    "the sound in {input} is {} and this build carries AAC in a transport stream",
                    crate::codecs::media::container::mpegts::codec_label(a.stream_type)
                )));
            }
            let parsed = crate::codecs::media::audio::aac::adts_frames(&all)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let Some(first) = parsed.first() else {
                return Err(Ours::Failed(format!("{input}: the sound stream carries no frames")));
            };
            if first.object_type != 2 {
                return Err(Ours::NotOurs(format!(
                    "the sound in {input} is AAC object type {} and this build carries AAC-LC",
                    first.object_type
                )));
            }
            let asc =
                crate::codecs::media::audio::aac::audio_specific_config(first.sample_rate, first.channels)
                    .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let frames: Vec<(Vec<u8>, u32)> = parsed
                .iter()
                .map(|f| (all[f.start..f.end].to_vec(), 1024u32 * u32::from(f.blocks)))
                .collect();
            return Ok(Sound::Carry(Carried {
                frames,
                spec: AudioSpec {
                    sample_rate: first.sample_rate,
                    channels: first.channels,
                    asc,
                    priming: 0,
                },
                // An ADTS header states the frame's shape and no delay, so
                // the stream is taken to start on its first sample.
                codec_delay_ns: 0,
            }));
        }
        // An FLV states its sound format in each audio tag: AAC frames with the
        // configuration in a tag of their own, or MP3 frames bare. A file with no
        // audio tag needs nothing carried, and refusing it here would send the
        // whole conversion to the external tool over a track that does not
        // exist.
        if crate::codecs::media::container::flv::detect(&bytes) {
            let demux = crate::codecs::media::container::flv::read(&bytes)
                .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
            let Some(index) = demux
                .streams
                .iter()
                .position(|s| s.kind == crate::codecs::media::container::flv::Kind::Audio)
            else {
                return Ok(Sound::None);
            };
            let a = &demux.streams[index];
            // MP3 in an FLV is the same case as MP3 in an AVI: this build
            // decodes it, so it is decoded and encoded again into AAC.
            if a.codec_id == 2 || a.codec_id == 14 {
                return Ok(Sound::Reencode);
            }
            if a.codec_id != 10 {
                return Err(Ours::NotOurs(format!(
                    "the sound in {input} is {} and this build carries AAC only",
                    a.label
                )));
            }
            if a.config.is_empty() {
                return Err(Ours::Failed(format!(
                    "{input}: the AAC track carries no AudioSpecificConfig, so a decoder cannot start on it"
                )));
            }
            if a.sample_rate == 0 || a.channels == 0 {
                return Err(Ours::Failed(format!(
                    "{input}: the AAC configuration states no sample rate or no channels"
                )));
            }
            let frames: Vec<(Vec<u8>, u32)> = demux
                .packets
                .iter()
                .filter(|p| p.stream == index)
                .map(|p| (p.data.clone(), 1024u32))
                .collect();
            if frames.is_empty() {
                return Err(Ours::Failed(format!("{input}: the AAC track carries no frames")));
            }
            return Ok(Sound::Carry(Carried {
                frames,
                spec: AudioSpec {
                    sample_rate: a.sample_rate,
                    channels: a.channels,
                    asc: a.config.clone(),
                    priming: 0,
                },
                // An FLV states no encoder delay anywhere in the file, so the
                // stream is taken to start on its first frame. This is the one
                // limit of the FLV path: a file whose AAC encoder primed the
                // stream has that priming dropped, because the format has
                // nowhere to state it and guessing one would move the sound.
                codec_delay_ns: 0,
            }));
        }
        return Err(Ours::NotOurs(format!(
            "{input} is not an MP4, so this build cannot carry its sound into the new file"
        )));
    }
    let tracks = crate::codecs::media::container::mp4::tracks(&bytes)
        .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
    let Some(a) = tracks.iter().find(|t| t.is_audio()) else {
        return Ok(Sound::None);
    };
    if a.codec_label() != "aac" {
        
        let track = crate::codecs::media::audio::track::first_track(&bytes)
            .map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
        if matches!(track, Some(crate::codecs::media::audio::TrackCodec::Mp3)) {
            return Ok(Sound::Reencode);
        }
        return Err(Ours::NotOurs(format!(
            "the sound in {input} is {} and this build carries AAC only",
            a.codec_label()
        )));
    }
    let mut frames = Vec::with_capacity(a.packets.len());
    for s in a.samples() {
        let at = s.offset as usize;
        frames.push((bytes[at..at + s.size as usize].to_vec(), s.duration));
    }
    Ok(Sound::Carry(Carried {
        frames,
        spec: AudioSpec {
            sample_rate: a.sample_rate,
            channels: a.channels as u8,
            asc: a.asc.clone(),
            priming: a.edit_start as u32,
        },
        // An MP4 states the delay as whole samples in its edit list, so here
        // the nanosecond figure is worked out from a number that is exact.
        codec_delay_ns: priming_ns(a.edit_start as u32, a.sample_rate),
    }))
}

/// Decodes the clip's sound, cuts it to the same window the picture is cut to,
/// and encodes it again, so a cut clip keeps its sound instead of being handed
/// to the external tool.
fn trimmed_audio(input: &str, start: f64, dur: Option<f64>) -> Result<Carried, Ours> {
    use crate::codecs::media::audio::{aac, aac_stream, open_source, Source as AudioSource, TrimSource};
    let src = open_source(input).map_err(|e| Ours::Failed(format!("{input}: {e}")))?;
    let mut src = TrimSource::new(src, Some(start), dur);
    let channels = src.format().channels().max(1);
    let bitrate = if channels > 1 { 128_000 } else { 96_000 };
    let mut adts = Vec::new();
    aac_stream::encode_source(&mut src, bitrate, &mut adts)
        .map_err(|e| Ours::Failed(format!("audio encode: {e}")))?;
    let frames = aac::adts_frames(&adts).map_err(|e| Ours::Failed(format!("audio frames: {e}")))?;
    let Some(first) = frames.first() else {
        return Err(Ours::Failed("the cut encoded to no audio at all".to_string()));
    };
    let (sample_rate, ch) = (first.sample_rate, first.channels);
    let asc = aac::audio_specific_config(sample_rate, ch)
        .map_err(|e| Ours::Failed(format!("audio config: {e}")))?;
    let mut out = Vec::with_capacity(frames.len());
    for f in &frames {
        out.push((adts[f.start..f.end].to_vec(), 1024 * f.blocks as u32));
    }
    // Our own encoder hands out one block of priming before the first real
    // sample, which is what the flush test in aac_stream pins. Saying zero
    // here made every cut clip start a frame early: the sound led the picture
    // by 23 ms at 44.1 kHz, which is the kind of shift a person hears and
    // cannot name.
    Ok(Carried {
        frames: out,
        spec: AudioSpec {
            sample_rate,
            channels: ch,
            asc,
            priming: crate::codecs::media::audio::ENCODER_PRIMING,
        },
        codec_delay_ns: priming_ns(crate::codecs::media::audio::ENCODER_PRIMING, sample_rate),
    })
}

/// Both writers take the same sample types, so the encode loop does not care
/// which container is behind it.
enum Sink {
    Mp4(Mp4Writer),
    Mkv(MkvWriter),
    Ts(TsMux),
    Avi(AviMux),
}

impl Sink {
    fn push(&mut self, s: Sample) -> Result<(), crate::codecs::media::util::MediaError> {
        match self {
            Sink::Mp4(w) => w.push(s),
            Sink::Mkv(w) => w.push(s),
            Sink::Ts(t) => t.push(s),
            Sink::Avi(a) => a.push(s),
        }
    }

    fn finish(&self) -> Result<Vec<u8>, crate::codecs::media::util::MediaError> {
        match self {
            Sink::Mp4(w) => w.finish(),
            Sink::Mkv(w) => w.finish(),
            Sink::Ts(t) => t.transport_stream(),
            Sink::Avi(a) => a.file(),
        }
    }
}

/// An AVI file is a list of chunks in order, so the encoder's pictures and the
/// sound's frames are held until the file is written, in the shape the reader
/// would have handed over.
struct AviMux {
    video: Vec<(Vec<u8>, u32, bool)>,
    audio: Vec<(Vec<u8>, u32)>,
    spec: Option<AudioSpec>,
    config: Vec<u8>,
    width: u32,
    height: u32,
    fps: u32,
}

impl AviMux {
    fn new(width: u32, height: u32, fps: u32, config: Vec<u8>) -> AviMux {
        AviMux { video: Vec::new(), audio: Vec::new(), spec: None, config, width, height, fps: fps.max(1) }
    }

    fn set_audio(&mut self, spec: &AudioSpec, frames: &[(Vec<u8>, u32)]) {
        self.spec = Some(spec.clone());
        self.audio = frames.to_vec();
    }

    fn push(&mut self, s: Sample) -> Result<(), crate::codecs::media::util::MediaError> {
        // AVI keeps a picture with a start code in front of each NAL, which is
        // what the reference file carries; the encoder hands out the form MP4
        // stores, with a length in front of each one.
        let bytes = TsMux::annex_b(&s.bytes)?;
        self.video.push((bytes, s.duration, s.sync));
        Ok(())
    }

    /// A frame that carries a transport stream's header in front of it is the
    /// same frame without it: AVI keeps the config in the format chunk and the
    /// frames bare, which is what the reference file carries.
    fn bare(bytes: &[u8]) -> Vec<u8> {
        if bytes.len() > 9 && bytes[0] == 0xff && bytes[1] & 0xf0 == 0xf0 {
            let header = if bytes[1] & 0x01 == 1 { 7 } else { 9 };
            return bytes[header..].to_vec();
        }
        bytes.to_vec()
    }

    fn file(&self) -> Result<Vec<u8>, crate::codecs::media::util::MediaError> {
        let with_audio = self.spec.is_some() && !self.audio.is_empty();
        let rate = self.spec.as_ref().map(|s| s.sample_rate.max(1)).unwrap_or(48_000);
        let channels = self.spec.as_ref().map(|s| s.channels).unwrap_or(1);
        let mut streams = vec![avi::Stream {
            number: 0,
            kind: avi::Kind::Video,
            label: "avc1",
            handler: *b"avc1",
            time_base: (1, self.fps),
            start: 0,
            length: self.video.len() as u32,
            sample_rate: 0,
            block_align: 0,
            bits: 24,
            width: self.width,
            height: self.height,
            avg_bytes_per_sec: 0,
            compression: *b"avc1",
            format_tag: 0,
            channels: 0,
            config: self.config.clone(),
        }];
        if with_audio {
            // The average is the sound's own rate: what the frames come to over
            // the time they last. A block is 1024 samples at six bits a sample,
            // so it depends on the channel count and not on the sample rate.
            let bytes: usize = self.audio.iter().map(|(b, _)| b.len()).sum();
            let samples: u64 = self.audio.iter().map(|(_, d)| u64::from(*d)).sum();
            let seconds = samples as f64 / f64::from(rate);
            let avg = if seconds > 0.0 { (bytes as f64 / seconds).round() as u32 } else { 0 };
            streams.push(avi::Stream {
                number: 1,
                kind: avi::Kind::Audio,
                label: "aac",
                handler: [0xff, 0x00, 0, 0],
                // One unit is one frame of 1024 samples, which is the rate a
                // player divides by to turn the chunk count into seconds.
                time_base: (1024, rate),
                start: 0,
                length: self.audio.len() as u32,
                sample_rate: rate,
                block_align: (768 * u32::from(channels)) as u16,
                bits: 16,
                width: 0,
                height: 0,
                avg_bytes_per_sec: avg,
                compression: [0; 4],
                format_tag: 0x00ff,
                channels: u16::from(channels),
                config: self.spec.as_ref().map(|s| s.asc.clone()).unwrap_or_default(),
            });
        }
        let mut packets = Vec::with_capacity(self.video.len() + self.audio.len());
        let mut vpts = 0i64;
        let mut asamples = 0i64;
        let (mut v, mut a) = (0usize, 0usize);
        while v < self.video.len() || a < self.audio.len() {
            let take_video =
                a >= self.audio.len() || (v < self.video.len() && vpts * i64::from(rate) <= asamples * 90_000);
            if take_video {
                if let Some((bytes, dur, key)) = self.video.get(v) {
                    packets.push(avi::Packet {
                        stream: 0,
                        pts: vpts,
                        dts: vpts,
                        duration: Some(i64::from(*dur)),
                        key: *key,
                        data: bytes.clone(),
                    });
                    vpts += i64::from(*dur);
                }
                v += 1;
            } else {
                if let Some((bytes, dur)) = self.audio.get(a) {
                    packets.push(avi::Packet {
                        stream: 1,
                        pts: asamples,
                        dts: asamples,
                        duration: Some(i64::from(*dur)),
                        key: true,
                        data: Self::bare(bytes),
                    });
                    asamples += i64::from(*dur);
                }
                a += 1;
            }
        }
        let d = avi::Demux {
            streams,
            packets,
            skipped: Vec::new(),
            frame_micros: 1_000_000 / self.fps.max(1),
            width: self.width,
            height: self.height,
            indexed: true,
            chunks: 0,
            padding: 0,
            containers: 0,
        };
        avi_mux::write(&d).map(|w| w.bytes)
    }
}

/// A transport stream is written from packets and times, so the encoder's
/// access units are held until the file is written. The muxer then takes what
/// the reader would have handed it from a file that already held these streams.
struct TsMux {
    /// The pictures in Annex B with their duration in 90 kHz ticks.
    video: Vec<(Vec<u8>, u32, bool)>,
    audio: Vec<(Vec<u8>, u32)>,
    spec: Option<AudioSpec>,
}

impl TsMux {
    fn new() -> TsMux {
        TsMux { video: Vec::new(), audio: Vec::new(), spec: None }
    }

    fn set_audio(&mut self, spec: &AudioSpec, frames: &[(Vec<u8>, u32)]) {
        self.spec = Some(spec.clone());
        self.audio = frames.to_vec();
    }

    fn push(&mut self, s: Sample) -> Result<(), crate::codecs::media::util::MediaError> {
        let bytes = Self::annex_b(&s.bytes)?;
        self.video.push((bytes, s.duration, s.sync));
        Ok(())
    }

    /// The encoder hands out pictures with a length in front of each NAL, which
    /// is what MP4 stores. A transport stream carries the same NALs with a
    /// start code in front of them instead.
    fn annex_b(sample: &[u8]) -> Result<Vec<u8>, crate::codecs::media::util::MediaError> {
        use crate::codecs::media::util::MediaError;
        let mut out = Vec::with_capacity(sample.len() + 8);
        let mut at = 0usize;
        while at < sample.len() {
            if at + 4 > sample.len() {
                return Err(MediaError(format!(
                    "a picture ends in the middle of a length field at byte {at}"
                )));
            }
            let len = u32::from_be_bytes([sample[at], sample[at + 1], sample[at + 2], sample[at + 3]]) as usize;
            at += 4;
            if len == 0 || at + len > sample.len() {
                return Err(MediaError(format!(
                    "a picture states a {len}-byte NAL at byte {at} of {}",
                    sample.len()
                )));
            }
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&sample[at..at + len]);
            at += len;
        }
        Ok(out)
    }

    /// One audio access unit with the header a transport stream needs in front
    /// of it. A frame that already carries one keeps it; a bare frame is given
    /// one built from the file's own configuration.
    fn framed(&self, bytes: &[u8]) -> Vec<u8> {
        if bytes.len() > 1 && bytes[0] == 0xff && bytes[1] & 0xf0 == 0xf0 {
            return bytes.to_vec();
        }
        let Some(spec) = &self.spec else {
            return bytes.to_vec();
        };
        const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
        let index = RATES.iter().position(|r| *r == spec.sample_rate).unwrap_or(4) as u8;
        let object = spec.asc.first().map(|b| b >> 3).unwrap_or(2).max(1);
        let channels = spec.channels.min(7);
        let len = bytes.len() + 7;
        let mut out = Vec::with_capacity(len);
        out.push(0xff);
        out.push(0xf1); // the format, layer 0, no check value
        out.push(((object - 1) << 6) | (index << 2) | (channels >> 2));
        out.push(((channels & 3) << 6) | ((len >> 11) as u8 & 0x03));
        out.push((len >> 3) as u8);
        out.push((((len & 7) as u8) << 5) | 0x1f);
        out.push(0xfc);
        out.extend_from_slice(bytes);
        out
    }

    fn transport_stream(&self) -> Result<Vec<u8>, crate::codecs::media::util::MediaError> {
        let with_audio = self.spec.is_some() && !self.audio.is_empty();
        let mut streams = vec![mpegts::Stream {
            pid: 0x100,
            stream_type: 0x1b,
            declared: 0x1b,
            kind: mpegts::Kind::Video,
            program: 1,
            pcr_pid: 0x100,
        }];
        if with_audio {
            streams.push(mpegts::Stream {
                pid: 0x101,
                stream_type: 0x0f,
                declared: 0x0f,
                kind: mpegts::Kind::Audio,
                program: 1,
                pcr_pid: 0x100,
            });
        }
        let rate = i64::from(self.spec.as_ref().map(|s| s.sample_rate.max(1)).unwrap_or(48_000));
        let mut packets: Vec<mpegts::Packet> = Vec::new();
        let mut vpts = 0i64;
        // Counted in samples and divided once per frame, so the audio clock is
        // the frame count and not a sum of rounded steps.
        let mut asamples = 0i64;
        let (mut v, mut a) = (0usize, 0usize);
        while v < self.video.len() || a < self.audio.len() {
            let take_video = a >= self.audio.len() || (v < self.video.len() && vpts <= asamples * 90_000 / rate);
            if take_video {
                if let Some((bytes, dur, key)) = self.video.get(v) {
                    packets.push(mpegts::Packet {
                        stream: 0,
                        pts: Some(vpts),
                        dts: Some(vpts),
                        duration: Some(*dur),
                        key: *key,
                        data: bytes.clone(),
                    });
                    vpts += i64::from(*dur);
                }
                v += 1;
            } else {
                if let Some((bytes, dur)) = self.audio.get(a) {
                    let pts = asamples * 90_000 / rate;
                    packets.push(mpegts::Packet {
                        stream: 1,
                        pts: Some(pts),
                        dts: Some(pts),
                        duration: None,
                        key: true,
                        data: self.framed(bytes),
                    });
                    asamples += i64::from(*dur);
                }
                a += 1;
            }
        }
        let demux = mpegts::Demux {
            layout: mpegts::PacketSize::Ts188,
            programs: Vec::new(),
            streams,
            packets,
            pcr: Vec::new(),
            skipped: Vec::new(),
            null_packets: 0,
            continuity_gaps: 0,
            resyncs: 0,
            trailing_bytes: 0,
        };
        mpegts_mux::write(&demux).map(|w| w.bytes)
    }
}

fn transcode_ours(
    input: &str,
    out: &str,
    start: Option<f64>,
    dur: Option<f64>,
    report: &mut dyn FnMut(f32),
) -> Result<Made, Ours> {
    let out_ext = ext_of(out);
    if !matches!(out_ext.as_str(), "mp4" | "m4v" | "mov" | "mkv" | "ts" | "avi") {
        return Err(Ours::NotWritable(format!(
            ".{out_ext}: our own writer writes MP4, Matroska, a transport stream and AVI, so this \
             conversion has no writer yet"
        )));
    }
    let mut src = Source::open(input).map_err(|e| match e {
        OpenError::NotOurs(m) => Ours::NotOurs(m),
        OpenError::Broken(m) => Ours::Failed(m),
    })?;
    let sound = carried_audio(input)?;
    let (w, h) = (src.width(), src.height());
    let times = src.times();
    let (fps, fps_basis) = if times.len() > 1 && times[1] > times[0] {
        (((1.0 / (times[1] - times[0])).round().max(1.0)) as u32, FpsBasis::TwoFrames)
    } else {
        (30, FpsBasis::Assumed)
    };
    
    let start_t = start.unwrap_or(0.0).max(0.0);
    let cutting = start.is_some() || dur.is_some();
    let cut = if cutting {
        cut_window(&times, fps, start_t, dur).map_err(Ours::Failed)?
    } else {
        Cut { first: 0, count: times.len(), short_by: 0.0 }
    };
    let audio = match sound {
        Sound::None => None,
        Sound::Carry(c) if !cutting => Some(c),
        Sound::Carry(_) | Sound::Reencode => Some(trimmed_audio(input, start_t, dur)?),
    };
    let mut cfg = Config::new(w, h, TRANSCODE_QP);
    cfg.inter = true;
    cfg.deblock = true;
    cfg.fps = fps;
    let mut enc = Encoder::new(cfg).map_err(|e| Ours::Failed(format!("encoder: {e}")))?;
    let matroska = out_ext == "mkv";
    let mut writer = if matroska {
        let mut sink = MkvWriter::new();
        sink.set_video(mkv_write::VideoTrack {
            codec_id: "V_MPEG4/ISO/AVC".to_string(),
            codec_private: avcc_payload(enc.sps(), enc.pps()),
            width: w as u32,
            height: h as u32,
            timescale: 90000,
            default_duration_ns: (1_000_000_000.0 / fps.max(1) as f64).round() as u64,
        })
        .map_err(|e| Ours::Failed(format!("mkv video track: {e}")))?;
        if let Some(a) = &audio {
            sink.set_audio(mkv_write::AudioTrack {
                codec_id: "A_AAC".to_string(),
                codec_private: a.spec.asc.clone(),
                sample_rate: f64::from(a.spec.sample_rate),
                channels: a.spec.channels,
                // Matroska states the sound as 16-bit samples whatever the
                // decoder hands back, and the field says what the samples are,
                // not what the encoder ate; leaving it out is what every other
                // AAC track in the world does.
                bit_depth: 0,
                codec_delay_ns: a.codec_delay_ns,
            })
            .map_err(|e| Ours::Failed(format!("mkv audio track: {e}")))?;
            for (bytes, d) in &a.frames {
                sink.push_audio(AudioSample::new(bytes.clone(), *d))
                    .map_err(|e| Ours::Failed(format!("mkv audio track: {e}")))?;
            }
        }
        Sink::Mkv(sink)
    } else if out_ext == "avi" {
        let mut mux = AviMux::new(
            w as u32,
            h as u32,
            fps,
            {
                // AVI carries the picture's config with two bytes in front of
                // the record MP4 keeps in its own box, which is what the
                // reference file has.
                let mut config = vec![0u8, 0u8];
                config.extend_from_slice(&avcc_payload(enc.sps(), enc.pps()));
                config
            },
        );
        if let Some(a) = &audio {
            mux.set_audio(&a.spec, &a.frames);
        }
        Sink::Avi(mux)
    } else if out_ext == "ts" {
        let mut mux = TsMux::new();
        if let Some(a) = &audio {
            mux.set_audio(&a.spec, &a.frames);
        }
        Sink::Ts(mux)
    } else {
        let mut sink = Mp4Writer::new();
        sink.set_video(VideoSpec {
            width: w as u32,
            height: h as u32,
            timescale: 90000,
            sps: enc.sps().to_vec(),
            pps: enc.pps().to_vec(),
        })
        .map_err(|e| Ours::Failed(format!("mp4 video track: {e}")))?;
        if let Some(a) = &audio {
            sink.set_audio(a.spec.clone())
                .map_err(|e| Ours::Failed(format!("mp4 audio track: {e}")))?;
            for (bytes, d) in &a.frames {
                sink.push_audio(AudioSample::new(bytes.clone(), *d))
                    .map_err(|e| Ours::Failed(format!("mp4 audio track: {e}")))?;
            }
        }
        Sink::Mp4(sink)
    };
    let mut prev_t = 0.0f64;
    let mut i = 0usize;
    let mut kept = 0usize;
    loop {
        let (t, f) = match src.next_frame() {
            Ok(Some(v)) => v,
            Ok(None) => break,
            
            Err(e) if kept == 0 && cutting => {
                return Err(Ours::NotOurs(format!(
                    "{input}: the stream could not be decoded as far as {start_t:.3}s - {e:?}"
                )))
            }
            Err(e) => return Err(Ours::NotOurs(format!("{input}: {e:?}"))),
        };
        let idx = i;
        i += 1;
        if idx < cut.first {
            
            continue;
        }
        if kept >= cut.count {
            break;
        }
        let f = f.visible();
        let pic = enc
            .encode(&f.y, &f.u, &f.v)
            .map_err(|e| Ours::Failed(format!("encode frame {i}: {e}")))?;
        let duration = if times.len() > idx + 1 {
            ((times[idx + 1] - t) * 90000.0).round() as u32
        } else {
            ((t - prev_t) * 90000.0).round() as u32
        };
        writer
            .push(Sample {
                bytes: pic.avcc(),
                duration: duration.max(1),
                cts: 0,
                sync: pic.key,
            })
            .map_err(|e| Ours::Failed(format!("mp4 sample {i}: {e}")))?;
        prev_t = t;
        kept += 1;
        
        if cut.count > 0 {
            report((kept as f32 / cut.count as f32).clamp(0.0, 1.0));
        }
    }
    let file = writer.finish().map_err(|e| Ours::Failed(format!("mp4: {e}")))?;
    write_new(out, &file).map_err(Ours::Failed)?;
    Ok(Made { width: w, height: h, fps, fps_basis, cut_short_ms: (cut.short_by * 1000.0).round() as u32 })
}

/// Whether a container can hold this audio codec as it stands. Only the
/// containers this build's fallback is asked for are listed; anything else
/// leaves the decision to the copy a program that is not ours carries, which
/// fails loudly instead of picking an encoder.
fn carries_audio(container: &str, codec: &crate::codecs::media::audio::track::TrackCodec) -> bool {
    use crate::codecs::media::audio::track::TrackCodec;
    let label = match codec {
        TrackCodec::Aac => "aac",
        TrackCodec::Mp3 => "mp3",
        TrackCodec::Mp2 => "mp2",
        TrackCodec::Flac => "flac",
        TrackCodec::Pcm { .. } => "pcm",
        TrackCodec::Other(s) => {
            let s = s.to_ascii_lowercase();
            if s.contains("vorbis") {
                "vorbis"
            } else if s.contains("opus") {
                "opus"
            } else if s.contains("ac-3") || s.contains("ac3") {
                "ac3"
            } else if s.contains("eac3") || s.contains("e-ac-3") {
                "eac3"
            } else if s.contains("dts") {
                "dts"
            } else {
                "other"
            }
        }
    };
    match container {
        "mkv" => matches!(
            label,
            "aac" | "mp3" | "flac" | "vorbis" | "opus" | "ac3" | "eac3" | "dts" | "pcm"
        ),
        "mp4" | "m4v" | "mov" => matches!(label, "aac" | "mp3" | "ac3" | "eac3" | "pcm"),
        "webm" => matches!(label, "vorbis" | "opus"),
        "avi" => matches!(label, "mp3" | "ac3" | "pcm"),
        "ts" | "m2ts" | "mts" => matches!(label, "aac" | "mp3" | "ac3"),
        "flv" => matches!(label, "aac" | "mp3"),
        _ => false,
    }
}

pub fn transcode(
    input: &str,
    out: &str,
    start: Option<f64>,
    dur: Option<f64>,
    limit: Option<std::time::Duration>,
    mut report: Option<Box<dyn FnMut(f32)>>,
) -> Res<Did> {
    ensure_parent(out)?;
    let wants_progress = report.is_some();
    let mut relay = |p: f32| {
        if let Some(r) = report.as_mut() {
            (*r)(p);
        }
    };
    let declined = match transcode_ours(input, out, start, dur, &mut relay) {
        Ok(made) => return Ok(Did::Ours(made)),
        Err(Ours::Failed(m)) => return Err(m),
        
        // Our own path said why, by name, and that reason is the one the report
        // repeats. A generic "the tool converted it" would hide the single fact
        // that says how close this build is to doing the file itself.
        Err(Ours::NotWritable(why)) | Err(Ours::NotOurs(why)) => why,
    };
    let bin = ffmpeg()?;
    let mut cmd = std::process::Command::new(&bin);
    cmd.args(["-y", "-loglevel", "error"]);
    if let Some(s) = start {
        cmd.args(["-ss", &format!("{:.3}", s)]);
    }
    cmd.args(["-i", input]);
    if let Some(d) = dur {
        cmd.args(["-t", &format!("{:.3}", d)]);
    }
    // A program that is not ours picks its own encoder for the output
    // container when nothing is said, and for Matroska that default is
    // Vorbis: a lossy re-encode of sound that was already coded. Ask for the
    // stream as it stands, and when the output container is one we know
    // cannot hold it, say so here instead of letting a default choose an
    // encoder.
    let out_ext = std::path::Path::new(out)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if let Ok(bytes) = std::fs::read(input)
        && let Ok(Some(codec)) = crate::codecs::media::audio::track::first_track(&bytes)
            && !carries_audio(&out_ext, &codec) {
                return Err(format!(
                    "the sound in {input} is {} and a .{out_ext} file does not carry it as it stands; this build will not hand the file to the external tool to re-encode the sound into another codec",
                    codec.name()
                ));
            }
    cmd.args(FALLBACK_PICTURE_ARGS);
    cmd.args(["-c:a", "copy"]);
    // The tool's own account of where it is. Asked for only when someone is
    // listening, so a run with no caller is the run it was.
    if wants_progress {
        cmd.args(["-progress", "pipe:1", "-nostats"]);
    }
    cmd.arg(out);
    // The denominator comes from the file: the window the caller asked for, or
    // the length the container states. Never from a guess.
    let expected = dur.or_else(|| duration(input));
    run_out_reporting(cmd, out, limit.unwrap_or(FFMPEG_LIMIT), expected, &mut relay)
        .map(|()| Did::Tool { why: declined })
}
