use crate::codecs::media::container::mpegts::PacketSize;
use std::io::Read;

const HEAD: usize = 4096;

const TEXT_FAMILY: [&str; 5] = ["md", "html", "txt", "csv", "tsv"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sniff {
    
    pub kind: &'static str,
    
    pub format: &'static str,
    
    pub ext: &'static str,
}

pub struct Look {
    pub sniff: Option<Sniff>,
    pub head: Vec<u8>,
}

impl Look {
    
    pub fn hex(&self) -> String {
        self.head
            .iter()
            .take(16)
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn sniff_file(path: &str) -> Result<Look, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("cannot read {}: {e}", path))?;
    let total = f.metadata().ok().map(|m| m.len() as usize);
    let mut head = vec![0u8; HEAD];
    let n = f
        .read(&mut head)
        .map_err(|e| format!("cannot read {}: {e}", path))?;
    head.truncate(n);
    
    let whole = match total {
        Some(t) if n < HEAD => Some(t),
        _ => None,
    };
    let mut sniff = sniff_head(&head, whole);
    
    if sniff.as_ref().map(|s| s.kind) == Some("zip") {
        sniff = refine_zip(path).or(sniff);
    }
    Ok(Look { sniff, head })
}

pub fn sniff_bytes(b: &[u8]) -> Option<Sniff> {
    sniff_head(b, None)
}

const BMP_DIB_SIZES: [u32; 8] = [12, 16, 40, 52, 56, 64, 108, 124];

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn is_bmp(b: &[u8], total: Option<usize>) -> bool {
    if !b.starts_with(b"BM") || b.len() < 18 {
        return false;
    }
    let declared = le32(b, 2) as usize;
    let pixels = le32(b, 10) as usize;
    let dib = le32(b, 14);
    if !BMP_DIB_SIZES.contains(&dib) {
        return false;
    }
    if pixels < 14 + dib as usize {
        return false;
    }
    match (declared, total) {
        (0, _) => true,
        (declared, Some(total)) => declared == total,
        (_, None) => true,
    }
}

fn sniff_head(b: &[u8], total: Option<usize>) -> Option<Sniff> {
    let s = |kind, format, ext| Some(Sniff { kind, format, ext });
    if b.starts_with(b"%PDF-") {
        return s("pdf", "PDF", "pdf");
    }
    // A DWG states its format and its release in its first six bytes, so it can
    // be named even though nothing here reads one. Naming it is what makes the
    // refusal a refusal rather than a shrug.
    if crate::base::draw::dwg::tag(b).is_some() {
        return s("drawing", "DWG", "dwg");
    }
    
    if b.starts_with(b"{\\rtf") {
        return s("rtf", "RTF", "rtf");
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return s("image", "PNG", "png");
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return s("image", "JPEG", "jpg");
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return s("image", "GIF", "gif");
    }
    if is_bmp(b, total) {
        return s("image", "BMP", "bmp");
    }
    if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        return s("image", "TIFF", "tif");
    }
    if b.len() > 12 && &b[0..4] == b"RIFF" {
        match &b[8..12] {
            b"WAVE" => return s("audio", "WAV", "wav"),
            b"AVI " => return s("video", "AVI", "avi"),
            b"WEBP" => return s("image", "WebP", "webp"),
            _ => {}
        }
    }
    if b.starts_with(b"fLaC") {
        return s("audio", "FLAC", "flac");
    }
    if b.starts_with(b"OggS") {
        return s("audio", "Ogg", "ogg");
    }
    if b.len() >= 2 && b[0] == 0x0B && b[1] == 0x77 {
        return s("audio", "AC-3", "ac3");
    }
    if b.starts_with(b"ID3") || (b.len() > 1 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0 && !looks_utf16(b)) {
        return s("audio", "MPEG audio", "mp3");
    }
    if b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return s("video", "Matroska", "mkv");
    }
    // An FLV is the three signature bytes, a version and a header length. The
    // version is part of the test: a file that says version 2 is not a file
    // this build reads, and it should be refused as an FLV it cannot read
    // rather than sniffed as something else.
    if b.len() >= 9 && b.starts_with(b"FLV") && b[3] == 1 {
        return s("video", "FLV", "flv");
    }
    if b.len() >= 12 && &b[4..8] == b"ftyp" {
        return s("video", "MP4", "mp4");
    }
    
    if let Some(layout) = crate::codecs::media::container::mpegts::detect(b) {
        return Some(match layout {
            PacketSize::Ts188 => Sniff { kind: "video", format: "MPEG transport stream", ext: "ts" },
            PacketSize::Ts204 => {
                Sniff { kind: "video", format: "MPEG transport stream (204-byte packets)", ext: "ts" }
            }
            PacketSize::M2ts192 => {
                Sniff { kind: "video", format: "MPEG transport stream (192-byte packets)", ext: "m2ts" }
            }
        });
    }
    
    if let Some((b0, b1)) = annex_b_unit(b) {
        if is_hevc_unit(b0, b1) {
            return s("video", "HEVC elementary stream", "hevc");
        }
        if is_h264_unit(b0, b1) {
            return s("video", "H.264 elementary stream", "h264");
        }
    }
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
        return s("zip", "zip", "zip");
    }
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) || b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return s("txt", "text with a byte-order mark", "txt");
    }
    if looks_like_text(b) {
        let lower = String::from_utf8_lossy(&b[..b.len().min(1024)]).to_lowercase();
        if lower.contains("<!doctype html") || lower.contains("<html") {
            return s("html", "HTML", "html");
        }
        
        if lower.contains("<svg") {
            return s("image", "SVG", "svg");
        }
        if lower.trim_start().starts_with("<?xml") {
            return s("html", "XML", "html");
        }
        return s("txt", "text", "txt");
    }
    None
}

/// The first two bytes of the first unit in an Annex B elementary stream.
///
/// Only a start code at offset 0 counts: a file that begins with junk and a
/// start code later is not a stream we can name from its first bytes, and the
/// caller has the whole file, not a window into it.
fn annex_b_unit(b: &[u8]) -> Option<(u8, u8)> {
    let body = if b.starts_with(&[0, 0, 0, 1]) {
        &b[4..]
    } else if b.starts_with(&[0, 0, 1]) {
        &b[3..]
    } else {
        return None;
    };
    let first = *body.first()?;
    let second = body.get(1).copied().unwrap_or(0);
    Some((first, second))
}

/// An H.264 unit header: forbidden_zero_bit clear, a type in 1..=23.
///
/// An HEVC unit header is two bytes, and read as H.264 the layer-0 parameter
/// sets land on 0x40, 0x42 and 0x44 with a second byte of 0x01, which is inside
/// the H.264 range, so those three are refused here. An HEVC slice unit still
/// passes this test; naming a stream from one unit is a hint, not a proof, and
/// the decoder refuses what it cannot read.
fn is_h264_unit(b0: u8, b1: u8) -> bool {
    if is_hevc_unit(b0, b1) {
        return false;
    }
    b0 & 0x80 == 0 && matches!(b0 & 0x1f, 1..=23)
}

/// An HEVC parameter set read as an H.264 header: VPS 0x40, SPS 0x42, PPS 0x44,
/// each followed by a temporal id of one.
fn is_hevc_unit(b0: u8, b1: u8) -> bool {
    matches!(b0, 0x40 | 0x42 | 0x44) && b1 & 0x07 == 1
}

fn looks_like_text(b: &[u8]) -> bool {
    if b.is_empty() {
        return false;
    }
    if b.iter().any(|c| *c == 0) {
        return false;
    }
    let odd = b
        .iter()
        .filter(|c| **c < 0x09 || (**c > 0x0D && **c < 0x20))
        .count();
    odd * 100 < b.len() * 2
}

#[derive(Clone)]
pub struct Identified {
    
    pub sniff: Option<Sniff>,
    
    pub claimed: String,
    
    pub head: Vec<u8>,
}

impl Identified {
    
    pub fn kind(&self, hint: &str) -> Option<&'static str> {
        
        if hint == "mesh" {
            
            return Some("mesh");
        }
        let Some(s) = self.sniff.as_ref() else {
            return None;
        };
        if s.kind == "txt" && TEXT_FAMILY.contains(&hint) {
            return Some(match hint {
                "md" => "md",
                "html" => "html",
                "csv" => "csv",
                "tsv" => "tsv",
                _ => "txt",
            });
        }
        Some(s.kind)
    }

    pub fn hex(&self) -> String {
        self.head
            .iter()
            .take(16)
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn disagrees(&self, hint: &str, claimed: &str) -> bool {
        
        if hint == "mesh" {
            return false;
        }
        let Some(s) = self.sniff.as_ref() else {
            return false;
        };
        
        if hint == "unknown" || claimed.is_empty() {
            return false;
        }
        
        if s.kind == "txt" && TEXT_FAMILY.contains(&hint) {
            return false;
        }
        s.ext != claimed && !same_family(s.ext, claimed)
    }

    pub fn disagreement(&self, hint: &str, claimed: &str) -> Option<String> {
        if !self.disagrees(hint, claimed) {
            return None;
        }
        let s = self.sniff.as_ref()?;
        Some(format!("content is {}, not .{}", s.format, claimed))
    }
}

fn same_family(a: &str, b: &str) -> bool {
    fn fam(e: &str) -> &str {
        match e {
            "jpg" | "jpeg" => "jpeg",
            "tif" | "tiff" => "tiff",
            "htm" | "html" => "html",
            "text" | "txt" => "text",
            "md" | "markdown" => "markdown",
            "h264" | "264" | "avc" => "h264",
            "hevc" | "265" | "h265" => "hevc",
            "ts" | "m2ts" | "mts" => "transport stream",
            other => other,
        }
    }
    fam(a) == fam(b)
}

pub fn identify(path: &str) -> Result<Identified, String> {
    let look = sniff_file(path)?;
    let claimed = std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    Ok(Identified {
        sniff: look.sniff,
        claimed,
        head: look.head,
    })
}

fn refine_zip(path: &str) -> Option<Sniff> {
    let names = sigha_formats::compat::zip_names(path, 400)?;
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("word/document.xml") {
        return Some(Sniff { kind: "docx", format: "zip (docx)", ext: "docx" });
    }
    if has("xl/workbook.xml") {
        return Some(Sniff { kind: "xlsx", format: "zip (xlsx)", ext: "xlsx" });
    }
    if has("ppt/presentation.xml") {
        return Some(Sniff { kind: "pptx", format: "zip (pptx)", ext: "pptx" });
    }
    if has("mimetype") {
        
        let mime = sigha_formats::compat::read_part(path, "mimetype")
            .ok()
            .flatten()
            .unwrap_or_default();
        match mime.trim() {
            "application/vnd.oasis.opendocument.text" => {
                return Some(Sniff { kind: "odt", format: "zip (odt)", ext: "odt" });
            }
            "application/epub+zip" => {
                return Some(Sniff { kind: "epub", format: "zip (epub)", ext: "epub" });
            }
            _ => {}
        }
    }
    if has("META-INF/container.xml") {
        
        return Some(Sniff { kind: "epub", format: "zip (epub)", ext: "epub" });
    }
    if has("mimetype") {
        return Some(Sniff { kind: "office", format: "zip (odf)", ext: "odt" });
    }
    Some(Sniff { kind: "office", format: "zip", ext: "zip" })
}

fn looks_utf16(b: &[u8]) -> bool {
    if b.len() < 4 || b.len() % 2 != 0 || b[1] != 0xFE {
        return false;
    }
    let units: Vec<u16> = b[2..].as_chunks::<2>().0.iter().take(512).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
    match String::from_utf16(&units) {
        Ok(t) => t.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ac3_file_is_named_as_ac3() {
        let mut b = vec![0x0Bu8, 0x77];
        b.extend_from_slice(&[0u8; 64]);
        let s = sniff_bytes(&b).expect("the first bytes should name a format");
        assert_eq!(s.ext, "ac3", "extension is {}", s.ext);
        assert!(s.format.contains("AC-3"), "the format name is {}", s.format);
    }

    #[test]
    fn a_transport_stream_is_named_by_its_sync_bytes() {
        let mut b = Vec::new();
        for _ in 0..6 {
            b.push(0x47);
            b.extend_from_slice(&[0x40u8; 187]);
        }
        let s = sniff_bytes(&b).expect("a transport stream should be named");
        assert_eq!(s.kind, "video", "kind is {}", s.kind);
        assert_eq!(s.ext, "ts", "extension is {}", s.ext);
    }

    #[test]
    fn a_192_byte_transport_stream_is_named_as_m2ts() {
        let mut b = Vec::new();
        for _ in 0..6 {
            b.extend_from_slice(&[0, 0, 0, 0]);
            b.push(0x47);
            b.extend_from_slice(&[0x40u8; 187]);
        }
        let s = sniff_bytes(&b).expect("a 192-byte transport stream should be named");
        assert_eq!(s.ext, "m2ts", "extension is {}", s.ext);
    }

    #[test]
    fn an_h264_elementary_stream_is_named() {
        let b = [0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e];
        let s = sniff_bytes(&b).expect("an elementary stream should be named");
        assert_eq!(s.ext, "h264", "extension is {}", s.ext);
    }

    #[test]
    fn an_hevc_parameter_set_is_named_hevc_and_not_h264() {
        let b = [0, 0, 0, 1, 0x40, 0x01, 0x0c, 0x01];
        let s = sniff_bytes(&b).expect("an elementary stream should be named");
        assert_eq!(s.ext, "hevc", "extension is {}", s.ext);
    }

    #[test]
    fn text_is_still_text() {
        let s = sniff_bytes(b"hello there, this is a plain text file\n").expect("text should be named");
        assert_eq!(s.kind, "txt", "kind is {}", s.kind);
    }
}
