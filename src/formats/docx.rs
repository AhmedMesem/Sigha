






use crate::formats::opc::{self, Package};
use crate::formats::xml::{El, Node};


const CELL_SEP: char = '\t';

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DocxText {
    pub body: String,
    pub footnotes: Vec<String>,
    pub endnotes: Vec<String>,
}

impl DocxText {
    
    pub fn to_text(&self) -> String {
        let mut s = self.body.clone();
        for (label, notes) in [("Footnotes", &self.footnotes), ("Endnotes", &self.endnotes)] {
            if !notes.is_empty() {
                s.push_str(&format!("\n\n{label}\n"));
                for (i, n) in notes.iter().enumerate() {
                    s.push_str(&format!("{}. {}\n", i + 1, n));
                }
            }
        }
        s.trim_end().to_string()
    }
}

pub fn extract(pkg: &mut Package<'_>) -> Result<DocxText, opc::Error> {
    let main = match pkg.main_part()? {
        Some(m) => m,
        None if pkg.has("word/document.xml") => "word/document.xml".to_string(),
        None => return Err(opc::Error::Missing("word/document.xml".into())),
    };
    let rels = pkg.rels(&main)?;
    let doc = pkg.xml(&main)?.ok_or_else(|| opc::Error::Missing(main.clone()))?;
    let mut text = DocxText::default();
    if let Some(body) = doc.child("body") {
        text.body = blocks(body.children.iter()).trim_end().to_string();
    }
    for (kind, tag, into) in [("footnotes", "footnote", &mut text.footnotes), ("endnotes", "endnote", &mut text.endnotes)] {
        let Some(rel) = rels.first(kind) else { continue };
        let Some(part) = pkg.xml(&rel.target)? else { continue };
        for note in part.elements().filter(|e| e.local() == tag) {
            
            if matches!(note.attr("type"), Some("separator" | "continuationSeparator" | "continuationNotice")) {
                continue;
            }
            let t = blocks(note.children.iter()).trim().replace('\n', " ");
            if !t.is_empty() {
                into.push(t);
            }
        }
    }
    Ok(text)
}


fn blocks<'a>(nodes: impl Iterator<Item = &'a Node>) -> String {
    let mut out = String::new();
    for n in nodes {
        let Node::El(e) = n else { continue };
        match e.local() {
            "p" => {
                out.push_str(&paragraph(e));
                out.push('\n');
            }
            "tbl" => out.push_str(&table(e)),
            
            "sdt" => {
                if let Some(c) = e.child("sdtContent") {
                    out.push_str(&blocks(c.children.iter()));
                }
            }
            "sdtContent" | "ins" | "customXml" | "smartTag" | "moveTo" => out.push_str(&blocks(e.children.iter())),
            
            "del" | "moveFrom" => {}
            "AlternateContent" => {
                if let Some(c) = e.child("Choice") {
                    out.push_str(&blocks(c.children.iter()));
                }
            }
            _ => {}
        }
    }
    out
}

fn table(tbl: &El) -> String {
    let mut out = String::new();
    for row in rows(tbl) {
        let cells: Vec<String> = row
            .elements()
            .filter(|c| c.local() == "tc")
            .map(|c| blocks(c.children.iter()).trim_end().replace('\n', " "))
            .collect();
        out.push_str(&cells.join(&CELL_SEP.to_string()));
        out.push('\n');
    }
    out
}


fn rows(tbl: &El) -> Vec<&El> {
    fn go<'a>(e: &'a El, out: &mut Vec<&'a El>) {
        for c in e.elements() {
            match c.local() {
                "tr" => out.push(c),
                "sdt" => {
                    if let Some(content) = c.child("sdtContent") {
                        go(content, out);
                    }
                }
                "sdtContent" | "ins" | "customXml" => go(c, out),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    go(tbl, &mut v);
    v
}


fn paragraph(p: &El) -> String {
    let mut s = String::new();
    let mut boxes = String::new();
    inline(p, &mut s, &mut boxes);
    if !boxes.is_empty() {
        s.push('\n');
        s.push_str(boxes.trim_end());
    }
    s
}

fn inline(e: &El, s: &mut String, boxes: &mut String) {
    for n in &e.children {
        let Node::El(c) = n else { continue };
        match c.local() {
            "t" => s.push_str(&c.text()),
            "tab" | "ptab" => s.push('\t'),
            "br" | "cr" => s.push('\n'),
            "noBreakHyphen" => s.push('\u{2011}'),
            
            "pPr" | "rPr" | "del" | "moveFrom" | "delText" | "instrText" | "delInstrText" | "Fallback" => {}
            "txbxContent" => boxes.push_str(&blocks(c.children.iter())),
            _ => inline(c, s, boxes),
        }
    }
}
