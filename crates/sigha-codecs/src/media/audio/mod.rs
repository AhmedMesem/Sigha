pub mod aac;
pub mod aac_bits;
pub mod aac_cpe;
pub mod aac_dec;
pub mod aac_enc;
pub mod aac_frame;
pub mod aac_quant;
pub mod aac_search;
pub mod aac_stream;
mod aac_tables;
pub mod fft_mixed;
pub mod flac;
pub mod mdct;
pub mod mp2;
pub mod mp3;
mod mp3_tables;
mod synth;
pub mod ogg;
pub mod opus;
pub mod opus_celt;
pub mod opus_celt_energy;
pub mod opus_ogg;
pub mod opus_oracle;
pub mod opus_packet;
pub mod opus_range;
pub mod track;
pub mod vorbis;
mod vorbis_tables;
pub mod wav;
use super::util::{err, MediaError, Result};
use crate::media::container::mkv;

pub use sigha_base::audio::{AudioBlock, BlockSamples, ChannelLayout, SampleFormat, StreamAudio};
pub use track::{first_track, undecoded_codec, TrackCodec};

pub type AudioBuffer = AudioBlock;

pub type StreamFormat = StreamAudio;

fn core_err(e: sigha_base::refusal::Refusal) -> MediaError { MediaError(e.to_string()) }

pub fn int_format(bits: u8) -> Result<SampleFormat> {
    match bits {
        1..=8 => Ok(SampleFormat::U8),
        9..=16 => Ok(SampleFormat::I16),
        17..=24 => Ok(SampleFormat::I24),
        25..=32 => Ok(SampleFormat::I32),
        _ => err("audio: bit depth 1..32 supported"),
    }
}

pub fn layout_of(channels: u16) -> Result<ChannelLayout> {
    match channels {
        0 => err("audio: zero channels"),
        1 => Ok(ChannelLayout::mono()),
        2 => Ok(ChannelLayout::stereo()),
        n => ChannelLayout::discrete(n).map_err(core_err),
    }
}

pub fn stream_int(sample_rate: u32, channels: u16, bits: u8) -> Result<StreamFormat> {
    let f = StreamAudio::new(int_format(bits)?, layout_of(channels)?, sample_rate).map_err(core_err)?;
    Ok(f.with_source_bits(bits))
}

pub fn stream_float(sample_rate: u32, channels: u16) -> Result<StreamFormat> {
    StreamAudio::new(SampleFormat::F32, layout_of(channels)?, sample_rate).map_err(core_err)
}

pub fn int_block(sample_rate: u32, channels: u16, bits: u8, samples: Vec<i32>) -> Result<AudioBuffer> {
    let mut f = stream_int(sample_rate, channels, bits)?;
    let nch = f.channels().max(1) as usize;
    f = f.with_total_frames((samples.len() / nch) as u64);
    AudioBlock::from_int(f, samples).map_err(core_err)
}

pub fn int_samples(b: &AudioBuffer) -> Result<&[i32]> {
    match &b.samples {
        BlockSamples::Int(v) => Ok(v),
        BlockSamples::Float(_) => err("audio: a float block reached an integer writer"),
    }
}

pub fn read_file(path: &str) -> Result<AudioBuffer> {
    let data = std::fs::read(path).map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
    read_bytes(&data)
}
pub fn read_bytes(d: &[u8]) -> Result<AudioBuffer> {
    if d.len() >= 12 && &d[0..4] == b"RIFF" && &d[8..12] == b"WAVE" { return wav::decode(d); }
    if d.len() >= 4 && &d[0..4] == b"fLaC" { return flac::decode(d); }
    
    if aac::is_adts(d) {
        let p = aac_dec::decode_to_pcm16(d)?;
        let ints: Vec<i32> = p.samples.iter().map(|&s| s as i32).collect();
        return int_block(p.sample_rate, p.channels, 16, ints);
    }
    if looks_like_ogg(d) { return ogg_audio(d); }
    if looks_like_mp3(d) {
        return decode_mpeg_audio(d);
    }
    err("unrecognized audio format")
}

/// Decodes MPEG audio elementary stream bytes with the decoder their own frame
/// headers name.
///
/// This is the only place in the module that chooses between the Layer III and
/// Layer II decoders, and every route that reaches MPEG audio comes through it:
/// a bare file, a transport stream, an AVI, an FLV, a Matroska track. What a
/// container states about its sound is a claim, and it is not always right; the
/// layer in the frame header is what decides. A Layer I file is refused by the
/// layer it states rather than handed to a decoder that would hunt for its own
/// sync word inside it.
///
/// One function rather than a match at each call site, on purpose. A note or a
/// hook added to one route is exactly the shape that leaves another route
/// calling a decoder directly, and a Layer II stream decoded as Layer III does
/// not fail loudly - it fails with "no frames found" on a file that was fine.
/// With the choice here, a route cannot bypass it without deleting the call.
fn decode_mpeg_audio(d: &[u8]) -> Result<AudioBuffer> {
    match mpeg_audio_layer(d) {
        Some(2) => mp2::decode(d),
        Some(1) => err(
            "mp3: this file's frames are MPEG audio Layer 1, and this build decodes \
             Layer III and Layer II; nothing was written",
        ),
        _ => mp3::decode(d),
    }
}
fn looks_like_ogg(d: &[u8]) -> bool {
    d.len() >= 4 && &d[0..4] == b"OggS"
}

fn ogg_audio(d: &[u8]) -> Result<AudioBuffer> {
    let streams = ogg::logical(d)?;
    let opus = streams.iter().any(|s| s.packets.first().map(|p| p.data.starts_with(b"OpusHead")).unwrap_or(false));
    if opus { return opus::decode(d); }
    let vorbis = streams.iter().any(|s| s.packets.first().map(|p| p.data.starts_with(b"\x01vorbis")).unwrap_or(false));
    if vorbis { return vorbis::decode(d); }
    err("ogg: the file holds no Vorbis or Opus stream")
}

fn looks_like_mp3(d: &[u8]) -> bool {
    (d.len() >= 3 && &d[0..3] == b"ID3") || (d.len() >= 2 && d[0] == 0xFF && d[1] & 0xE0 == 0xE0)
}

/// The MPEG audio layer of the first frame in a file, when the file starts with
/// one: 1, 2 or 3, as the format numbers them.
///
/// The frame header states the layer in two bits, and only Layer III is what
/// this build decodes. A Layer II file must be recognised here, before the
/// Layer III decoder is handed it: that decoder looks for its own sync word and
/// will find one inside Layer II payload that is not a frame at all, so the
/// file either fails with an error from inside the decoder or, worse, decodes
/// bytes that were never meant to be decoded.
fn mpeg_audio_layer(d: &[u8]) -> Option<u8> {
    // An ID3 tag puts the frames somewhere after it, so the layer is read from
    // the first frame rather than from the head: the tag header carries its own
    // length in four seven-bit bytes and the frames start after it. A head that
    // ends inside the tag has no layer to report, and the caller keeps the
    // answer it had before there was one.
    let at = if d.starts_with(b"ID3") {
        let tag = d.get(6..10)?;
        if tag.iter().any(|byte| byte & 0x80 != 0) {
            return None;
        }
        10 + ((tag[0] as usize) << 21
            | (tag[1] as usize) << 14
            | (tag[2] as usize) << 7
            | tag[3] as usize)
    } else {
        0
    };
    let d = d.get(at..).filter(|rest| rest.len() >= 4)?;
    if d[0] != 0xFF || d[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (d[1] >> 3) & 3;
    if version == 1 {
        return None;
    }
    let layer = match (d[1] >> 1) & 3 {
        3 => 1,
        2 => 2,
        1 => 3,
        _ => return None,
    };
    let bitrate = d[2] >> 4;
    let rate = (d[2] >> 2) & 3;
    if bitrate == 0 || bitrate == 15 || rate == 3 {
        return None;
    }
    Some(layer)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format { Wav, Flac, Aac, M4a, OggVorbis }
impl Format {
    pub fn from_extension(path: &str) -> Option<Format> {
        let p = path.to_ascii_lowercase();
        if p.ends_with(".wav") { Some(Format::Wav) }
        else if p.ends_with(".flac") { Some(Format::Flac) }
        else if p.ends_with(".aac") || p.ends_with(".adts") { Some(Format::Aac) }
        else if p.ends_with(".m4a") { Some(Format::M4a) }
        else if p.ends_with(".ogg") || p.ends_with(".oga") { Some(Format::OggVorbis) }
        else { None }
    }
    pub fn extension(self) -> &'static str { match self { Format::Wav => "wav", Format::Flac => "flac", Format::Aac => "aac", Format::M4a => "m4a", Format::OggVorbis => "ogg" } }
}

pub fn detect(d: &[u8]) -> Option<Format> {
    if d.len() >= 12 && &d[0..4] == b"RIFF" && &d[8..12] == b"WAVE" { Some(Format::Wav) }
    else if d.len() >= 4 && &d[0..4] == b"fLaC" { Some(Format::Flac) }
    else if aac::is_adts(d) { Some(Format::Aac) }
    else if looks_like_ogg(d) {
        
        ogg::logical(d).ok().and_then(|s| {
            s.iter().find(|s| s.packets.first().map(|p| p.data.starts_with(b"\x01vorbis")).unwrap_or(false)).map(|_| Format::OggVorbis)
        })
    } else { None }
}

#[derive(Clone, Debug)]
pub struct AudioInfo { pub format: Format, pub sample_rate: u32, pub channels: u16, pub bits: u8, pub frames: Option<u64> }

/// Describe a stream from its header alone, without decoding it.
///
/// A container states its first track's sample rate and channel count in the
/// track table, so an m4a or an m4b is described here rather than refused as
/// unrecognised: the same file converts through `open_source`, and a probe
/// that says otherwise stops a person before they try.
pub fn probe(d: &[u8]) -> Result<AudioInfo> {
    if crate::media::container::mp4::is_mp4(d) {
        return probe_mp4(d);
    }
    if crate::media::container::mkv::is_mkv(d) {
        return err(
            "mka: this is a Matroska file; its track is converted by the audio route, and this \
             probe describes only the formats it can name from a header without the container",
        );
    }
    match detect(d) {
        Some(Format::Flac) => {
            let si = flac::stream_info(d)?;
            Ok(AudioInfo { format: Format::Flac, sample_rate: si.sample_rate, channels: si.channels, bits: si.bits,
                           frames: if si.total_samples > 0 { Some(si.total_samples) } else { None } })
        }
        Some(Format::Wav) => { let b = wav::decode(d)?; Ok(AudioInfo { format: Format::Wav, sample_rate: b.stream.sample_rate, channels: b.stream.channels(), bits: b.stream.source_bits, frames: Some(b.frames() as u64) }) }
        Some(Format::Aac) => {
            let i = aac::adts_info(d)?;
            Ok(AudioInfo { format: Format::Aac, sample_rate: i.sample_rate, channels: i.channels as u16, bits: 16,
                           frames: Some(i.samples_per_channel) })
        }
        Some(Format::OggVorbis) => vorbis::probe(d),
        Some(Format::M4a) => probe_mp4(d),
        None => err("unrecognized audio format"),
    }
}

fn probe_mp4(d: &[u8]) -> Result<AudioInfo> {
    let codec = first_track(d)?
        .ok_or_else(|| MediaError("m4a: the container has no audio track".to_string()))?;
    let t = crate::media::container::mp4::audio_tracks(d)?
        .into_iter()
        .next()
        .ok_or_else(|| MediaError("m4a: the container has no audio track".to_string()))?;
    let bits = match codec {
        TrackCodec::Pcm { bytes, .. } => (bytes * 8) as u8,
        _ => 16,
    };
    // A compressed track states no frame count in its table, and this probe
    // does not decode to find one: None says the length is unknown rather than
    // reporting a number that was not read.
    let frames = match codec {
        TrackCodec::Pcm { bytes, .. } => {
            let nch = t.channels.max(1) as u64;
            let total: u64 = t.packets.iter().map(|&(_, l)| l as u64).sum();
            Some(total / (bytes as u64 * nch))
        }
        _ => { sigha_base::law!(catchall); None },
    };
    Ok(AudioInfo { format: Format::M4a, sample_rate: t.sample_rate, channels: t.channels, bits, frames })
}

pub fn encode(a: &AudioBuffer, f: Format) -> Result<Vec<u8>> {
    match f {
        Format::Wav => wav::encode(a),
        Format::Flac => flac::encode(a),
        Format::Aac => Ok(encode_aac_stats(a, default_bitrate(a))?.adts),
        Format::M4a => encode_m4a(a, default_bitrate(a)),
        Format::OggVorbis => err("audio: there is no Vorbis encoder in this build; Vorbis is decoded only"),
    }
}

pub fn default_bitrate(a: &AudioBuffer) -> u32 {
    if a.stream.channels().max(1) > 1 { 128_000 } else { 96_000 }
}

pub fn encode_aac_stats(a: &AudioBuffer, bitrate: u32) -> Result<aac_stream::Encoded> {
    aac_stream::encode_buffer(a, bitrate)
}

pub fn encode_aac(a: &AudioBuffer, bitrate: u32) -> Result<Vec<u8>> { Ok(encode_aac_stats(a, bitrate)?.adts) }

/// The delay this encoder puts in front of its input: the first frame is built
/// from 1024 samples of silence, so a decoder that plays the stream from its
/// first frame emits 1024 samples before the input starts. Measured on a real
/// stereo file by lining the decode up against its source: agreement peaks at
/// exactly 1024 samples and falls away at 1023 and at 1025. ADTS has nowhere
/// to say this; the MP4 track says it in an edit list.
pub const ENCODER_PRIMING: u32 = 1024;

/// AAC in an MP4 container: the same stream `encode_aac` produces, with its
/// frames carried as MP4 samples and the encoder delay declared in an edit
/// list, so a player that honours the edit list starts at the first input
/// sample. Precedent: enc/mp4_write.rs already carries an audio track beside a
/// video one; this is the audio-only case of it.
pub fn encode_m4a(a: &AudioBuffer, bitrate: u32) -> Result<Vec<u8>> {
    let enc = encode_aac_stats(a, bitrate)?;
    m4a_from_adts(&enc.adts, enc.sample_rate, enc.channels as u8)
}

/// The same stream, muxed: frames become MP4 samples, the encoder delay goes
/// into the edit list, and the sample description carries the configuration
/// the ADTS headers declared.
pub fn m4a_from_adts(adts: &[u8], sample_rate: u32, channels: u8) -> Result<Vec<u8>> {
    use crate::enc::mp4_write::{AudioSample, AudioSpec, Mp4Writer};
    let frames = aac::adts_frames(adts)?;
    if frames.is_empty() { return err("m4a: the encoder produced no frames"); }
    let mut w = Mp4Writer::new();
    w.set_audio(AudioSpec {
        sample_rate,
        channels,
        asc: aac::audio_specific_config(sample_rate, channels)?,
        priming: ENCODER_PRIMING,
    })?;
    for f in &frames {
        w.push_audio(AudioSample::new(adts[f.start..f.end].to_vec(), 1024 * f.blocks as u32))?;
    }
    w.finish()
}

pub fn convert(input: &[u8], to: Format) -> Result<Vec<u8>> { encode(&read_bytes(input)?, to) }

pub fn stream_from_buffer(a: &AudioBuffer) -> StreamFormat {
    let mut f = a.stream;
    f.total_frames = Some(a.frames() as u64);
    f
}

pub trait Source {
    fn format(&self) -> StreamFormat;
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize>;

    fn read_into_block(&mut self, out: &mut AudioBlock, max_frames: usize) -> Result<usize> {
        if out.stream.format.is_float() {
            return err("audio: read_into_block is for integer streams; a float source keeps its own block");
        }
        let mut v = Vec::new();
        let n = self.read_block(&mut v, max_frames)?;
        out.samples = BlockSamples::Int(v);
        Ok(n)
    }
}

pub struct BufferSource<'a> { f: StreamFormat, s: &'a [i32], pos: usize, nch: usize }
impl<'a> BufferSource<'a> {
    pub fn new(a: &'a AudioBuffer) -> Result<Self> {
        Ok(BufferSource { f: stream_from_buffer(a), s: int_samples(a)?, pos: 0, nch: a.stream.channels().max(1) as usize })
    }
}
impl<'a> Source for BufferSource<'a> {
    fn format(&self) -> StreamFormat { self.f }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        let nch = self.nch;
        let frames = (self.s.len() - self.pos) / nch;
        let n = frames.min(max_frames);
        out.clear();
        out.extend_from_slice(&self.s[self.pos..self.pos + n * nch]);
        self.pos += n * nch;
        Ok(n)
    }
}

pub fn open_source(path: &str) -> Result<Box<dyn Source>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
    // 1024 bytes rather than 12: a transport stream is recognised by its
    // packet grid, and two packets of 188 bytes are the least that shows one.
    let mut head = [0u8; 1024];
    let n = f.read(&mut head).map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
    f.seek(SeekFrom::Start(0)).map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
    if n >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE" {
        return Ok(Box::new(wav::WavReader::new(f)?));
    }
    if n >= 4 && &head[0..4] == b"fLaC" {
        return Ok(Box::new(flac::FlacReader::new(f)?));
    }
    
    if aac::is_adts(&head[..n]) {
        return Ok(Box::new(AacSource::open(path)?));
    }
    
    if crate::media::container::mp4::is_mp4(&head[..n])
        || crate::media::container::mkv::is_mkv(&head[..n])
    {
        let d = std::fs::read(path)
            .map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
        return container_source(d);
    }
    // An AVI keeps its sound as bare frames with the config in the format
    // chunk, so it is neither an MP3 file nor an MP4 and no decoder can start
    // on the file as it stands. Cutting a window out of an .avi needs this,
    // and so does converting one whose sound is MP3: the frames have to come
    // out of the container first.
    if n >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI " {
        let d = std::fs::read(path)
            .map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
        return avi_source(&d);
    }
    // An FLV keeps its sound the same way an AVI does: the frames are bare
    // inside tags, with the AAC configuration in a tag of its own, so no
    // decoder can start on the file as it stands.
    if crate::media::container::flv::detect(&head[..n]) {
        let d = std::fs::read(path)
            .map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
        return flv_source(&d);
    }
    // A transport stream interleaves its streams in 188-byte packets, so its
    // sound is neither a bare file nor a track any decoder can start on: the
    // packets have to be put back into one run of frames first. MPEG audio and
    // ADTS are both self-framing once that is done.
    if crate::media::container::mpegts::detect(&head[..n]).is_some() {
        let d = std::fs::read(path)
            .map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
        return ts_source(&d);
    }
    if looks_like_ogg(&head[..n]) {
        let d = std::fs::read(path)
            .map_err(|e| super::util::MediaError(format!("{path}: {e}")))?;
        return ogg_source(&d);
    }
    if looks_like_mp3(&head[..n]) {
        // A Layer I file is MPEG audio this build does not decode, and it is
        // refused by the layer it states rather than handed to the Layer III
        // decoder, which would hunt for its own sync word inside it. A Layer II
        // file is read by read_file, which routes it to the Layer II decoder.
        if let Some(layer) = mpeg_audio_layer(&head[..n])
            && layer == 1 {
                return err("mp3: this file's frames are MPEG audio Layer 1, and this build decodes \
                           Layer III and Layer II; nothing was written");
            }
        let b = read_file(path)?;
        let frames = b.frames();
        let f2 = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?.with_total_frames(frames as u64);
        return Ok(Box::new(OwnedSource { f: f2, s: int_samples(&b)?.to_vec(), pos: 0, nch: b.stream.channels().max(1) as usize }));
    }
    err("unrecognized audio format")
}

/// The sound track of an MPEG transport stream, decoded.
///
/// The demuxer hands back one packet per audio frame, because it reads each
/// frame's own length out of the elementary stream, so the frames only have to
/// be put back in order. What comes out is the same bytes a bare .mp2 or .adts
/// file holds, and it is handed to the reader that would read such a file: a
/// Layer II track inside a transport stream is then treated exactly like a
/// Layer II file, by the same decoder and with the same refusal by version.
fn ts_source(d: &[u8]) -> Result<Box<dyn Source>> {
    use crate::media::container::mpegts;
    let demux = mpegts::read(d)?;
    let Some((index, a)) = demux
        .streams
        .iter()
        .enumerate()
        .find(|(_, s)| s.kind == mpegts::Kind::Audio)
    else {
        return err("mpegts: this file has no sound track, so there is nothing to cut");
    };
    match a.stream_type {
        // MPEG-1 and MPEG-2 audio (Layer I, II or III, as the frames state)
        // and ADTS AAC. Everything else the map can name is refused by name
        // rather than decoded as something it is not.
        0x03 | 0x04 | 0x0f => {}
        t => {
            return err(format!(
                "audio: the first audio track is {} (stream type 0x{t:02X}); this build does not \
                 decode it",
                mpegts::codec_label(t)
            ))
        }
    }
    let mut es: Vec<u8> = Vec::new();
    for p in demux.packets.iter().filter(|p| p.stream == index) {
        es.extend_from_slice(&p.data);
    }
    if es.is_empty() {
        return err("mpegts: the sound track carries no frames");
    }
    let b = read_bytes(&es)?;
    let frames = b.frames();
    let f = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?
        .with_total_frames(frames as u64);
    let nch = b.stream.channels().max(1) as usize;
    Ok(Box::new(OwnedSource { f, s: int_samples(&b)?.to_vec(), pos: 0, nch }))
}

/// The sound track of an AVI, decoded.
///
/// An AVI states its sound in the format chunk and stores the frames bare, so
/// the bytes in the file are not a stream any decoder here can start on: MP3
/// frames are self-describing and are handed over as they are, and raw AAC
/// frames are given the ADTS header the format chunk describes.
fn avi_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let demux = crate::media::container::avi::read(d)?;
    let Some(index) = demux
        .streams
        .iter()
        .position(|s| s.kind == crate::media::container::avi::Kind::Audio)
    else {
        return err("avi: this file has no sound track, so there is nothing to cut");
    };
    let a = &demux.streams[index];
    if a.sample_rate == 0 || a.channels == 0 {
        return err("avi: the sound track states no sample rate or no channels");
    }
    // Policy, decided deliberately: an AAC track in AVI keeps its encoder's
    // 1,024-sample delay, because AVI states no edit list and the reference
    // decoder keeps it too - measured, 90,112 samples from both on
    // a real AAC stream the tree no longer carries. We match the reference rather than being
    // more correct than the ecosystem, so a file written by someone else sounds
    // the same in both. Do not "fix" this to trim where the reference does not.
    match a.format_tag {
        // 0x0050 is MPEG audio Layer I or II and 0x0055 is Layer III. Both are
        // MPEG audio, and both are decoded by the layer their frames state: a
        // file whose tag and frames disagree is decoded as what it is instead of
        // failing as what it claimed to be.
        0x0050 | 0x0055 => {
            let mut all = Vec::new();
            for p in demux.packets.iter().filter(|p| p.stream == index) {
                all.extend_from_slice(&p.data);
            }
            if all.is_empty() { return err("avi: the sound track carries no frames"); }
            let b = decode_mpeg_audio(&all)?;
            let frames = b.frames();
            let f2 = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?
                .with_total_frames(frames as u64);
            let nch = b.stream.channels().max(1) as usize;
            Ok(Box::new(OwnedSource { f: f2, s: int_samples(&b)?.to_vec(), pos: 0, nch }))
        }
        0x00ff => {
            let mut adts = Vec::new();
            for p in demux.packets.iter().filter(|p| p.stream == index) {
                adts.extend(aac_enc::adts_frame(&p.data, 2, a.sample_rate, a.channels as u8)?);
            }
            if adts.is_empty() { return err("avi: the sound track carries no frames"); }
            let pcm = aac_dec::decode_to_pcm16(&adts)?;
            let ints: Vec<i32> = pcm.samples.iter().map(|&s| s as i32).collect();
            let b = int_block(pcm.sample_rate, pcm.channels, 16, ints)?;
            let frames = b.frames();
            let f2 = b.stream.with_total_frames(frames as u64);
            let nch = b.stream.channels().max(1) as usize;
            Ok(Box::new(OwnedSource { f: f2, s: int_samples(&b)?.to_vec(), pos: 0, nch }))
        }
        tag => err(format!(
            "avi: the sound in this file is format 0x{tag:04x}, and this build decodes AAC and MP3 out of an AVI"
        )),
    }
}

/// The sound track of an FLV, decoded.
///
/// An FLV states its sound format in each audio tag and stores the frames bare
/// after it, with the AAC configuration arriving as a tag of its own, so the
/// bytes in the file are not a stream any decoder here can start on: MP3 frames
/// describe themselves and are handed over as they are, and raw AAC frames are
/// given the ADTS header the configuration describes.
fn flv_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let demux = crate::media::container::flv::read(d)?;
    let Some(index) = demux
        .streams
        .iter()
        .position(|s| s.kind == crate::media::container::flv::Kind::Audio)
    else {
        return err("flv: this file has no sound track, so there is nothing to cut");
    };
    let a = &demux.streams[index];
    let frames = || demux.packets.iter().filter(move |p| p.stream == index);
    match a.codec_id {
        2 | 14 => {
            let mut all = Vec::new();
            for p in frames() {
                all.extend_from_slice(&p.data);
            }
            if all.is_empty() {
                return err("flv: the sound track carries no frames");
            }
            let b = decode_mpeg_audio(&all)?;
            let n = b.frames();
            let f2 = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?
                .with_total_frames(n as u64);
            let nch = b.stream.channels().max(1) as usize;
            Ok(Box::new(OwnedSource { f: f2, s: int_samples(&b)?.to_vec(), pos: 0, nch }))
        }
        10 => {
            if a.sample_rate == 0 || a.channels == 0 {
                return err("flv: the AAC configuration states no sample rate or no channels");
            }
            let mut adts = Vec::new();
            for p in frames() {
                adts.extend(aac_enc::adts_frame(&p.data, 2, a.sample_rate, a.channels)?);
            }
            if adts.is_empty() {
                return err("flv: the sound track carries no frames");
            }
            let pcm = aac_dec::decode_to_pcm16(&adts)?;
            let ints: Vec<i32> = pcm.samples.iter().map(|&s| s as i32).collect();
            let b = int_block(pcm.sample_rate, pcm.channels, 16, ints)?;
            let n = b.frames();
            let f2 = b.stream.with_total_frames(n as u64);
            let nch = b.stream.channels().max(1) as usize;
            Ok(Box::new(OwnedSource { f: f2, s: int_samples(&b)?.to_vec(), pos: 0, nch }))
        }
        other => err(format!(
            "flv: the sound in this file is {}, and this build decodes AAC and MP3 out of an FLV",
            crate::media::container::flv::audio_label(other)
        )),
    }
}

fn container_source(d: Vec<u8>) -> Result<Box<dyn Source>> {
    match first_track(&d)? {
        None => err("audio: the container has no audio track"),
        Some(TrackCodec::Aac) => Ok(Box::new(AacSource::from_bytes(d)?)),
        Some(TrackCodec::Mp3) => mp3_track_source(&d),
        Some(TrackCodec::Mp2) => mp2_track_source(&d),
        // Vorbis keeps its place in the enum as a named Other: the enum is
        // matched in src/video.rs, which this lane does not own, and a new
        // variant there would stop that file compiling for a reason that has
        // nothing to do with video.
        Some(TrackCodec::Other(s)) if s.starts_with("Vorbis (A_VORBIS)") => vorbis_track_source(&d),
        Some(c) if c.is_lossless() => Ok(Box::new(track::TrackReader::new(d, &c)?)),
        Some(other) => err(other.undecoded()),
    }
}

/// The sound track of a Matroska or WebM file whose audio is Vorbis.
///
/// Matroska does not store the three Vorbis headers as blocks. It packs all
/// three into the track's CodecPrivate, each one prefixed with its length
/// written as a run of bytes: a byte of 255 continues into the next, anything
/// else ends the number. The blocks are the audio packets. So the headers come
/// out of CodecPrivate and the sound comes out of the blocks, and neither is an
/// Ogg page - which is why this cannot go through `ogg::logical`, the path a
/// bare .ogg takes.
///
/// The end of the sound comes from the file: a Matroska writer states the trim
/// on the last block as DiscardPadding, in nanoseconds, and this reader drops
/// that many samples after decoding every block. The segment duration is not
/// used for this - it is stated in milliseconds and truncating to it would be a
/// short count chosen by a field that cannot express the boundary.
fn vorbis_track_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let (tracks, seconds) = mkv::tracks(d)?;
    let t = tracks
        .into_iter()
        .find(|t| t.is_audio())
        .ok_or_else(|| MediaError("audio: the container has no audio track".into()))?;
    let headers = xiph_headers(&t.codec_private)?;
    if headers.len() < 3 {
        return err(format!(
            "vorbis: the track's CodecPrivate holds {} header packets, and a Vorbis track needs three",
            headers.len()
        ));
    }
    // One decoder for the whole track, which means the overlap state carries
    // across a join: a file made by splicing two independent Vorbis streams is
    // decoded as one continuous stream, while ffmpeg's decoder restarts at the
    // splice. That is not a decision anyone made here, it is what one decoder for
    // the track does. A stream that has been spliced cannot be detected from the
    // blocks, so nothing in this route could choose differently without a rule;
    // the reference table's compare limit is where the difference is stated.
    let mut dec = vorbis::Vorbis::parse(&headers[0], &headers[1], &headers[2])?;
    let rate = dec.rate();
    let nch = dec.channels().max(1);
    let mut packets = Vec::with_capacity(t.packets.len());
    for (off, len) in &t.packets {
        let a = *off as usize;
        let b = a + *len as usize;
        if b > d.len() {
            return err(format!("audio: a track block at {a}+{len} runs past the end of the file"));
        }
        packets.push(ogg::Packet { data: d[a..b].to_vec(), granule: None, bos: false, eos: false });
    }
    let pcm = dec.decode_packets(&packets)?;
    // The same scale the bare .ogg path uses, so a Vorbis track and a Vorbis
    // file of the same sound come out with the same numbers.
    let mut s: Vec<i32> = pcm
        .iter()
        .map(|&x| (x as f64 * 32768.0).round().clamp(-32768.0, 32767.0) as i32)
        .collect();
    let (skip, take) = track::first_track_edit(d)?;
    // Nothing comes off the front. Matroska's block timestamps already place the
    // first block where the sound starts, so dropping the container's CodecDelay
    // again cuts real sound. This fixture states CodecDelay 2,902,494 ns, which is
    // 128 samples at 44.1 kHz; measured against the chirp, dropping it puts the
    // decode 128 samples late, and the decoder's own first output is already
    // aligned with the source.
    if let Some(n) = take {
        s.truncate((n as usize).saturating_mul(nch).min(s.len()));
    }
    // Every block in the file is decoded and counted. The end is NOT taken from
    // the segment duration: Matroska states that in milliseconds, and stopping at
    // a rounded duration is truncation, not decoding. A count that is short
    // because the container rounded is a bug no tolerance covers.
    //
    // Where the sound ends inside the last block IS stated, by DiscardPadding on
    // that block, and a reader that decodes every block has to honour it. This
    // fixture states 12,879,819 ns, which is 568 samples at 44.1 kHz; before this
    // was read the decode carried those 568 samples of the encoder's tail, so the
    // Matroska row was 568 longer than the Ogg row of the same sound. Ignoring a
    // stated trim is a defect of this reader, not a property of the container.
    let pad_ns: i64 = t.discard_pad_ns.iter().filter(|n| **n > 0).sum();
    if pad_ns > 0 && rate > 0 {
        let pad = (pad_ns as f64 * rate as f64 / 1e9).round().max(0.0) as usize;
        let keep = s.len().saturating_sub(pad.saturating_mul(nch));
        s.truncate(keep);
    }
    let _ = (seconds, skip);
    let frames = (s.len() / nch) as u64;
    let f = stream_int(rate, nch as u16, 16)?.with_total_frames(frames);
    Ok(Box::new(OwnedSource { f, s, pos: 0, nch }))
}

/// The Xiph-laced packets in a Matroska CodecPrivate: a count byte (packets
/// less one), then that many lengths as runs of 255-continued bytes, then the
/// packets. The last packet carries no length and runs to the end of
/// CodecPrivate - that is how ffmpeg's own Matroska demuxer reads it, and a
/// file written by its muxer has no length for the setup header.
fn xiph_headers(cp: &[u8]) -> Result<Vec<Vec<u8>>> {
    if cp.is_empty() {
        return err("vorbis: the track's CodecPrivate is empty");
    }
    // A count byte (packets less one), then that many lengths as runs of
    // 255-continued bytes, then the packets one after another. The last packet
    // carries no length and runs to the end of CodecPrivate - that is how
    // ffmpeg's own Matroska demuxer reads it, and a file from its muxer has no
    // length for the setup header.
    let want = cp[0] as usize + 1;
    let mut sizes = Vec::with_capacity(want - 1);
    let mut at = 1usize;
    for _ in 0..want - 1 {
        let mut len = 0usize;
        loop {
            if at >= cp.len() {
                return err("vorbis: the track's CodecPrivate ends inside a header length");
            }
            let b = cp[at];
            at += 1;
            len += b as usize;
            if b != 255 {
                break;
            }
        }
        sizes.push(len);
    }
    let mut out = Vec::with_capacity(want);
    for len in sizes {
        if at + len > cp.len() {
            return err(format!(
                "vorbis: a header of {len} bytes at {at} runs past the end of CodecPrivate"
            ));
        }
        out.push(cp[at..at + len].to_vec());
        at += len;
    }
    out.push(cp[at..].to_vec());
    Ok(out)
}

fn mp3_track_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let bytes = track::first_track_bytes(d)?;
    let (skip, take) = track::first_track_edit(d)?;
    let b = decode_mpeg_audio(&bytes)?;
    let nch = b.stream.channels().max(1) as usize;
    let mut s = int_samples(&b)?.to_vec();
    
    if skip > 0 {
        let drop = (skip as usize).saturating_mul(nch).min(s.len());
        s.drain(..drop);
    }
    if let Some(n) = take {
        s.truncate((n as usize).saturating_mul(nch).min(s.len()));
    }
    let frames = s.len() / nch;
    let f = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?
        .with_total_frames(frames as u64);
    Ok(Box::new(OwnedSource { f, s, pos: 0, nch }))
}

/// The sound track of a Matroska file whose audio is MPEG-1 Audio Layer II.
///
/// This is the MP3 path with a different decoder: the container's packets are
/// concatenated into one run of frames, the decoder reads them, and the
/// container's own delay is dropped from the front. Layer II has no bit
/// reservoir and no frame dependency, so a run of frames out of Matroska
/// blocks is the same bitstream a bare .mp2 file holds.
fn mp2_track_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let bytes = track::first_track_bytes(d)?;
    let (skip, take) = track::first_track_edit(d)?;
    let b = decode_mpeg_audio(&bytes)?;
    let nch = b.stream.channels().max(1) as usize;
    let mut s = int_samples(&b)?.to_vec();
    if skip > 0 {
        let drop = (skip as usize).saturating_mul(nch).min(s.len());
        s.drain(..drop);
    }
    if let Some(n) = take {
        s.truncate((n as usize).saturating_mul(nch).min(s.len()));
    }
    let frames = s.len() / nch;
    let f = stream_int(b.stream.sample_rate, b.stream.channels(), b.stream.source_bits)?
        .with_total_frames(frames as u64);
    Ok(Box::new(OwnedSource { f, s, pos: 0, nch }))
}

fn ogg_source(d: &[u8]) -> Result<Box<dyn Source>> {
    let b = ogg_audio(d)?;
    let frames = b.frames();
    let nch = b.stream.channels().max(1) as usize;
    let s: Vec<i32> = match &b.samples {
        BlockSamples::Int(v) => v.clone(),
        BlockSamples::Float(v) => v
            .iter()
            .map(|&x| (x as f64 * 32768.0).round().clamp(-32768.0, 32767.0) as i32)
            .collect(),
    };
    let f = stream_int(b.stream.sample_rate, b.stream.channels(), 16)?.with_total_frames(frames as u64);
    Ok(Box::new(OwnedSource { f, s, pos: 0, nch }))
}

pub struct OwnedSource { f: StreamFormat, s: Vec<i32>, pos: usize, nch: usize }
impl Source for OwnedSource {
    fn format(&self) -> StreamFormat { self.f }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        let nch = self.nch;
        let frames = (self.s.len() - self.pos) / nch;
        let n = frames.min(max_frames);
        out.clear();
        out.extend_from_slice(&self.s[self.pos..self.pos + n * nch]);
        self.pos += n * nch;
        Ok(n)
    }
}

pub struct AacSource { r: aac_dec::AacReader, f: StreamFormat }

impl AacSource {
    pub fn open(path: &str) -> Result<AacSource> {
        let r = aac_dec::AacReader::open(path)?;
        let f = stream_int(r.sample_rate(), r.channels(), 16)?;
        Ok(AacSource { r, f })
    }
    
    pub fn from_bytes(d: Vec<u8>) -> Result<AacSource> {
        let r = aac_dec::AacReader::from_bytes(d)?;
        let f = stream_int(r.sample_rate(), r.channels(), 16)?;
        Ok(AacSource { r, f })
    }
}

impl Source for AacSource {
    fn format(&self) -> StreamFormat { self.f }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        out.clear();
        let nch = self.f.channels().max(1) as usize;
        let mut frames = 0usize;
        while frames < max_frames {
            match self.r.next_frame()? {
                None => break,
                Some(b) => { out.extend(b.iter().map(|&s| s as i32)); frames += b.len() / nch; }
            }
        }
        Ok(frames)
    }
}

pub struct TrimSource {
    inner: Box<dyn Source>,
    skip: u64,
    left: Option<u64>,
    
    expected: Option<u64>,
    done: u64,
    report: Option<Box<dyn FnMut(f32)>>,
}

impl TrimSource {
    pub fn new(inner: Box<dyn Source>, start: Option<f64>, dur: Option<f64>) -> TrimSource {
        let sr = inner.format().sample_rate.max(1) as f64;
        let skip = start.map(|s| (s.max(0.0) * sr).round() as u64).unwrap_or(0);
        let left = dur.map(|d| (d.max(0.0) * sr).round() as u64);
        
        let expected = inner.format().total_frames.map(|t| {
            let after_skip = t.saturating_sub(skip);
            match left {
                Some(l) => l.min(after_skip),
                None => after_skip,
            }
        });
        TrimSource { inner, skip, left, expected, done: 0, report: None }
    }

    
    pub fn reporting(mut self, report: Box<dyn FnMut(f32)>) -> TrimSource {
        self.report = Some(report);
        self
    }
}

impl Source for TrimSource {
    fn format(&self) -> StreamFormat { self.inner.format() }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        let nch = self.format().channels().max(1) as usize;
        loop {
            let want = match self.left {
                Some(0) => { out.clear(); return Ok(0); }
                Some(l) => (l as usize).min(max_frames),
                None => max_frames,
            };
            if want == 0 { out.clear(); return Ok(0); }
            let n = self.inner.read_block(out, want)?;
            if n == 0 { out.clear(); return Ok(0); }
            let mut frames = n;
            if self.skip > 0 {
                let drop_frames = self.skip.min(frames as u64) as usize;
                out.drain(..drop_frames * nch);
                self.skip -= drop_frames as u64;
                frames -= drop_frames;
                if frames == 0 { continue; }
            }
            if let Some(l) = self.left {
                if (frames as u64) > l {
                    frames = l as usize;
                    out.truncate(frames * nch);
                }
                self.left = Some(l - frames as u64);
            }
            self.done += frames as u64;
            if let (Some(t), Some(r)) = (self.expected, self.report.as_mut())
                && t > 0 {
                    (*r)((self.done as f32 / t as f32).clamp(0.0, 1.0));
                }
            return Ok(frames);
        }
    }
}

pub fn convert_file_range(
    inp: &str,
    out: &str,
    start: Option<f64>,
    dur: Option<f64>,
    report: Option<Box<dyn FnMut(f32)>>,
) -> Result<()> {
    use std::io::{BufWriter, Write};
    let fmt = Format::from_extension(out).ok_or_else(|| super::util::MediaError("output must be .wav, .flac, .aac or .m4a".into()))?;
    let src = open_source(inp)?;
    sigha_base::stageclock::mark("audio.open");
    let mut src = TrimSource::new(src, start, dur);
    if let Some(r) = report {
        src = src.reporting(r);
    }
    let f = std::fs::File::create(out).map_err(|e| super::util::MediaError(format!("{out}: {e}")))?;
    let mut w = BufWriter::with_capacity(1 << 20, f);
    match fmt {
        Format::Wav => wav::write_to(&mut src, &mut w)?,
        Format::Flac => flac::encode_stream(&mut src, &mut w)?,
        
        Format::Aac => {
            let ch = src.format().channels().max(1);
            aac_stream::encode_source(&mut src, if ch > 1 { 128_000 } else { 96_000 }, &mut w)?;
        }
        Format::M4a => {
            let ch = src.format().channels().max(1);
            let bitrate = if ch > 1 { 128_000 } else { 96_000 };
            let mut adts: Vec<u8> = Vec::new();
            aac_stream::encode_source(&mut src, bitrate, &mut adts)?;
            let bytes = m4a_from_adts(&adts, src.format().sample_rate, ch as u8)?;
            w.write_all(&bytes).map_err(|e| super::util::MediaError(format!("{out}: {e}")))?;
        }
        Format::OggVorbis => {
            return err("audio: this build has no Vorbis encoder; .ogg is an input format here")
        }
    }
    sigha_base::stageclock::mark("audio.encode");
    w.flush().map_err(|e| super::util::MediaError(format!("{out}: {e}")))?;
    Ok(())
}

pub fn convert_file(inp: &str, out: &str) -> Result<()> { convert_file_range(inp, out, None, None, None) }
