//! An AVI file, written.
//!
//! An AVI file is one RIFF container with three parts: a header list that
//! describes the file and one stream header per stream, a media list holding
//! every chunk in the order it plays, and an index that says where each chunk
//! is and whether it is a keyframe. There are no timestamps in the media list
//! at all: a stream's place in the order is its time, so a writer that put the
//! chunks in a different order would retime the file without saying so.
//!
//! What goes in comes from the reader: its stream headers keep their time base,
//! their format and their codec, and its packets keep their bytes and their
//! order. Nothing here re-encodes or re-times anything.

use crate::media::container::avi::{self, Demux, Kind};
use crate::media::util::{err, Result};
use sigha_base::size::Size32;

/// The index is present, which is what makes a file seekable.
const AVIF_HASINDEX: u32 = 0x10;
/// The largest size a RIFF chunk can hold, which is what this writer can write.
const MAX_CHUNK: usize = 0x7FFF_FFFF;
const MAX_STREAMS: usize = 99;

/// What the writer did, so a caller can say what the file holds.
#[derive(Clone, Debug)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub chunks: usize,
    pub streams: usize,
    /// Where the index starts in the file.
    pub index_at: usize,
    /// Chunks the reader handed over with no bytes in them, which are not
    /// written.
    pub dropped: usize,
}

impl Written {
    pub fn has_index(&self) -> bool {
        self.index_at > 0
    }
}

/// Write an AVI file from what the reader found in one.
pub fn write(d: &Demux) -> Result<Written> {
    if d.streams.is_empty() {
        return err("avi: nothing to write, the file has no streams");
    }
    if d.streams.len() > MAX_STREAMS {
        return err(format!(
            "avi: {} streams is more than the {} a chunk identifier can number",
            d.streams.len(),
            MAX_STREAMS
        ));
    }
    if d.packets.is_empty() {
        return err("avi: nothing to write, the file has no packets");
    }
    // An AVI states no stream number anywhere in its header: a stream is
    // numbered by its place in the list of stream headers, and every chunk
    // names its stream by that number. A caller that hands over a stream
    // numbered 1 in the first position would get a file whose chunks name a
    // stream the header never declares, and this tree's own reader drops every
    // one of those chunks as "a chunk for a stream the header does not name" -
    // silently, with the file playing nothing. Refusing here says which rule
    // the caller broke instead.
    for (at, s) in d.streams.iter().enumerate() {
        if s.number != at {
            return err(format!(
                "avi: stream {} is in position {at}, and an AVI numbers a stream by its position in \
                 the header list, so its chunks would name a stream the header does not declare",
                s.number
            ));
        }
    }
    for s in &d.streams {
        if !matches!(s.kind, Kind::Video | Kind::Audio) {
            return err(format!(
                "avi: stream {} is neither video nor audio, and this writer does not carry it",
                s.number
            ));
        }
        if s.time_base.0 == 0 || s.time_base.1 == 0 {
            return err(format!(
                "avi: stream {} has no time base, and a stream this writer cannot time is not one \
                 it will write",
                s.number
            ));
        }
        // A codec whose decoder config has nowhere else to live, with no config,
        // is a track a player cannot start on. Writing it anyway writes a file
        // that looks whole and plays nothing, so the stream is named instead.
        let needs_config = match s.kind {
            Kind::Video => &s.compression == b"avc1",
            _ => s.format_tag == 0x00ff,
        };
        if needs_config && s.config.is_empty() {
            return err(format!(
                "avi: stream {} is {} and carries no decoder config, and this container is the \
                 only place a player can find one",
                s.number, s.label
            ));
        }
    }
    for p in &d.packets {
        if p.data.len() > MAX_CHUNK {
            return err(format!(
                "avi: an access unit of {} bytes is larger than a chunk can measure",
                p.data.len()
            ));
        }
        if d.streams.get(p.stream).is_none() {
            return err(format!(
                "avi: a packet names stream {}, and the file has {}",
                p.stream,
                d.streams.len()
            ));
        }
    }
    // The container carries order and not time, so a packet that goes backwards
    // would come back at a time of the writer's choosing rather than the one it
    // came in with.
    let mut last: Vec<Option<i64>> = vec![None; d.streams.len()];
    for p in &d.packets {
        if let Some(prev) = last.get(p.stream).copied().flatten()
            && p.pts < prev {
                return err(format!(
                    "avi: stream {} has a packet at {} after one at {prev}, and this container keeps \
                     order rather than times",
                    p.stream, p.pts
                ));
            }
        if let Some(slot) = last.get_mut(p.stream) {
            *slot = Some(p.pts);
        }
    }

    let mut movi: Vec<u8> = Vec::new();
    let mut index: Vec<u8> = Vec::new();
    let mut biggest: Vec<usize> = vec![0; d.streams.len()];
    // A chunk with no bytes carries nothing, so it is left out rather than
    // written as an empty one, and the count says how many were left out.
    let mut dropped = 0usize;
    for p in &d.packets {
        let Some(stream) = d.streams.get(p.stream) else {
            continue;
        };
        if p.data.is_empty() {
            dropped += 1;
            continue;
        }
        let id = chunk_id(stream.number, stream.kind)?;
        // The index measures from the media list's own name, which is four
        // bytes before the chunks begin.
        let offset = 4 + movi.len();
        movi.extend_from_slice(&id);
        movi.extend_from_slice(&(p.data.len() as u32).to_le_bytes());
        movi.extend_from_slice(&p.data);
        if p.data.len() % 2 == 1 {
            movi.push(0);
        }
        index.extend_from_slice(&id);
        index.extend_from_slice(&(if p.key { 0x10u32 } else { 0 }).to_le_bytes());
        index.extend_from_slice(&(offset as u32).to_le_bytes());
        index.extend_from_slice(&(p.data.len() as u32).to_le_bytes());
        if let Some(slot) = biggest.get_mut(p.stream) {
            *slot = (*slot).max(p.data.len());
        }
    }

    let mut hdrl: Vec<u8> = Vec::new();
    hdrl.extend_from_slice(b"avih");
    hdrl.extend_from_slice(&56u32.to_le_bytes());
    hdrl.extend_from_slice(&main_header(d, &biggest));
    for (i, s) in d.streams.iter().enumerate() {
        let mut strl: Vec<u8> = Vec::new();
        strl.extend_from_slice(b"strh");
        strl.extend_from_slice(&56u32.to_le_bytes());
        strl.extend_from_slice(&stream_header(s, biggest.get(i).copied().unwrap_or(0)));
        let mut format = stream_format(s, biggest.get(i).copied().unwrap_or(0));
        // A format whose config is an odd number of bytes is padded inside the
        // chunk, which is what the reference file does: the padding byte is part
        // of what the chunk measures, and the length the config states is what
        // tells a reader where the config ends. Left out, the byte shifts every
        // chunk after it and the media list is no longer where the file says.
        if format.len() % 2 == 1 {
            format.push(0);
        }
        strl.extend_from_slice(b"strf");
        strl.extend_from_slice(&(format.len() as u32).to_le_bytes());
        strl.extend_from_slice(&format);
        hdrl.extend_from_slice(b"LIST");
        hdrl.extend_from_slice(&Size32::try_from(4 + strl.len())?.to_le_bytes());
        hdrl.extend_from_slice(b"strl");
        hdrl.extend_from_slice(&strl);
    }

    let mut out: Vec<u8> = Vec::with_capacity(hdrl.len() + movi.len() + index.len() + 64);
    out.extend_from_slice(b"RIFF");
    // The size is everything after it, which is known only once the parts are
    // in place: a file that under-declares itself is a file a reader stops
    // reading early, and the last index entries are the ones it loses.
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(b"AVI ");
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&Size32::try_from(4 + hdrl.len())?.to_le_bytes());
    out.extend_from_slice(b"hdrl");
    out.extend_from_slice(&hdrl);
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&Size32::try_from(4 + movi.len())?.to_le_bytes());
    out.extend_from_slice(b"movi");
    out.extend_from_slice(&movi);
    let index_at = out.len();
    out.extend_from_slice(b"idx1");
    out.extend_from_slice(&Size32::try_from(index.len())?.to_le_bytes());
    out.extend_from_slice(&index);

    let riff = Size32::try_from(out.len() - 8)?;
    if let Some(slot) = out.get_mut(4..8) {
        slot.copy_from_slice(&riff.to_le_bytes());
    }
    Ok(Written { bytes: out, chunks: d.packets.len() - dropped, streams: d.streams.len(), index_at, dropped })
}

/// The file header: the frame period, the number of streams, and the size of
/// the picture.
fn main_header(d: &Demux, biggest: &[usize]) -> Vec<u8> {
    let mut h: Vec<u8> = Vec::with_capacity(56);
    let video_frames = d
        .streams
        .iter()
        .position(|s| s.kind == Kind::Video)
        .map(|i| d.packets.iter().filter(|p| p.stream == i).count() as u32)
        .unwrap_or(0);
    h.extend_from_slice(&d.frame_micros.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes()); // no byte rate for a file we did not encode
    h.extend_from_slice(&0u32.to_le_bytes()); // no padding granularity
    h.extend_from_slice(&AVIF_HASINDEX.to_le_bytes());
    h.extend_from_slice(&video_frames.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes()); // initial frames
    h.extend_from_slice(&(d.streams.len() as u32).to_le_bytes());
    h.extend_from_slice(&(biggest.iter().copied().max().unwrap_or(0) as u32).to_le_bytes());
    h.extend_from_slice(&d.width.to_le_bytes());
    h.extend_from_slice(&d.height.to_le_bytes());
    for _ in 0..4 {
        h.extend_from_slice(&0u32.to_le_bytes());
    }
    h
}

/// One stream's header: what it is, what is encoded in it, how it is timed, and
/// how much room its chunks need.
fn stream_header(s: &avi::Stream, biggest: usize) -> Vec<u8> {
    let mut h: Vec<u8> = Vec::with_capacity(56);
    h.extend_from_slice(match s.kind {
        Kind::Video => b"vids",
        Kind::Audio => b"auds",
        _ => b"\0\0\0\0",
    });
    h.extend_from_slice(&s.handler);
    h.extend_from_slice(&0u32.to_le_bytes()); // flags
    h.extend_from_slice(&0u16.to_le_bytes()); // priority
    h.extend_from_slice(&0u16.to_le_bytes()); // language
    h.extend_from_slice(&0u32.to_le_bytes()); // initial frames
    h.extend_from_slice(&s.time_base.0.to_le_bytes());
    h.extend_from_slice(&s.time_base.1.to_le_bytes());
    h.extend_from_slice(&s.start.to_le_bytes());
    h.extend_from_slice(&s.length.to_le_bytes());
    h.extend_from_slice(&(biggest as u32).to_le_bytes());
    h.extend_from_slice(&u32::MAX.to_le_bytes()); // quality: the writer's default
    // A sample size is the size of one unit of uncompressed audio, and a reader
    // that sees it on a compressed stream times that stream by bytes instead of
    // by frames. Only a stream whose units are bytes gets one.
    let sample_size = if s.kind == Kind::Audio && s.format_tag == 1 { s.block_align } else { 0 };
    h.extend_from_slice(&u32::from(sample_size).to_le_bytes());
    let (w, hgt) = match s.kind {
        Kind::Video => (s.width as i16, s.height as i16),
        _ => (0, 0),
    };
    for v in [0i16, 0, w, hgt] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    h
}

/// One stream's format: the picture's shape for video, the samples for audio.
fn stream_format(s: &avi::Stream, biggest: usize) -> Vec<u8> {
    let mut f: Vec<u8> = Vec::new();
    match s.kind {
        Kind::Video => {
            f.extend_from_slice(&40u32.to_le_bytes()); // the header's own size
            f.extend_from_slice(&s.width.to_le_bytes());
            f.extend_from_slice(&s.height.to_le_bytes());
            f.extend_from_slice(&1u16.to_le_bytes()); // planes
            f.extend_from_slice(&24u16.to_le_bytes()); // bits a pixel
            f.extend_from_slice(&s.compression);
            f.extend_from_slice(&(biggest as u32).to_le_bytes());
            for _ in 0..4 {
                f.extend_from_slice(&0u32.to_le_bytes());
            }
            // The config the format carries past the header, copied from what
            // the reader found: the picture cannot be decoded without it, and a
            // writer that invents one writes a config for a different stream.
            f.extend_from_slice(&s.config);
        }
        _ => {
            f.extend_from_slice(&s.format_tag.to_le_bytes());
            f.extend_from_slice(&s.channels.to_le_bytes());
            f.extend_from_slice(&s.sample_rate.to_le_bytes());
            f.extend_from_slice(&s.avg_bytes_per_sec.to_le_bytes());
            f.extend_from_slice(&s.block_align.to_le_bytes());
            f.extend_from_slice(&s.bits.to_le_bytes());
            // The config the source carries, with its length in the field the
            // format gives for exactly this. A writer that leaves it out leaves
            // the sound undecodable: in AVI this chunk is the only place a
            // player can find it.
            f.extend_from_slice(&(s.config.len() as u16).to_le_bytes());
            f.extend_from_slice(&s.config);
        }
    }
    f
}

/// A chunk's identifier: the stream's number as two digits, then what the chunk
/// holds.
fn chunk_id(number: usize, kind: Kind) -> Result<[u8; 4]> {
    if number > MAX_STREAMS {
        return err(format!("avi: stream {number} cannot be numbered in a chunk identifier"));
    }
    let tens = b'0' + (number / 10) as u8;
    let ones = b'0' + (number % 10) as u8;
    Ok(match kind {
        Kind::Video => [tens, ones, b'd', b'c'],
        Kind::Audio => [tens, ones, b'w', b'b'],
        _ => return err(format!("avi: stream {number} is neither video nor audio")),
    })
}
