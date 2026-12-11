use super::AudioBuffer;
use crate::media::util::{err, Result};

fn u16le(d: &[u8], o: usize) -> u16 { u16::from_le_bytes([d[o], d[o + 1]]) }
fn u32le(d: &[u8], o: usize) -> u32 { u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) }

pub fn decode(d: &[u8]) -> Result<AudioBuffer> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" { return err("not a WAV file"); }
    let mut pos = 12;
    let (mut fmt, mut data): (Option<(u16, u16, u32, u16)>, Option<&[u8]>) = (None, None);
    while pos + 8 <= d.len() {
        let id = &d[pos..pos + 4];
        let mut sz = u32le(d, pos + 4) as usize;
        let body = pos + 8;
        if body + sz > d.len() || (id == b"data" && sz == 0xFFFF_FFFF) { sz = d.len() - body; }
        if id == b"fmt " {
            if sz < 16 { return err("short fmt chunk"); }
            let mut tag = u16le(d, body);
            let ch = u16le(d, body + 2);
            let sr = u32le(d, body + 4);
            let bits = u16le(d, body + 14);
            if tag == 0xFFFE {
                if sz < 26 { return err("short extensible fmt"); }
                tag = u16le(d, body + 24); 
            }
            fmt = Some((tag, ch, sr, bits));
        } else if id == b"data" {
            data = Some(&d[body..body + sz]);
            if fmt.is_some() { break; }
        }
        pos = body + sz + (sz & 1);
    }
    let (tag, ch, sr, bits) = fmt.ok_or_else(|| crate::media::util::MediaError("no fmt chunk".into()))?;
    let data = data.ok_or_else(|| crate::media::util::MediaError("no data chunk".into()))?;
    if tag != 1 { return err(format!("unsupported WAV format tag {tag} (only integer PCM)")); }
    if ch == 0 { return err("zero channels"); }
    let bytes = match bits { 8 => 1, 16 => 2, 24 => 3, 32 => 4, _ => return err(format!("unsupported bit depth {bits}")) };
    let n = data.len() / (bytes * ch as usize) * ch as usize; 
    let mut s = Vec::with_capacity(n);
    match bytes {
        1 => s.extend(data[..n].iter().map(|&b| b as i32 - 128)),
        2 => s.extend(data[..n * 2].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as i32)),
        3 => s.extend(data[..n * 3].as_chunks::<3>().0.iter().map(|c| (((c[0] as i32) | (c[1] as i32) << 8 | (c[2] as i32) << 16) << 8) >> 8)),
        _ => s.extend(data[..n * 4].as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c))),
    }
    super::int_block(sr, ch, bits as u8, s)
}

pub fn encode(a: &AudioBuffer) -> Result<Vec<u8>> {
    let mut cur = std::io::Cursor::new(Vec::new());
    write_to(&mut crate::media::audio::BufferSource::new(a)?, &mut cur)?;
    Ok(cur.into_inner())
}

fn container(bits: u8) -> Result<(u16, u32)> {
    Ok(match bits { 1..=8 => (8, 8 - bits as u32), 9..=16 => (16, 16 - bits as u32),
        17..=24 => (24, 24 - bits as u32), 25..=32 => (32, 32 - bits as u32), _ => return err("bad bit depth") })
}

pub fn write_to<S: crate::media::audio::Source + ?Sized, W: std::io::Write + std::io::Seek>(src: &mut S, w: &mut W) -> Result<()> {
    let f = src.format();
    let a = &f;
    let (cb, shift) = container(a.source_bits)?;
    let bytes = cb as usize / 8;
    let nch = a.channels() as usize;
    if nch == 0 { return err("zero channels"); }
    let ext = cb > 16 || a.channels() > 2;
    let fmt_len: u32 = if ext { 40 } else { 16 };
    if let Some(tf) = a.total_frames
        && tf.saturating_mul((nch * bytes) as u64) + 60 > u32::MAX as u64 { return err("data too large for plain WAV"); }
    let mut h: Vec<u8> = Vec::with_capacity(64);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&0u32.to_le_bytes()); 
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&fmt_len.to_le_bytes());
    h.extend_from_slice(&(if ext { 0xFFFEu16 } else { 1 }).to_le_bytes());
    h.extend_from_slice(&a.channels().to_le_bytes());
    h.extend_from_slice(&a.sample_rate.to_le_bytes());
    // The three numbers here all come out of the file, and their product is
    // written into a `u32`. The size check above already computes on `u64` and
    // refuses past `u32::MAX`; this does the same, and names the three numbers
    // when it refuses so the refusal says which file was wrong and how.
    let byte_rate = (a.sample_rate as u64)
        .checked_mul(a.channels() as u64)
        .and_then(|v| v.checked_mul(bytes as u64))
        .filter(|v| *v <= u32::MAX as u64);
    let Some(byte_rate) = byte_rate else {
        return err(format!(
            "byte rate {} x {} channels x {} bytes does not fit in u32",
            a.sample_rate,
            a.channels(),
            bytes
        ));
    };
    h.extend_from_slice(&(byte_rate as u32).to_le_bytes());
    h.extend_from_slice(&(a.channels() * bytes as u16).to_le_bytes());
    h.extend_from_slice(&cb.to_le_bytes());
    if ext {
        h.extend_from_slice(&22u16.to_le_bytes());
        h.extend_from_slice(&cb.to_le_bytes()); 
        let mask: u32 = match a.channels() { 1 => 4, 2 => 3, _ => 0 };
        h.extend_from_slice(&mask.to_le_bytes());
        h.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    }
    h.extend_from_slice(b"data");
    h.extend_from_slice(&0u32.to_le_bytes()); 
    w.write_all(&h).map_err(wr)?;
    let data_size_at = h.len() as u64 - 4;
    let mut samples: Vec<i32> = Vec::new();
    let mut bytes_out: Vec<u8> = Vec::new();
    let mut dlen: u64 = 0;
    loop {
        let n = src.read_block(&mut samples, 65536)?;
        if n == 0 { break; }
        
        bytes_out.clear();
        bytes_out.resize(samples.len() * bytes, 0);
        match bytes {
            1 => {
                for (i, &s) in samples.iter().enumerate() {
                    bytes_out[i] = ((((s as i64) << shift) as i32) + 128) as u8;
                }
            }
            2 => {
                for (i, &s) in samples.iter().enumerate() {
                    let v = (((s as i64) << shift) as i32 as i16).to_le_bytes();
                    bytes_out[2 * i] = v[0];
                    bytes_out[2 * i + 1] = v[1];
                }
            }
            3 => {
                for (i, &s) in samples.iter().enumerate() {
                    let v = (((s as i64) << shift) as i32).to_le_bytes();
                    bytes_out[3 * i..3 * i + 3].copy_from_slice(&v[..3]);
                }
            }
            _ => {
                for (i, &s) in samples.iter().enumerate() {
                    let v = (((s as i64) << shift) as i32).to_le_bytes();
                    bytes_out[4 * i..4 * i + 4].copy_from_slice(&v);
                }
            }
        }
        dlen += bytes_out.len() as u64;
        if dlen + 60 > u32::MAX as u64 { return err("data too large for plain WAV"); }
        w.write_all(&bytes_out).map_err(wr)?;
    }
    if dlen & 1 == 1 { w.write_all(&[0]).map_err(wr)?; }
    let end = w.stream_position().map_err(wr)?;
    let riff = 4 + 8 + fmt_len as u64 + 8 + dlen + (dlen & 1);
    w.seek(std::io::SeekFrom::Start(4)).map_err(wr)?;
    w.write_all(&(riff as u32).to_le_bytes()).map_err(wr)?;
    w.seek(std::io::SeekFrom::Start(data_size_at)).map_err(wr)?;
    w.write_all(&(dlen as u32).to_le_bytes()).map_err(wr)?;
    w.seek(std::io::SeekFrom::Start(end)).map_err(wr)?;
    Ok(())
}

fn wr(e: std::io::Error) -> crate::media::util::MediaError {
    crate::media::util::MediaError(format!("wav: write failed: {e}"))
}

pub struct WavReader<R: std::io::Read> {
    r: R,
    f: crate::media::audio::StreamFormat,
    bps: usize,
    buf: Vec<u8>,
    remaining: Option<u64>,
    done: bool,
}

fn skip<R: std::io::Read>(r: &mut R, mut n: u64) -> Result<()> {
    let mut t = [0u8; 4096];
    while n > 0 {
        let k = n.min(4096) as usize;
        r.read_exact(&mut t[..k]).map_err(|e| crate::media::util::MediaError(format!("wav: skip failed: {e}")))?;
        n -= k as u64;
    }
    Ok(())
}

impl<R: std::io::Read> WavReader<R> {
    pub fn new(mut r: R) -> Result<Self> {
        let mut hdr = [0u8; 12];
        r.read_exact(&mut hdr).map_err(|e| crate::media::util::MediaError(format!("wav: short header: {e}")))?;
        if &hdr[0..4] != b"RIFF" || &hdr[8..12] != b"WAVE" { return err("not a WAV file"); }
        let mut fmt: Option<(u16, u16, u32, u16)> = None;
        let mut data: Option<Option<u64>> = None;
        loop {
            let mut ch = [0u8; 8];
            if r.read_exact(&mut ch).is_err() { break; }
            let sz = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]);
            if &ch[0..4] == b"fmt " {
                let n = sz.min(64) as usize;
                let mut b = vec![0u8; n];
                r.read_exact(&mut b).map_err(|e| crate::media::util::MediaError(format!("wav: short fmt: {e}")))?;
                skip(&mut r, sz as u64 - n as u64)?;
                if n >= 16 {
                    let mut tag = u16::from_le_bytes([b[0], b[1]]);
                    let c = u16::from_le_bytes([b[2], b[3]]);
                    let sr = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
                    let bits = u16::from_le_bytes([b[14], b[15]]);
                    if tag == 0xFFFE && n >= 26 { tag = u16::from_le_bytes([b[24], b[25]]); }
                    fmt = Some((tag, c, sr, bits));
                }
            } else {
                if &ch[0..4] == b"data" {
                    data = Some(if sz == 0xFFFF_FFFF { None } else { Some(sz as u64) });
                    break;
                }
                skip(&mut r, sz as u64 + (sz as u64 & 1))?;
                continue;
            }
            if sz & 1 == 1 { skip(&mut r, 1)?; }
        }
        let (tag, ch, sr, bits) = fmt.ok_or_else(|| crate::media::util::MediaError("no fmt chunk".into()))?;
        let remaining = data.ok_or_else(|| crate::media::util::MediaError("no data chunk".into()))?;
        if tag != 1 { return err(format!("unsupported WAV format tag {tag} (only integer PCM)")); }
        if ch == 0 { return err("zero channels"); }
        let bps = match bits { 8 => 1, 16 => 2, 24 => 3, 32 => 4, _ => return err(format!("unsupported bit depth {bits}")) };
        Ok(WavReader {
            r,
            f: {
                let mut f = crate::media::audio::stream_int(sr, ch, bits as u8)?;
                if let Some(b) = remaining { f = f.with_total_frames(b / (bps as u64 * ch as u64)); }
                f
            },
            bps,
            buf: Vec::new(),
            remaining,
            done: false,
        })
    }
}

impl<R: std::io::Read> crate::media::audio::Source for WavReader<R> {
    fn format(&self) -> crate::media::audio::StreamFormat { self.f }
    fn read_block(&mut self, out: &mut Vec<i32>, max_frames: usize) -> Result<usize> {
        out.clear();
        if self.done { return Ok(0); }
        let nch = self.f.channels() as usize;
        let bpf = nch * self.bps;
        let mut want = max_frames * bpf;
        if let Some(rem) = self.remaining { want = want.min(rem.min(usize::MAX as u64) as usize); }
        if want == 0 { self.done = true; return Ok(0); }
        self.buf.clear();
        self.buf.resize(want, 0);
        let mut got = 0usize;
        while got < want {
            match self.r.read(&mut self.buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(crate::media::util::MediaError(format!("wav: read failed: {e}"))),
            }
        }
        if let Some(rem) = self.remaining.as_mut() { *rem = rem.saturating_sub(got as u64); }
        if got < want { self.done = true; }
        let frames = got / bpf;
        let n = frames * bpf;
        let d = &self.buf[..n];
        match self.bps {
            1 => out.extend(d.iter().map(|&b| b as i32 - 128)),
            2 => out.extend(d.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as i32)),
            3 => out.extend(d.as_chunks::<3>().0.iter().map(|c| (((c[0] as i32) | (c[1] as i32) << 8 | (c[2] as i32) << 16) << 8) >> 8)),
            _ => out.extend(d.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c))),
        }
        Ok(frames)
    }
}
