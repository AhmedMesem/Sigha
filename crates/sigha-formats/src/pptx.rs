use crate::images::{self, ImageBudget};
use crate::opc::{self, Package, Rels};
use crate::xml::El;
use crate::{Error, Parsed};
use sigha_base::model::{Block, Cell, Doc, Inline, Merge, plain};
use std::collections::BTreeMap;

pub const MAX_LEVEL: u8 = 8;

type ListBuf = (bool, Vec<(u8, Vec<Inline>)>);

#[derive(Clone, Debug, Default)]
pub struct Slide {
    
    pub number: usize,
    pub part: String,
    
    pub title: Option<String>,
    
    pub blocks: Vec<Block>,
    
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Deck {
    pub slides: Vec<Slide>,
    pub warnings: Vec<String>,
}

pub fn read(bytes: &[u8], limits: opc::Limits, image_limits: images::ImageLimits) -> Result<Deck, Error> {
    let mut pkg = Package::open(bytes, limits)?;
    let mut warnings: Vec<String> = pkg.warnings().to_vec();
    let mut budget = ImageBudget::new(image_limits);

    let pres_part = pkg.main_part()?.unwrap_or_else(|| "ppt/presentation.xml".to_string());
    let pres = pkg.xml(&pres_part)?.ok_or_else(|| Error::Package(opc::Error::Missing(pres_part.clone())))?;
    let pres_rels = pkg.rels(&pres_part)?;

    let mut parts: Vec<String> = Vec::new();
    for id in pres.child("sldIdLst").map(|e| e.elements()).into_iter().flatten().filter(|e| e.local() == "sldId") {
        match id.attr_prefixed("id").and_then(|rid| pres_rels.by_id(rid)).map(|r| r.target.clone()) {
            Some(part) => parts.push(part),
            None => warnings.push("a slide in the deck points at no part; left out".to_string()),
        }
    }
    if parts.is_empty() {
        
        let mut names: Vec<String> = pkg
            .names()
            .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
            .map(|n| n.to_string())
            .collect();
        names.sort_by(|a, b| by_file_number(a, b));
        if names.is_empty() {
            return Err(Error::Package(opc::Error::Missing("slides".into())));
        }
        warnings.push("the deck lists no slides; read them in file order".to_string());
        parts = names;
    }
    let mut unlisted: Vec<String> = pkg
        .names()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml") && !parts.iter().any(|p| p == n))
        .map(|n| n.to_string())
        .collect();
    unlisted.sort_by(|a, b| by_file_number(a, b));
    for part in unlisted {
        warnings.push(format!("{part} is in the file but the deck's slide list does not name it; left out"));
    }

    let mut slides: Vec<Slide> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let Some(xml) = pkg.xml(part)? else {
            warnings.push(format!("slide {}: {part} is missing, left out", i + 1));
            continue;
        };
        let rels = pkg.rels(part)?;
        let style = list_style(&mut pkg, &rels)?;
        let mut slide = Slide { number: i + 1, part: part.clone(), ..Slide::default() };
        if let Some(tree) = xml.child("cSld").and_then(|c| c.child("spTree")) {
            shapes(tree, &mut slide, &mut pkg, &rels, &style, &mut budget, &mut warnings)?;
        }
        slide.notes = notes(&mut pkg, &rels, slide.number, &mut warnings)?;
        slides.push(slide);
    }
    Ok(Deck { slides, warnings })
}

/// The number a slide part's name carries, when it carries one: `slide12.xml`
/// is 12. A name that carries no number is `None` and not zero, because zero is
/// not a number a slide has: it sorted an unnamed part in front of slide 1, so a
/// deck whose slide list is missing read its odd parts first.
///
/// no-claim: it reads the digits out of a part name the package listed. The
/// number is an order, not a bound on anything, and a name that is not
/// `slide<n>.xml` is `None` rather than a guess at one.
fn file_slide_number(name: &str) -> Option<u32> {
    let file = name.rsplit('/').next().unwrap_or("");
    file.strip_prefix("slide")?.strip_suffix(".xml")?.parse().ok()
}

/// The order a deck's parts are read in when the deck names no order: by the
/// number in the name, and every part whose name carries no number after all of
/// them, by name so two runs over one file agree.
///
/// no-claim: it is a sort order over part names the package listed, and the two
/// names it compares are the whole of what it reads.
fn by_file_number(a: &String, b: &String) -> std::cmp::Ordering {
    match (file_slide_number(a), file_slide_number(b)) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.cmp(b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct ListStyle {
    
    levels: [Option<bool>; 9],
}

fn list_style(pkg: &mut Package, rels: &Rels) -> Result<ListStyle, Error> {
    let mut style = ListStyle::default();
    let Some(layout) = rels.first("slideLayout").map(|r| r.target.clone()) else {
        return Ok(style);
    };
    let layout_rels = pkg.rels(&layout)?;
    let Some(master) = layout_rels.first("slideMaster").map(|r| r.target.clone()) else {
        return Ok(style);
    };
    let Some(xml) = pkg.xml(&master)? else {
        return Ok(style);
    };
    let Some(body) = xml.child("txStyles").and_then(|t| t.child("bodyStyle")) else {
        return Ok(style);
    };
    for lvl in body.elements() {
        let name = lvl.local();
        let Some(n) = name.strip_prefix("lvl").and_then(|r| r.strip_suffix("pPr")).and_then(|d| d.parse::<usize>().ok()) else {
            continue;
        };
        let Some(slot) = n.checked_sub(1).and_then(|i| style.levels.get_mut(i)) else {
            continue;
        };
        *slot = if lvl.child("buAutoNum").is_some() {
            Some(true)
        } else if lvl.child("buChar").is_some() {
            Some(false)
        } else {
            None
        };
    }
    Ok(style)
}

fn shapes(
    tree: &El,
    slide: &mut Slide,
    pkg: &mut Package,
    rels: &Rels,
    style: &ListStyle,
    budget: &mut ImageBudget,
    warnings: &mut Vec<String>,
) -> Result<(), Error> {
    let mut list: Option<ListBuf> = None;
    // What the slide held and this reader has nowhere to put, counted by kind so
    // a slide of twenty connectors says one sentence rather than twenty.
    let mut dropped: Vec<(String, usize)> = Vec::new();
    let mut connectors: usize = 0;
    let mut salvaged = Salvaged::default();
    for shape in tree.elements() {
        match shape.local() {
            "sp" => {
                let ph = placeholder(shape);
                if matches!(ph.as_deref(), Some("sldNum" | "ftr" | "dt")) {
                    continue;
                }
                let title = matches!(ph.as_deref(), Some("title" | "ctrTitle"));
                
                let inherit = matches!(ph.as_deref(), None | Some("body" | "obj"));
                let Some(body) = shape.child("txBody") else {
                    continue;
                };
                let mut paragraphs: Vec<(Option<bool>, u8, Vec<Inline>)> = Vec::new();
                for p in body.elements().filter(|e| e.local() == "p") {
                    let inlines = runs(p, rels, &mut salvaged);
                    if inlines.iter().all(|i| i.text.trim().is_empty()) {
                        continue;
                    }
                    let (bullet, level) = paragraph_shape(p, style, inherit);
                    paragraphs.push((bullet, level, inlines));
                }
                for (bullet, level, inlines) in paragraphs {
                    if title {
                        flush(&mut list, &mut slide.blocks);
                        let text: String = inlines.iter().map(|i| i.text.as_str()).collect();
                        slide.blocks.push(Block::Heading(3, plain(text.trim())));
                        if slide.title.is_none() {
                            slide.title = Some(text.trim().to_string());
                        }
                    } else if let Some(ordered) = bullet {
                        match list.as_mut() {
                            
                            Some((kind, items)) if *kind == ordered => items.push((level, inlines)),
                            _ => {
                                flush(&mut list, &mut slide.blocks);
                                list = Some((ordered, vec![(level, inlines)]));
                            }
                        }
                    } else {
                        flush(&mut list, &mut slide.blocks);
                        slide.blocks.push(Block::Para(inlines));
                    }
                }
                flush(&mut list, &mut slide.blocks);
            }
            "pic" => {
                flush(&mut list, &mut slide.blocks);
                if let Some(block) = picture(shape, pkg, rels, budget, warnings)? {
                    slide.blocks.push(block);
                }
            }
            "graphicFrame" => {
                flush(&mut list, &mut slide.blocks);
                if let Some(tbl) = shape.child("graphic").and_then(|g| g.child("graphicData")).and_then(|g| g.child("tbl")) {
                    slide.blocks.push(Block::table_of(None, table_rows(tbl, rels, &mut salvaged), false));
                } else {
                    warnings.push(format!("slide {}: a chart or diagram was dropped", slide.number));
                }
            }
            "grpSp" => {
                flush(&mut list, &mut slide.blocks);
                shapes(shape, slide, pkg, rels, style, budget, warnings)?;
            }
            "cxnSp" => {
                // A connector is a line the slide draws, and the model has no
                // line to hold: the shapes it joins are there, the arrow between
                // them is not, and a diagram that lost its arrows reads as
                // scattered boxes unless the slide says so.
                flush(&mut list, &mut slide.blocks);
                connectors += 1;
            }
            "AlternateContent" => {
                // A shape written twice: once for a reader that knows the newer
                // drawing, once for one that does not. The first choice is the
                // newer one and it is DrawingML inside, so it is read, and the
                // fallback is not, because reading both would say everything
                // twice.
                flush(&mut list, &mut slide.blocks);
                if let Some(choice) = shape.child("Choice") {
                    shapes(choice, slide, pkg, rels, style, budget, warnings)?;
                }
            }
            // The group's own properties and the slide's extension list are not
            // shapes and hold no shape: nothing is lost by passing them.
            "nvGrpSpPr" | "grpSpPr" | "extLst" => {}
            other => {
                // A shape this reader has no rule for may hold anything, and
                // dropping it without a word is how a slide comes back with a
                // gap nobody can name. Said out loud, by name.
                flush(&mut list, &mut slide.blocks);
                count_drop(&mut dropped, other);
            }
        }
    }
    flush(&mut list, &mut slide.blocks);
    let label = format!("slide {}", slide.number);
    note_drops(&dropped, connectors, &label, warnings);
    salvage_warnings(&salvaged, &label, warnings);
    Ok(())
}

/// What a paragraph held that a run is not.
///
/// A paragraph is a sequence of children: a run, a field, a break, and, since
/// PowerPoint 2010, an equation, which is a tree of parts whose leaves are the
/// characters it is drawn from. Anything else is a shape this reader has no rule
/// for whose text is still on the slide. Counted per slide, so a deck of
/// equations says one sentence rather than one per equation.
#[derive(Default)]
struct Salvaged {
    equations: usize,
    other: usize,
}

/// Adds one to the count for an element name the walk skipped.
///
/// no-claim: it counts names the walk already decided to skip. Nothing in it
/// reads a byte of the file or decides anything about it.
fn count_drop(dropped: &mut Vec<(String, usize)>, name: &str) {
    match dropped.iter_mut().find(|(n, _)| n == name) {
        Some((_, count)) => *count += 1,
        None => dropped.push((name.to_string(), 1)),
    }
}

/// The sentences a slide owes a reader for what was on it and is not in the
/// document: a connector, a shape this reader has no rule for.
///
/// no-claim: it writes a sentence about counts the walk over one slide made; the
/// walk is what decides and this only says so.
fn note_drops(
    dropped: &[(String, usize)],
    connectors: usize,
    label: &str,
    warnings: &mut Vec<String>,
) {
    match connectors {
        1 => warnings.push(format!("{label}: a connector was dropped")),
        n if n > 1 => warnings.push(format!("{label}: {n} connectors were dropped")),
        _ => {}
    }
    let total: usize = dropped.iter().map(|(_, n)| *n).sum();
    if total == 0 {
        return;
    }
    let names: Vec<String> = dropped
        .iter()
        .map(|(name, n)| if *n == 1 { name.clone() } else { format!("{name} x{n}") })
        .collect();
    let names = names.join(", ");
    if total == 1 {
        warnings.push(format!("{label}: a shape the reader has no rule for was dropped ({names})"));
    } else {
        warnings.push(format!(
            "{label}: {total} shapes the reader has no rule for were dropped ({names})"
        ));
    }
}

/// The sentences a slide owes a reader for text that was kept in a plainer form
/// than the file states it in: an equation as its characters, an element this
/// reader has no rule for as its text.
///
/// no-claim: it writes a sentence about counts the paragraph walk made; it reads
/// no bytes of its own.
fn salvage_warnings(salvaged: &Salvaged, label: &str, warnings: &mut Vec<String>) {
    match salvaged.equations {
        1 => warnings.push(format!(
            "{label}: an equation came through as its characters, not as an equation"
        )),
        n if n > 1 => warnings.push(format!(
            "{label}: {n} equations came through as their characters, not as equations"
        )),
        _ => {}
    }
    match salvaged.other {
        1 => warnings.push(format!(
            "{label}: text in an element the reader has no rule for was kept as plain text"
        )),
        n if n > 1 => warnings.push(format!(
            "{label}: text in {n} elements the reader has no rule for was kept as plain text"
        )),
        _ => {}
    }
}

fn flush(list: &mut Option<ListBuf>, out: &mut Vec<Block>) {
    if let Some((ordered, items)) = list.take()
        && !items.is_empty()
    {
        out.push(Block::List { ordered, items });
    }
}

fn placeholder(shape: &El) -> Option<String> {
    shape
        .child("nvSpPr")
        .and_then(|n| n.child("nvPr"))
        .and_then(|n| n.child("ph"))
        .and_then(|ph| ph.attr("type"))
        .map(|t| t.to_string())
}

fn paragraph_shape(p: &El, style: &ListStyle, inherit: bool) -> (Option<bool>, u8) {
    let pr = p.child("pPr");
    let level = pr
        .and_then(|pr| pr.attr("lvl"))
        .and_then(|l| l.trim().parse::<u8>().ok())
        .unwrap_or(0)
        .min(MAX_LEVEL);
    
    let kind = pr.map_or(Bullet::Inherit, |pr| {
        if pr.child("buAutoNum").is_some() {
            Bullet::Ordered
        } else if pr.child("buChar").is_some() {
            Bullet::Char
        } else if pr.child("buNone").is_some() {
            Bullet::Plain
        } else {
            Bullet::Inherit
        }
    });
    let bullet = match kind {
        Bullet::Ordered => Some(true),
        Bullet::Char => Some(false),
        Bullet::Plain => None,
        
        Bullet::Inherit if inherit => style.levels.get(usize::from(level)).copied().flatten(),
        Bullet::Inherit => None,
    };
    (bullet, level)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bullet {
    
    Inherit,
    
    Plain,
    Char,
    Ordered,
}

fn runs(p: &El, rels: &Rels, salvaged: &mut Salvaged) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for c in p.elements() {
        match c.local() {
            "r" => {
                let text = c.child("t").map(|t| t.text()).unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                let mut inline = Inline::new(text);
                if let Some(rpr) = c.child("rPr") {
                    inline.bold = rpr.attr("b").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                    inline.italic = rpr.attr("i").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                    inline.link = rpr
                        .child("hlinkClick")
                        .and_then(|h| h.attr_prefixed("id"))
                        .and_then(|id| rels.by_id(id))
                        .map(|r| r.target.clone());
                }
                out.push(inline);
            }
            "fld" => {
                let text = c.child("t").map(|t| t.text()).unwrap_or_default();
                if !text.is_empty() {
                    out.push(Inline::new(text));
                }
            }
            "br" => out.push(Inline::new("\n")),
            // The paragraph's own properties and the run properties that follow
            // the last run hold no text: there is nothing to lose.
            "pPr" | "endParaRPr" => {}
            "m" | "oMath" | "oMathPara" => {
                // An equation: a tree of parts whose leaves are the characters
                // it is drawn from. Those characters are what a document model
                // without equations can keep, so they are kept, and the slide
                // says they came through as characters.
                let text = c.text();
                if !text.trim().is_empty() {
                    salvaged.equations += 1;
                    out.push(Inline::new(text));
                }
            }
            _ => {
                // Any other child a paragraph may hold: its text is still the
                // text the slide shows, so it is kept rather than dropped, and
                // the slide says it was read as plain text.
                let text = c.text();
                if !text.trim().is_empty() {
                    salvaged.other += 1;
                    out.push(Inline::new(text));
                }
            }
        }
    }
    out
}

/// Where a vertical merge started: the row it starts in and the cell in it. A
/// cell below that continues it points here, so the rectangle it belongs to
/// reaches down instead of the cell looking like one of its own.
#[derive(Clone, Copy)]
struct Vertical {
    index: usize,
    cell: usize,
}

/// How many columns or rows a merged cell covers, as the cell states it.
///
/// no-claim: it reads a count the file states on a cell and treats a count it
/// cannot read as one, which is the same cell an unmerged table has.
fn covers(cell: &El, attr: &str) -> u32 {
    cell.attr(attr).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(1).max(1)
}

/// The cells of a table, with the rectangle a merged cell covers.
///
/// A `.pptx` states a merged cell the way Word does: the anchor carries
/// `gridSpan` and `rowSpan`, and the cells it covers are either absent, which is
/// what PowerPoint's own writer leaves out, or present and marked `hMerge` and
/// `vMerge`. Either way the rectangle belongs on the anchor and the cells after
/// it move back to the column they are really in. Read without it, a row loses a
/// column for every merge, so every value after a merged cell sits under the
/// heading of the one before it.
fn table_rows(tbl: &El, rels: &Rels, salvaged: &mut Salvaged) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    // For each column, the rectangle a vertical merge started in.
    let mut vertical: BTreeMap<u32, Vertical> = BTreeMap::new();
    let mut row: u32 = 0;
    for tr in tbl.elements().filter(|e| e.local() == "tr") {
        let mut cells: Vec<Cell> = Vec::new();
        // Rectangles this row stretches, applied once the row is in place: (row
        // index, cell index, last row).
        let mut extends: Vec<(usize, usize, u32)> = Vec::new();
        let mut col: u32 = 0;
        // Columns of this row the cell before already covers. A merged cell is
        // written twice: the anchor states `gridSpan`/`rowSpan`, and the cells
        // it covers stay in the row marked `hMerge`/`vMerge`. Counting both
        // would widen the table by a column per merge, so the marked cell is
        // consumed here instead.
        let mut covered: u32 = 0;
        for tc in tr.elements().filter(|e| e.local() == "tc") {
            let across = tc.attr("hMerge").is_some_and(|v| v == "1");
            let down = tc.attr("vMerge").is_some_and(|v| v == "1");
            let span = covers(tc, "gridSpan");
            if (across || down) && covered > 0 {
                covered -= 1;
                continue;
            }
            if across || down {
                // A cell that continues a merge instead of starting one. It
                // still holds a column of this row, so the row keeps it, empty,
                // and the rectangle it belongs to is stretched over it.
                if down {
                    if let Some(above) = vertical.get(&col).copied() {
                        extends.push((above.index, above.cell, row));
                    }
                } else if let Some(prev) = cells.last_mut() {
                    // The older statement of the same merge: no span on the
                    // anchor, and one cell per column the rectangle covers.
                    let first_col = prev.merge.map_or(col.saturating_sub(1), |m| m.first_col);
                    let merge = prev.merge.get_or_insert(Merge {
                        first_row: row,
                        first_col,
                        last_row: row,
                        last_col: col,
                    });
                    merge.last_col = merge.last_col.max(col);
                }
                for _ in 0..span {
                    cells.push(Cell::default());
                }
                col += span;
                continue;
            }
            let tall = covers(tc, "rowSpan");
            let mut text = String::new();
            if let Some(body) = tc.child("txBody") {
                for p in body.elements().filter(|e| e.local() == "p") {
                    let line: String = runs(p, rels, salvaged).iter().map(|i| i.text.clone()).collect();
                    let line = line.trim();
                    if !line.is_empty() {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(line);
                    }
                }
            }
            let mut cell = Cell::text(text);
            if span > 1 || tall > 1 {
                cell.merge = Some(Merge {
                    first_row: row,
                    first_col: col,
                    last_row: row + tall - 1,
                    last_col: col + span - 1,
                });
            }
            let anchor = Vertical { index: rows.len(), cell: cells.len() };
            cells.push(cell);
            // One cell per column the merge covers, so the row keeps the width
            // of the table and every value after the merge stays under its own
            // heading once the rectangle is flattened.
            for _ in 1..span {
                cells.push(Cell::default());
            }
            for c in col..col + span {
                vertical.insert(c, anchor);
            }
            covered = span - 1;
            col += span;
        }
        rows.push(cells);
        for (index, cell_index, last_row) in extends {
            if let Some(cell) = rows.get_mut(index).and_then(|r| r.get_mut(cell_index))
                && let Some(merge) = cell.merge.as_mut()
            {
                merge.last_row = last_row;
            }
        }
        row += 1;
    }
    rows
}

fn picture(shape: &El, pkg: &mut Package, rels: &Rels, budget: &mut ImageBudget, warnings: &mut Vec<String>) -> Result<Option<Block>, Error> {
    let alt = shape.child("nvPicPr").and_then(|n| n.child("cNvPr")).and_then(|c| c.attr("descr")).unwrap_or("").to_string();
    let embed = shape.child("blipFill").and_then(|b| b.child("blip")).and_then(|b| b.attr_prefixed("embed"));
    let Some(part) = embed.and_then(|id| rels.by_id(id)).map(|r| r.target.clone()) else {
        warnings.push("a picture on a slide has no file behind it and was dropped".to_string());
        return Ok(None);
    };
    let extent = shape.child("spPr").and_then(|s| s.child("xfrm")).and_then(|x| x.child("ext"));
    let width = extent.and_then(|e| e.attr("cx")).and_then(|v| v.trim().parse::<u64>().ok());
    let height = extent.and_then(|e| e.attr("cy")).and_then(|v| v.trim().parse::<u64>().ok());
    let Some(declared) = pkg.declared_size(&part) else {
        warnings.push(format!("a picture is missing from the slide: {part}"));
        return Ok(None);
    };
    budget.admit(declared)?;
    let Some(bytes) = pkg.get(&part)? else {
        warnings.push(format!("a picture is missing from the slide: {part}"));
        return Ok(None);
    };
    if images::media_type(&bytes).is_none() {
        warnings.push(format!("a file named as a picture is not one and was dropped: {part}"));
        return Ok(None);
    }
    budget.charge(bytes.len() as u64)?;
    Ok(Some(Block::Image { alt, src: part, data: images::image_data(bytes, width, height) }))
}

fn notes(pkg: &mut Package, rels: &Rels, number: usize, warnings: &mut Vec<String>) -> Result<Vec<String>, Error> {
    let Some(part) = rels.first("notesSlide").map(|r| r.target.clone()) else {
        return Ok(Vec::new());
    };
    let Some(xml) = pkg.xml(&part)? else {
        warnings.push(format!("a notes page is missing: {part}"));
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut salvaged = Salvaged::default();
    let Some(tree) = xml.child("cSld").and_then(|c| c.child("spTree")) else {
        return Ok(out);
    };
    for shape in tree.elements().filter(|e| e.local() == "sp") {
        if placeholder(shape).as_deref() == Some("sldNum") {
            continue;
        }
        let Some(body) = shape.child("txBody") else {
            continue;
        };
        for p in body.elements().filter(|e| e.local() == "p") {
            let line: String = runs(p, rels, &mut salvaged).iter().map(|i| i.text.clone()).collect();
            let line = line.trim();
            if !line.is_empty() {
                out.push(line.to_string());
            }
        }
    }
    let label = format!("slide {number} notes");
    salvage_warnings(&salvaged, &label, warnings);
    Ok(out)
}

pub fn read_doc(bytes: &[u8], limits: opc::Limits, image_limits: images::ImageLimits) -> Result<Parsed, Error> {
    let deck = read(bytes, limits, image_limits)?;
    let mut doc = Doc::new();
    let mut warnings = deck.warnings.clone();
    let mut noted: Vec<(usize, Vec<String>)> = Vec::new();
    for slide in &deck.slides {
        doc.push(Block::Heading(2, plain(&format!("Slide {}", slide.number))));
        doc.blocks.extend(slide.blocks.iter().cloned());
        if !slide.notes.is_empty() {
            noted.push((slide.number, slide.notes.clone()));
        }
    }
    if !noted.is_empty() {
        doc.push(Block::Heading(2, plain("Notes")));
        for (number, lines) in noted {
            doc.push_para(format!("Slide {number}: {}", lines.join(" ")));
        }
    }
    if deck.slides.iter().all(|s| s.blocks.is_empty()) {
        warnings.push("the slides carry no text or pictures".to_string());
    }
    Ok(Parsed { doc, warnings })
}

/// A deck written as bytes in the test, because the reader had no fixture and
/// no committed .pptx anywhere in the tree.
#[allow(clippy::expect_used, clippy::indexing_slicing)]
#[cfg(test)]
mod pptx_fixture {
    






}
