use crate::font_layout::{
    chain_context2, chain_context3, cursive_pos, extension, mark_attach, pair_pos, pair_pos2, single_pos, Anchor, Gdef, Layout,
    Lookup, PairPos2, PairValue,
    ValueRecord, subtable_format,
};
use std::collections::HashMap;
use crate::shaper::GlyphInfo;

#[cfg(feature = "devtools")]
macro_rules! dev_inc {
    ($s:ident, $v:expr) => {
        $s.fetch_add($v, std::sync::atomic::Ordering::Relaxed)
    };
}
#[cfg(not(feature = "devtools"))]
macro_rules! dev_inc {
    ($s:ident, $v:expr) => {{
        let _ = &$v;
        0
    }};
}

const FLAG_RIGHT_TO_LEFT: u16 = 0x0001;
const FLAG_IGNORE_MARKS: u16 = 0x0008;
const FLAG_USE_MARK_FILTERING_SET: u16 = 0x0010;
const FLAG_IGNORE_BASE: u16 = 0x0002;
const FLAG_IGNORE_LIGATURES: u16 = 0x0004;

fn feature_lookups(gpos: &Layout, script_tag: &[u8; 4], tags: &[[u8; 4]]) -> Vec<u16> {
    
    let Some(script) = gpos.scripts.iter().find(|s| &s.tag == script_tag) else {
        return Vec::new();
    };
    let langsys = match script.default.as_ref() {
        Some(l) => l,
        None => match script.langs.first() {
            Some((_, l)) => l,
            None => return Vec::new(),
        },
    };
    let mut out = Vec::new();
    let push = |idx: u16, out: &mut Vec<u16>| {
        if let Some(f) = gpos.features.get(idx as usize)
            && tags.iter().any(|t| &f.tag == t) {
                out.extend_from_slice(&f.lookups);
            }
    };
    if let Some(req) = langsys.required {
        push(req, &mut out);
    }
    for idx in &langsys.features {
        push(*idx, &mut out);
    }
    out
}

fn class_of(gdef: Option<&Gdef>, gid: u16) -> u16 {
    gdef.map(|g| g.glyph_class(gid)).unwrap_or(0)
}

fn skipped(flag: u16, mark_set: Option<&[u16]>, gdef: Option<&Gdef>, gid: u16) -> bool {
    let class = class_of(gdef, gid);
    let mark = class == 3 && mark_set.map(|set| set.contains(&gid)).unwrap_or(true);
    (flag & FLAG_IGNORE_BASE != 0 && class == 1)
        || (flag & FLAG_IGNORE_LIGATURES != 0 && class == 2)
        || (mark && flag & FLAG_IGNORE_MARKS != 0)
}

fn flags_of<'a>(lookup: &Lookup, gdef: Option<&'a Gdef>) -> Result<(u16, Option<&'a [u16]>), String> {
    if lookup.flag & FLAG_USE_MARK_FILTERING_SET == 0 {
        return Ok((lookup.flag, None));
    }
    let i = lookup
        .mark_filtering_set
        .ok_or("lookup flags: the mark filtering flag is set but the lookup names no set")?
        as usize;
    let g = gdef.ok_or("lookup flags: a lookup filters marks but the font has no GDEF")?;
    let Some(set) = g.mark_sets.get(i) else {
        return Err(format!(
            "lookup flags: mark filtering set {i} is not in a GDEF with {} sets",
            g.mark_sets.len()
        ));
    };
    Ok((lookup.flag, Some(set.as_slice())))
}

enum Pairs {
    Named(Vec<(u16, Vec<PairValue>)>),
    Class(PairPos2),
}

impl Pairs {
    fn values(&self, first: u16, second: u16) -> Option<(ValueRecord, ValueRecord)> {
        match self {
            Pairs::Named(sets) => {
                let (_, list) = sets.iter().find(|(g, _)| *g == first)?;
                let pv = list.iter().find(|p| p.second == second)?;
                Some((pv.first_value, pv.second_value))
            }
            Pairs::Class(p) => p.values(first, second),
        }
    }
}

fn read_pairs(data: &[u8], sub: usize) -> Result<Pairs, String> {
    match subtable_format(data, sub)? {
        1 => Ok(Pairs::Named(pair_pos(data, sub)?)),
        2 => Ok(Pairs::Class(pair_pos2(data, sub)?)),
        other => Err(format!("pair pos: format {other} is not supported")),
    }
}

fn add(glyph: &mut GlyphInfo, v: ValueRecord) {
    glyph.x_offset += i32::from(v.x_placement);
    glyph.y_offset += i32::from(v.y_placement);
    glyph.x_advance += i32::from(v.x_advance);
}

fn resolve_extension(data: &[u8], lookup: &Lookup) -> Result<(u16, Vec<usize>), String> {
    if lookup.kind != 9 {
        return Ok((lookup.kind, lookup.subtable_offsets.clone()));
    }
    let mut kind = 9u16;
    let mut out = Vec::with_capacity(lookup.subtable_offsets.len());
    for off in &lookup.subtable_offsets {
        let (real, at) = extension(data, *off)?;
        kind = real;
        out.push(at);
    }
    Ok((kind, out))
}

fn apply_single(
    data: &[u8],
    flag: u16,
    mset: Option<&[u16]>,
    subs: &[usize],
    gdef: Option<&Gdef>,
    buf: &mut [GlyphInfo],
) -> Result<(), String> {
    for sub in subs {
        let singles = single_pos(data, *sub)?;
        for glyph in buf.iter_mut() {
            if skipped(flag, mset, gdef, glyph.gid) {
                continue;
            }
            if let Some((_, v)) = singles.iter().find(|(g, _)| *g == glyph.gid) {
                add(glyph, *v);
            }
        }
    }
    Ok(())
}

thread_local! {
    static REFUSED_IN_CHAINS: std::cell::Cell<[usize; 10]> = const { std::cell::Cell::new([0; 10]) };
    static CHAIN_MATCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const CHAIN_NESTING_LIMIT: u32 = 6;

fn count_refused(kind: u16) {
    let slot = usize::from(kind).min(9);
    REFUSED_IN_CHAINS.with(|c| {
        let mut v = c.get();
        v[slot] += 1;
        c.set(v);
    });
}

fn count_match() {
    CHAIN_MATCHES.with(|c| c.set(c.get() + 1));
}

pub fn refused_in_chains() -> [usize; 10] {
    REFUSED_IN_CHAINS.with(|c| c.get())
}

pub fn chain_matches() -> usize {
    CHAIN_MATCHES.with(|c| c.get())
}

pub fn reset_refused_in_chains() {
    REFUSED_IN_CHAINS.with(|c| c.set([0; 10]));
    CHAIN_MATCHES.with(|c| c.set(0));
}

/// The four inputs every lookup walk carries and none of them writes: the
/// table bytes, the layout being applied, its GDEF, and the face's mark
/// indexes. Bundled because they are passed down four levels unchanged, and a
/// function that takes each one separately runs out of parameters before it
/// runs out of work.
struct Ctx<'a> {
    data: &'a [u8],
    gpos: &'a Layout,
    gdef: Option<&'a Gdef>,
    indexes: &'a FaceMarkIndexes,
}

fn apply_at_position(
    ctx: &Ctx<'_>,
    index: u16,
    pos: usize,
    buf: &mut [GlyphInfo],
    depth: u32,
) -> Result<(), String> {
    let Some(lookup) = ctx.gpos.lookups.get(index as usize) else {
        return Err(format!("chain context: names lookup {index}, which the table does not hold"));
    };
    let (flag, mset) = flags_of(lookup, ctx.gdef)?;
    let (kind, subs) = resolve_extension(ctx.data, lookup)?;
    match kind {
        1 => {
            if skipped(flag, mset, ctx.gdef, buf[pos].gid) {
                return Ok(());
            }
            let gid = buf[pos].gid;
            for sub in &subs {
                let singles = single_pos(ctx.data, *sub)?;
                if let Some((_, v)) = singles.iter().find(|(g, _)| *g == gid) {
                    add(&mut buf[pos], *v);
                }
            }
            Ok(())
        }
        2 => {
            if skipped(flag, mset, ctx.gdef, buf[pos].gid) {
                return Ok(());
            }
            let mut j = pos + 1;
            while j < buf.len() && skipped(flag, mset, ctx.gdef, buf[j].gid) {
                j += 1;
            }
            if j >= buf.len() {
                return Ok(());
            }
            let (first, second) = (buf[pos].gid, buf[j].gid);
            for sub in &subs {
                let pairs = read_pairs(ctx.data, *sub)?;
                if let Some((v1, v2)) = pairs.values(first, second) {
                    add(&mut buf[pos], v1);
                    add(&mut buf[j], v2);
                }
            }
            Ok(())
        }
        4..=6 => {
            
            if skipped(flag, mset, ctx.gdef, buf[pos].gid) {
                return Ok(());
            }
            for sub in &subs {
                let idx = match ctx.indexes.get(&(*sub, kind)) {
                    Some(Ok(i)) => std::sync::Arc::clone(i),
                    Some(Err(e)) => return Err(e.clone()),
                    None => std::sync::Arc::new(MarkIndex::build(&mark_attach(ctx.data, *sub, kind)?)),
                };
                apply_one(&idx, kind, ctx.gdef, buf, Some(pos));
            }
            Ok(())
        }
        8 => {
            
            if depth + 1 >= CHAIN_NESTING_LIMIT {
                count_refused(8);
                return Ok(());
            }
            apply_chain(ctx.data, ctx.gpos, ctx.gdef, ctx.indexes, lookup, &subs, buf, Some(pos), depth + 1)
        }
        other => {
            
            count_refused(other);
            Ok(())
        }
    }
}

fn apply_chain_class(
    data: &[u8],
    gpos: &Layout,
    gdef: Option<&Gdef>,
    indexes: &FaceMarkIndexes,
    lookup: &Lookup,
    sub: usize,
    buf: &mut [GlyphInfo],
    start: Option<usize>,
    depth: u32,
) -> Result<(), String> {
    let (flag, mset) = flags_of(lookup, gdef)?;
    let chain = chain_context2(data, sub)?;
    let mut i = start.unwrap_or(0);
    while i < buf.len() {
        if skipped(flag, mset, gdef, buf[i].gid) || !chain.covered.contains(&buf[i].gid) {
            if start.is_some() {
                break;
            }
            i += 1;
            continue;
        }
        let mut fired = None;
        for (backtrack, input, lookahead, records) in &chain.rules {
            
            let mut input_pos = Vec::with_capacity(input.len());
            let mut cursor = i;
            let mut matched = true;
            for (k, class) in input.iter().enumerate() {
                if k > 0 {
                    match next_position(flag, mset, gdef, buf, cursor) {
                        Some(p) => cursor = p,
                        None => {
                            matched = false;
                            break;
                        }
                    }
                }
                if cursor >= buf.len() || chain.input.class_of(buf[cursor].gid) != *class {
                    matched = false;
                    break;
                }
                input_pos.push(cursor);
                cursor += 1;
            }
            if !matched || input_pos.is_empty() {
                continue;
            }
            let mut back = i;
            for class in backtrack {
                match prev_position(flag, mset, gdef, buf, back) {
                    Some(p) if chain.backtrack.class_of(buf[p].gid) == *class => back = p,
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                let mut ahead = *input_pos.last().unwrap_or(&i) + 1;
                for class in lookahead {
                    match next_position(flag, mset, gdef, buf, ahead) {
                        Some(p) if chain.lookahead.class_of(buf[p].gid) == *class => ahead = p + 1,
                        _ => {
                            matched = false;
                            break;
                        }
                    }
                }
            }
            if matched {
                fired = Some((input_pos, records));
                break;
            }
        }
        let Some((input_pos, records)) = fired else {
            if start.is_some() {
                break;
            }
            i += 1;
            continue;
        };
        count_match();
        for record in records {
            let Some(&pos) = input_pos.get(record.sequence_index as usize) else {
                return Err(format!(
                    "chain context: a record names input position {} of {}",
                    record.sequence_index,
                    input_pos.len()
                ));
            };
            apply_at_position(&Ctx { data, gpos, gdef, indexes }, record.lookup_index, pos, buf, depth)?;
        }
        i = *input_pos.last().unwrap_or(&i) + 1;
        if start.is_some() {
            break;
        }
    }
    Ok(())
}

fn apply_chain(
    data: &[u8],
    gpos: &Layout,
    gdef: Option<&Gdef>,
    indexes: &FaceMarkIndexes,
    lookup: &Lookup,
    subs: &[usize],
    buf: &mut [GlyphInfo],
    start: Option<usize>,
    depth: u32,
) -> Result<(), String> {
    let (flag, mset) = flags_of(lookup, gdef)?;
    for sub in subs {
        match subtable_format(data, *sub)? {
            2 => {
                apply_chain_class(data, gpos, gdef, indexes, lookup, *sub, buf, start, depth)?;
                continue;
            }
            3 => {}
            other => {
                
                count_refused(other);
                continue;
            }
        }
        let chain = chain_context3(data, *sub)?;
        let mut i = start.unwrap_or(0);
        while i < buf.len() {
            if skipped(flag, mset, gdef, buf[i].gid) {
                if start.is_some() {
                    break;
                }
                i += 1;
                continue;
            }
            
            let mut input_pos = Vec::with_capacity(chain.input.len());
            let mut cursor = i;
            let mut matched = true;
            for (k, coverage) in chain.input.iter().enumerate() {
                if k > 0 {
                    match next_position(flag, mset, gdef, buf, cursor) {
                        Some(p) => cursor = p,
                        None => {
                            matched = false;
                            break;
                        }
                    }
                }
                if cursor >= buf.len() || !coverage.contains(&buf[cursor].gid) {
                    matched = false;
                    break;
                }
                input_pos.push(cursor);
                cursor += 1;
            }
            if !matched || input_pos.is_empty() {
                if start.is_some() {
                    break;
                }
                i += 1;
                continue;
            }
            
            let mut back = i;
            for coverage in &chain.backtrack {
                match prev_position(flag, mset, gdef, buf, back) {
                    Some(p) => {
                        if !coverage.contains(&buf[p].gid) {
                            matched = false;
                            break;
                        }
                        back = p;
                    }
                    None => {
                        matched = false;
                        break;
                    }
                }
            }
            
            if matched {
                let mut ahead = *input_pos.last().unwrap_or(&i) + 1;
                for coverage in &chain.lookahead {
                    match next_position(flag, mset, gdef, buf, ahead) {
                        Some(p) => {
                            if !coverage.contains(&buf[p].gid) {
                                matched = false;
                                break;
                            }
                            ahead = p + 1;
                        }
                        None => {
                            matched = false;
                            break;
                        }
                    }
                }
            }
            if !matched {
                if start.is_some() {
                    break;
                }
                i += 1;
                continue;
            }
            count_match();
            for record in &chain.records {
                let Some(&pos) = input_pos.get(record.sequence_index as usize) else {
                    return Err(format!(
                        "chain context: a record names input position {} of {}",
                        record.sequence_index,
                        input_pos.len()
                    ));
                };
                apply_at_position(&Ctx { data, gpos, gdef, indexes }, record.lookup_index, pos, buf, depth)?;
            }
            i = *input_pos.last().unwrap_or(&i) + 1;
            if start.is_some() {
                break;
            }
        }
    }
    Ok(())
}

fn next_position(
    flag: u16,
    mset: Option<&[u16]>,
    gdef: Option<&Gdef>,
    buf: &[GlyphInfo],
    mut i: usize,
) -> Option<usize> {
    while i < buf.len() {
        if !skipped(flag, mset, gdef, buf[i].gid) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn prev_position(
    flag: u16,
    mset: Option<&[u16]>,
    gdef: Option<&Gdef>,
    buf: &[GlyphInfo],
    mut i: usize,
) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !skipped(flag, mset, gdef, buf[i].gid) {
            return Some(i);
        }
    }
    None
}

/// The three maps apply_one needs, built once from one mark/mkmk subtable.
pub struct MarkIndex {
    marks: std::collections::HashMap<u16, (u16, Anchor)>,
    attaches: std::collections::HashMap<(u16, u16), Anchor>,
    covered: std::collections::HashSet<u16>,
}

impl MarkIndex {
    fn build(ma: &crate::font_layout::MarkAttach) -> MarkIndex {
        // Counted here, at the work. The counter used to sit in
        // face_mark_indexes, which only sees the builds the cache does, so a
        // path that built its own index was invisible to it. Always compiled,
        // not behind devtools, so the test that holds this invariant runs in
        // the ordinary suite. A build happens once per subtable per face plus
        // one per bypass, so the cost is a handful of atomic adds per parse.
        GPOS_IDX_BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        MarkIndex {
            marks: ma.marks.iter().map(|(g, c, a)| (*g, (*c, *a))).collect(),
            attaches: ma
                .attaches
                .iter()
                .map(|(g, _component, class, a)| ((*g, *class), *a))
                .collect(),
            covered: ma.attaches.iter().map(|(g, _, _, _)| *g).collect(),
        }
    }
}

/// Every mark/mkmk index this face has, built once when the face's layout is
/// parsed, keyed by subtable offset and lookup kind alone.
///
/// The key is not a pointer: the map is built from the tables the layout was
/// parsed from and holds copies of the anchors, so a layout that outlives its
/// font cannot serve a later face's anchors from a reused address.
pub type FaceMarkIndexes = std::collections::HashMap<(usize, u16), Result<std::sync::Arc<MarkIndex>, String>>;

/// Build every index this face has. A subtable that will not parse is recorded
/// as its error rather than failing the parse, so a document that opens today
/// still opens and the failure is reported where it was reported before.
pub fn face_mark_indexes(data: &[u8], gpos: &Layout) -> FaceMarkIndexes {
    let mut out: FaceMarkIndexes = std::collections::HashMap::new();
    for lookup in &gpos.lookups {
        let Ok((kind, subs)) = resolve_extension(data, lookup) else { continue };
        if !matches!(kind, 4..=6) {
            continue;
        }
        for sub in subs {
            if out.contains_key(&(sub, kind)) {
                continue;
            }
            let built = match mark_attach(data, sub, kind) {
                Ok(ma) => Ok(std::sync::Arc::new(MarkIndex::build(&ma))),
                Err(e) => Err(e),
            };
            out.insert((sub, kind), built);
        }
    }
    out
}

/// Development counters, behind the `devtools` feature the tree already has.
///
/// With the feature off these statics do not exist and every call site compiles
/// to nothing, so no release number can be affected by an instrument. With it
/// on, the counters are read by tests/harness/src/bin/shape_page.rs.
pub static GPOS_IDX_BUILDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(feature = "devtools")]
pub static GPOS_AO_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(feature = "devtools")]
pub static GPOS_MARKS_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many times the mark-attachment index was rebuilt, and how many
/// apply_one calls ran, since the last read. Empty without `devtools`.
#[cfg(feature = "devtools")]
pub fn take_gpos_counts() -> Vec<(&'static str, u64)> {
    use std::sync::atomic::Ordering::Relaxed;
    vec![
        ("mark indexes built", GPOS_IDX_BUILDS.swap(0, Relaxed)),
        ("apply_one calls", GPOS_AO_CALLS.swap(0, Relaxed)),
        ("apply_marks ns", GPOS_MARKS_NS.swap(0, Relaxed)),
    ]
}
#[cfg(not(feature = "devtools"))]
pub fn take_gpos_counts() -> Vec<(&'static str, u64)> {
    Vec::new()
}

pub fn apply_gpos(
    data: &[u8],
    gpos: &Layout,
    gdef: Option<&Gdef>,
    indexes: &FaceMarkIndexes,
    script_tag: &[u8; 4],
    rtl: bool,
    buf: &mut [GlyphInfo],
) -> Result<(), String> {
    for lookup_index in feature_lookups(gpos, script_tag, &[*b"kern"]) {
        let Some(lookup) = gpos.lookups.get(lookup_index as usize) else { continue };
        
        let (flag, mset) = flags_of(lookup, gdef)?;
        let (kind, subs) = resolve_extension(data, lookup)?;
        if kind == 1 {
            apply_single(data, flag, mset, &subs, gdef, buf)?;
            continue;
        }
        if kind == 8 {
            
            if rtl {
                buf.reverse();
            }
            let r = apply_chain(data, gpos, gdef, indexes, lookup, &subs, buf, None, 0);
            if rtl {
                buf.reverse();
            }
            r?;
            continue;
        }
        if kind != 2 {
            
            continue;
        }
        for sub in &subs {
            let pairs = read_pairs(data, *sub)?;
            if buf.len() < 2 {
                continue;
            }
            let mut i = 0usize;
            while i + 1 < buf.len() {
                
                let mut j = i + 1;
                while j < buf.len() && skipped(flag, mset, gdef, buf[j].gid) {
                    j += 1;
                }
                if j >= buf.len() {
                    break;
                }
                if skipped(flag, mset, gdef, buf[i].gid) {
                    i += 1;
                    continue;
                }
                let first = buf[i].gid;
                let second = buf[j].gid;
                let mut advanced = false;
                if let Some((v1, v2)) = pairs.values(first, second) {
                    add(&mut buf[i], v1);
                    add(&mut buf[j], v2);
                    advanced = true;
                }
                
                i = if advanced || j == i + 1 { j } else { i + 1 };
            }
        }
    }
    Ok(())
}

fn apply_cursive_lookup(
    data: &[u8],
    flag: u16,
    mset: Option<&[u16]>,
    subs: &[usize],
    gdef: Option<&Gdef>,
    rtl: bool,
    buf: &mut [GlyphInfo],
) -> Result<(), String> {
    type Joins = HashMap<u16, (Option<Anchor>, Option<Anchor>)>;
    let tables: Vec<Joins> = subs
        .iter()
        .map(|sub| {
            cursive_pos(data, *sub)
                .map(|v| v.into_iter().map(|r| (r.glyph, (r.entry, r.exit))).collect())
        })
        .collect::<Result<_, _>>()?;
    let n = buf.len();
    let right_to_left = flag & FLAG_RIGHT_TO_LEFT != 0;
    let mut parent: Vec<Option<usize>> = vec![None; n];
    let before: Vec<(i32, i32)> = buf.iter().map(|g| (g.x_offset, g.y_offset)).collect();
    for j in 0..n {
        if skipped(flag, mset, gdef, buf[j].gid) {
            continue;
        }
        let Some(i) = prev_position(flag, mset, gdef, buf, j) else { continue };
        for table in &tables {
            let (Some((Some(entry), _)), Some((_, Some(exit)))) =
                (table.get(&buf[j].gid), table.get(&buf[i].gid))
            else {
                continue;
            };
            let (ex, ey) = (i32::from(exit.x), i32::from(exit.y));
            let (nx, ny) = (i32::from(entry.x), i32::from(entry.y));
            if rtl {
                let d = ex + buf[i].x_offset;
                buf[i].x_advance -= d;
                buf[i].x_offset -= d;
                buf[j].x_advance = nx + buf[j].x_offset;
            } else {
                buf[i].x_advance = ex + buf[i].x_offset;
                let d = nx + buf[j].x_offset;
                buf[j].x_advance -= d;
                buf[j].x_offset -= d;
            }
            let (child, par, dy) =
                if right_to_left { (i, j, ny - ey) } else { (j, i, ey - ny) };
            if parent[child].is_none() {
                parent[child] = Some(par);
                buf[child].y_offset = dy;
            }
            break;
        }
    }
    
    let local: Vec<i32> = buf.iter().map(|g| g.y_offset).collect();
    for k in 0..n {
        let mut total = local[k];
        let mut at = k;
        let mut hops = 0;
        while let Some(p) = parent[at] {
            if hops > n {
                break;
            }
            total += local[p];
            at = p;
            hops += 1;
        }
        if parent[k].is_some() {
            buf[k].y_offset = total;
        }
    }
    
    let mut base: Option<usize> = None;
    for k in 0..n {
        if class_of(gdef, buf[k].gid) == 3 {
            if let Some(b) = base {
                buf[k].x_offset += buf[b].x_offset - before[b].0;
                buf[k].y_offset += buf[b].y_offset - before[b].1;
            }
        } else {
            base = Some(k);
        }
    }
    Ok(())
}

pub fn apply_cursive(
    data: &[u8],
    gpos: &Layout,
    gdef: Option<&Gdef>,
    script_tag: &[u8; 4],
    rtl: bool,
    buf: &mut [GlyphInfo],
) -> Result<(), String> {
    for lookup_index in feature_lookups(gpos, script_tag, &[*b"curs"]) {
        let Some(lookup) = gpos.lookups.get(lookup_index as usize) else { continue };
        let (flag, mset) = flags_of(lookup, gdef)?;
        let (kind, subs) = resolve_extension(data, lookup)?;
        if kind != 3 {
            continue;
        }
        apply_cursive_lookup(data, flag, mset, &subs, gdef, rtl, buf)?;
    }
    Ok(())
}

pub fn apply_marks(
    data: &[u8],
    gpos: &Layout,
    gdef: Option<&Gdef>,
    script_tag: &[u8; 4],
    buf: &mut [GlyphInfo],
    indexes: &FaceMarkIndexes,
) -> Result<(), String> {
    for lookup_index in feature_lookups(gpos, script_tag, &[*b"mark", *b"mkmk"]) {
        let Some(lookup) = gpos.lookups.get(lookup_index as usize) else { continue };
        let (kind, subs) = resolve_extension(data, lookup)?;
        if kind == 8 {
            apply_chain(data, gpos, gdef, indexes, lookup, &subs, buf, None, 0)?;
            continue;
        }
        if !matches!(kind, 4..=6) {
            continue;
        }
        for sub in &subs {
            let idx = match indexes.get(&(*sub, kind)) {
                Some(Ok(i)) => std::sync::Arc::clone(i),
                Some(Err(e)) => return Err(e.clone()),
                None => std::sync::Arc::new(MarkIndex::build(&mark_attach(data, *sub, kind)?)),
            };
            apply_one(&idx, kind, gdef, buf, None);
        }
    }
    Ok(())
}

fn apply_one(ma: &MarkIndex, kind: u16, gdef: Option<&Gdef>, buf: &mut [GlyphInfo], only: Option<usize>) {
    if buf.is_empty() {
        return;
    }
    dev_inc!(GPOS_AO_CALLS, 1);
    let marks = &ma.marks;
    let attaches = &ma.attaches;
    let covered = &ma.covered;

    for i in 0..buf.len() {
        if only.is_some_and(|p| p != i) {
            continue;
        }
        let Some((mclass, manchor)) = marks.get(&buf[i].gid).copied() else { continue };
        let mut j = i;
        let mut base = None;
        while j > 0 {
            j -= 1;
            let is_mark = class_of(gdef, buf[j].gid) == 3;
            if kind == 6 {
                if is_mark && covered.contains(&buf[j].gid) {
                    base = Some(j);
                    break;
                }
                if !is_mark {
                    break;
                }
            } else if covered.contains(&buf[j].gid) && !is_mark {
                base = Some(j);
                break;
            }
        }
        let Some(j) = base else { continue };
        let Some(anchor) = attaches.get(&(buf[j].gid, mclass)).copied() else { continue };
        buf[i].x_offset = buf[j].x_offset + i32::from(anchor.x) - i32::from(manchor.x);
        buf[i].y_offset = buf[j].y_offset + i32::from(anchor.y) - i32::from(manchor.y);
    }
}

pub fn zero_mark_widths(gdef: Option<&Gdef>, buf: &mut [GlyphInfo]) {
    for info in buf.iter_mut() {
        if class_of(gdef, info.gid) == 3 {
            info.x_advance = 0;
        }
    }
}

pub fn kern_lookups(gpos: &Layout, script_tag: &[u8; 4]) -> Vec<u16> {
    feature_lookups(gpos, script_tag, &[*b"kern"])
}

fn kern_pairs(data: &[u8]) -> Vec<((u16, u16), i32)> {
    let be16 = |o: usize| -> Option<u16> {
        data.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    };
    let mut out = Vec::new();
    if be16(0) != Some(0) {
        return out;
    }
    let tables = be16(2).unwrap_or(0);
    let mut off = 4usize;
    for _ in 0..tables {
        let (Some(length), Some(coverage)) = (be16(off + 2), be16(off + 4)) else { break };
        let format = coverage >> 8;
        let horizontal = coverage & 1 == 1;
        if format == 0 && horizontal {
            let n = be16(off + 6).unwrap_or(0) as usize;
            for i in 0..n {
                let base = off + 14 + i * 6;
                let (Some(left), Some(right), Some(value)) =
                    (be16(base), be16(base + 2), be16(base + 4))
                else {
                    break;
                };
                out.push(((left, right), i32::from(value as i16)));
            }
        }
        let step = length as usize;
        if step < 6 {
            break;
        }
        off += step;
    }
    out
}

fn split_pair_value(value: i32) -> (i32, i32) {
    let first = value >> 1;
    (first, value - first)
}

pub fn apply_kern_fallback(data: &[u8], buf: &mut [GlyphInfo]) -> usize {
    let pairs = kern_pairs(data);
    if pairs.is_empty() || buf.len() < 2 {
        return 0;
    }
    let mut applied = 0usize;
    for i in 0..buf.len() - 1 {
        let (left, right) = (buf[i].gid, buf[i + 1].gid);
        let Some((_, value)) = pairs.iter().find(|((l, r), _)| *l == left && *r == right) else {
            continue;
        };
        let (first, second) = split_pair_value(*value);
        buf[i].x_advance += first;
        buf[i + 1].x_advance += second;
        buf[i + 1].x_offset += second;
        applied += 1;
    }
    applied
}

#[cfg(test)]
mod no_builds_while_shaping {
    use super::*;

    fn be16(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }

    /// Two lookups: 0 is a chain context (format 2) whose single rule fires on
    /// the first glyph and records lookup 1, and 1 is a mark to base lookup.
    /// The chain subtable is at 0, the mark subtable at 36.
    fn blob() -> Vec<u8> {
        let mut d = Vec::new();
        d.extend(be16(2));
        d.extend(be16(14));
        d.extend(be16(0));
        d.extend(be16(0));
        d.extend(be16(0));
        d.extend(be16(1));
        d.extend(be16(20));
        d.extend(be16(1));
        d.extend(be16(1));
        d.extend(be16(11));
        d.extend(be16(1));
        d.extend(be16(4));
        d.extend(be16(0));
        d.extend(be16(1));
        d.extend(be16(0));
        d.extend(be16(1));
        d.extend(be16(0));
        d.extend(be16(1));
        assert_eq!(d.len(), 36, "the mark subtable starts here");
        d.extend(be16(1));
        d.extend(be16(12));
        d.extend(be16(18));
        d.extend(be16(1));
        d.extend(be16(24));
        d.extend(be16(36));
        d.extend(be16(1));
        d.extend(be16(1));
        d.extend(be16(10));
        d.extend(be16(1));
        d.extend(be16(1));
        d.extend(be16(11));
        d.extend(be16(1));
        d.extend(be16(0));
        d.extend(be16(6));
        d.extend(be16(1));
        d.extend(be16(0));
        d.extend(be16(0));
        d.extend(be16(1));
        d.extend(be16(4));
        d.extend(be16(1));
        d.extend(be16(0));
        d.extend(be16(0));
        assert_eq!(d.len(), 82);
        d
    }

    fn layout() -> crate::font_layout::Layout {
        use crate::font_layout::{Feature, LangSys, Lookup, Script};
        crate::font_layout::Layout {
            major: 1,
            minor: 0,
            scripts: vec![Script {
                tag: *b"DFLT",
                default: Some(LangSys { required: None, features: vec![0] }),
                langs: Vec::new(),
            }],
            features: vec![Feature { tag: *b"mark", lookups: vec![0] }],
            lookups: vec![
                Lookup { kind: 8, flag: 0, mark_filtering_set: None, subtables: 1, subtable_offsets: vec![0] },
                Lookup { kind: 4, flag: 0, mark_filtering_set: None, subtables: 1, subtable_offsets: vec![36] },
            ],
        }
    }

    /// A mark lookup reached through a chain must use the face's index. The
    /// invariant is that shaping builds no index at all: everything a face
    /// needs is built when its layout is parsed.
    ///
    /// No face in this tree reaches this path today (Noto Naskh Arabic has no
    /// chained GPOS lookups at all, and the Latin faces' chains never match the
    /// text we shape), so this fixture is constructed. It holds the path open
    /// rather than reporting a defect that shows up in a document today.
    #[test]
    fn a_mark_lookup_reached_through_a_chain_builds_no_index() {
        let data = blob();
        let gpos = layout();
        let indexes = face_mark_indexes(&data, &gpos);
        GPOS_IDX_BUILDS.store(0, std::sync::atomic::Ordering::Relaxed);

        let mut buf = vec![
            crate::shaper::glyph_for_test(11),
            crate::shaper::glyph_for_test(10),
        ];
        apply_marks(&data, &gpos, None, b"DFLT", &mut buf, &indexes)
            .expect("the chain fires and the mark lookup applies");

        let built = GPOS_IDX_BUILDS.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            built, 0,
            "shaping built {built} mark index(es) instead of using the {n} the face's layout already holds",
            n = indexes.len()
        );
    }
}
