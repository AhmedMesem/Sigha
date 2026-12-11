//! What a reader that is not us recovers from a page of Arabic we wrote.
//!
//! The glyphs on the page were always right and the characters under them were
//! not. This face sets an Arabic letter as a skeleton plus its dots, and the
//! skeleton is shared: the same glyph id is the body of ت in one word and of ي
//! in the next. A ToUnicode map is per glyph, so it cannot name both, and
//! poppler 22.02.0 read الوظيفة back as "الوظي فيف ةة" while the page looked
//! right. The page now carries /ActualText on every glyph that stands for a
//! character, and nothing on the glyphs that are a letter's dots.
//!
//! This test reads the page the way such a reader does: the /ActualText spans
//! in drawing order, and where a page carries none, the ToUnicode map, which is
//! what the base build produced.

use fileconv::model::*;

const WORDS: [&str; 5] = ["الوظيفة", "الفئة", "الدرجة", "التاريخ", "التوقيع"];

fn inflate_stream(body: &[u8]) -> Option<Vec<u8>> {
    // zlib: two header bytes, the deflate stream, four adler bytes.
    let inner = body.get(2..body.len().checked_sub(4)?)?;
    fileconv::base::deflate::inflate::inflate(inner, 64 << 20).ok()
}

/// Every stream in the file, inflated when it is compressed.
fn streams(pdf: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = find(&pdf[at..], b"stream").map(|i| at + i) {
        let mut start = i + 6;
        if pdf.get(start) == Some(&b'\r') {
            start += 1;
        }
        if pdf.get(start) == Some(&b'\n') {
            start += 1;
        }
        let Some(end) = find(&pdf[start..], b"endstream").map(|e| start + e) else {
            break;
        };
        let body = pdf[start..end].strip_suffix(b"\n").unwrap_or(&pdf[start..end]);
        let dict_at = pdf[..i].windows(2).rposition(|w| w == b"<<").unwrap_or(0);
        let dict = String::from_utf8_lossy(&pdf[dict_at..i]).to_string();
        if dict.contains("/FlateDecode") {
            if let Some(d) = inflate_stream(body) {
                out.push(d);
            }
        } else {
            out.push(body.to_vec());
        }
        at = end + 9;
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn hex_at(bytes: &[u8], at: usize) -> Option<(String, usize)> {
    // bytes[at] == b'<', read to the closing '>'
    let close = bytes[at..].iter().position(|b| *b == b'>')? + at;
    let hex = std::str::from_utf8(&bytes[at + 1..close]).ok()?;
    let mut text = String::new();
    // four hex digits per UTF-16 code unit
    for quad in hex.as_bytes().chunks(4) {
        let s = std::str::from_utf8(quad).ok()?;
        let unit = u16::from_str_radix(s, 16).ok()?;
        if unit != 0xFEFF {
            text.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}'));
        }
    }
    Some((text, close + 1))
}

/// The ToUnicode map: glyph id to the text it names.
fn cmap(stream: &[u8]) -> Vec<(u16, String)> {
    let mut out = Vec::new();
    // The map is written one "<gid> <text>" pair per line inside beginbfchar.
    for line in String::from_utf8_lossy(stream).lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('<') else { continue };
        let Some((gid_hex, tail)) = rest.split_once('>') else { continue };
        let Some(tail) = tail.trim_start().strip_prefix('<') else { continue };
        let Some((txt_hex, _)) = tail.split_once('>') else { continue };
        let Ok(gid) = u16::from_str_radix(gid_hex, 16) else { continue };
        let mut text = String::new();
        for quad in txt_hex.as_bytes().chunks(4) {
            let Ok(unit) = u16::from_str_radix(std::str::from_utf8(quad).unwrap_or("0"), 16) else {
                continue;
            };
            if unit != 0xFEFF {
                text.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}'));
            }
        }
        out.push((gid, text));
    }
    out
}

/// The characters a reader recovers from the page, in drawing order.
fn recovered(pdf: &[u8]) -> String {
    let parts = streams(pdf);
    let map = parts
        .iter()
        .find(|s| find(s, b"begincmap").is_some())
        .map(|s| cmap(s))
        .unwrap_or_default();
    let mut out = String::new();
    for page in parts.iter().filter(|s| find(s, b" TJ").is_some()) {
        let mut at = 0;
        let mut actual: Option<String> = None;
        while at < page.len() {
            let span = find(&page[at..], b"/ActualText <").map(|i| at + i + 13);
            let show = find(&page[at..], b"] TJ").map(|i| at + i);
            let next = match (span, show) {
                (Some(s), Some(t)) if s < t => {
                    actual = hex_at(page, s - 1).map(|(t, _)| t);
                    s
                }
                (_, Some(t)) => {
                    // the glyph shown by this TJ
                    let open = page[..t].windows(1).rposition(|w| w == b"<").unwrap_or(t);
                    if let Some((gid_hex, _)) = page
                        .get(open + 1..t)
                        .and_then(|b| std::str::from_utf8(b).ok())
                        .and_then(|s| s.split('>').next())
                        .map(|s| (s.to_string(), ()))
                    {
                        if let Ok(gid) = u16::from_str_radix(gid_hex.trim(), 16) {
                            match actual.take() {
                                Some(t) => out.push_str(&t),
                                None => {
                                    if let Some((_, t)) = map.iter().find(|(g, _)| *g == gid) {
                                        out.push_str(t);
                                    }
                                }
                            }
                        }
                    }
                    t + 4
                }
                _ => break,
            };
            at = next;
        }
    }
    out
}

#[test]
fn a_reader_that_is_not_us_recovers_the_words_we_wrote() {
    let mut doc = Doc::new();
    doc.blocks = WORDS
        .iter()
        .map(|w| Block::Para(vec![Inline::new(*w)]))
        .collect();
    let dir = std::env::temp_dir().join(format!("sigha-arabic-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of this run's own");
    let out = dir.join("words.pdf");
    assert!(!out.exists(), "the output path must not already exist");
    fileconv::pdf_write::render(&doc, &out.to_string_lossy()).expect("the page is written");
    let pdf = std::fs::read(&out).expect("the page is on disk");

    let got = recovered(&pdf);
    let mut seen: Vec<char> = got.chars().filter(|c| !c.is_whitespace()).collect();
    let mut want: Vec<char> = WORDS
        .iter()
        .flat_map(|w| w.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    seen.sort_unstable();
    want.sort_unstable();
    assert_eq!(
        seen, want,
        "a reader recovers every character of {WORDS:?} once. It recovered {got:?}"
    );
}
