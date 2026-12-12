//! The format table and the selection rule.
//!
//! The table is one row per representation, with what it is made of and what
//! it costs. The rule filters that table in a fixed order and keeps a count of
//! everything it removed, and the sentence it prints is built from those same
//! counts rather than written separately: a reason that is formatted apart
//! from the filter drifts away from it, and then it describes a decision
//! nobody made.
//!
//! The list of codecs this program can decode is read from the codec module
//! at run time, not written down here. The day a decoder lands, the selection
//! widens and the sentence stays true.

use super::end::refuse;
use crate::base::refusal::Res;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// One resource, fetched whole or by byte range.
    Progressive,
    /// A playlist of segments.
    Playlist,
    /// A manifest of representations, each of which is one of the two above.
    Manifest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub bitrate: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub codec: String,
    pub channels: Option<u8>,
    pub sample_rate: Option<u32>,
    pub bitrate: Option<u64>,
    pub lang: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    pub id: String,
    pub protocol: Protocol,
    pub container: String,
    pub video: Option<Video>,
    pub audio: Option<Audio>,
    pub bytes: Option<u64>,
    pub segments: usize,
    /// The method name when the representation is protected.
    pub encrypted: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub format: Format,
    /// The sentence recorded before the first byte moves.
    pub reason: String,
}

/// What this program can decode, as the codec module reports it.
pub struct Caps {
    pub video: &'static [&'static str],
    pub audio: &'static [&'static str],
}

impl Caps {
    pub fn here() -> Caps {
        let d = crate::codecs::media::decoders();
        Caps { video: d.video, audio: d.audio }
    }

    pub fn can_video(&self, codec: &str) -> bool {
        self.video.iter().any(|c| c.eq_ignore_ascii_case(codec))
    }

    pub fn can_audio(&self, codec: &str) -> bool {
        self.audio.iter().any(|c| c.eq_ignore_ascii_case(codec))
    }
}

/// Choose one format from the table and say why, in counts.
pub fn choose(formats: &[Format], caps: &Caps, cap_height: u32) -> Res<Choice> {
    if formats.is_empty() {
        return Err(refuse("nothing to choose from: the manifest listed no representations"));
    }
    let total = formats.len();
    let mut kept: Vec<&Format> = formats.iter().collect();
    let mut dropped: Vec<(usize, String)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    // 1. Protection first: a protected representation is named and removed
    //    before anything is compared on quality.
    let locked: Vec<&Format> = kept.iter().copied().filter(|f| f.encrypted.is_some()).collect();
    if !locked.is_empty() {
        let mut methods: Vec<String> = locked.iter().filter_map(|f| f.encrypted.clone()).collect();
        methods.sort();
        methods.dedup();
        dropped.push((locked.len(), format!("encrypted: {}", methods.join(", "))));
        kept.retain(|f| f.encrypted.is_none());
    }

    // 2. What this program can decode.
    let mut bad_video: Vec<(String, usize)> = Vec::new();
    let mut undeclared = 0usize;
    for f in kept.iter().filter(|f| f.video.is_some()) {
        let codec = &f.video.as_ref().unwrap().codec;
        if codec.is_empty() {
            // A playlist that declares no codec is not a playlist with a codec
            // this program lacks: nothing is known, so nothing is removed, and
            // the check happens after the bytes arrive.
            undeclared += 1;
            continue;
        }
        if !caps.can_video(codec) {
            match bad_video.iter_mut().find(|(c, _)| c == codec) {
                Some((_, n)) => *n += 1,
                None => bad_video.push((codec.clone(), 1)),
            }
        }
    }
    if undeclared > 0 {
        notes.push(format!("{undeclared} declared no codec, so none was filtered"));
    }
    if !bad_video.is_empty() {
        let n: usize = bad_video.iter().map(|(_, n)| n).sum();
        let names: Vec<&str> = bad_video.iter().map(|(c, _)| c.as_str()).collect();
        dropped.push((n, format!("no decoder for {}", names.join(" or "))));
        kept.retain(|f| match &f.video {
            Some(v) => caps.can_video(&v.codec),
            None => true,
        });
    }
    let mut bad_audio: Vec<(String, usize)> = Vec::new();
    for f in kept.iter().filter(|f| f.audio.is_some()) {
        let codec = &f.audio.as_ref().unwrap().codec;
        if !caps.can_audio(codec) {
            match bad_audio.iter_mut().find(|(c, _)| c == codec) {
                Some((_, n)) => *n += 1,
                None => bad_audio.push((codec.clone(), 1)),
            }
        }
    }
    if !bad_audio.is_empty() {
        let n: usize = bad_audio.iter().map(|(_, n)| n).sum();
        let names: Vec<&str> = bad_audio.iter().map(|(c, _)| c.as_str()).collect();
        dropped.push((n, format!("no decoder for the audio: {}", names.join(" or "))));
        kept.retain(|f| match &f.audio {
            Some(a) => caps.can_audio(&a.codec),
            None => true,
        });
    }

    if kept.is_empty() {
        let why: Vec<String> = dropped.iter().map(|(n, w)| format!("{n} dropped ({w})")).collect();
        return Err(refuse(format!(
            "nothing left to fetch: {total} representations, {}",
            why.join(", ")
        )));
    }

    // 3. The resolution cap, unless every representation is above it.
    let above: Vec<&Format> = kept.iter().copied().filter(|f| height_of(f) > cap_height).collect();
    // When the cap is below everything, the cap has nothing to remove and the
    // rule that replaces it is the smallest height, which is the opposite of
    // the usual order. That is a different rule, so it is a flag and not a
    // comment: the sort below reads it.
    let mut smallest_first = false;
    if !above.is_empty() && above.len() < kept.len() {
        dropped.push((above.len(), format!("above the {cap_height}p cap")));
        kept.retain(|f| height_of(f) <= cap_height);
    } else if !above.is_empty() {
        smallest_first = true;
        notes.push(format!(
            "every representation is above the {cap_height}p cap, so the smallest height was taken"
        ));
    }

    // 4. Rank what is left: tallest, then the most video bits, then the
    //    fewest audio bits, then the identifier so the choice is stable.
    kept.sort_by(|a, b| {
        let by_height = if smallest_first {
            height_of(a).cmp(&height_of(b))
        } else {
            height_of(b).cmp(&height_of(a))
        };
        by_height
            .then_with(|| video_bits(b).cmp(&video_bits(a)))
            .then_with(|| audio_bits(a).cmp(&audio_bits(b)))
            .then_with(|| a.id.cmp(&b.id))
    });
    let chosen = kept[0].clone();
    if kept.len() > 1 {
        dropped.push((kept.len() - 1, "lower than the choice at the same size or a lower size".to_string()));
    }

    let mut parts: Vec<String> = dropped.iter().map(|(n, why)| format!("{n} dropped ({why})")).collect();
    if parts.is_empty() {
        parts.push("nothing was dropped".to_string());
    }
    let mut reason = format!(
        "chose {} from {} representations: {}",
        describe(&chosen),
        total,
        parts.join(", ")
    );
    for note in notes {
        reason.push_str("; note: ");
        reason.push_str(&note);
    }
    Ok(Choice { format: chosen, reason })
}

fn height_of(f: &Format) -> u32 {
    f.video.as_ref().map(|v| v.height).unwrap_or(0)
}

fn video_bits(f: &Format) -> u64 {
    f.video.as_ref().and_then(|v| v.bitrate).unwrap_or(0)
}

fn audio_bits(f: &Format) -> u64 {
    f.audio.as_ref().and_then(|a| a.bitrate).unwrap_or(0)
}

/// The chosen row, in the words the reason uses.
pub fn describe(f: &Format) -> String {
    let video = f.video.as_ref().map(|v| {
        let mut s = String::new();
        if v.width > 0 && v.height > 0 {
            s.push_str(&format!("{}x{} ", v.width, v.height));
        }
        if !v.codec.is_empty() {
            s.push_str(&v.codec);
        } else if v.width == 0 {
            s.push_str("a stream the playlist does not describe");
        }
        if let Some(b) = v.bitrate {
            s.push_str(&format!(" {}", rate(b)));
        }
        if let Some(fps) = v.fps {
            s.push_str(&format!(" {fps:.3} fps"));
        }
        s.trim().to_string()
    });
    let audio = f.audio.as_ref().map(|a| {
        format!(
            "{}{}{}",
            a.codec,
            a.bitrate.map(|b| format!(" {}", rate(b))).unwrap_or_default(),
            a.channels.map(|c| format!(" {c} ch")).unwrap_or_default()
        )
    });
    let declares_numbers = f
        .video
        .as_ref()
        .map(|v| v.bitrate.is_some() || v.fps.is_some())
        .unwrap_or(false)
        || f.audio.as_ref().map(|a| a.bitrate.is_some()).unwrap_or(false);
    let mut out = match (video, audio) {
        (Some(v), Some(a)) => format!("{v} with {a}"),
        (Some(v), None) => format!("{v} with no audio track"),
        (None, Some(a)) => format!("{a} (audio only)"),
        (None, None) => "a stream with neither video nor audio".to_string(),
    };

    if declares_numbers {
        out.push_str(" (as the playlist declares them)");
    }
    out
}

/// A rate the playlist states, not one this program measured. The sentence that
/// carries it says whose figure it is, because a declared rate can be wrong and a
/// measured one cannot be wrong in the same way.
fn rate(b: u64) -> String {
    if b >= 1_000_000 {
        format!("{:.1} Mb/s", b as f64 / 1_000_000.0)
    } else if b >= 1000 {
        format!("{} kb/s", b / 1000)
    } else {
        format!("{b} b/s")
    }
}

/// The four-character code a manifest uses, as the name of a decoder here.
/// A manifest names codecs as `avc1.640028`; this program's modules are named
/// `h264`. The mapping is the only place the two vocabularies meet.
pub fn codec_name(spec: &str) -> String {
    let s = spec.trim();
    let head = s.split('.').next().unwrap_or(s);
    let low = head.to_ascii_lowercase();
    match low.as_str() {
        "avc1" | "avc3" => "h264".to_string(),
        "hvc1" | "hev1" => "hevc".to_string(),
        "vp08" => "vp8".to_string(),
        "vp09" => "vp9".to_string(),
        "av01" => "av1".to_string(),
        "mp4v" => "mpeg4".to_string(),
        "ac-3" => "ac3".to_string(),
        "ec-3" => "eac3".to_string(),
        "opus" => "opus".to_string(),
        "flac" => "flac".to_string(),
        "alac" => "alac".to_string(),
        "mp4a" => {
            // The object type tells AAC from MP3 inside the same four
            // characters: 0x40 and its relatives are AAC, 0x69 and 0x6b are
            // MPEG audio.
            let object = s.split('.').nth(1).unwrap_or("");
            match object {
                "69" | "6B" | "6b" => "mp3".to_string(),
                "dd" | "DD" => "vorbis".to_string(),
                _ => "aac".to_string(),
            }
        }
        other => other.to_string(),
    }
}
