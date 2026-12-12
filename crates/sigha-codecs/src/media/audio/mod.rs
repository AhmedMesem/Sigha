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
    // fixtures/audio/chirp_aac.avi. We match the reference rather than being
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layer_of_a_frame_header_is_read_as_the_format_numbers_it() {
        // MPEG-1 Layer II, 192 kbps, 48 kHz.
        assert_eq!(mpeg_audio_layer(&[0xFF, 0xFD, 0xA4, 0x40]), Some(2));
        // MPEG-1 Layer III.
        assert_eq!(mpeg_audio_layer(&[0xFF, 0xFB, 0x90, 0x40]), Some(3));
        // MPEG-1 Layer I.
        assert_eq!(mpeg_audio_layer(&[0xFF, 0xFF, 0x90, 0x40]), Some(1));
        assert_eq!(mpeg_audio_layer(b"ID3\x03"), None, "a tag says nothing about the frames");
        assert_eq!(mpeg_audio_layer(&[0xFF, 0xEB, 0x90, 0x40]), None, "the reserved version");
        assert_eq!(mpeg_audio_layer(&[0xFF, 0xFD, 0xF4, 0x40]), None, "the reserved bitrate");
    }

    /// A Layer I file is refused by the layer it states, and a Layer II file is
    /// answered by the Layer II decoder and not by the Layer III one.
    ///
    /// The defect the Layer I refusal pins: such a file was handed to the Layer
    /// III decoder, which scans for its own sync word, found a false one inside
    /// the payload and failed with "window switching with block_type 0" - an
    /// error from inside a decoder that should never have seen the file. A false
    /// sync that parsed far enough could have decoded bytes into sound instead
    /// of failing.
    /// What this test does not guard: the samples. Shifting every Layer II
    /// sample by one leaves it green, because it asks whether the route reaches
    /// the decoder and whether a Layer I file is refused by name, not what comes
    /// out. The values are guarded by the reference row in
    /// fixtures/audio/mp2.reference.table, which is where a decode that drifts
    /// has to fail.
    #[test]
    fn a_layer_two_file_reaches_the_layer_two_decoder_and_a_layer_one_file_is_refused() {
        let dir = std::env::temp_dir();
        // Layer I: refused by the layer it states, before any decoder runs.
        let mut d = vec![0xFFu8, 0xFF, 0xA4, 0x40];
        d.resize(4000, 0x55);
        let p = dir.join(format!("sigha-mp1-{}.mp1", std::process::id()));
        std::fs::write(&p, &d).unwrap();
        match open_source(&p.to_string_lossy()) {
            Ok(_) => panic!("a Layer I file is not decoded here"),
            Err(e) => {
                let m = e.to_string();
                assert!(m.contains("Layer 1"), "{m}");
                assert!(m.contains("Layer II"), "{m}");
            }
        }
        let _ = std::fs::remove_file(&p);

        // Layer II: the Layer II decoder is the one that answers. This file
        // states MPEG-2 Layer II, which only that decoder can refuse by name.
        let mut d = vec![0xFFu8, 0xF5, 0xA4, 0x40];
        d.resize(4000, 0x55);
        let p = dir.join(format!("sigha-mp2-{}.mp2", std::process::id()));
        std::fs::write(&p, &d).unwrap();
        match open_source(&p.to_string_lossy()) {
            Ok(_) => panic!("MPEG-2 Layer II is not decoded here"),
            Err(e) => {
                let m = e.to_string();
                assert!(m.contains("MPEG-2"), "{m}");
                assert!(m.contains("MPEG-1 Layer II"), "{m}");
            }
        }
        let _ = std::fs::remove_file(&p);
    }

    fn a_tone(sample_rate: u32, channels: u16) -> AudioBuffer {
        let frames = 4_800usize;
        let samples: Vec<i32> = (0..frames * channels as usize)
            .map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i32)
            .collect();
        int_block(sample_rate, channels, 16, samples).expect("a block")
    }

    #[test]
    fn an_m4a_is_described_from_its_track_rather_than_refused() {
        let b = a_tone(48_000, 2);
        let m4a = encode_m4a(&b, 128_000).expect("an m4a");
        let i = probe(&m4a).expect("the file the audio route converts is described, not refused");
        assert_eq!(i.format, Format::M4a);
        assert_eq!(i.sample_rate, 48_000);
        assert_eq!(i.channels, 2);
        assert_eq!(i.bits, 16);
    }

    #[test]
    fn a_matroska_file_says_it_is_matroska_instead_of_unrecognised() {
        let mut mka = vec![0x1A, 0x45, 0xDF, 0xA3];
        mka.extend_from_slice(&[0u8; 64]);
        let e = probe(&mka).unwrap_err();
        assert!(e.to_string().contains("Matroska"), "{}", e);
    }
}

/// The sound of an AVI, read.
///
/// An AVI keeps its sound as bare frames with the config in the format chunk,
/// so nothing here could open one at all: cutting a clip out of an .avi failed
/// with "unrecognized audio format" even when the sound was AAC. The fixture is
/// built here rather than checked in: the AVI writer takes a reader's own
/// description of a file, and the sound comes from the MP3 the tree already
/// keeps for its decoder tests.
#[cfg(test)]
mod avi_sound_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::media::container::avi::{Demux, Kind, Packet};

    fn mp3_bytes() -> Vec<u8> {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.mp3");
        std::fs::read(p).expect("the reference mp3 the decoder tests use")
    }

    /// The sound alone, in the first position, which is how an AVI numbers it.
    fn demux_with_mp3_only(bytes: &[u8]) -> Demux {
        let stream = crate::media::container::avi::Stream {
            number: 0,
            kind: Kind::Audio,
            label: "mp3",
            handler: [0x55, 0, 0, 0],
            time_base: (1, 25),
            start: 0,
            length: 1,
            sample_rate: 44100,
            block_align: 0,
            bits: 0,
            width: 0,
            height: 0,
            avg_bytes_per_sec: 16000,
            compression: [0; 4],
            format_tag: 0x55,
            channels: 1,
            config: Vec::new(),
        };
        Demux {
            streams: vec![stream],
            packets: vec![Packet { stream: 0, pts: 0, dts: 0, duration: None, key: true, data: bytes.to_vec() }],
            skipped: Vec::new(),
            frame_micros: 40_000,
            width: 0,
            height: 0,
            indexed: true,
            chunks: 1,
            padding: 0,
            containers: 1,
        }
    }

    fn avi_with_mp3_only(bytes: &[u8]) -> Vec<u8> {
        crate::media::container::avi_mux::write(&demux_with_mp3_only(bytes)).expect("writes an avi").bytes
    }

    fn avi_with_mp3(bytes: &[u8]) -> Vec<u8> {
        let stream = crate::media::container::avi::Stream {
            number: 1,
            kind: Kind::Audio,
            label: "mp3",
            handler: [0x55, 0, 0, 0],
            time_base: (1, 25),
            start: 0,
            length: 1,
            sample_rate: 44100,
            block_align: 0,
            bits: 0,
            width: 0,
            height: 0,
            avg_bytes_per_sec: 16000,
            compression: [0; 4],
            format_tag: 0x55,
            channels: 1,
            config: Vec::new(),
        };
        let video = crate::media::container::avi::Stream {
            number: 0,
            kind: Kind::Video,
            label: "mpeg4",
            handler: *b"FMP4",
            time_base: (1, 25),
            start: 0,
            length: 1,
            sample_rate: 0,
            block_align: 0,
            bits: 0,
            width: 64,
            height: 48,
            avg_bytes_per_sec: 0,
            compression: *b"FMP4",
            format_tag: 0,
            channels: 0,
            config: Vec::new(),
        };
        let d = Demux {
            streams: vec![video, stream],
            packets: vec![
                Packet { stream: 0, pts: 0, dts: 0, duration: None, key: true, data: vec![0, 0, 1, 0xb6, 0x11] },
                Packet { stream: 1, pts: 0, dts: 0, duration: None, key: true, data: bytes.to_vec() },
            ],
            skipped: Vec::new(),
            frame_micros: 40_000,
            width: 0,
            height: 0,
            indexed: true,
            chunks: 1,
            padding: 0,
            containers: 1,
        };
        crate::media::container::avi_mux::write(&d).expect("writes an avi").bytes
    }

    /// The frames a decoder gets out of the AVI are the frames the MP3 decoder
    /// gets out of the same bytes, so the container neither drops nor duplicates
    /// sound on the way through.
    #[test]
    fn the_sound_of_an_avi_is_the_sound_of_its_mp3() {
        let mp3 = mp3_bytes();
        let file = avi_with_mp3(&mp3);
        let path = std::env::temp_dir()
            .join(format!("sigha-avi-sound-{}.avi", std::process::id()));
        std::fs::write(&path, &file).expect("writes the fixture");
        let path_s = path.to_string_lossy().into_owned();

        let want = mp3::decode(&mp3).expect("the reference decodes");
        let mut src = open_source(&path_s).expect("an avi with mp3 sound is a file this build reads");
        assert_eq!(src.format().sample_rate, want.stream.sample_rate);
        assert_eq!(src.format().channels(), want.stream.channels());
        let mut got: Vec<i32> = Vec::new();
        loop {
            let mut block = Vec::new();
            let n = src.read_block(&mut block, 4096).expect("reads");
            if n == 0 { break; }
            got.extend_from_slice(&block);
        }
        let nch = want.stream.channels().max(1) as usize;
        assert_eq!(got.len() / nch, want.frames(), "same number of frames, none lost");
        assert_eq!(got, int_samples(&want).unwrap().to_vec(), "the same samples in the same order");
        let _ = std::fs::remove_file(&path);
    }

    /// A file whose only stream is the sound is written and read back with its
    /// sound in it, which is the case a caller gets by numbering the one stream
    /// it has as 0.
    #[test]
    fn an_avi_whose_only_stream_is_sound_keeps_its_sound() {
        let mp3 = mp3_bytes();
        let file = avi_with_mp3_only(&mp3);
        let back = crate::media::container::avi::read(&file).expect("reads back");
        assert_eq!(back.streams.len(), 1, "one stream in, one stream out");
        assert_eq!(back.packets.len(), 1, "the sound chunk comes back");
        assert!(back.skipped.is_empty(), "nothing dropped");
    }

    /// A stream numbered 1 in the first position is refused rather than written
    /// into a file whose chunks name a stream the header does not declare.
    ///
    /// This is the defect the test above cannot see: an AVI has no stream
    /// number in its header at all, so a stream is numbered by its position.
    /// Written the other way the file reads back with no packets and no
    /// complaint, which is silence with nothing said about it.
    #[test]
    fn a_stream_numbered_away_from_its_position_is_refused() {
        let mp3 = mp3_bytes();
        let mut d = demux_with_mp3_only(&mp3);
        d.streams[0].number = 1;
        let e = crate::media::container::avi_mux::write(&d).expect_err("refused").to_string();
        assert!(e.contains("position"), "the refusal names the rule: {e}");
    }
}

#[cfg(test)]
mod fuzz_regression_audio_97 {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// audio--97: the file the gate's sweep saved, where the LPC predictor
    /// multiplied a coefficient by a sample with plain arithmetic and the
    /// product went past 64 bits - a panic in a debug build and a wrapped
    /// sample in a release one. The arithmetic is checked now, so these exact
    /// bytes have to come back as a refusal that says what is wrong; the
    /// sentence is the test, because a refusal that comes back empty tells the
    /// user nothing.
    #[test]
    fn the_lpc_overflow_case_is_refused_by_name() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fuzz/regressions/audio--97.bin"
        );
        let bytes = std::fs::read(path).expect("the case is in the tree");
        match read_bytes(&bytes) {
            Ok(_) => panic!("audio--97 is a damaged FLAC and must not decode as if it were sound"),
            Err(e) => {
                let m = e.to_string();
                assert!(m.contains("flac:"), "the refusal names the format: {m}");
                assert!(
                    m.contains("64-bit") || m.contains("damaged"),
                    "the refusal names what is wrong: {m}"
                );
            }
        }
    }
}

/// The MP3 reference table: what this build's decode of each fixture produces,
/// what the reference decoder's decode holds beside it, how far apart the two sit
/// and how much a single sample may differ.
///
/// The table is checked in rather than produced by running the external tool, so
/// the test says what was measured on the night it was measured, and a change in
/// either decoder shows up as a failing row instead of silently moving the
/// expectation with it.
#[cfg(test)]
mod reference_tables {
    use super::*;

    struct Row {
        file: String,
        ours: usize,
        reference: usize,
        align: usize,
        tolerance: i32,
        first_diff: usize,
        /// How many samples the comparison covers, when a row cannot be
        /// compared to the end. Absent means all of them.
        compare: Option<usize>,
    }

    fn rows(table: &str) -> Vec<Row> {
        let text = std::fs::read_to_string(format!(
            "{}/../../fixtures/audio/{table}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("the table is in the tree");
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let f: Vec<&str> = line.split_whitespace().collect();
            assert!(
                f.len() == 6 || f.len() == 7,
                "a table row is six columns, or seven with a compare limit: {line}"
            );
            out.push(Row {
                file: f[0].to_string(),
                ours: f[1].parse().expect("ours is a number"),
                reference: f[2].parse().expect("reference is a number"),
                align: f[3].parse().expect("align is a number"),
                tolerance: f[4].parse().expect("tolerance is a number"),
                first_diff: f[5].parse().expect("first_diff is a number"),
                compare: if f.len() == 7 { Some(f[6].parse().expect("compare is a number")) } else { None },
            });
        }
        assert!(!out.is_empty(), "the table has rows");
        out
    }

    fn samples(name: &str) -> Vec<i32> {
        let p = format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"));
        let b = read_file(&p).unwrap_or_else(|e| panic!("{name} reads: {e}"));
        int_samples(&b).unwrap_or_else(|e| panic!("{name} is integer PCM: {e}")).to_vec()
    }

    fn decode(name: &str) -> Vec<i32> {
        let p = format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"));
        let mut s = open_source(&p).unwrap_or_else(|e| panic!("{name} converts: {e}"));
        let mut out = Vec::new();
        let mut buf: Vec<i32> = Vec::new();
        loop {
            let n = s.read_block(&mut buf, 4096).expect("it reads");
            if n == 0 { break; }
            out.extend_from_slice(&buf);
        }
        out
    }

    /// MP3: the same samples as the reference, within the stated tolerance, at
    /// the stated alignment. The count and the first differing sample are both
    /// asserted, so a decode that shifts or that loses a block cannot pass on the
    /// maximum difference alone.
    #[test]
    fn mp3_matches_the_reference_within_the_stated_tolerance() {
        for row in rows("mp3.reference.table") {
            let ours = decode(&row.file);
            let reference = samples(&format!("{}.reference.flac", row.file));
            assert_eq!(ours.len(), row.ours, "{}: sample count", row.file);
            assert_eq!(reference.len(), row.reference, "{}: reference sample count", row.file);
            let mut worst = 0i32;
            let mut first = None;
            let mut compared = 0usize;
            for i in 0..ours.len().min(reference.len().saturating_sub(row.align)) {
                let d = (ours[i] - reference[i + row.align]).abs();
                if d > 0 && first.is_none() { first = Some(i); }
                worst = worst.max(d);
                compared += 1;
            }
            assert!(compared > 0, "{}: nothing was compared", row.file);
            assert!(
                worst <= row.tolerance,
                "{}: a sample differs by {worst}, and the tolerance is {}",
                row.file, row.tolerance
            );
            assert_eq!(
                first.unwrap_or(compared),
                row.first_diff,
                "{}: the first differing sample moved, so the two decodes are not aligned the way \
                 the table says",
                row.file
            );
        }
    }

    /// Layer II against the reference, in the same shape as the other two
    /// tables: the count on both sides, the alignment, the tolerance and the
    /// first sample where the two disagree. The bare file and the same sound
    /// reached through Matroska, so a container that stopped applying the stated
    /// delay would fail here as a moved first_diff rather than as a silent shift.
    #[test]
    fn mp2_matches_the_reference_within_the_stated_tolerance() {
        for row in rows("mp2.reference.table") {
            let ours = decode(&row.file);
            // The reference decodes are named after the sound they hold, not after
            // the file: the bare fixture's is mp2.reference.flac, and the container
            // one's is named after itself.
            let refname = if row.file == "reference.mp2" {
                "mp2.reference.flac".to_string()
            } else {
                format!("{}.reference.flac", row.file.trim_end_matches(".mkv"))
            };
            let reference = samples(&refname);
            assert_eq!(ours.len(), row.ours, "{}: sample count", row.file);
            assert_eq!(reference.len(), row.reference, "{}: reference sample count", row.file);
            let mut worst = 0i32;
            let mut first = None;
            let compared = row
                .compare
                .unwrap_or_else(|| ours.len().min(reference.len().saturating_sub(row.align)));
            for i in 0..compared {
                let d = (ours[i] - reference[i + row.align]).abs();
                if d > 0 && first.is_none() { first = Some(i); }
                worst = worst.max(d);
            }
            assert!(compared > 0, "{}: nothing was compared", row.file);
            assert!(worst <= row.tolerance, "{}: a sample differs by {worst}, tolerance {}", row.file, row.tolerance);
            assert_eq!(first.unwrap_or(compared), row.first_diff, "{}: the first differing sample moved", row.file);
        }
    }

    /// Vorbis: the same samples as the reference, within the same tolerance, at
    /// the same alignment. The Matroska row carries the last block's padding
    /// because the container states no granule - the row says so rather than
    /// hiding it - and the .ogg row, which does state a granule, ends exactly.
    #[test]
    fn vorbis_matches_the_reference_within_the_stated_tolerance() {
        for row in rows("vorbis.reference.table") {
            let ours = decode(&row.file);
            let reference = samples(&format!("{}.reference.flac", row.file));
            assert_eq!(ours.len(), row.ours, "{}: sample count", row.file);
            assert_eq!(reference.len(), row.reference, "{}: reference sample count", row.file);
            let mut worst = 0i32;
            let mut first = None;
            let compared = row
                .compare
                .unwrap_or_else(|| ours.len().min(reference.len().saturating_sub(row.align)));
            assert!(
                compared <= ours.len() && compared <= reference.len().saturating_sub(row.align),
                "{}: the row compares {compared} samples, past the shorter of the two decodes",
                row.file
            );
            for i in 0..compared {
                let d = (ours[i] - reference[i + row.align]).abs();
                if d > 0 && first.is_none() { first = Some(i); }
                worst = worst.max(d);
            }
            assert!(compared > 0, "{}: nothing was compared", row.file);
            assert!(worst <= row.tolerance, "{}: a sample differs by {worst}, tolerance {}", row.file, row.tolerance);
            assert_eq!(first.unwrap_or(compared), row.first_diff, "{}: the first differing sample moved", row.file);
        }
    }
}

/// The sample count each audio route yields, written out here as numbers rather
/// than read from the tables beside the fixtures.
///
/// The rows cover both ends of the split: a decoder reading a file that states
/// where the sound starts (an MP3 tag, an Ogg granule) and the same decoder
/// reading bare frames where nothing states it. Moving the priming decision out
/// of the individual decoders and into one declaration the container reconciles
/// must leave every count here unchanged. A row that moves says the
/// reconciliation is wrong, not that a decoder improved.
///
/// The tables hold the same counts for the samples compared against a reference.
/// This test states them in code, so a change that edits a table cannot move the
/// expectation with it.
///
/// Four of the five rows are measured by decoding. The Opus row is not: this
/// build reads the Ogg Opus framing and has no CELT, SILK or hybrid layer, so
/// the 96,000 is the number the file states and the decoder must produce, not a
/// count this build produces today. The row says which it is, and it asserts the
/// refusal as well, so the day the decoder lands that assertion fails and the row
/// has to be measured instead of read.
#[cfg(test)]
mod timebase_pins {
    use super::*;

    fn path(name: &str) -> String {
        format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn decode(name: &str) -> Vec<i32> {
        let p = path(name);
        let mut s = open_source(&p).unwrap_or_else(|e| panic!("{name} converts: {e}"));
        let mut out: Vec<i32> = Vec::new();
        let mut buf: Vec<i32> = Vec::new();
        loop {
            let n = s.read_block(&mut buf, 4096).expect("it reads");
            if n == 0 { break; }
            out.extend_from_slice(&buf);
        }
        out
    }

    /// One row per decoded route: the fixture, the count, and what states the
    /// start of the sound in that file.
    const PINS: &[(&str, usize, &str)] = &[
        ("chirp_tagged.mp3", 88_200, "a tag states 576, the decoder's own 529 is dropped"),
        ("chirp_mp3.avi", 89_327, "bare frames: nothing states it, so the 576 is kept"),
        ("chirp_vorbis.ogg", 88_200, "the granule states both ends"),
        ("reference.mp2", 88_704, "no tag and no container: nothing states it"),
    ];

    #[test]
    fn every_decoded_route_yields_its_pinned_sample_count() {
        for (name, want, why) in PINS {
            let got = decode(name).len();
            assert_eq!(got, *want, "{name} yields {got} samples, pinned at {want} ({why})");
        }
    }

    /// Opus: 96,000 samples at 48 kHz, stated by the file (final granule 96,312
    /// less pre-skip 312) and by the packets themselves, which hold 96,960 with
    /// 648 trimmed at the end. No decoder produces it yet, so this row pins the
    /// declaration the decoder will have to meet, and pins the refusal that says
    /// so rather than leaving the gap silent.
    #[test]
    fn the_opus_route_is_pinned_at_what_the_file_states() {
        let d = std::fs::read(path("chirp_opus.opus")).expect("the fixture is in the tree");
        let t = opus_ogg::read(&d).expect("the fixture's framing reads");
        assert_eq!(t.head.pre_skip, 312, "the pre-skip the stream states");
        assert_eq!(t.final_granule, 96_312, "the final granule the last page states");
        assert_eq!(t.samples_from_packets().expect("the TOC bytes parse"), 96_960, "the packets' own length");
        assert_eq!(t.samples_out().expect("the length is stated twice and agrees"), 96_000, "pinned sample count");
        let refused = open_source(&path("chirp_opus.opus")).is_err();
        assert!(refused, "there is a decoder for this now: measure the row instead of reading it");
    }
}

#[cfg(test)]
mod chirp_offsets {
    use super::*;

    fn path(name: &str) -> String {
        format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn wav_samples(name: &str) -> Vec<i32> {
        let b = read_file(&path(name)).expect("the fixture reads");
        int_samples(&b).expect("it is integer PCM").to_vec()
    }

    fn decode(name: &str) -> Vec<i32> {
        let mut s = open_source(&path(name)).expect("the fixture converts");
        let mut out = Vec::new();
        let mut buf: Vec<i32> = Vec::new();
        loop {
            let n = s.read_block(&mut buf, 4096).expect("it reads");
            if n == 0 { break; }
            out.extend_from_slice(&buf);
        }
        out
    }

    /// Where our decode of `a` sits against `b`: the offset that minimises the
    /// squared difference. The source is a chirp, so this has one minimum; over
    /// a periodic tone it would have one every period and prove nothing.
    fn best_offset(a: &[i32], b: &[i32], span: isize) -> isize {
        let mut best = (f64::INFINITY, 0isize);
        for off in -span..=span {
            let mut s = 0f64;
            let mut c = 0f64;
            let mut i = 0usize;
            while i < a.len() {
                let j = i as isize + off;
                if j >= 0 && (j as usize) < b.len() {
                    let d = (a[i] - b[j as usize]) as f64;
                    s += d * d;
                    c += 1.0;
                }
                i += 7;
            }
            if c > 0.0 && s / c < best.0 { best = (s / c, off); }
        }
        best.1
    }

    /// Four files, one encoder each, measured against the chirp they came from.
    ///
    /// The count and the signed offset are both asserted, because an offset can
    /// be right by coincidence when two wrong lengths cancel.
    ///
    ///   chirp_tagged.mp3  88,200 samples, offset     0  - the LAME tag states the
    ///                                                    delay, so both are trimmed
    ///   chirp_mp3.avi     89,327 samples, offset  -576  - bare frames, no tag: the
    ///                                                    encoder's 576 is kept, the
    ///                                                    decoder's own 529 skipped
    ///   chirp_aac.avi     90,112 samples, offset -1,024 - no edit list: the AAC
    ///                                                    encoder's delay is kept
    ///   chirp_aac.mp4     88,200 samples, offset     0  - the edit list states it
    ///
    /// The AAC-in-AVI row is the one that needs the reference beside it: the
    /// reference decoder produces 90,112 samples on the same file, identical to
    /// ours to one 16-bit step, so the 1,024 is the format's behaviour and not
    /// ours. That is why avi_source keeps it, and the comment there says so.
    /// The AVI sound route, deliberately rather than as a side effect of the
    /// conversion test: an .avi carries bare MP3 frames, and a route that copied
    /// those bytes through as if they were samples would still produce a file of
    /// about the right size, so a structural check cannot tell the two apart.
    /// This one decodes and holds the result against the chirp: the count and the
    /// signed offset, which a carry route cannot produce.
    ///
    /// avi_source is called directly here, so the test names the route it proves;
    /// with it sabotaged to refuse, this test fails, which is what tells the two
    /// apart.
    #[test]
    fn avi_source_decodes_the_sound_rather_than_carrying_it() {
        let src = wav_samples("chirp.wav");
        let d = std::fs::read(path("chirp_mp3.avi")).expect("the fixture is in the tree");
        let mut s = avi_source(&d).expect("the avi's sound reads");
        let mut out: Vec<i32> = Vec::new();
        let mut buf: Vec<i32> = Vec::new();
        loop {
            let n = s.read_block(&mut buf, 4096).expect("it reads");
            if n == 0 { break; }
            out.extend_from_slice(&buf);
        }
        assert_eq!(out.len(), 89_327, "the frame count of this file's MP3 frames, decoded");
        assert_eq!(best_offset(&out, &src, 3_000), -576, "the encoder's delay, kept: no LAME tag in AVI");
    }

    /// A Vorbis track in Matroska lands on its source to the sample, and it does
    /// so because the file says where the sound ends: DiscardPadding on the last
    /// block, 12,879,819 ns here, which is 568 samples. Before that element was
    /// read the decode carried the encoder's tail and came back 88,768.
    ///
    /// The segment duration is not what ends this: it is stated in milliseconds,
    /// so truncating to it would be a short count chosen by a field that cannot
    /// express the boundary, and a duration that is not a whole number of
    /// milliseconds can be up to 44 samples out at 44.1 kHz.
    ///
    /// The front is not trimmed either. The file states CodecDelay 2,902,494 ns,
    /// 128 samples, and dropping it puts the decode 128 samples late, because
    /// the block timestamps already place the first block where the sound starts.
    #[test]
    fn a_vorbis_track_in_matroska_lands_on_its_source() {
        let src = wav_samples("chirp.wav");
        let out = decode("chirp_vorbis.mkv");
        assert_eq!(out.len(), 88_200, "every block decoded, less the 568 the file says are padding");
        assert_eq!(best_offset(&out, &src, 3_000), 0, "offset against the source");
    }

    #[test]
    fn the_four_chirp_fixtures_land_where_the_container_says() {
        let src = wav_samples("chirp.wav");
        assert_eq!(src.len(), 88_200, "the source is two seconds at 44.1 kHz");
        for (name, frames, offset) in [
            ("chirp_tagged.mp3", 88_200usize, 0isize),
            ("chirp_mp3.avi", 89_327, -576),
            ("chirp_aac.avi", 90_112, -1_024),
            ("chirp_aac.mp4", 88_200, 0),
        ] {
            let out = decode(name);
            assert_eq!(out.len(), frames, "{name}: sample count");
            assert_eq!(best_offset(&out, &src, 3_000), offset, "{name}: offset against the source");
        }
    }
}




/// Every corrupted file the fuzzer has found, replayed.
///
/// A file lands here once it has crashed or hung a reader, and it stays: the
/// point of a regression corpus is that the same bytes are tried again on every
/// run, so a fix is not a fix the next refactor quietly undoes. Each one must
/// come back as an answer, either the sound or a refusal, and never as a panic.
/// A panic in a debug build is a wrapped number in a release one, and a file
/// that plays quietly wrong is the worse half of the same defect.
#[cfg(test)]
mod fuzz_regressions_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;

    fn corpus() -> Vec<(String, Vec<u8>)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fuzz/regressions");
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else { return out };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("bin") {
                continue;
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((name, std::fs::read(&p).expect("a corpus file this tree carries")));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The corpus as it stands: audio--97 (a FLAC the LPC predictor overflowed
    /// on), audio--332 (the same site, kept as the case that stays), and the
    /// three Matroska files whose sizes used to overflow or crash the walker.
    /// A file is allowed to decode or to be refused; what it is not allowed to
    /// do is panic.
    #[test]
    fn every_corrupted_file_comes_back_as_an_answer() {
        let files = corpus();
        assert!(!files.is_empty(), "the regression corpus is in the tree");
        for (name, bytes) in files {
            let decoded = read_bytes(&bytes);
            let probed = probe(&bytes);
            // What matters is that each call returned at all: a panic fails the
            // test by itself. A damaged file is allowed to decode, but a
            // refusal has to say something rather than come back empty.
            for (what, r) in [("read_bytes", decoded.map(|_| ())), ("probe", probed.map(|_| ()))] {
                if let Err(e) = r {
                    assert!(!e.to_string().is_empty(), "{name}: {what} refused with no sentence");
                }
            }
        }
    }
}

/// The layer decides the decoder, not the container.
///
/// Every route that reaches MPEG audio used to make its own choice: the bare
/// file matched on the layer bits, and each container called the Layer III
/// decoder because its own declaration said "MP3". That is a bypass waiting for
/// a reason to be used - and one arrived: a note was added to one route and the
/// Layer II stream on another came out as "mp3: no frames found", on a file
/// that had decoded a minute earlier.
///
/// These tests pin the contract from the outside, through the routes a person
/// actually opens, so the choice cannot move back out of the one function that
/// makes it.
#[cfg(test)]
mod layer_dispatch_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::media::container::avi::{Demux, Kind, Packet};

    fn mp2_bytes() -> Vec<u8> {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.mp2");
        std::fs::read(p).expect("the reference layer-two file the decoder tests use")
    }

    /// The reference file as the Layer II decoder reads it: the count every
    /// route below has to reproduce, taken from the decoder rather than written
    /// down, so a decoder that improves moves the expectation with it and a
    /// route that changes decoder does not.
    fn layer_two_samples() -> usize {
        let b = mp2::decode(&mp2_bytes()).expect("the reference file is Layer II");
        int_samples(&b).expect("the decoded block is integer").len()
    }

    /// An AVI whose sound is the reference file, under the tag given. The
    /// writer takes a reader's own description of a file, so the tag can say
    /// something the frames do not.
    fn avi_with_tag(tag: u16, bytes: &[u8]) -> Vec<u8> {
        let stream = crate::media::container::avi::Stream {
            number: 0,
            kind: Kind::Audio,
            label: "mpeg",
            handler: [0x50, 0, 0, 0],
            time_base: (1, 25),
            start: 0,
            length: 1,
            sample_rate: 44100,
            block_align: 0,
            bits: 0,
            width: 0,
            height: 0,
            avg_bytes_per_sec: 16000,
            compression: [0; 4],
            format_tag: tag,
            channels: 1,
            config: Vec::new(),
        };
        let demux = Demux {
            streams: vec![stream],
            packets: vec![Packet { stream: 0, pts: 0, dts: 0, duration: None, key: true, data: bytes.to_vec() }],
            skipped: Vec::new(),
            frame_micros: 40_000,
            width: 0,
            height: 0,
            indexed: true,
            chunks: 1,
            padding: 0,
            containers: 1,
        };
        crate::media::container::avi_mux::write(&demux).expect("writes an avi").bytes
    }

    fn samples(mut s: Box<dyn Source>) -> Vec<i32> {
        let mut out: Vec<i32> = Vec::new();
        let mut buf: Vec<i32> = Vec::new();
        loop {
            let n = s.read_block(&mut buf, 4096).expect("it reads");
            if n == 0 { break; }
            out.extend_from_slice(&buf);
        }
        out
    }

    /// 0x0050 is MPEG audio Layer I or II. Before the dispatch was one function
    /// this tag was not handled at all, so an AVI whose sound is Layer II was
    /// refused; and the route that did handle MPEG audio called the Layer III
    /// decoder, which is the bypass this pins shut.
    #[test]
    fn an_avi_whose_sound_is_layer_two_is_decoded_by_the_layer_two_decoder() {
        let want = layer_two_samples();
        let avi = avi_with_tag(0x0050, &mp2_bytes());
        let got = samples(avi_source(&avi).expect("an AVI whose sound is MPEG audio decodes"));
        assert_eq!(got.len(), want, "the AVI route must yield the Layer II decoder's own count");
    }

    /// The container is not the authority: the same Layer II frames under the
    /// Layer III tag are still Layer II. A route that trusts the tag decodes
    /// them as Layer III and fails with "no frames found", which is exactly the
    /// failure that cost a night.
    #[test]
    fn layer_two_frames_under_a_layer_three_tag_are_still_layer_two() {
        let want = layer_two_samples();
        let avi = avi_with_tag(0x0055, &mp2_bytes());
        let got = samples(avi_source(&avi).expect("the frames decide the decoder, not the tag"));
        assert_eq!(got.len(), want, "a Layer III tag on Layer II frames must not change the decoder");
    }

    /// And the same bytes with nothing around them, so the bare route and the
    /// container route are pinned to the same decoder by the same number.
    #[test]
    fn the_bare_route_and_the_container_route_agree_on_the_same_frames() {
        let bare = read_bytes(&mp2_bytes()).expect("the bare file decodes");
        let want = int_samples(&bare).expect("integer").len();
        let avi = avi_with_tag(0x0050, &mp2_bytes());
        let got = samples(avi_source(&avi).expect("the container route decodes"));
        assert_eq!(got.len(), want, "one file, one decoder, whichever route opens it");
    }

    /// A tag in front of the frames does not change the layer they carry.
    ///
    /// The layer was read only when the file opened with a frame header, so a
    /// tagged Layer II file had no layer, fell through to the Layer III
    /// decoder, and came back as "mp3: window switching with block_type 0" on
    /// bytes that were fine. The same frames without the tag decode 88,704
    /// frames through the Layer II decoder.
    #[test]
    fn a_tag_in_front_of_layer_two_frames_does_not_change_the_decoder() {
        let want = layer_two_samples();
        let mut tagged = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        tagged.extend_from_slice(&mp2_bytes());
        let got = read_bytes(&tagged).expect("a tagged Layer II file decodes");
        assert_eq!(
            int_samples(&got).expect("integer").len(),
            want,
            "the tag must not change which decoder reads the frames"
        );
    }

    /// And a tagged Layer III file still reaches the Layer III decoder, so the
    /// fix above cannot send a file to the wrong decoder the other way round.
    #[test]
    fn a_tag_in_front_of_layer_three_frames_still_reaches_layer_three() {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/audio/chirp_tagged.mp3"
        );
        let d = std::fs::read(p).expect("the tagged Layer III fixture");
        let want = int_samples(&mp3::decode(&d).expect("the fixture is Layer III"))
            .expect("integer")
            .len();
        let got = read_bytes(&d).expect("a tagged Layer III file decodes");
        assert_eq!(
            int_samples(&got).expect("integer").len(),
            want,
            "a tagged Layer III file keeps its decoder"
        );
    }
}
