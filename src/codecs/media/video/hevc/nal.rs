













use crate::codecs::media::util::{err, Result};




pub mod kind {
    pub const TRAIL_N: u8 = 0;
    pub const TRAIL_R: u8 = 1;
    pub const TSA_N: u8 = 2;
    pub const TSA_R: u8 = 3;
    pub const STSA_N: u8 = 4;
    pub const STSA_R: u8 = 5;
    pub const RADL_N: u8 = 6;
    pub const RADL_R: u8 = 7;
    pub const RASL_N: u8 = 8;
    pub const RASL_R: u8 = 9;
    pub const BLA_W_LP: u8 = 16;
    pub const BLA_W_RADL: u8 = 17;
    pub const BLA_N_LP: u8 = 18;
    pub const IDR_W_RADL: u8 = 19;
    pub const IDR_N_LP: u8 = 20;
    pub const CRA: u8 = 21;
    pub const VPS: u8 = 32;
    pub const SPS: u8 = 33;
    pub const PPS: u8 = 34;
    pub const AUD: u8 = 35;
    pub const EOS: u8 = 36;
    pub const EOB: u8 = 37;
    pub const FD: u8 = 38;
    pub const SEI_PREFIX: u8 = 39;
    pub const SEI_SUFFIX: u8 = 40;
}


#[derive(Clone, Copy, Debug)]
pub struct Nal<'a> {
    
    pub kind: u8,
    
    pub layer_id: u8,
    
    pub temporal_id_plus1: u8,
    pub payload: &'a [u8],
}

impl<'a> Nal<'a> {
    fn from_bytes(b: &'a [u8]) -> Result<Nal<'a>> {
        if b.len() < 2 {
            return err("hevc: NAL unit is shorter than its two-byte header");
        }
        if b[0] & 0x80 != 0 {
            return err("hevc: NAL header has the forbidden_zero_bit set, so the framing is wrong");
        }
        let kind = (b[0] >> 1) & 0x3f;
        let layer_id = ((b[0] & 1) << 5) | (b[1] >> 3);
        let temporal_id_plus1 = b[1] & 7;
        if temporal_id_plus1 == 0 {
            return err("hevc: nuh_temporal_id_plus1 is zero, which the standard forbids");
        }
        Ok(Nal { kind, layer_id, temporal_id_plus1, payload: &b[2..] })
    }

    
    pub fn rbsp(&self) -> Vec<u8> {
        unescape(self.payload)
    }

    
    pub fn is_vcl(&self) -> bool {
        self.kind <= 31
    }

    
    pub fn is_irap(&self) -> bool {
        (16..=23).contains(&self.kind)
    }

    
    
    pub fn is_idr(&self) -> bool {
        self.kind == kind::IDR_W_RADL || self.kind == kind::IDR_N_LP
    }

    
    
    pub fn name(&self) -> &'static str {
        match self.kind {
            kind::TRAIL_N => "TRAIL_N",
            kind::TRAIL_R => "TRAIL_R",
            kind::TSA_N => "TSA_N",
            kind::TSA_R => "TSA_R",
            kind::STSA_N => "STSA_N",
            kind::STSA_R => "STSA_R",
            kind::RADL_N => "RADL_N",
            kind::RADL_R => "RADL_R",
            kind::RASL_N => "RASL_N",
            kind::RASL_R => "RASL_R",
            kind::BLA_W_LP => "BLA_W_LP",
            kind::BLA_W_RADL => "BLA_W_RADL",
            kind::BLA_N_LP => "BLA_N_LP",
            kind::IDR_W_RADL => "IDR_W_RADL",
            kind::IDR_N_LP => "IDR_N_LP",
            kind::CRA => "CRA_NUT",
            kind::VPS => "VPS",
            kind::SPS => "SPS",
            kind::PPS => "PPS",
            kind::AUD => "AUD",
            kind::EOS => "EOS_NUT",
            kind::EOB => "EOB_NUT",
            kind::FD => "FD_NUT",
            kind::SEI_PREFIX => "PREFIX_SEI",
            kind::SEI_SUFFIX => "SUFFIX_SEI",
            _ => "reserved NAL unit type",
        }
    }
}








pub fn split_annex_b(data: &[u8]) -> Vec<Nal<'_>> {
    let mut starts = Vec::new();
    let mut i = 0usize;
    while i + 2 < data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let begin = if i > 0 && data[i - 1] == 0 { i - 1 } else { i };
            starts.push((begin, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (n, &(_, body)) in starts.iter().enumerate() {
        let end = starts.get(n + 1).map(|&(begin, _)| begin).unwrap_or(data.len());
        let mut stop = end;
        while stop > body && data[stop - 1] == 0 {
            stop -= 1;
        }
        if let Ok(nal) = Nal::from_bytes(&data[body..stop]) {
            out.push(nal);
        }
    }
    out
}






pub fn split_length_prefixed(data: &[u8], length_size: usize) -> Vec<Nal<'_>> {
    let mut out = Vec::new();
    if !(1..=4).contains(&length_size) {
        return out;
    }
    let mut i = 0usize;
    while i + length_size <= data.len() {
        let mut n = 0usize;
        for k in 0..length_size {
            n = (n << 8) | data[i + k] as usize;
        }
        i += length_size;
        if n == 0 || i + n > data.len() {
            break;
        }
        if let Ok(nal) = Nal::from_bytes(&data[i..i + n]) {
            out.push(nal);
        }
        i += n;
    }
    out
}


pub fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut zeros = 0usize;
    for &b in data {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        if b == 0 {
            zeros += 1;
        } else {
            zeros = 0;
        }
        out.push(b);
    }
    out
}






#[derive(Clone)]
pub struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, pos: 0 }
    }

    pub fn tell(&self) -> usize {
        self.pos
    }

    pub fn bits_left(&self) -> usize {
        self.data.len() * 8 - self.pos
    }

    pub fn byte_aligned(&self) -> bool {
        self.pos % 8 == 0
    }

    
    pub fn u(&mut self, n: u32) -> Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        if n > 32 {
            return err(format!("hevc: u({n}) asks for more than 32 bits"));
        }
        if self.bits_left() < n as usize {
            return err("hevc: syntax read past the end of the RBSP");
        }
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.data[self.pos / 8];
            let bit = (byte >> (7 - (self.pos % 8))) & 1;
            v = (v << 1) | bit as u32;
            self.pos += 1;
        }
        Ok(v)
    }

    pub fn u64(&mut self, n: u32) -> Result<u64> {
        if n <= 32 {
            return self.u(n).map(|v| v as u64);
        }
        let hi = self.u(n - 32)? as u64;
        let lo = self.u(32)? as u64;
        Ok((hi << 32) | lo)
    }

    pub fn flag(&mut self) -> Result<bool> {
        Ok(self.u(1)? == 1)
    }

    
    
    pub fn ue(&mut self) -> Result<u32> {
        let mut zeros = 0u32;
        loop {
            if self.bits_left() == 0 {
                return err("hevc: EXP-Golomb ran off the end of the RBSP");
            }
            if self.u(1)? == 1 {
                break;
            }
            zeros += 1;
            if zeros > 31 {
                return err("hevc: EXP-Golomb code longer than 32 bits");
            }
        }
        let rest = if zeros == 0 { 0 } else { self.u(zeros)? };
        Ok(((1u32 << zeros) - 1) + rest)
    }

    
    pub fn se(&mut self) -> Result<i32> {
        let k = self.ue()?;
        if k & 1 == 1 {
            Ok(((k + 1) / 2) as i32)
        } else {
            Ok(-((k / 2) as i32))
        }
    }

    
    pub fn byte_alignment(&mut self) -> Result<()> {
        if self.u(1)? != 1 {
            return err("hevc: byte_alignment is missing its alignment bit");
        }
        while !self.byte_aligned() {
            if self.u(1)? != 0 {
                return err("hevc: byte_alignment has a one in its zero padding");
            }
        }
        Ok(())
    }

    
    
    pub fn more_rbsp_data(&self) -> bool {
        let total = self.data.len() * 8;
        if self.pos >= total {
            return false;
        }
        let mut last = self.data.len();
        while last > 0 && self.data[last - 1] == 0 {
            last -= 1;
        }
        if last == 0 {
            return false;
        }
        let stop_bit = (last - 1) * 8 + (7 - self.data[last - 1].trailing_zeros() as usize);
        self.pos < stop_bit
    }
}

