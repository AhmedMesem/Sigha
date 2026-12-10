use crate::enc::mp4_write::{AudioSample, Sample};
use crate::media::util::{err, Result};

// One tick per nanosecond. A frame at 30 fps lasts 33,333,333.33 ns, so no
// coarser tick can hold it: with the old millisecond tick every frame was
// rounded to 33 or 34 ms, the rounding accumulated, and a 0.5 s cut came back
// 1 ms long. Nanoseconds keep every sample time within a third of a nanosecond
// of the truth, and the frame times this writer is given are already in ns.
// The cost is that a cluster spans 32,767 ticks, which is 32.767 us, so a
// cluster carries one block; at 30 fps that is about 25 bytes a frame.
const SCALE_NS: u64 = 1;

const MAX_BLOCK_OFFSET: i64 = i16::MAX as i64;

#[derive(Clone, Debug)]
pub struct VideoTrack {
    
    pub codec_id: String,
    
    pub codec_private: Vec<u8>,
    pub width: u32,
    pub height: u32,
    
    pub timescale: u32,
    
    pub default_duration_ns: u64,
}

#[derive(Clone, Debug)]
pub struct AudioTrack {
    
    pub codec_id: String,
    
    pub codec_private: Vec<u8>,
    
    pub sample_rate: f64,
    pub channels: u8,
    pub bit_depth: u8,
    
    /// How many nanoseconds of the first block are the encoder's own delay
    /// rather than sound.
    ///
    /// An AAC encoder hands out one block of priming before the first real
    /// sample, and a player that is not told to skip it starts the sound a
    /// frame early. Matroska states the delay in the track entry, in
    /// nanoseconds, and a player subtracts it; MP4 states the same number as
    /// the edit list's media time. Zero means the stream starts on its first
    /// sample, which is what a carried stream with no stated delay says.
    pub codec_delay_ns: u64,
}

#[derive(Clone)]
struct Block {
    track: u64,
    time_ns: i64,
    key: bool,
    bytes: Vec<u8>,
}

pub struct MkvWriter {
    doctype: &'static str,
    video: Option<VideoTrack>,
    samples: Vec<Sample>,
    audio: Option<AudioTrack>,
    audio_samples: Vec<AudioSample>,
}

impl Default for MkvWriter {
    fn default() -> Self {
        MkvWriter::new()
    }
}

impl MkvWriter {
    
    pub fn new() -> MkvWriter {
        MkvWriter { doctype: "matroska", video: None, samples: Vec::new(), audio: None, audio_samples: Vec::new() }
    }

    pub(crate) fn with_doctype(doctype: &'static str) -> MkvWriter {
        MkvWriter { doctype, ..MkvWriter::new() }
    }

    pub fn set_video(&mut self, spec: VideoTrack) -> Result<()> {
        if self.video.is_some() {
            return err("mkv_write: more than one video track; this writer carries one");
        }
        if spec.timescale == 0 {
            return err("mkv_write: a timescale of zero makes every timestamp undefined");
        }
        if spec.width == 0 || spec.height == 0 {
            return err(format!(
                "mkv_write: a track of {}x{} has no picture to show", spec.width, spec.height));
        }
        if spec.codec_id.is_empty() {
            return err("mkv_write: a video track with no codec id cannot be played");
        }
        self.video = Some(spec);
        Ok(())
    }

    pub fn set_audio(&mut self, spec: AudioTrack) -> Result<()> {
        if self.audio.is_some() {
            return err("mkv_write: a second audio track; this writer carries one");
        }
        if !(spec.sample_rate > 0.0) || !spec.sample_rate.is_finite() {
            return err("mkv_write: an audio sample rate of zero makes every audio timestamp undefined");
        }
        if spec.channels == 0 {
            return err("mkv_write: an audio track with no channels has nothing to play");
        }
        if spec.codec_id.is_empty() {
            return err("mkv_write: an audio track with no codec id cannot be played");
        }
        self.audio = Some(spec);
        Ok(())
    }

    pub fn push(&mut self, s: Sample) -> Result<()> {
        if self.video.is_none() {
            return err("mkv_write: a video sample arrived before the video track was declared");
        }
        if s.bytes.is_empty() {
            return err("mkv_write: an empty video sample would be a block with no frame in it");
        }
        if s.duration == 0 {
            return err("mkv_write: a sample with a zero duration would put every later frame at the same time");
        }
        self.samples.push(s);
        Ok(())
    }

    pub fn push_audio(&mut self, s: AudioSample) -> Result<()> {
        if self.audio.is_none() {
            return err("mkv_write: an audio sample arrived before the audio track was declared");
        }
        if s.bytes.is_empty() {
            return err("mkv_write: an empty audio sample would be a block with no frame in it");
        }
        if s.duration == 0 {
            return err("mkv_write: an audio sample with a zero duration would put every later frame at the same time");
        }
        self.audio_samples.push(s);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn finish(&self) -> Result<Vec<u8>> {
        let video = self.video.as_ref().ok_or_else(||
            crate::media::util::MediaError("mkv_write: a file needs a video track".into()))?;
        if self.samples.is_empty() {
            return err("mkv_write: no video samples; a file with an empty track is not a video");
        }
        let blocks = self.blocks()?;

        let mut tracks_body = Vec::new();
        tracks_body.extend(el(ID_TRACK_ENTRY, &video_entry(video)));
        if let Some(a) = &self.audio {
            tracks_body.extend(el(ID_TRACK_ENTRY, &audio_entry(a)));
        }
        let tracks = el(ID_TRACKS, &tracks_body);

        let clusters = self.clusters(&blocks);
        
        let video_end = {
            let t: u64 = self.samples.iter().map(|s| s.duration as u64).sum();
            t as f64 * 1e9 / video.timescale as f64
        };
        let audio_end = match &self.audio {
            Some(a) => {
                let t: u64 = self.audio_samples.iter().map(|s| s.duration as u64).sum();
                t as f64 * 1e9 / a.sample_rate
            }
            None => 0.0,
        };
        // Duration is written in the segment's own ticks, which are nanoseconds.
        let duration_ticks = video_end.max(audio_end);
        let info = el(ID_INFO, &[
            uint_el(ID_TIMECODE_SCALE, SCALE_NS),
            string_el(ID_MUXING_APP, "sigha"),
            string_el(ID_WRITING_APP, "sigha"),
            float_el(ID_DURATION, duration_ticks),
        ].concat());

        let mut segment = Vec::new();
        segment.extend(info);
        segment.extend(tracks);
        segment.extend(clusters);
        let mut out = ebml_header(self.doctype);
        out.extend(el(ID_SEGMENT, &segment));
        Ok(out)
    }

    fn blocks(&self) -> Result<Vec<Block>> {
        let video = self.video.as_ref().expect("checked in finish");
        let mut video_blocks: Vec<Block> = Vec::with_capacity(self.samples.len());
        let mut t: u64 = 0;
        for s in &self.samples {
            let pts = t as i64 + s.cts as i64;
            let ns = pts * 1_000_000_000 / video.timescale as i64;
            video_blocks.push(Block { track: 1, time_ns: ns, key: s.sync, bytes: s.bytes.clone() });
            t += s.duration as u64;
        }
        let mut audio_blocks: Vec<Block> = Vec::with_capacity(self.audio_samples.len());
        if let Some(a) = &self.audio {
            let mut at: u64 = 0;
            for s in &self.audio_samples {
                let ns = (at as f64 * 1e9 / a.sample_rate).round() as i64;
                audio_blocks.push(Block { track: 2, time_ns: ns, key: true, bytes: s.bytes.clone() });
                at += s.duration as u64;
            }
        }
        let mut out = Vec::with_capacity(video_blocks.len() + audio_blocks.len());
        let (mut i, mut j) = (0usize, 0usize);
        while i < video_blocks.len() || j < audio_blocks.len() {
            let take_video = match (video_blocks.get(i), audio_blocks.get(j)) {
                (Some(v), Some(a)) => v.time_ns <= a.time_ns,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            if take_video {
                out.push(video_blocks[i].clone());
                i += 1;
            } else {
                out.push(audio_blocks[j].clone());
                j += 1;
            }
        }
        Ok(out)
    }

    fn clusters(&self, blocks: &[Block]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < blocks.len() {
            let mut j = i + 1;
            while j < blocks.len() && !(blocks[j].track == 1 && blocks[j].key) {
                j += 1;
            }
            let time = |k: usize| to_ticks(blocks[k].time_ns);
            let (mut lo, mut hi) = (time(i), time(i));
            for k in i..j { lo = lo.min(time(k)); hi = hi.max(time(k)); }
            
            while j > i + 1 && hi.saturating_sub(lo.max(0)) > MAX_BLOCK_OFFSET {
                j -= 1;
                let (mut l, mut h) = (time(i), time(i));
                for k in i..j { l = l.min(time(k)); h = h.max(time(k)); }
                lo = l;
                hi = h;
            }
            let start = lo.max(0);
            let mut body = uint_el(ID_CLUSTER_TIMECODE, start as u64);
            for (k, blk) in blocks.iter().enumerate().take(j).skip(i) {
                let rel = time(k) - start;
                body.extend(simple_block(blk.track, rel as i16, blk.key, &blk.bytes));
            }
            out.extend(el(ID_CLUSTER, &body));
            i = j;
        }
        out
    }
}

fn to_ticks(ns: i64) -> i64 {
    (ns + SCALE_NS as i64 / 2).div_euclid(SCALE_NS as i64)
}

const ID_EBML: u64 = 0x1A45DFA3;
const ID_EBML_VERSION: u64 = 0x4286;
const ID_EBML_READ_VERSION: u64 = 0x42F7;
const ID_EBML_MAX_ID_LENGTH: u64 = 0x42F2;
const ID_EBML_MAX_SIZE_LENGTH: u64 = 0x42F3;
const ID_DOC_TYPE: u64 = 0x4282;
const ID_DOC_TYPE_VERSION: u64 = 0x4287;
const ID_DOC_TYPE_READ_VERSION: u64 = 0x4285;
const ID_SEGMENT: u64 = 0x18538067;
const ID_INFO: u64 = 0x1549A966;
const ID_TIMECODE_SCALE: u64 = 0x2AD7B1;
const ID_DURATION: u64 = 0x4489;
const ID_MUXING_APP: u64 = 0x4D80;
const ID_WRITING_APP: u64 = 0x5741;
const ID_TRACKS: u64 = 0x1654AE6B;
const ID_TRACK_ENTRY: u64 = 0xAE;
const ID_TRACK_NUMBER: u64 = 0xD7;
const ID_TRACK_UID: u64 = 0x73C5;
const ID_TRACK_TYPE: u64 = 0x83;
const ID_FLAG_LACING: u64 = 0x9C;
const ID_CODEC_ID: u64 = 0x86;
const ID_CODEC_PRIVATE: u64 = 0x63A2;
const ID_DEFAULT_DURATION: u64 = 0x23E383;
const ID_VIDEO: u64 = 0xE0;
const ID_PIXEL_WIDTH: u64 = 0xB0;
const ID_PIXEL_HEIGHT: u64 = 0xBA;
const ID_AUDIO: u64 = 0xE1;
const ID_SAMPLING_FREQ: u64 = 0xB5;
const ID_CHANNELS: u64 = 0x9F;
const ID_BIT_DEPTH: u64 = 0x6264;
const ID_CODEC_DELAY: u64 = 0x56AA;
const ID_CLUSTER: u64 = 0x1F43B675;
const ID_CLUSTER_TIMECODE: u64 = 0xE7;
const ID_SIMPLE_BLOCK: u64 = 0xA3;

fn id_bytes(id: u64) -> Vec<u8> {
    let mut n = 8 - (id.leading_zeros() as usize / 8);
    if n == 0 { n = 1; }
    (0..n).rev().map(|i| ((id >> (i * 8)) & 0xFF) as u8).collect()
}

/// The size of an element, as a variable-length integer.
///
/// The all-ones value of every length is reserved by EBML for "unknown size",
/// so a size that would land on it takes the next length up: a body of 127
/// bytes is written as 0x40 0x7F, not as 0xFF, because 0xFF says the element's
/// size is not stated at all. A block of exactly 127 bytes used to be written
/// that way, and a reader that honours the format then has to hunt for the end
/// of the element; ffmpeg's demuxer reports it as "unknown-sized element inside
/// parent with finite size" and loses the picture it holds.
fn size_bytes(n: u64) -> Vec<u8> {
    for len in 1..=8usize {
        let bits = 7 * len;
        if bits >= 64 || n < (1u64 << bits) - 1 {
            let marker = 1u64 << bits;
            let v = marker | n;
            return (0..len).rev().map(|i| ((v >> (i * 8)) & 0xFF) as u8).collect();
        }
    }
    unreachable!("an eight-byte size holds any u64")
}

fn el(id: u64, body: &[u8]) -> Vec<u8> {
    let mut v = id_bytes(id);
    v.extend(size_bytes(body.len() as u64));
    v.extend_from_slice(body);
    v
}

fn uint_el(id: u64, v: u64) -> Vec<u8> {
    let bytes = v.to_be_bytes();
    let first = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len() - 1);
    el(id, &bytes[first..])
}

fn string_el(id: u64, s: &str) -> Vec<u8> {
    el(id, s.as_bytes())
}

fn float_el(id: u64, v: f64) -> Vec<u8> {
    el(id, &v.to_be_bytes())
}

fn ebml_header(doctype: &str) -> Vec<u8> {
    let body = [
        uint_el(ID_EBML_VERSION, 1),
        uint_el(ID_EBML_READ_VERSION, 1),
        uint_el(ID_EBML_MAX_ID_LENGTH, 4),
        uint_el(ID_EBML_MAX_SIZE_LENGTH, 8),
        string_el(ID_DOC_TYPE, doctype),
        uint_el(ID_DOC_TYPE_VERSION, 2),
        uint_el(ID_DOC_TYPE_READ_VERSION, 2),
    ].concat();
    el(ID_EBML, &body)
}

fn video_entry(v: &VideoTrack) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(uint_el(ID_TRACK_NUMBER, 1));
    b.extend(uint_el(ID_TRACK_UID, 1));
    b.extend(uint_el(ID_TRACK_TYPE, 1));
    b.extend(uint_el(ID_FLAG_LACING, 0));
    b.extend(string_el(ID_CODEC_ID, &v.codec_id));
    if !v.codec_private.is_empty() {
        b.extend(el(ID_CODEC_PRIVATE, &v.codec_private));
    }
    if v.default_duration_ns > 0 {
        b.extend(uint_el(ID_DEFAULT_DURATION, v.default_duration_ns));
    }
    let video = [uint_el(ID_PIXEL_WIDTH, v.width as u64), uint_el(ID_PIXEL_HEIGHT, v.height as u64)].concat();
    b.extend(el(ID_VIDEO, &video));
    b
}

fn audio_entry(a: &AudioTrack) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(uint_el(ID_TRACK_NUMBER, 2));
    b.extend(uint_el(ID_TRACK_UID, 2));
    b.extend(uint_el(ID_TRACK_TYPE, 2));
    b.extend(uint_el(ID_FLAG_LACING, 0));
    b.extend(string_el(ID_CODEC_ID, &a.codec_id));
    if !a.codec_private.is_empty() {
        b.extend(el(ID_CODEC_PRIVATE, &a.codec_private));
    }
    let mut audio = float_el(ID_SAMPLING_FREQ, a.sample_rate);
    audio.extend(uint_el(ID_CHANNELS, a.channels as u64));
    if a.bit_depth > 0 {
        audio.extend(uint_el(ID_BIT_DEPTH, a.bit_depth as u64));
    }
    b.extend(el(ID_AUDIO, &audio));
    if a.codec_delay_ns > 0 {
        b.extend(uint_el(ID_CODEC_DELAY, a.codec_delay_ns));
    }
    b
}

fn simple_block(track: u64, rel: i16, key: bool, bytes: &[u8]) -> Vec<u8> {
    let mut b = size_bytes(track);
    b.extend_from_slice(&rel.to_be_bytes());
    b.push(if key { 0x80 } else { 0x00 });
    b.extend_from_slice(bytes);
    el(ID_SIMPLE_BLOCK, &b)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn a_size_that_would_read_as_unknown_takes_a_longer_one() {
        assert_eq!(size_bytes(126), vec![0xFE], "the largest size one byte can state");
        assert_eq!(size_bytes(127), vec![0x40, 0x7F], "0xFF would say the size is not stated");
        assert_eq!(size_bytes(16382), vec![0x7F, 0xFE]);
        assert_eq!(size_bytes(16383), vec![0x20, 0x3F, 0xFF]);
        // And an element of that body length is written with the longer size.
        let body = vec![0u8; 127];
        let e = el(ID_SIMPLE_BLOCK, &body);
        assert_eq!(&e[1..3], &[0x40, 0x7F], "{:02x?}", &e[..8]);
    }

    fn video() -> VideoTrack {
        VideoTrack {
            codec_id: "V_MPEG4/ISO/AVC".to_string(),
            codec_private: vec![0x01, 0x42, 0xc0, 0x0a],
            width: 64,
            height: 48,
            timescale: 90000,
            default_duration_ns: 100_000_000,
        }
    }

    fn audio(delay_ns: u64) -> AudioTrack {
        AudioTrack {
            codec_id: "A_AAC".to_string(),
            codec_private: vec![0x12, 0x08, 0x56, 0xe5, 0x00],
            sample_rate: 44100.0,
            channels: 1,
            bit_depth: 0,
            codec_delay_ns: delay_ns,
        }
    }

    fn file_with_sound(delay_ns: u64) -> Vec<u8> {
        let mut w = MkvWriter::new();
        w.set_video(video()).unwrap();
        w.set_audio(audio(delay_ns)).unwrap();
        for i in 0..4u32 {
            w.push(Sample { bytes: vec![0x65, i as u8, 0x22], duration: 9000, cts: 0, sync: i == 0 })
                .unwrap();
            w.push_audio(AudioSample::new(vec![0xa0 | i as u8; 20], 1024)).unwrap();
            w.push_audio(AudioSample::new(vec![0xb0 | i as u8; 20], 1024)).unwrap();
        }
        w.finish().unwrap()
    }

    /// The sound is in the file, and a reader gets the frames back in the order
    /// they went in.
    #[test]
    fn an_audio_track_keeps_its_frames() {
        let f = file_with_sound(23_219_955);
        let (tracks, _) = crate::media::container::mkv::tracks(&f).unwrap();
        let a = tracks.iter().find(|t| t.is_audio()).expect("an audio track");
        assert_eq!(a.codec_id, "A_AAC");
        assert_eq!(a.codec_private, vec![0x12, 0x08, 0x56, 0xe5, 0x00], "the config the track states");
        assert_eq!(a.channels, 1);
        assert_eq!(a.sample_rate, 44100.0);
        assert_eq!(a.packets.len(), 8, "eight frames in, eight frames out");
        let all = crate::media::container::mkv::extract(&f, a).unwrap();
        let mut want = Vec::new();
        for i in 0..4u8 {
            want.extend_from_slice(&[0xa0 | i; 20]);
            want.extend_from_slice(&[0xb0 | i; 20]);
        }
        assert_eq!(all, want, "the frames carried are the frames written, in order");
    }

    /// The encoder delay is written where a player looks for it.
    ///
    /// The check is on the bytes and not through this tree's own reader: a
    /// reader and a writer that agree on the wrong tag agree with each other
    /// forever. CodecDelay is Matroska element 0x56AA, and 23,219,955 ns is
    /// the delay of one 1024-sample block at 44.1 kHz.
    #[test]
    fn the_encoder_delay_is_written_as_the_matroska_element() {
        let f = file_with_sound(23_219_955);
        let want = [0x56u8, 0xAA, 0x84, 0x01, 0x62, 0x4E, 0xF3];
        assert!(
            f.windows(want.len()).any(|w| w == want),
            "no CodecDelay element carrying 23,219,955 ns in the file"
        );
        let (tracks, _) = crate::media::container::mkv::tracks(&f).unwrap();
        let a = tracks.iter().find(|t| t.is_audio()).unwrap();
        assert_eq!(a.codec_delay_ns, 23_219_955, "the delay read back is the delay stated");
    }

    /// A stream with no stated delay says so by leaving the element out, rather
    /// than writing a zero a player would have to interpret.
    #[test]
    fn a_stream_with_no_delay_writes_no_element() {
        let f = file_with_sound(0);
        assert!(
            !f.windows(2).any(|w| w == [0x56u8, 0xAA]),
            "a track with no encoder delay must not write a CodecDelay element"
        );
    }

    /// A video file with an audio track set and no audio frames written would
    /// be a track that plays silence for its whole length; the writer refuses
    /// the empty frame that would make it instead of writing it.
    #[test]
    fn an_empty_audio_frame_is_refused() {
        let mut w = MkvWriter::new();
        w.set_video(video()).unwrap();
        w.set_audio(audio(0)).unwrap();
        w.push(Sample { bytes: vec![0x65, 0x22], duration: 9000, cts: 0, sync: true }).unwrap();
        let e = w.push_audio(AudioSample::new(Vec::new(), 1024)).unwrap_err();
        assert!(e.to_string().contains("empty audio sample"), "{}", e);
    }
}
