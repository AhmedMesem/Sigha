use std::collections::HashMap;

use crate::images::{self, ImageBudget};
use crate::opc::{self, Package, Rels};
use crate::xml::El;
use crate::{Error, Parsed};
use sigha_base::model::{Block, Cell, Doc, Inline, Merge};

const MAX_STYLE_CHAIN: usize = 16;

type ListBuf = (String, bool, Vec<(u8, Vec<Inline>)>);

#[derive(Default, Clone)]
struct Style {
    based_on: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    heading: Option<u8>,
    
    num: Option<(String, u8)>,
}

/// A part's XML, or `None` when it is not there or cannot be read.
///
/// A part past a ceiling is not a part that is missing. Answering `None` reads
/// the document as one that never had styles, and the text comes out with the
/// styling gone and nothing said; the refusal leaves as `Limit` instead. A part
/// that is damaged is still a part this reader skips.
fn part_xml(pkg: &mut Package<'_>, target: &str) -> Result<Option<El>, opc::Error> {
    match pkg.xml(target) {
        Ok(part) => Ok(part),
        Err(e) if e.is_limit() => Err(e),
        Err(_) => Ok(None),
    }
}

#[derive(Default)]
struct Styles {
    map: HashMap<String, Style>,
}

impl Styles {
    fn load(pkg: &mut Package<'_>, rels: &Rels) -> Result<Styles, opc::Error> {
        let mut s = Styles::default();
        let Some(target) = rels.first("styles").map(|r| r.target.clone()) else {
            return Ok(s);
        };
        let Some(part) = part_xml(pkg, &target)? else {
            return Ok(s);
        };
        for st in part.elements().filter(|e| e.local() == "style") {
            let Some(id) = st.attr("styleId") else { continue };
            let name = st.child("name").and_then(|n| n.attr("val")).unwrap_or("");
            let mut style = Style {
                based_on: st.child("basedOn").and_then(|b| b.attr("val")).map(str::to_string),
                heading: heading_of(name).or_else(|| heading_of(id)),
                ..Style::default()
            };
            if let Some(rpr) = st.child("rPr") {
                style.bold = flag(rpr, "b");
                style.italic = flag(rpr, "i");
            }
            if let Some(ppr) = st.child("pPr") {
                style.num = num_of(ppr);
                if style.heading.is_none() {
                    style.heading = ppr
                        .child("outlineLvl")
                        .and_then(|o| o.attr("val"))
                        .and_then(|v| v.parse::<u8>().ok())
                        .map(|l| l.clamp(0, 8) + 1);
                }
            }
            s.map.insert(id.to_string(), style);
        }
        Ok(s)
    }

    fn chain<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Style> {
        let mut cur = Some(id);
        let mut n = 0;
        std::iter::from_fn(move || {
            let id = cur?;
            if n >= MAX_STYLE_CHAIN {
                return None;
            }
            n += 1;
            let st = self.map.get(id)?;
            cur = st.based_on.as_deref();
            Some(st)
        })
    }

    fn heading(&self, id: &str) -> Option<u8> {
        self.chain(id).find_map(|s| s.heading)
    }

    fn bold(&self, id: &str) -> Option<bool> {
        self.chain(id).find_map(|s| s.bold)
    }

    fn italic(&self, id: &str) -> Option<bool> {
        self.chain(id).find_map(|s| s.italic)
    }

    fn num(&self, id: &str) -> Option<(String, u8)> {
        self.chain(id).find_map(|s| s.num.clone())
    }
}

fn heading_of(name: &str) -> Option<u8> {
    let n = name.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    let n = n.trim();
    if matches!(n, "title" | "titre" | "titel" | "titolo" | "titulo" | "título") {
        return Some(1);
    }
    if matches!(n, "subtitle" | "sous titre" | "untertitel" | "sottotitolo" | "subtitulo" | "subtítulo") {
        return Some(2);
    }
    for word in ["heading", "titre", "überschrift", "uberschrift", "encabezado", "titolo", "título", "kop"] {
        if let Some(rest) = n.strip_prefix(word) {
            let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
            if let Ok(l) = digits.parse::<u8>() {
                return Some(l.clamp(1, 6));
            }
        }
    }
    None
}

fn flag(e: &El, name: &str) -> Option<bool> {
    let el = e.child(name)?;
    Some(!matches!(el.attr("val"), Some("0" | "false" | "off")))
}

fn num_of(ppr: &El) -> Option<(String, u8)> {
    let num_pr = ppr.child("numPr")?;
    let id = num_pr.child("numId").and_then(|n| n.attr("val"))?;
    if id == "0" {
        return None;
    }
    let level = num_pr.child("ilvl").and_then(|l| l.attr("val")).and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
    Some((id.to_string(), level))
}

#[derive(Default)]
struct Numbering {
    
    lists: HashMap<String, Vec<bool>>,
    
    indents: HashMap<(String, u8), i64>,
}

impl Numbering {
    fn load(pkg: &mut Package<'_>, rels: &Rels) -> Result<Numbering, opc::Error> {
        let mut n = Numbering::default();
        let Some(target) = rels.first("numbering").map(|r| r.target.clone()) else {
            return Ok(n);
        };
        let Some(part) = part_xml(pkg, &target)? else {
            return Ok(n);
        };
        let mut abstract_levels: HashMap<String, Vec<bool>> = HashMap::new();
        let mut abstract_indents: HashMap<String, HashMap<u8, i64>> = HashMap::new();
        for a in part.elements().filter(|e| e.local() == "abstractNum") {
            let Some(id) = a.attr("abstractNumId") else { continue };
            let mut v = vec![false; 9];
            for lvl in a.elements().filter(|e| e.local() == "lvl") {
                let Some(i) = lvl.attr("ilvl").and_then(|x| x.parse::<u8>().ok()) else { continue };
                let fmt = lvl.child("numFmt").and_then(|f| f.attr("val")).unwrap_or("decimal");
                if let Some(slot) = v.get_mut(usize::from(i)) {
                    *slot = fmt != "bullet" && fmt != "none";
                }
                
                if let Some(left) = lvl
                    .child("pPr")
                    .and_then(|p| p.child("ind"))
                    .or_else(|| lvl.child("ind"))
                    .and_then(|ind| ind.attr("left").or_else(|| ind.attr("start")))
                    .and_then(|x| x.trim().parse::<i64>().ok())
                {
                    abstract_indents.entry(id.to_string()).or_default().insert(i, left);
                }
            }
            abstract_levels.insert(id.to_string(), v);
            if let Some(ind) = abstract_indents.remove(id) {
                for (lvl, left) in ind {
                    n.indents.insert((id.to_string(), lvl), left);
                }
            }
        }
        for num in part.elements().filter(|e| e.local() == "num") {
            let (Some(id), Some(abs)) = (num.attr("numId"), num.child("abstractNumId").and_then(|a| a.attr("val"))) else {
                continue;
            };
            if let Some(v) = abstract_levels.get(abs) {
                n.lists.insert(id.to_string(), v.clone());
            }
            let per_abs: Vec<(u8, i64)> = n
                .indents
                .iter()
                .filter(|((a, _), _)| a == abs)
                .map(|((_, lvl), left)| (*lvl, *left))
                .collect();
            for (lvl, left) in per_abs {
                n.indents.insert((id.to_string(), lvl), left);
            }
        }
        Ok(n)
    }

    fn indent(&self, num_id: &str, level: u8) -> Option<i64> {
        self.indents.get(&(num_id.to_string(), level)).copied()
    }

    fn ordered(&self, num_id: &str, level: u8) -> bool {
        self.lists.get(num_id).and_then(|l| l.get(usize::from(level))).copied().unwrap_or(false)
    }
}

#[derive(Clone, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    link: Option<String>,
    /// The run's font family, kept so a symbol font's codes can be read as the characters
    /// the font draws. `None` means the run carries no family of its own.
    font: Option<String>,
}

pub fn read(bytes: &[u8], limits: opc::Limits, images: images::ImageLimits) -> Result<Parsed, Error> {
    let mut pkg = Package::open(bytes, limits)?;
    let main = match pkg.main_part()? {
        Some(m) => m,
        None if pkg.has("word/document.xml") => "word/document.xml".to_string(),
        None => return Err(Error::Package(opc::Error::Missing("word/document.xml".into()))),
    };
    let rels = pkg.rels(&main)?;
    // Counted before the reader takes the package, and before the body is read:
    // a header or a footer is furniture the body never holds, so the lines in it
    // are what the output leaves behind.
    let (header_lines, footer_lines) = furniture_lines(&mut pkg, &rels)?;
    let styles = Styles::load(&mut pkg, &rels)?;
    let numbering = Numbering::load(&mut pkg, &rels)?;
    let title = core_title(&mut pkg).map_err(Error::Package)?;
    let mut notes = Notes::load(&mut pkg, &rels)?;
    let doc = pkg.xml(&main)?.ok_or_else(|| Error::Package(opc::Error::Missing(main.clone())))?;
    let mut r = Reader {
        pkg: &mut pkg,
        rels: &rels,
        styles: &styles,
        numbering: &numbering,
        budget: ImageBudget::new(images),
        warnings: Vec::new(),
        comments: 0,
        drawings_empty: 0,
        alt_chunks: Vec::new(),
        nested_rows: 0,
        first_nested: None,
        tables: 0,
        out: Vec::new(),
        list: None,
        lefts: Vec::new(),
        notes: &mut notes,
    };
    if let Some(body) = doc.child("body") {
        r.blocks(body)?;
    }
    r.flush_list();
    // Every part this document says holds text and this reader does not read, wherever it sits:
    // one pass over the document rather than an arm in each walk, because a package hides a part
    // in places no walk visits on purpose (a table cell, a text box, a footnote, an
    // mc:AlternateContent branch). The per-element arms below record nothing, so a part is
    // counted once and only here.
    unread_parts(&doc, &rels, &mut r.alt_chunks);
    let taken = std::mem::take(&mut r.notes.taken);
    if !taken.is_empty() {
        r.out.push(Block::Heading(2, vec![Inline::new("Notes")]));
        r.out.push(Block::List { ordered: true, items: taken.into_iter().map(|t| (0, vec![Inline::new(t)])).collect() });
    }
    let lefts = std::mem::take(&mut r.lefts);
    let Reader { mut out, mut warnings, comments, drawings_empty, alt_chunks, nested_rows, first_nested, .. } = r;
    rank_levels(&mut out, &lefts);
    warnings.extend(pkg.warnings().iter().cloned());
    if header_lines + footer_lines > 0 {
        warnings.push(
            crate::warn::Warning::HeaderFooterDropped { header: header_lines, footer: footer_lines }
                .text(),
        );
    }
    if comments > 0 {
        warnings.push(crate::warn::Warning::CommentDropped { count: comments }.text());
    }
    if drawings_empty > 0 {
        warnings.push(crate::warn::Warning::DrawingEmpty.text());
    }
    for part in alt_chunks {
        warnings.push(crate::warn::Warning::AltChunk { part }.text());
    }
    if nested_rows > 0 {
        let first = first_nested.unwrap_or_else(|| "a cell".to_string());
        warnings.push(crate::warn::Warning::NestedTable { rows: nested_rows, first }.text());
    }
    Ok(Parsed { doc: Doc { title, blocks: out, date1904: false }, warnings })
}

/// Lines of text in the header and footer parts, which the body never holds.
///
/// Word keeps a header and a footer in parts of their own, `word/header1.xml`
/// and `word/footer1.xml` by default, and reaches them from the document part's
/// own relationship part, `word/_rels/document.xml.rels`: the same rels this
/// reader already opens for styles, numbering and notes, matched by a
/// relationship type that ends in `/header` or `/footer`, with the target
/// resolved relative to the document part's folder. `sectPr` says which of them
/// a section uses and in what role; every one of them is counted, because a part
/// the last section does not point at is still text the body does not hold.
fn furniture_lines(pkg: &mut Package<'_>, rels: &Rels) -> Result<(u32, u32), opc::Error> {
    let mut counts = [0u32; 2];
    let mut seen: Vec<String> = Vec::new();
    for (i, kind) in ["header", "footer"].into_iter().enumerate() {
        for rel in rels.all(kind) {
            if seen.contains(&rel.target) {
                continue;
            }
            seen.push(rel.target.clone());
            let Some(part) = pkg.xml(&rel.target)? else { continue };
            let text = blocks_text(&part);
            let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
            let Some(slot) = counts.get_mut(i) else { continue };
            *slot = slot.saturating_add(u32::try_from(lines).unwrap_or(u32::MAX));
        }
    }
    Ok((counts[0], counts[1]))
}

fn rank_levels(blocks: &mut [Block], lefts: &[Option<i64>]) {
    let mut distinct: Vec<i64> = lefts.iter().flatten().copied().collect();
    distinct.sort_unstable();
    distinct.dedup();
    let mut next = lefts.iter();
    for b in blocks.iter_mut() {
        let Block::List { items, .. } = b else { continue };
        for (level, _) in items.iter_mut() {
            let Some(left) = next.next().copied().flatten() else { continue };
            if let Some(rank) = distinct.iter().position(|d| *d == left) {
                *level = u8::try_from(rank).unwrap_or(u8::MAX);
            }
        }
    }
}

struct Notes {
    foot: HashMap<String, String>,
    end: HashMap<String, String>,
    
    taken: Vec<String>,
}

impl Notes {
    fn load(pkg: &mut Package<'_>, rels: &Rels) -> Result<Notes, opc::Error> {
        let mut n = Notes { foot: HashMap::new(), end: HashMap::new(), taken: Vec::new() };
        for (kind, tag, into_foot) in [("footnotes", "footnote", true), ("endnotes", "endnote", false)] {
            let Some(target) = rels.first(kind).map(|r| r.target.clone()) else { continue };
            let Some(part) = part_xml(pkg, &target)? else { continue };
            for note in part.elements().filter(|e| e.local() == tag) {
                if matches!(note.attr("type"), Some("separator" | "continuationSeparator" | "continuationNotice")) {
                    continue;
                }
                let Some(id) = note.attr("id") else { continue };
                let text = blocks_text(note).trim().replace('\n', " ");
                if text.is_empty() {
                    continue;
                }
                if into_foot {
                    n.foot.insert(id.to_string(), text);
                } else {
                    n.end.insert(id.to_string(), text);
                }
            }
        }
        Ok(n)
    }
}

fn core_title(pkg: &mut Package<'_>) -> Result<Option<String>, opc::Error> {
    let Some(core) = part_xml(pkg, "docProps/core.xml")? else {
        return Ok(None);
    };
    Ok(core.elements().find(|e| e.local() == "title").map(|t| t.text().trim().to_string()).filter(|t| !t.is_empty()))
}

struct Reader<'p, 'a, 's> {
    pkg: &'p mut Package<'a>,
    rels: &'s Rels,
    styles: &'s Styles,
    numbering: &'s Numbering,
    budget: ImageBudget,
    warnings: Vec<String>,
    
    comments: u32,

    drawings_empty: u32,

    /// The imported parts this document holds and this reader did not read, by
    /// the part that holds their text.
    alt_chunks: Vec<String>,

    /// Rows of a table written inside a cell, which a flat table has no place
    /// for, and where the first such cell is.
    nested_rows: u32,
    first_nested: Option<String>,

    /// Which table is being read, counting from one, so a warning can say where.
    tables: usize,
    out: Vec<Block>,
    
    list: Option<ListBuf>,
    
    lefts: Vec<Option<i64>>,
    notes: &'s mut Notes,
}

impl Reader<'_, '_, '_> {
    fn warn(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if !self.warnings.contains(&m) && self.warnings.len() < 100 {
            self.warnings.push(m);
        }
    }

    fn blocks(&mut self, e: &El) -> Result<(), Error> {
        for c in e.elements() {
            match c.local() {
                "p" => self.paragraph(c)?,
                "tbl" => {
                    self.flush_list();
                    self.table(c)?;
                }
                "sdt" => {
                    if let Some(content) = c.child("sdtContent") {
                        self.blocks(content)?;
                    }
                }
                "sdtContent" | "ins" | "customXml" | "smartTag" | "moveTo" => self.blocks(c)?,
                // Named by the document-wide pass in read(), which also finds them inside a
                // cell, a text box or a branch no walk reaches.
                "altChunk" | "subDoc" => {}
                "del" | "moveFrom" => {}
                "AlternateContent" => {
                    if let Some(choice) = c.child("Choice") {
                        self.blocks(choice)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn paragraph(&mut self, p: &El) -> Result<(), Error> {
        let ppr = p.child("pPr");
        let style_id = ppr.and_then(|x| x.child("pStyle")).and_then(|s| s.attr("val"));
        let heading = style_id.and_then(|s| self.styles.heading(s));
        let num = ppr.and_then(num_of).or_else(|| style_id.and_then(|s| self.styles.num(s)));
        let base = Fmt {
            bold: style_id.and_then(|s| self.styles.bold(s)).unwrap_or(false),
            italic: style_id.and_then(|s| self.styles.italic(s)).unwrap_or(false),
            link: None,
            font: None,
        };
        let mut inl = Vec::new();
        let mut after: Vec<Block> = Vec::new();
        self.inline(p, &base, &mut inl, &mut after)?;
        trim(&mut inl);
        if let Some((num_id, level)) = num {
            let ordered = self.numbering.ordered(&num_id, level);
            
            let left = ppr
                .and_then(|x| x.child("ind"))
                .and_then(|ind| ind.attr("left").or_else(|| ind.attr("start")))
                .and_then(|x| x.trim().parse::<i64>().ok())
                .or_else(|| self.numbering.indent(&num_id, level));
            self.lefts.push(left);
            let same = matches!(&self.list, Some((id, ord, _)) if *id == num_id && *ord == ordered);
            if same {
                if let Some((_, _, items)) = self.list.as_mut() {
                    items.push((level, inl));
                }
            } else {
                self.flush_list();
                self.list = Some((num_id, ordered, vec![(level, inl)]));
            }
        } else {
            self.flush_list();
            if !inl.is_empty() {
                match heading {
                    Some(l) => self.out.push(Block::Heading(l, inl)),
                    None => self.out.push(Block::Para(inl)),
                }
            }
        }
        self.out.extend(after);
        Ok(())
    }

    fn flush_list(&mut self) {
        if let Some((_, ordered, items)) = self.list.take()
            && !items.is_empty()
        {
            self.out.push(Block::List { ordered, items });
        }
    }

    fn table(&mut self, tbl: &El) -> Result<(), Error> {
        self.tables += 1;
        let this_table = self.tables;
        let mut all: Vec<Vec<Cell>> = Vec::new();
        // For each column, the row and cell a vertical merge started in, so a continuation cell
        // points at the same rectangle instead of looking like a cell of its own.
        let mut vertical: Vec<Option<(usize, usize, u32)>> = Vec::new();
        for tr in table_rows(tbl) {
            let cells: Vec<&El> = tr.elements().filter(|c| c.local() == "tc").collect();
            if cells.is_empty() {
                continue;
            }
            let row = all.len();
            let mut values: Vec<Cell> = Vec::new();
            // Rectangles this row extends, applied once the row is in place: (start row, start
            // cell, last row).
            let mut extends: Vec<(usize, usize, u32)> = Vec::new();
            let mut col: usize = 0;
            for c in &cells {
                let tcpr = c.child("tcPr");
                let span = tcpr
                    .and_then(|p| p.child("gridSpan"))
                    .and_then(|g| g.attr("val"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
                // `w:vMerge` with no val means "continue"; `restart` opens a new rectangle.
                let vmerge = tcpr
                    .and_then(|p| p.child("vMerge"))
                    .map(|m| m.attr("val").unwrap_or("continue").to_string());
                let (text, nested) = cell_text(c);
                if nested > 0 {
                    self.nested_rows += nested;
                    if self.first_nested.is_none() {
                        self.first_nested =
                            Some(format!("row {}, column {} of table {this_table}", row + 1, col + 1));
                    }
                }
                let mut cell = Cell::text(text);
                let started_above = if vmerge.as_deref() == Some("continue") {
                    vertical.get(col).copied().flatten()
                } else {
                    None
                };
                match started_above {
                    Some((start_row, start_cell, start_span)) => {
                        let first_col = start_cell as u32;
                        cell.merge = Some(Merge {
                            first_row: start_row as u32,
                            first_col,
                            last_row: row as u32,
                            last_col: first_col + start_span - 1,
                        });
                        extends.push((start_row, start_cell, row as u32));
                    }
                    None => {
                        if span > 1 || vmerge.is_some() {
                            cell.merge = Some(Merge {
                                first_row: row as u32,
                                first_col: col as u32,
                                last_row: row as u32,
                                last_col: col as u32 + span - 1,
                            });
                        }
                        if vertical.len() < col + span as usize {
                            vertical.resize(col + span as usize, None);
                        }
                        for slot in vertical.iter_mut().skip(col).take(span as usize) {
                            *slot = Some((row, values.len(), span));
                        }
                    }
                }
                values.push(cell);
                col += span as usize;
            }
            all.push(values);
            for (start_row, start_cell, last_row) in extends {
                if let Some(cell) = all.get_mut(start_row).and_then(|r| r.get_mut(start_cell))
                    && let Some(merge) = cell.merge.as_mut()
                {
                    merge.last_row = last_row;
                }
            }
        }
        if all.is_empty() {
            return Ok(());
        }
        // The first row is the header, as before; the rest are the body.
        let mut all = all;
        let header = Some(all.remove(0));
        self.out.push(Block::table_of(header, all, false));
        Ok(())
    }

    fn inline(&mut self, e: &El, fmt: &Fmt, out: &mut Vec<Inline>, after: &mut Vec<Block>) -> Result<(), Error> {
        for c in e.elements() {
            match c.local() {
                "t" => {
                    // A run in a symbol font stores its characters as that font's codes, so the
                    // text has to be read through the font before anything downstream sees it.
                    let text = c.text();
                    match fmt.font.as_deref().filter(|fam| crate::symbol_fonts::is_symbol_font(fam)) {
                        Some(family) => push_text(out, &crate::symbol_fonts::map_text(family, &text), fmt),
                        None => push_text(out, &text, fmt),
                    }
                }
                "tab" | "ptab" => push_text(out, "\t", fmt),
                "br" | "cr" => push_text(out, "\n", fmt),
                "noBreakHyphen" => push_text(out, "\u{2011}", fmt),
                // A single character from a symbol font, named by its own font and code rather
                // than by a run's font, so it is read the same way a symbol-font run is.
                "sym" => {
                    if let Some(ch) = sym_char_of(c) {
                        push_text(out, &ch.to_string(), fmt);
                    }
                }
                "r" => {
                    let rpr = c.child("rPr");
                    let rstyle = rpr.and_then(|x| x.child("rStyle")).and_then(|s| s.attr("val"));
                    let mut f = fmt.clone();
                    if let Some(id) = rstyle {
                        if let Some(b) = self.styles.bold(id) {
                            f.bold = b;
                        }
                        if let Some(i) = self.styles.italic(id) {
                            f.italic = i;
                        }
                    }
                    if let Some(b) = rpr.and_then(|x| flag(x, "b")) {
                        f.bold = b;
                    }
                    if let Some(i) = rpr.and_then(|x| flag(x, "i")) {
                        f.italic = i;
                    }
                    if let Some(fam) = rpr
                        .and_then(|x| x.child("rFonts"))
                        .and_then(|x| x.attr("ascii").or_else(|| x.attr("hAnsi")))
                    {
                        f.font = Some(fam.to_string());
                    }
                    self.inline(c, &f, out, after)?;
                }
                "hyperlink" => {
                    let link = c
                        .attr("id")
                        .and_then(|id| self.rels.by_id(id))
                        .map(|r| r.target.clone())
                        .or_else(|| c.attr("anchor").map(|a| format!("#{a}")))
                        .filter(|u| crate::link::is_safe_href(u));
                    let f = Fmt { link, ..fmt.clone() };
                    self.inline(c, &f, out, after)?;
                }
                "fldSimple" => {
                    let link = c
                        .attr("instr")
                        .and_then(crate::link::hyperlink_target)
                        .filter(|u| crate::link::is_safe_href(u));
                    let f = Fmt { link, ..fmt.clone() };
                    self.inline(c, &f, out, after)?;
                }
                "footnoteReference" | "endnoteReference" => {
                    let id = c.attr("id").unwrap_or("");
                    let text = if c.local() == "footnoteReference" {
                        self.notes.foot.get(id).cloned()
                    } else {
                        self.notes.end.get(id).cloned()
                    };
                    match text {
                        Some(t) => {
                            let mark = self.notes.taken.len() + 1;
                            self.notes.taken.push(t);
                            push_text(out, &format!("[{mark}]"), fmt);
                        }
                        None => self.warn(crate::warn::Warning::NoteMissing.text()),
                    }
                }
                // An OLE object is drawn by the picture it carries, so it goes
                // through the drawing reader like a picture does. One with no
                // picture in it at all is counted there with the other drawings
                // that have none, and the document says it once.
                "drawing" | "pict" | "object" => {
                    if let Some(blocks) = self.drawing(c)? {
                        after.extend(blocks);
                    }
                }
                "altChunk" | "subDoc" => {}
                "txbxContent" => {
                    
                    let mut inner = self.sub_blocks(c)?;
                    after.append(&mut inner);
                }
                "pPr" | "rPr" | "del" | "moveFrom" | "delText" | "instrText" | "delInstrText" | "Fallback" | "proofErr"
                | "bookmarkStart" | "bookmarkEnd" => {}
                
                "commentReference" => self.comments += 1,
                "commentRangeStart" | "commentRangeEnd" => {}
                _ => self.inline(c, fmt, out, after)?,
            }
        }
        Ok(())
    }

    // An imported part (`w:altChunk`) and a subdocument (`w:subDoc`) are named by the
    // document-wide pass in read(), not here.

    fn sub_blocks(&mut self, e: &El) -> Result<Vec<Block>, Error> {
        let mut r = Reader {
            pkg: self.pkg,
            rels: self.rels,
            styles: self.styles,
            numbering: self.numbering,
            budget: ImageBudget::new(images::ImageLimits::DEFAULT),
            warnings: Vec::new(),
        comments: 0,
        drawings_empty: 0,
        alt_chunks: Vec::new(),
        nested_rows: 0,
        first_nested: None,
        tables: 0,
            out: Vec::new(),
            list: None,
            lefts: Vec::new(),
            notes: self.notes,
        };
        r.blocks(e)?;
        r.flush_list();
        self.warnings.append(&mut r.warnings);
        self.comments += r.comments;
        self.drawings_empty += r.drawings_empty;
        self.alt_chunks.append(&mut r.alt_chunks);
        self.nested_rows += r.nested_rows;
        if self.first_nested.is_none() {
            self.first_nested = r.first_nested;
        }
        Ok(std::mem::take(&mut r.out))
    }

    fn drawing(&mut self, e: &El) -> Result<Option<Vec<Block>>, Error> {
        let mut blip: Option<&El> = None;
        let mut extent: Option<(u64, u64)> = None;
        let mut alt = String::new();
        let mut txbx: Option<&El> = None;
        fn walk<'a>(
            e: &'a El,
            blip: &mut Option<&'a El>,
            extent: &mut Option<(u64, u64)>,
            alt: &mut String,
            txbx: &mut Option<&'a El>,
        ) {
            for c in e.elements() {
                match c.local() {
                    "txbxContent" => *txbx = Some(c),
                    "blip" | "imagedata" => *blip = Some(c),
                    "extent" => {
                        let cx = c.attr("cx").and_then(|v| v.parse::<u64>().ok());
                        let cy = c.attr("cy").and_then(|v| v.parse::<u64>().ok());
                        if let (Some(cx), Some(cy)) = (cx, cy) {
                            *extent = Some((cx, cy));
                        }
                    }
                    "docPr" => {
                        if let Some(d) = c.attr("descr").or_else(|| c.attr("title")) {
                            *alt = d.to_string();
                        }
                    }
                    _ => walk(c, blip, extent, alt, txbx),
                }
            }
        }
        walk(e, &mut blip, &mut extent, &mut alt, &mut txbx);
        if let Some(content) = txbx {
            
            return Ok(Some(self.sub_blocks(content)?));
        }
        let Some(el) = blip else {
            // A drawing with no picture in it and no text box is a chart or a
            // diagram: content the page shows and the text does not. Counted
            // here and said once at the end, because this reader cannot hold
            // either and a document that reads as clean prose with a chart
            // missing from it is the reader being quiet about what it dropped.
            self.drawings_empty += 1;
            return Ok(None);
        };
        let id = el.attr("embed").or_else(|| el.attr("id"));
        let Some(target) = id.and_then(|i| self.rels.by_id(i)).map(|r| r.target.clone()) else {
            if el.attr("link").is_some() {
                self.warn(crate::warn::Warning::PictureLinked.text());
            } else {
                self.drawings_empty += 1;
            }
            return Ok(None);
        };
        Ok(self.picture(&target, &alt, extent)?.map(|b| vec![b]))
    }

    fn picture(&mut self, part: &str, alt: &str, extent: Option<(u64, u64)>) -> Result<Option<Block>, Error> {
        let Some(declared) = self.pkg.declared_size(part) else {
            self.warn(crate::warn::Warning::PictureMissing { part: part.to_string() }.text());
            return Ok(None);
        };
        self.budget.admit(declared)?;
        let Some(bytes) = self.pkg.get(part)? else {
            self.warn(crate::warn::Warning::PictureMissing { part: part.to_string() }.text());
            return Ok(None);
        };
        if images::media_type(&bytes).is_none() {
            self.warn(crate::warn::Warning::NotAPicture { part: part.to_string() }.text());
            return Ok(None);
        }
        self.budget.charge(bytes.len() as u64)?;
        let (w, h) = extent.unzip();
        Ok(Some(Block::Image { alt: alt.to_string(), src: part.to_string(), data: images::image_data(bytes, w, h) }))
    }
}

/// Every part this document says holds text and this reader does not read, wherever it sits.
/// A pass over the whole document rather than an arm in each walk, because a package hides a
/// part in places no walk visits on purpose. One name per part, so a part referenced twice is
/// reported once rather than counted twice.
fn unread_parts(e: &El, rels: &Rels, out: &mut Vec<String>) {
    for c in e.elements() {
        match c.local() {
            "altChunk" => push_part(c, rels, out),
            // A subdocument is a whole file whose text belongs in this one: the same loss as an
            // imported part, and the person's next move is the same, so it goes through the same
            // sentence. An imported part is always inside the package; a subdocument may be an
            // external target, which is named as it stands rather than being prefixed.
            "subDoc" => push_part(c, rels, out),
            _ => unread_parts(c, rels, out),
        }
    }
}

fn push_part(c: &El, rels: &Rels, out: &mut Vec<String>) {
    let Some(rel) = c.attr("id").and_then(|id| rels.by_id(id)) else { return };
    // A target inside the package is relative to word/, so it is named with that prefix; an
    // external one is named as it stands. An imported part is always inside the package, so the
    // altChunk-only path never had to make this distinction; a subdocument may be external.
    let part = if rel.external || rel.target.starts_with("word/") {
        rel.target.clone()
    } else {
        format!("word/{}", rel.target)
    };
    if !out.contains(&part) {
        out.push(part);
    }
}

fn table_rows(tbl: &El) -> Vec<&El> {
    fn go<'a>(e: &'a El, out: &mut Vec<&'a El>) {
        for c in e.elements() {
            match c.local() {
                "tr" => out.push(c),
                "sdt" => {
                    if let Some(content) = c.child("sdtContent") {
                        go(content, out);
                    }
                }
                "sdtContent" | "ins" | "customXml" => go(c, out),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    go(tbl, &mut v);
    v
}

/// The text of a cell, with its paragraphs kept apart by a newline so a target
/// that can hold them keeps them, and the count of rows that came from a table
/// written inside it.
fn cell_text(cell: &El) -> (String, u32) {
    let mut parts: Vec<String> = Vec::new();
    let mut nested = 0u32;
    cell_text_into(cell, &mut parts, &mut nested);
    (parts.join("\n"), nested)
}

/// A cell's children are mostly paragraphs, but a producer may wrap them: a
/// tracked insertion, a content control, a data-bound element, a moved block.
/// A wrapper is read through rather than skipped, because a cell that loses the
/// paragraphs inside one comes back blank and the table still looks complete.
/// A tracked deletion is the one wrapper that stays skipped: that text is text
/// the document no longer has, and reading it back would put deleted words in
/// the output.
fn cell_text_into(cell: &El, parts: &mut Vec<String>, nested: &mut u32) {
    for c in cell.elements() {
        match c.local() {
            "p" => {
                let mut s = String::new();
                text_of_element(c, &mut s);
                let s = s.trim().to_string();
                if !s.is_empty() {
                    parts.push(s);
                }
            }
            "tbl" => {
                for tr in table_rows(c) {
                    let cells: Vec<String> = tr
                        .elements()
                        .filter(|x| x.local() == "tc")
                        .map(|x| cell_text(x).0)
                        .collect();
                    if !cells.is_empty() {
                        parts.push(cells.join(" "));
                        *nested += 1;
                    }
                }
            }
            "sdt" => {
                if let Some(content) = c.child("sdtContent") {
                    cell_text_into(content, parts, nested);
                }
            }
            // Tracked deletions and the source half of a move.
            "del" | "moveFrom" => {}
            // Properties and markers carry no text.
            "tcPr" | "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd"
            | "proofErr" => {}
            // An imported part holds text this reader does not read; naming it
            // is the reporting change, not this one.
            "altChunk" => {}
            // Any other wrapper: read what it wraps.
            _ => cell_text_into(c, parts, nested),
        }
    }
}


/// The character a `w:sym` element draws: its code, read through the font it names. A font or
/// code this tree does not map comes back as the character the code names, never a default.
fn sym_char_of(c: &El) -> Option<char> {
    let code = c.attr("char")?;
    crate::symbol_fonts::sym_char(c.attr("font").unwrap_or(""), code)
}

fn text_of_element(e: &El, s: &mut String) {
    for c in e.elements() {
        match c.local() {
            "t" => s.push_str(&c.text()),
            "tab" | "ptab" => s.push('\t'),
            "br" | "cr" => s.push('\n'),
            "noBreakHyphen" => s.push('\u{2011}'),
            "sym" => {
                if let Some(ch) = sym_char_of(c) {
                    s.push(ch);
                }
            }
            "del" | "moveFrom" | "delText" | "instrText" | "delInstrText" | "Fallback" | "pPr" | "rPr" => {}
            _ => text_of_element(c, s),
        }
    }
}

fn blocks_text(e: &El) -> String {
    let mut s = String::new();
    for c in e.elements() {
        match c.local() {
            "p" => {
                text_of_element(c, &mut s);
                s.push('\n');
            }
            "tbl" => {
                for tr in table_rows(c) {
                    let cells: Vec<String> = tr
                        .elements()
                        .filter(|x| x.local() == "tc")
                        .map(|x| cell_text(x).0)
                        .collect();
                    s.push_str(&cells.join("\t"));
                    s.push('\n');
                }
            }
            _ => s.push_str(&blocks_text(c)),
        }
    }
    s
}

fn trim(inl: &mut Vec<Inline>) {
    if let Some(first) = inl.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = inl.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    inl.retain(|i| !i.text.is_empty());
}

fn push_text(out: &mut Vec<Inline>, text: &str, fmt: &Fmt) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.bold == fmt.bold
        && last.italic == fmt.italic
        && last.link == fmt.link
    {
        last.text.push_str(text);
        return;
    }
    out.push(Inline { text: text.to_string(), bold: fmt.bold, italic: fmt.italic, code: false, link: fmt.link.clone() });
}
