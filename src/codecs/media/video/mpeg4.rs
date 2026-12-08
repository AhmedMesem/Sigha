






use crate::codecs::media::util::{err, MediaError, Result};


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VopType { I, P, B, S }

impl VopType {
    pub fn name(self) -> &'static str {
        match self { VopType::I => "I", VopType::P => "P", VopType::B => "B", VopType::S => "S" }
    }
}



pub struct Vop {
    pub offset: usize,
    pub kind: VopType,
}

const VOP_START: [u8; 4] = [0x00, 0x00, 0x01, 0xB6];
const GOV_START: [u8; 4] = [0x00, 0x00, 0x01, 0xB3];



pub fn find_vop(sample: &[u8]) -> Result<Vop> {
    let at = sample.windows(4).position(|w| w == VOP_START)
        .ok_or_else(|| MediaError("mpeg4: no VOP start code in this sample".into()))?;
    let b = *sample.get(at + 4)
        .ok_or_else(|| MediaError("mpeg4: VOP start code at the end of the sample".into()))?;
    let kind = match (b >> 6) & 0x03 {
        0 => VopType::I,
        1 => VopType::P,
        2 => VopType::B,
        _ => VopType::S,
    };
    Ok(Vop { offset: at, kind })
}


pub struct Summary {
    pub frames: usize,
    pub i: usize,
    pub p: usize,
    pub b: usize,
    pub s: usize,
    
    
    pub with_header_bytes: usize,
    
    pub with_gov: usize,
}

pub fn summarise(samples: &[&[u8]]) -> Result<Summary> {
    let mut out = Summary { frames: 0, i: 0, p: 0, b: 0, s: 0, with_header_bytes: 0, with_gov: 0 };
    for s in samples {
        let v = find_vop(s)?;
        out.frames += 1;
        if v.offset > 0 { out.with_header_bytes += 1; }
        if s.windows(4).any(|w| w == GOV_START) { out.with_gov += 1; }
        match v.kind {
            VopType::I => out.i += 1,
            VopType::P => out.p += 1,
            VopType::B => out.b += 1,
            VopType::S => out.s += 1,
        }
    }
    Ok(out)
}



pub struct Bits<'a> { d: &'a [u8], bit: usize }


impl<'a> Bits<'a> {
    pub fn tell(&self) -> usize { self.bit }

    pub fn new(d: &'a [u8]) -> Self { Bits { d, bit: 0 } }
    pub fn u(&mut self, n: u32) -> Result<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.bit / 8;
            if byte >= self.d.len() { return err("mpeg4: bitstream ended mid-field"); }
            let b = (self.d[byte] >> (7 - (self.bit % 8))) & 1;
            v = (v << 1) | b as u32;
            self.bit += 1;
        }
        Ok(v)
    }
    pub fn flag(&mut self) -> Result<bool> { Ok(self.u(1)? == 1) }
    pub fn marker(&mut self) -> Result<()> {
        if self.u(1)? != 1 { return err("mpeg4: marker bit was not 1, so a field was misread"); }
        Ok(())
    }
    pub fn bits_read(&self) -> usize { self.bit }
}


#[derive(Debug)]
pub struct Vol {
    pub width: usize,
    pub height: usize,
    pub verid: u8,
    
    
    pub parsed_through_not_8_bit: bool,
    
    pub time_resolution: u32,
    
    pub quant_type: bool,
    
    
    pub interlaced: bool,
    
    
    
    pub resync_markers: bool,
}



pub fn parse_vol(asc: &[u8]) -> Result<Vol> {
    
    
    
    
    if asc.len() < 6 { return err("mpeg4: the decoder config is too short to hold a visual object sequence"); }
    let vos = u32::from_be_bytes([asc[0], asc[1], asc[2], asc[3]]);
    if vos != 0x1B0 { return err(format!("mpeg4: expected a visual object sequence start code, got 0x{vos:06X}")); }
    
    
    
    check_profile(asc[4])?;
    let at = (0..asc.len().saturating_sub(4))
        .find(|&i| asc[i] == 0 && asc[i + 1] == 0 && asc[i + 2] == 1 && asc[i + 3] <= 0x1F)
        .ok_or_else(|| MediaError("mpeg4: no video object start code in the decoder config".into()))?;
    let mut b = Bits::new(&asc[at..]);
    let start = b.u(32)?;
    if !(0x100..=0x11F).contains(&start) { return err(format!("mpeg4: expected a video object start code, got 0x{start:06X}")); }
    let layer = b.u(32)?;
    if !(0x120..=0x12F).contains(&layer) { return err(format!("mpeg4: expected a video object layer start code, got 0x{layer:06X}")); }
    let _random_accessible = b.flag()?;
    let _type_indication = b.u(8)?;
    let mut verid = 1u8;
    if b.flag()? {
        verid = b.u(4)? as u8;
        let _priority = b.u(3)?;
    }
    let aspect = b.u(4)?;
    if aspect == 15 { let _ = b.u(8)?; let _ = b.u(8)?; }
    if b.flag()? {
        let _chroma_format = b.u(2)?;
        let _low_delay = b.flag()?;
        if b.flag()? { return err("mpeg4: VBV parameters are not parsed here"); }
    }
    let shape = b.u(2)?;
    if shape != 0 { return err(format!("mpeg4: video_object_layer_shape {shape} is not decoded here; this build does rectangular frames only")); }
    b.marker()?;
    let _vop_time_increment_resolution = b.u(16)?;
    b.marker()?;
    if b.flag()? {
        
        let res = _vop_time_increment_resolution.max(1);
        let n = 32 - (res - 1).leading_zeros();
        let _ = b.u(n)?;
    }
    b.marker()?;
    let width = b.u(13)? as usize;
    b.marker()?;
    let height = b.u(13)? as usize;
    b.marker()?;
    
    
    
    
    let interlaced = b.flag()?;
    let _obmc_disable = b.flag()?;
    let sprite = if verid == 1 { b.u(1)? } else { b.u(2)? };
    if sprite != 0 { return err(format!("mpeg4: sprite_enable {sprite} is not decoded here")); }
    if b.flag()? { return err("mpeg4: not_8_bit streams are not decoded here; this build does 8-bit only"); }
    let quant_type = b.flag()?;
    if quant_type {
        if b.flag()? { for _ in 0..64 { let _ = b.u(8)?; } }
        if b.flag()? { for _ in 0..64 { let _ = b.u(8)?; } }
    }
    
    
    
    if verid != 1 && b.flag()? {
        return err("mpeg4: quarter_sample is not decoded here; this build does Simple Profile, which has no quarter-pel");
    }
    let complexity_estimation_disable = b.flag()?;
    if !complexity_estimation_disable { return err("mpeg4: complexity estimation is not decoded here"); }
    
    
    
    let resync_marker_disabled = b.flag()?;
    
    
    
    if b.flag()? {
        if b.flag()? { return err("mpeg4: reversible_vlc is not decoded here"); }
        return err("mpeg4: data_partitioned streams are not decoded here");
    }
    if verid != 1 && b.flag()? { return err("mpeg4: newpred is not decoded here"); }
    
    if b.flag()? { return err("mpeg4: scalability is not decoded here"); }
    Ok(Vol { width, height, verid, parsed_through_not_8_bit: true,
        time_resolution: _vop_time_increment_resolution.max(1), quant_type, interlaced,
        resync_markers: !resync_marker_disabled })
}





pub fn idct_reference(coeffs: &[i32; 64], out: &mut [i32; 64]) {
    let mut cos = [[0f64; 8]; 8];
    for (x, row) in cos.iter_mut().enumerate() {
        for (u, c) in row.iter_mut().enumerate() {
            *c = (((2 * x + 1) as f64) * (u as f64) * std::f64::consts::PI / 16.0).cos();
        }
    }
    let cu = |u: usize| if u == 0 { 1.0 / 2f64.sqrt() } else { 1.0 };
    for y in 0..8 {
        for x in 0..8 {
            let mut sum = 0f64;
            for v in 0..8 {
                for u in 0..8 {
                    sum += cu(u) * cu(v) * coeffs[v * 8 + u] as f64 * cos[x][u] * cos[y][v];
                }
            }
            out[y * 8 + x] = (sum / 4.0).round() as i32;
        }
    }
}


#[derive(Debug)]
pub struct VopHeader {
    pub kind: VopType,
    
    pub time_increment: u32,
    
    pub quant: u32,
    
    pub intra_dc_vlc_thr: u32,
    pub coded: bool,
}


pub fn parse_vop(sample: &[u8], vol: &Vol) -> Result<VopHeader> {
    let v = find_vop(sample)?;
    let mut b = Bits::new(&sample[v.offset..]);
    let sc = b.u(32)?;
    if sc != 0x1B6 { return err("mpeg4: expected a VOP start code"); }
    
    
    
    let kind = match b.u(2)? {
        0 => VopType::I,
        1 => VopType::P,
        2 => VopType::B,
        _ => VopType::S,
    };
    debug_assert_eq!(kind, v.kind);
    
    let mut ones = 0u32;
    while b.u(1)? == 1 { ones += 1; if ones > 64 { return err("mpeg4: modulo_time_base never ended"); } }
    b.marker()?;
    let n = 32 - (vol.time_resolution - 1).leading_zeros();
    let time_increment = b.u(n)?;
    b.marker()?;
    if !b.flag()? {
        return Ok(VopHeader { kind, time_increment, quant: 0, intra_dc_vlc_thr: 0, coded: false });
    }
    let intra_dc_vlc_thr = b.u(3)?;
    let quant = b.u(5)?;
    if quant == 0 { return err("mpeg4: vop_quant 0 is not a legal quantiser"); }
    Ok(VopHeader { kind, time_increment, quant, intra_dc_vlc_thr, coded: true })
}



pub fn check_profile(profile_level: u8) -> Result<()> {
    
    
    
    
    match profile_level {
        0x00..=0x09 => Ok(()),
        v => err(format!(
            "mpeg4: profile_and_level_indication 0x{v:02X} is not decoded here; this build does Simple Profile only")),
    }
}


