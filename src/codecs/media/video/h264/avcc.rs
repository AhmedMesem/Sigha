












use crate::codecs::media::util::{err, Result};

#[derive(Debug, Clone)]
pub struct Avcc {
    pub profile_idc: u8,
    pub profile_compatibility: u8,
    pub level_idc: u8,
    
    pub length_size: usize,
    pub sps: Vec<Vec<u8>>,
    pub pps: Vec<Vec<u8>>,
}


fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut i = 0usize;
    while i + 8 <= data.len() {
        let size = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let ty = &data[i + 4..i + 8];
        if size < 8 || i + size > data.len() { return None; }
        if ty == kind { return Some(&data[i + 8..i + size]); }
        i += size;
    }
    None
}



pub fn find_avcc(mp4: &[u8]) -> Option<&[u8]> {
    let moov = child(mp4, b"moov")?;
    let mut i = 0usize;
    
    while i + 8 <= moov.len() {
        let size = u32::from_be_bytes([moov[i], moov[i + 1], moov[i + 2], moov[i + 3]]) as usize;
        if size < 8 || i + size > moov.len() { break; }
        if &moov[i + 4..i + 8] == b"trak" {
            let trak = &moov[i + 8..i + size];
            if let Some(found) = trak_avcc(trak) { return Some(found); }
        }
        i += size;
    }
    None
}

fn trak_avcc(trak: &[u8]) -> Option<&[u8]> {
    let mdia = child(trak, b"mdia")?;
    let minf = child(mdia, b"minf")?;
    let stbl = child(minf, b"stbl")?;
    let stsd = child(stbl, b"stsd")?;
    
    if stsd.len() < 8 { return None; }
    let entries = &stsd[8..];
    let mut i = 0usize;
    while i + 8 <= entries.len() {
        let size = u32::from_be_bytes([entries[i], entries[i + 1], entries[i + 2], entries[i + 3]]) as usize;
        if size < 8 || i + size > entries.len() { return None; }
        let ty = &entries[i + 4..i + 8];
        let body = &entries[i + 8..i + size];
        
        let child_start = 78usize;
        if body.len() > child_start {
            let kids = &body[child_start..];
            if ty == b"avc1" || ty == b"avc3" {
                if let Some(a) = child(kids, b"avcC") { return Some(a); }
            }
            
            if let Some(a) = child(kids, b"avcC") { return Some(a); }
        }
        i += size;
    }
    None
}



pub fn parse(blob: &[u8]) -> Result<Avcc> {
    if blob.len() < 7 { return err("h264: the avcC record is shorter than its fixed fields"); }
    let profile_idc = blob[1];
    let profile_compatibility = blob[2];
    let level_idc = blob[3];
    let length_size = (blob[4] & 3) as usize + 1;
    let num_sps = (blob[5] & 0x1f) as usize;
    let mut i = 6usize;
    let mut sps = Vec::new();
    for _ in 0..num_sps {
        if i + 2 > blob.len() { return err("h264: the avcC record ended inside an SPS length"); }
        let n = u16::from_be_bytes([blob[i], blob[i + 1]]) as usize;
        i += 2;
        if i + n > blob.len() { return err("h264: the avcC record ended inside an SPS"); }
        sps.push(blob[i..i + n].to_vec());
        i += n;
    }
    if i >= blob.len() { return err("h264: the avcC record has no PPS count"); }
    let num_pps = blob[i] as usize;
    i += 1;
    let mut pps = Vec::new();
    for _ in 0..num_pps {
        if i + 2 > blob.len() { return err("h264: the avcC record ended inside a PPS length"); }
        let n = u16::from_be_bytes([blob[i], blob[i + 1]]) as usize;
        i += 2;
        if i + n > blob.len() { return err("h264: the avcC record ended inside a PPS"); }
        pps.push(blob[i..i + n].to_vec());
        i += n;
    }
    if sps.is_empty() { return err("h264: the avcC record carries no SPS, so nothing can be decoded from it"); }
    Ok(Avcc { profile_idc, profile_compatibility, level_idc, length_size, sps, pps })
}
