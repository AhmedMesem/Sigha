use crate::media::util::{err, Result};
use super::aac_tables;

pub const SAMPLE_RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

#[derive(Clone, Copy, Debug)]
pub struct AdtsFrame {
    
    pub object_type: u8,
    pub sample_rate: u32,
    pub channels: u8,
    pub header_len: usize,
    
    pub start: usize,
    pub end: usize,
    
    pub blocks: u8,
}

impl AdtsFrame {
    pub fn payload_len(&self) -> usize { self.end - self.start }
}

pub fn adts_frame(d: &[u8], p: usize) -> Result<(AdtsFrame, usize)> {
    if p + 7 > d.len() { return err("aac: truncated ADTS header"); }
    if d[p] != 0xFF || (d[p + 1] & 0xF0) != 0xF0 { return err(format!("aac: no ADTS sync at byte {p}")); }
    let layer = (d[p + 1] >> 1) & 0x03;
    if layer != 0 { return err("aac: ADTS layer is not 0"); }
    let prot_absent = d[p + 1] & 0x01;
    let object_type = (d[p + 2] >> 6) + 1;
    let freq_index = ((d[p + 2] >> 2) & 0x0f) as usize;
    let channels = (((d[p + 2] & 0x01) << 2) | (d[p + 3] >> 6)) as u8;
    let len = (((d[p + 3] & 0x03) as usize) << 11) | ((d[p + 4] as usize) << 3) | ((d[p + 5] as usize) >> 5);
    let blocks = (d[p + 6] & 0x03) + 1;
    let header_len = if prot_absent == 1 { 7 } else { 9 };
    if freq_index >= SAMPLE_RATES.len() { return err(format!("aac: reserved sampling frequency index {freq_index}")); }
    if len < header_len || p + len > d.len() { return err(format!("aac: ADTS frame at {p} overruns the data")); }
    Ok((AdtsFrame { object_type, sample_rate: SAMPLE_RATES[freq_index], channels, header_len, start: p + header_len, end: p + len, blocks },
        p + len))
}

/// The two-byte AudioSpecificConfig an MP4 sample description carries, built
/// from the same object type, sampling frequency and channel configuration the
/// ADTS headers use, so a track muxed from our own encoder declares what the
/// frames actually are.
pub fn audio_specific_config(sample_rate: u32, channels: u8) -> Result<Vec<u8>> {
    let freq_index = SAMPLE_RATES
        .iter()
        .position(|&r| r == sample_rate)
        .ok_or_else(|| {
            crate::media::util::MediaError(format!(
                "aac: {sample_rate} Hz has no sampling frequency index"
            ))
        })?
        as u8;
    if channels == 0 || channels > 7 {
        return err(format!("aac: {channels} channels has no channel configuration"));
    }
    Ok(vec![
        (2u8 << 3) | (freq_index >> 1),
        ((freq_index & 1) << 7) | (channels << 3),
    ])
}

pub fn adts_frames(d: &[u8]) -> Result<Vec<AdtsFrame>> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 7 <= d.len() {
        
        if d[p] == 0 && d[p..].iter().all(|&b| b == 0) { break; }
        let (f, next) = adts_frame(d, p)?;
        out.push(f);
        p = next;
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct AdtsInfo {
    pub object_type: u8,
    pub sample_rate: u32,
    pub channels: u8,
    pub frames: usize,
    pub samples_per_channel: u64,
}

pub fn adts_info(d: &[u8]) -> Result<AdtsInfo> {
    let fs = adts_frames(d)?;
    let f0 = fs.first().ok_or_else(|| crate::media::util::MediaError("aac: no frames".into()))?;
    Ok(AdtsInfo {
        object_type: f0.object_type, sample_rate: f0.sample_rate, channels: f0.channels,
        frames: fs.len(),
        samples_per_channel: fs.iter().map(|f| 1024 * f.blocks as u64).sum(),
    })
}

pub fn is_adts(d: &[u8]) -> bool { d.len() >= 2 && d[0] == 0xFF && (d[1] & 0xF6) == 0xF0 }

pub struct Bits<'a> { pub d: &'a [u8], pub pos: usize }

impl<'a> Bits<'a> {
    pub fn new(d: &'a [u8]) -> Self { Bits { d, pos: 0 } }
    pub fn left(&self) -> usize { self.d.len() * 8 - self.pos }
    
    #[inline]
    pub(super) fn peek32(&self) -> u32 {
        let byte = self.pos >> 3;
        let sh = (self.pos & 7) as u32;
        let mut v = 0u64;
        if byte + 5 <= self.d.len() {
            v = u64::from_be_bytes([self.d[byte], self.d[byte + 1], self.d[byte + 2], self.d[byte + 3], self.d[byte + 4], 0, 0, 0]) >> 24;
            
        } else {
            for k in 0..5 { v = (v << 8) | *self.d.get(byte + k).unwrap_or(&0) as u64; }
        }
        ((v << sh) >> 8) as u32
    }
    #[inline]
    pub fn read(&mut self, n: u32) -> Result<u32> {
        if n == 0 { return Ok(0); }
        if self.pos + n as usize > self.d.len() * 8 { return err("aac: read past the end of the frame"); }
        let v = self.peek32() >> (32 - n);
        self.pos += n as usize;
        Ok(v)
    }
    #[inline]
    pub(super) fn bit(&mut self) -> Result<u32> { self.read(1) }
}

pub(super) struct BookIdx { pub(super) by_len: Vec<Vec<(u32, usize)>>, pub(super) max_len: u32, lut: Vec<u32>, lut_bits: u32 }

pub(super) fn book_index<C: Copy + Into<u32>>(t: &[(u8, C)]) -> BookIdx {
    let max_len = t.iter().map(|e| e.0 as u32).max().unwrap_or(0);
    let mut by_len = vec![Vec::new(); max_len as usize + 1];
    for (i, &(l, c)) in t.iter().enumerate() { by_len[l as usize].push((c.into(), i)); }
    
    let lut_bits = max_len.min(11);
    let mut lut = vec![0u32; 1 << lut_bits];
    for (i, &(l, c)) in t.iter().enumerate() {
        let (l, c) = (l as u32, c.into());
        if l <= lut_bits {
            let base = (c << (lut_bits - l)) as usize;
            for k in 0..(1usize << (lut_bits - l)) { lut[base + k] = (l << 16) | i as u32; }
        }
    }
    BookIdx { by_len, max_len, lut, lut_bits }
}

#[inline]
fn lookup(b: &mut Bits, idx: &BookIdx) -> Result<usize> {
    let e = idx.lut[(b.peek32() >> (32 - idx.lut_bits)) as usize];
    if e != 0 {
        let l = (e >> 16) as usize;
        if b.pos + l > b.d.len() * 8 { return err("aac: read past the end of the frame"); }
        b.pos += l;
        return Ok((e & 0xFFFF) as usize);
    }
    
    let mut code = 0u32;
    let mut len = 0u32;
    while len < idx.max_len {
        code = (code << 1) | b.bit()?;
        len += 1;
        if len <= idx.lut_bits { continue; }
        for &(c, i) in &idx.by_len[len as usize] { if c == code { return Ok(i); } }
    }
    err(format!("aac: no codeword after {} bits", idx.max_len))
}

pub(super) fn huff(b: &mut Bits, _t: &[(u8, u16)], idx: &BookIdx) -> Result<usize> { lookup(b, idx) }
pub(super) fn huff_sf(b: &mut Bits, idx: &BookIdx) -> Result<usize> { lookup(b, idx) }

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct IcsInfo {
    pub(super) window_seq: u8,
    pub(super) window_shape: u8,
    pub(super) max_sfb: usize,
    pub(super) num_windows: usize,
    pub(super) num_groups: usize,
    pub(super) group_len: [usize; 8],
}

pub(super) const ONLY_LONG: u8 = 0;
pub(super) const LONG_START: u8 = 1;
pub(super) const EIGHT_SHORT: u8 = 2;
pub(super) const LONG_STOP: u8 = 3;

pub(super) fn ics_info(b: &mut Bits, fs_index: usize) -> Result<IcsInfo> {
    if b.read(1)? != 0 { return err("aac: ics_reserved_bit set"); }
    let window_seq = b.read(2)? as u8;
    let window_shape = b.read(1)? as u8;
    let mut info = IcsInfo { window_seq, window_shape, ..Default::default() };
    if window_seq == EIGHT_SHORT {
        info.max_sfb = b.read(4)? as usize;
        info.num_windows = 8;
        let grouping = b.read(7)?;
        let mut g = 0usize;
        info.group_len[0] = 1;
        info.num_groups = 1;
        let mut i = 0;
        while i < 7 {
            if (grouping >> (6 - i)) & 1 == 1 { info.group_len[g] += 1; }
            else { g += 1; info.group_len[g] = 1; info.num_groups += 1; }
            i += 1;
        }
    } else {
        info.max_sfb = b.read(6)? as usize;
        info.num_windows = 1;
        info.num_groups = 1;
        info.group_len[0] = 1;
        if b.read(1)? != 0 { return err("aac: predictor_data_present in an LC stream"); }
    }
    if fs_index >= aac_tables::NUM_SWB_LONG.len() { return err("aac: sample rate index out of range"); }
    let num_swb = if window_seq == EIGHT_SHORT { aac_tables::NUM_SWB_SHORT[fs_index] } else { aac_tables::NUM_SWB_LONG[fs_index] };
    if info.max_sfb > num_swb { return err(format!("aac: max_sfb {} exceeds {} bands", info.max_sfb, num_swb)); }
    Ok(info)
}

fn ics_stream(b: &mut Bits, info: &IcsInfo, fs_index: usize, have_ics: bool,
              books: &[BookIdx], sf_book: &BookIdx) -> Result<usize> {
    let tr = std::env::var_os("AAC_TRACE").is_some();
    let _global_gain = b.read(8)?;
    let info = if have_ics { *info } else { ics_info(b, fs_index)? };
    let short = info.window_seq == EIGHT_SHORT;
    let num_swb = if short { aac_tables::NUM_SWB_SHORT[fs_index] } else { aac_tables::NUM_SWB_LONG[fs_index] };
    let row: &[u16] = if short { aac_tables::SWB_SHORT[fs_index] } else { aac_tables::SWB_LONG[fs_index] };
    if tr { eprintln!("    ics: gg={} ws={} shape={} max_sfb={} ngroups={} glen={:?} num_swb={} have_ics={}",
        _global_gain, info.window_seq, info.window_shape, info.max_sfb, info.num_groups,
        &info.group_len[..info.num_groups], num_swb, have_ics); }

    let (len_bits, esc_val) = if short { (3u32, 7usize) } else { (5u32, 31usize) };
    let mut cb = vec![0u8; info.num_groups * num_swb];
    for g in 0..info.num_groups {
        let mut k = 0usize;
        while k < info.max_sfb {
            let codebook = b.read(4)? as u8;
            let mut len = 0usize;
            loop {
                let inc = b.read(len_bits)? as usize;
                len += inc;
                if inc != esc_val { break; }
            }
            if codebook == 12 { return err(format!("aac: reserved codebook 12 (bit {})", b.pos)); }
            if len == 0 || k + len > info.max_sfb { return err("aac: section runs past max_sfb"); }
            for i in 0..len { cb[g * num_swb + k + i] = codebook; }
            if tr { eprintln!("      sect g={} k={} cb={} len={} bit={}", g, k, codebook, len, b.pos); }
            k += len;
        }
    }

    let mut noise_pcm = true;
    for g in 0..info.num_groups {
        for sfb in 0..info.max_sfb {
            let codebook = cb[g * num_swb + sfb];
            if codebook == 0 { continue; }
            if codebook == 13 && noise_pcm { noise_pcm = false; let _ = b.read(9)?; continue; }
            let _sfv = huff_sf(b, sf_book)?; if tr { eprintln!("      sf g={} sfb={} cb={} v={} bit={}", g, sfb, codebook, _sfv as i32 - 60, b.pos); }
        }
    }

    if b.read(1)? == 1 {
        let number_pulse = b.read(2)? as usize + 1;
        let _pulse_start_sfb = b.read(6)?;
        for _ in 0..number_pulse { let _off = b.read(5)?; let _amp = b.read(4)?; }
    }
    
    if b.read(1)? == 1 {
        for _w in 0..info.num_windows {
            let n_filt = b.read(if short { 1 } else { 2 })? as usize;
            if n_filt == 0 { continue; }
            let coef_res = b.read(1)?;
            for _f in 0..n_filt {
                let _length = b.read(if short { 4 } else { 6 })?;
                let order = b.read(if short { 3 } else { 5 })? as usize;
                if order == 0 { continue; }
                let _direction = b.read(1)?;
                let coef_compress = b.read(1)?;
                let wbits = 3 + coef_res - coef_compress;
                for _i in 0..order { let _c = b.read(wbits)?; }
            }
        }
    }
    
    if b.read(1)? == 1 { return err("aac: gain control data in an LC stream"); }

    if tr { eprintln!("    ics: spectral start bit {} (left {})", b.pos, b.left()); }
    let mut coeffs = 0usize;
    for g in 0..info.num_groups {
        let glen = info.group_len[g];
        for sfb in 0..info.max_sfb {
            let codebook = cb[g * num_swb + sfb] as usize;
            if codebook == 0 || codebook >= 13 { continue; } 
            let dim = aac_tables::DIM[codebook];
            let width = (row[sfb + 1] - row[sfb]) as usize * glen;
            let mut i = 0;
            while i < width {
                let v = huff(b, aac_tables::book(codebook), &books[codebook])? as u32;
                if aac_tables::UNSIGNED[codebook] {
                    
                    let lav = aac_tables::LAV[codebook];
                    let mut rem = v;
                    let mut k = 0;
                    let mut vals = [0u32; 4];
                    while k < dim { vals[dim - 1 - k] = rem % (lav + 1); rem /= lav + 1; k += 1; }
                    
                    for &x in vals.iter().take(dim) { if x != 0 { let _sign = b.read(1)?; } }
                    if codebook == 11 {
                        for &x in vals.iter().take(dim) {
                            if x == lav {
                                let mut n = 0u32;
                                while b.bit()? == 1 { n += 1; if n > 12 { return err("aac: escape prefix too long"); } }
                                let _off = b.read(n + 4)?;
                            }
                        }
                    }
                }
                i += dim;
                coeffs += dim;
            }
        }
    }
    Ok(coeffs)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameSummary { pub elements: usize, pub channels: usize, pub bits_used: usize, pub payload_bits: usize }

pub fn parse_frame(f: &AdtsFrame, payload: &[u8]) -> Result<FrameSummary> {
    let fs_index = SAMPLE_RATES.iter().position(|&r| r == f.sample_rate)
        .ok_or_else(|| crate::media::util::MediaError("aac: unknown sample rate".into()))?;
    let books: Vec<BookIdx> = (0..12).map(|n| book_index(aac_tables::book(n))).collect();
    let sf_book = {
        book_index(&aac_tables::HCOD_SF[..])
    };
    let mut b = Bits::new(payload);
    let mut sum = FrameSummary { payload_bits: payload.len() * 8, ..Default::default() };
    loop {
        let id = b.read(3)?;
        match id {
            0 | 3 => { 
                let _tag = b.read(4)?;
                if std::env::var_os("AAC_TRACE").is_some() { eprintln!("  elem SCE tag={} bit={}", _tag, b.pos); }
                ics_stream(&mut b, &IcsInfo::default(), fs_index, false, &books, &sf_book)?;
                sum.channels += 1;
            }
            1 => { 
                let _tag = b.read(4)?;
                let common = b.read(1)? == 1;
                if std::env::var_os("AAC_TRACE").is_some() { eprintln!("  elem CPE tag={} common={} bit={}", _tag, common, b.pos); }
                let mut info = IcsInfo::default();
                if common {
                    info = ics_info(&mut b, fs_index)?;
                    let ms = b.read(2)?;
                    if ms == 1 {
                        for _g in 0..info.num_groups { for _s in 0..info.max_sfb { let _ = b.read(1)?; } }
                    } else if ms == 3 {
                        return err("aac: ms_mask_present reserved value");
                    }
                }
                for _ in 0..2 { ics_stream(&mut b, &info, fs_index, common, &books, &sf_book)?; sum.channels += 1; }
            }
            2 => return err("aac: coupling channel element (not implemented)"),
            4 => { 
                let _tag = b.read(4)?;
                let align = b.read(1)?;
                let mut cnt = b.read(8)? as usize;
                if cnt == 255 { cnt += b.read(8)? as usize; }
                if align == 1 { let pad = (8 - (b.pos & 7)) & 7; let _ = b.read(pad as u32)?; }
                for _ in 0..cnt { let _ = b.read(8)?; }
            }
            5 => return err("aac: program config element (not implemented)"),
            6 => { 
                let mut cnt = b.read(4)? as usize;
                if cnt == 15 { let esc = b.read(8)? as usize; cnt += esc - 1; }
                for _ in 0..cnt { let _ = b.read(8)?; }
            }
            7 => { sum.bits_used = b.pos; return Ok(sum); }
            _ => unreachable!(),
        }
        sum.elements += 1;
    }
}
