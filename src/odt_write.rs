use crate::model::*;
use crate::script;
use crate::util::{ensure_parent, Res};
use sigha_formats::zip_write::ZipWriter;
use std::io::Write;

const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}

fn para(text: &str, style: Option<&str>, rtl: bool) -> String {
    let style_name = match (style, rtl) {
        (Some(s), true) => format!("{s}R"),
        (Some(s), false) => s.to_string(),
        (None, true) => "P-rtl".to_string(),
        (None, false) => "P".to_string(),
    };
    let mut body = String::new();
    let mut first = true;
    for line in text.split('\n') {
        if !first {
            body.push_str("<text:line-break/>");
        }
        first = false;
        body.push_str(&esc(line));
    }
    format!("<text:p text:style-name=\"{}\">{}</text:p>", style_name, body)
}

fn table_xml(header: &Option<Vec<String>>, rows: &[Vec<String>], rtl: bool) -> String {
    let cols = header
        .as_ref()
        .map(|h| h.len())
        .unwrap_or(0)
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(1))
        .max(1);
    
    let style = if rtl { "T-rtl" } else { "T" };
    let mut s = format!("<table:table table:name=\"Table\" table:style-name=\"{style}\">");
    s.push_str(&format!("<table:table-column table:number-columns-repeated=\"{cols}\"/>"));
    let mut emit = |cells: &[String]| {
        s.push_str("<table:table-row>");
        for c in 0..cols {
            let txt = cells.get(c).cloned().unwrap_or_default();
            let rtl = script::line_rtl(&txt);
            s.push_str(&format!(
                "<table:table-cell office:value-type=\"string\">{}</table:table-cell>",
                para(&txt, None, rtl)
            ));
        }
        s.push_str("</table:table-row>");
    };
    if let Some(h) = header {
        emit(h);
    }
    for r in rows {
        emit(r);
    }
    s.push_str("</table:table>");
    s
}

fn content_xml(doc: &Doc) -> String {
    let mut body = String::new();
    for b in &doc.blocks {
        match b {
            Block::Heading(level, i) => {
                let text = text_of(i);
                let rtl = script::line_rtl(&text);
                let style = if rtl { " text:style-name=\"P-rtl\"" } else { "" };
                body.push_str(&format!(
                    "<text:h text:outline-level=\"{}\"{}>{}</text:h>",
                    (*level).clamp(1, 6),
                    style,
                    esc(&text)
                ));
            }
            Block::Para(i) => {
                let text = text_of(i);
                body.push_str(&para(&text, None, script::line_rtl(&text)));
            }
            Block::List { ordered, items } => {
                let style = if *ordered { "L-number" } else { "L-bullet" };
                body.push_str(&format!("<text:list text:style-name=\"{}\">", style));
                for (_level, i) in items {
                    let text = text_of(i);
                    body.push_str(&format!(
                        "<text:list-item>{}</text:list-item>",
                        para(&text, None, script::line_rtl(&text))
                    ));
                }
                body.push_str("</text:list>");
            }
            Block::Code(c) => {
                for line in c.lines() {
                    body.push_str(&para(line, Some("Pre"), false));
                }
            }
            Block::Quote(i) => {
                let text = text_of(i);
                body.push_str(&para(&text, Some("Quote"), script::line_rtl(&text)));
            }
            Block::Table { header, rows, rtl, .. } => {
                
                let header: Option<Vec<String>> = header
                    .as_ref()
                    .map(|h| h.iter().map(|c| c.text.clone()).collect());
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|r| r.iter().map(|c| c.text.clone()).collect())
                    .collect();
                body.push_str(&table_xml(&header, &rows, *rtl));
            }
            Block::Rule => body.push_str(&para("", Some("Rule"), false)),
            Block::Image { alt, src, .. } => {
                body.push_str(&para(&format!("[image: {}] {}", alt, src), Some("Quote"), false))
            }
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-content \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
         office:version=\"1.2\">\
         <office:automatic-styles>{}</office:automatic-styles>\
         <office:body><office:text>{}</office:text></office:body></office:document-content>",
        AUTOMATIC_STYLES, body
    )
}

const AUTOMATIC_STYLES: &str = r##"<style:style style:name="P" style:family="paragraph"><style:paragraph-properties fo:text-align="start"/></style:style>
<style:style style:name="P-rtl" style:family="paragraph"><style:paragraph-properties fo:text-align="right" style:writing-mode="rl-tb"/></style:style>
<style:style style:name="PreR" style:family="paragraph"><style:paragraph-properties fo:text-align="right" style:writing-mode="rl-tb"/></style:style>
<style:style style:name="Pre" style:family="paragraph"><style:text-properties style:font-name="DejaVu Sans Mono" fo:font-size="9pt"/></style:style>
<style:style style:name="Quote" style:family="paragraph"><style:paragraph-properties fo:margin-left="0.5cm" fo:border-left="0.05pt solid #cccccc" fo:padding-left="0.2cm"/><style:text-properties fo:font-style="italic" fo:color="#444444"/></style:style>
<style:style style:name="QuoteR" style:family="paragraph"><style:paragraph-properties fo:margin-right="0.5cm" fo:border-right="0.05pt solid #cccccc" fo:padding-right="0.2cm" style:writing-mode="rl-tb"/><style:text-properties fo:font-style="italic" fo:color="#444444"/></style:style>
<style:style style:name="Rule" style:family="paragraph"><style:paragraph-properties fo:border-bottom="0.05pt solid #aaaaaa"/></style:style>
<style:style style:name="RuleR" style:family="paragraph"><style:paragraph-properties fo:border-bottom="0.05pt solid #aaaaaa" style:writing-mode="rl-tb"/></style:style>
<style:style style:name="T" style:family="table"><style:table-properties style:writing-mode="lr-tb"/></style:style>
<style:style style:name="T-rtl" style:family="table"><style:table-properties style:writing-mode="rl-tb"/></style:style>
<style:style style:name="L-bullet" style:family="list"><style:list-level-properties/><style:text-properties/><style:paragraph-properties fo:margin-left="0.5cm"/></style:style>
<style:style style:name="L-number" style:family="list"><style:list-level-properties/><style:paragraph-properties fo:margin-left="0.5cm"/></style:style>"##;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/>
<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#;

pub fn write(doc: &Doc, out: &str) -> Res<()> {
    ensure_parent(out)?;
    crate::util::write_new_with(out, |f| write_zip(doc, f), crate::util::Stop::NONE)
}

fn write_zip(doc: &Doc, f: &mut std::fs::File) -> Res<()> {
    let mut zip = ZipWriter::new();
    
    zip.add_with("mimetype", MIMETYPE.as_bytes(), false)
        .map_err(|e| format!("zip mimetype: {}", e))?;
    zip.add("META-INF/manifest.xml", MANIFEST.as_bytes())
        .map_err(|e| format!("zip manifest: {}", e))?;
    zip.add("content.xml", content_xml(doc).as_bytes())
        .map_err(|e| format!("zip content: {}", e))?;
    let bytes = zip.finish().map_err(|e| format!("zip finish: {}", e))?;
    f.write_all(&bytes).map_err(|e| format!("zip write: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod direction_tests {
    use super::*;
    use crate::model::{Block, Doc, Inline};

    /// A paragraph that opens with an Arabic letter is laid out on the right,
    /// whatever follows it (UAX #9 rule P2). The sample is the shape that was
    /// written on the wrong side: the Latin letters outnumber the Arabic one,
    /// and the count this asked used to say left.
    const ARABIC_THEN_LATIN: &str = "\u{62a}\u{642}\u{631}\u{64a}\u{631} final report 2026.pdf";
    const LATIN_THEN_ARABIC: &str = "hello \u{645}\u{631}\u{62d}\u{628}\u{627}";

    fn written(paragraph: &str) -> String {
        let doc = Doc {
            title: None,
            blocks: vec![Block::Para(vec![Inline::new(paragraph)])],
            date1904: false,
        };
        // One name per call: both tests in this module write a document here,
        // the harness runs them on threads of one process, and a name keyed by
        // the pid alone is written by one test and removed by the other.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let out = std::env::temp_dir().join(format!("sigha-odt-dir-{}-{seq}.out", std::process::id()));
        let _ = std::fs::remove_file(&out);
        write(&doc, &out.to_string_lossy()).expect("the writer accepted the document");
        let text = sigha_formats::compat::read_part(&out.to_string_lossy(), "content.xml")
            .expect("the written archive opens")
            .expect("the part is in it");
        let _ = std::fs::remove_file(&out);
        text
    }

    /// The style of the paragraph element that carries this text. The styles
    /// section defines both styles whether or not a paragraph uses them, so the
    /// question is which one the paragraph itself names.
    fn para_style(xml: &str, needle: &str) -> String {
        let at = xml.find(needle).expect("the paragraph text is in the part");
        let before = &xml[..at];
        let open = before.rfind("<text:p").expect("a paragraph opens before it");
        let elem = &before[open..];
        let name_at = elem.find("text:style-name=\"").expect("the paragraph names a style");
        let rest = &elem[name_at + "text:style-name=\"".len()..];
        rest[..rest.find('"').expect("the style name closes")].to_string()
    }

    #[test]
    fn a_paragraph_that_opens_in_arabic_is_written_right_to_left() {
        let out = written(ARABIC_THEN_LATIN);
        assert_eq!(
            para_style(&out, "final report"),
            "P-rtl",
            "the paragraph was written left to right"
        );
    }

    #[test]
    fn a_paragraph_that_opens_in_latin_is_not_turned_around() {
        let out = written(LATIN_THEN_ARABIC);
        assert_ne!(
            para_style(&out, "hello"),
            "P-rtl",
            "a paragraph that opens in Latin was written right to left"
        );
    }
}
