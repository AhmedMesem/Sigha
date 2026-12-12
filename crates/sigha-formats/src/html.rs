#![allow(clippy::indexing_slicing)]

use core::fmt;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_input: usize,
    pub max_depth: usize,
    pub max_nodes: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits {
        max_input: 32 << 20,
        max_depth: 256,
        max_nodes: 1_000_000,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge(usize),
    TooDeep(usize),
    TooManyNodes,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLarge(n) => write!(f, "html: input of {n} bytes is past the limit"),
            Error::TooDeep(n) => write!(f, "html: elements nested deeper than {n}"),
            Error::TooManyNodes => write!(f, "html: too many elements"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct El {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Text(String),
    El(El),
}

impl El {
    fn new(name: &str) -> El {
        El { name: name.to_string(), attrs: Vec::new(), children: Vec::new() }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Text(_) => { sigha_base::law!(catchall); None },
        })
    }

    pub fn own_text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            if let Node::Text(t) = n {
                s.push_str(t);
            }
        }
        s
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        self.walk(&mut |t| s.push_str(t));
        s
    }

    fn walk(&self, f: &mut impl FnMut(&str)) {
        for n in &self.children {
            match n {
                Node::Text(t) => f(t),
                Node::El(e) => e.walk(f),
            }
        }
    }
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta"
            | "param" | "source" | "track" | "wbr"
    )
}

fn is_raw(name: &str) -> bool {
    matches!(name, "script" | "style")
}

fn closes_p(name: &str) -> bool {
    matches!(
        name,
        "address" | "article" | "aside" | "blockquote" | "div" | "dl" | "fieldset" | "figure"
            | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hr"
            | "main" | "nav" | "ol" | "p" | "pre" | "section" | "table" | "ul"
    )
}

pub fn parse(input: &[u8], lim: Limits) -> Result<El, Error> {
    if input.len() > lim.max_input {
        return Err(Error::TooLarge(input.len()));
    }
    let s = String::from_utf8_lossy(input).into_owned();
    let b = s.as_bytes();
    let mut stack: Vec<El> = vec![El::new("#root")];
    let mut nodes = 0usize;
    let mut i = 0usize;

    while i < b.len() {
        if b[i] != b'<' {
            let start = i;
            while i < b.len() && b[i] != b'<' {
                i += 1;
            }
            push_text(&mut stack, &s[start..i]);
            continue;
        }
        
        if b[i..].starts_with(b"<!--") {
            i = skip_past(b, i + 4, b"-->");
            continue;
        }
        
        if b[i..].starts_with(b"<!") || b[i..].starts_with(b"<?") {
            i = skip_past(b, i + 2, b">");
            continue;
        }
        
        if b[i..].starts_with(b"</") {
            let (name, after) = read_name(b, i + 2);
            i = skip_past(b, after, b">");
            if name.is_empty() {
                continue;
            }
            if let Some(pos) = stack.iter().rposition(|e| e.name == name) {
                while stack.len() > pos.max(1) {
                    let done = match stack.pop() {
                        Some(e) => e,
                        None => break,
                    };
                    nodes += 1;
                    if nodes > lim.max_nodes {
                        return Err(Error::TooManyNodes);
                    }
                    attach(&mut stack, done);
                }
            }
            continue;
        }
        
        let (name, mut j) = read_name(b, i + 1);
        if name.is_empty() {
            
            push_text(&mut stack, "<");
            i += 1;
            continue;
        }
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut self_close = false;
        loop {
            while j < b.len() && is_ws(b[j]) {
                j += 1;
            }
            if j >= b.len() {
                break;
            }
            match b[j] {
                b'>' => {
                    j += 1;
                    break;
                }
                b'/' => {
                    self_close = true;
                    j += 1;
                    continue;
                }
                _ => {}
            }
            let (an, nj) = read_attr_name(b, j);
            j = nj;
            if an.is_empty() {
                j += 1;
                continue;
            }
            while j < b.len() && is_ws(b[j]) {
                j += 1;
            }
            let mut val = String::new();
            if j < b.len() && b[j] == b'=' {
                j += 1;
                while j < b.len() && is_ws(b[j]) {
                    j += 1;
                }
                if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                    let q = b[j];
                    j += 1;
                    let start = j;
                    while j < b.len() && b[j] != q {
                        j += 1;
                    }
                    val = unescape(&s[start..j]);
                    if j < b.len() {
                        j += 1;
                    }
                } else {
                    let start = j;
                    while j < b.len() && !is_ws(b[j]) && b[j] != b'>' {
                        j += 1;
                    }
                    val = unescape(&s[start..j]);
                }
            }
            if !attrs.iter().any(|(k, _)| *k == an) {
                attrs.push((an, val));
            }
        }
        i = j;
        if is_raw(&name) {
            
            let end = match find_ci(b, i, format!("</{name}").as_bytes()) {
                Some(at) => at,
                None => b.len(),
            };
            i = skip_past(b, end, b">").max(i);
            let el = El { name, attrs, children: Vec::new() };
            nodes += 1;
            if nodes > lim.max_nodes {
                return Err(Error::TooManyNodes);
            }
            attach(&mut stack, el);
            continue;
        }
        if closes_p(&name)
            && let Some(pos) = stack.iter().rposition(|e| e.name == "p")
        {
            while stack.len() > pos {
                let done = match stack.pop() {
                    Some(e) => e,
                    None => break,
                };
                nodes += 1;
                if nodes > lim.max_nodes {
                    return Err(Error::TooManyNodes);
                }
                attach(&mut stack, done);
            }
        }
        if stack.len() >= lim.max_depth {
            return Err(Error::TooDeep(lim.max_depth));
        }
        nodes += 1;
        if nodes > lim.max_nodes {
            return Err(Error::TooManyNodes);
        }
        if self_close || is_void(&name) {
            let el = El { name, attrs, children: Vec::new() };
            attach(&mut stack, el);
        } else {
            stack.push(El { name, attrs, children: Vec::new() });
        }
    }
    while stack.len() > 1 {
        let done = match stack.pop() {
            Some(e) => e,
            None => break,
        };
        attach(&mut stack, done);
    }
    match stack.pop() {
        Some(root) => Ok(root),
        None => Ok(El::new("#root")),
    }
}

fn attach(stack: &mut [El], el: El) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Node::El(el));
    }
}

fn push_text(stack: &mut [El], raw: &str) {
    
    if stack.iter().any(|e| e.name == "pre") {
        let text = unescape(raw);
        if text.is_empty() {
            return;
        }
        let Some(parent) = stack.last_mut() else { return };
        match parent.children.last_mut() {
            Some(Node::Text(last)) => last.push_str(&text),
            _ => parent.children.push(Node::Text(text)),
        }
        return;
    }
    let mut t = String::with_capacity(raw.len());
    let mut pending = false;
    for c in unescape(raw).chars() {
        if is_ws_char(c) {
            pending = true;
            continue;
        }
        if pending {
            t.push(' ');
            pending = false;
        }
        t.push(c);
    }
    if pending {
        t.push(' ');
    }
    if t.is_empty() {
        return;
    }
    let Some(parent) = stack.last_mut() else { return };
    match parent.children.last_mut() {
        Some(Node::Text(last)) => {
            let add = if last.ends_with(' ') && t.starts_with(' ') { &t[1..] } else { &t[..] };
            last.push_str(add);
        }
        _ => parent.children.push(Node::Text(t)),
    }
}

fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

fn is_ws_char(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0c}')
}

fn skip_past(b: &[u8], from: usize, pat: &[u8]) -> usize {
    let mut i = from;
    while i < b.len() {
        if b[i..].starts_with(pat) {
            return i + pat.len();
        }
        i += 1;
    }
    b.len()
}

fn find_ci(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    if pat.is_empty() || b.len() < pat.len() {
        return None;
    }
    let mut i = from;
    while i + pat.len() <= b.len() {
        if b[i..i + pat.len()].eq_ignore_ascii_case(pat) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn read_name(b: &[u8], from: usize) -> (String, usize) {
    let mut i = from;
    while i < b.len() && !is_ws(b[i]) && !matches!(b[i], b'>' | b'/') {
        i += 1;
    }
    let name = String::from_utf8_lossy(&b[from..i]).to_ascii_lowercase();
    (name, i)
}

fn read_attr_name(b: &[u8], from: usize) -> (String, usize) {
    let mut i = from;
    while i < b.len() && !is_ws(b[i]) && !matches!(b[i], b'=' | b'>' | b'/') {
        i += 1;
    }
    let name = String::from_utf8_lossy(&b[from..i]).to_ascii_lowercase();
    (name, i)
}

pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let semi = tail.find(';');
        let mut done = false;
        if let Some(end) = semi {
            let name = &tail[..end];
            if !name.is_empty() && name.len() <= 12 {
                let decoded = if let Some(num) = name.strip_prefix('#') {
                    let n = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num.parse::<u32>().ok()
                    };
                    n.and_then(|n| char::from_u32(n).or(Some('\u{fffd}')))
                } else {
                    named(name)
                };
                if let Some(c) = decoded {
                    out.push(c);
                    rest = &tail[end + 1..];
                    done = true;
                }
            }
        }
        if !done {
            out.push('&');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "thinsp" => '\u{2009}',
        "zwnj" => '\u{200c}',
        "zwj" => '\u{200d}',
        "shy" => '\u{ad}',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "hellip" => '\u{2026}',
        "bull" => '\u{2022}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "trade" => '\u{2122}',
        "deg" => '\u{b0}',
        "middot" => '\u{b7}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        "frac12" => '\u{bd}',
        "frac14" => '\u{bc}',
        "frac34" => '\u{be}',
        "times" => '\u{d7}',
        "divide" => '\u{f7}',
        "plusmn" => '\u{b1}',
        "eacute" => '\u{e9}',
        "egrave" => '\u{e8}',
        "agrave" => '\u{e0}',
        "ccedil" => '\u{e7}',
        "uuml" => '\u{fc}',
        "ouml" => '\u{f6}',
        "auml" => '\u{e4}',
        "szlig" => '\u{df}',
        "ntilde" => '\u{f1}',
        _ => return None,
    })
}

use sigha_base::model::{text_of, Block, Doc, Inline, TableBuf};

enum Ev<'a> {
    Start(&'a El),
    End(&'a El),
    Text(&'a str),
}

fn walk_events<'a>(el: &'a El, out: &mut Vec<Ev<'a>>) {
    out.push(Ev::Start(el));
    for n in &el.children {
        match n {
            Node::Text(t) => out.push(Ev::Text(t)),
            Node::El(c) => walk_events(c, out),
        }
    }
    out.push(Ev::End(el));
}

fn attr_of<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

pub fn parse_doc(input: &[u8], lim: Limits) -> Result<Doc, Error> {
    let root = parse(input, lim)?;
    let mut evs: Vec<Ev> = Vec::new();
    for e in root.elements() {
        walk_events(e, &mut evs);
    }
    let mut doc = Doc::new();
    let mut cur: Vec<Inline> = Vec::new();
    let mut bold = 0i32;
    let mut italic = 0i32;
    let mut code = 0i32;
    let mut link: Option<String> = None;
    let mut skip = 0i32; 
    let mut in_head = false;
    let mut pre = false;
    let mut pre_buf = String::new();
    let mut quote_depth = 0i32;
    let mut list_stack: Vec<(bool, u64)> = Vec::new();
    let mut heading: Option<u8> = None;

    let mut tbl: Option<TableBuf> = None;
    let mut tbl_rtl = false;
    let mut row: Vec<String> = Vec::new();
    let mut cell: Option<String> = None;
    let mut row_is_header = false;

    fn flush_para(doc: &mut Doc, cur: &mut Vec<Inline>, quote_depth: i32) {
        let txt = text_of(cur);
        if !txt.trim().is_empty() {
            if quote_depth > 0 {
                doc.push(Block::Quote(std::mem::take(cur)));
            } else {
                doc.push(Block::Para(std::mem::take(cur)));
            }
        } else {
            cur.clear();
        }
    }

    for ev in &evs {
        let (name, attrs, selfclosing) = match ev {
            Ev::Start(e) => (e.name.as_str(), e.attrs.as_slice(), false),
            Ev::End(e) => {
                let tag = e.name.as_str();
                match tag {
                    "script" | "style" => skip = (skip - 1).max(0),
                    "head" => in_head = false,
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        bold = (bold - 1).max(0);
                        let level = heading.take().unwrap_or(tag[1..].parse::<u8>().unwrap_or(1));
                        let mut keep = std::mem::take(&mut cur);
                        for i in keep.iter_mut() {
                            i.bold = true;
                        }
                        if !text_of(&keep).trim().is_empty() {
                            doc.push(Block::Heading(level, keep));
                        }
                    }
                    "p" | "div" | "section" | "article" | "header" | "footer" | "main" => {
                        flush_para(&mut doc, &mut cur, quote_depth)
                    }
                    "strong" | "b" => bold = (bold - 1).max(0),
                    "em" | "i" => italic = (italic - 1).max(0),
                    "code" | "tt" | "kbd" => code = (code - 1).max(0),
                    "pre" => {
                        pre = false;
                        let t = std::mem::take(&mut pre_buf);
                        doc.push(Block::Code(t.trim_end().to_string()));
                    }
                    "blockquote" => {
                        flush_para(&mut doc, &mut cur, quote_depth);
                        quote_depth = (quote_depth - 1).max(0);
                    }
                    "ul" | "ol" => {
                        flush_para(&mut doc, &mut cur, quote_depth);
                        list_stack.pop();
                    }
                    "li" => {
                        let txt = text_of(&cur);
                        if !txt.trim().is_empty() {
                            
                            let (ordered, _) = list_stack.last().copied().unwrap_or((false, 1));
                            let inl = std::mem::take(&mut cur);
                            let level = (list_stack.len().saturating_sub(1)) as u8;
                            match doc.blocks.last_mut() {
                                Some(Block::List { ordered: o, items }) if *o == ordered => {
                                    items.push((level, inl));
                                }
                                _ => doc.push(Block::List {
                                    ordered,
                                    items: vec![(level, inl)],
                                }),
                            }
                        }
                    }
                    "a" => link = None,
                    "table" => {
                        if let Some((h, r)) = tbl.take() {
                            doc.push(Block::table_in(h, r, tbl_rtl));
                            tbl_rtl = false;
                        }
                    }
                    "tr" => {
                        if row_is_header {
                            if let Some(t) = tbl.as_mut() {
                                t.0 = Some(row.clone());
                            }
                        } else if !row.is_empty()
                            && let Some(t) = tbl.as_mut() {
                                t.1.push(row.clone());
                            }
                        row.clear();
                    }
                    "td" | "th" => {
                        if let Some(c) = cell.take() {
                            row.push(sigha_text::script::tidy_spaces(&c));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            Ev::Text(t) => {
                let t: &str = t;
                if skip > 0 {
                    continue;
                }
                if pre {
                    pre_buf.push_str(t);
                    continue;
                }
                if in_head {
                    if doc.title.is_none() {
                        let tt = t.trim();
                        if !tt.is_empty() {
                            doc.title = Some(tt.to_string());
                        }
                    }
                    continue;
                }
                let txt = t.replace(['\n', '\r', '\t'], " ");
                let txt = if txt.trim().is_empty() {
                    " ".to_string()
                } else {
                    txt
                };
                if let Some(c) = cell.as_mut() {
                    c.push_str(&txt);
                    continue;
                }
                cur.push(Inline {
                    text: txt,
                    bold: bold > 0,
                    italic: italic > 0,
                    code: code > 0,
                    link: link.clone(),
                });
                continue;
            }
        };

        let tag = name;
        match tag {
            "script" | "style" => {
                if !selfclosing {
                    skip += 1
                }
            }
            "head" => in_head = true,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                bold += 1;
                heading = Some(tag[1..].parse::<u8>().unwrap_or(1));
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "body" => {
                if !selfclosing {
                    flush_para(&mut doc, &mut cur, quote_depth)
                }
            }
            "br" => cur.push(Inline::new("\n")),
            "hr" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                doc.push(Block::Rule);
            }
            "strong" | "b" => bold += 1,
            "em" | "i" => italic += 1,
            "code" | "tt" | "kbd" => code += 1,
            "pre" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                pre = true;
                pre_buf.clear();
            }
            "blockquote" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                quote_depth += 1;
            }
            "ul" | "ol" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                list_stack.push((tag == "ol", 0));
            }
            "li" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                if let Some(top) = list_stack.last_mut() {
                    top.1 += 1;
                }
            }
            "a" => {
                if let Some(h) = attr_of(attrs, "href") {
                    link = Some(h.to_string());
                }
            }
            "img" => {
                let alt = attr_of(attrs, "alt").unwrap_or("").to_string();
                let srcv = attr_of(attrs, "src").unwrap_or("").to_string();
                if !alt.is_empty() {
                    cur.push(Inline {
                        text: format!("[image: {}]", alt),
                        bold: false,
                        italic: false,
                        code: false,
                        link: Some(srcv),
                    });
                }
            }
            "table" => {
                flush_para(&mut doc, &mut cur, quote_depth);
                
                tbl_rtl = attr_of(attrs, "dir").map(|d| d.eq_ignore_ascii_case("rtl")).unwrap_or(false)
                    || attr_of(attrs, "style")
                        .map(|st| {
                            let t: String = st.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
                            t.contains("direction:rtl")
                        })
                        .unwrap_or(false);
                tbl = Some((None, Vec::new()));
            }
            "tr" => {
                row.clear();
                row_is_header = false;
            }
            "th" => {
                row_is_header = true;
                cell = Some(String::new());
            }
            "td" => cell = Some(String::new()),
            _ => {}
        }
    }
    flush_para(&mut doc, &mut cur, quote_depth);
    Ok(doc)
}

#[cfg(test)]
mod html_fixture {
    use super::*;
    use sigha_base::model::{Block, Inline};

    /// A page with the things a person's document actually holds: a heading, a
    /// paragraph with a bold run and a link whose own href carries an ampersand,
    /// an entity in the text, and a paragraph whose closing tag is missing.
    const PAGE: &str = r#"<!DOCTYPE html>
<html><head><title>a page</title></head><body>
<h1>Heading one</h1>
<p>plain <b>bold</b> and a <a href="https://example.com/x?a=1&amp;b=2">link</a> and caf&#233; &amp; tea</p>
<p>unclosed paragraph
<p>next one</p>
</body></html>"#;

    fn all_inlines(d: &Doc) -> Vec<Inline> {
        let mut out = Vec::new();
        for b in &d.blocks {
            match b {
                Block::Heading(_, i) | Block::Para(i) | Block::Quote(i) => out.extend(i.iter().cloned()),
                Block::List { items, .. } => {
                    for (_, i) in items {
                        out.extend(i.iter().cloned());
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn text_of(d: &Doc) -> String {
        all_inlines(d).into_iter().map(|i| i.text).collect::<Vec<_>>().join("")
    }

    #[test]
    fn a_page_keeps_its_heading_its_bold_run_its_link_and_its_entities() {
        let d = parse_doc(PAGE.as_bytes(), Limits::DEFAULT).expect("the page parses");

        let head = d.blocks.first();
        assert!(
            matches!(head, Some(Block::Heading(1, _))),
            "the first block is the h1: {head:?}"
        );
        if let Some(Block::Heading(1, inl)) = head {
            assert!(
                inl.iter().any(|i| i.text.contains("Heading one") && i.bold),
                "a heading is a heading and is bold: {inl:?}"
            );
        }

        let inl = all_inlines(&d);
        assert!(
            inl.iter().any(|i| i.text == "bold" && i.bold && !i.italic),
            "the run inside <b> is carried as bold text and nothing else: {inl:?}"
        );
        assert_eq!(
            inl.iter().find(|i| i.link.is_some()).and_then(|i| i.link.clone()),
            Some("https://example.com/x?a=1&b=2".to_string()),
            "the link's own href is decoded, not left with the entity in it: {inl:?}"
        );
        let text = text_of(&d);
        assert!(text.contains("café"), "a numeric entity becomes its character: {text}");
        assert!(text.contains(" & "), "and an escaped ampersand becomes an ampersand: {text}");

        // A paragraph with no closing tag still ends where the next one starts,
        // so its text does not run into the paragraph after it.
        let unclosed = text.find("unclosed paragraph").expect("the unclosed paragraph is read");
        let next = text.find("next one").expect("the paragraph after it is read");
        assert!(unclosed < next, "the two paragraphs are read in order: {text}");
    }

    #[test]
    fn a_page_past_the_depth_limit_is_refused_rather_than_read_halfway() {
        let deep = format!("{}{}{}", "<div>".repeat(40), "text", "</div>".repeat(40));
        let limits = Limits { max_input: 1 << 20, max_depth: 8, max_nodes: 1_000 };
        let got = match parse_doc(deep.as_bytes(), limits) {
            Ok(_) => "it was read".to_string(),
            Err(Error::TooDeep(_)) => "too deep".to_string(),
            Err(other) => format!("{other:?}"),
        };
        assert_eq!(got, "too deep", "a page past the depth limit is refused as too deep");
    }
}
