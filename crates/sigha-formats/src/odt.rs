use std::collections::HashMap;

use crate::images::{self, ImageBudget};
use crate::opc::{self, Package};
use crate::xml::{El, Node};
use crate::{Error, Parsed};
use sigha_base::model::{Block, Doc, Inline};

const MAX_STYLE_CHAIN: usize = 16;

const MAX_REPEAT: usize = 256;
const MAX_SPACES: usize = 256;
const MAX_LIST_DEPTH: u8 = 32;

#[derive(Default)]
struct Style {
    bold: Option<bool>,
    italic: Option<bool>,
    parent: Option<String>,
}

#[derive(Default)]
struct Styles {
    map: HashMap<String, Style>,
    
    lists: HashMap<String, Vec<bool>>,
}

impl Styles {
    fn collect(&mut self, root: &El) {
        for holder in root.elements().filter(|e| matches!(e.local(), "automatic-styles" | "styles")) {
            for s in holder.elements() {
                let Some(name) = s.attr("name") else { continue };
                match s.local() {
                    "style" => {
                        let mut st = Style { parent: s.attr("parent-style-name").map(str::to_string), ..Style::default() };
                        if let Some(tp) = s.child("text-properties") {
                            st.bold = tp.attr("font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
                            st.italic = tp.attr("font-style").map(|v| v == "italic" || v == "oblique");
                        }
                        self.map.insert(name.to_string(), st);
                    }
                    "list-style" => {
                        let mut levels: Vec<bool> = Vec::new();
                        for l in s.elements() {
                            let numbered = match l.local() {
                                "list-level-style-number" => true,
                                "list-level-style-bullet" | "list-level-style-image" => false,
                                _ => continue,
                            };
                            let level = l.attr("level").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 10);
                            if levels.len() < level {
                                levels.resize(level, false);
                            }
                            if let Some(slot) = levels.get_mut(level - 1) {
                                *slot = numbered;
                            }
                        }
                        self.lists.insert(name.to_string(), levels);
                    }
                    _ => {}
                }
            }
        }
    }

    fn font(&self, name: Option<&str>) -> (Option<bool>, Option<bool>) {
        let (mut bold, mut italic) = (None, None);
        let mut cur = name;
        for _ in 0..MAX_STYLE_CHAIN {
            let Some(st) = cur.and_then(|n| self.map.get(n)) else { break };
            bold = bold.or(st.bold);
            italic = italic.or(st.italic);
            cur = st.parent.as_deref();
        }
        (bold, italic)
    }

    fn heading_level(&self, name: Option<&str>) -> Option<u8> {
        let mut cur = name;
        for _ in 0..MAX_STYLE_CHAIN {
            let n = cur?;
            let plain = n.replace("_20_", " ").to_ascii_lowercase();
            match plain.as_str() {
                "title" => return Some(1),
                "subtitle" => return Some(2),
                _ => {}
            }
            if let Some(d) = plain.strip_prefix("heading ").and_then(|d| d.trim().parse::<u8>().ok()) {
                return Some(d.clamp(1, 6));
            }
            cur = self.map.get(n).and_then(|st| st.parent.as_deref());
        }
        None
    }

    fn numbered(&self, list_style: Option<&str>, depth: u8) -> bool {
        list_style.and_then(|n| self.lists.get(n)).and_then(|l| l.get(usize::from(depth))).copied().unwrap_or(false)
    }
}

#[derive(Clone, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    link: Option<String>,
}

struct Reader<'p, 'a> {
    pkg: &'p mut Package<'a>,
    styles: Styles,
    budget: ImageBudget,
    warnings: Vec<String>,
    notes: Vec<Vec<Inline>>,
    out: Vec<Block>,
}

pub fn read(bytes: &[u8], limits: opc::Limits, images: images::ImageLimits) -> Result<Parsed, Error> {
    let mut pkg = Package::open(bytes, limits)?;
    
    if !pkg.get("mimetype")?.is_some_and(|m| m.starts_with(b"application/vnd.oasis.opendocument.text")) {
        return Err(Error::Unsupported(crate::identify(bytes)));
    }
    let content = pkg.xml("content.xml")?.ok_or_else(|| opc::Error::Missing("content.xml".into()))?;
    let mut styles = Styles::default();
    let mut furniture = (0u32, 0u32);
    if let Some(s) = pkg.xml("styles.xml")? {
        styles.collect(&s);
        furniture = furniture_lines(&s);
    }
    styles.collect(&content);
    let title = pkg.xml("meta.xml")?.and_then(|m| m.child("meta").and_then(|x| x.child("title")).map(|t| t.text().trim().to_string())).filter(|t| !t.is_empty());
    let mut r = Reader { pkg: &mut pkg, styles, budget: ImageBudget::new(images), warnings: Vec::new(), notes: Vec::new(), out: Vec::new() };
    if let Some(text) = content.child("body").and_then(|b| b.child("text")) {
        r.blocks(text)?;
    }
    r.append_notes();
    let Reader { out, mut warnings, .. } = r;
    warnings.extend(pkg.warnings().iter().cloned());
    if furniture.0 + furniture.1 > 0 {
        warnings.push(
            crate::warn::Warning::HeaderFooterDropped { header: furniture.0, footer: furniture.1 }.text(),
        );
    }
    Ok(Parsed { doc: Doc { title, blocks: out, date1904: false }, warnings })
}

/// Lines of text in the page headers and footers the body never holds.
///
/// An odt keeps them in `styles.xml`, inside each `master-page` as `header`,
/// `footer` and their `-left` and `-first` variants. A variant that repeats the
/// same lines as another is one part said twice, so identical ones count once.
fn furniture_lines(styles: &El) -> (u32, u32) {
    fn lines(e: &El, out: &mut Vec<String>) {
        for c in e.elements() {
            if matches!(c.local(), "p" | "h") {
                let t = c.text();
                if !t.trim().is_empty() {
                    out.push(t.trim().to_string());
                }
            } else {
                lines(c, out);
            }
        }
    }
    fn walk<'a>(e: &'a El, found: &mut Vec<(bool, &'a El)>) {
        for c in e.elements() {
            match c.local() {
                "header" | "header-left" | "header-first" => found.push((true, c)),
                "footer" | "footer-left" | "footer-first" => found.push((false, c)),
                _ => walk(c, found),
            }
        }
    }
    let mut found = Vec::new();
    walk(styles, &mut found);
    let mut seen: Vec<(bool, Vec<String>)> = Vec::new();
    let mut counts = (0u32, 0u32);
    for (is_header, e) in found {
        let mut l = Vec::new();
        lines(e, &mut l);
        if l.is_empty() || seen.iter().any(|(h, x)| *h == is_header && *x == l) {
            continue;
        }
        let n = u32::try_from(l.len()).unwrap_or(u32::MAX);
        if is_header { counts.0 = counts.0.saturating_add(n) } else { counts.1 = counts.1.saturating_add(n) }
        seen.push((is_header, l));
    }
    counts
}

impl Reader<'_, '_> {
    fn warn(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if !self.warnings.contains(&m) && self.warnings.len() < 100 {
            self.warnings.push(m);
        }
    }

    fn blocks(&mut self, e: &El) -> Result<(), Error> {
        for c in e.elements() {
            match c.local() {
                "p" => {
                    let level = self.styles.heading_level(c.attr("style-name"));
                    self.paragraph(c, level)?;
                }
                "h" => {
                    let level = c.attr("outline-level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, 6);
                    self.paragraph(c, Some(level))?;
                }
                "list" => self.list(c)?,
                "table" => self.table(c),
                "frame" => {
                    let mut extras = Vec::new();
                    self.frame(c, &mut extras)?;
                    self.out.append(&mut extras);
                }
                
                "section" | "table-of-content" | "illustration-index" | "table-index" | "object-index" | "user-index" | "alphabetical-index"
                | "bibliography" | "index-body" | "index-title" => self.blocks(c)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn paragraph(&mut self, p: &El, heading: Option<u8>) -> Result<(), Error> {
        let (b, i) = self.styles.font(p.attr("style-name"));
        let fmt = Fmt { bold: b.unwrap_or(false), italic: i.unwrap_or(false), link: None };
        let mut inl = Vec::new();
        let mut extras = Vec::new();
        self.inline(p, &fmt, &mut inl, &mut extras)?;
        tidy(&mut inl);
        if !inl.is_empty() {
            match heading {
                Some(level) => {
                    for x in &mut inl {
                        x.bold = true;
                    }
                    self.out.push(Block::Heading(level, inl));
                }
                None => self.out.push(Block::Para(inl)),
            }
        }
        self.out.append(&mut extras);
        Ok(())
    }

    fn inline(&mut self, e: &El, fmt: &Fmt, out: &mut Vec<Inline>, extras: &mut Vec<Block>) -> Result<(), Error> {
        for n in &e.children {
            match n {
                Node::Text(t) => push_text(out, &collapse(t), fmt),
                Node::El(c) => match c.local() {
                    "span" => {
                        let (b, i) = self.styles.font(c.attr("style-name"));
                        let f = Fmt { bold: b.unwrap_or(fmt.bold), italic: i.unwrap_or(fmt.italic), link: fmt.link.clone() };
                        self.inline(c, &f, out, extras)?;
                    }
                    "a" => {
                        let f = Fmt { link: c.attr("href").map(str::to_string).or_else(|| fmt.link.clone()), ..fmt.clone() };
                        self.inline(c, &f, out, extras)?;
                    }
                    "s" => {
                        let n = c.attr("c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(MAX_SPACES);
                        push_text(out, &" ".repeat(n), fmt);
                    }
                    "tab" => push_text(out, "\t", fmt),
                    "line-break" => push_text(out, "\n", fmt),
                    "note" => self.note(c, fmt, out)?,
                    "frame" => self.frame(c, extras)?,
                    
                    "annotation" | "annotation-end" | "ruby-text" | "tracked-changes" | "soft-page-break" | "bookmark" | "bookmark-start" | "bookmark-end" => {}
                    _ => self.inline(c, fmt, out, extras)?,
                },
            }
        }
        Ok(())
    }

    fn note(&mut self, n: &El, fmt: &Fmt, out: &mut Vec<Inline>) -> Result<(), Error> {
        let text = match n.child("note-body") {
            Some(body) => self.flatten(body)?,
            None => String::new(),
        };
        let text = text.trim();
        if text.is_empty() {
            self.warnings.push("a note had no text; its reference was dropped".to_string());
            return Ok(());
        }
        let mark = self.notes.len() + 1;
        self.notes.push(vec![Inline::new(text)]);
        push_text(out, &format!("[{mark}]"), fmt);
        Ok(())
    }

    fn append_notes(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        self.out.push(Block::Heading(2, vec![Inline::new("Notes")]));
        let items = std::mem::take(&mut self.notes).into_iter().map(|n| (0u8, n)).collect();
        self.out.push(Block::List { ordered: true, items });
    }

    fn flatten(&mut self, e: &El) -> Result<String, Error> {
        let saved = std::mem::take(&mut self.out);
        let res = self.blocks(e);
        let inner = std::mem::replace(&mut self.out, saved);
        res?;
        let mut parts: Vec<String> = Vec::new();
        for b in &inner {
            match b {
                Block::Heading(_, i) | Block::Para(i) | Block::Quote(i) => parts.push(sigha_base::model::text_of(i)),
                Block::List { items, .. } => parts.extend(items.iter().map(|(_, i)| sigha_base::model::text_of(i))),
                Block::Table { header, rows, .. } => {
                    parts.extend(header.iter().flatten().map(|c| c.text.clone()));
                    parts.extend(rows.iter().flatten().map(|c| c.text.clone()));
                }
                Block::Code(c) => parts.push(c.clone()),
                Block::Image { alt, .. } => parts.push(alt.clone()),
                Block::Rule => {}
            }
        }
        Ok(parts.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "))
    }

    fn list(&mut self, l: &El) -> Result<(), Error> {
        let style = l.attr("style-name").map(str::to_string);
        let mut items: Vec<(u8, Vec<Inline>)> = Vec::new();
        let mut extras: Vec<Block> = Vec::new();
        self.list_items(l, style.as_deref(), 0, &mut items, &mut extras)?;
        let ordered = self.styles.numbered(style.as_deref(), 0);
        if !items.is_empty() {
            self.out.push(Block::List { ordered, items });
        }
        self.out.append(&mut extras);
        Ok(())
    }

    fn list_items(&mut self, l: &El, style: Option<&str>, depth: u8, items: &mut Vec<(u8, Vec<Inline>)>, extras: &mut Vec<Block>) -> Result<(), Error> {
        if depth >= MAX_LIST_DEPTH {
            self.warn("lists nested deeper than 32 levels were flattened");
            return Ok(());
        }
        for item in l.elements().filter(|e| matches!(e.local(), "list-item" | "list-header")) {
            for c in item.elements() {
                match c.local() {
                    "p" | "h" => {
                        let (b, i) = self.styles.font(c.attr("style-name"));
                        let fmt = Fmt { bold: b.unwrap_or(false), italic: i.unwrap_or(false), link: None };
                        let mut inl = Vec::new();
                        self.inline(c, &fmt, &mut inl, extras)?;
                        tidy(&mut inl);
                        if !inl.is_empty() {
                            items.push((depth, inl));
                        }
                    }
                    "list" => {
                        let inner = c.attr("style-name").or(style);
                        self.list_items(c, inner, depth + 1, items, extras)?;
                    }
                    "table" => {
                        let saved = std::mem::take(&mut self.out);
                        self.table(c);
                        extras.append(&mut self.out);
                        self.out = saved;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn table(&mut self, t: &El) {
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut clipped = false;
        self.table_rows(t, &mut rows, &mut clipped);
        if clipped {
            self.warn("a table repeated rows or cells past 256 with content in them; the repeats were clipped");
        }
        while rows.last().is_some_and(|r| r.iter().all(String::is_empty)) {
            rows.pop();
        }
        if rows.is_empty() {
            return;
        }
        let header = Some(rows.remove(0));
        self.out.push(Block::table(header, rows));
    }

    fn table_rows(&mut self, t: &El, rows: &mut Vec<Vec<String>>, clipped: &mut bool) {
        for c in t.elements() {
            match c.local() {
                "table-header-rows" | "table-rows" | "table-row-group" => self.table_rows(c, rows, clipped),
                "table-row" => {
                    let mut cells: Vec<String> = Vec::new();
                    for cell in c.elements().filter(|e| matches!(e.local(), "table-cell" | "covered-table-cell")) {
                        let text = if cell.local() == "table-cell" { self.flatten(cell).unwrap_or_default() } else { String::new() };
                        let rep = repeat(cell, "number-columns-repeated");
                        if rep > MAX_REPEAT && !text.is_empty() {
                            *clipped = true;
                        }
                        for _ in 0..rep.min(MAX_REPEAT) {
                            cells.push(text.clone());
                        }
                    }
                    while cells.last().is_some_and(String::is_empty) {
                        cells.pop();
                    }
                    let rep = repeat(c, "number-rows-repeated");
                    if rep > MAX_REPEAT && !cells.is_empty() {
                        *clipped = true;
                    }
                    for _ in 0..rep.min(MAX_REPEAT) {
                        rows.push(cells.clone());
                    }
                }
                _ => {}
            }
        }
    }

    fn frame(&mut self, f: &El, extras: &mut Vec<Block>) -> Result<(), Error> {
        let alt = f
            .child("title")
            .map(|t| t.text())
            .or_else(|| f.child("desc").map(|d| d.text()))
            .or_else(|| f.attr("name").map(str::to_string))
            .unwrap_or_default();
        let (w, h) = (f.attr("width").and_then(images::emu), f.attr("height").and_then(images::emu));
        for c in f.elements() {
            match c.local() {
                "image" => {
                    let Some(href) = c.attr("href") else { continue };
                    if href.contains("://") {
                        extras.push(Block::Image { alt: alt.clone(), src: href.to_string(), data: None });
                        continue;
                    }
                    let part = opc::percent_decode(&opc::resolve("", href));
                    if !self.pkg.has(&part) {
                        self.warn(format!("a picture points at {part}, which is not in the file"));
                        continue;
                    }
                    let size = self.pkg.declared_size(&part).unwrap_or(0);
                    self.budget.admit(size)?;
                    let Some(bytes) = self.pkg.get(&part)? else { continue };
                    self.budget.charge(bytes.len() as u64)?;
                    match images::image_data(bytes, w, h) {
                        Some(data) => extras.push(Block::Image { alt: alt.clone(), src: part, data: Some(data) }),
                        None => {
                            self.warn(format!("{part} is not a picture format this reader recognises; kept as a reference only"));
                            extras.push(Block::Image { alt: alt.clone(), src: part, data: None });
                        }
                    }
                }
                "text-box" => {
                    let saved = std::mem::take(&mut self.out);
                    let res = self.blocks(c);
                    extras.append(&mut self.out);
                    self.out = saved;
                    res?;
                }
                
                "plugin" | "object" | "object-ole" | "applet" | "floating-frame" => {
                    self.warn("an embedded object, video or audio was left out");
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn repeat(e: &El, attr: &str) -> usize {
    e.attr(attr).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1)
}

fn collapse(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    let mut space = false;
    for ch in t.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r') {
            if !space {
                s.push(' ');
            }
            space = true;
        } else {
            s.push(ch);
            space = false;
        }
    }
    s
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

fn tidy(inl: &mut Vec<Inline>) {
    if let Some(first) = inl.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = inl.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    inl.retain(|i| !i.text.is_empty());
}
