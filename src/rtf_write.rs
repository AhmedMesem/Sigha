use crate::model::*;
use crate::util::Res;

pub fn to_rtf(doc: &Doc) -> Vec<u8> {
    let mut out = String::from(
        "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fnil\\fcharset0 Calibri;}{\\f1\\fmodern\\fcharset0 Consolas;}}\\viewkind4\\uc1\n",
    );
    
    out.push_str(
        "{\\stylesheet{\\s1 heading 1;}{\\s2 heading 2;}{\\s3 heading 3;}{\\s4 heading 4;}}\n",
    );
    
    out.push_str(
        "{\\*\\listtable{\\list\\listtemplateid1{\\listlevel\\levelnfc23\\levelnfcn23\\leveljc0\\levelfollow0\\levelstartat1\\levelspace0\\levelindent0{\\leveltext\\'01\\u8226 ?;}{\\levelnumbers;}\\f0\\fs24}\\listid1}",
    );
    out.push_str(
        "{\\list\\listtemplateid2{\\listlevel\\levelnfc0\\levelnfcn0\\leveljc0\\levelfollow0\\levelstartat1\\levelspace0\\levelindent0{\\leveltext\\'02\\'00.;}{\\levelnumbers\\'01;}\\f0\\fs24}\\listid2}}\n",
    );
    out.push_str(
        "{\\*\\listoverridetable{\\listoverride\\listid1\\listoverridecount0\\ls1}{\\listoverride\\listid2\\listoverridecount0\\ls2}}\n",
    );
    if let Some(title) = &doc.title
        && !title.trim().is_empty() {
            out.push_str("\\pard\\plain\\qc\\b\\fs32 ");
            esc_into(&mut out, title);
            out.push_str("\\b0\\par\n");
        }
    let mut last_was_table = false;
    for block in &doc.blocks {
        let is_table = matches!(block, Block::Table { .. });
        // Two tables written back to back read as one table, because nothing
        // between them says where the first one ended. An empty paragraph is
        // that boundary, and it is what the source documents have.
        if is_table && last_was_table {
            out.push_str("\\pard\\plain\\fs24 \\par\n");
        }
        last_was_table = is_table;
        block_rtf(&mut out, block);
    }
    out.push_str("}\n");
    out.into_bytes()
}

pub fn write(doc: &Doc, path: &str) -> Res<()> {
    let bytes = to_rtf(doc);
    crate::util::ensure_parent(path)?;
    crate::util::write_new(path, &bytes)
}

fn block_rtf(out: &mut String, block: &Block) {
    match block {
        Block::Heading(level, inlines) => {
            
            let size = match level {
                1 => 32,
                2 => 28,
                3 => 24,
                _ => 22,
            };
            out.push_str(&format!("\\pard\\plain\\s{level}\\sb240\\sa120\\b\\fs{size} "));
            inlines_rtf(out, inlines);
            out.push_str("\\b0\\fs24\\par\n");
        }
        Block::Para(inlines) => {
            out.push_str("\\pard\\plain\\sa120\\fs24 ");
            inlines_rtf(out, inlines);
            out.push_str("\\par\n");
        }
        Block::List { ordered, items } => {
            for (n, (depth, inlines)) in items.iter().enumerate() {
                let indent = 720 * (*depth as i32 + 1);
                let ls = if *ordered { 2 } else { 1 };
                
                let marker =
                    if *ordered { format!("{}.", n + 1) } else { "\\u8226?".to_string() };
                out.push_str(&format!(
                    "{{\\listtext\\pard\\plain\\f0\\fs24 {marker} }}\\pard\\plain\\ls{ls}\\ilvl{depth}\\sa60\\li{indent}\\fi-360\\tx{indent} "
                ));
                inlines_rtf(out, inlines);
                out.push_str("\\par\n");
            }
        }
        Block::Code(code) => {
            for line in code.lines() {
                out.push_str("\\pard\\plain\\f1\\fs20\\li360 ");
                esc_into(out, line);
                out.push_str("\\par\n");
            }
            if code.is_empty() {
                out.push_str("\\pard\\plain\\f1\\fs20\\li360 \\par\n");
            }
        }
        Block::Quote(inlines) => {
            out.push_str("\\pard\\plain\\li720\\sa120\\i ");
            inlines_rtf(out, inlines);
            out.push_str("\\i0\\par\n");
        }
        Block::Table { header, rows, rtl, .. } => table_rtf(out, header.as_deref(), rows, *rtl),
        Block::Rule => out.push_str("\\pard\\plain\\brdrb\\brdrs\\brdrw10\\brsp20 \\par\n"),
        Block::Image { alt, src, .. } => {
            out.push_str("\\pard\\plain\\sa120\\i ");
            esc_into(out, &format!("[image: {}] ({})", alt, src));
            out.push_str("\\i0\\par\n");
        }
    }
}

fn inlines_rtf(out: &mut String, inlines: &[Inline]) {
    for i in inlines {
        if i.bold {
            out.push_str("\\b ");
        }
        if i.italic {
            out.push_str("\\i ");
        }
        if i.code {
            out.push_str("\\f1 ");
        }
        // A target that is not safe to write as a hyperlink is written as plain text instead.
        match i.link.as_deref().filter(|url| crate::formats::link::is_safe_href(url)) {
            Some(url) => {
                out.push_str("{\\field{\\*\\fldinst HYPERLINK \"");
                esc_into(out, url);
                out.push_str("\"}{\\fldrslt ");
                esc_into(out, &i.text);
                out.push_str("}}");
            }
            None => esc_into(out, &i.text),
        }
        if i.code {
            out.push_str("\\f0 ");
        }
        if i.italic {
            out.push_str("\\i0 ");
        }
        if i.bold {
            out.push_str("\\b0 ");
        }
    }
}

fn table_rtf(out: &mut String, header: Option<&[Cell]>, rows: &[Vec<Cell>], rtl: bool) {
    // A row is written with the cells it has. RTF gives every row its own
    // \\trowd and its own cell edges, so padding a short row out to the widest
    // row in the table invents cells the document never had: 40 cells came back
    // as 58 that way.
    let rtl_row = if rtl { "\\rtlrow" } else { "" };
    let row = |out: &mut String, cells: &[Cell], bold: bool| {
        let columns = cells.len();
        if columns == 0 {
            return;
        }
        let width = 9360 / columns as i32;
        out.push_str("\\trowd\\trgaph108\\trleft0");
        out.push_str(rtl_row);
        for c in 1..=columns {
            out.push_str(&format!("\\cellx{}", width * c as i32));
        }
        out.push('\n');
        for cell in cells {
            out.push_str("\\pard\\intbl\\plain\\fs24 ");
            if bold {
                out.push_str("\\b ");
            }
            esc_into(out, &cell.text);
            if bold {
                out.push_str("\\b0 ");
            }
            out.push_str("\\cell ");
        }
        out.push_str("\\row\n");
    };
    if let Some(h) = header
        && !h.is_empty() {
            row(out, h, true);
        }
    for r in rows {
        row(out, r, false);
    }
}

fn esc_into(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            '\r' => {}
            '\t' => out.push_str("\\tab "),
            c if (c as u32) < 0x80 => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{}?", *unit as i16));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, Doc, Inline};

    fn doc_with_link(target: &str) -> Doc {
        let mut i = Inline::new("click");
        i.link = Some(target.to_string());
        Doc { title: None, blocks: vec![Block::Para(vec![i])], date1904: false }
    }

    #[test]
    fn a_safe_target_is_written_as_a_hyperlink_field() {
        let out = String::from_utf8(to_rtf(&doc_with_link("https://example.com"))).unwrap_or_default();
        assert!(out.contains("HYPERLINK \"https://example.com\""), "the link was dropped");
    }

    #[test]
    fn a_target_that_is_not_safe_is_written_as_plain_text() {
        let out = String::from_utf8(to_rtf(&doc_with_link("javascript:alert(1)"))).unwrap_or_default();
        assert!(!out.contains("HYPERLINK"), "an unsafe target reached the rtf");
        assert!(out.contains("click"), "the text was lost with the link");
    }
}
