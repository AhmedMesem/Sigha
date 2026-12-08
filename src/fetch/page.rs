//! The in-page scan, and its limit.
//!
//! Three things and no more: a media element with a source, a metadata entry
//! pointing at a media file, and any address in the page that ends in a
//! manifest type. It does not run scripts and it carries no table of
//! site-specific rules. When the address only exists after a script runs, the
//! refusal says so at the point where somebody hits it, which is where the
//! whole long tail of this problem gets stated once.

use super::end::refuse;
use crate::base::refusal::Res;

pub struct Found {
    pub uri: String,
    pub why: &'static str,
}

/// The first usable address in a page, or a refusal that says what was looked
/// for and what the page had instead.
pub fn scan(html: &str) -> Res<String> {
    let found = candidates(html);
    if let Some(f) = found.first() {
        return Ok(f.uri.clone());
    }
    let scripts = html.matches("<script").count();
    Err(refuse(format!(
        "page: no media address in this page: looked for a media element, a metadata entry, and a manifest address, and found none. The page carries {scripts} script block{}, so the address is probably produced by one, and this program does not run scripts",
        if scripts == 1 { "" } else { "s" }
    )))
}

pub fn candidates(html: &str) -> Vec<Found> {
    let mut manifests: Vec<Found> = Vec::new();
    let mut media: Vec<Found> = Vec::new();
    for value in attribute_values(html) {
        let path = value.split(['?', '#']).next().unwrap_or(value);
        let low = path.to_ascii_lowercase();
        if low.ends_with(".m3u8") || low.ends_with(".mpd") || low.ends_with(".m3u") {
            manifests.push(Found { uri: value.to_string(), why: "a manifest address in the page" });
        } else if low.ends_with(".mp4") || low.ends_with(".webm") || low.ends_with(".m4s") || low.ends_with(".ts") {
            media.push(Found { uri: value.to_string(), why: "a media address in the page" });
        }
    }
    manifests.extend(media);
    manifests
}

/// Every `attr="value"` in the document, in order, for the attributes that can
/// carry an address.
fn attribute_values(html: &str) -> Vec<&str> {
    const NAMES: [&str; 4] = ["src=", "href=", "content=", "data-src="];
    let bytes = html.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let mut hit = None;
        for n in NAMES {
            if html[i..].len() >= n.len() && html[i..i + n.len()].eq_ignore_ascii_case(n) {
                hit = Some(n.len());
                break;
            }
        }
        let Some(skip) = hit else {
            i += 1;
            continue;
        };
        let mut j = i + skip;
        if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
            let quote = bytes[j];
            j += 1;
            let start = j;
            while j < bytes.len() && bytes[j] != quote {
                j += 1;
            }
            if j <= bytes.len() {
                let v = &html[start..j];
                if !v.is_empty() {
                    out.push(v);
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_address_in_the_page_wins_over_a_media_file() {
        let page = r#"<html><video src="movie.mp4"></video>
            <a href="https://cdn.example/x/master.m3u8?token=1">watch</a></html>"#;
        assert_eq!(scan(page).unwrap(), "https://cdn.example/x/master.m3u8?token=1");
    }

    #[test]
    fn a_media_element_is_found_when_there_is_no_manifest() {
        let page = r#"<meta property="og:video" content="https://cdn.example/a.mp4">"#;
        assert_eq!(scan(page).unwrap(), "https://cdn.example/a.mp4");
    }

    #[test]
    fn a_page_whose_address_is_made_by_a_script_is_refused_and_says_so() {
        let page = r#"<html><script>var u = build();</script><div id="player"></div></html>"#;
        let e = scan(page).unwrap_err();
        assert!(e.message().contains("does not run scripts"), "{}", e.message());
        assert!(e.message().contains("1 script block"), "{}", e.message());
    }
}
