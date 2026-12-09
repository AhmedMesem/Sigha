use crate::images::{self, ImageBudget};
use crate::opc::{self, Package, Rels};
use crate::xml::El;
use crate::{Error, Parsed};
use sigha_base::model::{Block, Doc, Inline, plain};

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
        names.sort_by_key(|n| file_slide_number(n));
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
    unlisted.sort();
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
        slide.notes = notes(&mut pkg, &rels, &mut warnings)?;
        slides.push(slide);
    }
    Ok(Deck { slides, warnings })
}

fn file_slide_number(name: &str) -> u32 {
    let file = name.rsplit('/').next().unwrap_or("");
    file.trim_start_matches("slide").trim_end_matches(".xml").parse().unwrap_or(0)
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
                    let inlines = runs(p, rels);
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
                    slide.blocks.push(Block::table(None, table_rows(tbl, rels)));
                } else {
                    warnings.push(format!("slide {}: a chart or diagram was dropped", slide.number));
                }
            }
            "grpSp" => {
                flush(&mut list, &mut slide.blocks);
                shapes(shape, slide, pkg, rels, style, budget, warnings)?;
            }
            _ => {}
        }
    }
    flush(&mut list, &mut slide.blocks);
    Ok(())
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

fn runs(p: &El, rels: &Rels) -> Vec<Inline> {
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
            _ => {}
        }
    }
    out
}

fn table_rows(tbl: &El, rels: &Rels) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for tr in tbl.elements().filter(|e| e.local() == "tr") {
        let mut row = Vec::new();
        for tc in tr.elements().filter(|e| e.local() == "tc") {
            let mut text = String::new();
            if let Some(body) = tc.child("txBody") {
                for p in body.elements().filter(|e| e.local() == "p") {
                    let line: String = runs(p, rels).iter().map(|i| i.text.clone()).collect();
                    if !line.trim().is_empty() {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(line.trim());
                    }
                }
            }
            row.push(text);
        }
        rows.push(row);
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

fn notes(pkg: &mut Package, rels: &Rels, warnings: &mut Vec<String>) -> Result<Vec<String>, Error> {
    let Some(part) = rels.first("notesSlide").map(|r| r.target.clone()) else {
        return Ok(Vec::new());
    };
    let Some(xml) = pkg.xml(&part)? else {
        warnings.push(format!("a notes page is missing: {part}"));
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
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
            let line: String = runs(p, rels).iter().map(|i| i.text.clone()).collect();
            let line = line.trim();
            if !line.is_empty() {
                out.push(line.to_string());
            }
        }
    }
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
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]
#[cfg(test)]
mod pptx_fixture {
    use super::*;

    const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
<Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
</Types>"#;

    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;

    const PRESENTATION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst>
</p:presentation>"#;

    const PRESENTATION_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;

    /// One slide, one shape, one run of text: the smallest deck that carries a
    /// fact a test can assert.
    const SLIDE1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
 xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
<p:cSld><p:spTree>
<p:sp><p:txBody><a:p><a:r><a:t>first slide text</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld>
</p:sld>"#;

    fn deck() -> Vec<u8> {
        crate::zip_write::zip(&[
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", ROOT_RELS.as_bytes()),
            ("ppt/presentation.xml", PRESENTATION.as_bytes()),
            ("ppt/_rels/presentation.xml.rels", PRESENTATION_RELS.as_bytes()),
            ("ppt/slides/slide1.xml", SLIDE1.as_bytes()),
        ])
        .expect("the package writes")
    }

    #[test]
    fn a_one_slide_deck_is_read_with_its_slide_and_its_text() {
        let d = read(&deck(), opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT).expect("the deck parses");
        assert_eq!(d.slides.len(), 1, "one slide listed, one slide read: {:?}", d.warnings);
        assert_eq!(d.slides[0].number, 1);
        let text = format!("{:?}", d.slides[0]);
        assert!(text.contains("first slide text"), "the run of text is carried: {text}");
    }

    #[test]
    fn a_package_with_no_slides_at_all_is_refused() {
        // A deck that names no slide and holds none is refused rather than read
        // as a deck with nothing in it, which would report success for a file
        // this build cannot show.
        let bytes = crate::zip_write::zip(&[
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", ROOT_RELS.as_bytes()),
            ("ppt/presentation.xml", PRESENTATION.as_bytes()),
        ])
        .expect("the package writes");
        let got = read(&bytes, opc::Limits::DOCUMENT, images::ImageLimits::DEFAULT);
        assert!(got.is_err(), "a package with no slides is refused");
    }
}
