use std::collections::HashMap;

use crate::html::{self, Node};
use crate::images::{self, ImageBudget};
use crate::opc::{self, Package};
use crate::{Error, Parsed};
use sigha_base::model::{Block, Doc, Inline};

const EMU_PER_PX: u64 = 9_525;

#[derive(Clone, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    code: bool,
    link: Option<String>,
}

struct Reader<'p, 'a> {
    pkg: &'p mut Package<'a>,
    budget: ImageBudget,
    warnings: Vec<String>,
    
    manifest: HashMap<String, String>,
    
    base: String,
    out: Vec<Block>,
}

pub fn read(bytes: &[u8], limits: opc::Limits, images: images::ImageLimits) -> Result<Parsed, Error> {
    let mut pkg = Package::open(bytes, limits)?;
    if !pkg.get("mimetype")?.is_some_and(|m| m.starts_with(b"application/epub+zip")) {
        return Err(Error::Unsupported(crate::identify(bytes)));
    }
    let container = pkg.xml("META-INF/container.xml")?.ok_or_else(|| opc::Error::Missing("META-INF/container.xml".into()))?;
    let opf_path = container
        .child("rootfiles")
        .and_then(|r| r.elements().find(|e| e.local() == "rootfile"))
        .and_then(|e| e.attr("full-path"))
        .map(|p| opc::clean(&opc::percent_decode(p)))
        .filter(|p| !p.is_empty())
        .ok_or_else(|| opc::Error::Missing("a rootfile in META-INF/container.xml".into()))?;
    let opf = pkg.xml(&opf_path)?.ok_or_else(|| opc::Error::Missing(opf_path.clone()))?;

    let title = opf
        .child("metadata")
        .and_then(|m| m.elements().find(|e| e.local() == "title"))
        .map(|t| t.text().trim().to_string())
        .filter(|t| !t.is_empty());

    let (opf_dir, _) = opc::split_dir(&opf_path);
    let mut manifest: HashMap<String, String> = HashMap::new();
    if let Some(m) = opf.child("manifest") {
        for item in m.elements().filter(|e| e.local() == "item") {
            let (Some(href), Some(media)) = (item.attr("href"), item.attr("media-type")) else { continue };
            let path = opc::resolve(opf_dir, &opc::percent_decode(href));
            manifest.insert(path, media.to_string());
        }
    }
    
    let mut spine: Vec<String> = Vec::new();
    let mut unlisted: Vec<String> = Vec::new();
    if let Some(s) = opf.child("spine") {
        for itemref in s.elements().filter(|e| e.local() == "itemref") {
            if itemref.attr("linear") == Some("no") {
                continue;
            }
            let Some(idref) = itemref.attr("idref") else { continue };
            let found = opf.child("manifest").and_then(|m| {
                m.elements().filter(|e| e.local() == "item").find(|e| e.attr("id") == Some(idref))
            });
            let Some(href) = found.and_then(|e| e.attr("href")) else {
                unlisted.push(idref.to_string());
                continue;
            };
            spine.push(opc::resolve(opf_dir, &opc::percent_decode(href)));
        }
    }

    let mut r = Reader { pkg: &mut pkg, budget: ImageBudget::new(images), warnings: Vec::new(), manifest, base: String::new(), out: Vec::new() };
    if spine.is_empty() {
        r.warn("the book's spine lists no documents; nothing was read");
    }
    for id in unlisted {
        r.warn(format!("the spine names an item the manifest does not have: {id}"));
    }
    for part in spine {
        let Some(bytes) = r.pkg.get(&part)? else {
            r.warn(format!("a document in the spine is missing from the book: {part}"));
            continue;
        };
        r.base = opc::split_dir(&part).0.to_string();
        let doc = match html::parse(&bytes, html::Limits::DEFAULT) {
            Ok(d) => d,
            Err(html::Error::TooLarge(_) | html::Error::TooDeep(_) | html::Error::TooManyNodes) => {
                r.warn(format!("a document is past the HTML limits and was skipped: {part}"));
                continue;
            }
        };
        let body = find_body(&doc).unwrap_or(&doc);
        r.blocks(body)?;
    }
    let Reader { out, mut warnings, .. } = r;
    warnings.extend(pkg.warnings().iter().cloned());
    Ok(Parsed { doc: Doc { title, blocks: out, date1904: false }, warnings })
}

fn find_body(e: &html::El) -> Option<&html::El> {
    if e.name == "body" {
        return Some(e);
    }
    e.elements().find_map(find_body)
}

impl Reader<'_, '_> {
    fn warn(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if !self.warnings.contains(&m) && self.warnings.len() < 100 {
            self.warnings.push(m);
        }
    }

    fn blocks(&mut self, e: &html::El) -> Result<(), Error> {
        for c in &e.children {
            let el = match c {
                Node::Text(t) => {
                    let t = t.trim();
                    if !t.is_empty() {
                        self.out.push(Block::Para(vec![Inline::new(t)]));
                    }
                    continue;
                }
                Node::El(el) => el,
            };
            match el.name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let level = el.name.as_bytes().get(1).map(|d| d - b'0').unwrap_or(1).clamp(1, 6);
                    let mut inl = Vec::new();
                    let mut after = Vec::new();
                    self.inlines(el, &Fmt::default(), &mut inl, &mut after)?;
                    tidy(&mut inl);
                    if !inl.is_empty() {
                        self.out.push(Block::Heading(level, inl));
                    }
                    self.out.extend(after);
                }
                "p" | "address" | "dt" | "dd" | "figcaption" | "center" | "caption" => {
                    let mut inl = Vec::new();
                    let mut after = Vec::new();
                    self.inlines(el, &Fmt::default(), &mut inl, &mut after)?;
                    tidy(&mut inl);
                    if !inl.is_empty() {
                        self.out.push(Block::Para(inl));
                    }
                    self.out.extend(after);
                }
                "blockquote" => self.quote(el)?,
                "ul" | "ol" => self.list(el)?,
                "table" => self.table(el)?,
                "pre" => {
                    let text = el.text();
                    let text = text.trim_matches('\n').to_string();
                    if !text.trim().is_empty() {
                        self.out.push(Block::Code(text));
                    }
                }
                "img" => {
                    if let Some(b) = self.picture(el)? {
                        self.out.push(b);
                    }
                }
                "hr" => self.out.push(Block::Rule),
                "script" | "style" | "head" | "title" | "template" | "noscript" => {}
                
                "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "body" | "html"
                | "figure" | "details" | "summary" | "dl" | "form" | "fieldset" => self.blocks(el)?,
                _ => {
                    
                    if el.elements().any(is_block) {
                        self.blocks(el)?;
                    } else {
                        let mut inl = Vec::new();
                        let mut after = Vec::new();
                        self.inlines(el, &Fmt::default(), &mut inl, &mut after)?;
                        tidy(&mut inl);
                        if !inl.is_empty() {
                            self.out.push(Block::Para(inl));
                        }
                        self.out.extend(after);
                    }
                }
            }
        }
        Ok(())
    }

    fn quote(&mut self, e: &html::El) -> Result<(), Error> {
        let before = self.out.len();
        self.blocks(e)?;
        let taken: Vec<Block> = self.out.drain(before..).collect();
        for b in taken {
            match b {
                Block::Para(i) => self.out.push(Block::Quote(i)),
                other => self.out.push(other),
            }
        }
        Ok(())
    }

    fn list(&mut self, e: &html::El) -> Result<(), Error> {
        let ordered = e.name == "ol";
        let mut items: Vec<(u8, Vec<Inline>)> = Vec::new();
        let mut after: Vec<Block> = Vec::new();
        for li in e.elements().filter(|c| c.name == "li") {
            let mut inl = Vec::new();
            let mut tail = Vec::new();
            self.inlines(li, &Fmt::default(), &mut inl, &mut tail)?;
            tidy(&mut inl);
            after.extend(tail);
            
            for sub in li.elements().filter(|c| matches!(c.name.as_str(), "ul" | "ol")) {
                let before = self.out.len();
                self.list(sub)?;
                let nested: Vec<Block> = self.out.drain(before..).collect();
                after.extend(nested);
            }
            items.push((0, inl));
        }
        if !items.is_empty() {
            self.out.push(Block::List { ordered, items });
        }
        self.out.extend(after);
        Ok(())
    }

    fn table(&mut self, e: &html::El) -> Result<(), Error> {
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut header: Option<Vec<String>> = None;
        for tr in e.elements().filter(|c| c.name == "tr").chain(
            e.elements().filter(|c| matches!(c.name.as_str(), "thead" | "tbody" | "tfoot")).flat_map(|g| g.elements().filter(|c| c.name == "tr")),
        ) {
            let cells: Vec<&html::El> = tr.elements().filter(|c| matches!(c.name.as_str(), "td" | "th")).collect();
            if cells.is_empty() {
                continue;
            }
            let values: Vec<String> = cells.iter().map(|c| c.text().trim().to_string()).collect();
            let all_th = cells.iter().all(|c| c.name == "th");
            if header.is_none() && all_th {
                header = Some(values);
            } else {
                rows.push(values);
            }
        }
        if header.is_none() && rows.is_empty() {
            return Ok(());
        }
        
        let rtl = e
            .attr("dir")
            .map(|d| d.trim().eq_ignore_ascii_case("rtl"))
            .unwrap_or(false)
            || e.attr("style")
                .map(|st| {
                    let t: String = st.chars().filter(|c| !c.is_whitespace()).collect();
                    t.to_lowercase().contains("direction:rtl")
                })
                .unwrap_or(false);
        self.out.push(Block::table_in(header, rows, rtl));
        Ok(())
    }

    fn inlines(&mut self, e: &html::El, fmt: &Fmt, out: &mut Vec<Inline>, after: &mut Vec<Block>) -> Result<(), Error> {
        for c in &e.children {
            match c {
                Node::Text(t) => push_text(out, t, fmt),
                Node::El(el) => match el.name.as_str() {
                    "br" => push_text(out, "\n", fmt),
                    "img" => {
                        if let Some(b) = self.picture(el)? {
                            after.push(b);
                        }
                    }
                    "strong" | "b" => self.inlines(el, &Fmt { bold: true, ..fmt.clone() }, out, after)?,
                    "em" | "i" | "cite" | "dfn" => self.inlines(el, &Fmt { italic: true, ..fmt.clone() }, out, after)?,
                    "code" | "kbd" | "samp" | "tt" => self.inlines(el, &Fmt { code: true, ..fmt.clone() }, out, after)?,
                    "a" => {
                        let link = el.attr("href").map(|h| h.to_string()).or_else(|| fmt.link.clone());
                        self.inlines(el, &Fmt { link, ..fmt.clone() }, out, after)?
                    }
                    
                    "ul" | "ol" | "table" | "pre" | "blockquote" => {}
                    "script" | "style" | "template" => {}
                    _ => self.inlines(el, fmt, out, after)?,
                },
            }
        }
        Ok(())
    }

    fn picture(&mut self, el: &html::El) -> Result<Option<Block>, Error> {
        let Some(src) = el.attr("src").map(|s| s.to_string()) else {
            self.warn("a picture had no src and was dropped");
            return Ok(None);
        };
        if src.starts_with("data:") {
            self.warn("a picture embedded as a data URL was dropped");
            return Ok(None);
        }
        let path = opc::resolve(&self.base, &opc::percent_decode(&src));
        let Some(declared) = self.pkg.declared_size(&path) else {
            self.warn(format!("a picture is missing from the book: {path}"));
            return Ok(None);
        };
        self.budget.admit(declared)?;
        let Some(bytes) = self.pkg.get(&path)? else {
            self.warn(format!("a picture is missing from the book: {path}"));
            return Ok(None);
        };
        let Some(media) = images::media_type(&bytes).or_else(|| self.manifest.get(&path).map(|s| s.as_str())) else {
            self.warn(format!("a file named as a picture is not one and was dropped: {path}"));
            return Ok(None);
        };
        if !media.starts_with("image/") {
            self.warn(format!("a file named as a picture is not one and was dropped: {path}"));
            return Ok(None);
        }
        self.budget.charge(bytes.len() as u64)?;
        let width = el.attr("width").and_then(px);
        let height = el.attr("height").and_then(px);
        let alt = el.attr("alt").unwrap_or("").to_string();
        let data = images::image_data(bytes, width, height);
        Ok(Some(Block::Image { alt, src: path, data }))
    }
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

fn px(v: &str) -> Option<u64> {
    let digits: String = v.trim().chars().take_while(char::is_ascii_digit).collect();
    let n: u64 = digits.parse().ok()?;
    (n > 0 && n < 100_000).then(|| n * EMU_PER_PX)
}

fn push_text(out: &mut Vec<Inline>, text: &str, fmt: &Fmt) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.bold == fmt.bold
        && last.italic == fmt.italic
        && last.code == fmt.code
        && last.link == fmt.link
    {
        last.text.push_str(text);
        return;
    }
    out.push(Inline { text: text.to_string(), bold: fmt.bold, italic: fmt.italic, code: fmt.code, link: fmt.link.clone() });
}

fn is_block(e: &html::El) -> bool {
    matches!(
        e.name.as_str(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "section" | "article" | "blockquote" | "ul" | "ol"
            | "li" | "table" | "pre" | "figure" | "header" | "footer" | "nav" | "aside" | "main" | "hr" | "img"
    )
}

#[cfg(test)]
mod epub_fixture {
    use super::*;

    const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

    /// Two chapters in the manifest and two itemrefs in the spine, in the order
    /// a person reads them.
    const OPF: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A book with two chapters</dc:title></metadata>
<manifest>
<item id="c1" href="chap1.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="chap2.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#;

    const CHAP1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>one</title></head>
<body><h1>first chapter</h1><p>the first chapter body</p></body></html>"#;

    const CHAP2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>two</title></head>
<body><h1>second chapter</h1><p>the second chapter body</p></body></html>"#;

    /// The smallest book that carries a fact a test can assert. The chapters go
    /// into the archive in the opposite order to the spine, so a reader that
    /// walked the archive instead of the spine would read the book backwards.
    fn book(opf: &str) -> Vec<u8> {
        crate::zip_write::zip(&[
            ("mimetype", b"application/epub+zip".as_slice()),
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/chap2.xhtml", CHAP2.as_bytes()),
            ("OEBPS/chap1.xhtml", CHAP1.as_bytes()),
        ])
        .expect("the book writes")
    }

    fn text_of(d: &Parsed) -> String {
        format!("{:?}", d.doc.blocks)
    }

    #[test]
    fn a_book_is_read_in_the_order_its_spine_names_and_not_the_archive_order() {
        let d = read(&book(OPF), opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT)
            .expect("the book parses");
        assert_eq!(
            d.doc.title.as_deref(),
            Some("A book with two chapters"),
            "the title is carried out of the package: {:?}",
            d.warnings
        );
        let text = text_of(&d);
        assert!(
            text.contains("the first chapter body"),
            "the first chapter's paragraph is read: {text}"
        );
        assert!(
            text.contains("the second chapter body"),
            "the second chapter's paragraph is read: {text}"
        );
        let Some(first) = text.find("the first chapter body") else {
            unreachable!("the assert above says the first chapter's paragraph is read");
        };
        let Some(second) = text.find("the second chapter body") else {
            unreachable!("the assert above says the second chapter's paragraph is read");
        };
        assert!(
            first < second,
            "the chapters come in the order the spine names them, and the archive holds them the other way round: {text}"
        );
        assert!(d.warnings.is_empty(), "a well-formed book warns about nothing: {:?}", d.warnings);
    }

    #[test]
    fn a_spine_that_names_an_item_the_manifest_lacks_says_so_and_reads_the_rest() {
        let opf = OPF.replace(
            r#"<spine><itemref idref="c1"/><itemref idref="c2"/></spine>"#,
            r#"<spine><itemref idref="c1"/><itemref idref="ghost"/></spine>"#,
        );
        let d = read(&book(&opf), opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT)
            .expect("the rest of the book still parses");
        assert!(
            d.warnings.iter().any(|w| w.contains("ghost")),
            "the spine names an item the manifest does not have, and the warning says which: {:?}",
            d.warnings
        );
        assert!(
            text_of(&d).contains("the first chapter body"),
            "the chapter that is there is still read: {:?}",
            d.warnings
        );
    }
}
