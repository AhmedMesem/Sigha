//! An MPEG transport stream, written.
//!
//! A transport stream is a grid of 188-byte packets. Each packet belongs to one
//! stream by its packet identifier, and the tables at the front say which
//! identifiers the file uses and what is in them: the program association table
//! names the program map, and the program map names one stream per identifier
//! with its stream type. What follows is each stream's own packets: a header
//! that carries the time, then the bytes of the access unit, split across as
//! many packets as it takes and padded to the grid.
//!
//! What goes in comes from the reader: its streams keep their stream type and
//! its packets keep their bytes and their times, so a file read and written back
//! carries the same payloads with the same timing. Nothing here re-encodes or
//! re-times anything.

use std::collections::BTreeMap;

use crate::media::container::mpegts::{crc32, Demux, Kind};
use crate::media::util::{err, Result};

const SYNC: u8 = 0x47;
const PAT_PID: u16 = 0x0000;
const PMT_PID: u16 = 0x1000;
const FIRST_PID: u16 = 0x0100;
const PACKET: usize = 188;
/// Bytes a packet carries when it has no adaptation field.
const PAYLOAD: usize = 184;
/// The clock the timestamps in a transport stream count in: 90 kHz.
const CLOCK: i64 = 90_000;

/// What the writer did, so a caller can say which stream went where.
#[derive(Clone, Debug)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// The identifier each stream was given, in the reader's order.
    pub pids: Vec<u16>,
    pub pmt_pid: u16,
    /// The identifier whose packets carry the clock.
    pub pcr_pid: u16,
}

impl Written {
    pub fn packets(&self) -> usize {
        self.bytes.len() / PACKET
    }
}

/// Write a transport stream from what the reader found in one.
pub fn write(d: &Demux) -> Result<Written> {
    if d.streams.is_empty() {
        return err("mpegts: nothing to write, the file has no streams");
    }
    if d.packets.is_empty() {
        return err("mpegts: nothing to write, the file has no packets");
    }
    for s in &d.streams {
        if !matches!(s.kind, Kind::Video | Kind::Audio) {
            return err(format!(
                "mpegts: stream {} is neither video nor audio, and this writer does not carry it",
                s.pid
            ));
        }
    }
    let pids: Vec<u16> = (0..d.streams.len())
        .map(|i| FIRST_PID.saturating_add(i as u16))
        .collect();
    // The clock rides on the first video stream, or on the first stream when
    // the file has no video: a player starts from it.
    let clock = d
        .streams
        .iter()
        .position(|s| s.kind == Kind::Video)
        .unwrap_or(0);
    let pcr_pid = *pids.get(clock).unwrap_or(&FIRST_PID);

    let mut out: Vec<u8> = Vec::with_capacity(d.packets.len() * PACKET * 2);
    let mut cc: BTreeMap<u16, u8> = BTreeMap::new();
    write_tables(&mut out, &mut cc, &d.streams, &pids, pcr_pid);

    for p in &d.packets {
        if p.data.is_empty() {
            return err(format!(
                "mpegts: stream {} has an access unit with no bytes",
                p.stream
            ));
        }
        let Some(stream) = d.streams.get(p.stream) else {
            return err(format!(
                "mpegts: a packet names stream {}, and the file has {}",
                p.stream,
                d.streams.len()
            ));
        };
        let Some(&pid) = pids.get(p.stream) else {
            return err(format!("mpegts: stream {} has no identifier", p.stream));
        };
        let (Some(pts), Some(dts)) = (p.pts.or(p.dts), p.dts.or(p.pts)) else {
            return err(format!(
                "mpegts: stream {} has an access unit with no time, and a file written without one \
                 would play in the wrong place",
                p.stream
            ));
        };
        // A table repeated at each keyframe is how a player that joined late
        // finds the program at all.
        if p.stream == clock && p.key {
            write_tables(&mut out, &mut cc, &d.streams, &pids, pcr_pid);
        }
        let stream_id = match stream.kind {
            Kind::Video => 0xE0,
            _ => 0xC0,
        };
        let pes = pes_packet(stream_id, stream.kind, pts, dts, &p.data)?;
        let pcr = if pid == pcr_pid { Some(dts) } else { None };
        write_pes(&mut out, pid, &pes, pcr, &mut cc);
    }

    Ok(Written { bytes: out, pids, pmt_pid: PMT_PID, pcr_pid })
}

/// The program association table and the program map, one section each.
fn write_tables(out: &mut Vec<u8>, cc: &mut BTreeMap<u16, u8>, streams: &[crate::media::container::mpegts::Stream], pids: &[u16], pcr_pid: u16) {
    let pat = pat_section(1, PMT_PID);
    section(out, PAT_PID, &pat, cc);
    let entries: Vec<(u8, u16)> = streams
        .iter()
        .zip(pids.iter())
        .map(|(s, &pid)| (s.stream_type, pid))
        .collect();
    let pmt = pmt_section(1, pcr_pid, &entries);
    section(out, PMT_PID, &pmt, cc);
}

fn pat_section(program: u16, pmt_pid: u16) -> Vec<u8> {
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(&1u16.to_be_bytes()); // transport stream id
    body.push(0xC1); // version 0, current
    body.push(0); // section number
    body.push(0); // last section
    body.extend_from_slice(&program.to_be_bytes());
    body.extend_from_slice(&(0xE000 | (pmt_pid & 0x1FFF)).to_be_bytes());
    section_of(0x00, body)
}

fn pmt_section(program: u16, pcr_pid: u16, entries: &[(u8, u16)]) -> Vec<u8> {
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(&program.to_be_bytes());
    body.push(0xC1); // version 0, current
    body.push(0);
    body.push(0);
    body.extend_from_slice(&(0xE000 | (pcr_pid & 0x1FFF)).to_be_bytes());
    body.extend_from_slice(&0xF000u16.to_be_bytes()); // no program information
    for (stream_type, pid) in entries {
        body.push(*stream_type);
        body.extend_from_slice(&(0xE000 | (pid & 0x1FFF)).to_be_bytes());
        body.extend_from_slice(&0xF000u16.to_be_bytes()); // no descriptors
    }
    section_of(0x02, body)
}

/// A section with its length and its check value, which is what a reader
/// verifies before it believes any of it.
fn section_of(table_id: u8, body: Vec<u8>) -> Vec<u8> {
    let mut s: Vec<u8> = Vec::with_capacity(body.len() + 8);
    s.push(table_id);
    let length = (body.len() + 4) as u16; // the body and the four check bytes
    s.extend_from_slice(&(0xB000 | (length & 0x0FFF)).to_be_bytes());
    s.extend_from_slice(&body);
    let crc = crc32(&s);
    s.extend_from_slice(&crc.to_be_bytes());
    s
}

/// Writes a whole section into one or more packets of `pid`.
fn section(out: &mut Vec<u8>, pid: u16, data: &[u8], cc: &mut BTreeMap<u16, u8>) {
    let mut at = 0usize;
    let mut first = true;
    while at < data.len() {
        let mut p = [0xFFu8; PACKET];
        let counter = next_cc(cc, pid);
        put(&mut p, 0, &[SYNC]);
        put(&mut p, 1, &[if first { 0x40 } else { 0x00 } | ((pid >> 8) as u8 & 0x1F)]);
        put(&mut p, 2, &[pid as u8]);
        put(&mut p, 3, &[0x10 | counter]);
        let mut head = 4usize;
        if first {
            put(&mut p, 4, &[0x00]); // a section starts here, no bytes before it
            head = 5;
        }
        let space = PACKET - head;
        let take = space.min(data.len() - at);
        if let (Some(dst), Some(src)) = (p.get_mut(head..head + take), data.get(at..at + take)) {
            dst.copy_from_slice(src);
        }
        out.extend_from_slice(&p);
        at += take;
        first = false;
    }
}

/// A packetised elementary stream header, in front of the access unit's bytes.
fn pes_packet(stream_id: u8, kind: Kind, pts: i64, dts: i64, data: &[u8]) -> Result<Vec<u8>> {
    let both = pts != dts;
    let header_data = if both { 10 } else { 5 };
    let mut p: Vec<u8> = Vec::with_capacity(data.len() + header_data + 9);
    p.extend_from_slice(&[0x00, 0x00, 0x01, stream_id]);
    let length = match kind {
        // A video access unit has no length the header can hold, and the format
        // says so with zero.
        Kind::Video => 0u16,
        _ => {
            let total = data.len() + 3 + header_data;
            if total > u16::MAX as usize {
                return err(format!(
                    "mpegts: an audio access unit of {} bytes is more than one packet header can \
                     measure",
                    data.len()
                ));
            }
            total as u16
        }
    };
    p.extend_from_slice(&length.to_be_bytes());
    p.push(0x80); // the format the format numbers second
    p.push(if both { 0xC0 } else { 0x80 }); // both times, or only the first
    p.push(header_data as u8);
    p.extend_from_slice(&stamp(if both { 0x3 } else { 0x2 }, pts));
    if both {
        p.extend_from_slice(&stamp(0x1, dts));
    }
    p.extend_from_slice(data);
    Ok(p)
}

/// A 33-bit time with the markers the format puts between its fields.
fn stamp(prefix: u8, ticks: i64) -> [u8; 5] {
    let t = (ticks as u64) & ((1u64 << 33) - 1);
    [
        (prefix << 4) | ((t >> 29) as u8 & 0x0E) | 0x01,
        (t >> 22) as u8,
        ((t >> 14) as u8 & 0xFE) | 0x01,
        (t >> 7) as u8,
        ((t << 1) as u8 & 0xFE) | 0x01,
    ]
}

/// Splits one packetised stream across as many transport packets as it takes.
fn write_pes(out: &mut Vec<u8>, pid: u16, pes: &[u8], pcr: Option<i64>, cc: &mut BTreeMap<u16, u8>) {
    let mut at = 0usize;
    let mut first = true;
    while at < pes.len() {
        let remaining = pes.len() - at;
        // The adaptation field carries the clock when this packet starts a
        // stream, and it is also where a short last packet is padded: a packet
        // is always 188 bytes, and the padding has to sit in the field rather
        // than after the bytes.
        let mut flags = 0u8;
        if first && pcr.is_some() {
            flags |= 0x10;
        }
        let need_field = flags != 0 || remaining < PAYLOAD;
        let mut body: Vec<u8> = Vec::new();
        if need_field {
            body.push(flags);
            if let Some(t) = pcr {
                if first {
                    body.extend_from_slice(&clock_stamp(t));
                }
            }
        }
        let space = if need_field { PAYLOAD - 1 - body.len() } else { PAYLOAD };
        let take = space.min(remaining);
        let stuffing = if need_field { space - take } else { 0 };

        let mut p = [0xFFu8; PACKET];
        let counter = next_cc(cc, pid);
        put(&mut p, 0, &[SYNC]);
        put(&mut p, 1, &[if first { 0x40 } else { 0x00 } | ((pid >> 8) as u8 & 0x1F)]);
        put(&mut p, 2, &[pid as u8]);
        let start = if need_field {
            put(&mut p, 3, &[0x30 | counter]);
            put(&mut p, 4, &[(body.len() + stuffing) as u8]);
            if let (Some(dst), Some(src)) = (p.get_mut(5..5 + body.len()), Some(&body[..])) {
                dst.copy_from_slice(src);
            }
            5 + body.len() + stuffing
        } else {
            put(&mut p, 3, &[0x10 | counter]);
            4
        };
        if let (Some(dst), Some(src)) = (p.get_mut(start..start + take), pes.get(at..at + take)) {
            dst.copy_from_slice(src);
        }
        at += take;
        out.extend_from_slice(&p);
        first = false;
    }
}

/// The clock in the six bytes the format gives it: a 90 kHz base and a 27 MHz
/// extension, which this writer leaves at zero.
fn clock_stamp(ticks: i64) -> [u8; 6] {
    let t = (ticks as u64) & ((1u64 << 33) - 1);
    [
        (t >> 25) as u8,
        (t >> 17) as u8,
        (t >> 9) as u8,
        (t >> 1) as u8,
        ((t << 7) as u8 & 0x80) | 0x7E,
        0x00,
    ]
}

fn next_cc(cc: &mut BTreeMap<u16, u8>, pid: u16) -> u8 {
    let slot = cc.entry(pid).or_insert(0x0F);
    *slot = (*slot + 1) & 0x0F;
    *slot
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    if let Some(slot) = dst.get_mut(at..at + src.len()) {
        slot.copy_from_slice(src);
    }
}

/// How many packets a stream of this size takes, which is what a caller needs
/// to say how much room a file took.
pub fn packets_for(bytes: usize) -> usize {
    bytes.div_ceil(PAYLOAD)
}

/// The clock a caller multiplies seconds by to get the times in this file.
pub const TICKS_PER_SECOND: i64 = CLOCK;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::media::container::mpegts::{read, Packet, PacketSize};

    fn stream(pid: u16, stream_type: u8, kind: Kind) -> crate::media::container::mpegts::Stream {
        crate::media::container::mpegts::Stream {
            pid,
            stream_type,
            declared: stream_type,
            kind,
            program: 1,
            pcr_pid: PMT_PID,
        }
    }

    /// A real MPEG-1 Layer II frame header at 128 kbit/s and 44.1 kHz: the
    /// reader times audio by its frames, so a payload of arbitrary bytes is not
    /// audio it can account for.
    const AUDIO_FRAME: usize = 417;

    fn audio_frame(seed: u8) -> Vec<u8> {
        let mut f = vec![0u8; AUDIO_FRAME];
        f[0] = 0xff;
        f[1] = 0xfd;
        f[2] = 0x80;
        f[3] = 0xc0;
        for (i, b) in f.iter_mut().enumerate().skip(4) {
            *b = (i as u8).wrapping_add(seed);
        }
        f
    }

    fn packet(stream: usize, ticks: i64, key: bool, len: usize, seed: u8) -> Packet {
        Packet {
            stream,
            pts: Some(ticks),
            dts: Some(ticks),
            duration: None,
            key,
            data: (0..len).map(|i| (i as u8).wrapping_add(seed)).collect(),
        }
    }

    fn audio(stream: usize, ticks: i64, seed: u8) -> Packet {
        Packet {
            stream,
            pts: Some(ticks),
            dts: Some(ticks),
            duration: None,
            key: true,
            data: audio_frame(seed),
        }
    }

    fn sample() -> Demux {
        Demux {
            layout: PacketSize::Ts188,
            programs: Vec::new(),
            streams: vec![stream(0x100, 0x1b, Kind::Video), stream(0x101, 0x03, Kind::Audio)],
            packets: vec![
                packet(0, 0, true, 4000, 7),
                audio(1, 0, 1),
                audio(1, 2160, 2),
                packet(0, 3600, false, 900, 9),
                audio(1, 4320, 3),
            ],
            pcr: Vec::new(),
            skipped: Vec::new(),
            null_packets: 0,
            continuity_gaps: 0,
            resyncs: 0,
            trailing_bytes: 0,
        }
    }

    #[test]
    fn what_goes_in_comes_back_out() {
        let source = sample();
        let written = write(&source).expect("the sample writes");
        let back = read(&written.bytes).expect("and reads back");
        assert_eq!(back.streams.len(), 2);
        assert_eq!(back.streams.first().map(|s| s.kind), Some(Kind::Video));
        assert_eq!(back.streams.get(1).map(|s| s.kind), Some(Kind::Audio));
        assert_eq!(
            back.streams.iter().map(|s| s.stream_type).collect::<Vec<u8>>(),
            vec![0x1b, 0x03],
            "the stream types the tables name"
        );
        assert_eq!(back.packets.len(), source.packets.len());
        // A reader hands back each stream's access units in its own order, so
        // the comparison is per stream rather than across the interleaving.
        for stream in 0..source.streams.len() {
            let was: Vec<&crate::media::container::mpegts::Packet> =
                source.packets.iter().filter(|p| p.stream == stream).collect();
            let now: Vec<&crate::media::container::mpegts::Packet> =
                back.packets.iter().filter(|p| p.stream == stream).collect();
            assert_eq!(now.len(), was.len(), "the access units of stream {stream}");
            for (a, b) in was.iter().zip(now.iter()) {
                assert_eq!(b.data, a.data, "the bytes of stream {stream}");
                assert_eq!(b.pts, a.pts, "the time of stream {stream}");
                // Whether a unit is a keyframe is a fact about the bitstream,
                // not about this container: the reader reads it back from the
                // picture itself, so the writer is not asked to carry it.
            }
        }
        assert_eq!(back.continuity_gaps, 0, "the counters have to run in order");
        assert_eq!(back.resyncs, 0);
        assert_eq!(back.trailing_bytes, 0, "nothing may hang off the end of the grid");
        assert!(back.skipped.is_empty(), "{:?}", back.skipped);
    }

    #[test]
    fn every_packet_is_on_the_grid() {
        let written = write(&sample()).expect("writes");
        assert_eq!(written.bytes.len() % PACKET, 0);
        assert_eq!(written.packets(), written.bytes.len() / PACKET);
        for (i, packet) in written.bytes.chunks(PACKET).enumerate() {
            assert_eq!(packet.first(), Some(&SYNC), "packet {i} does not start with the sync byte");
        }
    }

    #[test]
    fn the_tables_name_the_program_and_both_streams() {
        let written = write(&sample()).expect("writes");
        let back = read(&written.bytes).expect("reads");
        let program = back.programs.first().expect("one program");
        assert_eq!(program.number, 1);
        assert_eq!(program.pmt_pid, PMT_PID);
        assert_eq!(program.streams.len(), 2);
        assert_eq!(written.pcr_pid, written.pids.first().copied().unwrap_or(0), "the clock rides on the video");
        assert_eq!(back.pcr.first().map(|p| p.pid), Some(written.pcr_pid));
    }

    #[test]
    fn a_short_access_unit_is_padded_not_stretched() {
        let written = write(&sample()).expect("writes");
        let back = read(&written.bytes).expect("reads");
        let audio: Vec<usize> = back
            .packets
            .iter()
            .filter(|p| p.stream == 1)
            .map(|p| p.data.len())
            .collect();
        assert_eq!(audio, vec![AUDIO_FRAME, AUDIO_FRAME, AUDIO_FRAME], "three frames, unchanged");
    }

    #[test]
    fn a_long_access_unit_is_split_across_packets() {
        let written = write(&sample()).expect("writes");
        let back = read(&written.bytes).expect("reads");
        let video: Vec<usize> = back
            .packets
            .iter()
            .filter(|p| p.stream == 0)
            .map(|p| p.data.len())
            .collect();
        assert_eq!(video, vec![4000, 900]);
    }

    #[test]
    fn an_access_unit_with_no_bytes_is_refused() {
        let mut d = sample();
        if let Some(p) = d.packets.first_mut() {
            p.data.clear();
        }
        match write(&d) {
            Err(e) => assert!(e.0.contains("no bytes"), "{e}"),
            Ok(_) => panic!("an empty access unit was written"),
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
    fn an_access_unit_with_no_time_is_refused() {
        let mut d = sample();
        if let Some(p) = d.packets.get_mut(2) {
            p.pts = None;
            p.dts = None;
        }
        match write(&d) {
            Err(e) => assert!(e.0.contains("no time"), "{e}"),
            Ok(_) => panic!("an access unit with no time was written"),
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
}
