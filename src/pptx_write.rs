


















use crate::model::*;
use crate::util::Res;

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}


struct Slide {
    title: String,
    lines: Vec<String>,
}

fn text_of(inlines: &[Inline]) -> String {
    inlines.iter().map(|i| i.text.as_str()).collect()
}



fn slides(doc: &Doc) -> Vec<Slide> {
    let mut out: Vec<Slide> = Vec::new();
    let mut body: Vec<String> = Vec::new();
    for block in &doc.blocks {
        match block {
            Block::Heading(1, inlines) => {
                
                
                match out.last_mut() {
                    Some(last) => last.lines.extend(std::mem::take(&mut body)),
                    None => {
                        if !body.is_empty() {
                            out.push(Slide {
                                title: doc.title.clone().unwrap_or_default(),
                                lines: std::mem::take(&mut body),
                            });
                        }
                    }
                }
                out.push(Slide { title: text_of(inlines), lines: Vec::new() });
            }
            Block::Heading(_, inlines) => body.push(text_of(inlines)),
            Block::Para(inlines) => body.push(text_of(inlines)),
            Block::Quote(inlines) => body.push(text_of(inlines)),
            Block::List { items, .. } => {
                for (_, inlines) in items {
                    body.push(text_of(inlines));
                }
            }
            Block::Code(code) => {
                for line in code.lines() {
                    body.push(line.to_string());
                }
            }
            Block::Table { header, rows, .. } => {
                if let Some(h) = header {
                    body.push(h.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join(" | "));
                }
                for r in rows {
                    body.push(r.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join(" | "));
                }
            }
            Block::Rule => body.push(String::new()),
            Block::Image { alt, src, .. } => body.push(format!("[image: {}] ({})", alt, src)),
        }
    }
    
    
    
    match out.last_mut() {
        Some(last) => last.lines.extend(body),
        None => out.push(Slide { title: doc.title.clone().unwrap_or_default(), lines: body }),
    }
    out
}

fn slide_xml(slide: &Slide) -> String {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><p:cSld><p:spTree>\
         <p:sp><p:txBody>",
    );
    if !slide.title.is_empty() {
        x.push_str(&format!(
            "<a:p><a:r><a:rPr b=\"1\" sz=\"2400\"/><a:t>{}</a:t></a:r></a:p>",
            esc(&slide.title)
        ));
    }
    for line in &slide.lines {
        x.push_str(&format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", esc(line)));
    }
    
    if slide.title.is_empty() && slide.lines.is_empty() {
        x.push_str("<a:p><a:r><a:t></a:t></a:r></a:p>");
    }
    x.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
    x
}

fn pack(slides: &[Slide]) -> Res<Vec<u8>> {
    let n = slides.len().max(1);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ct = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
    );
    for i in 1..=n {
        ct.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
    }
    ct.push_str("</Types>");
    files.push(("[Content_Types].xml".to_string(), ct.into_bytes()));
    files.push((
        "_rels/.rels".to_string(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\
         </Relationships>"
            .as_bytes()
            .to_vec(),
    ));
    let mut pres = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldIdLst>",
    );
    for i in 1..=n {
        pres.push_str(&format!("<p:sldId id=\"{}\" r:id=\"rId{i}\"/>", 255 + i));
    }
    pres.push_str("</p:sldIdLst></p:presentation>");
    files.push(("ppt/presentation.xml".to_string(), pres.into_bytes()));
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for i in 1..=n {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{i}.xml\"/>"
        ));
    }
    rels.push_str("</Relationships>");
    files.push(("ppt/_rels/presentation.xml.rels".to_string(), rels.into_bytes()));
    for i in 1..=n {
        let slide = slides.get(i - 1).map(slide_xml).unwrap_or_else(|| {
            slide_xml(&Slide { title: String::new(), lines: Vec::new() })
        });
        files.push((format!("ppt/slides/slide{i}.xml"), slide.into_bytes()));
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    crate::formats::zip_write::zip(&refs).map_err(|e| format!("pptx: {}", e))
}


pub fn write(doc: &Doc, path: &str) -> Res<()> {
    let bytes = to_pptx(doc)?;
    crate::util::ensure_parent(path)?;
    crate::util::write_atomic(path, &bytes)
}

pub fn to_pptx(doc: &Doc) -> Res<Vec<u8>> {
    let s = slides(doc);
    if s.is_empty() {
        return Err("pptx: the document has nothing to put on a slide".into());
    }
    pack(&s)
}

