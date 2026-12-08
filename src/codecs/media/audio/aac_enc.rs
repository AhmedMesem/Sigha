














use super::aac;
use super::aac_tables::{book, DIM, LAV, UNSIGNED};
use crate::codecs::media::util::{err, MediaError, Result};


#[derive(Clone, Debug)]
pub struct Codebook {
    
    pub dim: usize,
    
    pub lav: i16,
    
    
    pub unsigned: bool,
    
    
    
    codes: Vec<(Vec<i16>, u8, u16)>,
    index: std::collections::HashMap<Vec<i16>, usize>,
}

impl Codebook {
    
    
    
    pub fn new(n: usize) -> Codebook {
        let table = book(n);
        let dim = DIM[n];
        let lav = LAV[n] as i16;
        let unsigned = UNSIGNED[n];
        let mut codes = Vec::with_capacity(table.len());
        let mut index = std::collections::HashMap::with_capacity(table.len());
        for (i, &(len, code)) in table.iter().enumerate() {
            let t = tuple(i, dim, lav, unsigned);
            
            
            
            
            index.insert(t.clone(), i);
            codes.push((t, len, code));
        }
        Codebook { dim, lav, unsigned, codes, index }
    }

    
    
    
    
    pub fn code(&self, t: &[i16]) -> Option<(u8, u16)> {
        self.index.get(t).map(|&i| (self.codes[i].1, self.codes[i].2))
    }

    
    
    pub fn symbols(&self) -> impl Iterator<Item = &(Vec<i16>, u8, u16)> {
        self.codes.iter()
    }

    
    pub fn fits(&self, t: &[i16]) -> bool {
        t.len() == self.dim
            && t.iter().all(|&v| {
                if self.unsigned {
                    v >= 0 && v <= self.lav
                } else {
                    v >= -self.lav && v <= self.lav
                }
            })
    }
}



fn tuple(i: usize, dim: usize, lav: i16, unsigned: bool) -> Vec<i16> {
    let base = if unsigned { lav as usize + 1 } else { 2 * lav as usize + 1 };
    let mut v = Vec::with_capacity(dim);
    let mut rest = i;
    for _ in 0..dim {
        let d = rest % base;
        rest /= base;
        v.push(if unsigned { d as i16 } else { d as i16 - lav });
    }
    v.reverse();
    v
}








pub fn adts_header(frame_len: usize, object_type: u8, sample_rate: u32, channels: u8) -> Result<[u8; 7]> {
    let freq_index = aac::SAMPLE_RATES
        .iter()
        .position(|&r| r == sample_rate)
        .ok_or_else(|| MediaError(format!("aac: {sample_rate} Hz is not an ADTS sampling rate")))?;
    if !(1..=4).contains(&object_type) {
        return err(format!("aac: object type {object_type} is not one ADTS can carry"));
    }
    if channels == 0 || channels > 7 {
        return err(format!("aac: {channels} channels is not an ADTS channel configuration"));
    }
    
    if frame_len + 7 > 0x1FFF {
        return err(format!("aac: a frame of {frame_len} bytes does not fit an ADTS frame"));
    }
    let len = (frame_len + 7) as u16;
    let ch = channels as u16;
    Ok([
        0xFF,
        
        0xF1,
        
        ((object_type - 1) << 6) | ((freq_index as u8) << 2) | ((ch >> 2) as u8 & 0x01),
        
        (((ch & 0x03) as u8) << 6) | ((len >> 11) as u8 & 0x03),
        (len >> 3) as u8,
        (((len & 0x07) as u8) << 5) | 0x1F,
        0xFC,
    ])
}


pub fn adts_frame(payload: &[u8], object_type: u8, sample_rate: u32, channels: u8) -> Result<Vec<u8>> {
    let h = adts_header(payload.len(), object_type, sample_rate, channels)?;
    let mut out = Vec::with_capacity(payload.len() + 7);
    out.extend_from_slice(&h);
    out.extend_from_slice(payload);
    Ok(out)
}

