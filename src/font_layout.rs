use crate::font_parse::{be16, Font};

#[derive(Debug, Clone, PartialEq)]
pub struct LangSys {
    pub required: Option<u16>,
    pub features: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub tag: [u8; 4],
    pub default: Option<LangSys>,
    pub langs: Vec<([u8; 4], LangSys)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub tag: [u8; 4],
    pub lookups: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lookup {
    pub kind: u16,
    pub flag: u16,
    pub mark_filtering_set: Option<u16>,
    pub subtables: u16,
    
    pub subtable_offsets: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub major: u16,
    pub minor: u16,
    pub scripts: Vec<Script>,
    pub features: Vec<Feature>,
    pub lookups: Vec<Lookup>,
}

fn tag_at(d: &[u8], o: usize) -> Option<[u8; 4]> {
    let s = d.get(o..o + 4)?;
    Some([s[0], s[1], s[2], s[3]])
}

fn langsys_at(d: &[u8], o: usize) -> Result<LangSys, String> {
    
    let _lookup_order = be16(d, o).ok_or("langsys: short record")?;
    let required = match be16(d, o + 2).ok_or("langsys: no required index")? {
        0xFFFF => None,
        v => Some(v),
    };
    let count = be16(d, o + 4).ok_or("langsys: no feature count")?;
    let mut features = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        features.push(be16(d, o + 6 + i * 2).ok_or("langsys: short feature array")?);
    }
    Ok(LangSys { required, features })
}

impl Layout {
    pub fn parse(data: &[u8]) -> Result<Layout, String> {
        let major = be16(data, 0).ok_or("layout: short header")?;
        let minor = be16(data, 2).ok_or("layout: short header")?;
        if major != 1 {
            return Err(format!("layout: version {major}.{minor} is not supported"));
        }
        let script_list = be16(data, 4).ok_or("layout: no script list offset")? as usize;
        let feature_list = be16(data, 6).ok_or("layout: no feature list offset")? as usize;
        let lookup_list = be16(data, 8).ok_or("layout: no lookup list offset")? as usize;

        let mut scripts = Vec::new();
        let count = be16(data, script_list).ok_or("script list: no count")?;
        for i in 0..count as usize {
            let rec = script_list + 2 + i * 6;
            let tag = tag_at(data, rec).ok_or("script list: short record")?;
            let off = be16(data, rec + 4).ok_or("script list: no offset")? as usize;
            let s = script_list + off;
            let default_off = be16(data, s).ok_or("script: no default offset")? as usize;
            let lang_count = be16(data, s + 2).ok_or("script: no lang count")?;
            let default = if default_off == 0 {
                None
            } else {
                Some(langsys_at(data, s + default_off)?)
            };
            let mut langs = Vec::with_capacity(lang_count as usize);
            for j in 0..lang_count as usize {
                let rec = s + 4 + j * 6;
                let ltag = tag_at(data, rec).ok_or("script: short lang record")?;
                let loff = be16(data, rec + 4).ok_or("script: no lang offset")? as usize;
                langs.push((ltag, langsys_at(data, s + loff)?));
            }
            scripts.push(Script {
                tag,
                default,
                langs,
            });
        }

        let mut features = Vec::new();
        let count = be16(data, feature_list).ok_or("feature list: no count")?;
        for i in 0..count as usize {
            let rec = feature_list + 2 + i * 6;
            let tag = tag_at(data, rec).ok_or("feature list: short record")?;
            let off = be16(data, rec + 4).ok_or("feature list: no offset")? as usize;
            let f = feature_list + off;
            let _params = be16(data, f).ok_or("feature: no params offset")?;
            let n = be16(data, f + 2).ok_or("feature: no lookup count")?;
            let mut lookups = Vec::with_capacity(n as usize);
            for k in 0..n as usize {
                lookups.push(be16(data, f + 4 + k * 2).ok_or("feature: short lookup array")?);
            }
            features.push(Feature { tag, lookups });
        }

        let mut lookups = Vec::new();
        let count = be16(data, lookup_list).ok_or("lookup list: no count")?;
        for i in 0..count as usize {
            let off = be16(data, lookup_list + 2 + i * 2).ok_or("lookup list: no offset")? as usize;
            let l = lookup_list + off;
            let kind = be16(data, l).ok_or("lookup: no type")?;
            let flag = be16(data, l + 2).ok_or("lookup: no flag")?;
            let subtables = be16(data, l + 4).ok_or("lookup: no subtable count")?;
            
            let mark_filtering_set = if flag & 0x0010 != 0 {
                Some(be16(data, l + 6 + subtables as usize * 2).ok_or("lookup: no mark filtering set")?)
            } else {
                None
            };
            let mut subtable_offsets = Vec::with_capacity(subtables as usize);
            for k in 0..subtables as usize {
                let off = be16(data, l + 6 + k * 2).ok_or("lookup: short subtable array")?;
                subtable_offsets.push(l + off as usize);
            }
            lookups.push(Lookup {
                kind,
                flag,
                mark_filtering_set,
                subtables,
                subtable_offsets,
            });
        }

        Ok(Layout {
            major,
            minor,
            scripts,
            features,
            lookups,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClassDef {
    pub ranges: Vec<(u16, u16, u16)>,
}

impl ClassDef {
    pub fn class_of(&self, gid: u16) -> u16 {
        for &(start, end, class) in &self.ranges {
            if gid >= start && gid <= end {
                return class;
            }
        }
        0
    }

    fn parse(d: &[u8], o: usize) -> Result<ClassDef, String> {
        let format = be16(d, o).ok_or("class def: no format")?;
        let mut ranges = Vec::new();
        match format {
            1 => {
                let start = be16(d, o + 2).ok_or("class def: no start glyph")?;
                let count = be16(d, o + 4).ok_or("class def: no glyph count")?;
                for i in 0..count {
                    let class = be16(d, o + 6 + i as usize * 2).ok_or("class def: short array")?;
                    if class != 0 {
                        let g = start as u32 + i as u32;
                        if g <= u16::MAX as u32 {
                            ranges.push((g as u16, g as u16, class));
                        }
                    }
                }
            }
            2 => {
                let count = be16(d, o + 2).ok_or("class def: no range count")?;
                for i in 0..count as usize {
                    let r = o + 4 + i * 6;
                    let start = be16(d, r).ok_or("class def: short range")?;
                    let end = be16(d, r + 2).ok_or("class def: short range")?;
                    let class = be16(d, r + 4).ok_or("class def: short range")?;
                    if class != 0 {
                        ranges.push((start, end, class));
                    }
                }
            }
            f => return Err(format!("class def: format {f} is not supported")),
        }
        Ok(ClassDef { ranges })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gdef {
    pub major: u16,
    pub minor: u16,
    pub glyph_classes: ClassDef,
    pub mark_attach_classes: ClassDef,
    pub has_attach_list: bool,
    pub has_lig_caret_list: bool,
    
    pub mark_sets: Vec<Vec<u16>>,
}

impl Gdef {
    pub fn parse(data: &[u8]) -> Result<Gdef, String> {
        let major = be16(data, 0).ok_or("gdef: short header")?;
        let minor = be16(data, 2).ok_or("gdef: short header")?;
        if major != 1 {
            return Err(format!("gdef: version {major}.{minor} is not supported"));
        }
        let glyph_class_off = be16(data, 4).ok_or("gdef: no glyph class offset")? as usize;
        let attach_off = be16(data, 6).ok_or("gdef: no attach list offset")? as usize;
        let lig_caret_off = be16(data, 8).ok_or("gdef: no lig caret offset")? as usize;
        let mark_attach_off = be16(data, 10).ok_or("gdef: no mark attach offset")? as usize;
        let glyph_classes = if glyph_class_off == 0 {
            ClassDef::default()
        } else {
            ClassDef::parse(data, glyph_class_off)?
        };
        let mark_attach_classes = if mark_attach_off == 0 {
            ClassDef::default()
        } else {
            ClassDef::parse(data, mark_attach_off)?
        };
        let mark_sets = if minor >= 2 {
            let off = be16(data, 12).ok_or("gdef: no mark glyph sets offset")? as usize;
            if off == 0 {
                Vec::new()
            } else {
                let format = be16(data, off).ok_or("gdef: no mark glyph set format")?;
                if format != 1 {
                    return Err(format!("gdef: mark glyph set format {format} is not supported"));
                }
                let count = be16(data, off + 2).ok_or("gdef: no mark glyph set count")? as usize;
                let mut sets = Vec::with_capacity(count);
                for i in 0..count {
                    let at = off + 4 + i * 4;
                    
                    let hi = be16(data, at).ok_or("gdef: short mark glyph set offsets")? as usize;
                    let lo = be16(data, at + 2).ok_or("gdef: short mark glyph set offsets")? as usize;
                    let cov = (hi << 16) | lo;
                    
                    sets.push(if cov == 0 { Vec::new() } else { coverage(data, off + cov)? });
                }
                sets
            }
        } else {
            Vec::new()
        };
        Ok(Gdef {
            major,
            minor,
            glyph_classes,
            mark_attach_classes,
            has_attach_list: attach_off != 0,
            has_lig_caret_list: lig_caret_off != 0,
            mark_sets,
        })
    }

    pub fn glyph_class(&self, gid: u16) -> u16 {
        self.glyph_classes.class_of(gid)
    }

    pub fn mark_attach_class(&self, gid: u16) -> u16 {
        self.mark_attach_classes.class_of(gid)
    }
}

pub struct FontLayout {
    pub gdef: Option<Gdef>,
    pub gsub: Option<Layout>,
    pub gpos: Option<Layout>,
    /// The mark-attachment indexes, built once here because parse is the one
    /// place the font's table bytes are guaranteed alive. Keyed by subtable
    /// offset and kind: no pointer, and no interior mutability, so a shared
    /// FontLayout stays Sync.
    pub mark_indexes: crate::shaper_gpos::FaceMarkIndexes,
}

impl FontLayout {
    pub fn parse(font: &Font) -> Result<FontLayout, String> {
        let gdef = match font.table(b"GDEF") {
            None => None,
            Some(d) => Some(Gdef::parse(d)?),
        };
        let gsub = match font.table(b"GSUB") {
            None => None,
            Some(d) => Some(Layout::parse(d)?),
        };
        let gpos = match font.table(b"GPOS") {
            None => None,
            Some(d) => Some(Layout::parse(d)?),
        };
        let mark_indexes = match (font.table(b"GPOS"), gpos.as_ref()) {
            (Some(data), Some(layout)) => crate::shaper_gpos::face_mark_indexes(data, layout),
            _ => Default::default(),
        };
        Ok(FontLayout {
            gdef,
            gsub,
            gpos,
            mark_indexes,
        })
    }
}

pub fn coverage(data: &[u8], o: usize) -> Result<Vec<u16>, String> {
    let format = be16(data, o).ok_or("coverage: no format")?;
    let mut out = Vec::new();
    match format {
        1 => {
            let count = be16(data, o + 2).ok_or("coverage: no count")?;
            for i in 0..count as usize {
                out.push(be16(data, o + 4 + i * 2).ok_or("coverage: short array")?);
            }
        }
        2 => {
            let count = be16(data, o + 2).ok_or("coverage: no range count")?;
            let mut slots: Vec<Option<u16>> = Vec::new();
            for i in 0..count as usize {
                let r = o + 4 + i * 6;
                let start = be16(data, r).ok_or("coverage: short range")?;
                let end = be16(data, r + 2).ok_or("coverage: short range")?;
                let index = be16(data, r + 4).ok_or("coverage: short range")? as usize;
                if end < start {
                    return Err(format!("coverage: range {start}..{end} is inverted"));
                }
                for g in start..=end {
                    let at = index + (g - start) as usize;
                    if slots.len() <= at {
                        slots.resize(at + 1, None);
                    }
                    slots[at] = Some(g);
                }
            }
            for (i, g) in slots.iter().enumerate() {
                out.push(g.ok_or_else(|| format!("coverage: index {i} is not covered"))?);
            }
        }
        f => return Err(format!("coverage: format {f} is not supported")),
    }
    Ok(out)
}

pub fn single_subst(data: &[u8], sub: usize) -> Result<Vec<(u16, u16)>, String> {
    let format = be16(data, sub).ok_or("single subst: no format")?;
    let cov_off = be16(data, sub + 2).ok_or("single subst: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let mut out = Vec::with_capacity(covered.len());
    match format {
        1 => {
            let delta = be16(data, sub + 4).ok_or("single subst: no delta")? as i16 as i32;
            for g in covered {
                let to = (g as i32 + delta).rem_euclid(65536) as u16;
                out.push((g, to));
            }
        }
        2 => {
            let count = be16(data, sub + 4).ok_or("single subst: no count")?;
            if count as usize != covered.len() {
                return Err(format!(
                    "single subst: coverage has {} glyphs but there are {count} substitutes",
                    covered.len()
                ));
            }
            for (i, g) in covered.into_iter().enumerate() {
                let to = be16(data, sub + 6 + i * 2).ok_or("single subst: short array")?;
                out.push((g, to));
            }
        }
        f => return Err(format!("single subst: format {f} is not supported")),
    }
    Ok(out)
}

pub fn ligature_subst(data: &[u8], sub: usize) -> Result<Vec<(u16, Vec<u16>, u16)>, String> {
    let format = be16(data, sub).ok_or("ligature subst: no format")?;
    if format != 1 {
        return Err(format!("ligature subst: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("ligature subst: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let set_count = be16(data, sub + 4).ok_or("ligature subst: no set count")?;
    if set_count as usize != covered.len() {
        return Err(format!(
            "ligature subst: coverage has {} glyphs but there are {set_count} sets",
            covered.len()
        ));
    }
    let mut out = Vec::new();
    for (i, first) in covered.into_iter().enumerate() {
        let set_off = be16(data, sub + 6 + i * 2).ok_or("ligature subst: no set offset")? as usize;
        let set = sub + set_off;
        let lig_count = be16(data, set).ok_or("ligature set: no count")?;
        for j in 0..lig_count as usize {
            let lig_off = be16(data, set + 2 + j * 2).ok_or("ligature set: no offset")? as usize;
            let lig = set + lig_off;
            let glyph = be16(data, lig).ok_or("ligature: no glyph")?;
            let comp_count = be16(data, lig + 2).ok_or("ligature: no component count")?;
            if comp_count == 0 {
                return Err("ligature: zero component count".to_string());
            }
            let mut comps = Vec::with_capacity(comp_count as usize - 1);
            for k in 1..comp_count as usize {
                comps.push(be16(data, lig + 4 + (k - 1) * 2).ok_or("ligature: short components")?);
            }
            out.push((first, comps, glyph));
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LookupRecord {
    pub sequence_index: u16,
    pub lookup_index: u16,
}

pub fn extension(data: &[u8], sub: usize) -> Result<(u16, usize), String> {
    let format = be16(data, sub).ok_or("extension: no format")?;
    if format != 1 {
        return Err(format!("extension: format {format} is not supported"));
    }
    let kind = be16(data, sub + 2).ok_or("extension: no type")?;
    if kind == 7 || kind == 9 {
        return Err(format!("extension: wraps type {kind}, which is itself an extension"));
    }
    
    let hi = be16(data, sub + 4).ok_or("extension: no offset")? as usize;
    let lo = be16(data, sub + 6).ok_or("extension: short offset")? as usize;
    let off = (hi << 16) | lo;
    Ok((kind, sub + off))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChainContext3 {
    pub backtrack: Vec<Vec<u16>>,
    pub input: Vec<Vec<u16>>,
    pub lookahead: Vec<Vec<u16>>,
    pub records: Vec<LookupRecord>,
}

pub fn chain_context3(data: &[u8], sub: usize) -> Result<ChainContext3, String> {
    let format = be16(data, sub).ok_or("chain context: no format")?;
    if format != 3 {
        return Err(format!("chain context: format {format} is not supported"));
    }
    let mut p = sub + 2;
    let read_coverages = |p: &mut usize| -> Result<Vec<Vec<u16>>, String> {
        let count = be16(data, *p).ok_or("chain context: no coverage count")?;
        *p += 2;
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let off = be16(data, *p + i * 2).ok_or("chain context: short coverage array")? as usize;
            out.push(coverage(data, sub + off)?);
        }
        *p += count as usize * 2;
        Ok(out)
    };
    let backtrack = read_coverages(&mut p)?;
    let input = read_coverages(&mut p)?;
    let lookahead = read_coverages(&mut p)?;
    let count = be16(data, p).ok_or("chain context: no record count")?;
    p += 2;
    let mut records = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let sequence_index = be16(data, p + i * 4).ok_or("chain context: short record")?;
        let lookup_index = be16(data, p + i * 4 + 2).ok_or("chain context: short record")?;
        records.push(LookupRecord {
            sequence_index,
            lookup_index,
        });
    }
    Ok(ChainContext3 {
        backtrack,
        input,
        lookahead,
        records,
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChainContext1 {
    pub covered: Vec<u16>,
    
    pub rule_sets: Vec<Vec<ChainContext3>>,
}

pub fn chain_context1(data: &[u8], sub: usize) -> Result<ChainContext1, String> {
    let format = be16(data, sub).ok_or("chain context 1: no format")?;
    if format != 1 {
        return Err(format!("chain context 1: format {format} has no glyph rule sets"));
    }
    let cov_off = be16(data, sub + 2).ok_or("chain context 1: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let count = be16(data, sub + 4).ok_or("chain context 1: no rule set count")? as usize;
    if count < covered.len() {
        return Err(format!(
            "chain context 1: coverage names {} first glyphs but the font writes {count} rule sets",
            covered.len()
        ));
    }
    let mut rule_sets = Vec::with_capacity(covered.len());
    for (i, first) in covered.iter().enumerate() {
        let off = be16(data, sub + 6 + i * 2).ok_or("chain context 1: short rule set array")? as usize;
        if off == 0 {
            rule_sets.push(Vec::new());
            continue;
        }
        let set = sub + off;
        let rules = be16(data, set).ok_or("chain context 1: no rule count")? as usize;
        let mut out = Vec::with_capacity(rules);
        for r in 0..rules {
            let roff = be16(data, set + 2 + r * 2).ok_or("chain context 1: short rule array")? as usize;
            out.push(chain_rule1(data, set + roff, *first)?);
        }
        rule_sets.push(out);
    }
    Ok(ChainContext1 { covered, rule_sets })
}

fn chain_rule1(data: &[u8], at: usize, first: u16) -> Result<ChainContext3, String> {
    let mut p = at;
    let read_glyphs = |p: &mut usize, what: &str| -> Result<Vec<u16>, String> {
        let n = be16(data, *p).ok_or_else(|| format!("chain context 1: no {what} count"))? as usize;
        *p += 2;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            out.push(
                be16(data, *p + i * 2).ok_or_else(|| format!("chain context 1: short {what} array"))?,
            );
        }
        *p += n * 2;
        Ok(out)
    };
    let backtrack = read_glyphs(&mut p, "backtrack")?;
    
    let input_count = be16(data, p).ok_or("chain context 1: no input count")? as usize;
    p += 2;
    if input_count == 0 {
        return Err("chain context 1: a rule whose input sequence is empty".to_string());
    }
    let listed = input_count - 1;
    let mut input = Vec::with_capacity(listed);
    for i in 0..listed {
        input.push(be16(data, p + i * 2).ok_or("chain context 1: short input array")?);
    }
    p += listed * 2;
    let lookahead = read_glyphs(&mut p, "lookahead")?;
    let count = be16(data, p).ok_or("chain context 1: no record count")? as usize;
    p += 2;
    let mut records = Vec::with_capacity(count);
    for i in 0..count {
        let sequence_index = be16(data, p + i * 4).ok_or("chain context 1: short record")?;
        let lookup_index = be16(data, p + i * 4 + 2).ok_or("chain context 1: short record")?;
        records.push(LookupRecord {
            sequence_index,
            lookup_index,
        });
    }
    let single = |v: Vec<u16>| -> Vec<Vec<u16>> { v.into_iter().map(|g| vec![g]).collect() };
    Ok(ChainContext3 {
        backtrack: single(backtrack),
        input: std::iter::once(vec![first]).chain(single(input)).collect(),
        lookahead: single(lookahead),
        records,
    })
}

/// Context substitution (GSUB type 5) is chaining context with no backtrack and
/// no lookahead, so its rules are parsed into the chaining types with the empty
/// context and applied by the chaining code. One path, so the two cannot drift.
pub fn context_subst1(data: &[u8], sub: usize) -> Result<ChainContext1, String> {
    let format = be16(data, sub).ok_or("context subst 1: no format")?;
    if format != 1 {
        return Err(format!(
            "context subst 1: format {format} has no glyph rule sets"
        ));
    }
    let cov_off = be16(data, sub + 2).ok_or("context subst 1: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let count = be16(data, sub + 4).ok_or("context subst 1: no rule set count")? as usize;
    if count < covered.len() {
        return Err(format!(
            "context subst 1: coverage names {} first glyphs but the font writes {count} rule sets",
            covered.len()
        ));
    }
    let mut rule_sets = Vec::with_capacity(covered.len());
    for (i, first) in covered.iter().enumerate() {
        let off = be16(data, sub + 6 + i * 2).ok_or("context subst 1: short rule set array")? as usize;
        if off == 0 {
            rule_sets.push(Vec::new());
            continue;
        }
        let set = sub + off;
        let rules = be16(data, set).ok_or("context subst 1: no rule count")? as usize;
        let mut out = Vec::with_capacity(rules);
        for r in 0..rules {
            let roff = be16(data, set + 2 + r * 2).ok_or("context subst 1: short rule array")? as usize;
            out.push(context_rule1(data, set + roff, *first)?);
        }
        rule_sets.push(out);
    }
    Ok(ChainContext1 { covered, rule_sets })
}

fn context_rule1(data: &[u8], at: usize, first: u16) -> Result<ChainContext3, String> {
    let glyph_count = be16(data, at).ok_or("context subst 1: no glyph count")? as usize;
    if glyph_count == 0 {
        return Err("context subst 1: a rule whose input sequence is empty".to_string());
    }
    let subst_count = be16(data, at + 2).ok_or("context subst 1: no record count")? as usize;
    let mut input = Vec::with_capacity(glyph_count);
    input.push(vec![first]);
    for k in 0..glyph_count - 1 {
        input.push(vec![
            be16(data, at + 4 + k * 2).ok_or("context subst 1: short input array")?
        ]);
    }
    let rec_at = at + 4 + (glyph_count - 1) * 2;
    let mut records = Vec::with_capacity(subst_count);
    for k in 0..subst_count {
        records.push(LookupRecord {
            sequence_index: be16(data, rec_at + k * 4).ok_or("context subst 1: short record")?,
            lookup_index: be16(data, rec_at + k * 4 + 2).ok_or("context subst 1: short record")?,
        });
    }
    Ok(ChainContext3 {
        backtrack: Vec::new(),
        input,
        lookahead: Vec::new(),
        records,
    })
}

pub fn context_subst2(data: &[u8], sub: usize) -> Result<ChainContext2, String> {
    let format = be16(data, sub).ok_or("context subst 2: no format")?;
    if format != 2 {
        return Err(format!("context subst 2: format {format} has no class rules"));
    }
    let cov_off = be16(data, sub + 2).ok_or("context subst 2: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let cd_off = be16(data, sub + 4).ok_or("context subst 2: no class def offset")? as usize;
    let input = if cd_off == 0 {
        ClassDef::default()
    } else {
        ClassDef::parse(data, sub + cd_off)?
    };
    let set_count = be16(data, sub + 6).ok_or("context subst 2: no class set count")? as usize;
    let mut rules = Vec::new();
    for i in 0..set_count {
        let set_off = be16(data, sub + 8 + i * 2).ok_or("context subst 2: no class set offset")? as usize;
        if set_off == 0 {
            continue;
        }
        let set = sub + set_off;
        let rule_count = be16(data, set).ok_or("context subst class set: no count")?;
        for j in 0..rule_count as usize {
            let rule_off = be16(data, set + 2 + j * 2).ok_or("context subst class set: short")? as usize;
            let at = set + rule_off;
            let glyph_count = be16(data, at).ok_or("context subst class rule: no glyph count")? as usize;
            if glyph_count == 0 {
                return Err("context subst class rule: an empty input sequence".to_string());
            }
            let subst_count = be16(data, at + 2).ok_or("context subst class rule: no record count")? as usize;
            let mut classes = Vec::with_capacity(glyph_count);
            classes.push(i as u16);
            for k in 0..glyph_count - 1 {
                classes.push(
                    be16(data, at + 4 + k * 2).ok_or("context subst class rule: short class array")?,
                );
            }
            let rec_at = at + 4 + (glyph_count - 1) * 2;
            let mut records = Vec::with_capacity(subst_count);
            for k in 0..subst_count {
                records.push(LookupRecord {
                    sequence_index: be16(data, rec_at + k * 4)
                        .ok_or("context subst class rule: short record")?,
                    lookup_index: be16(data, rec_at + k * 4 + 2)
                        .ok_or("context subst class rule: short record")?,
                });
            }
            rules.push((Vec::new(), classes, Vec::new(), records));
        }
    }
    Ok(ChainContext2 {
        covered,
        backtrack: ClassDef::default(),
        input,
        lookahead: ClassDef::default(),
        rules,
    })
}

pub fn context_subst3(data: &[u8], sub: usize) -> Result<ChainContext3, String> {
    let format = be16(data, sub).ok_or("context subst 3: no format")?;
    if format != 3 {
        return Err(format!("context subst 3: format {format} is not supported"));
    }
    let glyph_count = be16(data, sub + 2).ok_or("context subst 3: no glyph count")? as usize;
    let subst_count = be16(data, sub + 4).ok_or("context subst 3: no record count")? as usize;
    if glyph_count == 0 {
        return Err("context subst 3: an empty input sequence".to_string());
    }
    let mut input = Vec::with_capacity(glyph_count);
    for k in 0..glyph_count {
        let off = be16(data, sub + 6 + k * 2).ok_or("context subst 3: short coverage array")? as usize;
        input.push(coverage(data, sub + off)?);
    }
    let rec_at = sub + 6 + glyph_count * 2;
    let mut records = Vec::with_capacity(subst_count);
    for k in 0..subst_count {
        records.push(LookupRecord {
            sequence_index: be16(data, rec_at + k * 4).ok_or("context subst 3: short record")?,
            lookup_index: be16(data, rec_at + k * 4 + 2).ok_or("context subst 3: short record")?,
        });
    }
    Ok(ChainContext3 {
        backtrack: Vec::new(),
        input,
        lookahead: Vec::new(),
        records,
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChainContext2 {
    pub covered: Vec<u16>,
    pub backtrack: ClassDef,
    pub input: ClassDef,
    pub lookahead: ClassDef,
    
    pub rules: Vec<(Vec<u16>, Vec<u16>, Vec<u16>, Vec<LookupRecord>)>,
}

pub fn subtable_format(data: &[u8], sub: usize) -> Result<u16, String> {
    be16(data, sub).ok_or_else(|| "subtable: no format".to_string())
}

pub fn chain_context2(data: &[u8], sub: usize) -> Result<ChainContext2, String> {
    let format = be16(data, sub).ok_or("chain context: no format")?;
    if format != 2 {
        return Err(format!("chain context: format {format} has no class rules"));
    }
    let cov_off = be16(data, sub + 2).ok_or("chain context: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let mut defs = Vec::with_capacity(3);
    for i in 0..3 {
        let off = be16(data, sub + 4 + i * 2).ok_or("chain context: no class def offset")? as usize;
        
        defs.push(if off == 0 {
            ClassDef::default()
        } else {
            ClassDef::parse(data, sub + off)?
        });
    }
    let set_count = be16(data, sub + 10).ok_or("chain context: no class set count")?;
    
    let mut rules = Vec::new();
    for i in 0..set_count as usize {
        let set_off = be16(data, sub + 12 + i * 2).ok_or("chain context: no class set offset")? as usize;
        
        if set_off == 0 {
            continue;
        }
        let set = sub + set_off;
        let rule_count = be16(data, set).ok_or("chain class set: no count")?;
        for j in 0..rule_count as usize {
            let rule_off = be16(data, set + 2 + j * 2).ok_or("chain class set: short")? as usize;
            let mut p = set + rule_off;
            let read_classes = |p: &mut usize| -> Result<Vec<u16>, String> {
                let n = be16(data, *p).ok_or("chain class rule: no count")? as usize;
                *p += 2;
                let mut v = Vec::with_capacity(n);
                for k in 0..n {
                    v.push(be16(data, *p + k * 2).ok_or("chain class rule: short class array")?);
                }
                *p += n * 2;
                Ok(v)
            };
            let backtrack = read_classes(&mut p)?;
            
            let input_count = be16(data, p).ok_or("chain class rule: no input count")? as usize;
            p += 2;
            if input_count == 0 {
                return Err("chain class rule: an empty input sequence".to_string());
            }
            let mut input = Vec::with_capacity(input_count - 1);
            for k in 0..input_count - 1 {
                input.push(be16(data, p + k * 2).ok_or("chain class rule: short class array")?);
            }
            p += (input_count - 1) * 2;
            let lookahead = read_classes(&mut p)?;
            let count = be16(data, p).ok_or("chain class rule: no record count")?;
            p += 2;
            let mut records = Vec::with_capacity(count as usize);
            for k in 0..count as usize {
                records.push(LookupRecord {
                    sequence_index: be16(data, p + k * 4).ok_or("chain class rule: short record")?,
                    lookup_index: be16(data, p + k * 4 + 2).ok_or("chain class rule: short record")?,
                });
            }
            
            let mut full_input = Vec::with_capacity(input.len() + 1);
            full_input.push(i as u16);
            full_input.extend(input);
            rules.push((backtrack, full_input, lookahead, records));
        }
    }
    Ok(ChainContext2 {
        covered,
        backtrack: defs.remove(0),
        input: defs.remove(0),
        lookahead: defs.remove(0),
        rules,
    })
}

pub struct ReverseChain1 {
    pub covered: Vec<u16>,
    
    pub backtrack: Vec<Vec<u16>>,
    
    pub lookahead: Vec<Vec<u16>>,
    
    pub substitutes: Vec<u16>,
}

pub fn reverse_chain1(data: &[u8], sub: usize) -> Result<ReverseChain1, String> {
    let format = be16(data, sub).ok_or("reverse chain: no format")?;
    if format != 1 {
        return Err(format!("reverse chain: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("reverse chain: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let mut p = sub + 4;
    let read_covs = |p: &mut usize, what: &str| -> Result<Vec<Vec<u16>>, String> {
        let n = be16(data, *p).ok_or_else(|| format!("reverse chain: no {what} count"))? as usize;
        *p += 2;
        let mut v = Vec::with_capacity(n);
        for k in 0..n {
            let off = be16(data, *p + k * 2)
                .ok_or_else(|| format!("reverse chain: short {what} coverage offsets"))?
                as usize;
            v.push(coverage(data, sub + off)?);
        }
        *p += n * 2;
        Ok(v)
    };
    let backtrack = read_covs(&mut p, "backtrack")?;
    let lookahead = read_covs(&mut p, "lookahead")?;
    let count = be16(data, p).ok_or("reverse chain: no glyph count")?;
    p += 2;
    
    if count as usize != covered.len() {
        return Err(format!(
            "reverse chain: coverage names {} and the substitute array holds {count}",
            covered.len()
        ));
    }
    
    let mut substitutes = Vec::with_capacity(count as usize);
    for k in 0..count as usize {
        substitutes.push(be16(data, p + k * 2).ok_or("reverse chain: short substitute array")?);
    }
    Ok(ReverseChain1 { covered, backtrack, lookahead, substitutes })
}

pub struct PairPos2 {
    pub covered: Vec<u16>,
    pub class1: ClassDef,
    pub class2: ClassDef,
    pub class1_count: u16,
    pub class2_count: u16,
    
    pub records: Vec<(ValueRecord, ValueRecord)>,
}

impl PairPos2 {
    
    pub fn values(&self, first: u16, second: u16) -> Option<(ValueRecord, ValueRecord)> {
        if !self.covered.contains(&first) {
            return None;
        }
        let c1 = self.class1.class_of(first) as usize;
        let c2 = self.class2.class_of(second) as usize;
        if c1 >= self.class1_count as usize || c2 >= self.class2_count as usize {
            return None;
        }
        
        let at = c1.checked_mul(self.class2_count as usize)?.checked_add(c2)?;
        self.records.get(at).copied()
    }
}

pub fn pair_pos2(data: &[u8], sub: usize) -> Result<PairPos2, String> {
    let format = be16(data, sub).ok_or("pair pos 2: no format")?;
    if format != 2 {
        return Err(format!("pair pos 2: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("pair pos 2: no coverage offset")? as usize;
    let vf1 = be16(data, sub + 4).ok_or("pair pos 2: no value format 1")?;
    let vf2 = be16(data, sub + 6).ok_or("pair pos 2: no value format 2")?;
    let class1_off = be16(data, sub + 8).ok_or("pair pos 2: no class definition 1")? as usize;
    let class2_off = be16(data, sub + 10).ok_or("pair pos 2: no class definition 2")? as usize;
    let class1_count = be16(data, sub + 12).ok_or("pair pos 2: no class 1 count")?;
    let class2_count = be16(data, sub + 14).ok_or("pair pos 2: no class 2 count")?;
    let covered = coverage(data, sub + cov_off)?;
    
    let class1 = if class1_off == 0 {
        ClassDef::default()
    } else {
        ClassDef::parse(data, sub + class1_off)?
    };
    let class2 = if class2_off == 0 {
        ClassDef::default()
    } else {
        ClassDef::parse(data, sub + class2_off)?
    };
    let cells = (class1_count as usize)
        .checked_mul(class2_count as usize)
        .ok_or("pair pos 2: the class matrix size overflows")?;
    let mut records = Vec::with_capacity(cells);
    let mut p = sub + 16;
    for _ in 0..cells {
        let (v1, n1) = value_record(data, p, vf1)?;
        p += n1;
        let (v2, n2) = value_record(data, p, vf2)?;
        p += n2;
        records.push((v1, v2));
    }
    Ok(PairPos2 { covered, class1, class2, class1_count, class2_count, records })
}

pub fn multiple_subst(data: &[u8], sub: usize) -> Result<Vec<(u16, Vec<u16>)>, String> {
    let format = be16(data, sub).ok_or("multiple subst: no format")?;
    if format != 1 {
        return Err(format!("multiple subst: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("multiple subst: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let count = be16(data, sub + 4).ok_or("multiple subst: no sequence count")?;
    if count as usize != covered.len() {
        return Err(format!(
            "multiple subst: coverage has {} glyphs but there are {count} sequences",
            covered.len()
        ));
    }
    let mut out = Vec::with_capacity(covered.len());
    for (i, src) in covered.into_iter().enumerate() {
        let off = be16(data, sub + 6 + i * 2).ok_or("multiple subst: no sequence offset")? as usize;
        let seq = sub + off;
        let n = be16(data, seq).ok_or("multiple subst: no substitute count")?;
        if n == 0 {
            return Err("multiple subst: empty sequence".to_string());
        }
        let mut subs = Vec::with_capacity(n as usize);
        for k in 0..n as usize {
            subs.push(be16(data, seq + 2 + k * 2).ok_or("multiple subst: short sequence")?);
        }
        out.push((src, subs));
    }
    Ok(out)
}

pub fn alternate_subst(data: &[u8], sub: usize) -> Result<Vec<(u16, Vec<u16>)>, String> {
    let format = be16(data, sub).ok_or("alternate subst: no format")?;
    if format != 1 {
        return Err(format!("alternate subst: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("alternate subst: no coverage offset")? as usize;
    let covered = coverage(data, sub + cov_off)?;
    let count = be16(data, sub + 4).ok_or("alternate subst: no set count")?;
    if count as usize != covered.len() {
        return Err(format!(
            "alternate subst: coverage has {} glyphs but there are {count} sets",
            covered.len()
        ));
    }
    let mut out = Vec::with_capacity(covered.len());
    for (i, src) in covered.into_iter().enumerate() {
        let off = be16(data, sub + 6 + i * 2).ok_or("alternate subst: no set offset")? as usize;
        let set = sub + off;
        let n = be16(data, set).ok_or("alternate subst: no alternate count")?;
        if n == 0 {
            return Err("alternate subst: empty set".to_string());
        }
        let mut alts = Vec::with_capacity(n as usize);
        for k in 0..n as usize {
            alts.push(be16(data, set + 2 + k * 2).ok_or("alternate subst: short set")?);
        }
        out.push((src, alts));
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ValueRecord {
    pub x_placement: i16,
    pub y_placement: i16,
    pub x_advance: i16,
    pub y_advance: i16,
}

fn value_record(d: &[u8], o: usize, flags: u16) -> Result<(ValueRecord, usize), String> {
    let mut p = o;
    let mut v = ValueRecord::default();
    let take = |p: &mut usize| -> Result<i16, String> {
        let x = be16(d, *p).ok_or("value record: short field")? as i16;
        *p += 2;
        Ok(x)
    };
    if flags & 0x0001 != 0 {
        v.x_placement = take(&mut p)?;
    }
    if flags & 0x0002 != 0 {
        v.y_placement = take(&mut p)?;
    }
    if flags & 0x0004 != 0 {
        v.x_advance = take(&mut p)?;
    }
    if flags & 0x0008 != 0 {
        v.y_advance = take(&mut p)?;
    }
    
    for bit in [0x0010u16, 0x0020, 0x0040, 0x0080] {
        if flags & bit != 0 {
            let _ = be16(d, p).ok_or("value record: short device offset")?;
            p += 2;
        }
    }
    Ok((v, p - o))
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairValue {
    pub second: u16,
    pub first_value: ValueRecord,
    pub second_value: ValueRecord,
}

pub fn pair_pos(data: &[u8], sub: usize) -> Result<Vec<(u16, Vec<PairValue>)>, String> {
    let format = be16(data, sub).ok_or("pair pos: no format")?;
    if format != 1 {
        return Err(format!("pair pos: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("pair pos: no coverage offset")? as usize;
    let vf1 = be16(data, sub + 4).ok_or("pair pos: no value format 1")?;
    let vf2 = be16(data, sub + 6).ok_or("pair pos: no value format 2")?;
    let covered = coverage(data, sub + cov_off)?;
    let set_count = be16(data, sub + 8).ok_or("pair pos: no pair set count")?;
    if set_count as usize != covered.len() {
        return Err(format!(
            "pair pos: coverage has {} glyphs but there are {set_count} pair sets",
            covered.len()
        ));
    }
    let mut out = Vec::with_capacity(covered.len());
    for (i, first) in covered.into_iter().enumerate() {
        let set_off = be16(data, sub + 10 + i * 2).ok_or("pair pos: no set offset")? as usize;
        let set = sub + set_off;
        let count = be16(data, set).ok_or("pair set: no count")?;
        let mut pairs = Vec::with_capacity(count as usize);
        let mut p = set + 2;
        for _ in 0..count {
            let second = be16(data, p).ok_or("pair set: no second glyph")?;
            p += 2;
            let (v1, n1) = value_record(data, p, vf1)?;
            p += n1;
            let (v2, n2) = value_record(data, p, vf2)?;
            p += n2;
            pairs.push(PairValue {
                second,
                first_value: v1,
                second_value: v2,
            });
        }
        out.push((first, pairs));
    }
    Ok(out)
}

pub fn single_pos(data: &[u8], sub: usize) -> Result<Vec<(u16, ValueRecord)>, String> {
    let format = be16(data, sub).ok_or("single pos: no format")?;
    let cov_off = be16(data, sub + 2).ok_or("single pos: no coverage offset")? as usize;
    let vf = be16(data, sub + 4).ok_or("single pos: no value format")?;
    let covered = coverage(data, sub + cov_off)?;
    match format {
        1 => {
            let (v, _) = value_record(data, sub + 6, vf)?;
            Ok(covered.into_iter().map(|g| (g, v)).collect())
        }
        2 => {
            let count = be16(data, sub + 6).ok_or("single pos: no value count")?;
            if count as usize != covered.len() {
                return Err(format!(
                    "single pos: coverage has {} glyphs but there are {count} value records",
                    covered.len()
                ));
            }
            let mut out = Vec::with_capacity(covered.len());
            let mut p = sub + 8;
            for g in covered {
                let (v, n) = value_record(data, p, vf)?;
                p += n;
                out.push((g, v));
            }
            Ok(out)
        }
        f => Err(format!("single pos: format {f} is not supported")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Anchor {
    pub x: i16,
    pub y: i16,
}

pub fn anchor(d: &[u8], o: usize) -> Result<Anchor, String> {
    let format = be16(d, o).ok_or("anchor: no format")?;
    let x = be16(d, o + 2).ok_or("anchor: no x")? as i16;
    let y = be16(d, o + 4).ok_or("anchor: no y")? as i16;
    match format {
        1 => Ok(Anchor { x, y }),
        
        2 => {
            let _point = be16(d, o + 6).ok_or("anchor: no anchor point")?;
            Ok(Anchor { x, y })
        }
        3 => {
            let _xdev = be16(d, o + 6).ok_or("anchor: no x device offset")?;
            let _ydev = be16(d, o + 8).ok_or("anchor: no y device offset")?;
            Ok(Anchor { x, y })
        }
        f => Err(format!("anchor: format {f} is not supported")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntryExit {
    pub glyph: u16,
    pub entry: Option<Anchor>,
    pub exit: Option<Anchor>,
}

pub fn cursive_pos(data: &[u8], sub: usize) -> Result<Vec<EntryExit>, String> {
    let format = be16(data, sub).ok_or("cursive pos: no format")?;
    if format != 1 {
        return Err(format!("cursive pos: format {format} is not supported"));
    }
    let cov_off = be16(data, sub + 2).ok_or("cursive pos: no coverage offset")? as usize;
    let count = be16(data, sub + 4).ok_or("cursive pos: no record count")? as usize;
    let glyphs = coverage(data, sub + cov_off)?;
    if glyphs.len() != count {
        return Err(format!(
            "cursive pos: {count} records for a coverage of {} glyphs",
            glyphs.len()
        ));
    }
    let mut out = Vec::with_capacity(count);
    for (i, glyph) in glyphs.into_iter().enumerate() {
        let rec = sub + 6 + i * 4;
        let read = |at: usize| -> Result<Option<Anchor>, String> {
            let off = be16(data, at).ok_or("cursive pos: short record")? as usize;
            if off == 0 {
                Ok(None)
            } else {
                anchor(data, sub + off).map(Some)
            }
        };
        out.push(EntryExit { glyph, entry: read(rec)?, exit: read(rec + 2)? });
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkRecord {
    pub class: u16,
    pub anchor: Anchor,
}

fn mark_array(d: &[u8], o: usize) -> Result<Vec<MarkRecord>, String> {
    let count = be16(d, o).ok_or("mark array: no count")?;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let rec = o + 2 + i * 4;
        let class = be16(d, rec).ok_or("mark array: no class")?;
        let off = be16(d, rec + 2).ok_or("mark array: no anchor offset")? as usize;
        out.push(MarkRecord {
            class,
            anchor: anchor(d, o + off)?,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkAttach {
    
    pub marks: Vec<(u16, u16, Anchor)>,
    
    pub attaches: Vec<(u16, u16, u16, Anchor)>,
}

pub fn mark_attach(data: &[u8], sub: usize, kind: u16) -> Result<MarkAttach, String> {
    let format = be16(data, sub).ok_or("mark attach: no format")?;
    if format != 1 {
        return Err(format!("mark attach: format {format} is not supported"));
    }
    let mark_cov = be16(data, sub + 2).ok_or("mark attach: no mark coverage")? as usize;
    let other_cov = be16(data, sub + 4).ok_or("mark attach: no second coverage")? as usize;
    let class_count = be16(data, sub + 6).ok_or("mark attach: no class count")?;
    let mark_off = be16(data, sub + 8).ok_or("mark attach: no mark array offset")? as usize;
    let other_off = be16(data, sub + 10).ok_or("mark attach: no attach array offset")? as usize;

    let mark_glyphs = coverage(data, sub + mark_cov)?;
    let other_glyphs = coverage(data, sub + other_cov)?;
    let marks = mark_array(data, sub + mark_off)?;
    if marks.len() != mark_glyphs.len() {
        return Err(format!(
            "mark attach: coverage has {} marks but the mark array has {}",
            mark_glyphs.len(),
            marks.len()
        ));
    }
    for m in &marks {
        if m.class >= class_count {
            return Err(format!(
                "mark attach: mark class {} is outside the {class_count} classes",
                m.class
            ));
        }
    }

    let array = sub + other_off;
    let mut attaches = Vec::new();
    match kind {
        4 | 6 => {
            
            let count = be16(data, array).ok_or("attach array: no count")?;
            if count as usize != other_glyphs.len() {
                return Err(format!(
                    "mark attach: coverage has {} glyphs but the array has {count}",
                    other_glyphs.len()
                ));
            }
            for (i, g) in other_glyphs.into_iter().enumerate() {
                for c in 0..class_count as usize {
                    let off =
                        be16(data, array + 2 + (i * class_count as usize + c) * 2)
                            .ok_or("attach array: short row")? as usize;
                    if off != 0 {
                        attaches.push((g, 0, c as u16, anchor(data, array + off)?));
                    }
                }
            }
        }
        5 => {
            
            let count = be16(data, array).ok_or("ligature array: no count")?;
            if count as usize != other_glyphs.len() {
                return Err(format!(
                    "mark attach: coverage has {} ligatures but the array has {count}",
                    other_glyphs.len()
                ));
            }
            for (i, g) in other_glyphs.into_iter().enumerate() {
                let off = be16(data, array + 2 + i * 2).ok_or("ligature array: no offset")? as usize;
                let attach = array + off;
                let comps = be16(data, attach).ok_or("ligature attach: no component count")?;
                for comp in 0..comps as usize {
                    for c in 0..class_count as usize {
                        let off = be16(
                            data,
                            attach + 2 + (comp * class_count as usize + c) * 2,
                        )
                        .ok_or("ligature attach: short row")? as usize;
                        if off != 0 {
                            attaches.push((g, comp as u16, c as u16, anchor(data, attach + off)?));
                        }
                    }
                }
            }
        }
        k => return Err(format!("mark attach: lookup type {k} is not a mark lookup")),
    }

    Ok(MarkAttach {
        marks: mark_glyphs
            .into_iter()
            .zip(marks.iter())
            .map(|(g, m)| (g, m.class, m.anchor))
            .collect(),
        attaches,
    })
}
