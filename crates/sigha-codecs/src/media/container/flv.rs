//! FLV, read: the tag stream, the description of the file, and the two streams
//! inside it.
//!
//! An FLV is a nine-byte header and then a run of tags. A tag states its type,
//! a timestamp in milliseconds and a body, and the body of a video or audio tag
//! starts with a few bytes that say what the rest is: for H.264, whether this
//! tag is the decoder's configuration or a picture, and for AAC, whether it is
//! the configuration or a frame. The parameter sets and the AAC configuration
//! are therefore not in a track header the way they are in MP4 and Matroska:
//! they arrive as tags of their own, in the stream, before the first picture or
//! frame.
//!
//! Nothing in the file states how many pictures or frames it holds. The
//! duration and the dimensions, when they are stated at all, are in a metadata
//! tag written as AMF values, which is optional and is written by muxers rather
//! than required by the format; everything else has to be counted as the tags
//! go by.

use crate::media::util::{err, Result};

pub const TAG_AUDIO: u8 = 8;
pub const TAG_VIDEO: u8 = 9;
pub const TAG_SCRIPT: u8 = 18;

/// The three signature bytes and nothing else.
///
/// The version is checked in `read` instead, so that a file this build cannot
/// read is refused by name rather than mistaken for a file of another format
/// and refused for the wrong reason.
pub fn detect(d: &[u8]) -> bool {
    d.len() >= 9 && &d[0..3] == b"FLV"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Video,
    Script,
}

/// One of the file's streams, as its tags describe it.
#[derive(Debug)]
pub struct Stream {
    pub kind: Kind,
    /// The codec the tags state, in words a person reads: "h264", "aac", "mp3".
    pub label: String,
    /// The codec identifier as the tag states it, kept because the identifier is
    /// what the format defines and the words are only a reading of it.
    pub codec_id: u8,
    /// The AVC decoder configuration record for a video stream, or the AAC
    /// AudioSpecificConfig for an audio stream, and empty when the file carries
    /// none.
    pub config: Vec<u8>,
    /// The sample rate the AAC configuration states, and zero when the file
    /// states none. An MP3 stream states its rate in its frames rather than in
    /// the tag header, so it is left at zero here.
    pub sample_rate: u32,
    pub channels: u8,
}

/// One picture or one frame, with the tag header already taken off.
#[derive(Debug)]
pub struct Packet {
    /// Index into `Demux::streams`.
    pub stream: usize,
    /// The tag's timestamp, which for a video tag is when the picture is
    /// decoded.
    pub ms: u32,
    /// How far the picture is shown from when it is decoded, which is zero for
    /// every frame of a stream with no B pictures.
    pub composition_ms: i32,
    pub data: Vec<u8>,
}

/// What the metadata tag says about the file, when the file has one.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Meta {
    /// The duration in seconds, as the tag states it.
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<f64>,
    /// The codec identifiers the file states for itself, which are the numbers
    /// the tags carry rather than a second opinion about them.
    pub video_codec_id: Option<f64>,
    pub audio_codec_id: Option<f64>,
}

#[derive(Debug)]
pub struct Demux {
    pub streams: Vec<Stream>,
    pub packets: Vec<Packet>,
    pub meta: Meta,
    /// Tags this reader did not read: a type the format does not define, or a
    /// metadata tag whose values ran off its end.
    pub skipped: usize,
    /// Bytes at the end of the file that do not make a whole tag, which is what
    /// a download that stopped part way through leaves behind.
    pub trailing: usize,
}

/// The name of a video codec identifier, for a message a person reads.
pub fn video_label(id: u8) -> &'static str {
    match id {
        1 => "JPEG",
        2 => "Sorenson H.263",
        3 => "Screen video",
        4 => "On2 VP6",
        5 => "On2 VP6 with alpha",
        6 => "Screen video 2",
        7 => "h264",
        12 => "HEVC",
        _ => "a codec this build does not name",
    }
}

/// The name of a sound format identifier, for a message a person reads.
pub fn audio_label(format: u8) -> &'static str {
    match format {
        0 => "PCM, big-endian",
        1 => "ADPCM",
        2 => "mp3",
        3 => "PCM, little-endian",
        4 | 5 | 6 => "Nellymoser",
        7 => "G.711 A-law",
        8 => "G.711 mu-law",
        10 => "aac",
        11 => "Speex",
        14 => "mp3",
        _ => "a sound format this build does not name",
    }
}

pub fn read(d: &[u8]) -> Result<Demux> {
    if !detect(d) {
        return err("flv: the file does not start with the FLV signature");
    }
    if d[3] != 1 {
        return err(format!(
            "flv: this file states FLV version {}, and version 1 is the one this build reads",
            d[3]
        ));
    }
    let offset = u32::from_be_bytes([d[5], d[6], d[7], d[8]]) as usize;
    if offset < 9 || offset > d.len() {
        return err(format!(
            "flv: the header says the tags start at byte {offset}, and the file is {} bytes",
            d.len()
        ));
    }
    let mut out = Demux {
        streams: Vec::new(),
        packets: Vec::new(),
        meta: Meta::default(),
        skipped: 0,
        trailing: 0,
    };
    let mut at = offset;
    // The header is followed by the size of a tag that does not exist: four
    // bytes of zero in every file written since the format was published. The
    // field is skipped when it is there and read past when it is not, because
    // a file that leaves it out is still a file with tags in it.
    if at + 4 <= d.len() && u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) == 0 {
        at += 4;
    }
    while at < d.len() {
        if at + 11 > d.len() {
            out.trailing = d.len() - at;
            break;
        }
        let tag = d[at];
        let size = u24(&d[at + 1..at + 4]) as usize;
        let ms = u24(&d[at + 4..at + 7]) | ((d[at + 7] as u32) << 24);
        let body_start = at + 11;
        let Some(body) = d.get(body_start..body_start.saturating_add(size)) else {
            out.trailing = d.len() - at;
            break;
        };
        match tag {
            TAG_VIDEO => read_video(&mut out, ms, body)?,
            TAG_AUDIO => read_audio(&mut out, ms, body)?,
            TAG_SCRIPT => {
                if !read_script(&mut out.meta, body) {
                    out.skipped += 1;
                }
            }
            _ => out.skipped += 1,
        }
        at = body_start + size;
        // Each tag is followed by its own size again, four bytes, which is what
        // lets a player walk backwards through a file. The value is not read:
        // the walk forward is what this reader does, and a file whose sizes
        // disagree with their tags is read by the tags.
        if at + 4 <= d.len() {
            at += 4;
        } else {
            break;
        }
    }
    Ok(out)
}

fn read_video(out: &mut Demux, ms: u32, body: &[u8]) -> Result<()> {
    let Some(&first) = body.first() else {
        return err("flv: a video tag carries no body");
    };
    let codec = first & 0x0f;
    let index = stream_index(out, Kind::Video, codec, video_label(codec));
    if codec != 7 {
        // The frame type is the top nibble and this build does not decode the
        // picture either way; the bytes are kept so that a file whose stream is
        // one this build cannot read is refused by name with a count to it.
        out.packets.push(Packet { stream: index, ms, composition_ms: 0, data: body[1..].to_vec() });
        return Ok(());
    }
    // An H.264 tag states in its second byte what it holds: the decoder
    // configuration record, a picture, or the end of the sequence. Only a
    // picture is a picture.
    let Some(&holds) = body.get(1) else {
        return err("flv: an H.264 video tag ends before it says what it holds");
    };
    match holds {
        0 => {
            if out.streams[index].config.is_empty() {
                out.streams[index].config = body.get(5..).unwrap_or(&[]).to_vec();
            }
        }
        1 => {
            let Some(ct) = body.get(2..5) else {
                return err("flv: an H.264 picture tag ends inside its composition time");
            };
            out.packets.push(Packet {
                stream: index,
                ms,
                composition_ms: i24(ct),
                data: body[5..].to_vec(),
            });
        }
        // The end of the sequence says the stream stops here. It holds no
        // picture, so it is read and dropped rather than counted as skipped.
        2 => {}
        other => {
            return err(format!(
                "flv: an H.264 video tag says it holds {other}, and 0, 1 and 2 are the values the \
                 format defines"
            ))
        }
    }
    Ok(())
}

fn read_audio(out: &mut Demux, ms: u32, body: &[u8]) -> Result<()> {
    let Some(&first) = body.first() else {
        return err("flv: an audio tag carries no body");
    };
    let format = first >> 4;
    let index = stream_index(out, Kind::Audio, format, audio_label(format));
    if format != 10 {
        // Every sound format but AAC puts its frames straight after the tag
        // header, with nothing saying what they are: MP3 frames describe
        // themselves and the rest are not read here.
        out.packets.push(Packet { stream: index, ms, composition_ms: 0, data: body[1..].to_vec() });
        return Ok(());
    }
    let Some(&holds) = body.get(1) else {
        return err("flv: an AAC audio tag ends before it says what it holds");
    };
    match holds {
        0 => {
            let config = body[2..].to_vec();
            if let Some((rate, channels)) = asc_rate_channels(&config) {
                out.streams[index].sample_rate = rate;
                out.streams[index].channels = channels;
            }
            if out.streams[index].config.is_empty() {
                out.streams[index].config = config;
            }
        }
        1 => out.packets.push(Packet {
            stream: index,
            ms,
            composition_ms: 0,
            data: body[2..].to_vec(),
        }),
        other => {
            return err(format!(
                "flv: an AAC audio tag says it holds {other}, and 0 and 1 are the values the \
                 format defines"
            ))
        }
    }
    Ok(())
}

fn stream_index(out: &mut Demux, kind: Kind, codec_id: u8, label: &str) -> usize {
    if let Some(i) = out.streams.iter().position(|s| s.kind == kind) {
        return i;
    }
    out.streams.push(Stream {
        kind,
        label: label.to_string(),
        codec_id,
        config: Vec::new(),
        sample_rate: 0,
        channels: 0,
    });
    out.streams.len() - 1
}

/// The metadata tag, as far as the values this build uses.
///
/// The tag is AMF: a name, then an array of named values. Only the values a
/// reader here uses are kept, and the rest are stepped over by their own type
/// so that a tag carrying a thumbnail or a keyframe table still ends where it
/// says it does.
fn read_script(meta: &mut Meta, body: &[u8]) -> bool {
    let mut a = Amf { d: body, at: 0 };
    match a.value(0) {
        // A cue point or a keyframe table is a tag of its own, not the file's
        // description, and reading it as one would be reading the wrong thing.
        Some(Value::Str(name)) if name == "onMetaData" => {}
        Some(_) => return true,
        None => return false,
    }
    let Some(marker) = a.byte() else {
        return false;
    };
    match marker {
        0x08 => {
            if a.u32().is_none() {
                return false;
            }
        }
        0x03 => {}
        _ => return false,
    }
    loop {
        let Some(key) = a.string() else {
            return false;
        };
        if key.is_empty() {
            // An object ends with a key of no length and a marker after it. A
            // file that stops at the empty key has nothing left to read, and
            // what it already stated stands.
            let _ = a.byte();
            return true;
        }
        let Some(v) = a.value(1) else {
            return false;
        };
        match &v {
            Value::Number(n) => match key.as_str() {
                "duration" => meta.duration = Some(*n),
                "width" => meta.width = Some(*n as u32),
                "height" => meta.height = Some(*n as u32),
                "framerate" => meta.frame_rate = Some(*n),
                "videocodecid" => meta.video_codec_id = Some(*n),
                "audiocodecid" => meta.audio_codec_id = Some(*n),
                _ => {}
            },
            // Some muxers state the duration as a string of digits.
            Value::Str(s) => {
                if key == "duration" {
                    if let Ok(n) = s.parse::<f64>() {
                        meta.duration = Some(n);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The sample rate and channel count an AAC AudioSpecificConfig states.
///
/// The configuration is five bits of object type, four of sample rate index and
/// four of channel configuration, with two escapes: object type 31 continues in
/// six more bits, and rate index 15 states the rate as twenty-four bits.
pub fn asc_rate_channels(cfg: &[u8]) -> Option<(u32, u8)> {
    let mut b = Bits { d: cfg, pos: 0 };
    let mut object = b.get(5)?;
    if object == 31 {
        object = 32 + b.get(6)?;
    }
    let _ = object;
    let index = b.get(4)? as usize;
    let rate = if index == 15 {
        b.get(24)?
    } else {
        *crate::media::audio::aac::SAMPLE_RATES.get(index)?
    };
    let channels = b.get(4)? as u8;
    Some((rate, channels))
}

enum Value {
    Number(f64),
    Str(String),
    Other,
}

struct Amf<'a> {
    d: &'a [u8],
    at: usize,
}

impl<'a> Amf<'a> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.d.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.d.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f64(&mut self) -> Option<f64> {
        let b = self.take(8)?;
        Some(f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        let b = self.take(n)?;
        Some(String::from_utf8_lossy(b).to_string())
    }
    fn value(&mut self, depth: u8) -> Option<Value> {
        // A value that holds values could hold itself; the depth stops a file
        // that says so from running this reader out of stack.
        if depth > 8 {
            return None;
        }
        match self.byte()? {
            0x00 => Some(Value::Number(self.f64()?)),
            0x01 => {
                self.byte()?;
                Some(Value::Other)
            }
            0x02 => Some(Value::Str(self.string()?)),
            0x03 => {
                self.pairs(depth)?;
                Some(Value::Other)
            }
            0x05 | 0x06 => Some(Value::Other),
            0x07 => {
                self.u16()?;
                Some(Value::Other)
            }
            0x08 => {
                self.u32()?;
                self.pairs(depth)?;
                Some(Value::Other)
            }
            0x0a => {
                let n = self.u32()?.min(4096);
                for _ in 0..n {
                    self.value(depth + 1)?;
                }
                Some(Value::Other)
            }
            0x0b => {
                self.f64()?;
                self.take(2)?;
                Some(Value::Other)
            }
            0x0c => {
                let n = self.u32()? as usize;
                let b = self.take(n)?;
                Some(Value::Str(String::from_utf8_lossy(b).to_string()))
            }
            _ => None,
        }
    }
    fn pairs(&mut self, depth: u8) -> Option<()> {
        loop {
            let key = self.string()?;
            if key.is_empty() {
                self.byte()?;
                return Some(());
            }
            self.value(depth + 1)?;
        }
    }
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn get(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.d.get(self.pos / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - (self.pos % 8))) & 1);
            self.pos += 1;
        }
        Some(v)
    }
}

fn u24(b: &[u8]) -> u32 {
    u32::from_be_bytes([0, b[0], b[1], b[2]])
}

fn i24(b: &[u8]) -> i32 {
    let v = u24(b) as i32;
    if v & 0x80_0000 != 0 {
        v - 0x100_0000
    } else {
        v
    }
}

#[cfg(test)]
mod flv_tests {
    use super::*;

    /// A tag with a body, its own size and the size repeated after it, which is
    /// the shape every tag in a file has.
    fn tag(kind: u8, ms: u32, body: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.push(kind);
        let n = body.len() as u32;
        v.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
        v.extend_from_slice(&[(ms >> 16) as u8, (ms >> 8) as u8, ms as u8, (ms >> 24) as u8]);
        v.extend_from_slice(&[0, 0, 0]);
        v.extend_from_slice(body);
        v.extend_from_slice(&(11 + n).to_be_bytes());
        v
    }

    fn header() -> Vec<u8> {
        let mut v = vec![b'F', b'L', b'V', 1, 0x05];
        v.extend_from_slice(&9u32.to_be_bytes());
        v.extend_from_slice(&0u32.to_be_bytes());
        v
    }

    fn avc_config_tag() -> Vec<u8> {
        // The configuration record of the parameter sets this build parses:
        // version, profile, compatibility, level, a four-byte length size, one
        // SPS and one PPS.
        let mut cfg = vec![1, 0x42, 0xc0, 0x1e, 0xff, 0xe1];
        let sps = [0x67u8, 0x42, 0xc0, 0x1e, 0x8c, 0x8d, 0x40];
        cfg.extend_from_slice(&(sps.len() as u16).to_be_bytes());
        cfg.extend_from_slice(&sps);
        cfg.push(1);
        let pps = [0x68u8, 0xce, 0x3c, 0x80];
        cfg.extend_from_slice(&(pps.len() as u16).to_be_bytes());
        cfg.extend_from_slice(&pps);
        let mut body = vec![0x17, 0, 0, 0, 0];
        body.extend_from_slice(&cfg);
        tag(TAG_VIDEO, 0, &body)
    }

    fn avc_picture_tag(ms: u32, composition: i32, payload: &[u8]) -> Vec<u8> {
        let c = composition.to_be_bytes();
        let mut body = vec![0x27, 1, c[1], c[2], c[3]];
        body.extend_from_slice(payload);
        tag(TAG_VIDEO, ms, &body)
    }

    fn aac_config_tag() -> Vec<u8> {
        // AAC-LC, 44100 Hz, mono: object type 2, rate index 4, one channel.
        tag(TAG_AUDIO, 0, &[0xaf, 0, 0x12, 0x08])
    }

    fn aac_frame_tag(ms: u32) -> Vec<u8> {
        tag(TAG_AUDIO, ms, &[0xaf, 1, 0x21, 0x00, 0x11])
    }

    fn metadata_tag() -> Vec<u8> {
        let mut b = Vec::new();
        b.push(0x02);
        b.extend_from_slice(&(10u16).to_be_bytes());
        b.extend_from_slice(b"onMetaData");
        b.push(0x08);
        b.extend_from_slice(&2u32.to_be_bytes());
        for (k, v) in [("duration", 2.25f64), ("framerate", 10.0)] {
            b.extend_from_slice(&(k.len() as u16).to_be_bytes());
            b.extend_from_slice(k.as_bytes());
            b.push(0x00);
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend_from_slice(&[0, 0, 0x09]);
        tag(TAG_SCRIPT, 0, &b)
    }

    fn a_file() -> Vec<u8> {
        let mut d = header();
        d.extend_from_slice(&metadata_tag());
        d.extend_from_slice(&avc_config_tag());
        d.extend_from_slice(&avc_picture_tag(0, 0, &[0, 0, 0, 2, 0x09, 0xf0]));
        d.extend_from_slice(&avc_picture_tag(100, 40, &[0, 0, 0, 2, 0x09, 0xf0]));
        d.extend_from_slice(&aac_config_tag());
        d.extend_from_slice(&aac_frame_tag(23));
        d
    }

    #[test]
    fn the_tags_are_read_into_their_streams() {
        let d = read(&a_file()).expect("a file of tags is read");
        assert_eq!(d.streams.len(), 2, "one video stream and one audio stream");
        assert_eq!(d.streams[0].kind, Kind::Video);
        assert_eq!(d.streams[0].label, "h264");
        assert!(!d.streams[0].config.is_empty(), "the sequence header is the config");
        assert_eq!(d.streams[1].kind, Kind::Audio);
        assert_eq!(d.streams[1].label, "aac");
        assert_eq!(d.streams[1].sample_rate, 44100);
        assert_eq!(d.streams[1].channels, 1);
        assert_eq!(d.packets.len(), 3, "two pictures and one frame");
        assert_eq!(d.packets[0].ms, 0);
        assert_eq!(d.packets[1].ms, 100);
        assert_eq!(d.packets[1].composition_ms, 40, "a picture can be shown after it is decoded");
        assert_eq!(d.packets[2].data, vec![0x21, 0x00, 0x11], "the tag header is taken off the frame");
        assert_eq!(d.skipped, 0);
        assert_eq!(d.trailing, 0);
    }

    #[test]
    fn the_metadata_tag_states_the_duration_and_the_rate() {
        let d = read(&a_file()).expect("a file of tags is read");
        assert_eq!(d.meta.duration, Some(2.25));
        assert_eq!(d.meta.frame_rate, Some(10.0));
    }

    #[test]
    fn a_tag_that_runs_past_the_end_of_the_file_is_counted_rather_than_read() {
        // Four bytes off the end takes away the size field that follows the
        // last tag, which is a size and not content: every frame is still
        // there, so every frame is still read.
        let mut whole = a_file();
        let n = whole.len();
        whole.truncate(n - 4);
        let out = read(&whole).expect("a file that stops after its last frame is still read");
        assert_eq!(out.packets.len(), 3);
        assert_eq!(out.trailing, 0, "the size field is not content");

        // Eight bytes off the end takes away half of the last frame, which is
        // a tag that runs past the end of the file: it is counted, not read.
        let mut cut = a_file();
        cut.truncate(n - 8);
        let out = read(&cut).expect("a file that stops part way through is still read");
        assert_eq!(out.packets.len(), 2, "the frame that is not all there is not a frame");
        assert!(out.trailing > 0, "the bytes that do not make a tag are counted");
    }

    #[test]
    fn a_file_that_is_not_an_flv_is_not_detected() {
        assert!(!detect(b"RIFF"));
        assert!(!detect(b"\x1a\x45\xdf\xa3"));
        assert!(detect(&header()));
    }

    #[test]
    fn a_version_this_build_does_not_read_is_refused_by_its_version() {
        let mut d = a_file();
        d[3] = 2;
        let e = read(&d).expect_err("version 2 is not version 1");
        assert!(e.to_string().contains("version 2"), "{e}");
    }

    #[test]
    fn a_stream_with_no_configuration_says_so_by_having_none() {
        let mut d = header();
        d.extend_from_slice(&avc_picture_tag(0, 0, &[0, 0, 0, 2, 0x09, 0xf0]));
        let out = read(&d).expect("a file with no sequence header is still a file of tags");
        assert_eq!(out.streams[0].label, "h264");
        assert!(out.streams[0].config.is_empty());
    }

    #[test]
    fn a_cue_point_tag_is_not_the_files_description() {
        let mut b = Vec::new();
        b.push(0x02);
        b.extend_from_slice(&(10u16).to_be_bytes());
        b.extend_from_slice(b"onCuePoint");
        b.push(0x03);
        b.extend_from_slice(&[0, 0, 0x09]);
        let mut d = header();
        d.extend_from_slice(&tag(TAG_SCRIPT, 0, &b));
        let out = read(&d).expect("a cue point is read and carries nothing");
        assert_eq!(out.meta, Meta::default());
        assert_eq!(out.skipped, 0, "the tag was read, and it says nothing about the file");
    }
}
