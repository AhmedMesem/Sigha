use crate::font_layout::{
    Gdef, Layout, Lookup, ReverseChain1, alternate_subst, chain_context1, chain_context2, chain_context3,
    extension, ligature_subst, multiple_subst, reverse_chain1, single_subst,
};
use crate::shaper::{GlyphInfo, MASK_GLOBAL, MASK_RTLM, action, action_mask};

use crate::shaper::is_default_ignorable;

const FLAG_IGNORE_BASE: u16 = 0x0002;
const FLAG_IGNORE_LIGATURE: u16 = 0x0004;
const FLAG_IGNORE_MARK: u16 = 0x0008;
const FLAG_USE_MARK_FILTERING_SET: u16 = 0x0010;
const FLAG_MARK_ATTACHMENT_TYPE: u16 = 0xFF00;

const STAGE_PLAN: &[(&[u8; 4], u32)] = &[
    (b"rvrn", MASK_GLOBAL),
    (b"rtla", MASK_GLOBAL),
    (b"rtlm", MASK_RTLM),
    (b"stch", MASK_GLOBAL),
    (b"ccmp", MASK_GLOBAL),
    (b"locl", MASK_GLOBAL),
    (b"isol", action_mask(action::ISOL)),
    (b"init", action_mask(action::INIT)),
    (b"medi", action_mask(action::MEDI)),
    (b"fina", action_mask(action::FINA)),
    (b"med2", action_mask(action::MED2)),
    (b"fin2", action_mask(action::FIN2)),
    (b"fin3", action_mask(action::FIN3)),
    (b"rlig", MASK_GLOBAL),
    (b"calt", MASK_GLOBAL),
    (b"liga", MASK_GLOBAL),
    (b"clig", MASK_GLOBAL),
    (b"mset", MASK_GLOBAL),
];

fn enabled_features(layout: &Layout, want: &[u8; 4]) -> Vec<u16> {
    let script = layout
        .scripts
        .iter()
        .find(|s| &s.tag == want)
        .or_else(|| layout.scripts.iter().find(|s| &s.tag == b"DFLT"))
        .or_else(|| layout.scripts.first());
    let Some(script) = script else { return Vec::new() };
    let lang = script
        .default
        .as_ref()
        .or_else(|| script.langs.first().map(|(_, l)| l));
    let mut out = Vec::new();
    if let Some(lang) = lang {
        if let Some(required) = lang.required {
            out.push(required);
        }
        out.extend_from_slice(&lang.features);
    }
    out
}

fn skipped(flag: u16, mark_set: Option<&[u16]>, gdef: Option<&Gdef>, info: &GlyphInfo) -> bool {
    if is_default_ignorable(info.cp) {
        return true;
    }
    let class = gdef.map_or(0, |g| g.glyph_class(info.gid));
    
    let mark = class == 3 && mark_set.map(|set| set.contains(&info.gid)).unwrap_or(true);
    (class == 1 && flag & FLAG_IGNORE_BASE != 0)
        || (class == 2 && flag & FLAG_IGNORE_LIGATURE != 0)
        || (mark && flag & FLAG_IGNORE_MARK != 0)
}

fn mark_set<'a>(lookup: &Lookup, gdef: Option<&'a Gdef>) -> Option<&'a [u16]> {
    if lookup.flag & FLAG_USE_MARK_FILTERING_SET == 0 {
        return None;
    }
    let i = lookup.mark_filtering_set? as usize;
    gdef?.mark_sets.get(i).map(|v| v.as_slice())
}

fn check_flags(lookup: &Lookup, gdef: Option<&Gdef>) -> Result<(), String> {
    if lookup.flag & FLAG_MARK_ATTACHMENT_TYPE != 0 {
        return Err(format!(
            "lookup flags {:#06x}: mark attachment types are not supported",
            lookup.flag
        ));
    }
    if lookup.flag & FLAG_USE_MARK_FILTERING_SET != 0 {
        
        let i = lookup
            .mark_filtering_set
            .ok_or("lookup flags: the mark filtering flag is set but the lookup names no set")?
            as usize;
        let g = gdef.ok_or("lookup flags: a lookup filters marks but the font has no GDEF")?;
        if i >= g.mark_sets.len() {
            return Err(format!(
                "lookup flags: mark filtering set {i} is not in a GDEF with {} sets",
                g.mark_sets.len()
            ));
        }
    }
    Ok(())
}

/// One subtable, parsed once per shaping run.
///
/// The parse builds a table out of the font bytes and a linear scan follows it,
/// so doing the parse per glyph position made the parse itself the cost: 3,380
/// parses of 0.856 us each was 97% of a line's shaping time. The cache lives in
/// the Engine, which exists for one shaping call, so nothing outlives the run
/// and no state is shared between documents.
enum Parsed {
    Single(Vec<(u16, u16)>),
    Multiple(Vec<(u16, Vec<u16>)>),
    Alternate(Vec<(u16, Vec<u16>)>),
    Ligature(Vec<(u16, Vec<u16>, u16)>),
    Chain1(crate::font_layout::ChainContext1),
    Chain2(crate::font_layout::ChainContext2),
    Chain3(crate::font_layout::ChainContext3),
    Reverse(ReverseChain1),
    Failed(String),
}

thread_local! {
    /// How many subtables have been parsed on this thread since the last reset.
    /// It exists so a test can hold the shaper to one parse per subtable per
    /// run; nothing in the shaper reads it.
    static PARSES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Lookups that reached at least one glyph position. Every one of them
    /// parses at least its first subtable, so it is the floor a working cache
    /// has to clear.
    static LOOKUPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_lookups() -> u64 {
    LOOKUPS.with(|c| {
        let n = c.get();
        c.set(0);
        n
    })
}

#[cfg(test)]
pub(crate) fn take_parses() -> u64 {
    PARSES.with(|c| {
        let n = c.get();
        c.set(0);
        n
    })
}

struct Engine<'a> {
    data: &'a [u8],
    layout: &'a Layout,
    gdef: Option<&'a Gdef>,
    parsed: std::cell::RefCell<std::collections::HashMap<(usize, u16), std::rc::Rc<Parsed>>>,
}

impl<'a> Engine<'a> {
    fn lookup(&self, index: u16) -> Result<&'a Lookup, String> {
        self.layout
            .lookups
            .get(index as usize)
            .ok_or_else(|| format!("gsub: lookup index {index} out of range"))
    }

    fn parse_subtable(&self, off: usize, kind: u16) -> Parsed {
        let done = |r: Result<Parsed, String>| match r {
            Ok(p) => p,
            Err(e) => Parsed::Failed(e),
        };
        match kind {
            1 => done(single_subst(self.data, off).map(Parsed::Single)),
            2 => done(multiple_subst(self.data, off).map(Parsed::Multiple)),
            3 => done(alternate_subst(self.data, off).map(Parsed::Alternate)),
            4 => done(ligature_subst(self.data, off).map(Parsed::Ligature)),
            5 => match crate::font_layout::subtable_format(self.data, off).unwrap_or(0) {
                2 => done(crate::font_layout::context_subst2(self.data, off).map(Parsed::Chain2)),
                1 => done(crate::font_layout::context_subst1(self.data, off).map(Parsed::Chain1)),
                _ => done(crate::font_layout::context_subst3(self.data, off).map(Parsed::Chain3)),
            },
            6 => match crate::font_layout::subtable_format(self.data, off).unwrap_or(0) {
                2 => done(chain_context2(self.data, off).map(Parsed::Chain2)),
                1 => done(chain_context1(self.data, off).map(Parsed::Chain1)),
                _ => done(chain_context3(self.data, off).map(Parsed::Chain3)),
            },
            8 => done(reverse_chain1(self.data, off).map(Parsed::Reverse)),
            other => Parsed::Failed(format!(
                "gsub: lookup type {other} is refused until a font needs it"
            )),
        }
    }

    fn parsed(&self, off: usize, kind: u16) -> std::rc::Rc<Parsed> {
        if let Some(hit) = self.parsed.borrow().get(&(off, kind)) {
            return hit.clone();
        }
        PARSES.with(|c| c.set(c.get() + 1));
        let p = std::rc::Rc::new(self.parse_subtable(off, kind));
        self.parsed.borrow_mut().insert((off, kind), p.clone());
        p
    }

    fn reverse_chaining(&self, lookup: &Lookup) -> Result<bool, String> {
        let mut kind = lookup.kind;
        if kind == 7 {
            let off = *lookup.subtable_offsets.first().ok_or("gsub: subtable offset missing")?;
            kind = extension(self.data, off)?.0;
        }
        Ok(kind == 8)
    }

    fn next_match(&self, buf: &[GlyphInfo], lookup: &Lookup, mut i: usize) -> Option<usize> {
        let set = mark_set(lookup, self.gdef);
        while i < buf.len() {
            if skipped(lookup.flag, set, self.gdef, &buf[i]) {
                i += 1;
                continue;
            }
            return Some(i);
        }
        None
    }

    fn prev_match(&self, buf: &[GlyphInfo], lookup: &Lookup, mut i: usize) -> Option<usize> {
        let set = mark_set(lookup, self.gdef);
        while i > 0 {
            i -= 1;
            if skipped(lookup.flag, set, self.gdef, &buf[i]) {
                continue;
            }
            return Some(i);
        }
        None
    }

    fn apply(&self, index: u16, mask: u32, buf: &mut Vec<GlyphInfo>) -> Result<(), String> {
        let lookup = self.lookup(index)?;
        check_flags(lookup, self.gdef)?;
        
        if self.reverse_chaining(lookup)? {
            LOOKUPS.with(|c| c.set(c.get() + 1));
            for i in (0..buf.len()).rev() {
                if skipped(lookup.flag, mark_set(lookup, self.gdef), self.gdef, &buf[i]) || buf[i].mask & mask == 0 {
                    continue;
                }
                self.apply_at(lookup, mask, buf, i)?;
            }
            return Ok(());
        }
        let mut i = 0;
        let mut reached = false;
        while i < buf.len() {
            if skipped(lookup.flag, mark_set(lookup, self.gdef), self.gdef, &buf[i]) || buf[i].mask & mask == 0 {
                i += 1;
                continue;
            }
            if !reached {
                reached = true;
                LOOKUPS.with(|c| c.set(c.get() + 1));
            }
            let applied = self.apply_at(lookup, mask, buf, i)?;
            i += applied.max(1);
        }
        Ok(())
    }

    fn apply_at(
        &self,
        lookup: &Lookup,
        mask: u32,
        buf: &mut Vec<GlyphInfo>,
        i: usize,
    ) -> Result<usize, String> {
        for s in 0..lookup.subtables {
            let mut off = *lookup
                .subtable_offsets
                .get(s as usize)
                .ok_or("gsub: subtable offset missing")?;
            let mut kind = lookup.kind;
            if kind == 7 {
                
                let (real, at) = extension(self.data, off)?;
                kind = real;
                off = at;
            }
            let parsed = self.parsed(off, kind);
            if let Parsed::Failed(e) = &*parsed {
                // A chain subtable whose format is not understood is counted
                // and skipped rather than refused: the font is still usable and
                // the status line names what was lost.
                if kind == 6 && e.starts_with("chain context: format") {
                    if i == 0 {
                        let f = crate::font_layout::subtable_format(self.data, off).unwrap_or(0);
                        let slot = usize::from(f).min(3);
                        SKIPPED_CHAIN_SUBTABLES.with(|c| {
                            let mut counts = c.get();
                            counts[slot] += 1;
                            c.set(counts);
                        });
                    }
                    continue;
                }
                return Err(e.clone());
            }
            match kind {
                1 => {
                    if let Parsed::Single(pairs) = &*parsed
                        && let Some((_, to)) = pairs.iter().find(|(from, _)| *from == buf[i].gid)
                    {
                        buf[i].gid = *to;
                        return Ok(1);
                    }
                }
                2 => {
                    if let Parsed::Multiple(seqs) = &*parsed
                        && let Some((_, to)) = seqs.iter().find(|(from, _)| *from == buf[i].gid)
                    {
                        if to.is_empty() {
                            buf.remove(i);
                            return Ok(1);
                        }
                        let src = buf[i].clone();
                        buf[i].gid = *to.first().ok_or("gsub: empty multiple substitution")?;
                        let mut insert_at = i + 1;
                        for gid in to.iter().skip(1) {
                            let mut g = src.clone();
                            g.gid = *gid;
                            buf.insert(insert_at, g);
                            insert_at += 1;
                        }
                        return Ok(to.len());
                    }
                }
                3 => {
                    if let Parsed::Alternate(alts) = &*parsed
                        && let Some((_, to)) = alts.iter().find(|(from, _)| *from == buf[i].gid)
                        && let Some(first) = to.first()
                    {
                        buf[i].gid = *first;
                        return Ok(1);
                    }
                }
                4 => {
                    if let Parsed::Ligature(ligs) = &*parsed
                        && let Some(consumed) = self.try_ligature(lookup, ligs, buf, i)?
                    {
                        return Ok(consumed);
                    }
                }
                5 => {
                    // Context substitution is chaining context with no backtrack
                    // and no lookahead: parsed into the chaining types, applied
                    // by the chaining code, so a rule that works for one works
                    // for the other.
                    match &*parsed {
                        Parsed::Chain2(ctx) => {
                            if let Some(consumed) = self.try_chain2(lookup, ctx, mask, buf, i)? {
                                return Ok(consumed);
                            }
                        }
                        Parsed::Chain1(ctx) => {
                            if let Some(idx) = ctx.covered.iter().position(|g| *g == buf[i].gid) {
                                for rule in
                                    ctx.rule_sets.get(idx).map(|v| v.as_slice()).unwrap_or(&[])
                                {
                                    if let Some(consumed) =
                                        self.try_chain(lookup, rule, mask, buf, i)?
                                    {
                                        return Ok(consumed);
                                    }
                                }
                            }
                        }
                        Parsed::Chain3(ctx) => {
                            if let Some(consumed) = self.try_chain(lookup, ctx, mask, buf, i)? {
                                return Ok(consumed);
                            }
                        }
                        _ => {}
                    }
                }
                6 => {
                    match &*parsed {
                        Parsed::Chain2(chain) => {
                            if let Some(consumed) =
                                self.try_chain2(lookup, chain, mask, buf, i)?
                            {
                                return Ok(consumed);
                            }
                        }
                        Parsed::Chain1(chain) => {
                            if let Some(idx) =
                                chain.covered.iter().position(|g| *g == buf[i].gid)
                            {
                                for rule in
                                    chain.rule_sets.get(idx).map(|v| v.as_slice()).unwrap_or(&[])
                                {
                                    if let Some(consumed) =
                                        self.try_chain(lookup, rule, mask, buf, i)?
                                    {
                                        return Ok(consumed);
                                    }
                                }
                            }
                        }
                        Parsed::Chain3(chain) => {
                            if let Some(consumed) =
                                self.try_chain(lookup, chain, mask, buf, i)?
                            {
                                return Ok(consumed);
                            }
                        }
                        _ => {}
                    }
                }
                8 => {
                    if let Parsed::Reverse(rev) = &*parsed
                        && let Some(at) = rev.covered.iter().position(|g| *g == buf[i].gid)
                        && reverse_neighbours(self, lookup, rev, buf, i)?
                    {
                        buf[i].gid = *rev
                            .substitutes
                            .get(at)
                            .ok_or("gsub: reverse chain substitute missing")?;
                        return Ok(1);
                    }
                }
                other => {
                    return Err(format!(
                        "gsub: lookup type {other} is refused until a font needs it"
                    ));
                }
            }
        }
        Ok(0)
    }

    fn try_ligature(
        &self,
        lookup: &Lookup,
        ligs: &[(u16, Vec<u16>, u16)],
        buf: &mut Vec<GlyphInfo>,
        i: usize,
    ) -> Result<Option<usize>, String> {
        for (first, components, lig_gid) in ligs {
            if *first != buf[i].gid {
                continue;
            }
            
            let mut positions = Vec::with_capacity(components.len());
            let mut cursor = i + 1;
            let mut matched = true;
            for want in components {
                match self.next_match(buf, lookup, cursor) {
                    Some(p) if buf[p].gid == *want => {
                        positions.push(p);
                        cursor = p + 1;
                    }
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            if !matched {
                continue;
            }
            
            let mut cluster = buf[i].cluster;
            for p in &positions {
                cluster = cluster.min(buf[*p].cluster);
            }
            buf[i].gid = *lig_gid;
            buf[i].cluster = cluster;
            for p in positions.iter().rev() {
                buf.remove(*p);
            }
            return Ok(Some(1));
        }
        Ok(None)
    }

    fn try_chain(
        &self,
        lookup: &Lookup,
        chain: &crate::font_layout::ChainContext3,
        mask: u32,
        buf: &mut Vec<GlyphInfo>,
        i: usize,
    ) -> Result<Option<usize>, String> {
        
        let mut input_pos = Vec::with_capacity(chain.input.len());
        let mut cursor = Some(i);
        for (k, coverage) in chain.input.iter().enumerate() {
            let Some(p) = (if k == 0 { cursor } else { cursor.and_then(|c| self.next_match(buf, lookup, c)) }) else {
                return Ok(None);
            };
            if !coverage.contains(&buf[p].gid) {
                return Ok(None);
            }
            input_pos.push(p);
            cursor = Some(p + 1);
        }
        
        let mut cursor = Some(i);
        for coverage in &chain.backtrack {
            let Some(p) = cursor.and_then(|c| self.prev_match(buf, lookup, c)) else {
                return Ok(None);
            };
            if !coverage.contains(&buf[p].gid) {
                return Ok(None);
            }
            cursor = Some(p);
        }
        
        let mut cursor = input_pos.last().map(|p| p + 1);
        for coverage in &chain.lookahead {
            let Some(p) = cursor.and_then(|c| self.next_match(buf, lookup, c)) else {
                return Ok(None);
            };
            if !coverage.contains(&buf[p].gid) {
                return Ok(None);
            }
            cursor = Some(p + 1);
        }
        
        for record in &chain.records {
            let Some(&p) = input_pos.get(record.sequence_index as usize) else {
                return Err(format!(
                    "gsub: chain record sequence index {} out of range",
                    record.sequence_index
                ));
            };
            let nested = self.lookup(record.lookup_index)?;
            check_flags(nested, self.gdef)?;
            self.apply_at(nested, mask, buf, p)?;
        }
        Ok(Some(chain.input.len()))
    }

    fn try_chain2(
        &self,
        lookup: &Lookup,
        chain: &crate::font_layout::ChainContext2,
        mask: u32,
        buf: &mut Vec<GlyphInfo>,
        i: usize,
    ) -> Result<Option<usize>, String> {
        try_chain2_impl(self, lookup, chain, mask, buf, i)
    }
}

fn try_chain2_impl(
    engine: &Engine<'_>,
    lookup: &Lookup,
    chain: &crate::font_layout::ChainContext2,
    mask: u32,
    buf: &mut Vec<GlyphInfo>,
    i: usize,
) -> Result<Option<usize>, String> {
    if !chain.covered.contains(&buf[i].gid) {
        return Ok(None);
    }
    for (backtrack, input, lookahead, records) in &chain.rules {
        let mut input_pos = Vec::with_capacity(input.len());
        let mut cursor = Some(i);
        let mut matched = true;
        for (k, class) in input.iter().enumerate() {
            let next = if k == 0 { cursor } else { cursor.and_then(|c| engine.next_match(buf, lookup, c)) };
            let Some(p) = next else {
                matched = false;
                break;
            };
            if chain.input.class_of(buf[p].gid) != *class {
                matched = false;
                break;
            }
            input_pos.push(p);
            cursor = Some(p + 1);
        }
        if !matched {
            continue;
        }
        let mut cursor = Some(i);
        for class in backtrack {
            let Some(p) = cursor.and_then(|c| engine.prev_match(buf, lookup, c)) else {
                matched = false;
                break;
            };
            if chain.backtrack.class_of(buf[p].gid) != *class {
                matched = false;
                break;
            }
            cursor = Some(p);
        }
        if !matched {
            continue;
        }
        let mut cursor = input_pos.last().map(|p| p + 1);
        for class in lookahead {
            let Some(p) = cursor.and_then(|c| engine.next_match(buf, lookup, c)) else {
                matched = false;
                break;
            };
            if chain.lookahead.class_of(buf[p].gid) != *class {
                matched = false;
                break;
            }
            cursor = Some(p + 1);
        }
        if !matched {
            continue;
        }
        for record in records {
            let Some(&p) = input_pos.get(record.sequence_index as usize) else {
                return Err(format!(
                    "gsub: chain record sequence index {} out of range",
                    record.sequence_index
                ));
            };
            let nested = engine.lookup(record.lookup_index)?;
            check_flags(nested, engine.gdef)?;
            engine.apply_at(nested, mask, buf, p)?;
        }
        return Ok(Some(input.len()));
    }
    Ok(None)
}

fn reverse_neighbours(
    engine: &Engine<'_>,
    lookup: &Lookup,
    rev: &ReverseChain1,
    buf: &[GlyphInfo],
    i: usize,
) -> Result<bool, String> {
    let mut cursor = Some(i);
    for cov in &rev.backtrack {
        let Some(p) = cursor.and_then(|c| engine.prev_match(buf, lookup, c)) else {
            return Ok(false);
        };
        if !cov.contains(&buf[p].gid) {
            return Ok(false);
        }
        cursor = Some(p);
    }
    let mut cursor = Some(i + 1);
    for cov in &rev.lookahead {
        let Some(p) = cursor.and_then(|c| engine.next_match(buf, lookup, c)) else {
            return Ok(false);
        };
        if !cov.contains(&buf[p].gid) {
            return Ok(false);
        }
        cursor = Some(p + 1);
    }
    Ok(true)
}

thread_local! {
    static SKIPPED_CHAIN_SUBTABLES: std::cell::Cell<[usize; 4]> = const { std::cell::Cell::new([0; 4]) };
}

pub fn skipped_chain_subtables() -> [usize; 4] {
    SKIPPED_CHAIN_SUBTABLES.with(|c| c.get())
}

pub fn reset_skipped_chain_subtables() {
    SKIPPED_CHAIN_SUBTABLES.with(|c| c.set([0; 4]));
}

pub fn apply_gsub(
    data: &[u8],
    layout: &Layout,
    gdef: Option<&Gdef>,
    script_tag: &[u8; 4],
    buf: &mut Vec<GlyphInfo>,
) -> Result<(), String> {
    let features = enabled_features(layout, script_tag);
    let engine = Engine {
        data,
        layout,
        gdef,
        parsed: std::cell::RefCell::new(std::collections::HashMap::new()),
    };
    for (tag, mask) in STAGE_PLAN {
        let mut lookup_indices: Vec<u16> = features
            .iter()
            .filter_map(|fi| layout.features.get(*fi as usize))
            .filter(|f| &f.tag == *tag)
            .flat_map(|f| f.lookups.iter().copied())
            .collect();
        lookup_indices.sort_unstable();
        lookup_indices.dedup();
        for index in lookup_indices {
            engine.apply(index, *mask, buf)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod parse_once_tests {
    use crate::base::bidi::Dir;

    fn faces() -> (crate::font_parse::Font, crate::font_layout::FontLayout) {
        let f = crate::font_source::face(crate::font_source::Slot::Arabic).expect("arabic face");
        let font = crate::font_parse::Font::parse_owned(std::sync::Arc::from(f.bytes))
            .expect("the arabic face parses");
        let layout = crate::font_layout::FontLayout::parse(&font).expect("its layout parses");
        (font, layout)
    }

    fn run(
        text: &str,
        font: &crate::font_parse::Font,
        layout: &crate::font_layout::FontLayout,
    ) -> Vec<(u16, f32, f32)> {
        let shaped = crate::text_tex::shaped_runs(text, 14.0, Dir::Rtl, &[(font, layout)]);
        let mut out = Vec::new();
        for (_, run) in &shaped.runs {
            for g in run {
                out.push((g.gid, g.advance, g.offset));
            }
        }
        out
    }

    // The cost this guards: the subtables used to be parsed once per glyph
    // position, 3,380 parses for a 130-glyph line, which was 97% of the line's
    // shaping time. A parse per subtable per run is the invariant; a parse per
    // glyph is the bug coming back.
    #[test]
    fn a_subtable_is_parsed_once_per_run_not_once_per_glyph() {
        let (font, layout) = faces();
        let text = "هذا نصٌّ عربيٌّ لقياس زمن تنسيق النص وتشكيله داخل نافذة البرنامج";
        let _ = run(text, &font, &layout);
        super::take_parses();
        super::take_lookups();
        let first = run(text, &font, &layout);
        let parses_first = super::take_parses();
        let lookups_first = super::take_lookups();
        let second = run(text, &font, &layout);
        let parses_second = super::take_parses();
        assert_eq!(first, second, "the same text must shape the same way twice");
        assert!(parses_first > 0, "the run parsed no subtable at all");
        assert_eq!(
            parses_first, parses_second,
            "each run parses the same subtables: {parses_first} then {parses_second}"
        );
        // The count belongs to the font's lookups, not to the text: a run can
        // parse at most one subtable per subtable the lookups define, whatever
        // the glyph count. A parse per glyph would pass any "fewer than the
        // glyphs" bound and blow through this one by a factor of the lookup
        // count.
        let ceiling: u64 = layout
            .gsub
            .as_ref()
            .map(|g| g.lookups.iter().map(|l| u64::from(l.subtables)).sum())
            .unwrap_or(0);
        assert!(ceiling > 0, "the face has no subtables to parse");
        assert!(
            parses_first <= ceiling,
            "a {} glyph line parsed {parses_first} subtables, more than the {ceiling} the lookups \
             define",
            first.len()
        );
        assert!(
            lookups_first > 0,
            "no lookup reached a glyph, so the parse count below proves nothing"
        );
        assert!(
            parses_first >= lookups_first,
            "{} subtables parsed for {lookups_first} lookups that reached a glyph: a cache that \
             parses nothing and a cache that works cannot both pass this",
            parses_first
        );
        let short: String = text.chars().take(6).collect();
        let short_glyphs = run(&short, &font, &layout).len();
        let parses_short = super::take_parses();
        assert!(
            short_glyphs * 3 < first.len(),
            "the short line must be much shorter: {short_glyphs} against {}",
            first.len()
        );
        assert!(
            parses_short <= ceiling,
            "an {short_glyphs} glyph line parsed {parses_short} subtables, more than the {ceiling} \
             the lookups define"
        );
    }
}
