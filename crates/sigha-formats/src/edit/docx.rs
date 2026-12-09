use crate::edit::adapter::{Capabilities, FormatAdapter, Res, WriteOptions, Written};
use crate::edit::ledger::{Feature, Fidelity, Ledger};
use crate::edit::model::{
    Address, EditDoc, Limits, Node, NodeId, NodeKind, PartId, PartKind, Props, Retained, Run, Source, Span, Tree, WordProps,
};
use crate::zip;
use crate::opc::{Limits as OpcLimits, Package};

pub const FAMILY: &str = "docx";

const MAIN_FALLBACK: &str = "word/document.xml";

pub struct Docx;

impl Docx {
    pub fn new() -> Docx {
        Docx
    }
}

impl Default for Docx {
    fn default() -> Docx {
        Docx
    }
}

impl FormatAdapter for Docx {
    fn family(&self) -> &'static str {
        FAMILY
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { reads: true, opens_for_edit: true, saves_surgically: true, writes_new: true }
    }

    fn open_for_edit(&self, source: Source, limits: Limits) -> Res<EditDoc> {
        let raw = source.container().ok_or_else(|| "this document has no container bytes to edit".to_string())?;
        let main = main_part_name(raw)?;
        let main_id = source
            .find(&main)
            .ok_or_else(|| format!("the package names {main} but does not contain it"))?;
        let bytes = source.bytes(main_id).ok_or_else(|| format!("{main} has no bytes"))?;
        let body = body_content(bytes).ok_or_else(|| format!("{main} has no body element to edit"))?;
        let tree = parse_body(bytes, main_id, body)?;
        Ok(EditDoc::new(source, tree, limits))
    }

    fn write_edit(&self, doc: &EditDoc, opts: &WriteOptions) -> Res<Written> {
        
        let ledger = self.losses(doc);
        let unacknowledged = ledger.unacknowledged(&opts.acknowledged);
        if !unacknowledged.is_empty() {
            let mut said = String::new();
            for loss in &unacknowledged {
                said.push_str(&loss.sentence());
                said.push(' ');
            }
            return Err(format!(
                "nothing was changed: {said}Say yes to each of those to save anyway (refused: edit_refusal_unacknowledged_loss)"
            ));
        }

        let raw = doc.source.container().ok_or_else(|| "this document has no container bytes to save into".to_string())?;
        let entries = zip::read_directory(raw)?;
        let main_id = main_part_of(doc)?;
        let main_name = doc
            .source
            .part(main_id)
            .map(|p| p.name.clone())
            .ok_or_else(|| "the document's main part is not in its source".to_string())?;
        let index = entries
            .iter()
            .position(|e| e.name == main_name)
            .ok_or_else(|| format!("{main_name} is not a part of the archive"))?;
        let original = doc.source.bytes(main_id).ok_or_else(|| format!("{main_name} has no bytes"))?;

        let edited = doc.edited();
        if edited.is_empty() && !doc.is_overlaid(main_id) {
            
            return Ok(Written {
                bytes: raw.to_vec(),
                parts_rewritten: Vec::new(),
                note: "nothing was changed, so the file was not rewritten".to_string(),
            });
        }

        let new_main = new_main_part(original, doc, main_id, &edited)?;
        let out = zip::replace_part(raw, &entries, index, &new_main)?;
        let kept = entries.len().saturating_sub(1);
        Ok(Written {
            bytes: out,
            parts_rewritten: vec![main_name.clone()],
            note: format!("[{main_name} rewritten, {kept} other parts copied unchanged]"),
        })
    }

    fn losses(&self, doc: &EditDoc) -> Ledger {
        let mut ledger = Ledger::new();
        let mut unknown_parts: u32 = 0;
        let mut embedded_media: u32 = 0;
        let mut external_links: u32 = 0;
        let mut comments_part: u32 = 0;
        let mut footnotes: u32 = 0;
        let mut endnotes: u32 = 0;

        for part in doc.source.parts() {
            let name = part.name.to_ascii_lowercase();
            if name.ends_with("vbaproject.bin") {
                
                ledger.push(Feature::Macros, Fidelity::Kept, 1);
            }
            if name.starts_with("_xmlsignatures/") || name.contains("/_xmlsignatures/") {
                ledger.push(Feature::DigitalSignatures, Fidelity::Refused, 1);
            }
            if name.ends_with(".rels") {
                external_links += count(part.bytes.as_slice(), b"TargetMode=\"External\"");
            }
            if name == "word/comments.xml" {
                comments_part = count(part.bytes.as_slice(), b"<w:comment ");
            }
            if name == "word/footnotes.xml" {
                footnotes = count(part.bytes.as_slice(), b"<w:footnote ");
            }
            if name == "word/endnotes.xml" {
                endnotes = count(part.bytes.as_slice(), b"<w:endnote ");
            }
            if name.starts_with("word/media/") || name.starts_with("word/embeddings/") {
                embedded_media += 1;
            }
            if !is_modelled_part(&name) {
                unknown_parts += 1;
            }
        }

        let mut comments = comments_part;
        let mut tracked = 0;
        let mut fields = 0;
        let mut controls = 0;
        let mut hyperlinks = 0;
        let mut bookmarks = 0;
        if let Some(main) = main_part_of(doc).ok().and_then(|id| doc.source.bytes(id)) {
            comments = comments.max(count(main, b"<w:commentRangeStart") + count(main, b"<w:commentReference"));
            tracked = count(main, b"<w:ins ") + count(main, b"<w:del ") + count(main, b"<w:moveFrom") + count(main, b"<w:moveTo");
            fields = count(main, b"<w:fldSimple") + count(main, b"<w:fldChar");
            controls = count(main, b"<w:sdt>") + count(main, b"<w:sdt ");
            hyperlinks = count(main, b"<w:hyperlink");
            bookmarks = count(main, b"<w:bookmarkStart");
        }

        ledger.push(Feature::Comments, Fidelity::Kept, comments);
        ledger.push(Feature::TrackedChanges, Fidelity::Kept, tracked);
        ledger.push(Feature::Fields, Fidelity::Kept, fields);
        ledger.push(Feature::ContentControls, Fidelity::Kept, controls);
        ledger.push(Feature::Hyperlinks, Fidelity::Kept, hyperlinks);
        ledger.push(Feature::Bookmarks, Fidelity::Kept, bookmarks);
        ledger.push(Feature::Footnotes, Fidelity::Kept, footnotes);
        ledger.push(Feature::Endnotes, Fidelity::Kept, endnotes);
        ledger.push(Feature::ExternalLinks, Fidelity::Kept, external_links);
        ledger.push(Feature::EmbeddedMedia, Fidelity::Kept, embedded_media);
        ledger.push(Feature::UnknownParts, Fidelity::Kept, unknown_parts);
        ledger
    }

    fn project(&self, doc: &EditDoc) -> sigha_base::model::Doc {
        let mut out = sigha_base::model::Doc::new();
        for id in doc.tree.roots() {
            project_node(doc, *id, &mut out.blocks);
        }
        out
    }
}

fn project_node(doc: &EditDoc, id: NodeId, out: &mut Vec<sigha_base::model::Block>) {
    use sigha_base::model::{Block, Cell, Inline};
    let Some(node) = doc.tree.get(id) else { return };
    match node.kind {
        NodeKind::Text => {
            let inlines: Vec<Inline> = node
                .runs
                .iter()
                .map(|r| Inline {
                    text: r.text.clone(),
                    bold: r.style.bold,
                    italic: r.style.italic,
                    code: false,
                    link: r.style.link.clone(),
                })
                .collect();
            out.push(Block::Para(inlines));
        }
        NodeKind::Table => {
            let mut rows: Vec<Vec<String>> = Vec::new();
            for row in &node.children {
                let Some(row_node) = doc.tree.get(*row) else { continue };
                let mut cells: Vec<String> = Vec::new();
                for cell in &row_node.children {
                    let Some(cell_node) = doc.tree.get(*cell) else { continue };
                    let mut text = String::new();
                    for para in &cell_node.children {
                        if let Some(p) = doc.tree.get(*para) {
                            text.push_str(&p.text());
                        }
                    }
                    cells.push(text);
                }
                rows.push(cells);
            }
            let _ = Cell::text("");
            out.push(Block::table(None, rows));
        }
        NodeKind::Group => {
            for child in &node.children {
                project_node(doc, *child, out);
            }
        }
        _ => {}
    }
}

fn main_part_name(raw: &[u8]) -> Res<String> {
    let mut pkg = Package::open(raw, OpcLimits::DOCUMENT).map_err(|e| format!("{e}"))?;
    match pkg.main_part().map_err(|e| format!("{e}"))? {
        Some(m) => Ok(m),
        None if pkg.has(MAIN_FALLBACK) => Ok(MAIN_FALLBACK.to_string()),
        None => Err("the package names no main document part, so there is nothing to edit".to_string()),
    }
}

fn main_part_of(doc: &EditDoc) -> Res<PartId> {
    for id in doc.tree.roots() {
        if let Some(node) = doc.tree.get(*id)
            && let Address::Part { part, .. } = node.addr {
                return Ok(part);
            }
    }
    Err("this document has no body, so there is nothing to save".to_string())
}

pub fn source_from_bytes(raw: &[u8]) -> Res<Source> {
    let entries = zip::read_directory(raw)?;
    let mut pkg = Package::open(raw, OpcLimits::DOCUMENT).map_err(|e| format!("{e}"))?;
    let mut parts = Vec::with_capacity(entries.len());
    for entry in &entries {
        let bytes = pkg.get(&entry.name).map_err(|e| format!("{}: {e}", entry.name))?.ok_or_else(|| {
            format!("{} is in the directory but its bytes could not be read", entry.name)
        })?;
        parts.push(crate::edit::model::Part::new(&entry.name, part_kind(&entry.name), bytes));
    }
    Ok(Source::with_container(parts, raw.to_vec()))
}

fn part_kind(name: &str) -> PartKind {
    let lower = name.to_ascii_lowercase();
    if lower == "[content_types].xml" {
        PartKind::ContentTypes
    } else if lower.ends_with(".rels") {
        PartKind::Relationships
    } else if lower.ends_with(".xml") {
        PartKind::Xml
    } else {
        PartKind::Binary
    }
}

fn is_modelled_part(lower: &str) -> bool {
    lower == "[content_types].xml"
        || lower.ends_with(".rels")
        || lower.starts_with("docprops/")
        || lower == "word/document.xml"
        || lower == "word/styles.xml"
        || lower == "word/styleswitheffects.xml"
        || lower == "word/numbering.xml"
        || lower == "word/settings.xml"
        || lower == "word/fonttable.xml"
        || lower == "word/websettings.xml"
        || lower == "word/comments.xml"
        || lower == "word/footnotes.xml"
        || lower == "word/endnotes.xml"
        || lower.starts_with("word/theme/")
        || lower.starts_with("word/media/")
        || lower.starts_with("word/embeddings/")
        || (lower.starts_with("word/header") && lower.ends_with(".xml"))
        || (lower.starts_with("word/footer") && lower.ends_with(".xml"))
}

fn body_content(bytes: &[u8]) -> Option<Span> {
    let whole = Span::new(0, bytes.len());
    for (name, elem) in direct_children(bytes, whole) {
        if name == "w:body" {
            return Some(elem.content);
        }
        if name == "w:document" {
            for (inner, e) in direct_children(bytes, elem.content) {
                if inner == "w:body" {
                    return Some(e.content);
                }
            }
        }
    }
    None
}

fn parse_body(bytes: &[u8], part: PartId, body: Span) -> Res<Tree> {
    let mut tree = Tree::new();
    let mut root = Node::new(NodeKind::Group, Address::Part { part, span: body });
    root.props = Props::Word(WordProps::default());
    for (name, elem) in direct_children(bytes, body) {
        match name.as_str() {
            "w:p" => {
                let id = paragraph_node(&mut tree, bytes, part, &elem)?;
                root.children.push(id);
            }
            "w:tbl" => {
                let id = table_node(&mut tree, bytes, part, &elem)?;
                root.children.push(id);
            }
            _ => root.retained.push(Retained {
                at_child: root.children.len(),
                part,
                span: elem.span,
                note: "content this editor does not read",
            }),
        }
    }
    tree.push_root(root);
    Ok(tree)
}

fn paragraph_node(tree: &mut Tree, bytes: &[u8], part: PartId, elem: &Elem) -> Res<NodeId> {
    let mut node = Node::new(NodeKind::Text, Address::Part { part, span: elem.span });
    node.props = Props::Word(WordProps::default());
    for (name, child) in direct_children(bytes, elem.content) {
        if name != "w:r" {
            
            node.retained.push(Retained {
                at_child: node.runs.len(),
                part,
                span: child.span,
                note: "paragraph content this editor does not read",
            });
            continue;
        }
        if let Some((_, text)) = direct_children(bytes, child.content).into_iter().find(|(n, _)| n == "w:t") {
            let content = text.content.of(bytes).ok_or_else(|| "a text element runs past the end of the part".to_string())?;
            let mut run = Run::new(unescape(&String::from_utf8_lossy(content)), Address::Part { part, span: text.span });
            run.style.bold = run_flag(bytes, child.content, "w:b");
            run.style.italic = run_flag(bytes, child.content, "w:i");
            node.runs.push(run);
        }
    }
    Ok(tree.push(node))
}

fn table_node(tree: &mut Tree, bytes: &[u8], part: PartId, elem: &Elem) -> Res<NodeId> {
    let mut table = Node::new(NodeKind::Table, Address::Part { part, span: elem.span });
    for (name, row) in direct_children(bytes, elem.content) {
        if name != "w:tr" {
            table.retained.push(Retained { at_child: table.children.len(), part, span: row.span, note: "table content this editor does not read" });
            continue;
        }
        let mut row_node = Node::new(NodeKind::Group, Address::Part { part, span: row.span });
        for (name, cell) in direct_children(bytes, row.content) {
            if name != "w:tc" {
                row_node.retained.push(Retained { at_child: row_node.children.len(), part, span: cell.span, note: "row content this editor does not read" });
                continue;
            }
            let mut cell_node = Node::new(NodeKind::Group, Address::Part { part, span: cell.span });
            for (name, inner) in direct_children(bytes, cell.content) {
                if name == "w:p" {
                    let id = paragraph_node(tree, bytes, part, &inner)?;
                    cell_node.children.push(id);
                } else {
                    cell_node.retained.push(Retained { at_child: cell_node.children.len(), part, span: inner.span, note: "cell content this editor does not read" });
                }
            }
            let id = tree.push(cell_node);
            row_node.children.push(id);
        }
        let id = tree.push(row_node);
        table.children.push(id);
    }
    Ok(tree.push(table))
}

fn new_main_part(bytes: &[u8], doc: &EditDoc, part: PartId, edited: &[NodeId]) -> Res<Vec<u8>> {
    let mut jobs: Vec<(Span, Vec<u8>)> = Vec::new();
    for id in edited {
        let node = doc.tree.get(*id).ok_or_else(|| "an edited node is not in the tree".to_string())?;
        if node.kind != NodeKind::Text {
            return Err("only the text of a paragraph can be edited yet (refused: edit_refusal_not_text)".to_string());
        }
        let Address::Part { part: p, span } = node.addr else { continue };
        if p != part {
            return Err("an edited node is in a part this save does not rewrite".to_string());
        }
        let body = span.of(bytes).ok_or_else(|| "a paragraph runs past the end of the part".to_string())?;
        refuse_constructs(body, span)?;
        for run in &node.runs {
            let Address::Part { span: run_span, .. } = run.addr else { continue };
            let elem = run_span.of(bytes).ok_or_else(|| "a run runs past the end of the part".to_string())?;
            jobs.push((run_span, text_element(elem, &run.text)?));
        }
    }
    apply(bytes, jobs)
}

fn apply(bytes: &[u8], mut jobs: Vec<(Span, Vec<u8>)>) -> Res<Vec<u8>> {
    jobs.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    let mut out = bytes.to_vec();
    for (span, new) in jobs {
        if span.end > out.len() {
            return Err("an edit runs past the end of the part".to_string());
        }
        out.splice(span.start..span.end, new);
    }
    Ok(out)
}

fn text_element(elem: &[u8], text: &str) -> Res<Vec<u8>> {
    let open_end = elem.iter().position(|b| *b == b'>').ok_or_else(|| "a text element has no end to its tag".to_string())?;
    let open = elem.get(..=open_end).ok_or_else(|| "a text element has no tag".to_string())?;
    let self_closing = open.len() >= 2 && open.get(open.len() - 2) == Some(&b'/');
    let needs_space = text.starts_with(' ') || text.ends_with(' ') || text.starts_with('\t') || text.ends_with('\t');
    let has_space = find(open, b"xml:space").is_some();
    let mut out = Vec::with_capacity(elem.len() + text.len() + 24);
    if self_closing {
        out.extend_from_slice(b"<w:t xml:space=\"preserve\">");
    } else if needs_space && !has_space {
        
        let head = open.get(..open.len() - 1).ok_or_else(|| "a text element has no tag".to_string())?;
        out.extend_from_slice(head);
        out.extend_from_slice(b" xml:space=\"preserve\">");
    } else {
        out.extend_from_slice(open);
    }
    out.extend_from_slice(escape(text).as_bytes());
    out.extend_from_slice(b"</w:t>");
    Ok(out)
}

fn refuse_constructs(body: &[u8], span: Span) -> Res<()> {
    for (needle, what, name) in [
        (&b"<w:fldSimple"[..], "a field", "edit_readonly_field"),
        (&b"<w:fldChar"[..], "a field", "edit_readonly_field"),
        (&b"<w:instrText"[..], "a field instruction", "edit_readonly_field"),
        (&b"<w:ins "[..], "a tracked insertion", "edit_readonly_tracked"),
        (&b"<w:del "[..], "a tracked deletion", "edit_readonly_tracked"),
        (&b"<w:moveFrom"[..], "a tracked move", "edit_readonly_tracked"),
        (&b"<w:moveTo"[..], "a tracked move", "edit_readonly_tracked"),
        (&b"<w:sdt"[..], "a content control", "edit_readonly_content_control"),
        (&b"<w:hyperlink"[..], "a link", "edit_readonly_hyperlink"),
    ] {
        if find(body, needle).is_some() {
            return Err(format!(
                "the paragraph at byte {} holds {what}, and rewriting its text would rewrite that too, so nothing was changed (refused: {name})",
                span.start
            ));
        }
    }
    Ok(())
}

fn count(hay: &[u8], needle: &[u8]) -> u32 {
    if needle.is_empty() || hay.len() < needle.len() {
        return 0;
    }
    let mut n = 0;
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay.get(i..i + needle.len()) == Some(needle) {
            n += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    n
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let last = hay.len() - needle.len();
    (0..=last).find(|i| hay.get(*i..*i + needle.len()) == Some(needle))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Elem {
    pub(crate) span: Span,
    pub(crate) content: Span,
}

struct Tag {
    close: bool,
    self_closing: bool,
    start: usize,
    end: usize,
    name_start: usize,
    name_end: usize,
}

fn next_tag(bytes: &[u8], from: usize, end: usize) -> Option<Tag> {
    let mut at = from;
    while at < end {
        let lt = find(bytes.get(at..end)?, b"<")? + at;
        let after = bytes.get(lt + 1)?;
        if *after == b'!' || *after == b'?' {
            let stop = if bytes.get(lt..lt + 4) == Some(b"<!--".as_slice()) { b"-->".as_slice() } else { b">".as_slice() };
            let close = find(bytes.get(lt..end)?, stop)? + lt + stop.len();
            at = close;
            continue;
        }
        let close = *after == b'/';
        let name_start = if close { lt + 2 } else { lt + 1 };
        let mut name_end = name_start;
        while name_end < end {
            match bytes.get(name_end) {
                Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n') | Some(b'/') | Some(b'>') => break,
                Some(_) => name_end += 1,
                None => break,
            }
        }
        let tag_end = find(bytes.get(lt..end)?, b">")? + lt + 1;
        let self_closing = tag_end >= 2 && bytes.get(tag_end - 2) == Some(&b'/');
        return Some(Tag { close, self_closing, start: lt, end: tag_end, name_start, name_end });
    }
    None
}

pub(crate) fn direct_children(bytes: &[u8], within: Span) -> Vec<(String, Elem)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut open: Option<(String, usize, usize)> = None;
    let mut at = within.start;
    while at < within.end {
        let Some(tag) = next_tag(bytes, at, within.end) else { break };
        let name = bytes.get(tag.name_start..tag.name_end).map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default();
        if tag.close {
            if depth == 1
                && let Some((open_name, start, content_start)) = open.take()
                    && open_name == name {
                        out.push((open_name, Elem { span: Span::new(start, tag.end), content: Span::new(content_start, tag.start) }));
                    }
            depth = depth.saturating_sub(1);
        } else if tag.self_closing {
            if depth == 0 {
                out.push((name, Elem { span: Span::new(tag.start, tag.end), content: Span::new(tag.end, tag.end) }));
            }
        } else {
            if depth == 0 {
                open = Some((name, tag.start, tag.end));
            }
            depth += 1;
        }
        at = tag.end;
        if at >= within.end {
            break;
        }
    }
    out
}

fn run_flag(bytes: &[u8], within: Span, name: &str) -> bool {
    let Some((_, rpr)) = direct_children(bytes, within).into_iter().find(|(n, _)| n == "w:rPr") else {
        return false;
    };
    let Some((_, prop)) = direct_children(bytes, rpr.content).into_iter().find(|(n, _)| n == name) else {
        return false;
    };
    match attr_value(bytes, prop, "w:val") {
        None => true,
        Some(v) => matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on"),
    }
}

fn attr_value(bytes: &[u8], elem: Elem, name: &str) -> Option<String> {
    let tag = String::from_utf8_lossy(bytes.get(elem.span.start..elem.content.start)?).to_string();
    let needle = format!("{name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let rest = tag.get(at..)?;
    let end = rest.find('"')?;
    Some(rest.get(..end)?.to_string())
}

#[cfg(test)]
mod modelled_part_tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::edit::ledger::Feature;

    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/stylesWithEffects.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
    const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>x</w:t></w:r></w:p></w:body></w:document>"#;
    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;

    #[test]
    fn the_styles_part_that_carries_effects_is_not_counted_as_unmodelled() {
        let bytes = crate::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", DOC.as_bytes()),
            ("word/stylesWithEffects.xml", STYLES.as_bytes()),
        ])
        .expect("the zip is built from the parts the test names");
        let source = source_from_bytes(&bytes).expect("the bytes are a zip");
        let doc = Docx.open_for_edit(source, Limits::DOCUMENT).expect("the document opens for edit");
        let ledger = Docx.losses(&doc);
        assert!(
            ledger.get(Feature::UnknownParts).is_none(),
            "the styles part is modelled, so nothing may be reported as unmodelled"
        );
    }

    #[test]
    fn a_macro_part_is_kept_not_refused() {
        let macro_part = b"\x01\x02\x03macro-bytes\x04".as_slice();
        let bytes = crate::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", DOC.as_bytes()),
            ("word/vbaProject.bin", macro_part),
        ])
        .expect("the zip is built from the parts the test names");
        let source = source_from_bytes(&bytes).expect("the bytes are a zip");
        let doc = Docx.open_for_edit(source, Limits::DOCUMENT).expect("the document opens for edit");
        let ledger = Docx.losses(&doc);
        assert_eq!(
            ledger.fidelity(Feature::Macros),
            Some(Fidelity::Kept),
            "the save only rewrites the main part, so the macro comes back as it was"
        );
        assert!(ledger.unacknowledged(&[]).is_empty(), "nothing about this document blocks a save");
    }
    #[test]
    fn the_scanner_never_puts_an_elements_content_before_its_tag() {
        // attr_value slices span.start..content.start to read a tag's
        // attributes, so an element whose content began before its tag would
        // make that slice panic. direct_children builds both from the same
        // forward scan and cannot produce one; this test is what would catch a
        // change to the scanner that broke that ordering.
        let inputs: [&[u8]; 6] = [
            b"<a><b></b></a>",
            b"<a><b></a>",
            b"</a>",
            b"<a/>",
            b"<a><b/><c></c></a>",
            b"<a",
        ];
        for bytes in inputs {
            for (_, elem) in direct_children(bytes, Span::new(0, bytes.len())) {
                assert!(
                    elem.content.start >= elem.span.start,
                    "content starts at {} but the tag starts at {} in {:?}",
                    elem.content.start,
                    elem.span.start,
                    String::from_utf8_lossy(bytes)
                );
                assert!(elem.content.start <= bytes.len(), "content starts past the end of the buffer");
            }
        }
    }

    #[test]
    fn an_attribute_read_from_an_inverted_element_is_missing_and_not_a_panic() {
        // Not reachable through the scanner, which the test above pins down.
        // If it ever were, the reader should see a missing attribute rather
        // than a panic, and that is what the get() in attr_value buys.
        let bytes = b"<w:p w:val=\"x\"></w:p>";
        let elem = Elem { span: Span::new(10, 20), content: Span::new(3, 20) };
        assert_eq!(attr_value(bytes, elem, "w:val"), None);
    }

}
