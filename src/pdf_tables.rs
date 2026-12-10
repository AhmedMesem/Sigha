use std::cmp::Ordering;

use crate::model::Block;
use crate::pdf_text::{self, Page, Rule, Run};
use crate::script;
use sigha_formats::xlsx::{Cell, CellKind, Direction, Merge, Sheet};

#[derive(Debug)]
pub struct Table {
    pub page: u32,
    
    pub name: String,
    pub block: Block,
    geom: Option<Geom>,
}

#[derive(Debug, Clone)]
pub struct Geom {
    
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    
    pub columns: Vec<f32>,
    
    pub row_edges: Vec<f32>,
}

impl Table {
    fn from_sheet(page: u32, name: String, sheet: Sheet, geom: Option<Geom>) -> Table {
        let mut rows: Vec<Vec<crate::model::Cell>> = sheet
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|c| crate::model::Cell {
                        text: c.text.clone(),
                        kind: cell_kind(c.kind),
                        inferred: c.inferred,
                        merge: None,
                    })
                    .collect()
            })
            .collect();
        for m in &sheet.merges {
            if let Some(cell) = rows
                .get_mut(m.first_row as usize)
                .and_then(|r| r.get_mut(m.first_col as usize))
            {
                cell.merge = Some(crate::model::Merge {
                    first_row: m.first_row,
                    first_col: m.first_col,
                    last_row: m.last_row,
                    last_col: m.last_col,
                });
            }
        }
        Table {
            page,
            name,
            block: Block::table_of(None, rows, sheet.direction == Direction::Rtl),
            geom,
        }
    }

    pub fn geometry(&self) -> Option<&Geom> {
        self.geom.as_ref()
    }

    pub fn rows(&self) -> &[Vec<crate::model::Cell>] {
        match &self.block {
            Block::Table { rows, .. } => rows,
            _ => &[],
        }
    }

    pub fn sheet(&self) -> SheetView<'_> {
        let mut merges = Vec::new();
        for row in self.rows() {
            for c in row {
                if let Some(m) = c.merge {
                    merges.push(Merge {
                        first_row: m.first_row,
                        first_col: m.first_col,
                        last_row: m.last_row,
                        last_col: m.last_col,
                    });
                }
            }
        }
        SheetView {
            name: &self.name,
            rows: self.rows(),
            merges,
            direction: if self.block.table_rtl() { Direction::Rtl } else { Direction::Ltr },
        }
    }
}

pub struct SheetView<'a> {
    pub name: &'a str,
    pub rows: &'a [Vec<crate::model::Cell>],
    pub merges: Vec<Merge>,
    pub direction: Direction,
}

fn cell_kind(k: CellKind) -> crate::model::CellKind {
    use crate::model::CellKind as M;
    match k {
        CellKind::Empty => M::Empty,
        CellKind::Number => M::Number,
        CellKind::Date => M::Date,
        CellKind::Bool => M::Bool,
        CellKind::Error | CellKind::Text => M::Text,
    }
}

#[derive(Debug)]
pub struct Tables {
    pub tables: Vec<Table>,
    pub warnings: Vec<String>,
}

pub fn read(path: &str) -> Result<Tables, String> {
    let pages = pdf_text::pages(path)?;
    if pages.is_empty() {
        return Err("the PDF has no pages".to_string());
    }
    let mut sheets: Vec<(u32, Sheet, Option<Geom>)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut pages_with_text = 0usize;
    let mut pages_with_rules = 0usize;
    for page in &pages {
        if page.runs.iter().all(|r| r.text.trim().is_empty()) {
            warnings.push(format!(
                "page {}: no text layer (a scan?); nothing was read from it",
                page.number
            ));
            continue;
        }
        pages_with_text += 1;
        if page.rules.is_empty() {
            
            let median = median_size(&page.runs);
            for block in text_blocks(page, median) {
                if let Some(sheet) = infer_block(page, block, median) {
                    warnings.push(format!(
                        "page {}: no ruled lines on the page; the table at x {:.0}..{:.0}, y {:.0}..{:.0} was read from where the text sits, and every cell in it is inferred",
                        page.number, block.2, block.3, block.1, block.0
                    ));
                    sheets.push((page.number, sheet, None));
                }
            }
            continue;
        }
        pages_with_rules += 1;
        for (sheet, geom) in tables_on_page(page, &mut warnings)? {
            sheets.push((page.number, sheet, Some(geom)));
        }
    }
    let sheets = join_pages(sheets, &mut warnings);
    if pages_with_text == 0 {
        return Err("no page has a text layer: this looks like a scan, and a table read from pixels would be a guess".to_string());
    }
    if sheets.is_empty() {
        if pages_with_rules == 0 {
            return Err("no ruled lines on any page: the tables may be drawn as whitespace, which this reader does not guess at yet".to_string());
        }
        return Err("ruled lines are there but no grid closed: refusing rather than writing a sheet that may be wrong".to_string());
    }
    Ok(Tables { tables: sheets, warnings })
}

fn join_pages(found: Vec<(u32, Sheet, Option<Geom>)>, warnings: &mut Vec<String>) -> Vec<Table> {
    let mut out: Vec<(u32, Sheet, Option<Geom>)> = Vec::new();
    for (page, mut sheet, geom) in found {
        let mut absorbed = false;
        if let Some((prev_page, prev, _)) = out.last_mut() {
            let header_matches = !prev.rows.is_empty()
                && !sheet.rows.is_empty()
                && prev.rows[0].len() == sheet.rows[0].len()
                && prev.rows[0].iter().map(|c| c.text.as_str()).eq(sheet.rows[0].iter().map(|c| c.text.as_str()));
            if *prev_page + 1 == page && header_matches {
                let dropped = sheet.rows.len() - 1;
                prev.rows.extend(std::mem::take(&mut sheet.rows).into_iter().skip(1));
                warnings.push(format!(
                    "page {page}: the table continues from page {prev_page}; its repeated header was dropped and {dropped} row(s) were joined"
                ));
                absorbed = true;
            } else if *prev_page + 1 == page && prev.rows.first().map(|r| r.len()) == sheet.rows.first().map(|r| r.len()) {
                warnings.push(format!(
                    "page {page}: a table follows one on page {prev_page} with the same column count but no repeated header, so it was kept apart"
                ));
            }
        }
        if !absorbed {
            out.push((page, sheet, geom));
        }
    }
    out.into_iter()
        .enumerate()
        .map(|(k, (page, sheet, geom))| Table::from_sheet(page, format!("Table {}", k + 1), sheet, geom))
        .collect()
}

fn cluster(mut values: Vec<f32>, tol: f32) -> Vec<f32> {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mut out: Vec<f32> = Vec::new();
    let mut group: Vec<f32> = Vec::new();
    for v in values {
        if let Some(last) = group.last()
            && v - last > tol {
                out.push(mean(&group));
                group.clear();
            }
        group.push(v);
    }
    if !group.is_empty() {
        out.push(mean(&group));
    }
    out
}

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len() as f32
}

fn covered(rules: &[Rule], horizontal: bool, at: f32, from: f32, to: f32, tol: f32) -> bool {
    let mut segs: Vec<(f32, f32)> = rules
        .iter()
        .filter(|r| r.horizontal == horizontal && (r.at - at).abs() <= tol)
        .map(|r| (r.from, r.to))
        .collect();
    segs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    let mut reach = from;
    for (a, b) in segs {
        if a > reach + tol {
            break;
        }
        if b > reach {
            reach = b;
        }
        if reach >= to - tol {
            return true;
        }
    }
    reach >= to - tol
}

struct Union {
    parent: Vec<usize>,
}

impl Union {
    fn new(n: usize) -> Union {
        Union { parent: (0..n).collect() }
    }

    fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut cur = x;
        while self.parent[cur] != cur {
            let next = self.parent[cur];
            self.parent[cur] = root;
            cur = next;
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra] = rb;
        }
    }
}

fn median_size(runs: &[Run]) -> f32 {
    let mut sizes: Vec<f32> = runs.iter().map(|r| r.size).filter(|s| *s > 0.0).collect();
    if sizes.is_empty() {
        return 10.0;
    }
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    sizes[sizes.len() / 2]
}

fn regions(rules: &[Rule], tol: f32, band_max: f32) -> Vec<(f32, f32, f32, f32)> {
    let mut hs: Vec<Rule> = rules.iter().copied().filter(|r| r.horizontal).collect();
    hs.sort_by(|a, b| {
        b.at.partial_cmp(&a.at)
            .unwrap_or(Ordering::Equal)
            .then(a.from.partial_cmp(&b.from).unwrap_or(Ordering::Equal))
    });
    
    let mut lines: Vec<(f32, f32, f32)> = Vec::new(); 
    for r in hs {
        let mut hit = false;
        for l in lines.iter_mut() {
            if (l.0 - r.at).abs() <= tol && r.from <= l.2 + tol && r.to >= l.1 - tol {
                l.1 = l.1.min(r.from);
                l.2 = l.2.max(r.to);
                hit = true;
                break;
            }
        }
        if !hit {
            lines.push((r.at, r.from, r.to));
        }
    }
    lines.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal));
    let verticals: Vec<Rule> = rules.iter().copied().filter(|r| !r.horizontal).collect();
    let mut out: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let a = lines[i];
        let mut found: Option<(usize, f32, f32)> = None;
        let mut fallback: Option<(usize, f32, f32)> = None;
        let mut j = i + 1;
        while j < lines.len() {
            let b = lines[j];
            let gap = a.0 - b.0;
            if gap <= 0.0 { j += 1; continue; }
            if gap > band_max { break; }
            let (x0, x1) = (a.1.max(b.1), a.2.min(b.2));
            let span = x1 - x0;
            let (u0, u1) = (a.1.min(b.1), a.2.max(b.2));
            let attached = verticals.iter().any(|v| {
                ((v.at - b.1).abs() <= tol || (v.at - b.2).abs() <= tol)
                    && v.from <= b.0 + tol
                    && v.to >= b.0 - tol
            });
            if attached || span >= (a.2 - a.1) * 0.9 {
                found = Some((j, u0, u1));
                break;
            }
            if fallback.is_none() && span > 0.0 && span >= (a.2 - a.1).min(b.2 - b.1) * 0.5 {
                fallback = Some((j, u0, u1));
            }
            j += 1;
        }
        let skipped = found.is_some();
        let Some((j, x0, x1)) = found.or(fallback) else { i += 1; continue; };
        let b = lines[j];
        let sided = verticals.iter().any(|v| {
            v.at >= x0 - tol && v.at <= x1 + tol && v.from <= b.0 + tol && v.to >= a.0 - tol
        });
        if !sided { i += 1; continue; }
        match out.last_mut() {
            Some(r) if (r.1 - a.0).abs() <= tol && r.3.min(x1) - r.2.max(x0) > tol => {
                // Bands that touch are one grid, and the grid is where both of them
                // are, not the union: a band can be widened by a rule it shares with
                // something else on the page (a form's frame runs along the top of
                // the first row), and a union would put the grid's edge outside its
                // own first row, which then fails to close and is dropped with the
                // text in it.
                r.1 = b.0;
                r.2 = r.2.max(x0);
                r.3 = r.3.min(x1);
            }
            _ => out.push((a.0, b.0, x0, x1)),
        }
        i = if skipped { j } else { i + 1 };
    }
    out
}

fn column_gutters(
    bands: &[(f32, f32)],
    runs: &[Run],
    left: f32,
    right: f32,
    tol: f32,
    median: f32,
) -> Vec<f32> {
    if bands.len() < 3 {
        return Vec::new();
    }
    let min_gap = (median * 0.5).max(2.0);
    let mut strips: Vec<Vec<(f32, f32)>> = Vec::new();
    for (b, t) in bands {
        let mut rs: Vec<&Run> = runs
            .iter()
            .filter(|r| {
                let cy = r.y + r.size * 0.3;
                cy >= *b - tol && cy <= *t + tol && r.end_x > left + tol && r.x < right - tol
            })
            .collect();
        rs.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal));
        let mut v: Vec<(f32, f32)> = Vec::new();
        for w in rs.windows(2) {
            let gap = w[1].x - w[0].end_x;
            if gap >= min_gap {
                v.push((w[0].end_x, w[1].x));
            }
        }
        strips.push(v);
    }
    
    let need = strips.iter().filter(|s| !s.is_empty()).count();
    if need < 3 {
        return Vec::new();
    }
    let mut out: Vec<f32> = Vec::new();
    let mut queue: Vec<(f32, f32)> = vec![(left + tol, right - tol)];
    while let Some((lo, hi)) = queue.pop() {
        if hi - lo < min_gap {
            continue;
        }
        let Some((a, b)) = best_gutter(&strips, lo, hi, need, min_gap) else {
            continue;
        };
        out.push((a + b) / 2.0);
        queue.push((lo, a));
        queue.push((b, hi));
        if out.len() > 8 {
            break;
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    out
}

fn best_gutter(strips: &[Vec<(f32, f32)>], lo: f32, hi: f32, need: usize, min_width: f32) -> Option<(f32, f32)> {
    let mut ev: Vec<(f32, i32)> = Vec::new();
    for s in strips {
        for (a, b) in s {
            let (a, b) = (a.max(lo), b.min(hi));
            if b - a > 0.0 {
                ev.push((a, 1));
                ev.push((b, -1));
            }
        }
    }
    ev.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal).then(a.1.cmp(&b.1)));
    let mut count = 0i32;
    let mut best: Option<(i32, f32, f32, f32)> = None; 
    for k in 0..ev.len().saturating_sub(1) {
        count += ev[k].1;
        let (x0, x1) = (ev[k].0, ev[k + 1].0);
        if count <= 0 || x1 <= x0 || (count as usize) < need || x1 - x0 < min_width {
            continue;
        }
        let width = x1 - x0;
        let better = match best {
            None => true,
            Some((c, w, _, _)) => count > c || (count == c && width > w),
        };
        if better {
            best = Some((count, width, x0, x1));
        }
    }
    best.map(|(_, _, a, b)| (a, b))
}

fn drop_boxes(rules: &[Rule], tol: f32, box_max: f32) -> Vec<Rule> {
    let mut drop = vec![false; rules.len()];
    let closed = |x: f32, lo: f32, hi: f32| {
        rules.iter().enumerate().any(|(_k, v)| {
            !v.horizontal && (v.at - x).abs() <= tol && v.from <= lo + tol && v.to >= hi - tol
        })
    };
    for (i, a) in rules.iter().enumerate() {
        if !a.horizontal || a.len() > box_max {
            continue;
        }
        for (j, b) in rules.iter().enumerate() {
            if j <= i || !b.horizontal || b.len() > box_max {
                continue;
            }
            let height = (a.at - b.at).abs();
            if height <= 0.0 || height > box_max {
                continue;
            }
            if (a.from - b.from).abs() > tol || (a.to - b.to).abs() > tol {
                continue;
            }
            let (lo, hi) = (a.at.min(b.at), a.at.max(b.at));
            if !closed(a.from, lo, hi) || !closed(a.to, lo, hi) {
                continue;
            }
            drop[i] = true;
            drop[j] = true;
            for (k, v) in rules.iter().enumerate() {
                if !v.horizontal
                    && ((v.at - a.from).abs() <= tol || (v.at - a.to).abs() <= tol)
                    && v.from <= lo + tol
                    && v.to >= hi - tol
                {
                    drop[k] = true;
                }
            }
        }
    }
    rules.iter().zip(drop).filter(|(_, d)| !d).map(|(r, _)| *r).collect()
}

fn join_fragments(
    found: &mut Vec<(f32, f32, Sheet, Geom)>,
    rules: &[Rule],
    tol: f32,
    page: u32,
    warnings: &mut Vec<String>,
) {
    
    found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal));
    let mut i = 0;
    while i < found.len() {
        let mut merged_any = false;
        let mut j = i + 1;
        while j < found.len() {
            let same_columns = found[i].3.columns.len() == found[j].3.columns.len()
                && found[i]
                    .3
                    .columns
                    .iter()
                    .zip(&found[j].3.columns)
                    .all(|(a, b)| (a - b).abs() <= tol);
            if !same_columns {
                j += 1;
                continue;
            }
            let gap_top = found[i].3.bottom;
            let gap_bottom = found[j].3.top;
            let neighbours = gap_bottom < gap_top;
            let continues = neighbours
                && found[i].3.columns.iter().all(|x| {
                    rules.iter().any(|r| {
                        !r.horizontal
                            && (r.at - x).abs() <= tol
                            && r.from <= gap_bottom + tol
                            && r.to >= gap_top - tol
                    })
                });
            if !continues {
                j += 1;
                continue;
            }
            let lower = found.remove(j);
            let upper = &mut found[i];
            let rows_between = ((gap_top - gap_bottom) / 12.0).round() as i32;
            upper.2.rows.extend(lower.2.rows);
            upper.3.bottom = lower.3.bottom;
            upper.3.row_edges.extend(lower.3.row_edges);
            upper.3.row_edges.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            upper.3.row_edges.dedup_by(|a, b| (*a - *b).abs() <= tol);
            warnings.push(format!(
                "page {page}: a table at x {:.0}..{:.0} continued through a gap of about {rows_between} row(s) with no horizontal rule; the vertical rules run through it, so the fragments were joined",
                upper.3.left, upper.3.right
            ));
            merged_any = true;
        }
        if !merged_any {
            i += 1;
        }
    }
    found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then(a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal)));
}

fn tables_on_page(page: &Page, warnings: &mut Vec<String>) -> Result<Vec<(Sheet, Geom)>, String> {
    let median = median_size(&page.runs);
    let tol = (median * 0.25).clamp(1.0, 3.0);
    let band_max = (median * 8.0).max(60.0);
    
    let rules: Vec<Rule> = page
        .rules
        .iter()
        .copied()
        .filter(|r| r.len() >= 4.0 && r.width <= 4.0)
        .collect();
    
    let box_max = (median * 3.0).max(24.0);
    let rules = drop_boxes(&rules, tol, box_max);
    let mut found: Vec<(f32, f32, Sheet, Geom)> = Vec::new();
    for (top, bottom, left, right) in regions(&rules, tol, band_max) {
        let inside: Vec<Rule> = rules
            .iter()
            .copied()
            .filter(|r| {
                if r.horizontal {
                    r.at >= bottom - tol && r.at <= top + tol && r.to >= left - tol && r.from <= right + tol
                } else {
                    r.at >= left - tol && r.at <= right + tol && r.to >= bottom - tol && r.from <= top + tol
                }
            })
            .collect();
        match build_sheet(&inside, (top, bottom, left, right), &page.runs, tol, median, page.number, warnings)? {
            Some((sheet, geom)) => found.push((geom.top, geom.left, sheet, geom)),
            None => {}
        }
    }
    join_fragments(&mut found, &rules, tol, page.number, warnings);
    if found.is_empty() && !rules.is_empty() {
        warnings.push(format!("page {}: rules are there but no grid closed", page.number));
    }
    
    found.sort_by(|a, b| {
        b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then(a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))
    });
    Ok(found.into_iter().map(|(_, _, s, g)| (s, g)).collect())
}

type Region = (f32, f32, f32, f32);

fn build_sheet(
    rules: &[Rule],
    region: Region,
    runs: &[Run],
    tol: f32,
    median: f32,
    page: u32,
    warnings: &mut Vec<String>,
) -> Result<Option<(Sheet, Geom)>, String> {
    let (top, bottom, left, right) = region;

    // A row edge is a rule that closes at least one column, not only one that runs
    // the whole width. A cell spanning two rows is drawn exactly as a rule that
    // stops at the spanning cell's edge, so asking for full width throws that edge
    // away: the two rows then arrive as one band and their text is stacked in a
    // single cell instead of being joined into one.
    let mut vxs: Vec<f32> = cluster(
        rules.iter().filter(|r| !r.horizontal).map(|r| r.at).collect(),
        tol,
    )
    .into_iter()
    .filter(|x| *x >= left - tol && *x <= right + tol)
    .collect();
    vxs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mut ys: Vec<f32> = cluster(
        rules.iter().filter(|r| r.horizontal).map(|r| r.at).collect(),
        tol,
    )
    .into_iter()
    .filter(|y| {
        covered(rules, true, *y, left, right, tol)
            || vxs.windows(2).any(|w| covered(rules, true, *y, w[0], w[1], tol))
    })
    .collect();
    let bands: Vec<(f32, f32)> = ys.windows(2).map(|w| (w[0], w[1])).collect();
    let mut xs: Vec<f32> = cluster(
        rules.iter().filter(|r| !r.horizontal).map(|r| r.at).collect(),
        tol,
    )
    .into_iter()
    .filter(|x| {
        x >= &(left - tol) && x <= &(right + tol) && bands.iter().any(|(b, t)| covered(rules, false, *x, *b, *t, tol))
    })
    .collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    ys.retain(|y| *y >= bottom - tol && *y <= top + tol);
    if xs.len() < 2 || ys.len() < 2 {
        return Ok(None);
    }
    
    let mut from_text: Vec<bool> = vec![false; xs.len()];
    if xs.len() == 2 {
        let bands: Vec<(f32, f32)> = ys.windows(2).map(|w| (w[0], w[1])).collect();
        let gutters = column_gutters(&bands, runs, xs[0], xs[1], tol, median);
        if !gutters.is_empty() {
            for g in &gutters {
                xs.push(*g);
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            from_text = xs.iter().map(|x| gutters.iter().any(|g| (g - x).abs() <= 0.01)).collect();
            warnings.push(format!(
                "page {page}: a table at x {:.0}..{:.0} has no column rule; its {} column boundary(ies) were read from where the text sits ({})",
                xs[0],
                xs[xs.len() - 1],
                gutters.len(),
                gutters.iter().map(|g| format!("{g:.0}")).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    let ncols = xs.len() - 1;
    let nrows = ys.len() - 1;
    
    let (l, r) = (xs[0], xs[xs.len() - 1]);
    let (b, t) = (ys[0], ys[ys.len() - 1]);
    let outline = covered(rules, true, t, l, r, tol)
        && covered(rules, true, b, l, r, tol)
        && covered(rules, false, l, b, t, tol)
        && covered(rules, false, r, b, t, tol);
    if !outline {
        warnings.push(format!(
            "page {page}: a grid at x {l:.0}..{r:.0}, y {b:.0}..{t:.0} is not closed on all four sides and was left out"
        ));
        return Ok(None);
    }
    
    if nrows * ncols < 2 {
        return Ok(None);
    }
    if nrows.saturating_mul(ncols) > 20_000 {
        return Err(format!(
            "page {page}: a grid of {nrows}x{ncols} cells is too large to be a table; refusing"
        ));
    }
    
    let row_top = |r: usize| ys[nrows - r];
    let row_bottom = |r: usize| ys[nrows - r - 1];

    let mut uf = Union::new(nrows * ncols);
    let idx = |r: usize, c: usize| r * ncols + c;
    for r in 0..nrows {
        for c in 0..ncols.saturating_sub(1) {
            let x = xs[c + 1];
            
            if from_text[c + 1] {
                continue;
            }
            
            if !covered(rules, false, x, row_bottom(r), row_top(r), tol) {
                uf.join(idx(r, c), idx(r, c + 1));
            }
        }
    }
    for r in 0..nrows.saturating_sub(1) {
        for c in 0..ncols {
            let y = row_bottom(r);
            if !covered(rules, true, y, xs[c], xs[c + 1], tol) {
                uf.join(idx(r, c), idx(r + 1, c));
            }
        }
    }

    let mut boxes: Vec<(usize, usize, usize, usize)> = Vec::new(); 
    let mut owner: Vec<usize> = vec![usize::MAX; nrows * ncols];
    for r in 0..nrows {
        for c in 0..ncols {
            if owner[idx(r, c)] != usize::MAX {
                continue;
            }
            let root = uf.find(idx(r, c));
            let mut b = (r, c, r, c);
            for (rr, cc) in (0..nrows).flat_map(|rr| (0..ncols).map(move |cc| (rr, cc))) {
                if uf.find(idx(rr, cc)) == root {
                    b.0 = b.0.min(rr);
                    b.1 = b.1.min(cc);
                    b.2 = b.2.max(rr);
                    b.3 = b.3.max(cc);
                }
            }
            boxes.push(b);
            for (rr, cc) in (0..nrows).flat_map(|rr| (0..ncols).map(move |cc| (rr, cc))) {
                if uf.find(idx(rr, cc)) == root {
                    owner[idx(rr, cc)] = boxes.len() - 1;
                }
            }
        }
    }

    let mut open: Vec<String> = Vec::new();
    for (r0, c0, r1, c1) in &boxes {
        let (x0, x1) = (xs[*c0], xs[*c1 + 1]);
        let (yb, yt) = (row_bottom(*r1), row_top(*r0));
        let sides = [
            ("top", covered(rules, true, yt, x0, x1, tol), *r0 > 0),
            ("bottom", covered(rules, true, yb, x0, x1, tol), *r1 + 1 < nrows),
            ("left", covered(rules, false, x0, yb, yt, tol) || from_text[*c0], *c0 > 0),
            ("right", covered(rules, false, x1, yb, yt, tol) || from_text[*c1 + 1], *c1 + 1 < ncols),
        ];
        for (side, drawn, interior) in sides {
            if drawn {
                continue;
            }
            if interior {
                return Err(format!(
                    "page {page}: the cell at row {} column {} has no {side} border inside the grid; it does not close, refusing",
                    r0 + 1,
                    c0 + 1
                ));
            }
            if open.len() < 5 {
                open.push(format!("row {} column {} has no {side} border", r0 + 1, c0 + 1));
            }
        }
    }
    if !open.is_empty() {
        warnings.push(format!("page {page}: an outline border is missing and was kept as drawn: {}", open.join("; ")));
    }

    let mut cell_runs: Vec<Vec<&Run>> = vec![Vec::new(); boxes.len()];
    for run in runs {
        let cy = run.y + run.size * 0.3;
        let mut best: Option<(usize, f32)> = None;
        for (k, (r0, c0, r1, c1)) in boxes.iter().enumerate() {
            let (yb, yt) = (row_bottom(*r1), row_top(*r0));
            if cy < yb - tol || cy > yt + tol {
                continue;
            }
            let (x0, x1) = (xs[*c0], xs[*c1 + 1]);
            let overlap = run.end_x.min(x1) - run.x.max(x0);
            
            if overlap <= 0.0 {
                continue;
            }
            if best.map_or(true, |(_, s)| overlap > s) {
                best = Some((k, overlap));
            }
        }
        if let Some((k, _)) = best {
            cell_runs[k].push(run);
        }
    }

    let mut rows: Vec<Vec<Cell>> = vec![vec![empty_cell(); ncols]; nrows];
    let mut merges: Vec<Merge> = Vec::new();
    let mut rtl_cells = 0usize;
    let mut text_cells = 0usize;
    for (k, (r0, c0, r1, c1)) in boxes.iter().enumerate() {
        let (text, lines) = cell_text(&mut cell_runs[k]);
        if lines > 1 {
            warnings.push(format!(
                "page {page}: a cell at row {} column {} held {lines} lines; joined with a space",
                r0 + 1,
                c0 + 1
            ));
        }
        let (kind, inferred) = classify(&text);
        if !text.is_empty() {
            text_cells += 1;
            if script::is_rtl_text(&text) {
                rtl_cells += 1;
            }
        }
        rows[*r0][*c0] = Cell { text, kind, inferred };
        if r1 > r0 || c1 > c0 {
            merges.push(Merge {
                first_row: *r0 as u32,
                first_col: *c0 as u32,
                last_row: *r1 as u32,
                last_col: *c1 as u32,
            });
        }
    }
    if text_cells == 0 {
        
        warnings.push(format!(
            "page {page}: a grid at x {left:.0}..{right:.0}, y {bottom:.0}..{top:.0} held no text and was left out"
        ));
        return Ok(None);
    }
    let direction = if rtl_cells * 2 >= text_cells { Direction::Rtl } else { Direction::Ltr };
    Ok(Some((
        Sheet { name: String::new(), hidden: false, rows, merges, direction },
        Geom { top, bottom, left, right, columns: xs.clone(), row_edges: ys.clone() },
    )))
}

fn text_blocks(page: &Page, median: f32) -> Vec<Region> {
    let _ = median;
    let mut box_: Option<Region> = None;
    for r in page.runs.iter().filter(|r| !r.text.trim().is_empty()) {
        box_ = Some(match box_ {
            None => (r.y + r.size, r.y, r.x, r.end_x),
            Some((top, bottom, left, right)) => (
                top.max(r.y + r.size),
                bottom.min(r.y),
                left.min(r.x),
                right.max(r.end_x),
            ),
        });
    }
    box_.into_iter().collect()
}

fn infer_block(page: &Page, region: Region, median: f32) -> Option<Sheet> {
    let (top, bottom, left, right) = region;
    let mut runs: Vec<&Run> = page
        .runs
        .iter()
        .filter(|r| {
            let cx = (r.x + r.end_x) / 2.0;
            let cy = r.y + r.size * 0.3;
            !r.text.trim().is_empty() && cx >= left && cx <= right && cy >= bottom && cy <= top
        })
        .collect();
    if runs.len() < 6 {
        return None;
    }
    let tol = (median * 0.5).max(2.0);
    runs.sort_by(|a, b| {
        b.y.partial_cmp(&a.y).unwrap_or(Ordering::Equal).then(a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal))
    });
    let mut lines: Vec<Vec<&Run>> = Vec::new();
    for r in runs.iter() {
        match lines.last_mut() {
            Some(line) if (line[0].y - r.y).abs() <= tol => line.push(r),
            _ => lines.push(vec![r]),
        }
    }
    if lines.len() < 3 {
        return None;
    }
    
    let width = right - left;
    let full = lines
        .iter()
        .filter(|line| {
            let w: f32 = line.iter().map(|r| r.end_x - r.x).sum();
            w > width * 0.7
        })
        .count();
    if full * 2 > lines.len() {
        return None;
    }
    let mut starts: Vec<f32> = runs.iter().map(|r| r.x).collect();
    starts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mut cols: Vec<f32> = Vec::new();
    
    for x in starts {
        match cols.last().copied() {
            Some(c) if (x - c).abs() <= median * 1.5 => {
                *cols.last_mut().unwrap() = x;
            }
            _ => cols.push(x),
        }
    }
    if cols.len() < 2 {
        return None;
    }
    let multi = lines.iter().filter(|l| l.len() >= 2).count();
    if multi * 10 < lines.len() * 7 {
        return None;
    }
    
    let mut cell_runs: Vec<Vec<&Run>> = vec![Vec::new(); cols.len() * lines.len()];
    for (ri, line) in lines.iter().enumerate() {
        for r in line.iter() {
            let ci = cols
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - r.x).abs().partial_cmp(&(b.1 - r.x).abs()).unwrap_or(Ordering::Equal))
                .map(|(i, _)| i)
                .unwrap_or(0);
            cell_runs[ri * cols.len() + ci].push(r);
        }
    }
    let grid: Vec<Vec<String>> = cell_runs
        .chunks(cols.len())
        .map(|row| {
            row.iter()
                .map(|cr| {
                    let mut v: Vec<&Run> = cr.clone();
                    cell_text(&mut v).0
                })
                .collect()
        })
        .collect();
    
    let total = grid.len() * cols.len();
    let filled = grid.iter().flatten().filter(|c| !c.is_empty()).count();
    if total == 0 || filled * 4 < total {
        return None;
    }
    let rows: Vec<Vec<Cell>> = grid
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|text| {
                    let (kind, inferred) = classify(&text);
                    Cell { text, kind, inferred }
                })
                .collect()
        })
        .collect();
    Some(Sheet { name: String::new(), hidden: false, rows, merges: Vec::new(), direction: Direction::Ltr })
}

fn empty_cell() -> Cell {
    Cell { text: String::new(), kind: CellKind::Empty, inferred: false }
}

fn cell_text(runs: &mut Vec<&Run>) -> (String, usize) {
    if runs.is_empty() {
        return (String::new(), 0);
    }
    runs.sort_by(|a, b| {
        b.y.partial_cmp(&a.y)
            .unwrap_or(Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal))
    });
    let mut lines: Vec<Vec<&Run>> = Vec::new();
    for r in runs.iter() {
        let tol = (r.size.max(6.0) * 0.5).max(2.0);
        match lines.last_mut() {
            Some(line) if (line[0].y - r.y).abs() <= tol => line.push(r),
            _ => lines.push(vec![r]),
        }
    }
    let n_lines = lines.len();
    let mut out = String::new();
    for mut items in lines {
        items.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal));
        let mut s = String::new();
        let mut prev_end: Option<f32> = None;
        let mut prev_blank = false;
        for c in items {
            if let Some(pe) = prev_end {
                let spaced = pdf_text::space_between(pe, prev_blank, c);
                if spaced && !s.ends_with(' ') && !c.text.starts_with(' ') {
                    s.push(' ');
                }
            }
            s.push_str(&c.text);
            prev_end = Some(c.end_x.max(c.x));
            prev_blank = c.blank_after;
        }
        let s = pdf_text::visual_to_logical(&s);
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&s);
    }
    (script::tidy_spaces(out.trim()), n_lines)
}

fn classify(text: &str) -> (CellKind, bool) {
    let t = text.trim();
    if t.is_empty() {
        return (CellKind::Empty, false);
    }
    if is_number(t) {
        return (CellKind::Number, true);
    }
    if is_date(t) {
        return (CellKind::Date, true);
    }
    (CellKind::Text, false)
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('\u{0660}'..='\u{0669}').contains(&c) || ('\u{06F0}'..='\u{06F9}').contains(&c)
}

fn is_number(t: &str) -> bool {
    let mut s = t.trim();
    if let Some(rest) = s.strip_suffix('%') {
        s = rest.trim_end();
    }
    if let Some(rest) = s.strip_prefix(['-', '+', '\u{2212}']) {
        s = rest;
    }
    if s.is_empty() {
        return false;
    }
    let mut digits = 0usize;
    let mut dots = 0usize;
    let mut last_was_sep = true; 
    for c in s.chars() {
        if is_digit(c) {
            digits += 1;
            last_was_sep = false;
        } else if c == '.' || c == '\u{066B}' {
            dots += 1;
            if dots > 1 {
                return false;
            }
            last_was_sep = true;
        } else if c == ',' || c == '\u{066C}' || c == '\u{00A0}' {
            if last_was_sep {
                return false;
            }
            last_was_sep = true;
        } else {
            return false;
        }
    }
    digits > 0 && !last_was_sep
}

fn is_date(t: &str) -> bool {
    let (date_part, time_part) = match t.split_once(' ') {
        Some((d, rest)) => (d, Some(rest.trim())),
        None => (t, None),
    };
    let sep = match date_part.chars().find(|c| *c == '/' || *c == '-' || *c == '.') {
        Some(s) => s,
        None => return false,
    };
    let parts: Vec<&str> = date_part.split(sep).collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(is_digit)) {
        return false;
    }
    let Some(nums) = parts.iter().map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<u32>>>() else {
        return false;
    };
    
    let year = parts.iter().position(|p| p.len() == 4).or_else(|| nums.iter().position(|n| *n > 31));
    let Some(y) = year else { return false };
    let rest: Vec<u32> = nums.iter().enumerate().filter(|(i, _)| *i != y).map(|(_, n)| *n).collect();
    if rest.len() != 2 || rest.iter().any(|n| *n == 0 || *n > 31) {
        return false;
    }
    match time_part {
        None => true,
        Some(time) => {
            let tparts: Vec<&str> = time.split(':').collect();
            if tparts.len() < 2 || tparts.len() > 3 {
                return false;
            }
            tparts.iter().all(|p| !p.is_empty() && p.chars().all(is_digit) && p.len() <= 2)
        }
    }
}
