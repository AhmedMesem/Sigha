use crate::refusal::{Refusal, RefusalKind};
use crate::sniff;

pub const NATIVE_OUT: &[&str] = &["wav", "flac", "aac", "m4a"];

const NATIVE_IN: &[&str] = &["wav", "flac", "mp3", "mp2", "ogg", "aac", "m4a", "m4b", "mp4", "m4v", "mkv", "mka", "webm", "flv", "ts", "avi"];

pub fn convert(
    input: &str,
    out: &str,
    in_ext: &str,
    out_ext: &str,
    from_kind: &str,
    start: Option<f64>,
    dur: Option<f64>,
) -> Result<String, Refusal> {
    if !NATIVE_OUT.contains(&out_ext) {
        return Err(Refusal::new(
            RefusalKind::NotImplemented {
                from_ext: in_ext.to_string(),
                from_kind: from_kind.to_string(),
                to_ext: out_ext.to_string(),
            },
            format!(
                "not implemented: .{in_ext} -> .{out_ext}: this build has no {out_ext} encoder, so \
                 nothing was written. In Rust it writes .wav, .flac, .aac and .m4a."
            ),
        ));
    }
    
    let look = sniff::sniff_file(input).map_err(|e| Refusal::unreadable("audio", e))?;
    let s = match &look.sniff {
        Some(s) => s,
        None => {
            return Err(Refusal::unreadable(
                "audio",
                format!("{input}: the first bytes are not a format this build knows"),
            ))
        }
    };
    if !NATIVE_IN.contains(&s.ext) {
        return Err(Refusal::new(
            RefusalKind::NotImplemented {
                from_ext: in_ext.to_string(),
                from_kind: s.kind.to_string(),
                to_ext: out_ext.to_string(),
            },
            format!(
                "not implemented: .{in_ext} -> .{out_ext}: this build has no {} decoder, so nothing \
                 was written. In Rust it decodes WAV, FLAC, MP3, MPEG-1 Layer II, Ogg Vorbis \
                 and AAC-LC (ADTS, MP4/M4A/MKV, TS, AVI).",
                s.format
            ),
        ));
    }
    match crate::codecs::media::audio::convert_file_range(
        input,
        out,
        start,
        dur,
        Some(Box::new(|p: f32| {
            crate::progress::set(0.05 + 0.95 * p, crate::progress::Stage::Encoding);
        })),
    ) {
        Ok(()) => {
            crate::progress::set(1.0, crate::progress::Stage::Encoding);
            crate::stageclock::mark("audio");
            Ok(format!("{input} -> {out}"))
        }
        Err(e) => Err(missing_decoder(&e.to_string(), input, in_ext, out_ext, from_kind)),
    }
}

fn missing_decoder(e: &str, input: &str, in_ext: &str, out_ext: &str, from_kind: &str) -> Refusal {
    let low = e.to_lowercase();
    let gap = |text: String| {
        Refusal::new(
            RefusalKind::NotImplemented {
                from_ext: in_ext.to_string(),
                from_kind: from_kind.to_string(),
                to_ext: out_ext.to_string(),
            },
            text,
        )
    };
    
    if let Some(codec) = crate::codecs::media::audio::undecoded_codec(e) {
        return gap(format!(
            "not implemented: .{in_ext} -> .{out_ext}: this build has no decoder for the {codec} \
             audio track in this file, so nothing was written. It decodes AAC-LC, MP3 and \
             MPEG-1 Layer II in MP4/M4A/MKV and in a transport stream, and copies PCM and FLAC \
             tracks in MKV."
        ));
    }
    if low.contains("no audio track") {
        return gap(format!(
            "not implemented: .{in_ext} -> .{out_ext}: this file has no audio track, so nothing \
             was written."
        ));
    }
    if low.contains("is not aac") || low.contains("unrecognized") {
        return gap(format!(
            "not implemented: .{in_ext} -> .{out_ext}: this build decodes AAC-LC, MP3 and MPEG-1 \
             Layer II inside MP4/M4A/MKV and transport streams and has no decoder for this \
             track, so nothing was written ({e})."
        ));
    }
    Refusal::unreadable("audio", format!("{input}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An .avi whose sound is MP3, through the audio route rather than through
    /// the reader: this is the gate that used to refuse the file before any
    /// reader saw it, so the test is on the route, not on the demuxer.
    ///
    /// The external decoder gives 89,856 samples on this file at 44,100 Hz
    /// mono. This build gives 89,327, which is the same sound 529 samples
    /// shorter: the file states no encoder delay, so only this decoder's own
    /// 528 + 1 sample synthesis delay is skipped and the 576 samples a LAME tag
    /// would have named are kept. That difference is the row in
    /// fixtures/audio/mp3.reference.table, and it is stated here rather than
    /// absorbed so a change in either number is visible.
    ///
    /// Where the 529 goes, measured: this build's output is the external
    /// decoder's samples 529 to 89,856, so the difference is at the head and
    /// the two ends coincide. Aligned that way, 90 of the 89,327 samples differ
    /// and every one of them by a single step, which is the same last-bit spread
    /// the .mp2 fixture shows. So the untagged decision costs the first 529
    /// samples of the external decoder's output, about 12 ms at 44.1 kHz, which
    /// is that decoder's own warm-up, and costs nothing at the tail.
    #[test]
    fn an_avi_whose_sound_is_mp3_converts_to_wav() {
        let input = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/p2/src_avi_mp3.avi");
        let out = std::env::temp_dir().join("sigha-avi-mp3-gate.wav");
        let out_s = out.to_string_lossy().into_owned();
        convert(input, &out_s, "avi", "wav", "video", None, None).expect("an avi with mp3 sound converts");

        let mut src = crate::codecs::media::audio::open_source(&out_s).expect("the wav reads back");
        let mut got: Vec<i32> = Vec::new();
        let mut block = Vec::new();
        loop {
            let n = src.read_block(&mut block, 4096).expect("reads");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&block);
        }
        let ch = src.format().channels().max(1) as usize;
        assert_eq!(src.format().sample_rate, 44_100, "the rate the file states");
        assert_eq!(
            got.len() / ch,
            89_327,
            "the external decoder's 89,856 less the 529 this decoder does not skip without a tag"
        );
        assert_eq!(
            got.iter().map(|v| v.abs()).max().unwrap_or(0),
            3_895,
            "and the peak it gives"
        );
        let _ = std::fs::remove_file(&out);
    }

    /// The other sound codec an AVI can carry here: raw AAC frames that the
    /// format chunk describes and the reader gives an ADTS header. The counts
    /// are again the external decoder's on this file: 90,112 samples at
    /// 44,100 Hz mono, peak 4,277, with 36 of 90,112 samples one step away.
    #[test]
    fn an_avi_whose_sound_is_aac_converts_to_wav() {
        let input = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/p2/src_avi_aac.avi");
        let out = std::env::temp_dir().join("sigha-avi-aac-gate.wav");
        let out_s = out.to_string_lossy().into_owned();
        convert(input, &out_s, "avi", "wav", "video", None, None).expect("an avi with aac sound converts");
        let mut src = crate::codecs::media::audio::open_source(&out_s).expect("the wav reads back");
        let mut got: Vec<i32> = Vec::new();
        let mut block = Vec::new();
        loop {
            let n = src.read_block(&mut block, 4096).expect("reads");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&block);
        }
        let ch = src.format().channels().max(1) as usize;
        assert_eq!(got.len() / ch, 90_112, "the sample count the external decoder gives");
        assert_eq!(got.iter().map(|v| v.abs()).max().unwrap_or(0), 4_277, "and the peak it gives");
        let _ = std::fs::remove_file(&out);
    }
}
