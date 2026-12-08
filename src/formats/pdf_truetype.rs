






use std::collections::HashMap;

fn u16_at(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off + 2)?;
    Some(u16::from_be_bytes([*b.first()?, *b.get(1)?]))
}

fn u32_at(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_be_bytes([*b.first()?, *b.get(1)?, *b.get(2)?, *b.get(3)?]))
}






pub(crate) fn gid_to_unicode(font: &[u8]) -> Option<HashMap<u32, u32>> {
    let num_tables = usize::from(u16_at(font, 4)?);
    let mut cmap_off = None;
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if font.get(rec..rec + 4)? == b"cmap" {
            cmap_off = Some(usize::try_from(u32_at(font, rec + 8)?).ok()?);
            break;
        }
    }
    let cmap_off = cmap_off?;
    let subtables = usize::from(u16_at(font, cmap_off + 2)?);
    
    let mut best: Option<(u8, usize, u16)> = None;
    for i in 0..subtables {
        let rec = cmap_off + 4 + i * 8;
        let (pid, eid) = (u16_at(font, rec)?, u16_at(font, rec + 2)?);
        let off = cmap_off + usize::try_from(u32_at(font, rec + 4)?).ok()?;
        let fmt = u16_at(font, off)?;
        let rank = match (pid, eid, fmt) {
            (3, 10, 12) => 0u8,
            (3, 1, 4) => 1,
            (0, _, 12) => 2,
            (0, _, 4) => 3,
            (_, _, 12) => 4,
            (_, _, 4) => 5,
            _ => continue,
        };
        if best.is_none_or(|(r, _, _)| rank < r) {
            best = Some((rank, off, fmt));
        }
    }
    let (_, off, fmt) = best?;
    let mut cp_to_gid: HashMap<u32, u32> = HashMap::new();
    match fmt {
        4 => format_4(font, off, &mut cp_to_gid)?,
        12 => format_12(font, off, &mut cp_to_gid)?,
        _ => return None,
    }
    if cp_to_gid.is_empty() {
        return None;
    }
    let mut gid_to_cp: HashMap<u32, u32> = HashMap::with_capacity(cp_to_gid.len());
    for (cp, gid) in cp_to_gid {
        gid_to_cp.entry(gid).or_insert(cp);
    }
    Some(gid_to_cp)
}


fn format_4(font: &[u8], off: usize, out: &mut HashMap<u32, u32>) -> Option<()> {
    let seg_x2 = usize::from(u16_at(font, off + 6)?);
    let segs = seg_x2 / 2;
    let ends = off + 14;
    let starts = ends + seg_x2 + 2;
    let deltas = starts + seg_x2;
    let ranges = deltas + seg_x2;
    for i in 0..segs {
        let end = u32::from(u16_at(font, ends + i * 2)?);
        let start = u32::from(u16_at(font, starts + i * 2)?);
        let delta = u32::from(u16_at(font, deltas + i * 2)?);
        let range = u32::from(u16_at(font, ranges + i * 2)?);
        if start > end {
            continue;
        }
        for cp in start..=end {
            if cp == 0xFFFF {
                break;
            }
            let gid = if range == 0 {
                (cp + delta) & 0xFFFF
            } else {
                
                let addr = ranges + i * 2 + usize::try_from(range).ok()? + usize::try_from(cp - start).ok()? * 2;
                match u16_at(font, addr) {
                    Some(0) | None => 0,
                    Some(g) => (u32::from(g) + delta) & 0xFFFF,
                }
            };
            if gid != 0 {
                out.insert(cp, gid);
            }
        }
    }
    Some(())
}


fn format_12(font: &[u8], off: usize, out: &mut HashMap<u32, u32>) -> Option<()> {
    let groups = usize::try_from(u32_at(font, off + 12)?).ok()?;
    for i in 0..groups {
        let g = off + 16 + i * 12;
        let start = u32_at(font, g)?;
        let end = u32_at(font, g + 4)?;
        let first = u32_at(font, g + 8)?;
        if start > end {
            continue;
        }
        for (n, cp) in (start..=end).enumerate() {
            let gid = first.saturating_add(u32::try_from(n).ok()?);
            if gid != 0 {
                out.insert(cp, gid);
            }
        }
    }
    Some(())
}
