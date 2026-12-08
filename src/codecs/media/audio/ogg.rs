
























use crate::codecs::media::util::{err, Result};


#[derive(Clone, Debug)]
pub struct Packet {
    pub data: Vec<u8>,
    
    
    pub granule: Option<u64>,
    pub bos: bool,
    pub eos: bool,
}


#[derive(Clone, Debug)]
pub struct Logical {
    pub serial: u32,
    pub packets: Vec<Packet>,
}

const HEADER: usize = 27;




fn crc32_ogg(data: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}


pub fn logical(d: &[u8]) -> Result<Vec<Logical>> {
    let mut streams: Vec<Logical> = Vec::new();
    
    let mut partial: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut pos = 0usize;
    while pos < d.len() {
        if d.len() - pos < HEADER {
            
            
            break;
        }
        if &d[pos..pos + 4] != b"OggS" {
            return err(format!("ogg: no page at byte {pos} (capture pattern is not OggS)"));
        }
        let version = d[pos + 4];
        if version != 0 {
            return err(format!("ogg: page version {version} at byte {pos}, only 0 is defined"));
        }
        let header_type = d[pos + 5];
        let granule = u64::from_le_bytes(d[pos + 6..pos + 14].try_into().unwrap());
        let serial = u32::from_le_bytes(d[pos + 14..pos + 18].try_into().unwrap());
        let crc_stored = u32::from_le_bytes(d[pos + 22..pos + 26].try_into().unwrap());
        
        
        
        
        if !streams.iter().any(|s| s.serial == serial) {
            streams.push(Logical { serial, packets: Vec::new() });
        }
        let n_segments = d[pos + 26] as usize;
        let table_start = pos + HEADER;
        if d.len() < table_start + n_segments {
            break;
        }
        let lacing = &d[table_start..table_start + n_segments];
        let payload_len: usize = lacing.iter().map(|&v| v as usize).sum();
        let data_start = table_start + n_segments;
        let end = data_start + payload_len;
        if d.len() < end {
            break;
        }
        
        let mut page = d[pos..end].to_vec();
        page[22..26].fill(0);
        let crc_calc = crc32_ogg(&page);
        if crc_calc != crc_stored {
            return err(format!(
                "ogg: page {serial} at byte {pos} has CRC {crc_stored:08x}, the page computes {crc_calc:08x}"
            ));
        }
        let continues = header_type & 0x01 != 0;
        let bos = header_type & 0x02 != 0;
        let eos = header_type & 0x04 != 0;
        let has_granule = granule != u64::MAX;

        let slot = match streams.iter().position(|s| s.serial == serial) {
            Some(i) => i,
            None => {
                streams.push(Logical { serial, packets: Vec::new() });
                streams.len() - 1
            }
        };
        if let Some(p) = partial.iter_mut().find(|(s, _)| *s == serial) {
            if !continues {
                
                
                p.1.clear();
            }
        } else {
            partial.push((serial, Vec::new()));
        }
        let buf = &mut partial.iter_mut().find(|(s, _)| *s == serial).unwrap().1;

        let mut off = data_start;
        for &seg in lacing {
            buf.extend_from_slice(&d[off..off + seg as usize]);
            off += seg as usize;
            if seg < 255 {
                streams[slot].packets.push(Packet {
                    data: std::mem::take(buf),
                    granule: if has_granule { Some(granule) } else { None },
                    bos,
                    eos,
                });
            }
        }
        pos = end;
    }
    Ok(streams)
}


pub fn first_stream<'a>(streams: &'a [Logical], f: impl Fn(&[u8]) -> bool) -> Option<&'a Logical> {
    streams.iter().find(|s| s.packets.first().map(|p| f(&p.data)).unwrap_or(false))
}

