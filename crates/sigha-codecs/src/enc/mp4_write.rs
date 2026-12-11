use crate::media::util::{err, MediaError, Result};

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
        out.extend_from_slice(&(mdat_len as u32 + 8).to_be_bytes());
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
        out.extend_from_slice(&(mdat_len as u32 + 8).to_be_bytes());
        out.extend_from_slice(b"mdat");
        for s in &self.audio_samples {
            out.extend_from_slice(&s.bytes);
        }
        out.extend_from_slice(&moov_box_audio_only(a, &self.audio_samples, &offsets)?);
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
    let total = samples
        .iter()
        .try_fold(0u64, |acc, s| acc.checked_add(s.duration as u64))
        .ok_or_else(|| {
            MediaError(format!(
                "mp4_write: the {} samples of this track do not add up inside a 64-bit duration",
                samples.len()
            ))
        })?;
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

fn boxed(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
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

/// A track header at the version its duration needs. Version 1 carries 64-bit
/// creation, modification and duration fields, which is the route `mvhd` already
/// takes; the reader accepts both, so a track whose duration passes `u32::MAX`
/// states it rather than clamping to a number the file does not have.
fn tkhd_box(track_id: u32, duration: u64, volume: u16, width: u32, height: u32) -> Vec<u8> {
    let mut t = Vec::new();
    let wide = duration > u32::MAX as u64;
    if wide {
        t.extend_from_slice(&0u64.to_be_bytes());
        t.extend_from_slice(&0u64.to_be_bytes());
    } else {
        t.extend_from_slice(&0u32.to_be_bytes());
        t.extend_from_slice(&0u32.to_be_bytes());
    }
    t.extend_from_slice(&track_id.to_be_bytes());
    t.extend_from_slice(&0u32.to_be_bytes());
    if wide {
        t.extend_from_slice(&duration.to_be_bytes());
    } else {
        t.extend_from_slice(&(duration as u32).to_be_bytes());
    }
    t.extend_from_slice(&[0u8; 8]);
    t.extend_from_slice(&0u16.to_be_bytes());
    t.extend_from_slice(&0u16.to_be_bytes());
    t.extend_from_slice(&volume.to_be_bytes());
    t.extend_from_slice(&0u16.to_be_bytes());
    t.extend_from_slice(&unity_matrix());
    t.extend_from_slice(&width.to_be_bytes());
    t.extend_from_slice(&height.to_be_bytes());
    full_box(b"tkhd", wide as u8, 7, &t)
}

/// A media header, at the version its duration needs. Same reason as `tkhd_box`.
fn mdhd_box(timescale: u32, duration: u64) -> Vec<u8> {
    let mut md = Vec::new();
    let wide = duration > u32::MAX as u64;
    if wide {
        md.extend_from_slice(&0u64.to_be_bytes());
        md.extend_from_slice(&0u64.to_be_bytes());
    } else {
        md.extend_from_slice(&0u32.to_be_bytes());
        md.extend_from_slice(&0u32.to_be_bytes());
    }
    md.extend_from_slice(&timescale.to_be_bytes());
    if wide {
        md.extend_from_slice(&duration.to_be_bytes());
    } else {
        md.extend_from_slice(&(duration as u32).to_be_bytes());
    }
    md.extend_from_slice(&0x55C4u16.to_be_bytes());
    md.extend_from_slice(&0u16.to_be_bytes());
    full_box(b"mdhd", wide as u8, 0, &md)
}

/// One edit, at the version its segment duration needs.
fn elst_box(duration: u64, media_time: u32) -> Vec<u8> {
    let mut elst = Vec::new();
    elst.extend_from_slice(&1u32.to_be_bytes());
    let wide = duration > u32::MAX as u64;
    if wide {
        elst.extend_from_slice(&duration.to_be_bytes());
        elst.extend_from_slice(&u64::from(media_time).to_be_bytes());
    } else {
        elst.extend_from_slice(&(duration as u32).to_be_bytes());
        elst.extend_from_slice(&media_time.to_be_bytes());
    }
    elst.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    full_box(b"elst", wide as u8, 0, &elst)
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
    let total = samples
        .iter()
        .try_fold(0u64, |acc, s| acc.checked_add(s.duration as u64))
        .ok_or_else(|| {
            MediaError(format!(
                "mp4_write: the {} samples of this track do not add up inside a 64-bit duration",
                samples.len()
            ))
        })?;
    let mut body = Vec::new();
    
    let tkhd = tkhd_box(track_id, total, 0, spec.width << 16, spec.height << 16);
    body.extend_from_slice(&tkhd);

    let mut mdia = Vec::new();
    mdia.extend_from_slice(&mdhd_box(spec.timescale, total));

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
    stts.extend_from_slice(&(runs.len() as u32).to_be_bytes());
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
        ctts.extend_from_slice(&(cruns.len() as u32).to_be_bytes());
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
    stsz.extend_from_slice(&(samples.len() as u32).to_be_bytes());
    for s in samples {
        stsz.extend_from_slice(&(s.bytes.len() as u32).to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stsz", 0, 0, &stsz));

    let wide = offsets.iter().any(|&o| o > u32::MAX as u64);
    let mut stco = Vec::new();
    stco.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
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
        stss.extend_from_slice(&(syncs.len() as u32).to_be_bytes());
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
    
    body.extend_from_slice(&tkhd_box(track_id, dur_movie, 0x0100, 0, 0));

    if a.priming > 0 {
        body.extend_from_slice(&boxed(b"edts", &elst_box(dur_movie, a.priming)));
    }

    let mut mdia = Vec::new();
    mdia.extend_from_slice(&mdhd_box(a.sample_rate, total));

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
    stsd.extend_from_slice(&mp4a_entry(a));
    b.extend_from_slice(&full_box(b"stsd", 0, 0, &stsd));

    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        match runs.last_mut() {
            Some(last) if last.1 == s.duration => last.0 += 1,
            _ => runs.push((1, s.duration)),
        }
    }
    let mut stts = Vec::new();
    stts.extend_from_slice(&(runs.len() as u32).to_be_bytes());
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
    stsz.extend_from_slice(&(samples.len() as u32).to_be_bytes());
    for s in samples {
        stsz.extend_from_slice(&(s.bytes.len() as u32).to_be_bytes());
    }
    b.extend_from_slice(&full_box(b"stsz", 0, 0, &stsz));

    let wide = offsets.iter().any(|&o| o > u32::MAX as u64);
    let mut stco = Vec::new();
    stco.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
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

fn mp4a_entry(a: &AudioSpec) -> Vec<u8> {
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
    e.extend_from_slice(&esds_box(a));
    boxed(b"mp4a", &e)
}

fn esds_box(a: &AudioSpec) -> Vec<u8> {
    
    let mut dsi = Vec::new();
    dsi.push(0x05);
    push_desc_len(&mut dsi, a.asc.len());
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
    push_desc_len(&mut es, dcd.len());
    es.extend_from_slice(&dcd);
    
    es.extend_from_slice(&[0x06, 0x01, 0x02]);

    let mut b = Vec::new();
    b.push(0x03); 
    push_desc_len(&mut b, es.len());
    b.extend_from_slice(&es);
    full_box(b"esds", 0, 0, &b)
}

fn push_desc_len(out: &mut Vec<u8>, len: usize) {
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
    /// A track whose duration passes `u32::MAX` states it in the 64-bit version
    /// of the boxes instead of clamping to a number the file does not have. The
    /// reader accepts both versions, so this is a round trip through the real
    /// parser and not a byte count.
    #[test]
    fn a_duration_past_u32_max_is_stated_not_clamped() {
        let mut w = Mp4Writer::new();
        w.set_audio(AudioSpec { sample_rate: 44100, channels: 2, asc: vec![0x12, 0x10], priming: 1 })
            .expect("declare the audio track");
        for _ in 0..2 {
            w.push_audio(AudioSample::new(vec![0u8; 16], 1 << 31)).expect("push a frame");
        }
        w.push_audio(AudioSample::new(vec![0u8; 16], 1)).expect("push the last frame");
        let f = w.finish().expect("a long track must still finish");

        let ts = super::super::super::media::container::mp4::tracks(&f).expect("the file parses");
        assert_eq!(ts.len(), 1);
        assert_eq!(ts[0].timescale, 44100);
        assert_eq!(ts[0].duration, (1u64 << 32) + 1, "the media header states the whole duration");

        let tkhd = find(&f, &[b"moov", b"trak", b"tkhd"]).expect("a track header");
        assert_eq!(tkhd[0], 1, "the track header must take the 64-bit version");
        let mdhd = find(&f, &[b"moov", b"trak", b"mdia", b"mdhd"]).expect("a media header");
        assert_eq!(mdhd[0], 1, "the media header must take the 64-bit version");
        let elst = find(&f, &[b"moov", b"trak", b"edts", b"elst"]).expect("an edit list");
        assert_eq!(elst[0], 1, "the edit must take the 64-bit version");
    }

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
}
