use crate::refusal::Refusal;
use crate::video;
use crate::codecs::media::video::color;
use crate::codecs::media::video::source::{OpenError, Source};

pub enum Frames {
    
    Ours { files: Vec<String>, notes: Vec<String> },
    
    NotOurs { why: String },
}

pub fn frames(
    input: &str,
    out_dir: &str,
    count: u32,
    fmt: &str,
    start: Option<f64>,
    dur: Option<f64>,
    width: Option<u32>,
    quality: u8,
) -> Result<Frames, Refusal> {
    let mut src = match Source::open(input) {
        Ok(s) => s,
        Err(OpenError::NotOurs(why)) => return Ok(Frames::NotOurs { why }),
        Err(OpenError::Broken(m)) => {
            return Err(Refusal::unreadable("video", format!("{input}: {m}")))
        }
    };
    std::fs::create_dir_all(out_dir).map_err(|e| Refusal::write_failed(format!("{}: {}", out_dir, e)))?;

    crate::stageclock::mark("video.open");
    let times = src.times();
    let start_t = start.unwrap_or(0.0).max(0.0);
    let total = match dur {
        Some(d) => start_t + d.max(0.0),
        None => src.seconds(),
    };
    let held = src.frame_count();
    // A raw Annex-B stream carries no sample table, so the source fills its
    // frame times with zeros rather than leaving them out. Every picture is at
    // 0.000s, every picture answers "at or before t", and the rule below walked
    // to the last picture of the clip for every time it was asked for: a 3-frame
    // clip converted to one PNG wrote its last frame while the CLI printed
    // "1 frame at 0.000s". The order of the pictures is the only timing such a
    // stream honestly has, so it is picked by position and the missing times are
    // said out loud.
    let by_position = times.len() > 1 && times.iter().all(|&t| t == 0.0);
    let mut notes: Vec<String> = Vec::new();
    if by_position {
        if start_t > 0.0 {
            return Err(Refusal::unreadable(
                "video",
                format!(
                    "{input}: this stream carries no frame times, so there is no frame at \
                     {start_t:.3}s to start from; every picture in it is at 0.000s. Convert \
                     from the container that holds it, or drop the start time"
                ),
            ));
        }
        notes.push(
            "this stream carries no frame times, so frames are picked by their position in it"
                .to_string(),
        );
    }
    // Asking for more frames than the clip holds used to write the frames it had
    // over and over and report the number asked for: a 3-frame clip asked for 12
    // wrote 12 files, four copies of each picture, and said "12 frames".
    let mut count = count.max(1);
    if held > 0 && count as usize > held {
        notes.push(format!(
            "asked for {count} frames and this clip holds {held}, so it wrote {held}: one per \
             frame, and no frame twice"
        ));
        count = held as u32;
    }
    let asked = video::frame_times(count, start_t, total);
    if let (Some(s), false) = (start, times.is_empty()) {
        let last = *times.last().unwrap_or(&0.0);
        if s > last + 1e-6 {
            notes.push(format!(
                "asked for {:.3}s, this clip is {:.3}s long; wrote its last frame",
                s, last
            ));
        }
    }
    
    let mut wanted: Vec<(usize, usize)> = Vec::new();
    for (slot, &t) in asked.iter().enumerate() {
        let idx = if by_position {
            // First picture to last, evenly: with no times to aim at, a
            // position is what "frame 1 of 2" can only mean.
            match (held, asked.len()) {
                (0, _) => 0,
                (_n, 1) => 0,
                (n, k) => slot * (n - 1) / (k - 1),
            }
        } else {
            let mut idx = 0usize;
            for (i, &ft) in times.iter().enumerate() {
                if ft <= t + 1e-6 {
                    idx = i;
                } else {
                    break;
                }
            }
            idx
        };
        wanted.push((idx, slot));
    }

    let choice = src.color_choice();
    if let Some(n) = &choice.note {
        notes.push(n.clone());
    }

    crate::stageclock::mark("video.plan");
    let mut files: Vec<String> = vec![String::new(); asked.len()];
    let mut made = 0usize;
    let mut slot_of = vec![Vec::new(); src.frame_count()];
    for &(idx, slot) in &wanted {
        if idx < slot_of.len() {
            slot_of[idx].push(slot);
        }
    }
    let mut rgb: Vec<u8> = Vec::new();
    let (w, h) = (src.width(), src.height());
    for slots in slot_of.iter() {
        let frame = match src.next_frame() {
            Ok(Some((_, f))) => f,
            Ok(None) => break,
            Err(e) => return Err(Refusal::unreadable("video", format!("{input}: {e}"))),
        };
        crate::stageclock::mark("video.decode");
        if slots.is_empty() {
            continue;
        }
        rgb.resize(w * h * 3, 0);
        let (stride_y, stride_c) = frame.strides();
        color::yuv420p_to_rgb24(&frame.y, &frame.u, &frame.v, w, h, stride_y, stride_c, choice.matrix, choice.range, &mut rgb);
        let (bw, bh, buf) = match width {
            Some(max_w) if max_w as usize > 0 && (max_w as usize) < w => {
                let (nw, nh, b) = shrink(&rgb, w, h, max_w as usize);
                notes.push(format!("scaled {}x{} to {}x{} with a box average", w, h, nw, nh));
                (nw, nh, b)
            }
            _ => (w, h, rgb.clone()),
        };
        crate::stageclock::mark("video.colour");
        for &slot in slots {
            let path = std::path::Path::new(out_dir).join(format!("frame-{:03}.{}", slot + 1, fmt));
            let path = path.to_string_lossy().to_string();
            let pix = crate::pix::Pix::Rgb8(
                crate::pix::Rgb8::from_raw(bw as u32, bh as u32, buf.clone())
                    .ok_or_else(|| Refusal::write_failed(format!("{path}: the frame is not {bw}x{bh} RGB")))?,
            );
            crate::imgconv::write_pix(&pix, &path, quality)?;
            crate::stageclock::mark("video.encode");
            files[slot] = path;
            made += 1;
        }
    }
    if made < files.len() {
        let missing: Vec<String> = files.iter().enumerate()
            .filter(|(_, f)| f.is_empty())
            .map(|(i, _)| format!("{}", i + 1))
            .collect();
        return Err(Refusal::unreadable(
            "video",
            format!("{input}: no frame for frame slot(s) {}; the track ended earlier than its own timing said",
                missing.join(", ")),
        ));
    }
    notes.dedup();
    Ok(Frames::Ours { files, notes })
}

fn shrink(rgb: &[u8], w: usize, h: usize, max_w: usize) -> (usize, usize, Vec<u8>) {
    let nw = max_w.max(1).min(w);
    let nh = ((h * nw) + w / 2) / w;
    let nh = nh.max(1);
    let mut out = vec![0u8; nw * nh * 3];
    for y in 0..nh {
        let y0 = y * h / nh;
        let y1 = ((y + 1) * h).div_ceil(nh).min(h).max(y0 + 1);
        for x in 0..nw {
            let x0 = x * w / nw;
            let x1 = ((x + 1) * w).div_ceil(nw).min(w).max(x0 + 1);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let o = (yy * w + xx) * 3;
                    r += rgb[o] as u32;
                    g += rgb[o + 1] as u32;
                    b += rgb[o + 2] as u32;
                    n += 1;
                }
            }
            let o = (y * nw + x) * 3;
            let d = n.max(1);
            out[o] = ((r + d / 2) / d) as u8;
            out[o + 1] = ((g + d / 2) / d) as u8;
            out[o + 2] = ((b + d / 2) / d) as u8;
        }
    }
    (nw, nh, out)
}
