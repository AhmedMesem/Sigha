use crate::media::util::{err, MediaError, Result};
use sigha_base::size::Size32;

pub const REFUSALS: &[(&str, &str)] = &[
    ("a second audio track", "one audio track is written; a second would need a third sample table and a third chunk layout"),
    ("more than one video track", "a second track would need a second sample table and a second chunk layout"),
    ("fragmented output", "moof/traf/trun are not written; the index is one moov at the end"),
    ("edit list on a video track", "an empty edit or a media_time shift changes presentation timing; the only edit list written is the audio track's priming"),
    ("a sample with no bytes", "a zero-length sample has no payload and would decode as a hole"),
    ("a track with no samples", "an empty track is refused rather than written as a stub a player has to special-case"),
    ("a sample longer than 4 GiB", "stsz stores a 32-bit size per sample"),
    ("a sample entry this writer does not know", "only avc1 is written; every other codec needs its own entry and config box"),
];

const MAX_SAMPLE: usize = u32::MAX as usize;

#[derive(Clone, Debug)]
pub struct VideoSpec {
    
    pub width: u32,
    
    pub height: u32,
    
    pub timescale: u32,
    
    pub sps: Vec<u8>,
    
    pub pps: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct AudioSpec {
    
    pub sample_rate: u32,
    
    pub channels: u8,
    
    pub asc: Vec<u8>,
    
    pub priming: u32,
}

#[derive(Clone, Debug)]
pub struct AudioSample {
    
    pub bytes: Vec<u8>,
    
    pub duration: u32,
}

impl AudioSample {
    pub fn new(bytes: Vec<u8>, duration: u32) -> AudioSample {
        AudioSample { bytes, duration }
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    
    pub bytes: Vec<u8>,
    
    pub duration: u32,
    
    pub cts: i32,
    
    pub sync: bool,
}

impl Sample {
    
    pub fn intra(bytes: Vec<u8>, duration: u32) -> Sample {
        Sample { bytes, duration, cts: 0, sync: true }
    }
}

#[derive(Default)]
pub struct Mp4Writer {
    video: Option<VideoSpec>,
    samples: Vec<Sample>,
    audio: Option<AudioSpec>,
    audio_samples: Vec<AudioSample>,
}

impl Mp4Writer {
    pub fn new() -> Mp4Writer {
        Mp4Writer::default()
    }

    pub fn set_video(&mut self, spec: VideoSpec) -> Result<()> {
        if self.video.is_some() {
            return refuse("more than one video track", "a second set_video call");
        }
        if spec.timescale == 0 {
            return err("mp4_write: a timescale of zero makes every timestamp undefined");
        }
        if spec.width == 0 || spec.height == 0 {
            return err(format!(
                "mp4_write: a track of {}x{} has no picture to show",
                spec.width, spec.height
            ));
        }
        if spec.width > u16::MAX as u32 || spec.height > u16::MAX as u32 {
            return err(format!(
                "mp4_write: {}x{} does not fit tkhd's 16-bit track width and height",
                spec.width, spec.height
            ));
        }
        if spec.sps.is_empty() || spec.pps.is_empty() {
            return err("mp4_write: avcC needs one SPS and one PPS; an empty parameter set is not a stream a decoder can start on");
        }
        self.video = Some(spec);
        Ok(())
    }

    pub fn set_audio(&mut self, spec: AudioSpec) -> Result<()> {
        if self.audio.is_some() {
            return refuse("a second audio track", "a second set_audio call");
        }
        if spec.sample_rate == 0 {
            return err("mp4_write: an audio timescale of zero makes every audio timestamp undefined");
        }
        if spec.channels == 0 || spec.channels > 2 {
            return err(format!(
                "mp4_write: {} audio channels is not a layout this writer states; 1 or 2",
                spec.channels
            ));
        }
        if spec.asc.len() < 2 {
            return err("mp4_write: esds needs an AudioSpecificConfig of at least 2 bytes; without one a decoder cannot start");
        }
        self.audio = Some(spec);
        Ok(())
    }

    pub fn push_audio(&mut self, s: AudioSample) -> Result<()> {
        if self.audio.is_none() {
            return err("mp4_write: an audio sample arrived before the audio track was declared");
        }
        if s.bytes.is_empty() {
            return refuse("a sample with no bytes", "an empty audio frame");
        }
        if s.bytes.len() > MAX_SAMPLE {
            return refuse("a sample longer than 4 GiB", "stsz is a 32-bit size field");
        }
        if s.duration == 0 {
            return err("mp4_write: an audio sample with a zero duration has no place on the timeline");
        }
        self.audio_samples.push(s);
        Ok(())
    }

    pub fn audio_len(&self) -> usize {
        self.audio_samples.len()
    }

    pub fn push(&mut self, s: Sample) -> Result<()> {
        if self.video.is_none() {
            return err("mp4_write: a sample arrived before the video track was declared");
        }
        if s.bytes.is_empty() {
            return refuse("a sample with no bytes", "an empty access unit");
        }
        if s.bytes.len() > MAX_SAMPLE {
            return refuse("a sample longer than 4 GiB", "stsz is a 32-bit size field");
        }
        if s.duration == 0 {
            return err("mp4_write: a sample with a zero duration has no place on the timeline");
        }
        self.samples.push(s);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn finish(&self) -> Result<Vec<u8>> {
        if self.video.is_none() {
            return match &self.audio {
                Some(a) if !self.audio_samples.is_empty() => self.finish_audio_only(a),
                Some(_) => refuse("a track with no samples", "the audio track was declared and nothing was pushed"),
                None => err("mp4_write: no video track was declared"),
            };
        }
        let spec = match &self.video {
            Some(v) => v,
            None => return err("mp4_write: no video track was declared"),
        };
        if self.samples.is_empty() {
            return refuse("a track with no samples", "nothing was pushed");
        }
        
        let audio = match (&self.audio, self.audio_samples.is_empty()) {
            (None, _) => None,
            (Some(_), true) => return refuse("a track with no samples", "the audio track was declared and nothing was pushed"),
            (Some(a), false) => Some(a),
        };

        let ftyp = ftyp_box();
        
        let mdat_header = 8u64;
        let first = ftyp.len() as u64 + mdat_header;

        let order = match audio {
            None => (0..self.samples.len()).map(|i| (false, i)).collect(),
            Some(a) => interleave_order(&self.samples, spec.timescale, a.sample_rate, &self.audio_samples),
        };

        let mut offsets: Vec<u64> = Vec::with_capacity(order.len());
        let mut at = first;
        for &(is_audio, i) in &order {
            offsets.push(at);
            let len = if is_audio { self.audio_samples[i].bytes.len() } else { self.samples[i].bytes.len() };
            at += len as u64;
        }
        let mdat_len = at - first;

        let mut video_offsets: Vec<u64> = vec![0; self.samples.len()];
        let mut audio_offsets: Vec<u64> = vec![0; self.audio_samples.len()];
        for (n, &(is_audio, i)) in order.iter().enumerate() {
            if is_audio {
                audio_offsets[i] = offsets[n];
            } else {
                video_offsets[i] = offsets[n];
            }
        }

        let mut out = Vec::with_capacity(at as usize + 8192);
        out.extend_from_slice(&ftyp);
        out.extend_from_slice(&Size32::try_from(mdat_len + 8)?.to_be_bytes());
        out.extend_from_slice(b"mdat");
        for &(is_audio, i) in &order {
            if is_audio {
                out.extend_from_slice(&self.audio_samples[i].bytes);
            } else {
                out.extend_from_slice(&self.samples[i].bytes);
            }
        }
        let audio_part = audio.map(|a| (a, &self.audio_samples[..], &audio_offsets[..]));
        out.extend_from_slice(&moov_box(spec, &self.samples, &video_offsets, audio_part)?);
        // Every box states its own size in four bytes and `boxed` is the one
        // writer of those sizes, so the file's ceiling bounds every box inside
        // it. One check here is what keeps every one of them true; a box that
        // is past the field is only possible in a file that is too.
        Size32::try_from(out.len())?;
        Ok(out)
    }
}

impl Mp4Writer {
    /// A file with an audio track and no video track. The movie timescale is
    /// the audio sample rate, so the track needs no scaling and no video track
    /// has to be invented to carry the header. Precedent: the audio-only mkv
    /// and webm writers declare their audio track without a video one.
    fn finish_audio_only(&self, a: &AudioSpec) -> Result<Vec<u8>> {
        let ftyp = ftyp_box();
        let first = ftyp.len() as u64 + 8;
        let mut offsets: Vec<u64> = Vec::with_capacity(self.audio_samples.len());
        let mut at = first;
        for s in &self.audio_samples {
            offsets.push(at);
            at += s.bytes.len() as u64;
        }
        let mdat_len = at - first;
        let mut out = Vec::with_capacity(at as usize + 8192);
        out.extend_from_slice(&ftyp);
        out.extend_from_slice(&Size32::try_from(mdat_len + 8)?.to_be_bytes());
        out.extend_from_slice(b"mdat");
        for s in &self.audio_samples {
            out.extend_from_slice(&s.bytes);
        }
        out.extend_from_slice(&moov_box_audio_only(a, &self.audio_samples, &offsets)?);
        // Every box states its own size in four bytes and `boxed` is the one
        // writer of those sizes, so the file's ceiling bounds every box inside
        // it. One check here is what keeps every one of them true; a box that
        // is past the field is only possible in a file that is too.
        Size32::try_from(out.len())?;
        Ok(out)
    }
}

/// The moov for a file with one audio track and nothing else: mvhd at the
/// audio sample rate, then the audio track as track 1.
fn moov_box_audio_only(
    a: &AudioSpec,
    samples: &[AudioSample],
    offsets: &[u64],
) -> Result<Vec<u8>> {
    let total: u64 = samples.iter().map(|s| s.duration as u64).sum();
    if a.priming as u64 >= total {
        return err(format!(
            "mp4_write: a priming offset of {} samples is the whole {} sample track; nothing would be heard",
            a.priming, total
        ));
    }
    let presented = total - a.priming as u64;
    let mut body = Vec::new();
    body.extend_from_slice(&mvhd_box(a.sample_rate, presented, 2));
    body.extend_from_slice(&audio_trak_box(a, samples, offsets, 1, a.sample_rate)?);
    Ok(boxed(b"moov", &body))
}

fn refuse<T>(name: &str, detail: &str) -> Result<T> {
    Err(MediaError(format!("mp4_write: {name} is not written here ({detail})")))
}

/// A box is its body and a four-byte size. This is the only place that writes
/// that size, so the check that makes the cast safe is the one on the whole
/// file: a box inside a file is never larger than the file, and `finish` refuses
/// a file past `u32::MAX` before it returns. Two assembly points, one ceiling.
fn boxed(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
    // The check that makes the cast below safe is at the two points where the
    // whole file is assembled, which is a long way from here. This is the second
    // layer: in a debug build - which is what the tests run - a write path that
    // skipped that check fails here instead of waiting for someone to remember.
    debug_assert!(
        body.len() + 8 <= u32::MAX as usize,
        "a box past u32::MAX escaped the file-size check"
    );
    let mut v = Vec::with_capacity(body.len() + 8);
    v.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(ty);
    v.extend_from_slice(body);
    v
}

fn full_box(ty: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(body.len() + 4);
    b.extend_from_slice(&[version, (flags >> 16) as u8, (flags >> 8) as u8, flags as u8]);
    b.extend_from_slice(body);
    boxed(ty, &b)
}

fn ftyp_box() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"isom"); 
    b.extend_from_slice(&512u32.to_be_bytes()); 
    for brand in [b"isom", b"iso2", b"avc1", b"mp41"] {
        b.extend_from_slice(brand);
    }
    boxed(b"ftyp", &b)
}

fn unity_matrix() -> [u8; 36] {
    let mut m = [0u8; 36];
    m[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    m[16..20].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    m[32..36].copy_from_slice(&0x4000_0000u32.to_be_bytes());
    m
}

fn moov_box(
    spec: &VideoSpec,
    samples: &[Sample],
    offsets: &[u64],
    audio: Option<(&AudioSpec, &[AudioSample], &[u64])>,
) -> Result<Vec<u8>> {
    let video_total: u64 = samples.iter().map(|s| s.duration as u64).sum();
    
    let movie_ts = spec.timescale;
    let audio_total: u64 = audio.map(|(_, a, _)| a.iter().map(|s| s.duration as u64).sum()).unwrap_or(0);
    let audio_in_movie = match audio {
        None => 0,
        Some((a, _, _)) => scale_ticks(audio_total, a.sample_rate, movie_ts),
    };
    let total = video_total.max(audio_in_movie);
    let next_track = if audio.is_some() { 3 } else { 2 };
    let mut body = Vec::new();
    body.extend_from_slice(&mvhd_box(movie_ts, total, next_track));
    body.extend_from_slice(&trak_box(spec, samples, offsets, 1)?);
    if let Some((a, asamp, aoff)) = audio {
        body.extend_from_slice(&audio_trak_box(a, asamp, aoff, 2, movie_ts)?);
    }
    Ok(boxed(b"moov", &body))
}

fn scale_ticks(ticks: u64, from: u32, to: u32) -> u64 {
    if from == 0 {
        return 0;
    }
    ((ticks as u128 * to as u128 + from as u128 / 2) / from as u128) as u64
}

fn interleave_order(
    video: &[Sample],
    video_ts: u32,
    audio_ts: u32,
    audio: &[AudioSample],
) -> Vec<(bool, usize)> {
    let mut order = Vec::with_capacity(video.len() + audio.len());
    let (mut vi, mut ai) = (0usize, 0usize);
    let (mut vt, mut at) = (0u128, 0u128);
    let (vts, ats) = (video_ts.max(1) as u128, audio_ts.max(1) as u128);
    while vi < video.len() || ai < audio.len() {
        let take_video = if vi >= video.len() {
            false
        } else if ai >= audio.len() {
            true
        } else {
            
            vt * ats <= at * vts
        };
        if take_video {
            order.push((false, vi));
            vt += video[vi].duration as u128;
            vi += 1;
        } else {
            order.push((true, ai));
            at += audio[ai].duration as u128;
            ai += 1;
        }
    }
    order
}

fn mvhd_box(timescale: u32, duration: u64, next_track_id: u32) -> Vec<u8> {
    let mut b = Vec::new();
    if duration > u32::MAX as u64 {
        
        b.extend_from_slice(&0u64.to_be_bytes()); 
        b.extend_from_slice(&0u64.to_be_bytes()); 
        b.extend_from_slice(&timescale.to_be_bytes());
        b.extend_from_slice(&duration.to_be_bytes());
        b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); 
        b.extend_from_slice(&0x0100u16.to_be_bytes()); 
        b.extend_from_slice(&[0u8; 10]); 
        b.extend_from_slice(&unity_matrix());
        b.extend_from_slice(&[0u8; 24]); 
        b.extend_from_slice(&next_track_id.to_be_bytes());
        return full_box(b"mvhd", 1, 0, &b);
    }
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&timescale.to_be_bytes());
    b.extend_from_slice(&(duration as u32).to_be_bytes());
    b.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    b.extend_from_slice(&0x0100u16.to_be_bytes());
    b.extend_from_slice(&[0u8; 10]);
    b.extend_from_slice(&unity_matrix());
    b.extend_from_slice(&[0u8; 24]);
    b.extend_from_slice(&next_track_id.to_be_bytes());
    full_box(b"mvhd", 0, 0, &b)
}

fn trak_box(spec: &VideoSpec, samples: &[Sample], offsets: &[u64], track_id: u32) -> Result<Vec<u8>> {
    let total: u64 = samples.iter().map(|s| s.duration as u64).sum();
    let mut body = Vec::new();
    
    let mut t = Vec::new();
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&track_id.to_be_bytes()); 
    t.extend_from_slice(&0u32.to_be_bytes()); 
    // A field that does not fit is refused: clamping writes a duration the
    // file does not have, and a reader that opens it sees a number that is not
    // true. The width this box can carry is the widening path's business, not a
    // `min` here.
    t.extend_from_slice(&Size32::try_from(total)?.to_be_bytes()); 
    t.extend_from_slice(&[0u8; 8]); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&unity_matrix());
    t.extend_from_slice(&(spec.width << 16).to_be_bytes());
    t.extend_from_slice(&(spec.height << 16).to_be_bytes());
    body.extend_from_slice(&full_box(b"tkhd", 0, 7, &t));

    let mut mdia = Vec::new();
    let mut md = Vec::new();
    md.extend_from_slice(&0u32.to_be_bytes()); 
    md.extend_from_slice(&0u32.to_be_bytes()); 
    md.extend_from_slice(&spec.timescale.to_be_bytes());
    md.extend_from_slice(&Size32::try_from(total)?.to_be_bytes());
    md.extend_from_slice(&0x55C4u16.to_be_bytes()); 
    md.extend_from_slice(&0u16.to_be_bytes()); 
    mdia.extend_from_slice(&full_box(b"mdhd", 0, 0, &md));

    let mut h = Vec::new();
    h.extend_from_slice(&0u32.to_be_bytes()); 
    h.extend_from_slice(b"vide");
    h.extend_from_slice(&[0u8; 12]); 
    h.extend_from_slice(b"VideoHandler\0");
    mdia.extend_from_slice(&full_box(b"hdlr", 0, 0, &h));

    let mut minf = Vec::new();
    let mut vm = Vec::new();
    vm.extend_from_slice(&0u16.to_be_bytes()); 
    vm.extend_from_slice(&[0u8; 6]); 
    minf.extend_from_slice(&full_box(b"vmhd", 0, 1, &vm));

    let mut dref_body = Vec::new();
    dref_body.extend_from_slice(&1u32.to_be_bytes()); 
    dref_body.extend_from_slice(&full_box(b"url ", 0, 1, &[]));
    minf.extend_from_slice(&boxed(b"dinf", &full_box(b"dref", 0, 0, &dref_body)));

    minf.extend_from_slice(&boxed(b"stbl", &stbl_box(spec, samples, offsets)?));
    mdia.extend_from_slice(&boxed(b"minf", &minf));
    body.extend_from_slice(&boxed(b"mdia", &mdia));
    Ok(boxed(b"trak", &body))
}

fn stbl_box(spec: &VideoSpec, samples: &[Sample], offsets: &[u64]) -> Result<Vec<u8>> {
    let mut b = Vec::new();

    let mut stsd = Vec::new();
    stsd.extend_from_slice(&1u32.to_be_bytes()); 
    stsd.extend_from_slice(&avc1_entry(spec));
    b.extend_from_slice(&full_box(b"stsd", 0, 0, &stsd));

    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        match runs.last_mut() {
            Some(last) if last.1 == s.duration => last.0 += 1,
            _ => runs.push((1, s.duration)),
        }
    }
    let mut stts = Vec::new();
    stts.extend_from_slice(&Size32::try_from(runs.len())?.to_be_bytes());
    for (count, delta) in &runs {
        stts.extend_from_slice(&count.to_be_bytes());
        stts.extend_from_slice(&delta.to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stts", 0, 0, &stts));

    if samples.iter().any(|s| s.cts != 0) {
        let negative = samples.iter().any(|s| s.cts < 0);
        let mut cruns: Vec<(u32, i32)> = Vec::new();
        for s in samples {
            match cruns.last_mut() {
                Some(last) if last.1 == s.cts => last.0 += 1,
                _ => cruns.push((1, s.cts)),
            }
        }
        let mut ctts = Vec::new();
        ctts.extend_from_slice(&Size32::try_from(cruns.len())?.to_be_bytes());
        for (count, off) in &cruns {
            ctts.extend_from_slice(&count.to_be_bytes());
            
            ctts.extend_from_slice(&(*off as u32).to_be_bytes());
        }
        b.extend_from_slice(&full_box(b"ctts", if negative { 1 } else { 0 }, 0, &ctts));
    }

    let mut stsc = Vec::new();
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    b.extend_from_slice(&full_box(b"stsc", 0, 0, &stsc));

    let mut stsz = Vec::new();
    stsz.extend_from_slice(&0u32.to_be_bytes()); 
    stsz.extend_from_slice(&Size32::try_from(samples.len())?.to_be_bytes());
    for s in samples {
        stsz.extend_from_slice(&Size32::try_from(s.bytes.len())?.to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stsz", 0, 0, &stsz));

    let wide = offsets.iter().any(|&o| o > u32::MAX as u64);
    let mut stco = Vec::new();
    stco.extend_from_slice(&Size32::try_from(offsets.len())?.to_be_bytes());
    for &o in offsets {
        if wide {
            stco.extend_from_slice(&o.to_be_bytes());
        } else {
            stco.extend_from_slice(&(o as u32).to_be_bytes());
        }
    }
    b.extend_from_slice(&full_box(if wide { b"co64" } else { b"stco" }, 0, 0, &stco));

    if samples.iter().any(|s| !s.sync) {
        let syncs: Vec<u32> = samples
            .iter()
            .enumerate()
            .filter(|(_, s)| s.sync)
            .map(|(i, _)| i as u32 + 1)
            .collect();
        let mut stss = Vec::new();
        stss.extend_from_slice(&Size32::try_from(syncs.len())?.to_be_bytes());
        for n in &syncs {
            stss.extend_from_slice(&n.to_be_bytes());
        }
        b.extend_from_slice(&full_box(b"stss", 0, 0, &stss));
    }
    Ok(b)
}

fn audio_trak_box(
    a: &AudioSpec,
    samples: &[AudioSample],
    offsets: &[u64],
    track_id: u32,
    movie_ts: u32,
) -> Result<Vec<u8>> {
    let total: u64 = samples.iter().map(|s| s.duration as u64).sum();
    if a.priming as u64 >= total {
        return err(format!(
            "mp4_write: a priming offset of {} samples is the whole {} sample track; nothing would be heard",
            a.priming, total
        ));
    }
    
    let presented = total - a.priming as u64;
    let dur_movie = scale_ticks(presented, a.sample_rate, movie_ts);
    let mut body = Vec::new();
    
    let mut t = Vec::new();
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&track_id.to_be_bytes());
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&Size32::try_from(dur_movie)?.to_be_bytes());
    t.extend_from_slice(&[0u8; 8]); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&0x0100u16.to_be_bytes()); 
    t.extend_from_slice(&0u16.to_be_bytes()); 
    t.extend_from_slice(&unity_matrix());
    t.extend_from_slice(&0u32.to_be_bytes()); 
    t.extend_from_slice(&0u32.to_be_bytes()); 
    body.extend_from_slice(&full_box(b"tkhd", 0, 7, &t));

    if a.priming > 0 {
        let mut elst = Vec::new();
        elst.extend_from_slice(&1u32.to_be_bytes()); 
        elst.extend_from_slice(&Size32::try_from(dur_movie)?.to_be_bytes()); 
        elst.extend_from_slice(&a.priming.to_be_bytes()); 
        elst.extend_from_slice(&0x0001_0000u32.to_be_bytes()); 
        body.extend_from_slice(&boxed(b"edts", &full_box(b"elst", 0, 0, &elst)));
    }

    let mut mdia = Vec::new();
    let mut md = Vec::new();
    md.extend_from_slice(&0u32.to_be_bytes()); 
    md.extend_from_slice(&0u32.to_be_bytes()); 
    md.extend_from_slice(&a.sample_rate.to_be_bytes());
    md.extend_from_slice(&Size32::try_from(total)?.to_be_bytes());
    md.extend_from_slice(&0x55C4u16.to_be_bytes()); 
    md.extend_from_slice(&0u16.to_be_bytes()); 
    mdia.extend_from_slice(&full_box(b"mdhd", 0, 0, &md));

    let mut h = Vec::new();
    h.extend_from_slice(&0u32.to_be_bytes()); 
    h.extend_from_slice(b"soun");
    h.extend_from_slice(&[0u8; 12]); 
    h.extend_from_slice(b"SoundHandler\0");
    mdia.extend_from_slice(&full_box(b"hdlr", 0, 0, &h));

    let mut minf = Vec::new();
    let mut sm = Vec::new();
    sm.extend_from_slice(&0u16.to_be_bytes()); 
    sm.extend_from_slice(&0u16.to_be_bytes()); 
    minf.extend_from_slice(&full_box(b"smhd", 0, 0, &sm));

    let mut dref_body = Vec::new();
    dref_body.extend_from_slice(&1u32.to_be_bytes()); 
    dref_body.extend_from_slice(&full_box(b"url ", 0, 1, &[]));
    minf.extend_from_slice(&boxed(b"dinf", &full_box(b"dref", 0, 0, &dref_body)));

    minf.extend_from_slice(&boxed(b"stbl", &audio_stbl_box(a, samples, offsets)?));
    mdia.extend_from_slice(&boxed(b"minf", &minf));
    body.extend_from_slice(&boxed(b"mdia", &mdia));
    Ok(boxed(b"trak", &body))
}

fn audio_stbl_box(a: &AudioSpec, samples: &[AudioSample], offsets: &[u64]) -> Result<Vec<u8>> {
    let mut b = Vec::new();

    let mut stsd = Vec::new();
    stsd.extend_from_slice(&1u32.to_be_bytes()); 
    stsd.extend_from_slice(&mp4a_entry(a)?);
    b.extend_from_slice(&full_box(b"stsd", 0, 0, &stsd));

    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        match runs.last_mut() {
            Some(last) if last.1 == s.duration => last.0 += 1,
            _ => runs.push((1, s.duration)),
        }
    }
    let mut stts = Vec::new();
    stts.extend_from_slice(&Size32::try_from(runs.len())?.to_be_bytes());
    for (count, delta) in &runs {
        stts.extend_from_slice(&count.to_be_bytes());
        stts.extend_from_slice(&delta.to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stts", 0, 0, &stts));

    let mut stsc = Vec::new();
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    stsc.extend_from_slice(&1u32.to_be_bytes()); 
    b.extend_from_slice(&full_box(b"stsc", 0, 0, &stsc));

    let mut stsz = Vec::new();
    stsz.extend_from_slice(&0u32.to_be_bytes()); 
    stsz.extend_from_slice(&Size32::try_from(samples.len())?.to_be_bytes());
    for s in samples {
        stsz.extend_from_slice(&Size32::try_from(s.bytes.len())?.to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stsz", 0, 0, &stsz));

    let wide = offsets.iter().any(|&o| o > u32::MAX as u64);
    let mut stco = Vec::new();
    stco.extend_from_slice(&Size32::try_from(offsets.len())?.to_be_bytes());
    for &o in offsets {
        if wide {
            stco.extend_from_slice(&o.to_be_bytes());
        } else {
            stco.extend_from_slice(&(o as u32).to_be_bytes());
        }
    }
    b.extend_from_slice(&full_box(if wide { b"co64" } else { b"stco" }, 0, 0, &stco));
    Ok(b)
}

fn mp4a_entry(a: &AudioSpec) -> Result<Vec<u8>> {
    let mut e = Vec::new();
    e.extend_from_slice(&[0u8; 6]); 
    e.extend_from_slice(&1u16.to_be_bytes()); 
    e.extend_from_slice(&0u16.to_be_bytes()); 
    e.extend_from_slice(&0u16.to_be_bytes()); 
    e.extend_from_slice(&0u32.to_be_bytes()); 
    e.extend_from_slice(&(a.channels as u16).to_be_bytes());
    e.extend_from_slice(&16u16.to_be_bytes()); 
    e.extend_from_slice(&0u16.to_be_bytes()); 
    e.extend_from_slice(&0u16.to_be_bytes()); 
    e.extend_from_slice(&(a.sample_rate << 16).to_be_bytes()); 
    e.extend_from_slice(&esds_box(a)?);
    Ok(boxed(b"mp4a", &e))
}

fn esds_box(a: &AudioSpec) -> Result<Vec<u8>> {
    
    let mut dsi = Vec::new();
    dsi.push(0x05);
    push_desc_len(&mut dsi, a.asc.len())?;
    dsi.extend_from_slice(&a.asc);

    let mut dcd = Vec::new();
    dcd.push(0x40); 
    dcd.push(0x15); 
    dcd.extend_from_slice(&[0, 0, 0]); 
    dcd.extend_from_slice(&0u32.to_be_bytes()); 
    dcd.extend_from_slice(&0u32.to_be_bytes()); 
    dcd.extend_from_slice(&dsi);

    let mut es = Vec::new();
    es.extend_from_slice(&0u16.to_be_bytes()); 
    es.push(0); 
    es.push(0x04);
    push_desc_len(&mut es, dcd.len())?;
    es.extend_from_slice(&dcd);
    
    es.extend_from_slice(&[0x06, 0x01, 0x02]);

    let mut b = Vec::new();
    b.push(0x03); 
    push_desc_len(&mut b, es.len())?;
    b.extend_from_slice(&es);
    Ok(full_box(b"esds", 0, 0, &b))
}

/// The most a descriptor length can say: four base-128 digits, seven bits each.
///
/// The format's own limit, not ours. A wider encoding would produce a file no
/// conforming reader parses, so a length that does not fit is refused here and
/// the caller decides what to do with the refusal.
pub(crate) const MAX_DESC_LEN: usize = (1 << 28) - 1;

fn push_desc_len(out: &mut Vec<u8>, len: usize) -> Result<()> {
    if len > MAX_DESC_LEN {
        return refuse(
            "a descriptor length",
            &format!(
                "{len} bytes does not fit the four base-128 digits an MPEG-4 descriptor length has, \
                 which carry at most {MAX_DESC_LEN}; the digits would drop every bit above the \
                 twenty-eighth and a reader would reassemble a different number"
            ),
        );
    }
    if len < 0x80 {
        out.push(len as u8);
    } else {
        out.extend_from_slice(&[
            0x80 | ((len >> 21) as u8 & 0x7f),
            0x80 | ((len >> 14) as u8 & 0x7f),
            0x80 | ((len >> 7) as u8 & 0x7f),
            (len & 0x7f) as u8,
        ]);
    }
    Ok(())
}

fn avc1_entry(spec: &VideoSpec) -> Vec<u8> {
    let mut e = Vec::new();
    e.extend_from_slice(&[0u8; 6]); 
    e.extend_from_slice(&1u16.to_be_bytes()); 
    e.extend_from_slice(&[0u8; 16]); 
    e.extend_from_slice(&(spec.width as u16).to_be_bytes());
    e.extend_from_slice(&(spec.height as u16).to_be_bytes());
    e.extend_from_slice(&0x0048_0000u32.to_be_bytes()); 
    e.extend_from_slice(&0x0048_0000u32.to_be_bytes()); 
    e.extend_from_slice(&0u32.to_be_bytes()); 
    e.extend_from_slice(&1u16.to_be_bytes()); 
    let mut name = [0u8; 32]; 
    name[0] = 0;
    e.extend_from_slice(&name);
    e.extend_from_slice(&0x0018u16.to_be_bytes()); 
    e.extend_from_slice(&0xFFFFu16.to_be_bytes()); 
    e.extend_from_slice(&avcc_box(&spec.sps, &spec.pps));
    boxed(b"avc1", &e)
}

pub fn avcc_payload(sps: &[u8], pps: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.push(1); 
    b.push(sps[1]); 
    b.push(sps[2]); 
    b.push(sps[3]); 
    b.push(0xFC | 3); 
    b.push(0xE0 | 1); 
    b.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    b.extend_from_slice(sps);
    b.push(1); 
    b.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    b.extend_from_slice(pps);
    b
}

fn avcc_box(sps: &[u8], pps: &[u8]) -> Vec<u8> {
    boxed(b"avcC", &avcc_payload(sps, pps))
}

pub fn refusals() -> &'static [(&'static str, &'static str)] {
    REFUSALS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Walks nested boxes by path, so a test can assert where a field sits
    /// instead of grepping the bytes for a tag.
    fn find<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
        let mut cur = d;
        for ty in path {
            let mut p = 0;
            let mut found = None;
            while p + 8 <= cur.len() {
                let len = u32::from_be_bytes([cur[p], cur[p + 1], cur[p + 2], cur[p + 3]]) as usize;
                if len < 8 || p + len > cur.len() {
                    break;
                }
                if cur[p + 4..p + 8] == ty[..] {
                    found = Some(&cur[p + 8..p + len]);
                    break;
                }
                p += len;
            }
            cur = found?;
        }
        Some(cur)
    }

    fn be32(b: &[u8], at: usize) -> u32 {
        u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    /// An audio-only file: one sound track, the movie timescale taken from the
    /// audio rate, and the encoder delay declared as an edit list that skips
    /// it. Without the edit list a player starts 1024 samples early.
    #[test]
    fn an_audio_only_file_declares_its_priming() {
        let mut w = Mp4Writer::new();
        w.set_audio(AudioSpec { sample_rate: 44100, channels: 2, asc: vec![0x12, 0x10], priming: 1024 })
            .expect("declare the audio track");
        for _ in 0..4 {
            w.push_audio(AudioSample::new(vec![0u8; 100], 1024)).expect("push a frame");
        }
        let f = w.finish().expect("an audio-only file must finish");
        assert!(find(&f, &[b"moov"]).is_some(), "no moov");
        let trak = find(&f, &[b"moov", b"trak"]).expect("no track");
        assert!(find(trak, &[b"mdia", b"hdlr"]).is_some(), "the track has no handler");
        let mvhd = find(&f, &[b"moov", b"mvhd"]).expect("no movie header");
        assert_eq!(be32(mvhd, 12), 44100, "the movie timescale must be the audio sample rate");
        assert_eq!(be32(mvhd, 16), 4 * 1024 - 1024, "the movie duration must leave out the priming");
        let elst = find(trak, &[b"edts", b"elst"]).expect("no edit list");
        assert_eq!(be32(elst, 4), 1, "one edit");
        assert_eq!(be32(elst, 12), 1024, "the edit must skip the priming");
    }

    /// A track whose duration does not fit the 32-bit field is refused, not
    /// clamped.
    ///
    /// `trak_box` wrote `total.min(u32::MAX as u64) as u32`: a file past the
    /// field carried a duration it did not have, and a reader had no way to tell
    /// the number from the real one. The control is the same builder with a
    /// duration the field holds, which still writes.
    #[test]
    fn a_track_duration_past_the_field_is_refused_not_clamped() {
        let spec = VideoSpec {
            width: 320,
            height: 240,
            timescale: 90_000,
            // The entry builder reads profile, constraint and level from the
            // sps, so it has to be a real one.
            sps: vec![0x67, 0x42, 0x00, 0x1e, 0x95, 0xa8],
            pps: vec![0x68, 0xce, 0x38, 0x80],
        };
        let fits = Sample::intra(vec![0u8; 16], u32::MAX);
        assert!(
            trak_box(&spec, &[fits], &[0], 1).is_ok(),
            "a duration the field holds is written"
        );

        let sample = Sample::intra(vec![0u8; 16], u32::MAX);
        let e = trak_box(&spec, &[sample.clone(), sample], &[0, 16], 1)
            .expect_err("two durations of u32::MAX do not fit the field");
        assert!(
            e.to_string().contains("does not fit a 32-bit size field"),
            "the refusal says which field: {e}"
        );
    }

    /// The third shape a guard takes here: the field itself widens. A duration
    /// that fits the 32-bit version is written as one; one past `u32::MAX` moves
    /// the whole box to version 1 and a 64-bit field. Move the comparison one
    /// past the bound and a duration of exactly 2^32 would be written narrow,
    /// as zero.
    #[test]
    fn the_movie_duration_widens_before_it_can_truncate() {
        let fits = mvhd_box(1000, u64::from(u32::MAX), 2);
        assert_eq!(fits[8], 0, "a duration that fits keeps the 32-bit version");
        assert_eq!(be32(&fits, 24), u32::MAX, "the 32-bit field carries it whole");

        let over = mvhd_box(1000, u64::from(u32::MAX) + 1, 2);
        assert_eq!(over[8], 1, "one past u32::MAX moves to the 64-bit version");
        let mut d = [0u8; 8];
        d.copy_from_slice(&over[32..40]);
        assert_eq!(
            u64::from_be_bytes(d),
            u64::from(u32::MAX) + 1,
            "the 64-bit field carries the duration the 32-bit one could not"
        );
    }
}

#[cfg(test)]
mod desc_len_tests {
    //! A descriptor length the four base-128 digits cannot carry is refused, not
    //! written as a different number.
    //!
    //! `push_desc_len` used to mask each digit with `& 0x7f`, so every bit above
    //! the twenty-eighth was dropped and `mp4::descriptor` reassembled a
    //! different number with no error on either side: 2^28 came back as 0, which
    //! leaves an empty descriptor and moves the parse on by nothing.

    use super::{MAX_DESC_LEN, push_desc_len};
    use crate::media::container::mp4::descriptor;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    /// The digits the writer emits for `len`, and the number the reader
    /// reassembles out of them.
    ///
    /// The parent's end is `usize::MAX` on purpose: this is about the number the
    /// reader reassembles, not about whether a body that size is present.
    fn round_trip(len: usize) -> (Vec<u8>, usize) {
        let mut v = vec![0x03];
        push_desc_len(&mut v, len).expect("a length the four digits can carry is written");
        let digits = v[1..].to_vec();
        let (tag, start, stop) =
            descriptor(&v, 0, usize::MAX).expect("the reader reads the digits the writer wrote");
        assert_eq!(tag, 0x03, "the tag is not the length and is not affected");
        (digits, stop - start)
    }

    #[test]
    fn a_descriptor_length_past_twenty_eight_bits_is_refused_not_truncated() {
        for (wrote, what) in [(1usize << 28, "2^28"), ((1usize << 28) + 1, "2^28 + 1")] {
            let mut v = vec![0x03];
            match push_desc_len(&mut v, wrote) {
                Ok(()) => panic!(
                    "{what}: wrote {wrote} into the digits {} instead of refusing a length the four digits cannot carry",
                    hex(&v[1..])
                ),
                Err(e) => {
                    println!("{what}: refused: {}", e.0);
                    assert!(
                        e.0.contains(&wrote.to_string()) && e.0.contains(&MAX_DESC_LEN.to_string()),
                        "the refusal has to name the length it was given and the most it can carry; it said {}",
                        e.0
                    );
                }
            }
            assert_eq!(v, vec![0x03], "a refused length writes no digits at all");
        }
    }

    #[test]
    fn the_last_length_the_four_digits_carry_still_round_trips() {
        let wrote = MAX_DESC_LEN;
        let (digits, read) = round_trip(wrote);
        println!("2^28 - 1: wrote {wrote}, digits {}, read back {read}", hex(&digits));
        assert_eq!(read, wrote, "the boundary from the side that has to keep working");
    }

    #[test]
    fn a_control_length_below_the_fourth_digit_survives() {
        for wrote in [0usize, 1, 0x7f, 0x80, 0x3fff, (1usize << 21) - 1] {
            let (digits, read) = round_trip(wrote);
            println!("control: wrote {wrote}, digits {}, read back {read}", hex(&digits));
            assert_eq!(read, wrote, "wrote {wrote}, read back {read} from {}", hex(&digits));
        }
    }
}
