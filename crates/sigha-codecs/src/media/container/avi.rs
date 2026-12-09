use crate::media::util::{err, MediaError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Other,
}

#[derive(Clone, Debug)]
pub struct Stream {

    pub number: usize,
    pub kind: Kind,

    pub label: &'static str,

    pub handler: [u8; 4],

    pub time_base: (u32, u32),

    pub start: u32,

    pub length: u32,
    pub sample_rate: u32,

    pub block_align: u16,
    pub bits: u16,
    pub width: u32,
    pub height: u32,

    pub avg_bytes_per_sec: u32,

    pub compression: [u8; 4],

    pub format_tag: u16,

    pub channels: u16,

    /// The bytes a decoder needs that the fixed fields above cannot hold: the
    /// audio config that follows the eighteen fixed bytes of the format chunk,
    /// or the video config that follows the forty-byte header. Empty when the
    /// file carries none, and empty is worth reporting: a track whose codec
    /// needs a config and has none is a track a player cannot start on.
    pub config: Vec<u8>,
}

impl Stream {

    pub fn units(&self, bytes: usize) -> Option<i64> {
        let (scale, rate) = self.time_base;
        if self.block_align > 0 {
            return Some(bytes.div_ceil(self.block_align as usize) as i64);
        }
        if self.avg_bytes_per_sec > 0 && scale > 0 {
            let num = bytes as u64 * rate as u64;
            let den = self.avg_bytes_per_sec as u64 * scale as u64;
            return Some(((num + den / 2) / den) as i64);
        }
        None
    }
}

#[derive(Clone, Debug)]
pub struct Packet {

    pub stream: usize,

    pub pts: i64,

    pub dts: i64,

    pub duration: Option<i64>,

    pub key: bool,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Skipped {
    pub number: usize,
    pub id: [u8; 4],
    pub why: &'static str,
}

#[derive(Debug)]
pub struct Demux {
    pub streams: Vec<Stream>,
    pub packets: Vec<Packet>,
    pub skipped: Vec<Skipped>,

    pub frame_micros: u32,
    pub width: u32,
    pub height: u32,

    pub indexed: bool,

    pub chunks: usize,

    pub padding: usize,

    pub containers: usize,
}

fn le16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, *d.get(at + 3)?]))
}

pub fn video_label(fourcc: [u8; 4]) -> &'static str {
    match &fourcc {
        b"FMP4" | b"XVID" | b"DIVX" | b"DX50" | b"MP4V" | b"mp4v" => "mpeg4",
        b"MJPG" | b"mjpg" | b"JPEG" | b"jpeg" => "mjpeg",
        b"H264" | b"h264" | b"X264" | b"x264" | b"avc1" => "h264",
        b"HEVC" | b"hevc" | b"hvc1" | b"HEV1" => "hevc",
        b"HFYU" => "huffyuv",
        b"FFV1" => "ffv1",
        b"DVSD" | b"dvsd" => "dvvideo",
        b"VP80" => "vp8",
        b"AV01" => "av1",
        b"DIB " | b"RGB " | b"\0\0\0\0" => "rawvideo",
        _ => "unknown",
    }
}

pub fn audio_label(tag: u16, bits: u16) -> &'static str {
    match tag {
        0x0001 => match bits {
            8 => "pcm_u8",
            16 => "pcm_s16le",
            24 => "pcm_s24le",
            32 => "pcm_s32le",
            _ => "pcm",
        },
        0x0003 => "pcm_f32le",
        0x0006 => "pcm_alaw",
        0x0007 => "pcm_mulaw",
        0x0050 => "mp2",
        0x0055 => "mp3",
        0x00ff => "aac",
        0x2000 => "ac3",
        0x2001 => "dts",
        0xf1ac => "flac",
        _ => "unknown",
    }
}

pub fn fourcc(id: [u8; 4]) -> String {
    id.iter().map(|b| if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' }).collect()
}

fn numbered(id: [u8; 4]) -> Option<(usize, [u8; 2])> {
    if !id[0].is_ascii_digit() || !id[1].is_ascii_digit() {
        return None;
    }
    let n = (id[0] - b'0') as usize * 10 + (id[1] - b'0') as usize;
    Some((n, [id[2], id[3]]))
}

#[derive(Debug)]
struct Chunk<'a> {
    id: [u8; 4],

    at: usize,
    body: &'a [u8],

    padded: bool,
}

fn chunks(d: &[u8], at: usize, end: usize) -> Result<Vec<Chunk<'_>>> {
    let end = end.min(d.len());
    let mut out = Vec::new();
    let mut p = at;
    while p + 8 <= end {
        let id = [d[p], d[p + 1], d[p + 2], d[p + 3]];
        let size = le32(d, p + 4).ok_or_else(|| MediaError("avi: a chunk header that ends in the middle".into()))? as usize;
        let body_at = p + 8;
        let body_end = match body_at.checked_add(size).filter(|e| *e <= end) {
            Some(e) => e,

            None => end,
        };
        let padded = size % 2 == 1 && body_end < end;
        out.push(Chunk { id, at: p, body: &d[body_at..body_end], padded });
        p = body_end + if size % 2 == 1 { 1 } else { 0 };
    }
    Ok(out)
}

struct Ctx {
    streams: Vec<Stream>,

    media: Vec<(usize, usize)>,

    index: Option<Vec<(u32, u32)>>,

    movi_base: Option<usize>,
    skipped: Vec<Skipped>,
    frame_micros: u32,
    width: u32,
    height: u32,
    padding: usize,
    containers: usize,
}

pub fn read(d: &[u8]) -> Result<Demux> {
    if d.len() < 12 || &d[0..4] != b"RIFF" {
        return err("avi: not a RIFF file");
    }
    if &d[8..12] != b"AVI " {
        return err("avi: a RIFF file, but not an AVI form");
    }
    let size = le32(d, 4).unwrap_or(0) as usize;
    let end = (8 + size).min(d.len());
    let mut c = Ctx {
        streams: Vec::new(),
        media: Vec::new(),
        index: None,
        movi_base: None,
        skipped: Vec::new(),
        frame_micros: 0,
        width: 0,
        height: 0,
        padding: 0,
        containers: 0,
    };
    c.walk(d, 0, end)?;
    if c.media.is_empty() {
        return err("avi: no movi list with chunks in this file, so there is nothing to read");
    }
    let Ctx { streams, media, index, movi_base, skipped, frame_micros, width, height, padding, containers } = c;
    let base = movi_base.unwrap_or(0);
    let mut flags: Vec<(usize, u32)> = index.unwrap_or_default().into_iter().map(|(o, f)| (base + o as usize, f)).collect();
    flags.sort_by_key(|e| e.0);

    let mut cursor: Vec<i64> = streams.iter().map(|s| s.start as i64).collect();
    let mut frames: Vec<i64> = vec![0; streams.len()];
    let mut packets = Vec::with_capacity(media.len());
    let mut skipped = skipped;
    let mut unknown: Vec<usize> = Vec::new();
    let mut odd: Vec<[u8; 4]> = Vec::new();
    for (at, len) in &media {
        let id = [d[*at], d[*at + 1], d[*at + 2], d[*at + 3]];
        let body = &d[*at + 8..*at + 8 + *len];
        let Some((number, code)) = numbered(id) else {
            if !odd.contains(&id) {
                odd.push(id);
                skipped.push(Skipped { number: usize::MAX, id, why: "a chunk in a movi list that is not a stream chunk" });
            }
            continue;
        };
        let Some(stream) = streams.iter().position(|s| s.number == number) else {
            if !unknown.contains(&number) {
                unknown.push(number);
                skipped.push(Skipped { number, id, why: "a chunk for a stream the header does not name" });
            }
            continue;
        };
        // A writer that reserves a slot in the movi list and never fills it
        // leaves a chunk of no length behind. It carries nothing, so it is not
        // a packet, and counting it as one makes the file claim a frame it does
        // not have: a file of twenty pictures and one empty chunk was refused
        // with "the decoder returned 20 pictures for 21 coded pictures". The
        // frame it was holding a place for still counts, so the pictures after
        // it keep the timestamps the file gave them.
        if body.is_empty() {
            if matches!(code, [b'd', b'c'] | [b'd', b'b']) {
                frames[stream] += 1;
            }
            if !odd.contains(&id) {
                odd.push(id);
                skipped.push(Skipped { number: usize::MAX, id, why: "a chunk of no length, which carries nothing" });
            }
            continue;
        }
        let key = flags.binary_search_by_key(at, |e| e.0).ok().map(|i| flags[i].1 & 0x10 != 0).unwrap_or(false);
        let (pts, duration) = match code {

            [b'd', b'c'] | [b'd', b'b'] => {
                let pts = cursor[stream] + frames[stream];
                frames[stream] += 1;
                (pts, Some(1))
            }
            [b'w', b'b'] => {
                let pts = cursor[stream];
                let dur = streams[stream].units(body.len());
                if let Some(v) = dur {
                    cursor[stream] += v;
                }
                (pts, dur)
            }
            _ => {
                if !odd.contains(&id) {
                    odd.push(id);
                    skipped.push(Skipped { number, id, why: "a chunk id this reader does not read" });
                }
                continue;
            }
        };
        packets.push(Packet { stream, pts, dts: pts, duration, key, data: body.to_vec() });
    }
    // A chunk whose number no stream header declares is not a chunk to skip. An
    // AVI numbers a stream by its place in the header list, counting from zero,
    // and a file whose chunks use some other numbering - one-based, which some
    // writers emit - opens with its sound missing and nothing says so: the
    // reader used to return the file with zero audio packets and no error.
    // Silent loss is the one outcome worth refusing the whole file over.
    if !unknown.is_empty() {
        let first = unknown[0];
        return err(format!(
            "avi: a chunk names stream {first}, and this file's header declares {} stream(s), \
             numbered from 0 by their place in the header list; the chunks of this file use a \
             numbering the header does not declare, so its sound or picture would be dropped \
             without a word. Refusing the file rather than returning it with a stream missing",
            streams.len()
        ));
    }
    Ok(Demux {
        streams,
        packets,
        skipped,
        frame_micros,
        width,
        height,
        indexed: !flags.is_empty(),
        chunks: media.len(),
        padding,
        containers,
    })
}

impl Ctx {
    fn walk(&mut self, d: &[u8], at: usize, end: usize) -> Result<()> {
        for ch in chunks(d, at, end)? {
            match &ch.id {
                b"RIFF" => {

                    if ch.body.starts_with(b"AVI ") || ch.body.starts_with(b"AVIX") {
                        self.containers += 1;
                        self.walk(d, ch.at + 12, ch.at + 8 + ch.body.len())?;
                    }
                }
                b"LIST" => {
                    let sub_at = ch.at + 12;
                    let sub_end = ch.at + 8 + ch.body.len();
                    if ch.body.starts_with(b"hdrl") {
                        self.header(d, sub_at, sub_end)?;
                    } else if ch.body.starts_with(b"movi") || ch.body.starts_with(b"rec ") {
                        if self.movi_base.is_none() {
                            self.movi_base = Some(ch.at + 8);
                        }
                        self.movi(d, sub_at, sub_end)?;
                    }
                }
                b"idx1" => {
                    let mut entries = Vec::with_capacity(ch.body.len() / 16);
                    for e in ch.body.chunks_exact(16) {
                        entries.push((le32(e, 8).unwrap_or(0), le32(e, 4).unwrap_or(0)));
                    }
                    self.index = Some(entries);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn movi(&mut self, d: &[u8], at: usize, end: usize) -> Result<()> {
        for ch in chunks(d, at, end)? {
            match &ch.id {

                b"LIST" => self.movi(d, ch.at + 12, ch.at + 8 + ch.body.len())?,
                b"JUNK" | b"ix00" | b"ix01" | b"ix02" | b"ix03" => {
                    if ch.padded {
                        self.padding += 1;
                    }
                }
                _ => {
                    if ch.padded {
                        self.padding += 1;
                    }
                    self.media.push((ch.at, ch.body.len()));
                }
            }
        }
        Ok(())
    }

    fn header(&mut self, d: &[u8], at: usize, end: usize) -> Result<()> {
        for ch in chunks(d, at, end)? {
            match &ch.id {
                b"avih" => {
                    self.frame_micros = le32(ch.body, 0).unwrap_or(0);
                    self.width = le32(ch.body, 32).unwrap_or(0);
                    self.height = le32(ch.body, 36).unwrap_or(0);
                }
                b"LIST" => {
                    if ch.body.starts_with(b"strl") {
                        self.strl(d, ch.at + 12, ch.at + 8 + ch.body.len())?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn strl(&mut self, d: &[u8], at: usize, end: usize) -> Result<()> {
        let chs = chunks(d, at, end)?;
        let mut kind = Kind::Other;
        let mut stream_type = [0u8; 4];
        let mut time_base = (0u32, 0u32);
        let mut start = 0u32;
        let mut length = 0u32;
        let mut sample_rate = 0u32;
        let mut block_align = 0u16;
        let mut bits = 0u16;
        let mut avg = 0u32;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut label = "unknown";
        let mut compression = [0u8; 4];
        let mut format_tag = 0u16;
        let mut channels = 0u16;
        let mut config: Vec<u8> = Vec::new();
        for ch in &chs {
            match &ch.id {
                b"strh" => {
                    if ch.body.len() < 56 {
                        return err("avi: a stream header shorter than the 56 bytes the format gives it");
                    }
                    stream_type.copy_from_slice(&ch.body[0..4]);
                    kind = match &ch.body[0..4] {
                        b"vids" => Kind::Video,
                        b"auds" => Kind::Audio,
                        _ => Kind::Other,
                    };
                    time_base = (le32(ch.body, 20).unwrap_or(0), le32(ch.body, 24).unwrap_or(0));
                    start = le32(ch.body, 28).unwrap_or(0);
                    length = le32(ch.body, 32).unwrap_or(0);
                    block_align = le16(ch.body, 44).unwrap_or(0);
                }
                b"strf" => match kind {
                    Kind::Video => {
                        let fourcc: [u8; 4] = ch.body.get(16..20).map(|s| [s[0], s[1], s[2], s[3]]).unwrap_or([0; 4]);
                        compression = fourcc;
                        width = le32(ch.body, 4).unwrap_or(0);
                        height = le32(ch.body, 8).unwrap_or(0);
                        label = video_label(fourcc);
                        config = ch.body.get(40..).map(|b| b.to_vec()).unwrap_or_default();
                    }
                    _ => {
                        let tag = le16(ch.body, 0).unwrap_or(0);
                        format_tag = tag;
                        channels = le16(ch.body, 2).unwrap_or(0);
                        sample_rate = le32(ch.body, 4).unwrap_or(0);
                        avg = le32(ch.body, 8).unwrap_or(0);
                        block_align = le16(ch.body, 12).unwrap_or(block_align);
                        bits = le16(ch.body, 14).unwrap_or(0);
                        label = audio_label(tag, bits);
                        let extra = le16(ch.body, 16).unwrap_or(0) as usize;
                        config = ch.body.get(18..18 + extra).map(|b| b.to_vec()).unwrap_or_default();
                    }
                },
                _ => {}
            }
        }
        let number = self.streams.len();
        if kind == Kind::Other {
            self.skipped.push(Skipped { number, id: stream_type, why: "a stream that is not video or audio" });
        }
        if time_base.0 == 0 || time_base.1 == 0 {
            self.skipped.push(Skipped { number, id: stream_type, why: "a stream whose header carries no time base" });
        }
        // What the stream is and what is encoded in it are two facts, and the
        // header keeps them in two places: the type says a stream carries
        // video, and the format says the video is this codec. The handler is
        // the codec, because that is what a player and a writer both need; the
        // kind is what the stream is.
        let handler = match kind {
            Kind::Video if compression != [0u8; 4] => compression,
            Kind::Audio if format_tag != 0 => [format_tag as u8, (format_tag >> 8) as u8, 0, 0],
            _ => stream_type,
        };
        self.streams.push(Stream {
            number,
            kind,
            label,
            handler,
            time_base,
            start,
            length,
            sample_rate,
            block_align,
            bits,
            width,
            height,
            avg_bytes_per_sec: avg,
            compression,
            format_tag,
            channels,
            config,
        });
        Ok(())
    }
}
