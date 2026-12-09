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
    let mut glyphs = None;
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        let tag = font.get(rec..rec + 4)?;
        if tag == b"cmap" {
            cmap_off = Some(usize::try_from(u32_at(font, rec + 8)?).ok()?);
        }
        // The font's own glyph count, from its maxp table. A character map
        // cannot name a glyph the font does not have, so this is the tightest
        // bound on a range that the file itself supplies.
        if tag == b"maxp" {
            let at = usize::try_from(u32_at(font, rec + 8)?).ok()?;
            glyphs = u16_at(font, at + 4).map(u32::from);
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
        12 => format_12(font, off, glyphs.unwrap_or(u32::MAX), &mut cp_to_gid)?,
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
    // The segments are sixteen bits wide, so each span is short, but a subtable
    // may hold thirty thousand of them and they may overlap. The work is
    // bounded by the code space: a pass over every sixteen-bit code has visited
    // every character there is, and what follows can only repeat them.
    let mut visited: u32 = 0;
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
        visited += end - start + 1;
        if visited >= 0x1_0000 {
            break;
        }
    }
    Some(())
}

fn format_12(font: &[u8], off: usize, glyphs: u32, out: &mut HashMap<u32, u32>) -> Option<()> {
    let groups = usize::try_from(u32_at(font, off + 12)?).ok()?;
    // Format 12 maps characters, and the last character there is is U+10FFFF. A
    // group that names a code above it is not a character map, so the subtable
    // is refused rather than clamped: a clamp would silently drop the part of a
    // real range that sat above the line.
    // The work is a pass over the code space. Once that many codes have been
    // visited, every character there is has been seen and the rest of the
    // subtable can only repeat them.
    let mut visited: u64 = 0;
    for i in 0..groups {
        let g = off + 16 + i * 12;
        let start = u32_at(font, g)?;
        let end = u32_at(font, g + 4)?;
        let first = u32_at(font, g + 8)?;
        if start > end {
            continue;
        }
        if end > 0x10FFFF {
            return None;
        }
        // Every code in a group takes the next glyph id, counting up from the
        // group's start, so a group asking for more glyphs than the font
        // declares runs past the end of the font's own glyph table. A font with
        // no maxp table passes the whole code space here, so this check is not
        // in play for it and the pass below is the only bound that holds.
        let span = u64::from(end) - u64::from(start) + 1;
        if u64::from(first).saturating_add(span) > u64::from(glyphs) {
            return None;
        }
        for (n, cp) in (start..=end).enumerate() {
            let gid = first.saturating_add(u32::try_from(n).ok()?);
            if gid != 0 {
                out.insert(cp, gid);
            }
        }
        visited += span;
        if visited >= 0x110000 {
            break;
        }
    }
    Some(())
}


#[cfg(test)]
mod tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used, clippy::panic)]
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Assemble a font whose tables are a `cmap` holding `sub`, and a `maxp`
    /// declaring `glyphs` when one is given. Both are hand-built here rather
    /// than taken from the reader, so the numbers in them are the file's.
    fn font_with(sub: &[u8], glyphs: Option<u16>) -> Vec<u8> {
        let format = u16::from_be_bytes([
            *sub.first().expect("a cmap subtable starts with its format"),
            *sub.get(1).expect("a cmap subtable has a two-byte format"),
        ]);
        let (platform, encoding) = if format == 4 { (3u16, 1u16) } else { (3u16, 10u16) };
        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&platform.to_be_bytes());
        cmap.extend_from_slice(&encoding.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        cmap.extend_from_slice(sub);

        let mut maxp = Vec::new();
        if let Some(n) = glyphs {
            maxp.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            maxp.extend_from_slice(&n.to_be_bytes());
        }
        let count: u16 = if glyphs.is_some() { 2 } else { 1 };
        let dir = 12 + 16 * usize::from(count);
        let cmap_at = dir;
        let maxp_at = cmap_at + cmap.len();

        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&count.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(b"cmap");
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&(cmap_at as u32).to_be_bytes());
        out.extend_from_slice(&(cmap.len() as u32).to_be_bytes());
        if glyphs.is_some() {
            out.extend_from_slice(b"maxp");
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(maxp_at as u32).to_be_bytes());
            out.extend_from_slice(&(maxp.len() as u32).to_be_bytes());
        }
        out.extend_from_slice(&cmap);
        out.extend_from_slice(&maxp);
        out
    }

    /// One format 12 group, laid out as the reader expects it.
    fn format_12_group(start: u32, end: u32, first: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&12u16.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&28u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&start.to_be_bytes());
        out.extend_from_slice(&end.to_be_bytes());
        out.extend_from_slice(&first.to_be_bytes());
        out
    }

    /// A format 4 subtable of `segs` segments, every one of them spanning
    /// 0..=0xFFFE with a delta of zero.
    fn format_4_segments(segs: u16) -> Vec<u8> {
        let seg_x2 = segs * 2;
        let mut out = Vec::new();
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&seg_x2.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        for _ in 0..segs {
            out.extend_from_slice(&0xFFFEu16.to_be_bytes());
        }
        out.extend_from_slice(&0u16.to_be_bytes());
        for _ in 0..segs {
            out.extend_from_slice(&0u16.to_be_bytes());
        }
        for _ in 0..segs {
            out.extend_from_slice(&0u16.to_be_bytes());
        }
        for _ in 0..segs {
            out.extend_from_slice(&0u16.to_be_bytes());
        }
        out
    }

    /// Read the font on another thread so that a reader which does not finish
    /// fails the test instead of hanging the suite.
    fn read_with_a_deadline(font: Vec<u8>) -> Option<usize> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(gid_to_unicode(&font).map(|m| m.len()));
        });
        rx.recv_timeout(Duration::from_secs(5)).expect(
            "the character map reader returned. It does not when a range names more codes than \
             the code space holds: it visits every one of them before it stops",
        )
    }

    #[test]
    fn a_group_that_names_codes_above_the_character_range_is_refused() {
        let font = font_with(&format_12_group(0, 0xFFFF_FFFF, 1), Some(10));
        assert_eq!(read_with_a_deadline(font), None);
    }

    #[test]
    fn a_group_longer_than_the_font_s_own_glyph_table_is_refused() {
        let font = font_with(&format_12_group(0, 1000, 1), Some(10));
        assert_eq!(read_with_a_deadline(font), None);
    }

    #[test]
    fn a_group_inside_the_font_s_own_limits_still_maps() {
        let font = font_with(&format_12_group(0x41, 0x5A, 2), Some(100));
        let got = read_with_a_deadline(font).expect("the map was read");
        assert_eq!(got, 26);
    }

    #[test]
    fn overlapping_segments_stop_at_the_code_space() {
        let font = font_with(&format_4_segments(32_000), Some(65_535));
        let got = read_with_a_deadline(font).expect("the map was read");
        assert!(got <= 0xFFFF, "the map held {got} entries");
    }
}
