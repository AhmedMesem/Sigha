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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::media::container::avi::Packet;

    fn video_stream(number: usize) -> avi::Stream {
        avi::Stream {
            number,
            kind: Kind::Video,
            label: "mpeg4",
            handler: *b"FMP4",
            time_base: (1, 25),
            start: 0,
            length: 3,
            sample_rate: 0,
            block_align: 0,
            bits: 0,
            width: 320,
            height: 240,
            avg_bytes_per_sec: 0,
            compression: *b"FMP4",
            format_tag: 0,
            channels: 0,
            config: Vec::new(),
        }
    }

    fn audio_stream(number: usize) -> avi::Stream {
        avi::Stream {
            number,
            kind: Kind::Audio,
            label: "mp3",
            handler: [0x55, 0, 0, 0],
            time_base: (1, 30),
            start: 0,
            length: 3,
            sample_rate: 44100,
            block_align: 209,
            bits: 0,
            width: 0,
            height: 0,
            avg_bytes_per_sec: 16000,
            compression: [0; 4],
            format_tag: 0x55,
            channels: 1,
            config: Vec::new(),
        }
    }

    fn packet(stream: usize, ticks: i64, key: bool, len: usize, seed: u8) -> Packet {
        Packet {
            stream,
            pts: ticks,
            dts: ticks,
            duration: None,
            key,
            data: (0..len).map(|i| (i as u8).wrapping_add(seed)).collect(),
        }
    }

    fn sample() -> Demux {
        Demux {
            streams: vec![video_stream(0), audio_stream(1)],
            packets: vec![
                packet(0, 0, true, 400, 1),
                packet(1, 0, true, 209, 2),
                packet(0, 1, false, 380, 3),
                packet(1, 1, true, 209, 4),
                packet(0, 2, false, 401, 5),
                packet(1, 2, true, 209, 6),
            ],
            skipped: Vec::new(),
            frame_micros: 40000,
            width: 320,
            height: 240,
            indexed: true,
            chunks: 6,
            padding: 0,
            containers: 2,
        }
    }

    /// The numbering rule, proved at the stream numbers that can go wrong. An AVI
    /// numbers a stream by its place in the header list, counting from zero, and
    /// a chunk id carries that number in its first two characters ("01wb" is the
    /// sound of stream 1). Three streams, so a writer that always emits 0 or a
    /// reader that ignores the number cannot pass: each stream's packets have to
    /// come back on that stream and no other.
    #[test]
    fn streams_numbered_0_1_and_2_each_come_back_on_their_own_number() {
        let mut source = sample();
        source.streams.push(audio_stream(2));
        source.packets.push(packet(2, 0, true, 209, 7));
        source.packets.push(packet(2, 1, true, 209, 8));
        source.chunks = 8;
        let written = write(&source).expect("three streams write");
        let back = avi::read(&written.bytes).expect("and read back");
        assert_eq!(back.streams.len(), 3, "three headers, three streams");
        for (stream, number) in back.streams.iter().map(|s| s.number).enumerate() {
            assert_eq!(number, stream, "stream {stream} keeps its place as its number");
            let was = source.packets.iter().filter(|p| p.stream == stream).count();
            let now = back.packets.iter().filter(|p| p.stream == stream).count();
            assert!(was > 0, "the sample has packets for stream {stream}");
            assert_eq!(now, was, "stream {number} carries its own {} packet(s)", was);
        }
    }

    /// A file whose chunks use a numbering the header does not declare. This is
    /// what a one-based writer produces, and it used to be returned as a file
    /// with its sound silently missing: zero audio packets and no error. It is
    /// refused by name now, naming the number the chunks use.
    #[test]
    fn a_chunk_number_the_header_does_not_declare_is_refused_by_name() {
        let written = write(&sample()).expect("the sample writes");
        let mut bytes = written.bytes.clone();
        let mut patched = 0;
        for at in 0..bytes.len().saturating_sub(4) {
            if &bytes[at..at + 4] == b"01wb" {
                bytes[at..at + 4].copy_from_slice(b"07wb");
                patched += 1;
            }
        }
        assert!(patched > 0, "the sample has sound chunks to rename");
        let why = match avi::read(&bytes) {
            Ok(d) => panic!(
                "this file reads as {} stream(s) and {} packet(s); a chunk naming a stream the \
                 header does not declare has to be refused",
                d.streams.len(),
                d.packets.len()
            ),
            Err(e) => e.0,
        };
        assert!(why.contains("names stream 7"), "{why}");
        assert!(why.contains("numbered from 0"), "{why}");
        assert!(why.contains("dropped without a word"), "{why}");
    }

    #[test]
    fn what_goes_in_comes_back_out() {
        let source = sample();
        let written = write(&source).expect("the sample writes");
        assert_eq!(written.chunks, 6);
        assert!(written.has_index());
        let back = avi::read(&written.bytes).expect("and reads back");
        assert_eq!(back.streams.len(), 2);
        assert_eq!(back.streams.first().map(|s| s.kind), Some(Kind::Video));
        assert_eq!(back.streams.first().map(|s| s.handler), Some(*b"FMP4"));
        assert_eq!(back.streams.get(1).map(|s| s.format_tag), Some(0x55));
        assert_eq!(back.streams.first().map(|s| (s.width, s.height)), Some((320, 240)));
        assert!(back.indexed, "the index has to be there and point at the chunks");
        assert_eq!(back.packets.len(), source.packets.len());
        for stream in 0..source.streams.len() {
            let was: Vec<&Packet> = source.packets.iter().filter(|p| p.stream == stream).collect();
            let now: Vec<&Packet> = back.packets.iter().filter(|p| p.stream == stream).collect();
            assert_eq!(now.len(), was.len(), "the chunks of stream {stream}");
            for (a, b) in was.iter().zip(now.iter()) {
                assert_eq!(b.data, a.data, "the bytes of stream {stream}");
                assert_eq!(b.pts, a.pts, "the time of stream {stream}");
                assert_eq!(b.key, a.key, "the keyframe mark of stream {stream}");
            }
        }
        assert!(back.skipped.is_empty(), "{:?}", back.skipped);
    }

    /// A chunk of no length is a slot a writer reserved and never filled. It
    /// carries nothing, so it is not a packet: counting it made a file of
    /// twenty pictures and one empty chunk claim twenty-one coded pictures, and
    /// the reader refused it as a stream that does not decode as one sequence.
    ///
    /// This writer never writes one, so the fixture is a file it wrote with an
    /// empty chunk put into the movi list by hand, which is the shape a file
    /// from another writer arrives in.
    #[test]
    fn an_empty_chunk_is_not_a_packet() {
        let mut source = sample();
        source.streams.truncate(1);
        source.packets.retain(|p| p.stream == 0);
        source.chunks = source.packets.len();
        let written = write(&source).expect("a video-only file writes");
        let bytes = put_an_empty_chunk_in(&written.bytes);
        let back = avi::read(&bytes).expect("a file with an empty chunk reads");
        assert_eq!(back.packets.len(), 3, "the empty chunk is not one of the packets");
        assert!(
            back.skipped.iter().any(|s| s.why.contains("no length")),
            "the empty chunk is counted as skipped, not dropped in silence: {:?}",
            back.skipped
        );
        let video: Vec<i64> = back.packets.iter().filter(|p| p.stream == 0).map(|p| p.pts).collect();
        assert_eq!(video, vec![0, 1, 2], "the empty slot still holds its place in the count");
    }

    /// The same bytes with one chunk of no length appended to the movi list,
    /// and the two sizes that contain it made bigger by the eight bytes it
    /// takes.
    fn put_an_empty_chunk_in(d: &[u8]) -> Vec<u8> {
        let mut out = d.to_vec();
        // Past the RIFF header, which is not a chunk inside the file.
        let mut at = 12usize;
        let mut movi_at = None;
        while at + 12 <= out.len() {
            let id = &out[at..at + 4];
            let size = u32::from_le_bytes([out[at + 4], out[at + 5], out[at + 6], out[at + 7]]) as usize;
            if id == b"LIST" && &out[at + 8..at + 12] == b"movi" {
                movi_at = Some(at);
                break;
            }
            at += 8 + size + (size & 1);
        }
        let movi = movi_at.expect("the file has a movi list");
        let size = u32::from_le_bytes([out[movi + 4], out[movi + 5], out[movi + 6], out[movi + 7]]) as usize;
        let end = movi + 8 + size;
        out.splice(end..end, [b'0', b'0', b'd', b'c', 0, 0, 0, 0]);
        let bigger = (size + 8) as u32;
        out[movi + 4..movi + 8].copy_from_slice(&bigger.to_le_bytes());
        let riff = u32::from_le_bytes([out[4], out[5], out[6], out[7]]) as usize;
        out[4..8].copy_from_slice(&((riff + 8) as u32).to_le_bytes());
        out
    }

    #[test]
    fn the_index_points_at_the_chunks_it_names() {
        let written = write(&sample()).expect("writes");
        let bytes = &written.bytes;
        // Every index entry has to name a chunk that is really there.
        let index = bytes
            .windows(4)
            .position(|w| w == b"idx1")
            .expect("an index");
        let mut at = index + 8;
        let mut seen = 0usize;
        while at + 16 <= bytes.len() {
            let offset = u32::from_le_bytes([
                bytes[at + 8],
                bytes[at + 9],
                bytes[at + 10],
                bytes[at + 11],
            ]) as usize;
            let chunk = index_of_movi(bytes) + offset;
            assert_eq!(
                &bytes[chunk..chunk + 4],
                &bytes[at..at + 4],
                "the entry names the chunk that sits where it says"
            );
            at += 16;
            seen += 1;
        }
        assert_eq!(seen, written.chunks);
    }

    fn index_of_movi(bytes: &[u8]) -> usize {
        
        bytes.windows(4).position(|w| w == b"movi").expect("a media list")
    }

    #[test]
    fn an_access_unit_with_no_bytes_is_left_out_and_counted() {
        let mut d = sample();
        d.packets.insert(2, packet(0, 1, false, 0, 0));
        let written = write(&d).expect("writes");
        assert_eq!(written.dropped, 1);
        assert_eq!(written.chunks, 6, "the empty chunk is not written");
        let back = avi::read(&written.bytes).expect("reads");
        assert_eq!(back.packets.len(), 6);
    }

    #[test]
    fn a_packet_that_goes_backwards_is_refused() {
        let mut d = sample();
        if let Some(p) = d.packets.get_mut(4) {
            p.pts = 0;
        }
        match write(&d) {
            Err(e) => assert!(e.0.contains("keeps order"), "{e}"),
            Ok(_) => panic!("a packet out of order was written"),
        }
    }

    #[test]
    fn a_stream_that_is_neither_video_nor_audio_is_refused() {
        let mut d = sample();
        if let Some(s) = d.streams.get_mut(1) {
            s.kind = Kind::Other;
        }
        match write(&d) {
            Err(e) => assert!(e.0.contains("neither video nor audio"), "{e}"),
            Ok(_) => panic!("a stream of an unknown kind was written"),
        }
    }

    #[test]
    fn a_stream_with_no_time_base_is_refused() {
        let mut d = sample();
        if let Some(s) = d.streams.get_mut(0) {
            s.time_base = (0, 25);
        }
        match write(&d) {
            Err(e) => assert!(e.0.contains("no time base"), "{e}"),
            Ok(_) => panic!("a stream with no time base was written"),
        }
    }

    #[test]
    fn a_file_with_nothing_in_it_is_refused_rather_than_written_empty() {
        let mut d = sample();
        d.packets.clear();
        match write(&d) {
            Err(e) => assert!(e.0.contains("no packets"), "{e}"),
            Ok(_) => panic!("an empty file was written"),
        }
    }

    #[test]
    fn a_compressed_stream_is_not_given_a_sample_size() {
        // A sample size on a compressed stream makes a reader time it by bytes
        // instead of by frames, which is a file that plays at the wrong speed.
        let written = write(&sample()).expect("writes");
        let bytes = &written.bytes;
        let audio = bytes
            .windows(4)
            .position(|w| w == b"auds")
            .expect("the audio stream header");
        let sample_size = u32::from_le_bytes([
            bytes[audio + 44],
            bytes[audio + 45],
            bytes[audio + 46],
            bytes[audio + 47],
        ]);
        assert_eq!(sample_size, 0, "compressed audio has no sample size");
    }
    #[test]
    fn a_format_carries_the_config_it_was_given() {
        let mut a = audio_stream(1);
        a.format_tag = 0x00ff;
        a.label = "aac";
        a.config = vec![0x12, 0x08, 0x56, 0xe5, 0x00];
        let bytes = stream_format(&a, 0);
        assert_eq!(bytes.len(), 23);
        assert_eq!(&bytes[16..18], &[5, 0], "the config's length goes in the field the format gives it");
        assert_eq!(&bytes[18..23], &[0x12, 0x08, 0x56, 0xe5, 0x00], "the config itself, as it was given");
    }


}
