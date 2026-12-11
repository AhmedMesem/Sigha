use crate::model::*;
use crate::script;
use crate::util::{ensure_parent, Res};
use sigha_formats::zip_write::ZipWriter;
use std::io::Write;

const MIMETYPE: &str = "application/epub+zip";

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}

fn para(text: &str, tag: &str) -> String {
    let dir = if script::line_rtl(text) { " dir=\"rtl\"" } else { "" };
    format!("<{tag}{dir}>{}</{tag}>", esc(text).replace('\n', "<br/>"))
}

fn table_html(header: &Option<Vec<String>>, rows: &[Vec<String>], rtl: bool) -> String {
    
    let dir = if rtl { " dir=\"rtl\"" } else { "" };
    let mut s = format!("<table{dir}>");
    if let Some(h) = header {
        s.push_str("<thead><tr>");
        for c in h {
            s.push_str(&format!("<th>{}</th>", esc(c)));
        }
        s.push_str("</tr></thead>");
    }
    s.push_str("<tbody>");
    for r in rows {
        s.push_str("<tr>");
        for c in r {
            s.push_str(&format!("<td>{}</td>", esc(c).replace('\n', "<br/>")));
        }
        s.push_str("</tr>");
    }
    s.push_str("</tbody></table>");
    s
}

fn body_html(blocks: &[&Block]) -> String {
    let mut out = String::new();
    let mut list_open: Option<bool> = None;
    let close_list = |out: &mut String, open: &mut Option<bool>| {
        if let Some(ordered) = open.take() {
            out.push_str(if ordered { "</ol>" } else { "</ul>" });
        }
    };
    for b in blocks {
        match b {
            Block::Heading(level, i) => {
                close_list(&mut out, &mut list_open);
                let tag = format!("h{}", (*level).clamp(1, 6));
                out.push_str(&para(&text_of(i), &tag));
            }
            Block::Para(i) => {
                close_list(&mut out, &mut list_open);
                out.push_str(&para(&text_of(i), "p"));
            }
            Block::List { ordered, items } => {
                close_list(&mut out, &mut list_open);
                let tag = if *ordered { "ol" } else { "ul" };
                out.push_str(&format!("<{tag}>"));
                list_open = Some(*ordered);
                for (_level, i) in items {
                    out.push_str(&para(&text_of(i), "li"));
                }
            }
            Block::Code(c) => {
                close_list(&mut out, &mut list_open);
                out.push_str(&format!("<pre><code>{}</code></pre>", esc(c)));
            }
            Block::Quote(i) => {
                close_list(&mut out, &mut list_open);
                out.push_str(&format!("<blockquote>{}</blockquote>", para(&text_of(i), "p")));
            }
            Block::Table { header, rows, rtl, .. } => {
                close_list(&mut out, &mut list_open);
                
                let header: Option<Vec<String>> = header
                    .as_ref()
                    .map(|h| h.iter().map(|c| c.text.clone()).collect());
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|r| r.iter().map(|c| c.text.clone()).collect())
                    .collect();
                out.push_str(&table_html(&header, &rows, *rtl));
            }
            Block::Rule => {
                close_list(&mut out, &mut list_open);
                out.push_str("<hr/>");
            }
            Block::Image { alt, src, .. } => {
                close_list(&mut out, &mut list_open);
                out.push_str(&para(&format!("[image: {}] {}", alt, src), "p"));
            }
        }
    }
    close_list(&mut out, &mut list_open);
    out
}

const STYLE: &str = "body{font-family:serif;line-height:1.45;margin:1em}\
h1,h2,h3,h4,h5,h6{line-height:1.2}pre{font-family:monospace;white-space:pre-wrap}\
table{border-collapse:collapse}td,th{border:1px solid #999;padding:2px 6px}\
blockquote{margin:0 1em;font-style:italic;color:#444}";

fn xhtml(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\
         <head><title>{}</title><meta charset=\"utf-8\"/><style>{}</style></head>\
         <body>{}</body></html>",
        esc(title),
        STYLE,
        body
    )
}

fn sections(doc: &Doc) -> Vec<(String, Vec<&Block>)> {
    let mut out: Vec<(String, Vec<&Block>)> = Vec::new();
    let mut current: Vec<&Block> = Vec::new();
    let mut title = String::new();
    for b in &doc.blocks {
        if let Block::Heading(1, i) = b {
            let t = text_of(i);
            if !current.is_empty() || !out.is_empty() {
                out.push((title.clone(), std::mem::take(&mut current)));
            }
            title = t;
            continue;
        }
        current.push(b);
    }
    if !current.is_empty() || out.is_empty() {
        out.push((title, current));
    }
    out
}

fn identifier(title: &str, chapters: &[String]) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(title.as_bytes());
    for c in chapters {
        buf.push(0);
        buf.extend_from_slice(c.as_bytes());
    }
    let h = sigha_formats::pdf_crypt::sha2::sha256(&buf);
    let mut b = [0u8; 16];
    b.copy_from_slice(&h[..16]);
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("urn:uuid:{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn modified_stamp(t: Option<std::time::SystemTime>) -> String {
    let secs = t
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn opf(title: &str, chapters: usize, id: &str, modified: &str) -> String {
    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>",
    );
    let mut spine = String::new();
    for n in 1..=chapters {
        manifest.push_str(&format!(
            "<item id=\"c{n}\" href=\"chapter{n}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        ));
        spine.push_str(&format!("<itemref idref=\"c{n}\"/>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\">\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"id\">{}</dc:identifier>\
         <dc:title>{}</dc:title><dc:language>en</dc:language>\
         <meta property=\"dcterms:modified\">{}</meta>\
         </metadata>\
         <manifest>{}</manifest><spine>{}</spine></package>",
        id,
        esc(title),
        modified,
        manifest,
        spine
    )
}

fn nav_xhtml(title: &str, sections: &[(String, Vec<&Block>)]) -> String {
    let mut items = String::new();
    for (n, (heading, _)) in sections.iter().enumerate() {
        let label = if heading.trim().is_empty() { format!("Section {}", n + 1) } else { heading.clone() };
        items.push_str(&format!(
            "<li><a href=\"chapter{}.xhtml\">{}</a></li>",
            n + 1,
            esc(&label)
        ));
    }
    xhtml(
        title,
        &format!(
            "<nav epub:type=\"toc\" id=\"toc\"><h1>{}</h1><ol>{}</ol></nav>",
            esc(title),
            items
        ),
    )
}

const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

pub fn write(doc: &Doc, out: &str) -> Res<()> {
    write_modified(doc, out, None)
}

pub fn write_modified(doc: &Doc, out: &str, modified: Option<std::time::SystemTime>) -> Res<()> {
    ensure_parent(out)?;
    crate::util::write_new_with(out, |f| write_zip(doc, f, modified), crate::util::Stop::NONE)
}

fn write_zip(doc: &Doc, f: &mut std::fs::File, modified: Option<std::time::SystemTime>) -> Res<()> {
    let sections = sections(doc);
    let title = sections
        .iter()
        .map(|(t, _)| t.trim())
        .find(|t| !t.is_empty())
        .unwrap_or("Document")
        .to_string();
    let chapters: Vec<String> = sections
        .iter()
        .map(|(heading, blocks)| {
            let head = if heading.trim().is_empty() { String::new() } else { para(heading, "h1") };
            xhtml(&title, &format!("{}{}", head, body_html(blocks)))
        })
        .collect();
    let id = identifier(&title, &chapters);
    let mut zip = ZipWriter::new();
    zip.add_with("mimetype", MIMETYPE.as_bytes(), false)
        .map_err(|e| format!("zip mimetype: {}", e))?;
    zip.add("META-INF/container.xml", CONTAINER.as_bytes())
        .map_err(|e| format!("zip container: {}", e))?;
    zip.add("OEBPS/content.opf", opf(&title, sections.len(), &id, &modified_stamp(modified)).as_bytes())
        .map_err(|e| format!("zip opf: {}", e))?;
    zip.add("OEBPS/nav.xhtml", nav_xhtml(&title, &sections).as_bytes())
        .map_err(|e| format!("zip nav: {}", e))?;
    for (n, chapter) in chapters.iter().enumerate() {
        let name = format!("OEBPS/chapter{}.xhtml", n + 1);
        zip.add(&name, chapter.as_bytes())
            .map_err(|e| format!("zip {}: {}", name, e))?;
    }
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
        let out = std::env::temp_dir().join(format!("sigha-epub-dir-{}-{seq}.out", std::process::id()));
        let _ = std::fs::remove_file(&out);
        write(&doc, &out.to_string_lossy()).expect("the writer accepted the document");
        let text = sigha_formats::compat::read_part(&out.to_string_lossy(), "OEBPS/chapter1.xhtml")
            .expect("the written archive opens")
            .expect("the part is in it");
        let _ = std::fs::remove_file(&out);
        text
    }

    #[test]
    fn a_paragraph_that_opens_in_arabic_is_written_right_to_left() {
        let out = written(ARABIC_THEN_LATIN);
        assert!(
            out.contains("dir=\"rtl\""),
            "the paragraph was written left to right: {}",
            out
        );
    }

    #[test]
    fn a_paragraph_that_opens_in_latin_is_not_turned_around() {
        let out = written(LATIN_THEN_ARABIC);
        assert!(
            !out.contains("dir=\"rtl\""),
            "a paragraph that opens in Latin was written right to left: {}",
            out
        );
    }
}
