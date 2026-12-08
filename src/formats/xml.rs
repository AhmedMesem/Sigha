






use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_input: usize,
    pub max_depth: usize,
    pub max_elements: usize,
    pub max_attrs: usize,
    pub max_nodes: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits { max_input: 32 << 20, max_depth: 256, max_elements: 2_000_000, max_attrs: 256, max_nodes: 4_000_000 };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge(usize),
    TooDeep(usize),
    TooManyElements(usize),
    TooManyAttrs(usize),
    TooManyNodes(usize),
    Doctype,
    Encoding,
    BadEntity { at: usize },
    Syntax { at: usize, msg: &'static str },
    NoRoot,
}

impl Error {
    pub fn is_limit(&self) -> bool {
        matches!(self, Error::TooLarge(_) | Error::TooDeep(_) | Error::TooManyElements(_) | Error::TooManyAttrs(_) | Error::TooManyNodes(_))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::TooLarge(n) => write!(f, "the XML is larger than {n} bytes"),
            Error::TooDeep(n) => write!(f, "XML elements are nested deeper than {n} levels"),
            Error::TooManyElements(n) => write!(f, "the XML holds more than {n} elements"),
            Error::TooManyAttrs(n) => write!(f, "an XML element has more than {n} attributes"),
            Error::TooManyNodes(n) => write!(f, "the XML holds more than {n} nodes"),
            Error::Doctype => write!(f, "the XML has a document type declaration, which is not accepted"),
            Error::Encoding => write!(f, "the XML is not valid UTF-8"),
            Error::BadEntity { at } => write!(f, "undefined or invalid entity at byte {at}"),
            Error::Syntax { at, msg } => write!(f, "malformed XML at byte {at}: {msg}"),
            Error::NoRoot => write!(f, "the XML has no root element"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    El(El),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct El {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}


pub fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl El {
    pub fn local(&self) -> &str {
        local(&self.name)
    }

    
    
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).or_else(|| self.attrs.iter().find(|(k, _)| local(k) == name)).map(|(_, v)| v.as_str())
    }

    
    pub fn attr_prefixed(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.contains(':') && local(k) == name).map(|(_, v)| v.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|n| if let Node::El(e) = n { Some(e) } else { None })
    }

    pub fn child(&self, name: &str) -> Option<&El> {
        self.elements().find(|e| e.local() == name)
    }

    
    pub fn text(&self) -> String {
        let mut s = String::new();
        fn go(e: &El, s: &mut String) {
            for n in &e.children {
                match n {
                    Node::Text(t) => s.push_str(t),
                    Node::El(c) => go(c, s),
                }
            }
        }
        go(self, &mut s);
        s
    }
}


pub fn unescape(s: &str, at: usize) -> Result<Cow<'_, str>, Error> {
    if !s.contains('&') {
        return Ok(Cow::Borrowed(s));
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut off = at;
    while let Some(i) = rest.find('&') {
        out.push_str(rest.get(..i).unwrap_or(""));
        let after = rest.get(i + 1..).unwrap_or("");
        let semi = after.find(';').filter(|&j| j <= 10).ok_or(Error::BadEntity { at: off + i })?;
        let name = after.get(..semi).unwrap_or("");
        let ch = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            n if n.starts_with("#x") || n.starts_with("#X") => {
                char_of(u32::from_str_radix(n.get(2..).unwrap_or(""), 16).ok(), off + i)?
            }
            n if n.starts_with('#') => char_of(n.get(1..).unwrap_or("").parse::<u32>().ok(), off + i)?,
            _ => return Err(Error::BadEntity { at: off + i }),
        };
        out.push(ch);
        off += i + 2 + semi;
        rest = after.get(semi + 1..).unwrap_or("");
    }
    out.push_str(rest);
    Ok(Cow::Owned(out))
}

fn char_of(n: Option<u32>, at: usize) -> Result<char, Error> {
    let c = n.and_then(char::from_u32).ok_or(Error::BadEntity { at })?;
    
    if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') || c == '\u{fffe}' || c == '\u{ffff}' {
        return Err(Error::BadEntity { at });
    }
    Ok(c)
}

fn is_name_byte(b: u8) -> bool {
    !(b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>' | b'<' | b'"' | b'\''))
}

pub fn parse(bytes: &[u8]) -> Result<El, Error> {
    parse_with(bytes, &Limits::DEFAULT)
}

pub fn parse_with(bytes: &[u8], limits: &Limits) -> Result<El, Error> {
    if bytes.len() > limits.max_input {
        return Err(Error::TooLarge(limits.max_input));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let src = std::str::from_utf8(bytes).map_err(|_| Error::Encoding)?;
    let mut stack: Vec<El> = Vec::new();
    let mut root: Option<El> = None;
    let (mut pos, mut elements, mut nodes) = (0usize, 0usize, 0usize);
    let syntax = |at: usize, msg: &'static str| Error::Syntax { at, msg };
    while pos < src.len() {
        let rest = src.get(pos..).unwrap_or("");
        let Some(lt) = rest.find('<') else {
            if !stack.is_empty() {
                return Err(syntax(pos, "text after the last tag with elements open"));
            }
            break;
        };
        if lt > 0 {
            let raw = rest.get(..lt).unwrap_or("");
            match stack.last_mut() {
                Some(top) => {
                    nodes += 1;
                    if nodes > limits.max_nodes {
                        return Err(Error::TooManyNodes(limits.max_nodes));
                    }
                    let t = unescape(raw, pos)?;
                    match top.children.last_mut() {
                        Some(Node::Text(prev)) => prev.push_str(&t),
                        _ => top.children.push(Node::Text(t.into_owned())),
                    }
                }
                None if !raw.trim().is_empty() => return Err(syntax(pos, "text outside the root element")),
                None => {}
            }
        }
        pos += lt;
        let tag = src.get(pos..).unwrap_or("");
        if tag.starts_with("<!--") {
            let end = tag.find("-->").ok_or(syntax(pos, "comment is not closed"))?;
            pos += end + 3;
        } else if tag.starts_with("<![CDATA[") {
            let end = tag.find("]]>").ok_or(syntax(pos, "CDATA is not closed"))?;
            let top = stack.last_mut().ok_or(syntax(pos, "CDATA outside the root element"))?;
            nodes += 1;
            if nodes > limits.max_nodes {
                return Err(Error::TooManyNodes(limits.max_nodes));
            }
            let t = tag.get(9..end).unwrap_or("");
            match top.children.last_mut() {
                Some(Node::Text(prev)) => prev.push_str(t),
                _ => top.children.push(Node::Text(t.to_string())),
            }
            pos += end + 3;
        } else if tag.starts_with("<?") {
            let end = tag.find("?>").ok_or(syntax(pos, "processing instruction is not closed"))?;
            pos += end + 2;
        } else if tag.starts_with("<!") {
            
            return Err(Error::Doctype);
        
        
        
        
        
        
        } else if let Some(close) = tag.strip_prefix("</") {
            let end = close.find('>').ok_or(syntax(pos, "end tag is not closed"))?;
            let name = close.get(..end).unwrap_or("").trim();
            let el = stack.pop().ok_or(syntax(pos, "end tag with nothing open"))?;
            if el.name != name {
                return Err(syntax(pos, "end tag does not match the open element"));
            }
            pos += 2 + end + 1;
            match stack.last_mut() {
                Some(parent) => parent.children.push(Node::El(el)),
                None => {
                    root = Some(el);
                    break_after_root(src, pos)?;
                    break;
                }
            }
        } else {
            let body = tag.get(1..).unwrap_or("");
            let bb = body.as_bytes();
            let name_len = bb.iter().position(|&b| !is_name_byte(b)).unwrap_or(bb.len());
            if name_len == 0 {
                return Err(syntax(pos, "empty element name"));
            }
            let mut el = El { name: body.get(..name_len).unwrap_or("").to_string(), ..El::default() };
            let mut i = name_len;
            let self_closing;
            loop {
                while bb.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
                match bb.get(i) {
                    None => return Err(syntax(pos, "start tag is not closed")),
                    Some(b'>') => {
                        self_closing = false;
                        i += 1;
                        break;
                    }
                    Some(b'/') => {
                        if bb.get(i + 1) != Some(&b'>') {
                            return Err(syntax(pos, "stray slash in a start tag"));
                        }
                        self_closing = true;
                        i += 2;
                        break;
                    }
                    Some(_) => {
                        let n_len = bb.get(i..).unwrap_or_default().iter().position(|&b| !is_name_byte(b)).unwrap_or(0);
                        if n_len == 0 {
                            return Err(syntax(pos + 1 + i, "bad attribute name"));
                        }
                        let aname = body.get(i..i + n_len).unwrap_or("").to_string();
                        i += n_len;
                        while bb.get(i).is_some_and(u8::is_ascii_whitespace) {
                            i += 1;
                        }
                        if bb.get(i) != Some(&b'=') {
                            return Err(syntax(pos + 1 + i, "attribute has no value"));
                        }
                        i += 1;
                        while bb.get(i).is_some_and(u8::is_ascii_whitespace) {
                            i += 1;
                        }
                        let q = match bb.get(i) {
                            Some(&q @ (b'"' | b'\'')) => q,
                            _ => return Err(syntax(pos + 1 + i, "attribute value is not quoted")),
                        };
                        i += 1;
                        let vlen = bb.get(i..).unwrap_or_default().iter().position(|&b| b == q).ok_or(syntax(pos, "attribute value is not closed"))?;
                        let raw = body.get(i..i + vlen).unwrap_or("");
                        if raw.contains('<') {
                            return Err(syntax(pos + 1 + i, "< in an attribute value"));
                        }
                        i += vlen + 1;
                        if el.attrs.len() >= limits.max_attrs {
                            return Err(Error::TooManyAttrs(limits.max_attrs));
                        }
                        if el.attrs.iter().any(|(k, _)| *k == aname) {
                            return Err(syntax(pos, "duplicate attribute"));
                        }
                        el.attrs.push((aname, unescape(raw, pos)?.into_owned()));
                    }
                }
            }
            pos += 1 + i;
            elements += 1;
            nodes += 1;
            if elements > limits.max_elements {
                return Err(Error::TooManyElements(limits.max_elements));
            }
            if nodes > limits.max_nodes {
                return Err(Error::TooManyNodes(limits.max_nodes));
            }
            if self_closing {
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Node::El(el)),
                    None => {
                        root = Some(el);
                        break_after_root(src, pos)?;
                        break;
                    }
                }
            } else {
                if stack.len() >= limits.max_depth {
                    return Err(Error::TooDeep(limits.max_depth));
                }
                stack.push(el);
            }
        }
    }
    if !stack.is_empty() {
        return Err(Error::Syntax { at: src.len(), msg: "elements are still open at the end" });
    }
    root.ok_or(Error::NoRoot)
}


fn break_after_root(src: &str, mut pos: usize) -> Result<(), Error> {
    loop {
        let rest = src.get(pos..).unwrap_or("");
        let t = rest.trim_start();
        pos += rest.len() - t.len();
        if t.is_empty() {
            return Ok(());
        }
        if t.starts_with("<!--") {
            pos += t.find("-->").ok_or(Error::Syntax { at: pos, msg: "comment is not closed" })? + 3;
        } else if t.starts_with("<?") {
            pos += t.find("?>").ok_or(Error::Syntax { at: pos, msg: "processing instruction is not closed" })? + 2;
        } else {
            return Err(Error::Syntax { at: pos, msg: "content after the root element" });
        }
    }
}
