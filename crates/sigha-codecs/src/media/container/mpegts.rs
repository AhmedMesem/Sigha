use crate::media::util::{err, MediaError, Result};

pub const SYNC: u8 = 0x47;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketSize {
    
    Ts188,
    
    M2ts192,
    
    Ts204,
}

impl PacketSize {
    pub fn bytes(self) -> usize {
        match self {
            PacketSize::Ts188 => 188,
            PacketSize::M2ts192 => 192,
            PacketSize::Ts204 => 204,
        }
    }
    
    pub fn prefix(self) -> usize {
        match self {
            PacketSize::M2ts192 => 4,
            PacketSize::Ts188 | PacketSize::Ts204 => 0,
        }
    }
}

pub fn detect(d: &[u8]) -> Option<PacketSize> {
    for ps in [PacketSize::Ts188, PacketSize::M2ts192, PacketSize::Ts204] {
        let n = ps.bytes();
        let mut at = ps.prefix();
        let mut ok = 0;
        while at < d.len() && ok < 5 {
            if d[at] != SYNC {
                break;
            }
            ok += 1;
            at += n;
        }
        
        if ok >= 5 || (ok >= 2 && at >= d.len()) {
            return Some(ps);
        }
    }
    None
}

pub struct TsPacket<'a> {
    pub offset: usize,
    pub bytes: &'a [u8],
}

pub struct Packets<'a> {
    d: &'a [u8],
    layout: PacketSize,
    at: usize,
    pub resyncs: usize,
}

impl<'a> Packets<'a> {
    pub fn new(d: &'a [u8], layout: PacketSize) -> Self {
        Packets { d, layout, at: layout.prefix(), resyncs: 0 }
    }
}

impl<'a> Iterator for Packets<'a> {
    type Item = TsPacket<'a>;
    fn next(&mut self) -> Option<TsPacket<'a>> {
        let n = self.layout.bytes();
        while self.at + n <= self.d.len() {
            if self.d[self.at] == SYNC {
                let offset = self.at;
                self.at += n;
                
                return Some(TsPacket { offset, bytes: &self.d[offset..offset + 188] });
            }
            self.at += 1;
            self.resyncs += 1;
        }
        None
    }
}

pub struct Header {
    pub pid: u16,
    pub payload_unit_start: bool,
    pub priority: bool,
    pub scrambled: u8,
    pub adaptation: bool,
    pub continuity: u8,
}

pub fn header(p: &[u8]) -> Result<Header> {
    if p.len() < 4 || p[0] != SYNC {
        return err("mpegts: packet does not start with the sync byte");
    }
    let b1 = p[1];
    if b1 & 0x80 != 0 {
        return err("mpegts: transport_error_indicator set");
    }
    Ok(Header {
        pid: (((b1 & 0x1f) as u16) << 8) | p[2] as u16,
        payload_unit_start: b1 & 0x40 != 0,
        priority: b1 & 0x20 != 0,
        scrambled: b3_scrambling(p[3]),
        adaptation: p[3] & 0x20 != 0,
        continuity: p[3] & 0x0f,
    })
}

fn b3_scrambling(b: u8) -> u8 {
    (b >> 6) & 0x03
}

pub struct Adaptation<'a> {
    pub discontinuity: bool,
    pub random_access: bool,
    
    pub pcr: Option<i64>,
    pub payload: &'a [u8],
}

pub fn adaptation<'a>(p: &'a [u8], h: &Header) -> Result<Adaptation<'a>> {
    if !h.adaptation {
        return Ok(Adaptation { discontinuity: false, random_access: false, pcr: None, payload: &p[4..] });
    }
    if p.len() < 5 {
        return err("mpegts: adaptation field flag with no field");
    }
    let len = p[4] as usize;
    if 5 + len > p.len() {
        return err("mpegts: adaptation field runs past the packet");
    }
    let a = &p[5..5 + len];
    let payload = &p[5 + len..];
    if len == 0 {
        
        return Ok(Adaptation { discontinuity: false, random_access: false, pcr: None, payload });
    }
    let flags = a[0];
    let mut pcr = None;
    if flags & 0x10 != 0 {
        if a.len() < 7 {
            return err("mpegts: PCR flag set but the field is too short");
        }
        
        let base = ((a[1] as i64) << 25) | ((a[2] as i64) << 17) | ((a[3] as i64) << 9) | ((a[4] as i64) << 1) | ((a[5] as i64) >> 7);
        let ext = (((a[5] & 0x01) as i64) << 8) | a[6] as i64;
        pcr = Some(base * 300 + ext);
    }
    Ok(Adaptation { discontinuity: flags & 0x80 != 0, random_access: flags & 0x40 != 0, pcr, payload })
}

const PID_PAT: u16 = 0x0000;
const PID_NULL: u16 = 0x1fff;

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static CRC_TABLE: [u32; 256] = crc_table();

pub fn crc32(d: &[u8]) -> u32 {
    let mut c: u32 = 0xffff_ffff;
    for &b in d {
        c = (c << 8) ^ CRC_TABLE[(((c >> 24) as u8) ^ b) as usize];
    }
    c
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Other,
}

#[derive(Clone, Debug)]
pub struct Stream {
    pub pid: u16,
    
    pub stream_type: u8,
    
    pub declared: u8,
    pub kind: Kind,
    
    pub program: u16,
    
    pub pcr_pid: u16,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub number: u16,
    pub pmt_pid: u16,
    pub pcr_pid: u16,
    pub streams: Vec<Stream>,
}

pub fn probe_private(d: &[u8], layout: PacketSize, pid: u16) -> Option<u8> {
    let mut it = Packets::new(d, layout);
    while let Some(tp) = it.next() {
        let h = header(tp.bytes).ok()?;
        if h.pid != pid || !h.payload_unit_start {
            continue;
        }
        let a = adaptation(tp.bytes, &h).ok()?;
        let (payload, _, _) = pes_header(a.payload).ok()?;
        if payload.len() < 2 {
            continue;
        }
        
        return Some(match (payload[0], payload[1]) {
            (0xff, b) if b & 0xf6 == 0xf0 => 0x0f,
            (0xff, b) if b & 0xe0 == 0xe0 => 0x03,
            (0x0b, 0x77) => 0x81,
            _ => return None,
        });
    }
    None
}

pub fn codec_label(stream_type: u8) -> &'static str {
    match stream_type {
        0x01 => "mpeg1video",
        0x02 => "mpeg2video",
        0x03 => "mp2",
        0x04 => "mp3",
        0x0f => "aac",
        0x10 => "mpeg4",
        0x11 => "latm",
        0x1b => "h264",
        0x24 => "hevc",
        0x81 => "ac3",
        0x87 => "eac3",
        0x06 => "private",
        _ => "unknown",
    }
}

pub fn kind_of(stream_type: u8) -> Kind {
    match stream_type {
        0x01 | 0x02 | 0x10 | 0x1b | 0x24 | 0xea => Kind::Video,
        0x03 | 0x04 | 0x0f | 0x11 | 0x81 | 0x87 => Kind::Audio,
        _ => Kind::Other,
    }
}

pub fn refusal(stream_type: u8) -> Option<&'static str> {
    match stream_type {
        0x11 => Some("LATM/LOAS audio: the framing is a length-prefixed AudioSpecificConfig stream this reader does not parse"),
        0x81 => Some("AC-3 audio: the sync frame and its size codes are not parsed here"),
        0x87 => Some("E-AC-3 audio: the sync frame and its size codes are not parsed here"),
        0x06 => Some("private data this reader does not identify: the map names no codec and the payload has no sync this reader knows"),
        t if kind_of(t) == Kind::Other => Some("a stream type this reader does not know: it is named by its PID and left unread"),
        _ => None,
    }
}

#[derive(Default)]
struct Section {
    buf: Vec<u8>,
}

impl Section {
    
    fn declared(&self) -> Option<usize> {
        if self.buf.len() < 3 {
            return None;
        }
        Some(3 + (((self.buf[1] & 0x0f) as usize) << 8 | self.buf[2] as usize))
    }

    fn drain(&mut self, out: &mut Vec<Vec<u8>>) {
        loop {
            let Some(total) = self.declared() else { return };
            if total > 4096 {
                
                self.buf.clear();
                return;
            }
            if self.buf.len() < total {
                return;
            }
            let rest = self.buf.split_off(total);
            out.push(std::mem::take(&mut self.buf));
            self.buf = rest;
            
            if self.buf.first() == Some(&0xff) {
                self.buf.clear();
                return;
            }
        }
    }

    fn feed(&mut self, payload: &[u8], unit_start: bool, out: &mut Vec<Vec<u8>>) {
        if !unit_start {
            self.buf.extend_from_slice(payload);
            self.drain(out);
            return;
        }
        if payload.is_empty() {
            return;
        }
        
        let skip = payload[0] as usize;
        if 1 + skip > payload.len() {
            return;
        }
        if skip > 0 && !self.buf.is_empty() {
            self.buf.extend_from_slice(&payload[1..1 + skip]);
            self.drain(out);
        }
        self.buf.clear();
        self.buf.extend_from_slice(&payload[1 + skip..]);
        self.drain(out);
    }
}

fn check_crc(s: &[u8]) -> Result<()> {
    if s.len() < 4 {
        return err("mpegts: a section shorter than its CRC");
    }
    let want = crc32(&s[..s.len() - 4]);
    let got = u32::from_be_bytes([s[s.len() - 4], s[s.len() - 3], s[s.len() - 2], s[s.len() - 1]]);
    if want != got {
        return err(format!("mpegts: a section's CRC-32 is {got:08x}, the bytes say {want:08x}"));
    }
    Ok(())
}

pub fn parse_pat(s: &[u8]) -> Result<Vec<(u16, u16)>> {
    if s.is_empty() || s[0] != 0x00 {
        return err("mpegts: this is not a PAT (table_id is not 0x00)");
    }
    check_crc(s)?;
    let body = &s[8..s.len() - 4];
    if !body.len().is_multiple_of(4) {
        return err("mpegts: PAT body is not a whole number of program entries");
    }
    let mut out = Vec::new();
    for e in body.chunks(4) {
        let number = u16::from_be_bytes([e[0], e[1]]);
        let pid = (((e[2] & 0x1f) as u16) << 8) | e[3] as u16;
        if number == 0 {
            
            continue;
        }
        out.push((number, pid));
    }
    Ok(out)
}

pub fn parse_pmt(s: &[u8]) -> Result<Program> {
    if s.is_empty() || s[0] != 0x02 {
        return err("mpegts: this is not a PMT (table_id is not 0x02)");
    }
    check_crc(s)?;
    let number = u16::from_be_bytes([s[3], s[4]]);
    let pcr_pid = (((s[8] & 0x1f) as u16) << 8) | s[9] as u16;
    let info_len = (((s[10] & 0x0f) as usize) << 8) | s[11] as usize;
    let mut p = 12 + info_len;
    let end = s.len() - 4;
    let mut streams = Vec::new();
    while p + 5 <= end {
        let stream_type = s[p];
        let pid = (((s[p + 1] & 0x1f) as u16) << 8) | s[p + 2] as u16;
        let es_len = (((s[p + 3] & 0x0f) as usize) << 8) | s[p + 4] as usize;
        streams.push(Stream { pid, stream_type, declared: stream_type, kind: kind_of(stream_type), program: number, pcr_pid });
        p += 5 + es_len;
    }
    Ok(Program { number, pmt_pid: 0, pcr_pid, streams })
}

pub fn parse_timestamp(b: &[u8]) -> Option<i64> {
    if b.len() < 5 {
        return None;
    }
    if b[0] & 0x01 == 0 || b[2] & 0x01 == 0 || b[4] & 0x01 == 0 {
        return None;
    }
    Some((((b[0] as i64) >> 1) & 0x07) << 30
        | ((b[1] as i64) << 22)
        | (((b[2] as i64) >> 1) & 0x7f) << 15
        | ((b[3] as i64) << 7)
        | (((b[4] as i64) >> 1) & 0x7f))
}

#[derive(Clone, Debug)]
pub struct Packet {
    
    pub stream: usize,
    
    pub pts: Option<i64>,
    
    pub dts: Option<i64>,
    
    pub duration: Option<u32>,
    
    pub key: bool,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Skipped {
    pub pid: u16,
    pub stream_type: u8,
    pub why: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Pcr {
    pub packet: usize,
    
    pub ticks: i64,
    pub pid: u16,
}

#[derive(Debug)]
pub struct Demux {
    pub layout: PacketSize,
    pub programs: Vec<Program>,
    pub streams: Vec<Stream>,
    pub packets: Vec<Packet>,
    pub pcr: Vec<Pcr>,
    pub skipped: Vec<Skipped>,
    pub null_packets: usize,
    pub continuity_gaps: usize,
    pub resyncs: usize,
    /// Bytes at the end of the file that are too few to make a whole packet.
    /// A file cut while it was being copied ends here, and the packets that
    /// would have finished it are gone.
    pub trailing_bytes: usize,
}

pub fn read(d: &[u8]) -> Result<Demux> {
    let layout = detect(d).ok_or_else(|| MediaError("mpegts: no 188, 192 or 204-byte packet grid in this file".into()))?;

    let mut pat_sections: Vec<Vec<u8>> = Vec::new();
    let mut pmt_sections: Vec<Vec<u8>> = Vec::new();
    let mut pmt_pids: Vec<u16> = Vec::new();
    let resyncs;
    {
        let mut it = Packets::new(d, layout);
        let mut pat = Section::default();
        let mut pmts: Vec<(u16, Section)> = Vec::new();
        while let Some(tp) = it.next() {
            let h = header(tp.bytes)?;
            if h.scrambled != 0 && h.pid != PID_PAT {
                continue;
            }
            if h.pid == PID_PAT {
                let a = adaptation(tp.bytes, &h)?;
                pat.feed(a.payload, h.payload_unit_start, &mut pat_sections);
                if pat_sections.len() == 1 && pmts.is_empty() {
                    let entries = parse_pat(&pat_sections[0])
                        .map_err(|e| MediaError(format!("mpegts: no program association table: {e}")))?;
                    for (_, pid) in entries {
                        if !pmt_pids.contains(&pid) {
                            pmt_pids.push(pid);
                            pmts.push((pid, Section::default()));
                        }
                    }
                }
            } else if let Some((_, sec)) = pmts.iter_mut().find(|(pid, _)| *pid == h.pid) {
                let a = adaptation(tp.bytes, &h)?;
                let mut done = Vec::new();
                sec.feed(a.payload, h.payload_unit_start, &mut done);
                pmt_sections.extend(done);
            }
        }
        resyncs = it.resyncs;
        if pat_sections.is_empty() {
            return err("mpegts: no complete program association table in this file");
        }
    }
    if pmt_sections.is_empty() {
        return err("mpegts: the PAT names a program map table the file does not carry");
    }
    let mut programs = Vec::new();
    for s in &pmt_sections {
        let mut p = parse_pmt(s)?;
        
        if let Some((_, pid)) = parse_pat(&pat_sections[0])?.into_iter().find(|(n, _)| *n == p.number) {
            p.pmt_pid = pid;
        }
        if programs.iter().any(|x: &Program| x.number == p.number) {
            continue;
        }
        programs.push(p);
    }

    let mut streams: Vec<Stream> = Vec::new();
    let mut skipped: Vec<Skipped> = Vec::new();
    for p in &programs {
        for s in &p.streams {
            if streams.iter().any(|x| x.pid == s.pid) {
                
                return err(format!("mpegts: PID {} is in more than one program's map", s.pid));
            }
            let mut eff = s.clone();
            if eff.stream_type == 0x06
                
                && let Some(t) = probe_private(d, layout, eff.pid) {
                    eff.stream_type = t;
                    eff.kind = kind_of(t);
                }
            match refusal(eff.stream_type) {
                Some(why) => {
                    skipped.push(Skipped { pid: eff.pid, stream_type: eff.stream_type, why });
                    // A sound stream this reader cannot parse still has to
                    // appear in the list. Leaving it out made a file with an
                    // AC-3 track look like a file with no sound at all, and the
                    // conversion wrote a silent output and reported success. In
                    // the list it is refused by name instead.
                    if eff.kind == Kind::Audio {
                        streams.push(eff);
                    }
                }
                None => streams.push(eff),
            }
        }
    }
    
    let index_of = |pid: u16| streams.iter().position(|s| s.pid == pid);

    let mut pes: Vec<Option<Open>> = streams.iter().map(|_| None).collect();
    let mut packets: Vec<Packet> = Vec::new();
    let mut pcr: Vec<Pcr> = Vec::new();
    let mut null_packets = 0usize;
    let mut gaps = 0usize;
    let mut last_cc: Vec<Option<u8>> = vec![None; streams.len()];
    let mut packet_index = 0usize;

    {
        let mut it = Packets::new(d, layout);
        while let Some(tp) = it.next() {
            packet_index += 1;
            let h = header(tp.bytes)?;
            if h.pid == PID_NULL {
                null_packets += 1;
                continue;
            }
            if h.scrambled != 0 {
                return err(format!("mpegts: PID {} is scrambled and this reader does not descramble", h.pid));
            }
            let a = adaptation(tp.bytes, &h)?;
            if let Some(ticks) = a.pcr {
                pcr.push(Pcr { packet: packet_index, ticks, pid: h.pid });
            }
            let Some(si) = index_of(h.pid) else { continue };
            
            let cc = h.continuity;
            let expects_payload = !a.payload.is_empty();
            if let Some(prev) = last_cc[si]
                && expects_payload && cc != (prev + 1) & 0x0f {
                    gaps += 1;
                }
            if expects_payload {
                last_cc[si] = Some(cc);
            }
            if h.payload_unit_start {
                if let Some(open) = pes[si].take() {
                    flush(si, &streams[si], open, &mut packets)?;
                }
                pes[si] = Some(Open::new(a.random_access, a.payload));
            } else if let Some(open) = pes[si].as_mut() {
                open.buf.extend_from_slice(a.payload);
            }
        }
        for (si, open) in pes.iter_mut().enumerate() {
            if let Some(o) = open.take() {
                flush(si, &streams[si], o, &mut packets)?;
            }
        }
    }

    let mut next_dts: Vec<Option<i64>> = vec![None; streams.len()];
    for i in (0..packets.len()).rev() {
        let si = packets[i].stream;
        if streams[si].kind == Kind::Video {
            if packets[i].duration.is_none()
                && let (Some(dts), Some(next)) = (packets[i].dts, next_dts[si]) {
                    let dur = next - dts;
                    if dur > 0 && dur <= 90000 {
                        packets[i].duration = Some(dur as u32);
                    }
                }
            next_dts[si] = packets[i].dts.or(next_dts[si]);
        }
    }

    Ok(Demux { layout, programs, streams, packets, pcr, skipped, null_packets, continuity_gaps: gaps, resyncs, trailing_bytes: d.len() % layout.bytes() })
}

#[cfg(test)]
mod trailing_packet_tests {
    use super::*;

    fn section(table_id: u8, body: &[u8]) -> Vec<u8> {
        let mut s = vec![table_id];
        let len = body.len() + 4;
        s.push(0xb0 | ((len >> 8) as u8 & 0x0f));
        s.push(len as u8);
        s.extend_from_slice(body);
        let crc = crc32(&s);
        s.extend_from_slice(&crc.to_be_bytes());
        s
    }

    fn packet(pid: u16, start: bool, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![0xffu8; 188];
        p[0] = SYNC;
        p[1] = ((pid >> 8) as u8 & 0x1f) | if start { 0x40 } else { 0 };
        p[2] = (pid & 0xff) as u8;
        p[3] = 0x10;
        p[4..4 + payload.len()].copy_from_slice(payload);
        p
    }

    /// The smallest stream this reader accepts: a program map naming one H.264
    /// video stream, and nothing else.
    fn tiny_stream() -> Vec<u8> {
        let pmt_pid = 0x1000u16;
        let mut pat_body = vec![0x00, 0x01, 0xc1, 0x00, 0x00];
        pat_body.extend_from_slice(&[0x00, 0x01, 0xe0 | ((pmt_pid >> 8) as u8 & 0x1f), (pmt_pid & 0xff) as u8]);
        let mut pat = vec![0x00];
        pat.extend_from_slice(&section(0x00, &pat_body));

        let mut pmt_body = vec![0x00, 0x01, 0xc1, 0x00, 0x00];
        pmt_body.extend_from_slice(&[0xe1, 0x00]);
        pmt_body.extend_from_slice(&[0xf0, 0x00]);
        pmt_body.extend_from_slice(&[0x1b, 0xe1, 0x00, 0xf0, 0x00]);
        let mut pmt = vec![0x00];
        pmt.extend_from_slice(&section(0x02, &pmt_body));

        let mut out = Vec::new();
        out.extend_from_slice(&packet(0, true, &pat));
        out.extend_from_slice(&packet(pmt_pid, true, &pmt));
        out
    }

    #[test]
    fn a_file_that_ends_mid_packet_says_so() {
        let mut data = tiny_stream();
        assert_eq!(read(&data).expect("a whole stream reads").trailing_bytes, 0);
        data.extend_from_slice(&[0x47; 40]);
        let demux = read(&data).expect("the packets before the cut still read");
        assert_eq!(
            demux.trailing_bytes, 40,
            "40 bytes are too few for a packet, so the last packet is missing"
        );
    }
}


struct Open {
    buf: Vec<u8>,
    random_access: bool,
}

impl Open {
    fn new(random_access: bool, first: &[u8]) -> Self {
        Open { buf: first.to_vec(), random_access }
    }
}

fn flush(index: usize, stream: &Stream, open: Open, out: &mut Vec<Packet>) -> Result<()> {
    let (payload, pts, dts) = pes_header(&open.buf)?;
    if payload.is_empty() {
        return Ok(());
    }
    match stream.kind {
        Kind::Video => video_units(index, stream, payload, pts, dts, open.random_access, out),
        Kind::Audio => audio_units(index, stream, payload, pts, dts, out),
        Kind::Other => Ok(()),
    }
}

pub fn pes_header(b: &[u8]) -> Result<(&[u8], Option<i64>, Option<i64>)> {
    sigha_guardmax::note(sigha_guardmax::MPEGTS_PES_HEAD, b.len() as u64);
    if b.len() < 6 || b[0] != 0x00 || b[1] != 0x00 || b[2] != 0x01 {
        return err("mpegts: a PES that does not start with 00 00 01");
    }
    let stream_id = b[3];
    
    let bare = matches!(stream_id, 0xbc | 0xbe | 0xbf | 0xf0 | 0xf1 | 0xf2 | 0xf8 | 0xff);
    if bare {
        return Ok((&b[6..], None, None));
    }
    if b.len() < 9 {
        return err("mpegts: a PES shorter than its header");
    }
    if b[6] & 0xc0 != 0x80 {
        return err("mpegts: a PES header without the '10' marker bits");
    }
    let flags = b[7] >> 6;
    let hdr_len = b[8] as usize;
    if 9 + hdr_len > b.len() {
        return err("mpegts: a PES header longer than the PES");
    }
    let (mut pts, mut dts) = (None, None);
    if flags & 0x02 != 0 {
        pts = parse_timestamp(&b[9..]);
    }
    sigha_guardmax::note(sigha_guardmax::MPEGTS_PES_DTS, hdr_len as u64);
    if flags & 0x01 != 0 && hdr_len >= 10 {
        dts = parse_timestamp(&b[14..]);
    }
    if dts.is_none() {
        dts = pts;
    }
    Ok((&b[9 + hdr_len..], pts, dts))
}

fn video_units(index: usize, stream: &Stream, payload: &[u8], pts: Option<i64>, dts: Option<i64>, random_access: bool, out: &mut Vec<Packet>) -> Result<()> {
    
    if stream.stream_type == 0x24 {
        let mut annex_b: Vec<u8> = Vec::with_capacity(payload.len() + 64);
        let mut at = 0usize;
        let mut key = false;
        while at + 4 <= payload.len() {
            let len = u32::from_be_bytes([payload[at], payload[at + 1], payload[at + 2], payload[at + 3]]) as usize;
            at += 4;
            if len == 0 || at + len > payload.len() {
                break;
            }
            let nal = &payload[at..at + len];
            let kind = (nal[0] >> 1) & 0x3f;
            
            if (16..=23).contains(&kind) {
                key = true;
            }
            annex_b.extend_from_slice(&[0, 0, 1]);
            annex_b.extend_from_slice(nal);
            at += len;
        }
        if !annex_b.is_empty() {
            out.push(Packet { stream: index, pts, dts, duration: None, key: key || random_access, data: annex_b });
        }
        return Ok(());
    }
    let starts = match stream.stream_type {
        0x1b => nal_units(payload).into_iter().filter(|n| n.kind == 9).map(|n| n.start).collect::<Vec<_>>(),
        0x01 | 0x02 => start_codes(payload, &[0x00]).into_iter().collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let mut bounds = if starts.is_empty() { vec![0] } else { starts };
    
    if bounds[0] != 0 {
        bounds[0] = 0;
    }
    bounds.push(payload.len());
    for w in bounds.windows(2) {
        let unit = &payload[w[0]..w[1]];
        if unit.is_empty() {
            continue;
        }
        let key = match stream.stream_type {
            0x1b => nal_units(unit).iter().any(|n| n.kind == 5),
            0x01 | 0x02 => picture_is_intra(unit),
            _ => random_access,
        };
        out.push(Packet { stream: index, pts, dts, duration: None, key: key || random_access, data: unit.to_vec() });
    }
    Ok(())
}

fn audio_units(index: usize, stream: &Stream, payload: &[u8], pts: Option<i64>, dts: Option<i64>, out: &mut Vec<Packet>) -> Result<()> {
    let mut at = 0usize;
    let mut time = pts;
    while at < payload.len() {
        let framed = match stream.stream_type {
            0x0f => adts_frame(&payload[at..]),
            0x03 | 0x04 => mpeg_audio_frame(&payload[at..]),
            _ => Some((payload.len() - at, 0, 0)),
        };
        
        let (len, samples, rate) = match framed {
            Some(f) => f,
            None => break,
        };
        if len == 0 || at + len > payload.len() {
            break;
        }
        sigha_guardmax::note(sigha_guardmax::MPEGTS_DURATION_RATE, u64::from(rate));
        let duration = if rate > 0 { Some((samples as u64 * 90000 / rate as u64) as u32) } else { None };
        out.push(Packet { stream: index, pts: time, dts: time.or(dts), duration, key: true, data: payload[at..at + len].to_vec() });
        if let (Some(t), Some(d)) = (time, duration) {
            time = Some(t + d as i64);
        }
        at += len;
    }
    Ok(())
}

pub struct Nal {
    pub start: usize,
    pub kind: u8,
}

pub fn nal_units(d: &[u8]) -> Vec<Nal> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < d.len() {
        if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 {
            
            let start = if i > 0 && d[i - 1] == 0 { i - 1 } else { i };
            out.push(Nal { start, kind: d[i + 3] & 0x1f });
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

fn start_codes(d: &[u8], codes: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 < d.len() {
        if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 && codes.contains(&d[i + 3]) {
            out.push(if i > 0 && d[i - 1] == 0 { i - 1 } else { i });
            i += 4;
        } else {
            i += 1;
        }
    }
    out
}

fn picture_is_intra(d: &[u8]) -> bool {
    let mut i = 0;
    while i + 6 <= d.len() {
        if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 && d[i + 3] == 0x00 {
            
            return (d[i + 5] >> 3) & 0x07 == 1;
        }
        i += 1;
    }
    false
}

pub fn adts_frame(d: &[u8]) -> Option<(usize, u32, u32)> {
    const RATES: [u32; 16] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350, 0, 0, 0];
    if d.len() < 7 || d[0] != 0xff || d[1] & 0xf0 != 0xf0 {
        return None;
    }
    let index = ((d[2] >> 2) & 0x0f) as usize;
    let rate = RATES[index];
    if rate == 0 {
        return None;
    }
    let len = (((d[3] & 0x03) as usize) << 11) | ((d[4] as usize) << 3) | ((d[5] >> 5) as usize);
    if len < 7 {
        return None;
    }
    
    Some((len, 1024, rate))
}

pub fn mpeg_audio_frame(d: &[u8]) -> Option<(usize, u32, u32)> {
    const BITRATE_V1_L1: [u32; 15] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448];
    const BITRATE_V1_L2: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
    const BITRATE_V1_L3: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const BITRATE_V2_L1: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256];
    const BITRATE_V2_L23: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const RATES: [[u32; 3]; 3] = [[44100, 48000, 32000], [22050, 24000, 16000], [11025, 12000, 8000]];
    if d.len() < 4 || d[0] != 0xff || d[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (d[1] >> 3) & 0x03; 
    let layer = (d[1] >> 1) & 0x03; 
    let bi = ((d[2] >> 4) & 0x0f) as usize;
    let si = ((d[2] >> 2) & 0x03) as usize;
    let padding = ((d[2] >> 1) & 0x01) as u32;
    if version == 1 || layer == 0 || bi == 0 || bi == 15 || si == 3 {
        return None;
    }
    let rate = RATES[if version == 3 { 0 } else if version == 2 { 1 } else { 2 }][si];
    let kbps = match (version == 3, layer) {
        (true, 3) => BITRATE_V1_L1[bi],
        (true, 2) => BITRATE_V1_L2[bi],
        (true, _) => BITRATE_V1_L3[bi],
        (false, 3) => BITRATE_V2_L1[bi],
        (false, _) => BITRATE_V2_L23[bi],
    };
    let bitrate = kbps * 1000;
    let (len, samples) = match layer {
        3 => ((12 * bitrate / rate + padding) * 4, 384),
        2 => (144 * bitrate / rate + padding, 1152),
        _ => {
            if version == 3 {
                (144 * bitrate / rate + padding, 1152)
            } else {
                (72 * bitrate / rate + padding, 576)
            }
        }
    };
    Some((len as usize, samples, rate))
}
