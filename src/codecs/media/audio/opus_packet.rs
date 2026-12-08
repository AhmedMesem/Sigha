











use crate::codecs::media::util::{err, Result};


pub const MAX_FRAME: usize = 1275;


pub const MAX_PACKET_MICROS: u32 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Silk,
    Hybrid,
    Celt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bandwidth {
    Narrow,
    Medium,
    Wide,
    SuperWide,
    Full,
}

impl Bandwidth {
    
    
    pub fn sample_rate(self) -> u32 {
        match self {
            Bandwidth::Narrow => 8000,
            Bandwidth::Medium => 12000,
            Bandwidth::Wide => 16000,
            Bandwidth::SuperWide => 24000,
            Bandwidth::Full => 48000,
        }
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toc {
    pub config: u8,
    pub stereo: bool,
    
    
    pub code: u8,
}

impl Toc {
    pub fn parse(b: u8) -> Toc {
        Toc { config: b >> 3, stereo: (b >> 2) & 1 == 1, code: b & 3 }
    }

    pub fn mode(&self) -> Mode {
        match self.config {
            0..=11 => Mode::Silk,
            12..=15 => Mode::Hybrid,
            _ => Mode::Celt,
        }
    }

    pub fn bandwidth(&self) -> Bandwidth {
        match self.config {
            0..=3 => Bandwidth::Narrow,
            4..=7 => Bandwidth::Medium,
            8..=11 => Bandwidth::Wide,
            12..=13 => Bandwidth::SuperWide,
            14..=15 => Bandwidth::Full,
            16..=19 => Bandwidth::Narrow,
            20..=23 => Bandwidth::Wide,
            24..=27 => Bandwidth::SuperWide,
            _ => Bandwidth::Full,
        }
    }

    
    
    pub fn frame_micros(&self) -> u32 {
        match self.mode() {
            Mode::Silk => [10_000, 20_000, 40_000, 60_000][(self.config % 4) as usize],
            Mode::Hybrid => [10_000, 20_000][(self.config % 2) as usize],
            Mode::Celt => [2_500, 5_000, 10_000, 20_000][(self.config % 4) as usize],
        }
    }

    pub fn channels(&self) -> u8 {
        if self.stereo {
            2
        } else {
            1
        }
    }
}


#[derive(Clone, Debug)]
pub struct Packet<'a> {
    pub toc: Toc,
    
    
    
    pub frames: Vec<&'a [u8]>,
    
    pub padding: usize,
}

impl<'a> Packet<'a> {
    
    pub fn duration_micros(&self) -> u32 {
        self.toc.frame_micros() * self.frames.len() as u32
    }
}




fn frame_len(b: &[u8]) -> Result<(usize, usize)> {
    let first = *b.first().ok_or_else(|| crate::codecs::media::util::MediaError("opus: a frame length runs past the end of the packet".to_string()))?;
    match first {
        0..=251 => Ok((first as usize, 1)),
        _ => {
            let second = *b.get(1).ok_or_else(|| crate::codecs::media::util::MediaError("opus: a two-byte frame length is missing its second byte".to_string()))?;
            Ok((second as usize * 4 + first as usize, 2))
        }
    }
}

fn frame_too_long(n: usize) -> crate::codecs::media::util::MediaError {
    crate::codecs::media::util::MediaError(format!("opus: a {n}-byte frame is longer than the 1275 bytes a packet may carry"))
}


pub fn parse(packet: &[u8]) -> Result<Packet<'_>> {
    let first = match packet.first() {
        Some(&b) => b,
        None => return err("opus: an empty packet has no table-of-contents byte"),
    };
    let toc = Toc::parse(first);
    let body = &packet[1..];
    let mut frames: Vec<&[u8]> = Vec::new();
    let mut padding = 0;
    match toc.code {
        0 => {
            if body.len() > MAX_FRAME {
                return Err(frame_too_long(body.len()));
            }
            frames.push(body);
        }
        1 => {
            if body.len() % 2 != 0 {
                return err(format!(
                    "opus: a code 1 packet carries two equal frames, so its payload is even, and {} bytes is not",
                    body.len()
                ));
            }
            let half = body.len() / 2;
            if half > MAX_FRAME {
                return Err(frame_too_long(half));
            }
            frames.push(&body[..half]);
            frames.push(&body[half..]);
        }
        2 => {
            let (n1, used) = frame_len(body)?;
            if n1 > body.len() - used {
                return err(format!(
                    "opus: a code 2 packet says its first frame is {n1} bytes and only {} are left",
                    body.len() - used
                ));
            }
            if n1 > MAX_FRAME {
                return Err(frame_too_long(n1));
            }
            let rest = &body[used..];
            if rest.len() - n1 > MAX_FRAME {
                return Err(frame_too_long(rest.len() - n1));
            }
            frames.push(&rest[..n1]);
            frames.push(&rest[n1..]);
        }
        _ => {
            let count = match body.first() {
                Some(&b) => b,
                None => return err("opus: a code 3 packet has no frame count byte"),
            };
            let vbr = count & 0x80 != 0;
            let padded = count & 0x40 != 0;
            let m = (count & 0x3F) as usize;
            if m == 0 {
                return err("opus: a code 3 packet says it carries no frames");
            }
            let micros = toc.frame_micros() * m as u32;
            if micros > MAX_PACKET_MICROS {
                return err(format!(
                    "opus: a packet of {m} frames at {} microseconds each covers {micros}, past the 120 ms a packet may carry",
                    toc.frame_micros()
                ));
            }
            let mut at = 1;
            let mut trailing = 0;
            if padded {
                let mut bytes = 0;
                loop {
                    let b = match body.get(at) {
                        Some(&b) => b,
                        None => return err("opus: a padded packet ends inside its padding length"),
                    };
                    at += 1;
                    bytes += 1;
                    if b == 255 {
                        trailing += 254;
                    } else {
                        trailing += b as usize;
                        break;
                    }
                }
                
                padding = trailing + bytes;
            }
            
            if padding > packet.len() - 2 {
                return err(format!(
                    "opus: a packet says it carries {padding} bytes of padding and is only {} bytes long",
                    packet.len()
                ));
            }
            let payload = &packet[1 + at..packet.len() - trailing];
            if vbr {
                let mut lengths = Vec::with_capacity(m);
                let mut used = 0;
                for _ in 0..m - 1 {
                    let (n, w) = frame_len(&payload[used..])?;
                    if n > MAX_FRAME {
                        return Err(frame_too_long(n));
                    }
                    used += w;
                    lengths.push(n);
                }
                let mut rest = payload.len().checked_sub(used).ok_or_else(|| {
                    crate::codecs::media::util::MediaError("opus: a code 3 packet's frame lengths run past its data".to_string())
                })?;
                let signalled: usize = lengths.iter().sum();
                if signalled > rest {
                    return err(format!(
                        "opus: a code 3 packet signals {signalled} bytes of frames and has {rest} bytes of data"
                    ));
                }
                let mut at = used;
                for n in lengths {
                    frames.push(&payload[at..at + n]);
                    at += n;
                }
                rest -= signalled;
                frames.push(&payload[at..at + rest]);
            } else {
                let rest = payload.len();
                if rest % m != 0 {
                    return err(format!(
                        "opus: a code 3 constant-rate packet carries {rest} bytes in {m} frames, which does not divide"
                    ));
                }
                let each = rest / m;
                if each > MAX_FRAME {
                    return Err(frame_too_long(each));
                }
                for i in 0..m {
                    frames.push(&payload[i * each..(i + 1) * each]);
                }
            }
        }
    }
    Ok(Packet { toc, frames, padding })
}
