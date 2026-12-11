use std::collections::BTreeSet;

use crate::font_parse::{be16, Font};

pub struct Subset {
    pub program: Vec<u8>,
    
    pub kept: BTreeSet<u16>,
}

pub fn subset(data: &[u8], keep: &[(u16, char)]) -> Result<Subset, String> {
    let f = Font::parse(data)?;
    if f.is_cff() {
        
        return Err("font_subset: a CFF font cannot be subset into glyf".into());
    }
    let num_glyphs = f.num_glyphs();
    let mut kept: BTreeSet<u16> = BTreeSet::new();
    
    kept.insert(0);
    for (gid, _) in keep {
        if *gid >= num_glyphs {
            return Err(format!("glyph {} is past the font's {} glyphs", gid, num_glyphs));
        }
        kept.insert(*gid);
    }
    
    let mut stack: Vec<u16> = kept.iter().copied().collect();
    while let Some(g) = stack.pop() {
        for c in components(&f, g)? {
            if c >= num_glyphs {
                return Err(format!(
                    "glyph {} is built from glyph {}, past the font's {} glyphs",
                    g, c, num_glyphs
                ));
            }
            if kept.insert(c) {
                stack.push(c);
            }
        }
    }

    let mut glyf: Vec<u8> = Vec::new();
    let mut loca: Vec<u32> = Vec::with_capacity(num_glyphs as usize + 1);
    for g in 0..num_glyphs {
        loca.push(glyf.len() as u32);
        if kept.contains(&g) {
            glyf.extend_from_slice(f.glyph_data(g));
            while !glyf.len().is_multiple_of(4) {
                glyf.push(0);
            }
        }
    }
    loca.push(glyf.len() as u32);
    let short = glyf.len() / 2 < 0x10000;
    let mut loca_bytes = Vec::with_capacity(loca.len() * if short { 2 } else { 4 });
    for o in &loca {
        if short {
            loca_bytes.extend_from_slice(&((o / 2) as u16).to_be_bytes());
        } else {
            loca_bytes.extend_from_slice(&o.to_be_bytes());
        }
    }

    let mut head = f.table(b"head").ok_or("font: no head table")?.to_vec();
    if head.len() < 54 {
        return Err("font: the head table is shorter than 54 bytes".into());
    }
    head[50..52].copy_from_slice(&(if short { 0i16 } else { 1i16 }).to_be_bytes());
    
    head[8..12].copy_from_slice(&0u32.to_be_bytes());

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"head", head),
        (*b"hhea", f.table(b"hhea").ok_or("font: no hhea table")?.to_vec()),
        (*b"maxp", f.table(b"maxp").ok_or("font: no maxp table")?.to_vec()),
        (*b"hmtx", f.table(b"hmtx").ok_or("font: no hmtx table")?.to_vec()),
        (*b"loca", loca_bytes),
        (*b"glyf", glyf),
        (*b"cmap", cmap_table(&cmap_segments(keep, &kept))?),
        (*b"post", post_v3()),
    ];
    
    for t in [b"name", b"OS/2", b"cvt ", b"fpgm", b"prep", b"gasp"] {
        if let Some(b) = f.table(t) {
            tables.push((*t, b.to_vec()));
        }
    }

    let program = assemble(tables);
    Ok(Subset { program, kept })
}

fn components(f: &Font, gid: u16) -> Result<Vec<u16>, String> {
    let b = f.glyph_data(gid);
    if b.len() < 10 {
        return Ok(Vec::new());
    }
    let contours = be16(b, 0).ok_or("glyph: short header")? as i16;
    if contours >= 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut p = 10usize;
    loop {
        let truncated = || format!("glyph {}: the record ends inside its component list", gid);
        let flags = be16(b, p).ok_or_else(truncated)?;
        out.push(be16(b, p + 2).ok_or_else(truncated)?);
        p += 4;
        
        p += if flags & 0x0001 != 0 { 4 } else { 2 };
        if flags & 0x0008 != 0 {
            p += 2;
        } else if flags & 0x0040 != 0 {
            p += 4;
        } else if flags & 0x0080 != 0 {
            p += 8;
        }
        if flags & 0x0020 == 0 {
            
            break;
        }
    }
    Ok(out)
}

fn cmap_segments(keep: &[(u16, char)], kept: &BTreeSet<u16>) -> Vec<(u16, u16, i32)> {
    let mut pairs: Vec<(u32, u16)> = Vec::new();
    for (gid, ch) in keep {
        let cp = *ch as u32;
        if cp == 0 || cp > 0xffff || !kept.contains(gid) {
            continue;
        }
        pairs.push((cp, *gid));
    }
    pairs.sort();
    pairs.dedup_by_key(|(cp, _)| *cp);

    let mut segs: Vec<(u16, u16, i32)> = Vec::new();
    for (cp, gid) in &pairs {
        let (cp, gid) = (*cp as u16, *gid as i32);
        let delta = gid - cp as i32;
        match segs.last_mut() {
            Some((_, end, d)) if (*end as u32) + 1 == cp as u32 && *d == delta => *end = cp,
            _ => segs.push((cp, cp, delta)),
        }
    }
    segs.push((0xffff, 0xffff, 1));
    segs
}

/// The most segments a cmap format 4 subtable can state. Its `length` field is a
/// u16 covering 16 bytes of header plus 8 bytes per segment, so
/// 16 + 8 * segments <= 65 535. `segCountX2` is a u16 too, but it only bounds the
/// count at 32 767, which is the looser number and the one that let `n * 2`
/// overflow: the field that states the whole size is the tighter bound.
const MAX_CMAP_SEGMENTS: usize = (u16::MAX as usize - 16) / 8;

fn cmap_table(segs: &[(u16, u16, i32)]) -> Result<Vec<u8>, String> {
    if segs.len() > MAX_CMAP_SEGMENTS {
        return Err(format!(
            "font: this subset needs {} cmap segments and a format 4 subtable states its own size in a u16, which holds at most {MAX_CMAP_SEGMENTS}",
            segs.len()
        ));
    }
    let n = segs.len() as u16;
    let mut sub: Vec<u8> = Vec::with_capacity(16 + n as usize * 8);
    let len = 16 + n as usize * 8;
    sub.extend_from_slice(&4u16.to_be_bytes());
    sub.extend_from_slice(&(len as u16).to_be_bytes());
    sub.extend_from_slice(&0u16.to_be_bytes()); 
    sub.extend_from_slice(&(n * 2).to_be_bytes());
    let mut entry_selector = 0u16;
    while entry_selector < 15 && (2u16 << entry_selector) <= n {
        entry_selector += 1;
    }
    let search_range = (1u16 << entry_selector) * 2;
    sub.extend_from_slice(&search_range.to_be_bytes());
    sub.extend_from_slice(&entry_selector.to_be_bytes());
    sub.extend_from_slice(&(n * 2 - search_range).to_be_bytes());
    for (_, end, _) in segs {
        sub.extend_from_slice(&end.to_be_bytes());
    }
    sub.extend_from_slice(&0u16.to_be_bytes()); 
    for (start, _, _) in segs {
        sub.extend_from_slice(&start.to_be_bytes());
    }
    for (_, _, delta) in segs {
        
        sub.extend_from_slice(&((*delta & 0xffff) as u16).to_be_bytes());
    }
    for _ in segs {
        sub.extend_from_slice(&0u16.to_be_bytes()); 
    }

    let mut out = Vec::with_capacity(12 + sub.len());
    out.extend_from_slice(&0u16.to_be_bytes()); 
    out.extend_from_slice(&1u16.to_be_bytes()); 
    out.extend_from_slice(&3u16.to_be_bytes()); 
    out.extend_from_slice(&1u16.to_be_bytes()); 
    out.extend_from_slice(&12u32.to_be_bytes());
    out.extend_from_slice(&sub);
    Ok(out)
}

fn post_v3() -> Vec<u8> {
    let mut v = vec![0u8; 32];
    v[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
    v
}

fn assemble(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|a| a.0);
    let n = tables.len() as u16;
    let mut entry_selector = 0u16;
    while entry_selector < 15 && (2u16 << entry_selector) <= n {
        entry_selector += 1;
    }
    let search_range = (1u16 << entry_selector) * 16;

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&(n * 16 - search_range).to_be_bytes());

    let mut offset = 12 + 16 * n as usize;
    let mut head_offset = 0usize;
    for (tag, body) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(body).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_offset = offset;
        }
        offset += body.len() + (4 - body.len() % 4) % 4;
    }
    for (_, body) in &tables {
        out.extend_from_slice(body);
        for _ in 0..(4 - body.len() % 4) % 4 {
            out.push(0);
        }
    }

    let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_offset + 8..head_offset + 12].copy_from_slice(&adjustment.to_be_bytes());
    out
}

fn checksum(b: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut i = 0;
    while i < b.len() {
        let mut w = [0u8; 4];
        let n = (b.len() - i).min(4);
        w[..n].copy_from_slice(&b[i..i + n]);
        sum = sum.wrapping_add(u32::from_be_bytes(w));
        i += 4;
    }
    sum
}

#[cfg(test)]
mod cmap_bound_tests {
    use super::*;

    fn pairs(n: u32) -> Vec<(u16, char)> {
        (0..n).map(|i| ((i as u16) + 1, char::from_u32(0x100 + i * 2).unwrap())).collect()
    }

    /// The bound is the `length` field, not the width of the count: format 4
    /// states 16 + 8 * segments bytes in a u16, so 8 189 segments is the most it
    /// can say, and 8 190 used to be written with a length field that had
    /// wrapped (`left: 1, right: 65556`) and `segCountX2` that had overflowed.
    #[test]
    fn a_cmap_of_more_segments_than_the_format_can_state_is_refused() {
        let keep = pairs(8190);
        let kept: BTreeSet<u16> = keep.iter().map(|(gid, _)| *gid).collect();
        let err = cmap_table(&cmap_segments(&keep, &kept)).expect_err("8 190 segments do not fit the format's u16 length");
        assert!(err.contains("8189"), "the refusal has to name the bound it holds to: {err}");
    }

    #[test]
    fn a_cmap_at_the_bound_states_its_own_size() {
        let keep = pairs(8188);
        let kept: BTreeSet<u16> = keep.iter().map(|(gid, _)| *gid).collect();
        let segs = cmap_segments(&keep, &kept);
        assert_eq!(segs.len(), 8189, "the terminator is a segment too, so 8 188 pairs make 8 189");
        let table = cmap_table(&segs).expect("8 189 segments are the most the format can state");
        let stated = u16::from_be_bytes([table[14], table[15]]) as usize;
        assert_eq!(stated, 16 + segs.len() * 8, "the length field states the subtable: header plus 8 bytes a segment");
        assert_eq!(stated, table.len() - 12, "and the subtable is the table without the 12 bytes that name it");
    }
}
