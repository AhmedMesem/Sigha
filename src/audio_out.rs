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
