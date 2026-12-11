use crate::media::util::{err, MediaError, Result};

#[derive(Clone, Copy, Debug)]
pub struct Bx { pub ty: [u8; 4], pub start: usize, pub body: usize, pub end: usize }

fn u16be(d: &[u8], o: usize) -> Result<u16> {
    if o + 2 > d.len() { return err("mp4: read past end"); }
    Ok(u16::from_be_bytes([d[o], d[o + 1]]))
}
fn u32be(d: &[u8], o: usize) -> Result<u32> {
    if o + 4 > d.len() { return err("mp4: read past end"); }
    Ok(u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]))
}
fn u64be(d: &[u8], o: usize) -> Result<u64> {
    if o + 8 > d.len() { return err("mp4: read past end"); }
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[o..o + 8]);
    Ok(u64::from_be_bytes(b))
}

pub fn boxes(d: &[u8], start: usize, end: usize) -> Result<Vec<Bx>> {
    let mut out = Vec::new();
    let mut p = start;
    while p + 8 <= end {
        let mut sz = u32be(d, p)? as u64;
        let mut ty = [0u8; 4];
        ty.copy_from_slice(&d[p + 4..p + 8]);
        let mut hdr = 8usize;
        if sz == 1 {
            sz = u64be(d, p + 8)?;
            hdr = 16;
        } else if sz == 0 {
            sz = (end - p) as u64; 
        }
        if sz < hdr as u64 || (p as u64 + sz) > end as u64 { return err(format!("mp4: bad box size at {p} ({sz})")); }
        out.push(Bx { ty, start: p, body: p + hdr, end: p + sz as usize });
        p += sz as usize;
    }
    Ok(out)
}

pub fn child(d: &[u8], b: &Bx, ty: &[u8; 4]) -> Result<Option<Bx>> {
    Ok(boxes(d, b.body, b.end)?.into_iter().find(|x| &x.ty == ty))
}

pub fn need(d: &[u8], b: &Bx, ty: &[u8; 4]) -> Result<Bx> {
    child(d, b, ty)?.ok_or_else(|| MediaError(format!("mp4: missing {} box", String::from_utf8_lossy(ty))))
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: u32,
    pub handler: [u8; 4],
    pub timescale: u32,
    pub duration: u64,
    pub codec: [u8; 4],
    pub channels: u16,
    pub bits: u16,
    pub sample_rate: u32,
    
    pub object_type: u8,
    
    pub asc: Vec<u8>,
    
    pub packets: Vec<(u64, u32)>,
    
    pub edit_start: u64,
    
    pub edit_duration: Option<(u64, u32)>,
    
    pub stts: Vec<(u32, u32)>,
    
    pub ctts: Vec<(u32, i32)>,
    
    pub sync: Vec<u32>,
    
    pub entry_boxes: Vec<([u8; 4], usize, usize)>,
}

pub struct Sample {
    pub dts: i64,
    pub pts: i64,
    pub duration: u32,
    pub size: u32,
    pub offset: u64,
    pub key: bool,
}

impl Track {
    pub fn is_audio(&self) -> bool { &self.handler == b"soun" }
    pub fn codec_name(&self) -> String { String::from_utf8_lossy(&self.codec).to_string() }
    
    pub fn codec_label(&self) -> &'static str {
        if &self.codec == b"mp4a" {
            return match self.object_type { 0x40 | 0x66 | 0x67 | 0x68 => "aac", 0x69 | 0x6B => "mp3", 0xDD => "vorbis", 0 => "mp4a?", _ => "mp4a" };
        }
        match &self.codec { b"alac" => "alac", b"Opus" => "opus", b"fLaC" => "flac", b"ac-3" => "ac3", b"ec-3" => "eac3", _ => "other" }
    }
    pub fn seconds(&self) -> f64 { if self.timescale == 0 { 0.0 } else { self.duration as f64 / self.timescale as f64 } }
    
    pub fn samples(&self) -> Vec<Sample> {
        let total = self.packets.len();
        let mut durs: Vec<u32> = Vec::with_capacity(total);
        for &(cnt, delta) in &self.stts {
            for _ in 0..cnt { if durs.len() >= total { break; } durs.push(delta); }
        }
        let mut coffs: Vec<i64> = Vec::with_capacity(total);
        for &(cnt, off) in &self.ctts {
            for _ in 0..cnt { if coffs.len() >= total { break; } coffs.push(off as i64); }
        }
        let mut out = Vec::with_capacity(total);
        
        let shift = self.edit_start as i64;
        let mut dts: i64 = 0;
        for (i, &(offset, size)) in self.packets.iter().enumerate() {
            let duration = durs.get(i).copied().unwrap_or(0);
            let pts = dts + coffs.get(i).copied().unwrap_or(0);
            let key = self.sync.is_empty() || self.sync.binary_search(&(i as u32 + 1)).is_ok();
            out.push(Sample { dts: dts - shift, pts: pts - shift, duration, size, offset, key });
            dts += duration as i64;
        }
        out
    }
    pub fn total_bytes(&self) -> u64 { self.packets.iter().map(|p| p.1 as u64).sum() }
}

fn parse_trak(d: &[u8], trak: &Bx, movie_timescale: u32) -> Result<Track> {
    fn at(d: &[u8], i: usize) -> Result<u8> {
        match d.get(i) {
            Some(v) => Ok(*v),
            None => err("mp4: box shorter than its own header"),
        }
    }
    fn four(d: &[u8], i: usize) -> Result<[u8; 4]> {
        match d.get(i..i + 4) {
            Some(s) => Ok([s[0], s[1], s[2], s[3]]),
            None => err("mp4: box shorter than its own header"),
        }
    }
    let tkhd = need(d, trak, b"tkhd")?;
    let ver = at(d, tkhd.body)?;
    let id = if ver == 1 { u32be(d, tkhd.body + 20)? } else { u32be(d, tkhd.body + 12)? };
    let mdia = need(d, trak, b"mdia")?;
    let mdhd = need(d, &mdia, b"mdhd")?;
    let mv = at(d, mdhd.body)?;
    let (timescale, duration) = if mv == 1 { (u32be(d, mdhd.body + 20)?, u64be(d, mdhd.body + 24)?) }
        else { (u32be(d, mdhd.body + 12)?, u32be(d, mdhd.body + 16)? as u64) };
    let hdlr = need(d, &mdia, b"hdlr")?;
    let handler = four(d, hdlr.body + 8)?;
    let minf = need(d, &mdia, b"minf")?;
    let stbl = need(d, &minf, b"stbl")?;
    let stsd = need(d, &stbl, b"stsd")?;
    
    let codec = four(d, stsd.body + 12)?;
    let e = stsd.body + 8; 
    let (mut channels, mut bits, mut sample_rate) = (0u16, 0u16, 0u32);
    if e + 36 <= d.len() {
        channels = u16be(d, e + 24)?;
        bits = u16be(d, e + 26)?;
        sample_rate = u32be(d, e + 32)? >> 16; 
    }
    
    let entry_size = if e + 4 <= d.len() { u32be(d, e)? as usize } else { 0 };
    let boxes = if entry_size >= 8 { entry_boxes(d, e + 16, e + entry_size) } else { Vec::new() };
    
    let stsz = need(d, &stbl, b"stsz")?;
    let fixed = u32be(d, stsz.body + 4)?;
    let count = u32be(d, stsz.body + 8)? as usize;
    let base = stsz.body + 12;
    if base > stsz.end { return err("mp4: stsz shorter than its own header"); }
    if fixed == 0 {
        if count > (stsz.end - base) / 4 { return err("mp4: stsz shorter than its sample count"); }
    } else if count > d.len() {
        return err("mp4: stsz declares more samples than the file has bytes");
    }
    let mut sizes: Vec<u32> = Vec::with_capacity(count);
    if fixed == 0 {
        for i in 0..count { sizes.push(u32be(d, base + i * 4)?); }
    } else {
        sizes.resize(count, fixed);
    }
    
    let (offsets, wide) = match child(d, &stbl, b"stco")? {
        Some(b) => (b, false),
        None => (need(d, &stbl, b"co64")?, true),
    };
    let nchunks = u32be(d, offsets.body + 4)? as usize;
    // The count is a number in the file, and the entries it promises are the
    // only thing that can follow it. Refusing a count the file has no room for
    // here costs nothing - the read below would refuse the same file one entry
    // later - and keeps the Vec from being sized by a number nothing checked.
    let entry = if wide { 8 } else { 4 };
    let base = offsets.body + 8;
    if nchunks > d.len().saturating_sub(base) / entry {
        return err("mp4: stco declares more chunks than the file has room for");
    }
    let mut chunk_off: Vec<u64> = Vec::with_capacity(nchunks);
    for i in 0..nchunks {
        let o = base + i * entry;
        chunk_off.push(if wide { u64be(d, o)? } else { u32be(d, o)? as u64 });
    }
    
    let stsc = need(d, &stbl, b"stsc")?;
    let nent = u32be(d, stsc.body + 4)? as usize;
    let base = stsc.body + 8;
    if nent > d.len().saturating_sub(base) / 12 {
        return err("mp4: stsc declares more entries than the file has room for");
    }
    let mut sc: Vec<(u32, u32)> = Vec::with_capacity(nent);
    for i in 0..nent {
        let o = base + i * 12;
        sc.push((u32be(d, o)?, u32be(d, o + 4)?));
    }
    
    let mut packets: Vec<(u64, u32)> = Vec::with_capacity(count);
    let mut si = 0usize;
    let mut ei = 0usize;
    for (ci, &base) in chunk_off.iter().enumerate() {
        let chunk_no = ci as u32 + 1;
        while ei + 1 < sc.len() && sc[ei + 1].0 <= chunk_no { ei += 1; }
        let spc = if sc.is_empty() { 0 } else { sc[ei].1 };
        let mut off = base;
        for _ in 0..spc {
            if si >= sizes.len() { break; }
            let sz = sizes[si];
            packets.push((off, sz));
            off += sz as u64;
            si += 1;
        }
    }
    let (object_type, asc) = esds(d, e).unwrap_or((0, Vec::new()));
    
    let mut edit_start = 0u64;
    let mut edit_duration = None;
    if let Some(edts) = child(d, trak, b"edts")?
        && let Some(elst) = child(d, &edts, b"elst")? {
            let ver = d[elst.body];
            let n = u32be(d, elst.body + 4)? as usize;
            let mut p = elst.body + 8;
            for _ in 0..n {
                let (duration, mt) = if ver == 1 {
                    let duration = u64be(d, p)?;
                    let mt = u64be(d, p + 8)? as i64;
                    p += 20;
                    (duration, mt)
                } else {
                    let duration = u32be(d, p)? as u64;
                    let mt = u32be(d, p + 4)? as i32 as i64;
                    p += 12;
                    (duration, mt)
                };
                if mt >= 0 {
                    edit_start = mt as u64;
                    edit_duration = Some((duration, movie_timescale));
                    break;
                }
            }
        }
    
    let mut stts: Vec<(u32, u32)> = Vec::new();
    if let Some(b) = child(d, &stbl, b"stts")? {
        let n = u32be(d, b.body + 4)? as usize;
        if b.body + 8 + n * 8 > b.end { return err("mp4: stts shorter than its entry count"); }
        for i in 0..n {
            let o = b.body + 8 + i * 8;
            stts.push((u32be(d, o)?, u32be(d, o + 4)?));
        }
    }
    let mut ctts: Vec<(u32, i32)> = Vec::new();
    if let Some(b) = child(d, &stbl, b"ctts")? {
        let n = u32be(d, b.body + 4)? as usize;
        if b.body + 8 + n * 8 > b.end { return err("mp4: ctts shorter than its entry count"); }
        for i in 0..n {
            let o = b.body + 8 + i * 8;
            
            ctts.push((u32be(d, o)?, u32be(d, o + 4)? as i32));
        }
    }
    let mut sync: Vec<u32> = Vec::new();
    if let Some(b) = child(d, &stbl, b"stss")? {
        let n = u32be(d, b.body + 4)? as usize;
        if b.body + 8 + n * 4 > b.end { return err("mp4: stss shorter than its entry count"); }
        for i in 0..n { sync.push(u32be(d, b.body + 8 + i * 4)?); }
    }
    Ok(Track { id, handler, timescale, duration, codec, channels, bits, sample_rate, object_type, asc, packets, edit_start, edit_duration, stts, ctts, sync, entry_boxes: boxes })
}

pub fn tracks(d: &[u8]) -> Result<Vec<Track>> {
    let top = boxes(d, 0, d.len())?;
    let moov = top.iter().find(|b| &b.ty == b"moov").ok_or_else(|| MediaError("ISO base media: no moov box, so the file has no movie header".into()))?;
    let mvhd = need(d, moov, b"mvhd")?;
    let movie_timescale = if d[mvhd.body] == 1 {
        u32be(d, mvhd.body + 20)?
    } else {
        u32be(d, mvhd.body + 12)?
    };
    let mut out = Vec::new();
    for b in boxes(d, moov.body, moov.end)? {
        if &b.ty == b"trak" { out.push(parse_trak(d, &b, movie_timescale)?); }
    }
    Ok(out)
}

pub fn audio_tracks(d: &[u8]) -> Result<Vec<Track>> {
    Ok(tracks(d)?.into_iter().filter(|t| t.is_audio()).collect())
}

pub fn extract(d: &[u8], t: &Track) -> Result<Vec<u8>> {
    // The samples are slices of this file, so their sizes cannot add up to more
    // than it holds. Sizing the Vec from the sum before saying so let a sample
    // table ask for petabytes and abort the process inside `with_capacity`
    // instead of returning the refusal the loop below was about to make.
    let total = t.total_bytes();
    if total > d.len() as u64 {
        return err(format!(
            "mp4: the sample table asks for {total} bytes of samples, more than the file's {}",
            d.len()
        ));
    }
    let mut out = Vec::with_capacity(total as usize);
    for &(off, sz) in &t.packets {
        let a = off as usize;
        let b = a + sz as usize;
        if b > d.len() { return err(format!("mp4: sample at {a}+{sz} runs past the end of the file")); }
        out.extend_from_slice(&d[a..b]);
    }
    Ok(out)
}

fn entry_boxes(d: &[u8], from: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let end = end.min(d.len());
    let mut out = Vec::new();
    let mut p = from;
    while p + 8 <= end {
        let sz = u32be(d, p).unwrap_or(0) as usize;
        if sz < 8 || p + sz > end {
            p += 1;
            continue;
        }
        let ty: [u8; 4] = [d[p + 4], d[p + 5], d[p + 6], d[p + 7]];
        if ty.iter().all(|c| c.is_ascii_alphanumeric() || *c == b' ') {
            out.push((ty, p + 8, sz - 8));
            p += sz;
        } else {
            p += 1;
        }
    }
    out
}

pub fn is_mp4(d: &[u8]) -> bool {
    d.len() >= 12 && &d[4..8] == b"ftyp"
}

pub fn esds(d: &[u8], entry: usize) -> Result<(u8, Vec<u8>)> {
    
    let lim = (entry + 300).min(d.len());
    let mut esds_at = None;
    let mut p = entry + 16;
    while p + 4 <= lim {
        if &d[p..p + 4] == b"esds" && p >= 4 { esds_at = Some(p - 4); break; }
        p += 1;
    }
    let at = esds_at.ok_or_else(|| MediaError("mp4: no esds box".into()))?;
    let mut q = at + 12; 
    let end = (at + u32be(d, at)? as usize).min(d.len());
    
    let (tag, b, e) = descriptor(d, q, end)?;
    if tag != 0x03 { return err("mp4: esds does not start with an ES_Descriptor"); }
    q = b + 3; 
    let flags = d[b + 2];
    if flags & 0x80 != 0 { q += 2; }
    if flags & 0x40 != 0 { if q >= e { return err("mp4: bad ES_Descriptor"); } q += 1 + d[q] as usize; }
    if flags & 0x20 != 0 { q += 2; }
    
    let (tag, b2, e2) = descriptor(d, q, e)?;
    if tag != 0x04 { return err("mp4: no DecoderConfigDescriptor"); }
    let oti = d[b2];
    let mut r = b2 + 13; 
    if r >= e2 { return Ok((oti, Vec::new())); }
    
    let (tag, b3, e3) = descriptor(d, r, e2)?;
    if tag == 0x05 { return Ok((oti, d[b3..e3].to_vec())); }
    r = e3;
    let _ = r;
    Ok((oti, Vec::new()))
}

fn descriptor(d: &[u8], mut p: usize, end: usize) -> Result<(u8, usize, usize)> {
    if p >= end { return err("mp4: descriptor past end"); }
    let tag = d[p];
    p += 1;
    let mut len = 0usize;
    for _ in 0..4 {
        if p >= end { return err("mp4: truncated descriptor length"); }
        let b = d[p];
        p += 1;
        len = (len << 7) | (b & 0x7f) as usize;
        if b & 0x80 == 0 { break; }
    }
    if p + len > end { return err("mp4: descriptor overruns its parent"); }
    Ok((tag, p, p + len))
}

#[derive(Clone, Copy, Debug)]
pub struct AacConfig { pub object_type: u8, pub freq_index: u8, pub channels: u8 }

pub fn aac_config(asc: &[u8]) -> Result<AacConfig> {
    if asc.len() < 2 { return err("mp4: AudioSpecificConfig shorter than 2 bytes"); }
    let ot = asc[0] >> 3;
    let fi = ((asc[0] & 0x07) << 1) | (asc[1] >> 7);
    let ch = (asc[1] >> 3) & 0x0f;
    Ok(AacConfig { object_type: ot, freq_index: fi, channels: ch })
}

pub fn adts_wrap(frames: &[u8], offs: &[(u64, u32)], cfg: AacConfig) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(frames.len() + offs.len() * 7);
    for (i, &(_, sz)) in offs.iter().enumerate() {
        let start = offs[..i].iter().map(|p| p.1 as usize).sum::<usize>();
        let len = sz as usize + 7;
        if len >= 1 << 13 { return err("mp4: AAC frame too large for ADTS"); }
        let profile = cfg.object_type.saturating_sub(1) & 0x03;
        out.push(0xFF);
        out.push(0xF1);
        out.push((profile << 6) | ((cfg.freq_index & 0x0f) << 2) | ((cfg.channels >> 2) & 0x01));
        out.push(((cfg.channels & 0x03) << 6) | ((len >> 11) & 0x03) as u8);
        out.push(((len >> 3) & 0xff) as u8);
        out.push((((len & 0x07) << 5) | 0x1f) as u8);
        out.push(0xFC);
        out.extend_from_slice(&frames[start..start + sz as usize]);
    }
    Ok(out)
}

#[cfg(test)]
mod short_box_tests {
    use super::tracks;

    /// The writer's base-128 length against the reader's inverse, through both
    /// real functions. The boundary lengths are here on purpose: `0x7f` is the
    /// last one that fits a single byte, `0x80` the first that needs four, and
    /// `0x0fff_ffff` the largest that four seven-bit digits can carry.
    #[test]
    fn the_descriptor_length_the_writer_emits_is_the_one_the_reader_gets_back() {
        for len in [0usize, 1, 0x7e, 0x7f, 0x80, 0x81, 0x3fff, 0x4000, 0x1f_ffff, 0x0fff_ffff] {
            let mut bytes = vec![0x03u8];
            crate::enc::mp4_write::push_desc_len(&mut bytes, len);
            let (tag, body, end) =
                super::descriptor(&bytes, 0, bytes.len() + len).expect("the descriptor reads back");
            assert_eq!(tag, 0x03);
            assert_eq!(end - body, len, "len {len:#x} came back as {:#x}", end - body);
        }
    }

    fn bx(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + body.len());
        v.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
        v.extend_from_slice(ty);
        v.extend_from_slice(body);
        v
    }

    fn mvhd() -> Vec<u8> {
        let mut b = vec![0u8; 20];
        b[12..16].copy_from_slice(&1000u32.to_be_bytes());
        bx(b"mvhd", &b)
    }

    fn mdhd() -> Vec<u8> {
        let mut b = vec![0u8; 24];
        b[12..16].copy_from_slice(&44100u32.to_be_bytes());
        b[16..20].copy_from_slice(&44100u32.to_be_bytes());
        bx(b"mdhd", &b)
    }

    fn hdlr() -> Vec<u8> {
        let mut b = vec![0u8; 20];
        b[8..12].copy_from_slice(b"soun");
        bx(b"hdlr", &b)
    }

    fn stsd() -> Vec<u8> {
        let mut entry = vec![0u8; 36];
        entry[0..4].copy_from_slice(&36u32.to_be_bytes());
        entry[4..8].copy_from_slice(b"mp4a");
        entry[24..26].copy_from_slice(&2u16.to_be_bytes());
        entry[26..28].copy_from_slice(&16u16.to_be_bytes());
        entry[32..36].copy_from_slice(&(44100u32 << 16).to_be_bytes());
        let mut b = vec![0u8; 8];
        b[4..8].copy_from_slice(&1u32.to_be_bytes());
        b.extend_from_slice(&entry);
        bx(b"stsd", &b)
    }

    fn stsz(fixed: u32, count: u32) -> Vec<u8> {
        let mut b = vec![0u8; 12];
        b[4..8].copy_from_slice(&fixed.to_be_bytes());
        b[8..12].copy_from_slice(&count.to_be_bytes());
        bx(b"stsz", &b)
    }

    fn stbl(sz: Vec<u8>) -> Vec<u8> {
        let mut off = vec![0u8; 8];
        off[4..8].copy_from_slice(&1u32.to_be_bytes());
        let mut sc = vec![0u8; 8];
        sc[4..8].copy_from_slice(&1u32.to_be_bytes());
        sc.extend_from_slice(&1u32.to_be_bytes());
        sc.extend_from_slice(&1u32.to_be_bytes());
        sc.extend_from_slice(&1u32.to_be_bytes());
        let mut body = stsd();
        body.extend_from_slice(&sz);
        body.extend_from_slice(&bx(b"stco", &off));
        body.extend_from_slice(&bx(b"stsc", &sc));
        bx(b"stbl", &body)
    }

    fn file(trak_children: &[Vec<u8>]) -> Vec<u8> {
        let mut trak = Vec::new();
        for c in trak_children {
            trak.extend_from_slice(c);
        }
        let mut moov = mvhd();
        moov.extend_from_slice(&bx(b"trak", &trak));
        let mut out = bx(b"ftyp", b"isomisomiso2mp41");
        out.extend_from_slice(&bx(b"moov", &moov));
        out
    }

    fn tkhd() -> Vec<u8> {
        let mut b = vec![0u8; 24];
        b[12..16].copy_from_slice(&1u32.to_be_bytes());
        bx(b"tkhd", &b)
    }

    fn mdia(children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::new();
        for c in children {
            b.extend_from_slice(c);
        }
        bx(b"mdia", &b)
    }

    /// A trak whose tkhd is the last box and has no body used to index past the
    /// end of the file and panic. A cut file is not a broken file, and a broken
    /// one gets a refusal, never a panic.
    #[test]
    fn a_tkhd_with_no_body_is_refused_not_panicked() {
        let d = file(&[mdia(&[mdhd(), hdlr(), bx(b"minf", &stbl(stsz(0, 1)))]), bx(b"tkhd", &[])]);
        let r = tracks(&d);
        assert!(r.is_err(), "a tkhd with no body must be refused");
    }

    /// A 304-byte file that declares a hundred million fixed-size samples used to
    /// allocate and fill about 392 MB and then return a working track.
    #[test]
    fn a_sample_count_larger_than_the_file_is_refused_without_allocating() {
        let d = file(&[tkhd(), mdia(&[mdhd(), hdlr(), bx(b"minf", &stbl(stsz(1, 100_000_000)))])]);
        let r = tracks(&d);
        assert!(r.is_err(), "a count of 100 million in a 304-byte file must be refused");
    }
}


// ---------------------------------------------------------------------------
// Fragments.
//
// A fragmented file keeps its sample table in the file itself: each `moof`
// carries a `traf` per track with a header and a run of sample entries. The
// whole-file reader above cannot see those samples, so it reports a track with
// no packets, and this reader is what turns a fragment into the same `Sample`
// list the whole-file path already produces.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Tfhd {
    track_id: u32,
    base: Option<u64>,
    def_dur: Option<u32>,
    def_size: Option<u32>,
    def_flags: Option<u32>,
}

fn parse_tfhd(d: &[u8], b: &Bx) -> Result<Tfhd> {
    let flags = u32be(d, b.body)? & 0x00ff_ffff;
    let mut p = b.body + 4;
    let mut t = Tfhd { track_id: u32be(d, p)?, ..Tfhd::default() };
    p += 4;
    if flags & 0x1 != 0 {
        t.base = Some(u64be(d, p)?);
        p += 8;
    }
    if flags & 0x2 != 0 {
        p += 4;
    }
    if flags & 0x8 != 0 {
        t.def_dur = Some(u32be(d, p)?);
        p += 4;
    }
    if flags & 0x10 != 0 {
        t.def_size = Some(u32be(d, p)?);
        p += 4;
    }
    if flags & 0x20 != 0 {
        t.def_flags = Some(u32be(d, p)?);
    }
    Ok(t)
}

/// One run of samples, with the offsets still to be filled in.
fn parse_trun(d: &[u8], b: &Bx, t: &Tfhd) -> Result<(Option<i32>, Vec<Sample>, bool)> {
    let flags = u32be(d, b.body)? & 0x00ff_ffff;
    let count = u32be(d, b.body + 4)? as usize;
    sigha_guardmax::note(sigha_guardmax::MP4_TRUN_SAMPLES, count as u64);
    if count > 5_000_000 {
        return err(format!("mp4: a fragment declares {count} samples"));
    }
    let mut p = b.body + 8;
    let data_offset = if flags & 0x1 != 0 {
        let v = u32be(d, p)? as i32;
        p += 4;
        Some(v)
    } else {
        None
    };
    let first_flags = if flags & 0x4 != 0 {
        let v = u32be(d, p)?;
        p += 4;
        Some(v)
    } else {
        None
    };
    let mut any_flags = first_flags.is_some() || t.def_flags.is_some() || flags & 0x400 != 0;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let dur = if flags & 0x100 != 0 {
            let v = u32be(d, p)?;
            p += 4;
            v
        } else {
            t.def_dur.unwrap_or(0)
        };
        let size = if flags & 0x200 != 0 {
            let v = u32be(d, p)?;
            p += 4;
            v
        } else {
            t.def_size.unwrap_or(0)
        };
        let fl = if flags & 0x400 != 0 {
            let v = u32be(d, p)?;
            p += 4;
            v
        } else if i == 0 {
            first_flags.or(t.def_flags).unwrap_or(0)
        } else {
            t.def_flags.unwrap_or(0)
        };
        let cts = if flags & 0x800 != 0 {
            let v = u32be(d, p)? as i32;
            p += 4;
            v
        } else {
            0
        };
        if size == 0 {
            return err(format!("mp4: sample {i} of a fragment declares no size"));
        }
        // Bit 16 is `sample_is_non_sync_sample`: the flag says what is NOT a
        // keyframe, which is why the test is inverted here.
        let key = fl & 0x0001_0000 == 0;
        out.push(Sample { dts: 0, pts: cts as i64, duration: dur, size, offset: 0, key });
        any_flags |= flags & 0x400 != 0;
    }
    Ok((data_offset, out, any_flags))
}

/// The tracks of a fragmented file, with the samples the fragments declare.
///
/// Sample offsets are absolute file offsets, so a track from here can be read
/// with `extract` exactly like a track from a whole-file layout.
pub fn fragmented(d: &[u8]) -> Result<Vec<Track>> {
    let mut tracks = tracks(d)?;
    let top = boxes(d, 0, d.len())?;
    let mut next: std::collections::HashMap<u32, i64> = std::collections::HashMap::new();
    let mut durs: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    let mut saw_flags: std::collections::HashMap<u32, bool> = std::collections::HashMap::new();
    let mut moofs = 0usize;

    for b in &top {
        if &b.ty != b"moof" {
            continue;
        }
        moofs += 1;
        for traf in boxes(d, b.body, b.end)? {
            if &traf.ty != b"traf" {
                continue;
            }
            let kids = boxes(d, traf.body, traf.end)?;
            let Some(tfhd) = kids.iter().find(|x| &x.ty == b"tfhd") else { continue };
            let t = parse_tfhd(d, tfhd)?;
            let Some(trun) = kids.iter().find(|x| &x.ty == b"trun") else { continue };
            let (data_offset, samples, any_flags) = parse_trun(d, trun, &t)?;
            if samples.is_empty() {
                continue;
            }
            let base = t.base.unwrap_or(b.start as u64) as i64;
            let mut at = match data_offset {
                Some(o) => base + o as i64,
                None => *next.get(&t.track_id).unwrap_or(&base),
            };
            saw_flags.entry(t.track_id).or_insert(false);
            if any_flags {
                saw_flags.insert(t.track_id, true);
            }
            let Some(track) = tracks.iter_mut().find(|x| x.id == t.track_id) else {
                // A fragment for a track the header does not describe: skip it
                // rather than attach samples to the wrong track.
                continue;
            };
            for (i, s) in samples.into_iter().enumerate() {
                if at < 0 {
                    return err("mp4: a fragment places a sample before the start of the file");
                }
                track.packets.push((at as u64, s.size));
                // A run whose flags say nothing at all would mark every sample
                // a keyframe. The format requires a fragment to open on a
                // keyframe, so the first sample of a run is the honest guess
                // when there is no flag to read.
                let key = if any_flags || i == 0 { s.key } else { false };
                if key {
                    track.sync.push(track.packets.len() as u32);
                }
                durs.entry(t.track_id).or_default().push(s.duration);
                at += s.size as i64;
            }
            next.insert(t.track_id, at);
        }
    }
    if moofs == 0 {
        return err("mp4: this file carries no fragments");
    }
    for t in tracks.iter_mut() {
        // Run-length encode the durations the fragments declared, so the same
        // `samples()` the whole-file path uses gives the same answers.
        let Some(list) = durs.remove(&t.id) else { continue };
        let mut stts: Vec<(u32, u32)> = Vec::new();
        for d in list {
            match stts.last_mut() {
                Some((n, v)) if *v == d => *n += 1,
                _ => stts.push((1, d)),
            }
        }
        t.stts = stts;
    }
    Ok(tracks)
}

/// Seconds covered by a track's sample durations, when the header declares none.
pub fn samples_seconds(t: &Track) -> f64 {
    if t.timescale == 0 {
        return 0.0;
    }
    let total: u64 = t.stts.iter().map(|(n, d)| *n as u64 * *d as u64).sum();
    total as f64 / t.timescale as f64
}
