use super::flac;
use super::{stream_int, Source, StreamFormat};
use crate::media::container::{mkv, mp4};
use crate::media::util::{err, MediaError, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackCodec {
    
    Aac,
    
    Pcm { bytes: usize, big_endian: bool, unsigned: bool },
    
    Flac,
    
    Mp3,
    
    Mp2,
    
    Other(String),
}

impl TrackCodec {
    
    pub fn name(&self) -> String {
        match self {
            TrackCodec::Aac => "AAC-LC".to_string(),
            TrackCodec::Flac => "FLAC".to_string(),
            TrackCodec::Mp3 => "MP3".to_string(),
            TrackCodec::Mp2 => "MP2".to_string(),
            TrackCodec::Pcm { bytes, big_endian, unsigned } => {
                let order = if *big_endian { "big" } else { "little" };
                let sign = if *unsigned { "unsigned" } else { "signed" };
                format!("{} {sign} {order}-endian PCM", bytes * 8)
            }
            TrackCodec::Other(s) => s.clone(),
        }
    }

    pub fn is_lossless(&self) -> bool {
        matches!(self, TrackCodec::Pcm { .. } | TrackCodec::Flac)
    }

    pub fn undecoded(&self) -> String {
        format!(
            "audio: the first audio track is {}; this build does not decode it",
            self.name()
        )
    }
}

pub fn first_track(d: &[u8]) -> Result<Option<TrackCodec>> {
    if mp4::is_mp4(d) {
        let ts = mp4::audio_tracks(d)?;
        let t = match ts.first() {
            Some(t) => t,
            None => return Ok(None),
        };
        return Ok(Some(mp4_codec(t)));
    }
    if mkv::is_mkv(d) {
        let ts = mkv::audio_tracks(d)?;
        let t = match ts.first() {
            Some(t) => t,
            None => return Ok(None),
        };
        return Ok(Some(mkv_codec(t)));
    }
    Ok(None)
}

fn mp4_codec(t: &mp4::Track) -> TrackCodec {
    match &t.codec {
        b"sowt" => TrackCodec::Pcm { bytes: 2, big_endian: false, unsigned: false },
        b"twos" => TrackCodec::Pcm { bytes: 2, big_endian: true, unsigned: false },
        b"in24" => TrackCodec::Pcm { bytes: 3, big_endian: true, unsigned: false },
        b"in32" => TrackCodec::Pcm { bytes: 4, big_endian: true, unsigned: false },
        b"raw " => TrackCodec::Pcm { bytes: 1, big_endian: false, unsigned: true },
        b"mp4a" => match t.object_type {
            0x40 | 0x66 | 0x67 | 0x68 => TrackCodec::Aac,
            0x69 | 0x6B => TrackCodec::Mp3,
            0xDD => TrackCodec::Other("Vorbis (mp4a, object type 0xDD)".into()),
            o => TrackCodec::Other(format!("MPEG-4 audio (mp4a, object type 0x{o:02X})")),
        },
        b"alac" => TrackCodec::Other("ALAC (alac)".into()),
        b"Opus" => TrackCodec::Other("Opus (Opus)".into()),
        b"fLaC" => TrackCodec::Other("FLAC in MP4 (fLaC; its dfLa header is not read yet)".into()),
        b"ipcm" => TrackCodec::Other(
            "PCM in MP4 (ipcm; its pcmC byte order is not read yet)".into(),
        ),
        b"ac-3" => TrackCodec::Other("AC-3 (ac-3)".into()),
        b"ec-3" => TrackCodec::Other("E-AC-3 (ec-3)".into()),
        other => TrackCodec::Other(format!(
            "{} ({})",
            t.codec_label(),
            String::from_utf8_lossy(other)
        )),
    }
}

fn mkv_codec(t: &mkv::Track) -> TrackCodec {
    let bits = t.bits as usize;
    match t.codec_id.as_str() {
        "A_AAC" => TrackCodec::Aac,
        "A_FLAC" => TrackCodec::Flac,
        "A_PCM/INT/LIT" | "A_PCM/INT/BIG" => {
            let big_endian = t.codec_id == "A_PCM/INT/BIG";
            match bits {
                8 | 16 | 24 | 32 => TrackCodec::Pcm { bytes: bits / 8, big_endian, unsigned: bits == 8 },
                n => TrackCodec::Other(format!(
                    "PCM with {n} bits per sample ({})",
                    t.codec_id
                )),
            }
        }
        "A_PCM/FLOAT/IEEE" => {
            TrackCodec::Other(format!("float PCM (A_PCM/FLOAT/IEEE, {bits} bits)"))
        }
        "A_OPUS" => TrackCodec::Other("Opus (A_OPUS)".into()),
        "A_VORBIS" => TrackCodec::Other("Vorbis (A_VORBIS)".into()),
        "A_MPEG/L3" => TrackCodec::Mp3,
        "A_MPEG/L2" => TrackCodec::Mp2,
        "A_ALAC" => TrackCodec::Other("ALAC (A_ALAC)".into()),
        "A_AC3" => TrackCodec::Other("AC-3 (A_AC3)".into()),
        other => TrackCodec::Other(other.to_string()),
    }
}

pub fn undecoded_codec(e: &str) -> Option<String> {
    let at = e.find("the first audio track is ")?;
    let rest = &e[at + "the first audio track is ".len()..];
    let end = rest.find("; this build does not decode it")?;
    Some(rest[..end].to_string())
}

pub fn first_track_bytes(d: &[u8]) -> Result<Vec<u8>> {
    let packets: Vec<(u64, u32)> = if mp4::is_mp4(d) {
        match mp4::audio_tracks(d)?.into_iter().next() {
            Some(t) => t.packets,
            None => return err("audio: the container has no audio track"),
        }
    } else if mkv::is_mkv(d) {
        match mkv::audio_tracks(d)?.into_iter().next() {
            Some(t) => t.packets,
            None => return err("audio: the container has no audio track"),
        }
    } else {
        return err("audio: a packed audio track is read from MP4 or MKV only");
    };
    let mut out = Vec::new();
    for (off, len) in packets {
        let a = off as usize;
        let b = a + len as usize;
        if b > d.len() {
            return err(format!("audio: a track frame at {a}+{len} runs past the end of the file"));
        }
        out.extend_from_slice(&d[a..b]);
    }
    Ok(out)
}

pub fn first_track_edit(d: &[u8]) -> Result<(u64, Option<u64>)> {
    if mp4::is_mp4(d) {
        let t = mp4::audio_tracks(d)?
            .into_iter()
            .next()
            .ok_or_else(|| MediaError("audio: the container has no audio track".into()))?;
        let skip = t.edit_start;
        let take = t.edit_duration.and_then(|(dur, ts)| {
            if ts == 0 {
                None
            } else {
                Some((dur.saturating_mul(t.sample_rate as u64) + ts as u64 / 2) / ts as u64)
            }
        });
        return Ok((skip, take));
    }
    if mkv::is_mkv(d) {
        // A Matroska file states its encoder delay in CodecDelay, in
        // nanoseconds, and a decoder needs it in samples. It was read and
        // thrown away here, which is why a Matroska file whose sound is MP3
        // came back 1105 samples (25 ms) early: the MP3 frames carry no LAME
        // tag of their own, so the container is the only place the number
        // exists. A file that states no delay leaves it at zero rather than
        // taking a constant from somewhere else.
        let t = mkv::audio_tracks(d)?
            .into_iter()
            .next()
            .ok_or_else(|| MediaError("audio: the container has no audio track".into()))?;
        let skip = if t.codec_delay_ns > 0 && t.sample_rate > 0.0 {
            (t.codec_delay_ns as f64 * t.sample_rate / 1e9).round() as u64
        } else {
            0
        };
        return Ok((skip, None));
    }
    err("audio: a packed audio track is read from MP4 or MKV only")
}

pub struct TrackReader {
    kind: Kind,
    f: StreamFormat,
}

enum Kind {
    Pcm(Pcm),
    Flac(flac::FlacReader<std::io::Cursor<Vec<u8>>>),
}

struct Pcm {
    f: StreamFormat,
    d: Vec<u8>,
    packets: Vec<(usize, usize)>,
    packet: usize,
    at: usize,
    frame_bytes: usize,
    nch: usize,
    bytes: usize,
    big_endian: bool,
    unsigned: bool,
    carry: Vec<u8>,
}

impl Pcm {
    fn push_frame(&self, b: &[u8], out: &mut Vec<i32>) {
        for c in 0..self.nch {
            let s = &b[c * self.bytes..(c + 1) * self.bytes];
            let mut v: i32 = 0;
            if self.big_endian {
                for &x in s {
                    v = (v << 8) | x as i32;
                }
            } else {
                for &x in s.iter().rev() {
                    v = (v << 8) | x as i32;
                }
            }
            if self.unsigned {
                
                v -= 1 << (self.bytes * 8 - 1);
            } else if self.bytes < 4 {
                
                let shift = 32 - self.bytes * 8;
                v = (v << shift) >> shift;
            }
            out.push(v);
        }
    }
}

impl Source for Pcm {
    fn format(&self) -> StreamFormat {
        self.f
    }

    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        out.clear();
        while out.len() / self.nch < max_frames {
            if self.packet >= self.packets.len() {
                if !self.carry.is_empty() {
                    return err(format!(
                        "audio: the PCM track ends with {} bytes of a part-sample frame",
                        self.carry.len()
                    ));
                }
                break;
            }
            let (off, len) = self.packets[self.packet];
            let start = off + self.at;
            let end = off + len;
            if start >= end || start >= self.d.len() {
                self.packet += 1;
                self.at = 0;
                continue;
            }
            let avail = end.min(self.d.len()) - start;
            if !self.carry.is_empty() || avail < self.frame_bytes {
                let need = self.frame_bytes - self.carry.len();
                let take = need.min(avail);
                self.carry.extend_from_slice(&self.d[start..start + take]);
                self.at += take;
                if self.carry.len() == self.frame_bytes {
                    let f = std::mem::take(&mut self.carry);
                    self.push_frame(&f, out);
                }
                if self.at == len {
                    self.packet += 1;
                    self.at = 0;
                }
                continue;
            }
            let room = max_frames - out.len() / self.nch;
            let n = (avail / self.frame_bytes).min(room);
            for i in 0..n {
                let b = &self.d[start + i * self.frame_bytes..start + (i + 1) * self.frame_bytes];
                self.push_frame(b, out);
            }
            self.at += n * self.frame_bytes;
            if self.at == len {
                self.packet += 1;
                self.at = 0;
            }
        }
        Ok(out.len() / self.nch)
    }
}

impl TrackReader {
    
    pub fn new(d: Vec<u8>, codec: &TrackCodec) -> Result<TrackReader> {
        if mp4::is_mp4(&d) {
            let t = mp4::audio_tracks(&d)?
                .into_iter()
                .next()
                .ok_or_else(|| MediaError("audio: the container has no audio track".into()))?;
            return TrackReader::pcm_or_flac(d, codec, t.packets.clone(), t.sample_rate, t.channels);
        }
        if mkv::is_mkv(&d) {
            let t = mkv::audio_tracks(&d)?
                .into_iter()
                .next()
                .ok_or_else(|| MediaError("audio: the container has no audio track".into()))?;
            let packets = t.packets.clone();
            let sr = t.sample_rate.round() as u32;
            if let TrackCodec::Flac = codec {
                return TrackReader::flac(d, packets, &t.codec_private);
            }
            return TrackReader::pcm_or_flac(d, codec, packets, sr, t.channels);
        }
        err("audio: a lossless track is read from MP4 or MKV only")
    }

    fn pcm_or_flac(
        d: Vec<u8>,
        codec: &TrackCodec,
        packets: Vec<(u64, u32)>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<TrackReader> {
        match codec {
            TrackCodec::Flac => err("audio: a FLAC track is read from MKV only"),
            TrackCodec::Pcm { bytes, big_endian, unsigned } => {
                if sample_rate == 0 {
                    return err("audio: the PCM track states no sample rate");
                }
                let nch = channels.max(1) as usize;
                let f = stream_int(sample_rate, channels, (bytes * 8) as u8)?;
                let total: u64 = packets.iter().map(|&(_, l)| l as u64).sum::<u64>()
                    / (bytes * nch) as u64;
                let f = f.with_total_frames(total);
                Ok(TrackReader {
                    f,
                    kind: Kind::Pcm(Pcm {
                        f,
                        d,
                        packets: packets.into_iter().map(|(o, l)| (o as usize, l as usize)).collect(),
                        packet: 0,
                        at: 0,
                        frame_bytes: bytes * nch,
                        nch,
                        bytes: *bytes,
                        big_endian: *big_endian,
                        unsigned: *unsigned,
                        carry: Vec::new(),
                    }),
                })
            }
            TrackCodec::Aac | TrackCodec::Mp3 | TrackCodec::Mp2 | TrackCodec::Other(_) => {
                err("audio: this track is not one the lossless reader copies")
            }
        }
    }

    fn flac(d: Vec<u8>, packets: Vec<(u64, u32)>, codec_private: &[u8]) -> Result<TrackReader> {
        let mut s: Vec<u8> = Vec::with_capacity(
            8 + codec_private.len() + packets.iter().map(|p| p.1 as usize).sum::<usize>(),
        );
        if codec_private.starts_with(b"fLaC") {
            s.extend_from_slice(codec_private);
        } else {
            if codec_private.len() < 34 {
                return err(format!(
                    "audio: the FLAC track's CodecPrivate is {} bytes, too short for a STREAMINFO block",
                    codec_private.len()
                ));
            }
            s.extend_from_slice(b"fLaC");
            s.push(0x80); 
            s.push(0); 
            s.extend_from_slice(&[0, 34]);
            s.extend_from_slice(&codec_private[..34]);
        }
        for (o, l) in packets {
            let a = o as usize;
            let b = a + l as usize;
            if b > d.len() {
                return err(format!("audio: a FLAC frame at {a}+{l} runs past the end of the file"));
            }
            s.extend_from_slice(&d[a..b]);
        }
        let r = flac::FlacReader::new(std::io::Cursor::new(s))?;
        let f = r.format();
        Ok(TrackReader { f, kind: Kind::Flac(r) })
    }
}

impl Source for TrackReader {
    fn format(&self) -> StreamFormat {
        self.f
    }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        match &mut self.kind {
            Kind::Pcm(p) => p.read_block(out, max_frames),
            Kind::Flac(r) => r.read_block(out, max_frames),
        }
    }
}
