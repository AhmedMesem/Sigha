












use crate::codecs::media::container::{mkv, mp4};


pub fn seconds(data: &[u8]) -> Option<f64> {
    if data.len() >= 8 && &data[4..8] == b"ftyp" {
        return mp4_seconds(data);
    }
    if data.len() >= 4 && data[0..4] == [0x1a, 0x45, 0xdf, 0xa3] {
        return mkv_seconds(data);
    }
    None
}

fn mp4_seconds(data: &[u8]) -> Option<f64> {
    let tracks = mp4::tracks(data).ok()?;
    
    
    let t = tracks.iter().find(|t| &t.handler == b"vide").or_else(|| tracks.first())?;
    let scale = if t.timescale == 0 { return None } else { t.timescale as f64 };
    
    
    
    let samples: u64 = t.stts.iter().map(|&(count, delta)| count as u64 * delta as u64).sum();
    let mut secs = if samples > 0 { samples as f64 / scale } else { t.duration as f64 / scale };
    
    
    if t.edit_start > 0 {
        let skip = t.edit_start as f64 / scale;
        if skip < secs { secs -= skip; }
    }
    if secs > 0.0 { Some(secs) } else { None }
}

fn mkv_seconds(data: &[u8]) -> Option<f64> {
    let (tracks, segment_seconds) = mkv::tracks(data).ok()?;
    if segment_seconds > 0.0 { return Some(segment_seconds); }
    
    
    let mut best: f64 = 0.0;
    for t in &tracks {
        if let Some(&last) = t.block_times_ns.last() {
            let end = last as f64 + t.default_duration_ns as f64;
            let secs = end / 1e9;
            if secs > best { best = secs; }
        }
    }
    if best > 0.0 { Some(best) } else { None }
}
