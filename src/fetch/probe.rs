//! What arrived, decided by content.
//!
//! This program recognises files by their bytes rather than their extensions,
//! and an address is no different: the first few kilobytes say whether this is
//! a playlist, a manifest, a media file or a page.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Playlist,
    Manifest,
    Media { kind: String, container: String },
    Page,
}

/// Classify the first bytes of a resource.
pub fn classify(head: &[u8]) -> What {
    let text = String::from_utf8_lossy(head);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with("#EXTM3U") {
        return What::Playlist;
    }
    let low = t.to_ascii_lowercase();
    if low.contains("<mpd") || (low.contains("urn:mpeg:dash") && low.contains("<period")) {
        return What::Manifest;
    }
    if let Some(s) = crate::sniff::sniff_bytes(head) {
        // A page is a page: the sniffer can tell markup from media, and a page
        // is not a media file just because its bytes were recognised.
        if s.kind != "html" && s.kind != "text" && s.ext != "html" {
            return What::Media { kind: s.kind.to_string(), container: s.ext.to_string() };
        }
    }
    What::Page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_is_recognised_even_after_a_byte_order_mark() {
        assert_eq!(classify("\u{feff}\n#EXTM3U\n".as_bytes()), What::Playlist);
    }

    #[test]
    fn a_manifest_is_recognised_by_its_root_and_not_by_its_extension() {
        assert_eq!(classify(b"<?xml version=\"1.0\"?><MPD xmlns=\"x\"></MPD>"), What::Manifest);
        assert_eq!(classify(b"<html><body>hello</body></html>"), What::Page);
    }
}
