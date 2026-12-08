


use crate::model::*;
use crate::script;
use crate::util::{ensure_parent, Res};
use crate::formats::zip_write::ZipWriter;
use std::io::Write;

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}

fn run_xml(text: &str, bold: bool, rtl: bool) -> String {
    run_fmt(text, bold, false, false, rtl)
}





fn run_fmt(text: &str, bold: bool, italic: bool, code: bool, rtl: bool) -> String {
    let mut rpr = String::new();
    if bold {
        rpr.push_str("<w:b/>");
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
    t = t.replace('\n', "</w:t></w:r><w:r><w:br/></w:r><w:r><w:t xml:space=\"preserve\">");
    format!(
        "<w:r><w:rPr>{}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
        rpr, t
    )
}




fn inline_runs_xml(inl: &[Inline], bold: bool) -> String {
    if inl.is_empty() {
        return run_xml("", bold, false);
    }
    let mut s = String::new();
    for i in inl {
        s.push_str(&run_fmt(&i.text, bold || i.bold, i.italic, i.code, script::is_rtl_text(&i.text)));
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
    let rtl = script::is_rtl_text(text);
    format!(
        "<w:p><w:pPr>{}</w:pPr>{}</w:p>",
        ppr_xml(rtl, style, indent),
        run_xml(text, bold, rtl)
    )
}



fn para_runs_xml(inl: &[Inline], style: Option<&str>, bold: bool, indent: i32) -> String {
    let rtl = script::is_rtl_text(&inline_text(inl));
    format!(
        "<w:p><w:pPr>{}</w:pPr>{}</w:p>",
        ppr_xml(rtl, style, indent),
        inline_runs_xml(inl, bold)
    )
}

fn inline_text(inl: &[Inline]) -> String {
    text_of(inl)
}

fn table_xml(header: &Option<Vec<String>>, rows: &[Vec<String>]) -> String {
    let cols = header
        .as_ref()
        .map(|h| h.len())
        .unwrap_or(0)
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(1))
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
    let mut emit = |cells: &[String], bold: bool| {
        s.push_str("<w:tr>");
        for c in 0..cols {
            let txt = cells.get(c).cloned().unwrap_or_default();
            s.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
                width,
                para_xml(&txt, None, bold, 0)
            ));
        }
        s.push_str("</w:tr>");
    };
    if let Some(h) = header {
        emit(h, true);
    }
    for r in rows {
        emit(r, false);
    }
    s.push_str("</w:tbl>");
    s
}

fn document_xml(doc: &Doc) -> String {
    let mut body = String::new();
    for b in &doc.blocks {
        match b {
            Block::Heading(level, i) => {
                body.push_str(&para_runs_xml(
                    i,
                    Some(&format!("Heading{}", (*level).clamp(1, 6))),
                    true,
                    0,
                ));
            }
            Block::Para(i) => body.push_str(&para_runs_xml(i, None, false, 0)),
            Block::List { ordered, items } => {
                let mut n = 0;
                for (level, i) in items {
                    n += 1;
                    let marker = if *ordered {
                        format!("{}. ", n)
                    } else {
                        "\u{2022} ".to_string()
                    };
                    let text = format!("{}{}", marker, inline_text(i));
                    body.push_str(&para_xml(
                        &text,
                        Some("ListParagraph"),
                        false,
                        360 + (*level as i32) * 360,
                    ));
                }
            }
            Block::Code(c) => {
                for line in c.lines() {
                    body.push_str(&para_xml(line, Some("CodeBlock"), false, 360));
                }
            }
            Block::Quote(i) => body.push_str(&para_runs_xml(i, Some("Quote"), false, 360)),
            Block::Table { header, rows, .. } => {
                let (h, r) = Block::table_text(header, rows);
                body.push_str(&table_xml(&h, &r))
            }
            Block::Rule => body.push_str("<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"AAAAAA\"/></w:pBdr></w:pPr></w:p>"),
            Block::Image { alt, src, .. } => {
                body.push_str(&para_xml(&format!("[image: {}] {}", alt, src), Some("Quote"), false, 0))
            }
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/></w:sectPr></w:body></w:document>",
        body
    )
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
    
    crate::util::write_atomic_with(out, |f| write_zip(doc, f))
}

fn write_zip(doc: &Doc, f: &mut std::fs::File) -> Res<()> {
    
    
    
    let mut zip = ZipWriter::new();
    let parts: [(&str, &str); 5] = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("word/_rels/document.xml.rels", DOC_RELS),
        ("word/styles.xml", STYLES),
        ("word/document.xml", ""),
    ];
    for (name, content) in parts {
        let body = if name == "word/document.xml" {
            document_xml(doc)
        } else {
            content.to_string()
        };
        zip.add(name, body.as_bytes())
            .map_err(|e| format!("zip {}: {}", name, e))?;
    }
    let bytes = zip.finish().map_err(|e| format!("zip finish: {}", e))?;
    f.write_all(&bytes)
        .map_err(|e| format!("zip write: {}", e))?;
    Ok(())
}

