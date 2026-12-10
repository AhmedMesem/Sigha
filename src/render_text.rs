use crate::model::*;

fn title_is_duplicate(doc: &Doc) -> bool {
    match (&doc.title, doc.blocks.first()) {
        (Some(t), Some(Block::Heading(_, i))) => text_of(i).trim() == t.trim(),
        _ => false,
    }
}

fn names_as_headings(doc: &Doc) -> bool {
    doc.blocks.iter().filter(|b| matches!(b, Block::Table { name: Some(_), .. })).count() > 1
}

/// True when the document already says this name in a heading of its own, as a
/// workbook does for every sheet. Saying it again above the table would put the
/// same line twice in the reader's face.
fn name_already_a_heading(doc: &Doc, name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && doc
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Heading(_, i) if text_of(i).trim() == n))
}

pub fn to_txt(doc: &Doc) -> String {
    let mut out = String::new();
    if let Some(t) = doc.title.as_ref().filter(|_| !title_is_duplicate(doc)) {
        out.push_str(t);
        out.push_str("\n\n");
    }
    
    let mut ordered_run: u64 = 0;
    for b in &doc.blocks {
        if !matches!(b, Block::List { .. }) {
            ordered_run = 0;
        }
        match b {
            Block::Heading(_, i) => {
                out.push_str(text_of(i).trim());
                out.push_str("\n\n");
            }
            Block::Para(i) => {
                out.push_str(text_of(i).trim());
                out.push_str("\n\n");
            }
            Block::List { ordered, items } => {
                for (level, i) in items {
                    
                    out.push_str(&"  ".repeat(*level as usize));
                    if *ordered {
                        ordered_run += 1;
                        out.push_str(&format!("{}. ", ordered_run));
                    } else {
                        out.push_str("- ");
                    }
                    out.push_str(text_of(i).trim());
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Code(c) => {
                out.push_str(c);
                out.push_str("\n\n");
            }
            Block::Quote(i) => {
                for line in text_of(i).lines() {
                    out.push_str("> ");
                    out.push_str(line);
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Table { header, rows, name, .. } => {
                if let Some(n) = name
                    .as_deref()
                    .filter(|n| names_as_headings(doc) && !name_already_a_heading(doc, n))
                {
                    out.push_str(n.trim());
                    out.push_str("\n\n");
                }
                let (header, rows) = Block::table_text(header, rows);
                if let Some(h) = header {
                    out.push_str(&h.join("\t"));
                    out.push('\n');
                }
                for r in rows {
                    out.push_str(&r.join("\t"));
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Rule => {
                out.push_str("----------------------------------------\n\n");
            }
            Block::Image { alt, src, .. } => {
                out.push_str(&format!("[image: {}] ({})\n\n", alt, src));
            }
        }
    }
    // A document with nothing in it writes nothing: a single newline is still a byte the file
    // did not have, and it made an empty text file grow on every pass.
    let body = out.trim_end();
    if body.is_empty() {
        return String::new();
    }
    let mut s = body.to_string();
    s.push('\n');
    s
}

pub fn to_md(doc: &Doc) -> String {
    let mut out = String::new();
    if let Some(t) = doc.title.as_ref().filter(|_| !title_is_duplicate(doc)) {
        out.push_str(&format!("# {}\n\n", t));
    }
    
    let mut ordered_run: u64 = 0;
    for b in &doc.blocks {
        if !matches!(b, Block::List { .. }) {
            ordered_run = 0;
        }
        match b {
            Block::Heading(level, i) => {
                out.push_str(&format!(
                    "{} {}\n\n",
                    "#".repeat((*level).clamp(1, 6) as usize),
                    md_inline_plain(i).trim()
                ));
            }
            Block::Para(i) => {
                out.push_str(md_inline(i).trim());
                out.push_str("\n\n");
            }
            Block::List { items, .. } => {
                for (level, i) in items {
                    out.push_str(&"  ".repeat(*level as usize));
                    let ordered = matches!(b, Block::List { ordered: true, .. });
                    if ordered {
                        ordered_run += 1;
                        out.push_str(&format!("{}. ", ordered_run));
                    } else {
                        out.push_str("- ");
                    }
                    out.push_str(md_inline(i).trim());
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Code(c) => {
                out.push_str("```\n");
                out.push_str(c);
                out.push_str("\n```\n\n");
            }
            Block::Quote(i) => {
                out.push_str("> ");
                out.push_str(md_inline(i).trim());
                out.push_str("\n\n");
            }
            Block::Table { header, rows, name, .. } => {
                if let Some(n) = name
                    .as_deref()
                    .filter(|n| names_as_headings(doc) && !name_already_a_heading(doc, n))
                {
                    out.push_str(&format!("## {}\n\n", n.trim()));
                }
                let cols = header
                    .as_ref()
                    .map(|h| h.len())
                    .unwrap_or_else(|| rows.iter().map(|r| r.len()).max().unwrap_or(1))
                    .max(1);
                
                // A sheet has no header row of its own, and inventing one
                // says something about the data that the file never said. With
                // no header the rows are written as they are, no separator
                // row above them.
                if header.is_some() {
                    out.push_str("| ");
                    for c in 0..cols {
                        let cell =
                            header.as_ref().and_then(|h| h.get(c)).map(|s| s.text.as_str()).unwrap_or("");
                        out.push_str(&esc_cell(cell));
                        out.push_str(" | ");
                    }
                    out.push('\n');
                    out.push('|');
                    for _ in 0..cols {
                        out.push_str(" --- |");
                    }
                    out.push('\n');
                }
                for r in rows {
                    out.push_str("| ");
                    for c in 0..cols {
                        out.push_str(&esc_cell(r.get(c).map(|s| s.text.as_str()).unwrap_or("")));
                        out.push_str(" | ");
                    }
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Rule => out.push_str("---\n\n"),
            Block::Image { alt, src, .. } => {
                out.push_str(&format!("![{}]({})\n\n", alt, src));
            }
        }
    }
    let mut s = out.trim_end().to_string();
    s.push('\n');
    s
}

fn md_inline_plain(inl: &[Inline]) -> String {
    let mut out = String::new();
    for i in inl {
        out.push_str(&i.text);
    }
    out
}

fn esc_cell(s: &str) -> String {
    // A markdown table cell holds one line. A cell whose paragraphs the reader
    // kept apart gets a visible separator rather than being joined with a space
    // into one run of words nobody can split back apart.
    s.replace('|', "\\|").replace('\n', " · ")
}

fn md_inline(inl: &[Inline]) -> String {
    let mut out = String::new();
    for i in inl {
        let mut t = i.text.clone();
        if i.code {
            t = format!("`{}`", t);
        }
        if i.bold {
            t = format!("**{}**", t);
        }
        if i.italic {
            t = format!("*{}*", t);
        }
        if let Some(l) = &i.link {
            t = format!("[{}]({})", t, l);
        }
        out.push_str(&t);
    }
    out
}

pub fn to_html(doc: &Doc) -> String {
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html dir=\"auto\">\n<head>\n<meta charset=\"utf-8\">\n");
    if let Some(t) = doc.title.as_ref().filter(|_| !title_is_duplicate(doc)) {
        out.push_str(&format!("<title>{}</title>\n", crate::util::xml_esc(t)));
    }
    out.push_str("<style>\nbody{font-family:system-ui,'Noto Naskh Arabic',serif;max-width:46em;margin:2em auto;padding:0 1em;line-height:1.6}\ntable{border-collapse:collapse}\ntd,th{border:1px solid #bbb;padding:4px 8px}\npre{background:#f4f4f4;padding:10px;overflow:auto}\nblockquote{border-inline-start:3px solid #ccc;margin-inline-start:0;padding-inline-start:1em;color:#444}\n</style>\n</head>\n<body>\n");
    if let Some(t) = doc.title.as_ref().filter(|_| !title_is_duplicate(doc)) {
        out.push_str(&format!("<h1>{}</h1>\n", crate::util::xml_esc(t)));
    }
    
    let mut lists: Vec<OpenList> = Vec::new();
    for b in &doc.blocks {
        if !matches!(b, Block::List { .. }) {
            close_lists(&mut lists, &mut out);
        }
        match b {
            Block::Heading(level, i) => {
                let l = (*level).clamp(1, 6);
                out.push_str(&format!("<h{l}>{}</h{l}>\n", html_inline(i)));
            }
            Block::Para(i) => {
                out.push_str(&format!("<p>{}</p>\n", html_inline(i)));
            }
            Block::List { ordered, items } => {
                let tag = if *ordered { "ol" } else { "ul" };
                for (level, i) in items {
                    let lvl = (*level as usize).min(5);
                    while lists.len() > lvl + 1 {
                        close_one(&mut lists, &mut out);
                    }
                    while lists.len() <= lvl {
                        if lists.last().map(|l| l.li_open.is_some()).unwrap_or(false) {
                            out.push('\n');
                        }
                        
                        let ind = "  ".repeat(2 * lists.len());
                        out.push_str(&format!("{ind}<{tag}>\n"));
                        if let Some(l) = lists.last_mut()
                            && l.li_open == Some(LiOpen::AfterText) {
                                l.li_open = Some(LiOpen::AfterList);
                            }
                        lists.push(OpenList { tag, li_open: None });
                    }
                    close_item(&mut lists, &mut out);
                    let ind = "  ".repeat(2 * lists.len() - 1);
                    out.push_str(&format!("{ind}<li>{}", html_inline(i)));
                    if let Some(l) = lists.last_mut() {
                        l.li_open = Some(LiOpen::AfterText);
                    }
                }
            }
            Block::Code(c) => {
                out.push_str(&format!("<pre><code>{}</code></pre>\n", crate::util::xml_esc(c)));
            }
            Block::Quote(i) => {
                out.push_str(&format!("<blockquote>{}</blockquote>\n", html_inline(i)));
            }
            Block::Table { header, rows, name, .. } => {
                if let Some(n) = name
                    .as_deref()
                    .filter(|n| names_as_headings(doc) && !name_already_a_heading(doc, n))
                {
                    out.push_str(&format!("<h2>{}</h2>\n", crate::util::xml_esc(n.trim())));
                }
                let (header, rows) = Block::table_text(header, rows);
                out.push_str("<table>\n");
                if let Some(h) = header {
                    out.push_str("<tr>");
                    for c in h {
                        out.push_str(&format!("<th>{}</th>", crate::util::xml_esc(&c)));
                    }
                    out.push_str("</tr>\n");
                }
                for r in rows {
                    out.push_str("<tr>");
                    for c in r {
                        out.push_str(&format!("<td>{}</td>", crate::util::xml_esc(&c)));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Block::Rule => out.push_str("<hr>\n"),
            Block::Image { alt, src, .. } => {
                out.push_str(&format!("<p><img src=\"{}\" alt=\"{}\"></p>\n", crate::util::xml_esc(src), crate::util::xml_esc(alt)));
            }
        }
    }
    close_lists(&mut lists, &mut out);
    out.push_str("</body>\n</html>\n");
    out
}

struct OpenList {
    tag: &'static str,
    
    li_open: Option<LiOpen>,
}

#[derive(Clone, Copy, PartialEq)]
enum LiOpen {
    AfterText,
    AfterList,
}

fn close_item(lists: &mut Vec<OpenList>, out: &mut String) {
    let Some(l) = lists.last_mut() else { return };
    match l.li_open.take() {
        Some(LiOpen::AfterText) => out.push_str("</li>\n"),
        Some(LiOpen::AfterList) => {
            let ind = "  ".repeat(2 * lists.len() - 1);
            out.push_str(&format!("{ind}</li>\n"));
        }
        None => {}
    }
}

fn close_one(lists: &mut Vec<OpenList>, out: &mut String) {
    if let Some(l) = lists.pop() {
        match l.li_open {
            Some(LiOpen::AfterText) => out.push_str("</li>\n"),
            Some(LiOpen::AfterList) => {
                let ind = "  ".repeat(2 * lists.len() + 1);
                out.push_str(&format!("{ind}</li>\n"));
            }
            None => {}
        }
        let ind = "  ".repeat(2 * lists.len());
        out.push_str(&format!("{ind}</{}>\n", l.tag));
    }
}

fn close_lists(lists: &mut Vec<OpenList>, out: &mut String) {
    while !lists.is_empty() {
        close_one(lists, out);
    }
}

fn html_inline(inl: &[Inline]) -> String {
    let mut out = String::new();
    for i in inl {
        let mut t = crate::util::xml_esc(&i.text).replace('\n', "<br>");
        if i.code {
            t = format!("<code>{}</code>", t);
        }
        if i.bold {
            t = format!("<strong>{}</strong>", t);
        }
        if i.italic {
            t = format!("<em>{}</em>", t);
        }
        if let Some(l) = &i.link {
            t = format!("<a href=\"{}\">{}</a>", crate::util::xml_esc(l), t);
        }
        out.push_str(&t);
    }
    out
}
