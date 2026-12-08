use crate::model::*;

pub fn parse(src: &str) -> Doc {
    let mut doc = Doc::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = &trimmed[..3];
            let mut code = String::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with(fence) {
                code.push_str(lines[i]);
                code.push('\n');
                i += 1;
            }
            i += 1;
            doc.push(Block::Code(code.trim_end().to_string()));
            continue;
        }

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if trimmed.len() >= 3
            && (trimmed.chars().all(|c| c == '-')
                || trimmed.chars().all(|c| c == '*')
                || trimmed.chars().all(|c| c == '_'))
        {
            doc.push(Block::Rule);
            i += 1;
            continue;
        }

        if let Some(h) = heading(trimmed) {
            doc.push(Block::Heading(h.0, h.1));
            i += 1;
            continue;
        }

        if trimmed.contains('|') && i + 1 < lines.len() && is_table_sep(lines[i + 1].trim()) {
            let header = split_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().contains('|') && !lines[i].trim().is_empty() {
                rows.push(split_row(lines[i].trim()));
                i += 1;
            }
            doc.push(Block::table(Some(header), rows));
            continue;
        }

        if trimmed.starts_with('>') {
            let mut buf = String::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                let t = lines[i].trim().trim_start_matches('>').trim_start();
                if !buf.is_empty() {
                    buf.push(' ');
                }
                buf.push_str(t);
                i += 1;
            }
            doc.push(Block::Quote(inline(&buf)));
            continue;
        }

        if let Some((indent, ordered, _)) = list_marker(line) {
            let mut items: Vec<(u8, Vec<Inline>)> = Vec::new();
            while i < lines.len() {
                if let Some((ind, ord, rest)) = list_marker(lines[i]) {
                    if ord != ordered && !items.is_empty() {
                        break;
                    }
                    items.push((ind, inline(rest.trim())));
                    i += 1;
                } else if lines[i].trim().is_empty() {
                    break;
                
                } else if lines[i].starts_with("  ") && !items.is_empty() {
                    
                    let cont = lines[i].trim();
                    if let Some(last) = items.last_mut() {
                        last.1.push(Inline::new(" "));
                        last.1.extend(inline(cont));
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            let _ = indent;
            doc.push(Block::List { ordered, items });
            continue;
        }

        let mut buf = String::new();
        while i < lines.len() {
            let t = lines[i].trim();
            // Only a line heading() accepts ends the paragraph here. Any other
            // line starting with '#' is text: "#a" is not a heading, and stopping
            // at it left no branch to consume it, so the reader spun on that line
            // forever and the conversion never returned.
            if t.is_empty()
                || heading(t).is_some()
                || t.starts_with("```")
                || t.starts_with('>')
                || list_marker(lines[i]).is_some()
            {
                break;
            }
            if !buf.is_empty() {
                buf.push(' ');
            }
            buf.push_str(t);
            i += 1;
        }
        doc.push(Block::Para(inline(&buf)));
    }

    doc
}

fn heading(s: &str) -> Option<(u8, Vec<Inline>)> {
    let hashes = s.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &s[hashes..];
    if !rest.starts_with(' ') && !rest.is_empty() {
        return None;
    }
    Some((hashes as u8, inline(rest.trim())))
}

fn is_table_sep(s: &str) -> bool {
    if !s.contains('-') {
        return false;
    }
    s.chars()
        .all(|c| c == '|' || c == '-' || c == ':' || c == ' ')
}

fn split_row(s: &str) -> Vec<String> {
    let s = s.trim().trim_start_matches('|').trim_end_matches('|');
    
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            if ch != '|' {
                cur.push('\\');
            }
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if escaped {
        cur.push('\\');
    }
    cells.push(cur.trim().to_string());
    cells
}

fn list_marker(line: &str) -> Option<(u8, bool, &str)> {
    let indent = line.chars().take_while(|c| *c == ' ').count();
    let rest = &line[indent..];
    let level = (indent / 2).min(5) as u8;
    for m in ["- ", "* ", "+ "] {
        if let Some(r) = rest.strip_prefix(m) {
            return Some((level, false, r));
        }
    }
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let after = &rest[digits..];
        if let Some(r) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
            return Some((level, true, r));
        }
    }
    None
}

pub fn inline(s: &str) -> Vec<Inline> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<Inline> = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;
    let n = chars.len();

    fn push(out: &mut Vec<Inline>, buf: &mut String, st: &Style) {
        if !buf.is_empty() {
            out.push(Inline {
                text: std::mem::take(buf),
                bold: st.bold,
                italic: st.italic,
                code: st.code,
                link: st.link.clone(),
            });
        }
    }

    #[derive(Default, Clone)]
    struct Style {
        bold: bool,
        italic: bool,
        code: bool,
        link: Option<String>,
    }
    let mut st = Style::default();

    while i < n {
        let c = chars[i];
        if c == '`' {
            push(&mut out, &mut buf, &st);
            st.code = !st.code;
            i += 1;
            continue;
        }
        if !st.code && (c == '*' || c == '_') {
            let dbl = i + 1 < n && chars[i + 1] == c;
            push(&mut out, &mut buf, &st);
            if dbl {
                st.bold = !st.bold;
                i += 2;
            } else {
                st.italic = !st.italic;
                i += 1;
            }
            continue;
        }
        if !st.code && (c == '[' || (c == '!' && i + 1 < n && chars[i + 1] == '[')) {
            let start = if c == '!' { i + 1 } else { i };
            if let Some((text, url, next)) = parse_link(&chars, start) {
                if c == '!' {
                    push(&mut out, &mut buf, &st);
                    out.push(Inline {
                        text: format!("[image: {}]", text),
                        bold: false,
                        italic: false,
                        code: false,
                        link: Some(url),
                    });
                    i = next;
                    continue;
                }
                push(&mut out, &mut buf, &st);
                let saved = st.link.clone();
                st.link = Some(url);
                buf.push_str(&text);
                push(&mut out, &mut buf, &st);
                st.link = saved;
                i = next;
                continue;
            }
        }
        buf.push(c);
        i += 1;
    }
    push(&mut out, &mut buf, &st);
    if out.is_empty() {
        out.push(Inline::new(""));
    }
    out
}

fn parse_link(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    
    let mut i = start + 1;
    let mut text = String::new();
    let mut depth = 1;
    while i < chars.len() {
        match chars[i] {
            '[' => {
                depth += 1;
                text.push('[');
            }
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                text.push(']');
            }
            c => text.push(c),
        }
        i += 1;
    }
    if i + 1 >= chars.len() || chars[i + 1] != '(' {
        return None;
    }
    i += 2;
    let mut url = String::new();
    let mut depth = 1;
    while i < chars.len() {
        match chars[i] {
            '(' => {
                depth += 1;
                url.push('(');
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                url.push(')');
            }
            c => url.push(c),
        }
        i += 1;
    }
    Some((text, url, i + 1))
}
