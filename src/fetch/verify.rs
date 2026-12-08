//! Whether the file is whole.
//!
//! Three checks, cheapest first: the bytes, the container at both ends, and a
//! decode of the first and the last frame. The last frame is reached by
//! starting at the last keyframe, which costs one group of pictures rather
//! than the whole file, and proves the tail bytes arrived and decode.
//!
//! A check that cannot run is not a check that passed: a file this program
//! cannot read comes out unverified, never verified.

use super::end::{EndState, Gap, partial_gaps, refuse, unverified};
use crate::codecs::media::container::mpegts;
use crate::codecs::media::container::{duration, mp4};
use crate::codecs::media::video::h264;
use crate::base::refusal::Res;

pub struct Expected {
    /// What the manifest said the size would be, when it said it.
    pub bytes: Option<u64>,
    /// What the manifest said the length would be.
    pub seconds: Option<f64>,
    /// How far the container's length may differ: one segment.
    pub tolerance: f64,
    /// The codec the selection chose, as this program names it.
    pub video_codec: Option<String>,
}

impl Default for Expected {
    fn default() -> Self {
        Expected { bytes: None, seconds: None, tolerance: 2.0, video_codec: None }
    }
}

/// Check the file at `path`, which the pieces added up to `assembled` bytes.
pub fn check(path: &str, exp: &Expected, assembled: u64) -> Res<EndState> {
    let on_disk = std::fs::metadata(path).map_err(|e| refuse(format!("verify: {path}: {e}")))?.len();
    if on_disk != assembled {
        return Ok(partial_gaps(vec![Gap {
            at: format!("byte {assembled}"),
            what: format!("the pieces added up to {assembled} bytes but the file is {on_disk}"),
        }]));
    }
    if let Some(want) = exp.bytes
        && on_disk != want
    {
        return Ok(partial_gaps(vec![Gap {
            at: format!("byte {on_disk}"),
            what: format!("the manifest declared {want} bytes and {on_disk} arrived"),
        }]));
    }

    let data = std::fs::read(path).map_err(|e| refuse(format!("verify: {path}: {e}")))?;

    // What this program can read decides whether a check can run at all. A
    // file nothing here can open comes out unverified before its length is
    // compared, because a length this program cannot read is not evidence
    // that bytes are missing.
    let frames = if mp4::is_mp4(&data) {
        first_and_last_picture(path, &data)
    } else if mpegts::detect(&data).is_some() {
        first_and_last_ts_picture(&data)
    } else {
        return Ok(unverified(
            "this program has no reader for this container, so neither its length nor its first and last frames could be checked",
        ));
    };

    let mut gaps: Vec<Gap> = Vec::new();
    let measured = match &frames {
        Ok(m) => *m,
        Err(_) => None,
    };
    let length = seconds_of(&data).filter(|d| *d > 0.0).or(measured);
    match length {
        Some(d) => {
            if let Some(want) = exp.seconds
                && (d - want).abs() > exp.tolerance
            {
                gaps.push(Gap {
                    at: format!("{d:.3} s"),
                    what: format!("the manifest declared {want:.3} s and the container reports {d:.3} s"),
                });
            }
        }
        None => gaps.push(Gap {
            at: "the container".into(),
            what: "reports no duration, so the end of the file could not be placed".into(),
        }),
    }
    match frames {
        Ok(_) => {}
        Err(Problem::Gap(g)) => gaps.push(g),
        Err(Problem::Cannot(why)) => {
            return Ok(if gaps.is_empty() { unverified(why) } else { partial_gaps(gaps) });
        }
    }

    Ok(if gaps.is_empty() { EndState::Verified } else { partial_gaps(gaps) })
}

enum Problem {
    /// The bytes are there and something in them does not decode.
    Gap(Gap),
    /// This program cannot run the check at all.
    Cannot(String),
}

fn first_and_last_picture(path: &str, data: &[u8]) -> Result<Option<f64>, Problem> {
    // A fragmented file keeps its sample table in the file itself, so the
    // whole-file reader reports a track with no packets. The fragment reader
    // turns those into the same Sample list, and nothing below this line
    // knows which of the two it came from.
    let tracks = match mp4::tracks(data) {
        Ok(t) if t.iter().any(|x| !x.packets.is_empty()) => t,
        _ => mp4::fragmented(data).map_err(|e| {
            Problem::Cannot(format!("this program could not read the file's sample tables: {e}"))
        })?,
    };
    let Some(track) = tracks.iter().find(|t| &t.handler == b"vide") else {
        return Err(Problem::Cannot(
            "the file has no video track, and this program checks video frames: an audio-only file is not checked yet"
                .to_string(),
        ));
    };
    let codec = track.codec_name();
    if codec != "avc1" && codec != "avc3" {
        // A codec this targeted check does not drive is not a codec this
        // program cannot decode: the reader the converter uses knows more
        // than this check does, so it gets the second attempt before the
        // file is called unverified.
        return through_the_reader(path, &codec);
    }
    let avcc_blob = h264::avcc::find_avcc(data).ok_or_else(|| {
        Problem::Cannot("the video track carries no decoder configuration, so no frame can be decoded from it".to_string())
    })?;
    let avcc = h264::avcc::parse(avcc_blob).map_err(|e| Problem::Cannot(format!("{e}")))?;
    let samples = track.samples();
    let first = samples.iter().position(|s| s.key);
    let last = samples.iter().rposition(|s| s.key);
    let (Some(first), Some(last)) = (first, last) else {
        return Err(Problem::Gap(Gap {
            at: "the video track".into(),
            what: "declares no keyframe, so there is no frame that can be decoded on its own".into(),
        }));
    };
    // The head: the first keyframe on its own.
    let head = sample_stream(data, &samples[first..first + 1], &avcc)?;
    h264::decode::decode_idr(&head).map_err(|e| {
        Problem::Gap(Gap { at: "the first frame".into(), what: format!("sample {first} does not decode: {e}") })
    })?;

    // The tail: the last keyframe and everything after it, decoded forward.
    // One group of pictures rather than the whole file, and it is the
    // difference between proving a keyframe near the end and proving the last
    // frame. A file cut inside its final group of pictures fails here.
    let tail = sample_stream(data, &samples[last..], &avcc)?;
    let frames = h264::p_slice::decode_stream(&tail, h264::p_slice::LoopFilter::On).map_err(|e| {
        Problem::Gap(Gap {
            at: "the last frame".into(),
            what: format!("the last group of pictures, from sample {last}, does not decode: {e}"),
        })
    })?;
    if frames.is_empty() {
        return Err(Problem::Gap(Gap {
            at: "the last frame".into(),
            what: "the last group of pictures decoded to no frames".into(),
        }));
    }
    Ok(Some(mp4::samples_seconds(track)))
}

/// The span of the presentation timestamps in one piece of a transport
/// stream, in seconds. Used to compare a segment against the length the
/// playlist declares for it.
pub fn transport_span(bytes: &[u8]) -> Option<f64> {
    let demux = mpegts::read(bytes).ok()?;
    let lo = demux.packets.iter().filter_map(|p| p.pts).min()?;
    let hi = demux.packets.iter().filter_map(|p| p.pts).max()?;
    Some((hi - lo) as f64 / 90_000.0)
}

/// How long the file is, from whichever reader understands it. The container
/// module knows whole-file layouts; a transport stream carries its own clock.
fn seconds_of(data: &[u8]) -> Option<f64> {
    if let Some(d) = duration::seconds(data) {
        return Some(d);
    }
    if mpegts::detect(data).is_some() {
        let demux = mpegts::read(data).ok()?;
        let first = demux.packets.iter().filter_map(|p| p.pts).min()?;
        let last = demux.packets.iter().filter_map(|p| p.pts).max()?;
        if last > first {
            return Some((last - first) as f64 / 90_000.0);
        }
    }
    None
}

fn sample_stream(data: &[u8], samples: &[mp4::Sample], avcc: &h264::avcc::Avcc) -> Result<Vec<u8>, Problem> {
    let mut out: Vec<u8> = Vec::new();
    for (k, s) in samples.iter().enumerate() {
        let a = s.offset as usize;
        let b = a.saturating_add(s.size as usize);
        if b > data.len() {
            return Err(Problem::Gap(Gap {
                at: format!("byte {b}"),
                what: format!("a sample runs past the {} bytes there are", data.len()),
            }));
        }
        let (sps, pps) = if k == 0 { (avcc.sps.as_slice(), avcc.pps.as_slice()) } else { (&[][..], &[][..]) };
        out.extend_from_slice(&annex_b(&data[a..b], avcc.length_size, sps, pps));
    }
    Ok(out)
}

/// The second attempt: open the file with the reader the converter uses and
/// decode its first and last frame. It costs a whole decode, so it is only
/// the path for a codec the targeted check does not drive.
fn through_the_reader(path: &str, codec: &str) -> Result<Option<f64>, Problem> {
    use crate::codecs::media::video::source::Source;
    let mut src = match Source::open(path) {
        Ok(s) => s,
        Err(e) => {
            return Err(Problem::Cannot(format!(
                "this program has no {codec} decoder for this file, and its own reader could not open it either: {e}"
            )));
        }
    };
    if src.frame_count() == 0 {
        return Err(Problem::Gap(Gap {
            at: "the first frame".into(),
            what: "the file's video track holds no frames".into(),
        }));
    }
    let mut decoded = 0usize;
    let mut last_error: Option<String> = None;
    loop {
        match src.next_frame() {
            Ok(Some(_)) => decoded += 1,
            Ok(None) => break,
            Err(e) => {
                last_error = Some(format!("{e}"));
                break;
            }
        }
    }
    if decoded == 0 {
        return Err(Problem::Gap(Gap {
            at: "the first frame".into(),
            what: last_error.unwrap_or_else(|| "the reader decoded no frames".to_string()),
        }));
    }
    if let Some(e) = last_error {
        return Err(Problem::Gap(Gap {
            at: format!("frame {decoded}"),
            what: format!("the last frame the reader reached does not decode: {e}"),
        }));
    }
    Ok(Some(src.seconds()))
}

fn first_and_last_ts_picture(data: &[u8]) -> Result<Option<f64>, Problem> {
    let demux = mpegts::read(data).map_err(|e| {
        Problem::Gap(Gap { at: "the container".into(), what: format!("does not parse: {e}") })
    })?;
    let Some(v) = demux.streams.iter().position(|s| s.kind == mpegts::Kind::Video) else {
        return Err(Problem::Cannot(
            "the file has no video stream this program recognises, so the first and last frames could not be decoded"
                .to_string(),
        ));
    };
    let label = mpegts::codec_label(demux.streams[v].stream_type);
    if label != "h264" {
        return Err(Problem::Cannot(format!(
            "this program has no {label} decoder for a transport stream, so the first and last frames could not be decoded"
        )));
    }
    let Some(first_pos) = demux.packets.iter().position(|p| p.stream == v && p.key) else {
        return Err(Problem::Gap(Gap {
            at: "the video stream".into(),
            what: "declares no keyframe, so there is no frame that can be decoded on its own".into(),
        }));
    };
    let last_pos = demux.packets.iter().rposition(|p| p.stream == v && p.key).unwrap_or(first_pos);
    let first = &demux.packets[first_pos];
    h264::decode::decode_idr(&first.data).map_err(|e| {
        Problem::Gap(Gap {
            at: "the first frame".into(),
            what: format!("the frame at {} does not decode: {e}", first.pts.unwrap_or(0)),
        })
    })?;
    let mut tail: Vec<u8> = Vec::new();
    for p in demux.packets[last_pos..].iter().filter(|p| p.stream == v) {
        tail.extend_from_slice(&p.data);
    }
    let frames = h264::p_slice::decode_stream(&tail, h264::p_slice::LoopFilter::On).map_err(|e| {
        Problem::Gap(Gap {
            at: "the last frame".into(),
            what: format!("the last group of pictures does not decode: {e}"),
        })
    })?;
    if frames.is_empty() {
        return Err(Problem::Gap(Gap {
            at: "the last frame".into(),
            what: "the last group of pictures decoded to no frames".into(),
        }));
    }
    let span = demux
        .packets
        .iter()
        .filter(|p| p.stream == v)
        .filter_map(|p| p.pts)
        .fold(None::<(i64, i64)>, |acc, t| match acc {
            None => Some((t, t)),
            Some((lo, hi)) => Some((lo.min(t), hi.max(t))),
        })
        .map(|(lo, hi)| (hi - lo) as f64 / 90_000.0);
    Ok(span)
}

/// A stored sample is a run of length-prefixed units; the decoder wants start
/// codes in front of each one, with the parameter sets first.
fn annex_b(sample: &[u8], length_size: usize, sps: &[Vec<u8>], pps: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(sample.len() + 64);
    for s in sps {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(s);
    }
    for p in pps {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(p);
    }
    let mut i = 0;
    while i + length_size <= sample.len() {
        let mut n = 0usize;
        for k in 0..length_size {
            n = (n << 8) | sample[i + k] as usize;
        }
        i += length_size;
        if n == 0 || i + n > sample.len() {
            break;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[i..i + n]);
        i += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_prefixed_sample_becomes_a_start_code_stream_with_the_parameter_sets_first() {
        let sps = vec![vec![0x67u8, 0x42]];
        let pps = vec![vec![0x68u8]];
        let sample = [0u8, 0, 0, 2, 0x65, 0x88, 0, 0, 0, 1, 0x41];
        let out = annex_b(&sample, 4, &sps, &pps);
        assert_eq!(out, vec![0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0, 0, 0, 1, 0x65, 0x88, 0, 0, 0, 1, 0x41]);
    }

    #[test]
    fn a_file_whose_pieces_do_not_add_up_is_partial_before_anything_is_decoded() {
        let dir = std::env::temp_dir().join("sigha-fetch-verify-short");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.bin");
        std::fs::write(&p, b"12345").unwrap();
        let s = check(p.to_str().unwrap(), &Expected::default(), 9).unwrap();
        match s {
            EndState::Partial(part) => assert!(part.gaps[0].what.contains("9 bytes"), "{:?}", part.gaps),
            other => panic!("expected partial, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_the_manifest_said_would_be_longer_is_partial() {
        let dir = std::env::temp_dir().join("sigha-fetch-verify-declared");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.bin");
        std::fs::write(&p, b"12345").unwrap();
        let exp = Expected { bytes: Some(9), ..Expected::default() };
        let s = check(p.to_str().unwrap(), &exp, 5).unwrap();
        assert!(matches!(s, EndState::Partial(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_container_nothing_here_reads_comes_out_unverified_and_never_verified() {
        let dir = std::env::temp_dir().join("sigha-fetch-verify-unknown");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.bin");
        let body = b"not a container at all";
        std::fs::write(&p, body).unwrap();
        let s = check(p.to_str().unwrap(), &Expected::default(), body.len() as u64).unwrap();
        assert!(!s.is_success());
        assert_eq!(s.name(), "unverified");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
