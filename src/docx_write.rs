use crate::model::*;
use crate::script;
use sigha_formats::link::is_safe_href;
use crate::util::{ensure_parent, Res};
use sigha_formats::zip_write::ZipWriter;
use std::io::Write;

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}

fn run_xml(text: &str, bold: bool, rtl: bool) -> String {
    run_fmt(text, bold, false, false, false, rtl)
}

fn run_fmt(text: &str, bold: bool, bold_off: bool, italic: bool, code: bool, rtl: bool) -> String {
    let mut rpr = String::new();
    if bold {
        rpr.push_str("<w:b/>");
    } else if bold_off {
        // Said out loud, because the paragraph style already says bold: a run
        // in a heading that is not bold has to say so or it inherits the
        // heading's bold and comes back bolder than it was written.
        rpr.push_str("<w:b w:val=\"0\"/>");
    }
    if italic {
        rpr.push_str("<w:i/>");
    }
    if rtl {
        rpr.push_str("<w:rtl/>");
    }
    if code {
        rpr.push_str("<w:rFonts w:ascii=\"DejaVu Sans Mono\" w:hAnsi=\"DejaVu Sans Mono\" w:cs=\"Noto Naskh Arabic\"/>");
    } else {
        rpr.push_str("<w:rFonts w:ascii=\"DejaVu Sans\" w:hAnsi=\"DejaVu Sans\" w:cs=\"Noto Naskh Arabic\"/>");
    }
    let mut t = esc(text);
    // A line break stays inside the run that carries the properties. Writing it
    // as a run of its own leaves everything after the break with no rPr at all:
    // not bold, not italic, and in the default font instead of the face the run
    // named. One break in a bold run used to cost all three.
    t = t.replace('\n', "</w:t><w:br/><w:t xml:space=\"preserve\">");
    format!(
        "<w:r><w:rPr>{}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
        rpr, t
    )
}

/// The external targets the body links to, each with the relationship id that names it in
/// `word/_rels/document.xml.rels`. One relationship per distinct address, as Word does it.
#[derive(Default)]
struct Links {
    rels: Vec<(String, String)>,
}

impl Links {
    /// The relationship id for `address`, adding the relationship the first time it is seen.
    fn rid(&mut self, address: &str) -> String {
        if let Some((rid, _)) = self.rels.iter().find(|(_, known)| known == address) {
            return rid.clone();
        }
        let rid = format!("rId{}", 200 + self.rels.len());
        self.rels.push((rid.clone(), address.to_string()));
        rid
    }
}

/// A `w:hyperlink` opening tag around `target`: an address becomes a relationship to an external
/// file, a bookmark becomes `w:anchor`, and `address#bookmark` gets both.
fn hyperlink_open(target: &str, links: &mut Links) -> String {
    let (address, anchor) = match target.split_once('#') {
        Some((address, anchor)) => (address, Some(anchor)),
        None => (target, None),
    };
    let mut s = String::from("<w:hyperlink w:history=\"1\"");
    if !address.is_empty() {
        s.push_str(&format!(" r:id=\"{}\"", links.rid(address)));
    }
    if let Some(anchor) = anchor.filter(|a| !a.is_empty()) {
        s.push_str(&format!(" w:anchor=\"{}\"", esc(anchor)));
    }
    s.push('>');
    s
}

/// The runs of `inl`, with each stretch that shares a link wrapped in a `w:hyperlink`. A target
/// that may not leave the document is written as plain text: its text stays, the link does not.
fn inline_runs_xml(inl: &[Inline], bold: bool, heading: bool, links: &mut Links) -> String {
    if inl.is_empty() {
        return run_xml("", bold, false);
    }
    let mut s = String::new();
    let mut open: Option<&str> = None;
    for i in inl {
        let target = i.link.as_deref().filter(|t| is_safe_href(t));
        if target != open {
            if open.is_some() {
                s.push_str("</w:hyperlink>");
            }
            if let Some(target) = target {
                s.push_str(&hyperlink_open(target, links));
            }
            open = target;
        }
        let b = bold || i.bold;
        s.push_str(&run_fmt(
            &i.text,
            b,
            heading && !b,
            i.italic,
            i.code,
            script::has_rtl(&i.text),
        ));
    }
    if open.is_some() {
        s.push_str("</w:hyperlink>");
    }
    s
}

fn ppr_xml(rtl: bool, style: Option<&str>, indent: i32) -> String {
    let mut ppr = String::new();
    if let Some(s) = style {
        ppr.push_str(&format!("<w:pStyle w:val=\"{}\"/>", s));
    }
    if rtl {
        ppr.push_str("<w:bidi/>");
    }
    if indent > 0 {
        ppr.push_str(&format!("<w:ind w:left=\"{}\"/>", indent));
    }
    ppr
}

fn para_xml(text: &str, style: Option<&str>, bold: bool, indent: i32) -> String {
    let rtl = script::line_rtl(text);
    format!(
        "<w:p><w:pPr>{}</w:pPr>{}</w:p>",
        ppr_xml(rtl, style, indent),
        run_xml(text, bold, rtl)
    )
}

fn para_runs_xml(inl: &[Inline], style: Option<&str>, bold: bool, indent: i32, links: &mut Links) -> String {
    let heading = style.is_some_and(|s| s.starts_with("Heading"));
    let rtl = script::line_rtl(&inline_text(inl));
    format!(
        "<w:p><w:pPr>{}</w:pPr>{}</w:p>",
        ppr_xml(rtl, style, indent),
        inline_runs_xml(inl, bold, heading, links)
    )
}

/// A list item paragraph: the level and the numbering it belongs to, and no marker text, so the
/// list comes back as a list instead of a paragraph that starts with "1. ".
fn list_para_xml(inl: &[Inline], num_id: usize, level: u8, links: &mut Links) -> String {
    let rtl = script::line_rtl(&inline_text(inl));
    let mut ppr = String::from("<w:pStyle w:val=\"ListParagraph\"/>");
    if rtl {
        ppr.push_str("<w:bidi/>");
    }
    ppr.push_str(&format!(
        "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{num_id}\"/></w:numPr>",
        level.min(8)
    ));
    format!("<w:p><w:pPr>{ppr}</w:pPr>{}</w:p>", inline_runs_xml(inl, false, false, links))
}

/// The numbering definitions the body refers to: one `w:num` per list, pointing at the bullet or
/// decimal abstract numbering. Two lists get two `w:num`s, so they do not read back as one.
fn numbering_xml(lists: &[(usize, bool)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
    );
    for (abstract_id, ordered) in [(0, false), (1, true)] {
        s.push_str(&format!(
            "<w:abstractNum w:abstractNumId=\"{abstract_id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"
        ));
        for level in 0..9 {
            let (fmt, text) = if ordered {
                ("decimal", format!("%{}.", level + 1))
            } else {
                ("bullet", "\u{2022}".to_string())
            };
            s.push_str(&format!(
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                720 * (level + 1)
            ));
        }
        s.push_str("</w:abstractNum>");
    }
    for (num_id, ordered) in lists {
        let abstract_id = if *ordered { 1 } else { 0 };
        s.push_str(&format!(
            "<w:num w:numId=\"{num_id}\"><w:abstractNumId w:val=\"{abstract_id}\"/></w:num>"
        ));
    }
    s.push_str("</w:numbering>");
    s
}

fn inline_text(inl: &[Inline]) -> String {
    text_of(inl)
}

/// A table as the model has it: one `w:tc` per cell, no padding, and the merges the model
/// carries written back as `w:gridSpan` and `w:vMerge`. A row with fewer cells than the widest
/// row is a row of merged cells, not a row with cells missing, and padding it out is what used
/// to turn one merged cell into eleven.
fn table_xml(header: &Option<Vec<Cell>>, rows: &[Vec<Cell>]) -> String {
    // The grid is as wide as the widest row in columns, counting the span of each merged cell.
    let cols = header
        .iter()
        .chain(rows.iter())
        .map(|r| row_columns(r))
        .max()
        .unwrap_or(1)
        .max(1);
    let width = 9000 / cols as i32;
    let mut s = String::new();
    s.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>");
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        s.push_str(&format!(
            "<w:{} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"999999\"/>",
            side
        ));
    }
    s.push_str("</w:tblBorders></w:tblPr>");
    let mut row = 0u32;
    if let Some(h) = header {
        table_row_xml(&mut s, h, true, row, width);
        row += 1;
    }
    for r in rows {
        table_row_xml(&mut s, r, false, row, width);
        row += 1;
    }
    s.push_str("</w:tbl>");
    s
}

/// How many columns a row covers, spans included.
fn row_columns(cells: &[Cell]) -> usize {
    cells
        .iter()
        .map(|c| c.merge.map_or(1, |m| (m.last_col.saturating_sub(m.first_col) + 1) as usize))
        .sum::<usize>()
        .max(1)
}

fn table_row_xml(s: &mut String, cells: &[Cell], bold: bool, row: u32, width: i32) {
    s.push_str("<w:tr>");
    if cells.is_empty() {
        s.push_str(&format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
            para_xml("", None, bold, 0)
        ));
    }
    for cell in cells {
        let span = cell.merge.map_or(1, |m| (m.last_col.saturating_sub(m.first_col) + 1).max(1) as i32);
        let mut tcpr = format!("<w:tcW w:w=\"{}\" w:type=\"dxa\"/>", width * span);
        if span > 1 {
            tcpr.push_str(&format!("<w:gridSpan w:val=\"{span}\"/>"));
        }
        if let Some(merge) = cell.merge.filter(|m| m.last_row > m.first_row) {
            let val = if row == merge.first_row { "restart" } else { "continue" };
            tcpr.push_str(&format!("<w:vMerge w:val=\"{val}\"/>"));
        }
        // A cell holds paragraphs, and the reader keeps them apart with a
        // newline: a docx cell can hold them too, so each one is written as its
        // own paragraph rather than joined into one line.
        let mut paras = String::new();
        for part in cell.text.split('\n') {
            paras.push_str(&para_xml(part, None, bold, 0));
        }
        s.push_str(&format!("<w:tc><w:tcPr>{tcpr}</w:tcPr>{paras}</w:tc>"));
    }
    s.push_str("</w:tr>");
}

/// An image the body references: its part name, relationship id and bytes.
struct Media {
    part: String,
    rid: String,
    ext: String,
    bytes: Vec<u8>,
}

fn ext_of(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpeg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/webp" => "webp",
        "image/tiff" => "tiff",
        _ => "png",
    }
}

/// A `w:drawing` that shows `media` at its own size, or a sane default when the model has none.
fn drawing_xml(rid: &str, ext: &str, width_emu: Option<u64>, height_emu: Option<u64>, n: usize) -> String {
    let cx = width_emu.unwrap_or(1_905_000);
    let cy = height_emu.unwrap_or(1_905_000);
    format!(
        "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"image{n}.{ext}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
    )
}

fn document_xml(doc: &Doc) -> (String, Vec<Media>, Links, Vec<(usize, bool)>) {
    let mut body = String::new();
    let mut media: Vec<Media> = Vec::new();
    let mut links = Links::default();
    let mut lists: Vec<(usize, bool)> = Vec::new();
    for b in &doc.blocks {
        match b {
            Block::Heading(level, i) => {
                // The Heading style carries the bold. Pushing it into every run
                // as well made a heading read back bolder than it was written,
                // and it would have flattened a genuinely bold run inside the
                // heading into the same explicit bold as its neighbours.
                body.push_str(&para_runs_xml(
                    i,
                    Some(&format!("Heading{}", (*level).clamp(1, 6))),
                    false,
                    0,
                    &mut links,
                ));
            }
            Block::Para(i) => body.push_str(&para_runs_xml(i, None, false, 0, &mut links)),
            Block::List { ordered, items } => {
                // Numbering ids start after the ones the package already uses, and each list gets
                // its own so two lists do not read back as one.
                let num_id = 3 + lists.len();
                lists.push((num_id, *ordered));
                for (level, i) in items {
                    body.push_str(&list_para_xml(i, num_id, *level, &mut links));
                }
            }
            Block::Code(c) => {
                for line in c.lines() {
                    body.push_str(&para_xml(line, Some("CodeBlock"), false, 360));
                }
            }
            Block::Quote(i) => body.push_str(&para_runs_xml(i, Some("Quote"), false, 360, &mut links)),
            Block::Table { header, rows, .. } => body.push_str(&table_xml(header, rows)),
            Block::Rule => body.push_str("<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"AAAAAA\"/></w:pBdr></w:pPr></w:p>"),
            Block::Image { alt, src, data } => match data {
                Some(image) if !image.bytes.is_empty() => {
                    let n = media.len() + 1;
                    let ext = ext_of(&image.media_type);
                    let part = format!("word/media/image{n}.{ext}");
                    let rid = format!("rId{}", 100 + n);
                    body.push_str(&drawing_xml(&rid, ext, image.width_emu, image.height_emu, n));
                    media.push(Media { part, rid, ext: ext.to_string(), bytes: image.bytes.clone() });
                }
                // No bytes to embed, so the picture cannot be written. The paragraph says
                // which picture it was and why it is gone, instead of vanishing quietly.
                None => body.push_str(&para_xml(
                    &format!("[image not kept: the model carries no bytes for it] {} ({})", alt, src),
                    Some("Quote"),
                    false,
                    0,
                )),
                Some(_) => body.push_str(&para_xml(
                    &format!("[image not kept: its bytes are empty] {} ({})", alt, src),
                    Some("Quote"),
                    false,
                    0,
                )),
            },
        }
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><w:body>{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/></w:sectPr></w:body></w:document>",
        body
    );
    (xml, media, links, lists)
}

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="DejaVu Sans" w:hAnsi="DejaVu Sans" w:cs="Noto Naskh Arabic"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="280" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="240" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="34"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="5"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:rPr><w:i/><w:color w:val="444444"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="CodeBlock"><w:name w:val="Code Block"/><w:basedOn w:val="Normal"/><w:rPr><w:rFonts w:ascii="DejaVu Sans Mono" w:hAnsi="DejaVu Sans Mono"/><w:sz w:val="18"/></w:rPr></w:style>
</w:styles>"#;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

pub fn write(doc: &Doc, out: &str) -> Res<()> {
    ensure_parent(out)?;
    
    crate::util::write_new_with(out, |f| write_zip(doc, f), crate::util::Stop::NONE)
}

fn write_zip(doc: &Doc, f: &mut std::fs::File) -> Res<()> {
    
    let mut zip = ZipWriter::new();
    let (doc_xml, media, links, lists) = document_xml(doc);
    // Each embedded picture needs a part, a relationship and a content-type default; with no
    // pictures the package is exactly what it was before.
    let mut defaults = String::new();
    let mut seen: Vec<&str> = Vec::new();
    for m in &media {
        if seen.contains(&m.ext.as_str()) {
            continue;
        }
        seen.push(m.ext.as_str());
        let ct = match m.ext.as_str() {
            "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "webp" => "image/webp",
            "tiff" => "image/tiff",
            _ => "image/png",
        };
        defaults.push_str(&format!(
            "<Default Extension=\"{}\" ContentType=\"{}\"/>",
            m.ext, ct
        ));
    }
    let content_types = CONTENT_TYPES.replace(
        "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
        &format!("<Default Extension=\"xml\" ContentType=\"application/xml\"/>{defaults}"),
    );
    let mut doc_rels = String::from(DOC_RELS);
    for m in &media {
        doc_rels = doc_rels.replace(
            "</Relationships>",
            &format!(
                "<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/{}\"/></Relationships>",
                m.rid,
                m.part.trim_start_matches("word/media/")
            ),
        );
    }
    // A link to anywhere outside the package needs its relationship, marked External so Word
    // does not look for a part that was never written.
    for (rid, address) in &links.rels {
        doc_rels = doc_rels.replace(
            "</Relationships>",
            &format!(
                "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/></Relationships>",
                esc(address)
            ),
        );
    }
    // A document with lists needs the numbering part, its relationship and its content type;
    // without lists the package is exactly what it was before.
    let numbering = (!lists.is_empty()).then(|| numbering_xml(&lists));
    let content_types = match &numbering {
        Some(_) => content_types.replace(
            "</Types>",
            "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/></Types>",
        ),
        None => content_types,
    };
    if numbering.is_some() {
        doc_rels = doc_rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/></Relationships>",
        );
    }
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", STYLES.as_bytes()),
        ("word/document.xml", doc_xml.as_bytes()),
    ];
    if let Some(numbering) = &numbering {
        parts.insert(4, ("word/numbering.xml", numbering.as_bytes()));
    }
    for (name, body) in parts {
        zip.add(name, body)
            .map_err(|e| format!("zip {}: {}", name, e))?;
    }
    for m in &media {
        zip.add(&m.part, &m.bytes)
            .map_err(|e| format!("zip {}: {}", m.part, e))?;
    }
    let bytes = zip.finish().map_err(|e| format!("zip finish: {}", e))?;
    f.write_all(&bytes)
        .map_err(|e| format!("zip write: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, Cell, Doc, ImageData, Merge};

    /// A 1x1 RGBA PNG, built here so the fixture is not an opaque blob in the source.
    fn tiny_png() -> Vec<u8> {
        vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]
    }

    #[test]
    fn a_picture_the_model_carries_is_written_and_read_back_with_its_bytes_and_extent() {
        let png = tiny_png();
        let doc = Doc {
            title: None,
            blocks: vec![Block::Image {
                alt: "a dot".to_string(),
                src: "word/media/image1.png".to_string(),
                data: Some(ImageData {
                    media_type: "image/png".to_string(),
                    bytes: png.clone(),
                    width_emu: Some(914_400),
                    height_emu: Some(457_200),
                }),
            }],
            date1904: false,
        };
        let out = std::env::temp_dir().join(format!("docx-write-image-{}.docx", std::process::id()));
        let _ = std::fs::remove_file(&out);
        write(&doc, &out.to_string_lossy()).expect("the writer accepted the document");
        let written = std::fs::read(&out).expect("the writer produced a file");
        let _ = std::fs::remove_file(&out);

        let parsed = sigha_formats::docx_model::read(
            &written,
            sigha_formats::opc::Limits::DOCUMENT,
            sigha_formats::images::ImageLimits::DEFAULT,
        )
        .expect("the written file opens");
        let mut found = None;
        for block in &parsed.doc.blocks {
            if let Block::Image { data: Some(d), .. } = block {
                found = Some(d.clone());
            }
        }
        let image = found.expect("the picture survived the round trip");
        assert_eq!(image.media_type, "image/png");
        assert_eq!(image.bytes, png, "the bytes changed");
        assert_eq!(image.width_emu, Some(914_400), "the extent was lost");
        assert_eq!(image.height_emu, Some(457_200), "the extent was lost");
    }

    /// Write `doc`, read it back, and hand back the parsed document and the raw package.
    fn round_trip(tag: &str, doc: &Doc) -> (Doc, Vec<u8>) {
        let out = std::env::temp_dir().join(format!("docx-write-{tag}-{}.docx", std::process::id()));
        let _ = std::fs::remove_file(&out);
        write(doc, &out.to_string_lossy()).expect("the writer accepted the document");
        let written = std::fs::read(&out).expect("the writer produced a file");
        let _ = std::fs::remove_file(&out);
        let parsed = sigha_formats::docx_model::read(
            &written,
            sigha_formats::opc::Limits::DOCUMENT,
            sigha_formats::images::ImageLimits::DEFAULT,
        )
        .expect("the written file opens");
        (parsed.doc, written)
    }

    fn para_with(link: Option<&str>) -> Doc {
        Doc {
            title: None,
            blocks: vec![Block::Para(vec![Inline {
                text: "the link text".to_string(),
                bold: false,
                italic: false,
                code: false,
                link: link.map(str::to_string),
            }])],
            date1904: false,
        }
    }

    /// A link to the web comes back as the same link, carried by an external relationship.
    #[test]
    fn a_web_link_survives_the_round_trip_as_an_external_relationship() {
        let (doc, written) = round_trip("link-web", &para_with(Some("https://example.com/a?b=c&d=e")));
        let link = first_link(&doc).expect("the link survived the round trip");
        assert_eq!(link, "https://example.com/a?b=c&d=e", "the address changed");
        let rels = package_part(&written, "word/_rels/document.xml.rels").expect("the package has relationships");
        assert!(rels.contains("relationships/hyperlink"), "the link needs a hyperlink relationship");
        assert!(rels.contains("TargetMode=\"External\""), "a link must not be looked for inside the package");
        assert!(rels.contains("a?b=c&amp;d=e"), "the address has to be escaped for XML");
    }

    /// A bookmark link is an anchor in the same document, so it needs no relationship.
    #[test]
    fn a_bookmark_link_is_written_as_an_anchor_without_a_relationship() {
        let (doc, written) = round_trip("link-anchor", &para_with(Some("#section-2")));
        assert_eq!(first_link(&doc).as_deref(), Some("#section-2"), "the anchor changed");
        let rels = package_part(&written, "word/_rels/document.xml.rels").expect("the package has relationships");
        assert!(!rels.contains("relationships/hyperlink"), "an anchor is not an external target");
    }

    /// A target that may not leave the document keeps its text and loses its link.
    #[test]
    fn an_unsafe_target_is_written_as_plain_text() {
        let (doc, written) = round_trip("link-unsafe", &para_with(Some("javascript:alert(1)")));
        assert_eq!(first_link(&doc), None, "a script must not come back as a link");
        let rels = package_part(&written, "word/_rels/document.xml.rels").expect("the package has relationships");
        assert!(!rels.contains("javascript"), "the script must not reach the package at all");
        assert!(crate::model::text_of(para_inlines(&doc)).contains("the link text"), "the text stays");
    }

    /// Two runs of the same address share one relationship; two addresses get one each.
    #[test]
    fn one_relationship_is_written_per_distinct_address() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Para(vec![
                Inline { text: "a".to_string(), bold: false, italic: false, code: false, link: Some("https://example.com/".to_string()) },
                Inline { text: " b".to_string(), bold: false, italic: false, code: false, link: Some("https://example.com/".to_string()) },
                Inline { text: " c".to_string(), bold: false, italic: false, code: false, link: Some("https://other.example/".to_string()) },
            ])],
            date1904: false,
        };
        let (_, written) = round_trip("link-two", &doc);
        let rels = package_part(&written, "word/_rels/document.xml.rels").expect("the package has relationships");
        assert_eq!(rels.matches("relationships/hyperlink").count(), 2, "one relationship per address, not per run");
    }

    /// The lists in a document, as (ordered, items) pairs.
    fn lists_of(doc: &Doc) -> Vec<(bool, Vec<(u8, String)>)> {
        let mut found = Vec::new();
        for block in &doc.blocks {
            if let Block::List { ordered, items } = block {
                found.push((
                    *ordered,
                    items.iter().map(|(level, i)| (*level, crate::model::text_of(i))).collect(),
                ));
            }
        }
        found
    }

    fn list_doc(ordered: bool, items: &[&str]) -> Doc {
        Doc {
            title: None,
            blocks: vec![Block::List {
                ordered,
                items: items.iter().map(|t| (0, vec![Inline::new(*t)])).collect(),
            }],
            date1904: false,
        }
    }

    /// A bulleted list comes back as a list of the same items, and the marker is numbering, not
    /// text: no bullet character is left in what the reader hands back.
    #[test]
    fn a_bulleted_list_round_trips_as_a_list() {
        let (doc, _) = round_trip("list-bullet", &list_doc(false, &["one", "two"]));
        assert_eq!(
            lists_of(&doc),
            vec![(false, vec![(0, "one".to_string()), (0, "two".to_string())])],
            "the list did not come back as a list"
        );
    }

    /// A numbered list keeps its numbering, so a reader can tell it from a bulleted one.
    #[test]
    fn a_numbered_list_round_trips_as_ordered() {
        let (doc, _) = round_trip("list-number", &list_doc(true, &["first", "second"]));
        assert_eq!(
            lists_of(&doc),
            vec![(true, vec![(0, "first".to_string()), (0, "second".to_string())])],
            "the numbering was lost"
        );
    }

    /// Two lists stay two lists: each gets its own numbering definition.
    #[test]
    fn two_lists_do_not_merge_into_one() {
        let mut doc = list_doc(true, &["a"]);
        doc.blocks.push(Block::Para(vec![Inline::new("between")]));
        doc.blocks.push(Block::List { ordered: true, items: vec![(0, vec![Inline::new("b")])] });
        let (doc, _) = round_trip("list-two", &doc);
        assert_eq!(
            lists_of(&doc),
            vec![(true, vec![(0, "a".to_string())]), (true, vec![(0, "b".to_string())])],
            "the two lists ran together"
        );
    }

    /// A nested item keeps its level.
    #[test]
    fn a_nested_item_keeps_its_level() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::List {
                ordered: false,
                items: vec![(0, vec![Inline::new("outer")]), (1, vec![Inline::new("inner")])],
            }],
            date1904: false,
        };
        let (doc, _) = round_trip("list-nested", &doc);
        assert_eq!(
            lists_of(&doc),
            vec![(false, vec![(0, "outer".to_string()), (1, "inner".to_string())])],
            "the level was lost"
        );
    }

    /// The cells of every table, row by row, as text.
    fn table_texts(doc: &Doc) -> Vec<Vec<Vec<String>>> {
        let mut out = Vec::new();
        for block in &doc.blocks {
            if let Block::Table { header, rows, .. } = block {
                let mut t: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| c.text.clone()).collect()).collect();
                if let Some(h) = header {
                    t.insert(0, h.iter().map(|c| c.text.clone()).collect());
                }
                out.push(t);
            }
        }
        out
    }

    /// The merge rectangles of every table, row by row.
    fn table_merges(doc: &Doc) -> Vec<Vec<Vec<Option<Merge>>>> {
        let mut out = Vec::new();
        for block in &doc.blocks {
            if let Block::Table { header, rows, .. } = block {
                let mut t: Vec<Vec<Option<Merge>>> = rows.iter().map(|r| r.iter().map(|c| c.merge).collect()).collect();
                if let Some(h) = header {
                    t.insert(0, h.iter().map(|c| c.merge).collect());
                }
                out.push(t);
            }
        }
        out
    }

    fn cell(text: &str) -> Cell {
        Cell::text(text)
    }

    fn merged(text: &str, first_row: u32, first_col: u32, last_row: u32, last_col: u32) -> Cell {
        Cell {
            text: text.to_string(),
            merge: Some(Merge { first_row, first_col, last_row, last_col }),
            ..Default::default()
        }
    }

    /// A row of merged cells is written as the cells it has, not padded out to the widest row.
    #[test]
    fn a_row_of_merged_cells_is_not_padded_out() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Table {
                header: Some(vec![merged("head", 0, 0, 0, 2)]),
                rows: vec![
                    vec![cell("one"), cell("two"), cell("three")],
                    vec![merged("spanning", 2, 0, 2, 2)],
                ],
                rtl: false,
                name: None,
                hidden: false,
            }],
            date1904: false,
        };
        let (doc, written) = round_trip("table-merge-row", &doc);
        assert_eq!(
            table_texts(&doc),
            vec![vec![
                vec!["head".to_string()],
                vec!["one".to_string(), "two".to_string(), "three".to_string()],
                vec!["spanning".to_string()],
            ]],
            "the rows were padded out to the widest row"
        );
        let xml = package_part(&written, "word/document.xml").expect("the package has a document");
        assert_eq!(xml.matches("<w:tc>").count(), 5, "five cells in, five cells out");
        assert_eq!(xml.matches("w:gridSpan").count(), 2, "each merged row needs its span");
    }

    /// A horizontal merge survives as a rectangle, so a reader can tell what the cell covers.
    #[test]
    fn a_horizontal_merge_comes_back_as_a_rectangle() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Table {
                header: Some(vec![cell("a"), cell("b"), cell("c")]),
                rows: vec![vec![merged("across", 1, 0, 1, 2)]],
                rtl: false,
                name: None,
                hidden: false,
            }],
            date1904: false,
        };
        let (doc, _) = round_trip("table-merge-across", &doc);
        assert_eq!(
            table_merges(&doc),
            vec![vec![
                vec![None, None, None],
                vec![Some(Merge { first_row: 1, first_col: 0, last_row: 1, last_col: 2 })],
            ]],
            "the horizontal merge was lost"
        );
    }

    /// A vertical merge survives too, and the continuation cell stays a cell.
    #[test]
    fn a_vertical_merge_comes_back_as_a_rectangle() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Table {
                header: Some(vec![cell("h1"), cell("h2")]),
                rows: vec![
                    vec![merged("down", 1, 0, 2, 0), cell("x")],
                    vec![merged("down", 1, 0, 2, 0), cell("y")],
                ],
                rtl: false,
                name: None,
                hidden: false,
            }],
            date1904: false,
        };
        let (doc, written) = round_trip("table-merge-down", &doc);
        assert_eq!(
            table_texts(&doc),
            vec![vec![
                vec!["h1".to_string(), "h2".to_string()],
                vec!["down".to_string(), "x".to_string()],
                vec!["down".to_string(), "y".to_string()],
            ]],
            "the continuation cell was dropped"
        );
        assert_eq!(
            table_merges(&doc),
            vec![vec![
                vec![None, None],
                vec![Some(Merge { first_row: 1, first_col: 0, last_row: 2, last_col: 0 }), None],
                vec![Some(Merge { first_row: 1, first_col: 0, last_row: 2, last_col: 0 }), None],
            ]],
            "the vertical merge was lost"
        );
        let xml = package_part(&written, "word/document.xml").expect("the package has a document");
        assert_eq!(xml.matches("w:vMerge w:val=\"restart\"").count(), 1, "one merge starts");
        assert_eq!(xml.matches("w:vMerge w:val=\"continue\"").count(), 1, "one continues it");
    }

    fn para_inlines(doc: &Doc) -> &[Inline] {
        match doc.blocks.first() {
            Some(Block::Para(i)) => i,
            _ => &[],
        }
    }

    fn first_link(doc: &Doc) -> Option<String> {
        para_inlines(doc).iter().find_map(|i| i.link.clone())
    }

    /// One part of the written package, as text.
    fn package_part(bytes: &[u8], name: &str) -> Option<String> {
        let limits = sigha_formats::zip::Limits { max_entries: 64, max_entry_bytes: 1 << 20, max_total_bytes: 1 << 24 };
        let mut archive = sigha_formats::zip::Archive::open(bytes, limits).ok()?;
        String::from_utf8(archive.read_by_name(name).ok()??).ok()
    }

    #[test]
    fn a_picture_with_no_bytes_is_named_in_the_text_instead_of_vanishing() {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Image {
                alt: "chart".to_string(),
                src: "word/media/image9.emf".to_string(),
                data: None,
            }],
            date1904: false,
        };
        let (xml, media, _links, _lists) = document_xml(&doc);
        assert!(media.is_empty(), "nothing may be embedded for a picture with no bytes");
        assert!(xml.contains("image not kept"), "the loss has to be visible in the output");
        assert!(xml.contains("word/media/image9.emf"), "the reader has to know which picture went");
    }
}

#[cfg(test)]
mod direction_tests {
    use super::*;

    /// A paragraph that opens with an Arabic letter is laid out on the right,
    /// whatever follows it (UAX #9 rule P2). `para_xml` is where the docx
    /// writer decides the paragraph's side, and the sample is the shape that
    /// was written on the wrong side: the Latin letters outnumber the Arabic
    /// one, and the count this asked used to say left.
    const ARABIC_THEN_LATIN: &str = "\u{62a}\u{642}\u{631}\u{64a}\u{631} final report 2026.pdf";
    const LATIN_THEN_ARABIC: &str = "hello \u{645}\u{631}\u{62d}\u{628}\u{627}";

    #[test]
    fn a_paragraph_that_opens_in_arabic_is_written_right_to_left() {
        let xml = para_xml(ARABIC_THEN_LATIN, None, false, 0);
        assert!(
            xml.contains("<w:bidi/>"),
            "the paragraph was written left to right: {xml}"
        );
    }

    #[test]
    fn a_paragraph_that_opens_in_latin_is_not_turned_around() {
        let xml = para_xml(LATIN_THEN_ARABIC, None, false, 0);
        assert!(
            !xml.contains("<w:bidi/>"),
            "a paragraph that opens in Latin was turned around: {xml}"
        );
    }

    #[test]
    fn a_run_of_mixed_text_keeps_the_containment_answer() {
        // The run question and the paragraph question are two different
        // questions, and both answers survive: this text holds a right-to-left
        // character, and its paragraph is left to right because it opens with
        // Latin.
        assert!(script::has_rtl(LATIN_THEN_ARABIC));
        assert!(!script::line_rtl(LATIN_THEN_ARABIC));
        assert!(script::has_rtl(ARABIC_THEN_LATIN));
        assert!(script::line_rtl(ARABIC_THEN_LATIN));
    }
}
