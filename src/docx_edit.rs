use crate::util::Res;
use sigha_formats::opc::{Limits, Package};

pub fn package_warnings(path: &str) -> Res<Vec<String>> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let entries = read_directory(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    let mut links = 0usize;
    let mut where_ = Vec::new();
    for entry in &entries {
        let lower = entry.name.to_ascii_lowercase();
        if !lower.ends_with(".rels") {
            continue;
        }
        if let Ok(Some(bytes)) = pkg.get(&entry.name)
            && let Ok(text) = std::str::from_utf8(&bytes) {
                let n = text.matches("TargetMode=\"External\"").count();
                if n > 0 {
                    links += n;
                    where_.push(entry.name.clone());
                }
            }
    }
    if links > 0 {
        out.push(format!(
            "this document links {links} external target(s) (in {}), so a viewer that shows it can reach the network, and an external image can tell whoever put it there that the document was opened. Nothing is fetched by this editor",
            where_.join(", ")
        ));
    }
    Ok(out)
}

pub fn set_paragraph_text(path: &str, index: usize, text: &str, must_contain: Option<&str>) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let entries = read_directory(&bytes).map_err(|e| format!("{path}: {e}"))?;

    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    let main = pkg.main_part().map_err(|e| format!("{path}: {e}"))?.ok_or_else(|| {
        format!("{path}: the package names no main document part, so there is no paragraph to edit")
    })?;
    let xml_bytes = pkg
        .get(&main)
        .map_err(|e| format!("{path}: {e}"))?
        .ok_or_else(|| format!("{path}: the package names {main} but does not contain it"))?;
    let xml = String::from_utf8(xml_bytes).map_err(|_| format!("{path}: {main} is not UTF-8 text"))?;

    let mut macro_part: Option<String> = None;
    let mut external_links = 0usize;
    for entry in &entries {
        let lower = entry.name.to_ascii_lowercase();
        if lower.ends_with("vbaproject.bin") {
            macro_part = Some(entry.name.clone());
        }
        if lower.ends_with(".rels")
            && let Ok(Some(bytes)) = pkg.get(&entry.name)
                && let Ok(text) = std::str::from_utf8(&bytes) {
                    external_links += text.matches("TargetMode=\"External\"").count();
                }
    }
    let edited = rewrite_paragraph(&xml, index, text, must_contain).map_err(|e| format!("{path}: {e}"))?;
    let entry = entries.iter().position(|e| e.name == main).ok_or_else(|| format!("{path}: {main} is not a part of the archive"))?;

    let new_bytes = replace_part(&bytes, &entries, entry, edited.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let inside = paragraph_spans(&xml).get(index).copied().unwrap_or((0, xml.len()));
    check_before_writing(&bytes, &names, &main, &xml, &edited, inside, &new_bytes).map_err(|e| format!("{path}: {e}"))?;
    crate::util::write_atomic(path, &new_bytes)?;
    let links = if external_links == 0 {
        String::new()
    } else {
        format!(", {external_links} external link(s) kept as they were and never fetched")
    };
    let macros = match &macro_part {
        Some(part) => format!(", the macro in {part} kept as it was and not run"),
        None => String::new(),
    };
    Ok(format!(
        "{path}  [paragraph {index} rewritten, {} bytes of {main} replaced, {} other parts copied unchanged{links}{macros}]",
        edited.len(),
        entries.len() - 1
    ))
}

pub fn paragraph_text(path: &str, index: usize) -> Res<String> {
    let xml = document_xml(path)?;
    let spans = paragraph_spans(&xml);
    let (start, end) = *spans.get(index).ok_or_else(|| {
        format!(
            "{path}: the document has {} paragraphs and paragraph {index} does not exist (refused: edit_readonly_para_missing)",
            spans.len()
        )
    })?;
    Ok(plain_text(&xml[start..end]))
}

pub fn paragraph_count(path: &str) -> Res<usize> {
    let xml = document_xml(path)?;
    Ok(paragraph_spans(&xml).len())
}

fn document_xml(path: &str) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    let main = pkg.main_part().map_err(|e| format!("{path}: {e}"))?.ok_or_else(|| {
        format!("{path}: the package names no main document part, so there is no paragraph to edit")
    })?;
    let xml_bytes = pkg
        .get(&main)
        .map_err(|e| format!("{path}: {e}"))?
        .ok_or_else(|| format!("{path}: the package names {main} but does not contain it"))?;
    String::from_utf8(xml_bytes).map_err(|_| format!("{path}: {main} is not UTF-8 text"))
}

fn rewrite_paragraph(xml: &str, index: usize, text: &str, must_contain: Option<&str>) -> Result<String, String> {
    let spans = paragraph_spans(xml);
    let (start, end) = *spans.get(index).ok_or_else(|| {
        format!(
            "the document has {} paragraphs and paragraph {index} does not exist (refused: edit_readonly_para_missing)",
            spans.len()
        )
    })?;
    let body = &xml[start..end];

    for (needle, what, name) in [
        ("<w:fldSimple", "a field", "field"),
        ("<w:fldChar", "a field", "field"),
        ("<w:instrText", "a field instruction", "field"),
        ("<w:ins ", "a tracked insertion", "tracked-changes"),
        ("<w:del ", "a tracked deletion", "tracked-changes"),
        ("<w:moveFrom", "a tracked move", "tracked-changes"),
        ("<w:moveTo", "a tracked move", "tracked-changes"),
        ("<w:sdt", "a content control", "content-control"),
        ("<w:sdtContent", "a content control", "content-control"),
    ] {
        if body.contains(needle) {
            return Err(format!(
                "paragraph {index} holds {what}, and rewriting its text would rewrite that too (refused: {name})"
            ));
        }
    }
    
    if body.contains("<w:hyperlink") {
        return Err(format!(
            "paragraph {index} holds a hyperlink, and rewriting its text would empty the link and leave it pointing at nothing (refused: edit_readonly_hyperlink)"
        ));
    }
    if let Some(shown) = must_contain {
        let plain = plain_text(body);
        if plain != shown {
            return Err(format!(
                "paragraph {index} now says {plain:?} and the editor was showing {shown:?}, so something else changed it after the editor read it, and nothing was changed. Reopen the document and edit it again (refused: edit_refusal_text_mismatch)"
            ));
        }
    }

    let runs = run_spans(body);
    if runs.is_empty() {
        return Err(format!(
            "paragraph {index} has no run to hold text (it may hold only a drawing or a bookmark) (refused: edit_readonly_no_run)"
        ));
    }

    let mut new_body = String::with_capacity(body.len() + text.len());
    let mut cursor = 0;
    for (i, (rs, re)) in runs.iter().enumerate() {
        new_body.push_str(&body[cursor..*rs]);
        let run = &body[*rs..*re];
        let rewritten = rewrite_run_text(run, if i == 0 { Some(text) } else { None }).ok_or_else(|| {
            format!(
                "paragraph {index}: its first run has no text element to put text in, so the new text would have nowhere to keep its formatting (refused: edit_readonly_no_text_element)"
            )
        })?;
        new_body.push_str(&rewritten);
        cursor = *re;
    }
    new_body.push_str(&body[cursor..]);
    let kept = plain_text(&new_body);
    if kept != text {
        return Err(format!(
            "paragraph {index} would end up holding {kept:?} instead of {text:?}, because some of its text sits where this editor cannot put the new text, so nothing was changed (refused: edit_readonly_kept_text)"
        ));
    }

    let mut out = String::with_capacity(xml.len() + new_body.len());
    out.push_str(&xml[..start]);
    out.push_str(&new_body);
    out.push_str(&xml[end..]);
    Ok(out)
}

fn paragraph_spans(xml: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(xml, "<w:p", at) {
        let Some(gt) = xml[found..].find('>').map(|i| found + i + 1) else { break };
        
        let self_closing = xml[..gt].ends_with("/>");
        if self_closing {
            at = gt;
            continue;
        }
        let mut depth = 1usize;
        let mut cursor = gt;
        let mut end = None;
        while depth > 0 {
            let close = match xml[cursor..].find("</w:p>") {
                Some(rel) => cursor + rel,
                None => break,
            };
            let open = find_tag(xml, "<w:p", cursor).filter(|&o| o < close);
            match open {
                Some(o) => {
                    let Some(ogt) = xml[o..].find('>').map(|i| o + i + 1) else { break };
                    if !xml[..ogt].ends_with("/>") {
                        depth += 1;
                    }
                    cursor = ogt;
                }
                None => {
                    depth -= 1;
                    cursor = close + "</w:p>".len();
                    if depth == 0 {
                        end = Some(cursor);
                    }
                }
            }
        }
        match end {
            Some(e) => {
                spans.push((found, e));
                at = e;
            }
            None => break,
        }
    }
    spans
}

fn run_spans(body: &str) -> Vec<(usize, usize)> {
    scan_runs(body, false)
}

/// A run's span runs to its own closing tag, not to the first one that comes
/// along: a run can hold a text box, and the paragraphs and runs inside that
/// box are not this run's text.
fn scan_runs(body: &str, keep_empty: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(body, "<w:r", at) {
        let Some(gt) = body[found..].find('>').map(|i| found + i + 1) else { break };
        if body[found..gt].ends_with("/>") {
            if keep_empty {
                out.push((found, gt));
            }
            at = gt;
            continue;
        }
        let mut depth = 1usize;
        let mut cursor = gt;
        let mut end = None;
        while depth > 0 {
            let Some(close) = body[cursor..].find("</w:r>").map(|i| cursor + i) else { break };
            match find_tag(body, "<w:r", cursor).filter(|&o| o < close) {
                Some(o) => {
                    let Some(ogt) = body[o..].find('>').map(|i| o + i + 1) else { break };
                    if !body[o..ogt].ends_with("/>") {
                        depth += 1;
                    }
                    cursor = ogt;
                }
                None => {
                    depth -= 1;
                    cursor = close + "</w:r>".len();
                    if depth == 0 {
                        end = Some(cursor);
                    }
                }
            }
        }
        let Some(e) = end else { break };
        out.push((found, e));
        at = e;
    }
    out
}

fn find_tag(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(rel) = hay[at..].find(needle) {
        let found = at + rel;
        let after = hay[found + needle.len()..].chars().next();
        if matches!(after, Some('>') | Some(' ') | Some('/')) {
            return Some(found);
        }
        at = found + needle.len();
    }
    None
}

/// The text a run holds, in the text elements that belong to this run: the
/// ones inside a text box belong to the box, which is its own story, and are
/// neither shown as this paragraph's text nor rewritten with it.
fn rewrite_run_text(run: &str, text: Option<&str>) -> Option<String> {
    let spans = text_element_spans(run);
    let mut out = String::with_capacity(run.len() + text.map_or(0, |t| t.len()));
    let mut at = 0;
    let mut first = true;
    for (start, end, in_box) in spans {
        out.push_str(&run[at..start]);
        if in_box {
            out.push_str(&run[start..end]);
        } else if first {
            first = false;
            out.push_str("<w:t xml:space=\"preserve\">");
            if let Some(t) = text {
                out.push_str(&escape(t));
            }
            out.push_str("</w:t>");
        } else {
            out.push_str("<w:t xml:space=\"preserve\"></w:t>");
        }
        at = end;
    }
    if first && text.is_some() {
        return None;
    }
    out.push_str(&run[at..]);
    Some(out)
}

/// Where each text element in an element sits, and whether it is inside a text
/// box. Self-closing text elements are left alone, as they carry no text.
fn text_element_spans(element: &str) -> Vec<(usize, usize, bool)> {
    let boxes = text_box_regions(element);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(element, "<w:t", at) {
        let Some(gt) = element[found..].find('>').map(|i| found + i + 1) else { break };
        if element[found..gt].ends_with("/>") {
            at = gt;
            continue;
        }
        let Some(rel) = element[gt..].find("</w:t>") else { break };
        let end = gt + rel + "</w:t>".len();
        let in_box = boxes.iter().any(|(bs, be)| found >= *bs && end <= *be);
        out.push((found, end, in_box));
        at = end;
    }
    out
}

fn text_box_regions(element: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(element, "<w:txbxContent", at) {
        let Some(gt) = element[found..].find('>').map(|i| found + i + 1) else { break };
        if element[found..gt].ends_with("/>") {
            at = gt;
            continue;
        }
        let Some(rel) = element[gt..].find("</w:txbxContent>") else { break };
        let end = gt + rel + "</w:txbxContent>".len();
        out.push((found, end));
        at = end;
    }
    out
}

fn plain_text(body: &str) -> String {
    let mut out = String::new();
    for (start, end, in_box) in text_element_spans(body) {
        if in_box {
            continue;
        }
        let Some(gt) = body[start..end].find('>').map(|i| start + i + 1) else { continue };
        out.push_str(&unescape(&body[gt..end - "</w:t>".len()]));
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // A carriage return survives in the file only as a reference: raw,
            // an XML reader normalises it to a line feed and the character the
            // file names is gone.
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
    out
}

/// The text a `<w:t>` element holds. A numeric character reference names the
/// character it spells, in decimal or hex, so `&#13;` is one carriage return.
/// Reading it as the six characters that spell it is what turned it into
/// `&amp;#13;` the next time a keystroke on the same line re-escaped it.
fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let decoded = tail.find(';').filter(|end| *end <= 12).and_then(|end| {
            let named = match &tail[1..end] {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "amp" => Some('&'),
                other => numeric_ref(other),
            };
            named.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn numeric_ref(name: &str) -> Option<char> {
    let digits = name.strip_prefix('#')?;
    let code = match digits.strip_prefix('x').or_else(|| digits.strip_prefix('X')) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<u32>().ok()?,
    };
    char::from_u32(code)
}

pub(crate) use sigha_formats::zip::{read_directory, replace_part};


/// What a save checks about the bytes it is about to write, before it replaces
/// the file: they must open as an archive, list the same parts in the same
/// order, carry every part the edit did not rewrite byte for byte, differ from
/// the original in one place only, and have that place sit inside the
/// paragraph the edit touched, with the same number of paragraphs as before.
///
/// This is the check that makes the promise real, since the promise is that a
/// save writes what the edit touched and nothing else. It reads the whole
/// archive back, so it costs one more unpacking of the file on every save.
fn check_before_writing(
    original: &[u8],
    original_names: &[String],
    main: &str,
    old_xml: &str,
    new_xml: &str,
    inside: (usize, usize),
    new_bytes: &[u8],
) -> Res<()> {
    let after = read_directory(new_bytes).map_err(|e| {
        format!("nothing was written: the file that would have been saved does not open as an archive ({e})")
    })?;
    let after_names: Vec<String> = after.iter().map(|e| e.name.clone()).collect();
    if after_names != original_names {
        return Err("nothing was written: the file that would have been saved lists different parts than the one it came from".to_string());
    }
    let mut before_pkg = Package::open(original, Limits::DOCUMENT)
        .map_err(|e| format!("nothing was written: the original could not be read back ({e})"))?;
    let mut after_pkg = Package::open(new_bytes, Limits::DOCUMENT)
        .map_err(|e| format!("nothing was written: the file that would have been saved could not be read back ({e})"))?;
    for name in original_names {
        let before = before_pkg.get(name).map_err(|e| format!("{name}: {e}"))?;
        let after_bytes = after_pkg.get(name).map_err(|e| format!("{name}: {e}"))?;
        if name == main {
            if after_bytes.as_deref() != Some(new_xml.as_bytes()) {
                return Err(format!("nothing was written: {name} in the file that would have been saved is not the part this edit built"));
            }
            continue;
        }
        if before != after_bytes {
            return Err(format!("nothing was written: {name} would come out different from the file it came from, and this edit does not touch it"));
        }
    }
    let (old, new) = (old_xml.as_bytes(), new_xml.as_bytes());
    let mut head = 0;
    while head < old.len() && head < new.len() && old[head] == new[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < old.len().saturating_sub(head)
        && tail < new.len().saturating_sub(head)
        && old[old.len() - 1 - tail] == new[new.len() - 1 - tail]
    {
        tail += 1;
    }
    if head < inside.0 || old.len() - tail > inside.1 {
        return Err("nothing was written: the edit would change text outside the paragraph it was asked to change".to_string());
    }
    if paragraph_spans(new_xml).len() != paragraph_spans(old_xml).len() {
        return Err("nothing was written: the file that would have been saved has a different number of paragraphs than the one it came from".to_string());
    }
    Ok(())
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub para: usize,
    pub char_off: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub rtl: bool,
}

pub struct Run {
    pub run_index: usize,
    pub char_start: usize,
    pub text: String,
    pub style: Style,
}

pub struct Para {
    pub index: usize,
    pub text: String,
    pub runs: Vec<Run>,
}

pub struct DocModel {
    pub path: String,
    xml: String,
    pub paragraphs: Vec<Para>,
    /// The paragraphs the edits since the file was read reached, as the first
    /// and last index. `save` hands this span to the guard, because a guard
    /// told "the whole document" is a guard that cannot refuse anything.
    edited: Option<(usize, usize)>,
    
    undo: Vec<String>,
    undo_bytes: usize,
    undo_cap: usize,
}

pub const UNDO_CAP_BYTES: usize = 32 * 1024 * 1024;

pub const POSITION_MISSING: &str = "The editor could not find what it was about to change, so nothing was changed. Reopen the document and try again. (refused: edit_refusal_position_missing)";

pub fn open_model(path: &str) -> Res<DocModel> {
    let xml = document_xml(path)?;
    let mut model = DocModel {
        path: path.to_string(),
        xml,
        paragraphs: Vec::new(),
        edited: None,
        undo: Vec::new(),
        undo_bytes: 0,
        undo_cap: UNDO_CAP_BYTES,
    };
    model.reparse();
    Ok(model)
}

impl DocModel {
    
    pub fn with_undo_cap(mut self, bytes: usize) -> Self {
        self.undo_cap = bytes;
        self.trim_undo();
        self
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn undo_bytes(&self) -> usize {
        self.undo_bytes
    }

    pub fn undo(&mut self) -> bool {
        let Some(xml) = self.undo.pop() else { return false };
        self.undo_bytes -= xml.len();
        self.xml = xml;
        self.reparse();
        true
    }

    /// Records which paragraphs an edit reached, from the bytes it changed.
    /// The span is a union over the edits since the file was read, so several
    /// edits in several paragraphs still leave one span the guard can check.
    fn note_change(&mut self, before: &str) {
        let (old, new) = (before.as_bytes(), self.xml.as_bytes());
        let mut head = 0;
        while head < old.len() && head < new.len() && old[head] == new[head] {
            head += 1;
        }
        let mut tail = 0;
        while tail < old.len().saturating_sub(head)
            && tail < new.len().saturating_sub(head)
            && old[old.len() - 1 - tail] == new[new.len() - 1 - tail]
        {
            tail += 1;
        }
        let (lo, hi) = (head, new.len() - tail);
        let mut reach: Option<(usize, usize)> = None;
        for (index, (start, end)) in paragraph_spans(&self.xml).into_iter().enumerate() {
            if end < lo || start > hi {
                continue;
            }
            reach = Some(match reach {
                Some((first, last)) => (first.min(index), last.max(index)),
                None => (index, index),
            });
        }
        let Some((first, last)) = reach else { return };
        self.edited = Some(match self.edited {
            Some((a, b)) => (a.min(first), b.max(last)),
            None => (first, last),
        });
    }

    fn push_undo(&mut self, xml: String) {
        self.undo_bytes += xml.len();
        self.undo.push(xml);
        self.trim_undo();
    }

    fn trim_undo(&mut self) {
        while self.undo_bytes > self.undo_cap && self.undo.len() > 1 {
            let dropped = self.undo.remove(0);
            self.undo_bytes -= dropped.len();
        }
    }

    fn reparse(&mut self) {
        self.paragraphs.clear();
        for (index, (start, end)) in paragraph_spans(&self.xml).into_iter().enumerate() {
            let body = &self.xml[start..end];
            let mut runs = Vec::new();
            let mut char_start = 0usize;
            for (run_index, (rs, re)) in run_element_spans(body).into_iter().enumerate() {
                let element = &body[rs..re];
                let text = plain_text(element);
                let style = run_style(element);
                let len = text.chars().count();
                runs.push(Run { run_index, char_start, text, style });
                char_start += len;
            }
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            self.paragraphs.push(Para { index, text, runs });
        }
    }
}

pub fn char_style_at(model: &DocModel, at: Pos) -> Res<Style> {
    let para = model.paragraphs.get(at.para).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    let run = run_at(para, at.char_off).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    Ok(run.style)
}

pub fn insert_text(model: &mut DocModel, at: Pos, text: &str) -> Res<()> {
    guarded(model, |m| insert_text_edit(m, at, text))
}

fn insert_text_edit(model: &mut DocModel, at: Pos, text: &str) -> Res<()> {
    if text.is_empty() {
        return Ok(());
    }
    let para = model.paragraphs.get(at.para).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    check_cluster(para, at.char_off)?;
    let run = run_at(para, at.char_off).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    
    let at_end = at.char_off == run.char_start + run.text.chars().count();
    if at_end {
        let next = para.runs.iter().find(|r| r.char_start == at.char_off);
        if let Some(next) = next
            && next.style != run.style {
                return Err("the caret is between two runs with different formatting, and Phase 1 does not choose one of them (refused: edit_refusal_cross_run)".to_string());
            }
    }
    let (rs, re) = run_span_in(model, at.para, run.run_index)?;
    let element = &model.xml[rs..re];
    let local = at.char_off - run.char_start;
    let edited = splice_text(element, local, local, text).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    model.xml.replace_range(rs..re, &edited);
    model.reparse();
    merge_runs(model, at.para)?;
    Ok(())
}

pub fn delete_range(model: &mut DocModel, from: Pos, to: Pos) -> Res<()> {
    guarded(model, |m| delete_range_edit(m, from, to))
}

fn delete_range_edit(model: &mut DocModel, from: Pos, to: Pos) -> Res<()> {
    if from.para != to.para {
        return Err("the selection spans two paragraphs, and Phase 1 does not merge paragraphs (refused: edit_refusal_cross_run)".to_string());
    }
    let (lo, hi) = if from.char_off <= to.char_off { (from, to) } else { (to, from) };
    if lo.char_off == hi.char_off {
        return Ok(());
    }
    let para = model.paragraphs.get(lo.para).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    check_cluster(para, lo.char_off)?;
    check_cluster(para, hi.char_off)?;
    let start_run = run_at(para, lo.char_off).ok_or_else(|| POSITION_MISSING.to_string())?;
    let end_run = run_at(para, hi.char_off).ok_or_else(|| POSITION_MISSING.to_string())?;
    if start_run.run_index != end_run.run_index {
        return Err("the selection crosses a change of formatting, and Phase 1 edits inside one run (refused: edit_refusal_cross_run)".to_string());
    }
    let run_index = start_run.run_index;
    let char_start = start_run.char_start;
    let (rs, re) = run_span_in(model, lo.para, run_index)?;
    let element = &model.xml[rs..re];
    let edited = splice_text(element, lo.char_off - char_start, hi.char_off - char_start, "").ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    model.xml.replace_range(rs..re, &edited);
    model.reparse();
    merge_runs(model, lo.para)?;
    Ok(())
}

pub fn set_style(model: &mut DocModel, sel: Selection, style: Style, on: bool) -> Res<()> {
    guarded(model, |m| set_style_edit(m, sel, style, on))
}

fn set_style_edit(model: &mut DocModel, sel: Selection, style: Style, on: bool) -> Res<()> {
    let (lo, hi) = if (sel.anchor.para, sel.anchor.char_off) <= (sel.head.para, sel.head.char_off) {
        (sel.anchor, sel.head)
    } else {
        (sel.head, sel.anchor)
    };
    if lo.para != hi.para {
        return Err("the selection spans two paragraphs, which Phase 1 does not style together (refused: edit_refusal_cross_run)".to_string());
    }
    if lo.char_off == hi.char_off {
        return Err("nothing is selected, so there is no range to style (refused: edit_refusal_empty_selection)".to_string());
    }
    let _para = model.paragraphs.get(lo.para).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    
    split_at(model, lo.para, lo.char_off)?;
    split_at(model, lo.para, hi.char_off)?;
    let para = model.paragraphs.get(lo.para).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    let touched: Vec<usize> = para
        .runs
        .iter()
        .filter(|r| {
            let start = r.char_start;
            let end = r.char_start + r.text.chars().count();
            start >= lo.char_off && end <= hi.char_off
        })
        .map(|r| r.run_index)
        .collect();
    if touched.is_empty() {
        return Err("the selection covers no text (refused: edit_refusal_empty_selection)".to_string());
    }
    
    for run_index in touched.into_iter().rev() {
        let (rs, re) = run_span_in(model, lo.para, run_index)?;
        let element = model.xml[rs..re].to_string();
        let edited = apply_style(&element, style, on).ok_or_else(|| {
            "the run has no properties element this editor can extend (refused: edit_refusal_no_run_properties)".to_string()
        })?;
        model.xml.replace_range(rs..re, &edited);
    }
    model.reparse();
    merge_runs(model, lo.para)?;
    Ok(())
}

fn guarded<T>(model: &mut DocModel, edit: impl FnOnce(&mut DocModel) -> Res<T>) -> Res<T> {
    let before = model.xml.clone();
    match edit(model) {
        Ok(value) => {
            if model.xml != before {
                model.note_change(&before);
                model.push_undo(before);
            }
            Ok(value)
        }
        Err(e) => {
            model.xml = before;
            model.reparse();
            Err(e)
        }
    }
}

fn split_at(model: &mut DocModel, para_index: usize, char_off: usize) -> Res<()> {
    let para = model.paragraphs.get(para_index).ok_or_else(|| {
        POSITION_MISSING.to_string()
    })?;
    let total = para.text.chars().count();
    if char_off == 0 || char_off >= total {
        return Ok(());
    }
    let Some(run) = run_at(para, char_off) else { return Ok(()) };
    let local = char_off - run.char_start;
    if local == 0 || local == run.text.chars().count() {
        return Ok(()); 
    }
    let run_index = run.run_index;
    let (rs, re) = run_span_in(model, para_index, run_index)?;
    let element = model.xml[rs..re].to_string();
    let (left, right) = split_run(&element, local).ok_or_else(|| {
        "the run at that position holds more than text and its properties, so splitting it would change what it holds (refused: edit_refusal_run_content)".to_string()
    })?;
    model.xml.replace_range(rs..re, &format!("{left}{right}"));
    model.reparse();
    Ok(())
}

fn merge_runs(model: &mut DocModel, para_index: usize) -> Res<()> {
    loop {
        let mut pair: Option<(usize, usize, String)> = None;
        {
            let Some(para) = model.paragraphs.get(para_index) else { return Ok(()) };
            for window in para.runs.windows(2) {
                let (a, b) = (&window[0], &window[1]);
                if a.style != b.style {
                    continue;
                }
                let Ok((as_, ae)) = run_span_in(model, para_index, a.run_index) else { continue };
                let Ok((bs, be)) = run_span_in(model, para_index, b.run_index) else { continue };
                if ae != bs {
                    continue;
                }
                let left = model.xml[as_..ae].to_string();
                let right = model.xml[bs..be].to_string();
                let Some(merged) = join_runs(&left, &right) else { continue };
                pair = Some((as_, be, merged));
                break;
            }
        }
        let Some((start, end, merged)) = pair else { return Ok(()) };
        model.xml.replace_range(start..end, &merged);
        model.reparse();
    }
}

fn join_runs(left: &str, right: &str) -> Option<String> {
    let open_end = left.find('>')? + 1;
    let open_tag = &left[..open_end];
    if properties_of(left) != properties_of(right) {
        return None;
    }
    let text = format!("{}{}", plain_text(left), plain_text(right));
    
    split_run(left, left.chars().count())?;
    split_run(right, right.chars().count())?;
    Some(format!(
        "{open_tag}{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        properties_of(left),
        escape(&text)
    ))
}

fn split_run(element: &str, char_off: usize) -> Option<(String, String)> {
    let open_end = element.find('>')? + 1;
    let open_tag = &element[..open_end];
    let rpr = properties_of(element);
    let text = plain_text(element);
    
    let mut rest = element[open_end..].to_string();
    if let Some((ps, pe)) = properties_span(element) {
        rest = format!("{}{}", &element[open_end..ps], &element[pe..]);
    }
    while let Some(found) = find_tag(&rest, "<w:t", 0) {
        let gt = rest[found..].find('>')? + found + 1;
        let close = rest[gt..].find("</w:t>")? + gt + "</w:t>".len();
        rest.replace_range(found..close, "");
    }
    rest = rest.replace("</w:r>", "");
    if !rest.trim().is_empty() {
        return None;
    }
    let left_text: String = text.chars().take(char_off).collect();
    let right_text: String = text.chars().skip(char_off).collect();
    let make = |t: &str| {
        format!(
            "{open_tag}{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
            escape(t)
        )
    };
    Some((make(&left_text), make(&right_text)))
}

fn properties_of(element: &str) -> String {
    match properties_span(element) {
        Some((s, e)) => element[s..e].to_string(),
        None => String::new(),
    }
}

fn properties_span(element: &str) -> Option<(usize, usize)> {
    let at = find_tag(element, "<w:rPr", 0)?;
    let gt = element[at..].find('>')? + at + 1;
    if element[at..gt].ends_with("/>") {
        return Some((at, gt));
    }
    let close = element[gt..].find("</w:rPr>")? + gt + "</w:rPr>".len();
    Some((at, close))
}

pub fn save(model: &DocModel) -> Res<String> {
    let bytes = std::fs::read(&model.path).map_err(|e| format!("{}: {e}", model.path))?;
    let entries = read_directory(&bytes).map_err(|e| format!("{}: {e}", model.path))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{}: {e}", model.path))?;
    let main = pkg
        .main_part()
        .map_err(|e| format!("{}: {e}", model.path))?
        .ok_or_else(|| format!("{}: the package names no main document part", model.path))?;
    let entry = entries.iter().position(|e| e.name == main).ok_or_else(|| {
        format!("{}: {main} is not a part of the archive", model.path)
    })?;
    let new_bytes = replace_part(&bytes, &entries, entry, model.xml.as_bytes()).map_err(|e| format!("{}: {e}", model.path))?;
    let old = pkg
        .get(&main)
        .map_err(|e| format!("{}: {e}", model.path))?
        .ok_or_else(|| format!("{}: {main} has no bytes", model.path))?;
    let old = String::from_utf8(old).map_err(|_| format!("{}: {main} is not UTF-8 text", model.path))?;
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let inside = if old == model.xml {
        // Nothing changed, so there is nothing for the guard to bound.
        (0, old.len())
    } else {
        let spans = paragraph_spans(&old);
        match model.edited {
            Some((first, last)) => match (spans.get(first), spans.get(last)) {
                (Some(&(start, _)), Some(&(_, end))) => (start, end),
                _ => {
                    return Err(format!(
                        "{}: the paragraph this edit touched is not in the file on disk, so nothing was written",
                        model.path
                    ));
                }
            },
            None => {
                return Err(format!(
                    "{}: the text changed without an edit recording which paragraph it touched, so nothing was written",
                    model.path
                ));
            }
        }
    };
    check_before_writing(&bytes, &names, &main, &old, &model.xml, inside, &new_bytes).map_err(|e| format!("{}: {e}", model.path))?;
    crate::util::write_atomic(&model.path, &new_bytes)?;
    Ok(format!(
        "{}  [saved, {} bytes of {main} written, {} other parts copied unchanged]",
        model.path,
        model.xml.len(),
        entries.len() - 1
    ))
}

pub fn is_cluster_start(text: &str, char_off: usize) -> bool {
    crate::text::cluster::is_cluster_start(text, char_off)
}

fn check_cluster(para: &Para, char_off: usize) -> Res<()> {
    if is_cluster_start(&para.text, char_off) {
        return Ok(());
    }
    Err(format!(
        "character {char_off} of paragraph {} is inside a character built from several code points, and this editor only edits at character boundaries (refused: edit_refusal_mid_cluster)",
        para.index
    ))
}

fn run_at(para: &Para, char_off: usize) -> Option<&Run> {
    let total: usize = para.runs.iter().map(|r| r.text.chars().count()).sum();
    if char_off >= total {
        return para.runs.iter().rev().find(|r| !r.text.is_empty());
    }
    para.runs
        .iter()
        .find(|r| char_off >= r.char_start && char_off < r.char_start + r.text.chars().count())
}

fn run_span_in(model: &DocModel, para_index: usize, run_index: usize) -> Res<(usize, usize)> {
    let (ps, pe) = *paragraph_spans(&model.xml)
        .get(para_index)
        .ok_or_else(|| POSITION_MISSING.to_string())?;
    let body = &model.xml[ps..pe];
    let (rs, re) = *run_element_spans(body)
        .get(run_index)
        .ok_or_else(|| POSITION_MISSING.to_string())?;
    Ok((ps + rs, ps + re))
}

fn run_element_spans(body: &str) -> Vec<(usize, usize)> {
    scan_runs(body, true)
}

fn run_style(element: &str) -> Style {
    let mut style = Style::default();
    for (flag, slot) in [
        ("w:b", &mut style.bold),
        ("w:i", &mut style.italic),
        ("w:u", &mut style.underline),
        ("w:rtl", &mut style.rtl),
    ] {
        let needle = format!("<{flag}");
        if let Some(at) = find_tag(element, &needle, 0) {
            let gt = element[at..].find('>').map(|i| at + i + 1).unwrap_or(element.len());
            *slot = !tag_says_off(&element[at..gt]);
        }
    }
    style
}

/// What a `<w:b/>`-shaped tag says about its flag. Being there is not the
/// answer: the writer emits `<w:b w:val="0"/>` for a run it means not to be
/// bold, so a tag whose value says off is off, and only a tag with no value (or
/// one that says on) is on. The reader and the toggle both ask this one
/// function, so they cannot read the same tag two ways.
fn tag_says_off(tag: &str) -> bool {
    ["w:val=\"0\"", "w:val=\"false\"", "w:val=\"off\"", "w:val=\"none\""].iter().any(|off| tag.contains(off))
}

fn apply_style(element: &str, style: Style, on: bool) -> Option<String> {
    let mut out = element.to_string();
    for (flag, wanted) in [
        ("w:b", style.bold),
        ("w:i", style.italic),
        ("w:u", style.underline),
        ("w:rtl", style.rtl),
    ] {
        if !wanted {
            continue;
        }
        let open = format!("<{flag}");
        let insert = if flag == "w:u" { "<w:u w:val=\"single\"/>" } else { &format!("<{flag}/>") };
        if on {
            match find_tag(&out, &open, 0) {
                // A tag that is already there but says off is the writer's own
                // `<w:b w:val="0"/>`. Taking "the tag is there" for "the flag is
                // on" is how the press was lost, so the tag is replaced, not skipped.
                Some(at) => {
                    let gt = out[at..].find('>').map(|i| at + i + 1)?;
                    if tag_says_off(&out[at..gt]) {
                        out.replace_range(at..gt, insert);
                    }
                }
                None => {
                    let rpr = find_tag(&out, "<w:rPr", 0);
                    match rpr {
                        Some(at) => {
                            let gt = out[at..].find('>')? + at + 1;
                            let tag = &out[at..gt];
                            if tag.ends_with("/>") {
                                let name = tag.trim_end_matches("/>").trim_end_matches('>').to_string();
                                out.replace_range(at..gt, &format!("{name}>{insert}</w:rPr>"));
                            } else {
                                out.insert_str(gt, insert);
                            }
                        }
                        None => {
                            let gt = out.find('>')? + 1;
                            out.insert_str(gt, &format!("<w:rPr>{insert}</w:rPr>"));
                        }
                    }
                }
            }
        } else if let Some(at) = find_tag(&out, &open, 0) {
            let gt = out[at..].find('>')? + at + 1;
            let close = format!("</{flag}>");
            if out[at..gt].ends_with("/>") {
                out.replace_range(at..gt, "");
            } else if let Some(rel) = out[gt..].find(&close) {
                out.replace_range(at..gt + rel + close.len(), "");
            }
        }
    }
    Some(out)
}

fn splice_text(element: &str, from: usize, to: usize, insert: &str) -> Option<String> {
    
    let mut out = String::with_capacity(element.len() + insert.len());
    let mut at = 0;
    let mut seen = 0usize;
    let mut done = false;
    while let Some(found) = find_tag(element, "<w:t", at) {
        let gt = element[found..].find('>')? + found + 1;
        let self_closing = element[found..gt].ends_with("/>");
        let (content_start, content_end, next) = if self_closing {
            (gt, gt, gt)
        } else {
            let close = element[gt..].find("</w:t>")? + gt;
            (gt, close, close + "</w:t>".len())
        };
        let content = &element[content_start..content_end];
        let text = unescape(content);
        let len = text.chars().count();
        out.push_str(&element[at..found]);
        let local_from = from.saturating_sub(seen).min(len);
        let local_to = to.saturating_sub(seen).min(len);
        let mut new_text: String = text.chars().take(local_from).collect();
        new_text.push_str(insert);
        new_text.extend(text.chars().skip(local_to));
        
        let tag = &element[found..gt];
        let mut open_tag = if tag.ends_with("/>") { tag.trim_end_matches("/>").to_string() + ">" } else { tag.to_string() };
        let keeps_space = new_text.starts_with(' ') || new_text.ends_with(' ') || new_text.is_empty();
        if keeps_space && !open_tag.contains("xml:space") {
            open_tag = open_tag.replacen("<w:t", "<w:t xml:space=\"preserve\"", 1);
        }
        out.push_str(&open_tag);
        out.push_str(&escape(&new_text));
        out.push_str("</w:t>");
        at = next;
        seen += len;
        if seen >= to {
            done = true;
            break;
        }
    }
    if !done && seen < from {
        return None;
    }
    out.push_str(&element[at..]);
    Some(out)
}

#[cfg(test)]
mod replace_tests {
    use super::*;

    const CT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    const RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";

    fn folder() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-para-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn docx(name: &str, body: &str) -> String {
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
        );
        let bytes = sigha_formats::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", doc.as_bytes()),
        ])
        .unwrap();
        let path = folder().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn text_that_no_run_covers_is_refused_by_the_guard() {
        let path = docx("orphan.docx", "<w:p><w:r><w:t>alpha</w:t></w:r><w:t>orphan</w:t></w:p>");
        let err = set_paragraph_text(&path, 0, "gamma", None).expect_err("the orphan text would be left behind");
        assert!(err.contains("refused: edit_readonly_kept_text"), "{err}");
    }

    #[test]
    fn a_plain_paragraph_is_still_replaced() {
        let path = docx("plain.docx", "<w:p><w:r><w:t>one</w:t></w:r><w:r><w:t>two</w:t></w:r></w:p>");
        set_paragraph_text(&path, 0, "delta", None).unwrap();
        assert_eq!(paragraph_text(&path, 0).unwrap(), "delta");
    }

    fn part_bytes(path: &str, name: &str) -> Vec<u8> {
        let bytes = std::fs::read(path).unwrap();
        let mut pkg = sigha_formats::opc::Package::open(&bytes, sigha_formats::opc::Limits::DOCUMENT).unwrap();
        pkg.get(name).unwrap().unwrap()
    }

    #[test]
    fn a_document_with_a_macro_saves_and_keeps_the_macro() {
        let path = docx_with_macro("macro.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        let before = part_bytes(&path, "word/vbaProject.bin");
        let said = set_paragraph_text(&path, 0, "gamma", None).unwrap();
        assert_eq!(paragraph_text(&path, 0).unwrap(), "gamma");
        assert_eq!(part_bytes(&path, "word/vbaProject.bin"), before, "the macro must come back byte for byte");
        assert!(said.contains("vbaProject.bin"), "{said}");
    }

    fn docx_with_macro(name: &str, body: &str) -> String {
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
        );
        let bytes = sigha_formats::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", doc.as_bytes()),
            ("word/vbaProject.bin", b"\x01\x02\x03macro-bytes\x04".as_slice()),
        ])
        .unwrap();
        let path = folder().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }

    fn document_part(path: &str) -> String {
        let bytes = std::fs::read(path).unwrap();
        let mut pkg = sigha_formats::opc::Package::open(&bytes, sigha_formats::opc::Limits::DOCUMENT).unwrap();
        String::from_utf8(pkg.get("word/document.xml").unwrap().unwrap()).unwrap()
    }

    #[test]
    fn a_paragraph_with_a_tab_is_replaced_and_keeps_its_tab() {
        let path = docx("tab-editable.docx", "<w:p><w:r><w:t>alpha</w:t><w:tab/><w:t>beta</w:t></w:r></w:p>");
        set_paragraph_text(&path, 0, "gamma", None).unwrap();
        assert_eq!(paragraph_text(&path, 0).unwrap(), "gamma");
        assert!(document_part(&path).contains("<w:tab/>"), "the tab must survive the edit");
    }

    #[test]
    fn a_paragraph_holding_a_text_box_is_replaced_and_keeps_the_box() {
        let body = "<w:p><w:r><w:t>lead</w:t></w:r><w:r><w:t>two</w:t><w:drawing><w:txbxContent><w:p><w:r><w:t>Inner</w:t></w:r></w:p></w:txbxContent></w:drawing></w:r></w:p>";
        let path = docx("box-editable.docx", body);
        assert_eq!(paragraph_text(&path, 0).unwrap(), "leadtwo", "the box's text is not part of the paragraph");
        set_paragraph_text(&path, 0, "delta", None).unwrap();
        assert_eq!(paragraph_text(&path, 0).unwrap(), "delta");
        assert!(document_part(&path).contains("Inner"), "the text box must survive the edit");
    }

    #[cfg(unix)]
    #[test]
    fn a_save_keeps_the_mode_the_file_had() {
        use std::os::unix::fs::PermissionsExt;
        let path = docx("mode.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        set_paragraph_text(&path, 0, "gamma", None).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the file must stay readable by its owner only");
    }

    #[test]
    fn the_check_refuses_an_archive_whose_other_parts_changed() {
        let path = docx("check-parts.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        let bytes = std::fs::read(&path).unwrap();
        let entries = read_directory(&bytes).unwrap();
        let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
        let xml = document_part(&path);
        let rels = part_bytes(&path, "_rels/.rels");
        let tampered = sigha_formats::zip_write::zip(&[
            ("[Content_Types].xml", b"<Types/>".as_slice()),
            ("_rels/.rels", rels.as_slice()),
            ("word/document.xml", xml.as_bytes()),
        ])
        .unwrap();
        let err = check_before_writing(&bytes, &names, "word/document.xml", &xml, &xml, (0, xml.len()), &tampered)
            .expect_err("a part the edit did not touch changed, so this must be refused");
        assert!(err.contains("[Content_Types].xml"), "{err}");
    }

    #[test]
    fn the_check_refuses_a_change_outside_the_paragraph() {
        let path = docx("check-outside.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p><w:p><w:r><w:t>beta</w:t></w:r></w:p>");
        let bytes = std::fs::read(&path).unwrap();
        let entries = read_directory(&bytes).unwrap();
        let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
        let xml = document_part(&path);
        let (start, end) = paragraph_spans(&xml)[0];
        let mut new_xml = xml.clone();
        let at = new_xml.rfind("beta").unwrap();
        new_xml.replace_range(at..at + 4, "BETA");
        let main = entries.iter().position(|e| e.name == "word/document.xml").unwrap();
        let new_bytes = replace_part(&bytes, &entries, main, new_xml.as_bytes()).unwrap();
        let err = check_before_writing(&bytes, &names, "word/document.xml", &xml, &new_xml, (start, end), &new_bytes)
            .expect_err("the change is in another paragraph, so this must be refused");
        assert!(err.contains("outside the paragraph"), "{err}");
    }

    #[test]
    fn a_paragraph_that_gained_text_since_the_read_is_refused() {
        let path = docx("stale.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        let shown = paragraph_text(&path, 0).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let entries = read_directory(&bytes).unwrap();
        let xml = document_part(&path);
        let wider = xml.replace("alpha", "alpha and a sentence someone else added");
        let main = entries.iter().position(|e| e.name == "word/document.xml").unwrap();
        let new_bytes = replace_part(&bytes, &entries, main, wider.as_bytes()).unwrap();
        std::fs::write(&path, &new_bytes).unwrap();
        let err = set_paragraph_text(&path, 0, "gamma", Some(&shown)).expect_err("the paragraph changed since the read");
        assert!(err.contains("edit_refusal_text_mismatch"), "{err}");
        assert_eq!(
            paragraph_text(&path, 0).unwrap(),
            "alpha and a sentence someone else added",
            "the other change must survive"
        );
    }

    #[test]
    fn a_paragraph_that_still_says_what_was_shown_is_replaced() {
        let path = docx("fresh.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        let shown = paragraph_text(&path, 0).unwrap();
        set_paragraph_text(&path, 0, "gamma", Some(&shown)).unwrap();
        assert_eq!(paragraph_text(&path, 0).unwrap(), "gamma");
    }
}

#[cfg(test)]
mod edit_flag_tests {
    use super::*;

    const CT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    const RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";

    fn docx(name: &str, body: &str) -> String {
        let dir = std::env::temp_dir().join(format!("sigha-flags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
        );
        let bytes = sigha_formats::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", doc.as_bytes()),
        ])
        .unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }

    fn document_part(path: &str) -> String {
        let bytes = std::fs::read(path).unwrap();
        let mut pkg = sigha_formats::opc::Package::open(&bytes, sigha_formats::opc::Limits::DOCUMENT).unwrap();
        String::from_utf8(pkg.get("word/document.xml").unwrap().unwrap()).unwrap()
    }

    #[test]
    fn a_bold_press_turns_bold_on_in_a_run_the_writer_switched_off() {
        // The writer says `<w:b w:val="0"/>` on a run it means not to be bold.
        // The toggle looked for `<w:b`, found this tag, and decided there was
        // nothing to do, so the press was lost and the run stayed not bold.
        let path = docx("bold-off.docx", r#"<w:p><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>alpha</w:t></w:r></w:p>"#);
        let mut model = open_model(&path).unwrap();
        let at = Pos { para: 0, char_off: 0 };
        assert!(!char_style_at(&model, at).unwrap().bold, "the run says w:val=\"0\", so it is not bold before the press");
        let sel = Selection { anchor: Pos { para: 0, char_off: 0 }, head: Pos { para: 0, char_off: 5 } };
        set_style(&mut model, sel, Style { bold: true, ..Style::default() }, true).unwrap();
        assert!(char_style_at(&model, at).unwrap().bold, "the press has to turn bold on, not be lost to a tag that already says off");
        save(&model).unwrap();
        let xml = document_part(&path);
        assert!(!xml.contains("w:val=\"0\""), "the saved run must not still say bold is off: {xml}");
    }

    #[test]
    fn a_numeric_character_reference_reads_as_the_character_it_names() {
        // `&#13;` is a carriage return, not the six characters that spell it.
        // Read as text, a keystroke on the same line escaped its `&` and wrote
        // `&amp;#13;` into the file, so the document gained a literal entity.
        let path = docx("char-ref.docx", "<w:p><w:r><w:t>alpha&#13;beta</w:t></w:r></w:p>");
        let mut model = open_model(&path).unwrap();
        assert_eq!(model.paragraphs[0].text, "alpha\rbeta", "&#13; is one carriage return, not six characters");
        insert_text(&mut model, Pos { para: 0, char_off: 5 }, "X").unwrap();
        save(&model).unwrap();
        let xml = document_part(&path);
        assert!(!xml.contains("&amp;#13;"), "the reference must not be escaped into text: {xml}");
        assert!(xml.contains("&#13;"), "the carriage return has to be written as the reference it came from: {xml}");
    }

    #[test]
    fn a_save_that_reached_past_the_paragraph_the_edit_touched_is_refused() {
        // The guard is told which paragraph the edit was allowed to change.
        // `save` used to tell it "the whole document", so neither arm could
        // fire and a change to another paragraph was written without a word.
        let path = docx("guard-live.docx", "<w:p><w:r><w:t>alpha</w:t></w:r></w:p><w:p><w:r><w:t>beta</w:t></w:r></w:p>");
        let mut model = open_model(&path).unwrap();
        insert_text(&mut model, Pos { para: 0, char_off: 5 }, "!").unwrap();
        let at = model.xml.rfind("beta").expect("the second paragraph is in the text");
        model.xml.replace_range(at..at + 4, "BETA");
        let err = save(&model).expect_err("a change outside the paragraph the edit touched has to be refused");
        assert!(err.contains("outside the paragraph"), "{err}");
        assert_eq!(paragraph_text(&path, 1).unwrap(), "beta", "the refused save has to leave the file as it was");
    }
}
