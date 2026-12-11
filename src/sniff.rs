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
    
    if sniff.as_ref().map(|s| s.kind) == Some("zip")
        && let Some(refined) = refine_zip(path)?
    {
        sniff = Some(refined);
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

/// The one-line constructor for a `Sniff`, so a rule reads as a name and three
/// facts rather than a struct literal.
fn sn(kind: &'static str, format: &'static str, ext: &'static str) -> Sniff {
    Sniff { kind, format, ext }
}

fn sniff_head(b: &[u8], total: Option<usize>) -> Option<Sniff> {
    let s = |kind, format, ext| Some(Sniff { kind, format, ext });
    if b.starts_with(b"%PDF-") {
        return s("pdf", "PDF", "pdf");
    }
    // A DWG states its format and its release in its first six bytes, so it can
    // be named even though nothing here reads one. Naming it is what makes the
    // refusal a refusal rather than a shrug.
    if crate::draw::dwg::tag(b).is_some() {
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
    // An ADTS stream opens with the same twelve sync bits as MPEG audio and
    // then states a layer of 00, which MPEG audio defines as reserved. That
    // field is the whole difference between the two at the front of a file, so
    // it is read before the layer is: the layer check below calls 00 reserved
    // and names nothing, which is how an AAC file stopped being recognised at
    // all. Nothing MPEG audio can be caught here, because no layer it defines
    // has those two bits clear. The sample-rate index is read for the same
    // reason: ADTS puts four bits there and the value fifteen is the one it
    // forbids, so a run of 0xFF 0xF0 filler would otherwise be called AAC.
    if b.len() >= 3 && b[0] == 0xFF && b[1] & 0xF6 == 0xF0 && (b[2] >> 2) & 0x0F != 0x0F {
        return s("audio", "AAC (ADTS)", "aac");
    }
    // The MPEG audio branch reads the frame header instead of the first two
    // bytes. Three fields decide the answer and none of them is the sync: the
    // layer says mp1, mp2 or mp3, and the bitrate and sample-rate indexes say
    // whether this is a frame at all, because each of them has a value the
    // standard defines as invalid and a run of filler bytes hits it.
    if b.starts_with(b"ID3") || (b.len() > 1 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0 && !looks_utf16(b)) {
        if let Some((format, ext)) = mpeg_audio_frame(b) {
            return s("audio", format, ext);
        }
        // A tag this head cannot see past is still an MPEG audio file: the tag
        // is the evidence, and refusing it would lose a file we used to open.
        if b.starts_with(b"ID3") {
            return s("audio", "MPEG audio", "mp3");
        }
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
    if b.len() >= 12 && b.get(4..8) == Some(&b"ftyp"[..]) {
        return Some(iso_bmff(b));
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
        if starts_xml_declaration(b) {
            // XML is not HTML: sending it to the HTML reader can silently
            // discard element structure. Let the caller refuse it by name.
            return None;
        }
        // A drawing states its structure in pairs, one group code and one
        // value, and the first pair is always the code 0 and SECTION. That pair
        // is the format rather than a habit of one writer, and it is checked
        // before OBJ because a DXF is numbers where an OBJ is letters, so
        // neither can be read as the other.
        if is_dxf(b) {
            return s("drawing", "DXF", "dxf");
        }
        // An OBJ is text with one record per line, and the first word of every
        // record names what the record carries. A file whose first words all
        // come from that set, and that holds both a vertex with three numbers
        // and a face with three or more references, is an OBJ. One of the two
        // is not enough: a note that happens to start a line with "v 1 2 3" has
        // no faces, and a table of indices has no vertices.
        if is_obj(b, total.is_some()) {
            return s("mesh", "Wavefront OBJ", "obj");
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

/// The brand a `ftyp` box declares, which is what tells a HEIF photo or an AVIF
/// from an MP4.
///
/// Every `ftyp` file used to be named MP4, and that was wrong in a way a person
/// can see: a HEIF photo went to the MP4 reader and the answer named MP4 back at
/// them. The major brand decides; the compatible-brand list is consulted only
/// when the major brand is one of the generic ones, because a file that says
/// `mif1` and lists `heic` among its brands is a HEIF.
fn iso_bmff(b: &[u8]) -> Sniff {
    let major = b.get(8..12).unwrap_or(b"????");
    let mut brands: Vec<&[u8]> = vec![major];
    {
        let size = le32(b, 0);
        let end = (size as usize).min(b.len());
        let mut i = 16usize;
        while i + 4 <= end {
            match b.get(i..i + 4) {
                Some(x) => brands.push(x),
                None => break,
            }
            i += 4;
        }
    }
    const HEIF: [&[u8]; 10] = [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"msf1"];
    const AVIF: [&[u8]; 2] = [b"avif", b"avis"];
    const MP4A: [&[u8]; 4] = [b"M4A ", b"M4B ", b"M4P ", b"F4A "];
    const THREE: [&[u8]; 17] = [
        b"3gp1", b"3gp2", b"3gp3", b"3gp4", b"3gp5", b"3gp6", b"3gp7", b"3gp8",
        b"3gp9", b"3ge6", b"3ge7", b"3gg6", b"3gr6", b"3gs6", b"3g2a", b"3g2b",
        b"3g2c",
    ];
    const QT: [&[u8]; 1] = [b"qt  "];
    const MP4: [&[u8]; 12] = [
        b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"iso8", b"mp41", b"mp42",
        b"avc1", b"dash", b"M4V ", b"f4v ",
    ];
    // The major brand decides. A real AVIF lists `mif1` among its compatible
    // brands, so reading the compatible list first would call every AVIF a
    // HEIF; the compatible list is only for a major brand this build cannot
    // place.
    let place = |brand: &[u8]| -> Option<Sniff> {
        if AVIF.contains(&brand) {
            return Some(sn("image", "AVIF", "avif"));
        }
        if HEIF.contains(&brand) {
            return Some(sn("image", "HEIF", "heic"));
        }
        if MP4A.contains(&brand) {
            return Some(sn("audio", "MP4 audio", "m4a"));
        }
        if THREE.contains(&brand) {
            return Some(sn("video", "3GPP", "3gp"));
        }
        if QT.contains(&brand) {
            return Some(sn("video", "QuickTime", "mov"));
        }
        if MP4.contains(&brand) {
            return Some(sn("video", "MP4", "mp4"));
        }
        None
    };
    if let Some(found) = place(major) {
        return found;
    }
    for brand in brands.iter().skip(1) {
        if let Some(found) = place(brand) {
            return found;
        }
    }
    // A brand this build does not know is an ISO base media file and nothing
    // more specific: naming it MP4 would be the same guess that started this.
    sn("video", "ISO base media", "mp4")
}

/// Formats whose first bytes this build can name and cannot read.
///
/// The sentence a person used to get for these said the name was not a format
/// this build knows, which is a claim about the world. The truth is a claim
/// about this build, and only a reader that recognised the bytes can make it.
/// Recognition is not reading: nothing here decodes a byte of any of them.
pub fn unreadable_format(b: &[u8]) -> Option<&'static str> {
    let starts = |p: &[u8]| b.len() >= p.len() && b.get(..p.len()) == Some(p);
    if starts_xml_declaration(b) {
        return Some("XML");
    }
    if starts(b"8BPS") {
        return Some("Photoshop document");
    }
    if b.len() >= 2 && b.first() == Some(&0xFF) && b.get(1) == Some(&0x0A) {
        return Some("JPEG XL");
    }
    if starts(b"MThd") {
        return Some("MIDI");
    }
    if starts(b"7z\xBC\xAF\x27\x1C") {
        return Some("7-Zip archive");
    }
    if starts(b"Rar!\x1A\x07") {
        return Some("RAR archive");
    }
    if starts(b"\xFD7zXZ\x00") {
        return Some("XZ stream");
    }
    if starts(b"\x28\xB5\x2F\xFD") {
        return Some("Zstandard stream");
    }
    if starts(b"BZh") && b.get(3).is_some_and(|c| (b'1'..=b'9').contains(c)) {
        return Some("bzip2 stream");
    }
    if starts(b"SQLite format 3\x00") {
        return Some("SQLite database");
    }
    None
}

fn starts_xml_declaration(b: &[u8]) -> bool {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    let b = b.iter().position(|c| !c.is_ascii_whitespace()).map_or(&b[b.len()..], |at| &b[at..]);
    b.starts_with(b"<?xml") && b.get(5).is_some_and(u8::is_ascii_whitespace)
}

fn looks_like_text(b: &[u8]) -> bool {
    if b.is_empty() {
        return false;
    }
    if b.contains(&0) {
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
    /// The format these bytes are, when this build can name it and not read it.
    ///
    /// Only asked when nothing else was identified: a file that is a real
    /// format with a reader never reaches this, and the answer is a name, not a
    /// route.
    pub fn unreadable(&self) -> Option<&'static str> {
        if self.sniff.is_some() {
            return None;
        }
        unreadable_format(&self.head)
    }

    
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

fn refine_zip(path: &str) -> Result<Option<Sniff>, String> {
    let Some(names) = sigha_formats::compat::zip_names(path, 400)? else {
        return Ok(None);
    };
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("word/document.xml") {
        return Ok(Some(Sniff { kind: "docx", format: "zip (docx)", ext: "docx" }));
    }
    if has("xl/workbook.xml") {
        return Ok(Some(Sniff { kind: "xlsx", format: "zip (xlsx)", ext: "xlsx" }));
    }
    if has("ppt/presentation.xml") {
        return Ok(Some(Sniff { kind: "pptx", format: "zip (pptx)", ext: "pptx" }));
    }
    if has("mimetype") {
        
        let mime = sigha_formats::compat::read_part(path, "mimetype")
            .ok()
            .flatten()
            .unwrap_or_default();
        match mime.trim() {
            "application/vnd.oasis.opendocument.text" => {
                return Ok(Some(Sniff { kind: "odt", format: "zip (odt)", ext: "odt" }));
            }
            "application/epub+zip" => {
                return Ok(Some(Sniff { kind: "epub", format: "zip (epub)", ext: "epub" }));
            }
            _ => {}
        }
    }
    if has("META-INF/container.xml") {
        
        return Ok(Some(Sniff { kind: "epub", format: "zip (epub)", ext: "epub" }));
    }
    if has("mimetype") {
        return Ok(Some(Sniff { kind: "office", format: "zip (odf)", ext: "odt" }));
    }
    Ok(Some(Sniff { kind: "office", format: "zip", ext: "zip" }))
}

/// The layer of the first MPEG audio frame, named, with the size that layer is
/// carried at.
///
/// A tagged file puts an ID3v2 tag in front of the frame, and the tag header
/// gives its own length in four seven-bit bytes, so the frame is found by
/// skipping it. The sync is fourteen bits; the two bits after the version are
/// the layer; the two nibbles of the third byte are the bitrate and the
/// sample-rate indexes, and `1111` and `11` are invalid in them. A file of
/// filler bytes matches the sync and fails those fields, which is why the
/// fields are read at all.
fn mpeg_audio_frame(b: &[u8]) -> Option<(&'static str, &'static str)> {
    let mut at = 0usize;
    if b.starts_with(b"ID3") {
        let tag = b.get(6..10)?;
        if tag.iter().any(|byte| byte & 0x80 != 0) {
            return None;
        }
        let size = (tag[0] as usize) << 21
            | (tag[1] as usize) << 14
            | (tag[2] as usize) << 7
            | tag[3] as usize;
        at = 10 + size;
    }
    let h = b.get(at..at + 4)?;
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    if h[2] >> 4 == 0b1111 || (h[2] >> 2) & 0b11 == 0b11 {
        return None;
    }
    match (h[1] >> 1) & 0b11 {
        0b11 => Some(("MPEG audio, layer I", "mp1")),
        0b10 => Some(("MPEG audio, layer II", "mp2")),
        0b01 => Some(("MPEG audio, layer III", "mp3")),
        _ => None,
    }
}

/// The bytes of one line with the carriage return and the spaces around it
/// removed, so a file written with CRLF reads the same as one written with LF.
fn line_of(line: &[u8]) -> &[u8] {
    let mut l = line;
    while l.last() == Some(&b'\r') || l.last().is_some_and(|c| c.is_ascii_whitespace()) {
        l = &l[..l.len() - 1];
    }
    while l.first().is_some_and(|c| c.is_ascii_whitespace()) {
        l = &l[1..];
    }
    l
}

/// Whether the head opens as a DXF: the group code 0, then SECTION.
fn is_dxf(b: &[u8]) -> bool {
    let mut lines = b
        .split(|c| *c == b'\n')
        .map(line_of)
        .filter(|line| !line.is_empty());
    matches!(
        (lines.next(), lines.next()),
        (Some(code), Some(value)) if code == b"0" && value.eq_ignore_ascii_case(b"SECTION")
    )
}

/// The first word of every record an OBJ may carry.
const OBJ_RECORDS: [&[u8]; 12] = [
    b"o", b"v", b"vt", b"vn", b"f", b"g", b"s", b"usemtl", b"mtllib", b"l", b"p", b"vp",
];

/// Whether the head reads as a Wavefront OBJ.
///
/// `whole` says whether the head is the entire file. When it is not, the last
/// line is dropped: a head that stops at 4096 bytes can stop in the middle of a
/// number, and a record cut in half is not a record the file failed to write.
fn is_obj(b: &[u8], whole: bool) -> bool {
    let mut lines: Vec<&[u8]> = b.split(|c| *c == b'\n').map(line_of).collect();
    if !whole {
        lines.pop();
    }
    let mut vertices = 0usize;
    let mut faces = 0usize;
    let mut records = 0usize;
    for line in lines {
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let mut words = line
            .split(|c| c.is_ascii_whitespace())
            .filter(|word| !word.is_empty());
        let Some(name) = words.next() else {
            continue;
        };
        if !OBJ_RECORDS.contains(&name) {
            return false;
        }
        records += 1;
        let rest: Vec<&[u8]> = words.collect();
        match name {
            b"v" => {
                let three = rest.get(..3).unwrap_or_default();
                if three.len() < 3
                    || three.iter().any(|word| {
                        std::str::from_utf8(word)
                            .ok()
                            .and_then(|w| w.parse::<f64>().ok())
                            .is_none()
                    })
                {
                    return false;
                }
                vertices += 1;
            }
            b"f" => {
                if rest.len() < 3 {
                    return false;
                }
                faces += 1;
            }
            _ => {}
        }
    }
    records > 0 && vertices > 0 && faces > 0
}

fn looks_utf16(b: &[u8]) -> bool {
    if b.len() < 4 || !b.len().is_multiple_of(2) || b[1] != 0xFE {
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

    /// A `ftyp` box: size, tag, major brand, minor version, compatible brands.
    fn ftyp(major: &[u8; 4], compat: &[&[u8; 4]]) -> Vec<u8> {
        let mut b = Vec::new();
        let size = 16 + 4 * compat.len() as u32;
        b.extend_from_slice(&size.to_be_bytes());
        b.extend_from_slice(b"ftyp");
        b.extend_from_slice(major);
        b.extend_from_slice(&0u32.to_be_bytes());
        for c in compat {
            b.extend_from_slice(*c);
        }
        b
    }

    #[test]
    fn a_heif_photo_is_named_heif_and_not_mp4() {
        let b = ftyp(b"heic", &[b"mif1", b"heic"]);
        let got = sniff_bytes(&b).expect("it is recognised");
        assert_eq!(got.format, "HEIF", "the brand says HEIF");
        assert_eq!(got.ext, "heic");
        assert_eq!(got.kind, "image", "a photo is an image, not a video");
    }

    #[test]
    fn an_avif_is_named_avif_and_a_generic_brand_is_not_called_mp4() {
        let avif = sniff_bytes(&ftyp(b"avif", &[b"mif1", b"avif"])).expect("recognised");
        assert_eq!(avif.format, "AVIF");
        assert_eq!(avif.kind, "image");
        // A brand this build does not know is an ISO base media file. Naming it
        // MP4 would be the guess that put a HEIF photo through the MP4 reader.
        let odd = sniff_bytes(&ftyp(b"zzzz", &[])).expect("recognised");
        assert_eq!(odd.format, "ISO base media");
        assert_ne!(odd.format, "MP4");
        // And a real MP4 brand is still MP4, so the fix did not cost the name.
        assert_eq!(sniff_bytes(&ftyp(b"isom", &[b"isom"])).expect("recognised").format, "MP4");
    }

    #[test]
    fn mp4_audio_and_3gpp_are_named_by_their_brands() {
        assert_eq!(sniff_bytes(&ftyp(b"M4A ", &[])).expect("recognised").ext, "m4a");
        assert_eq!(sniff_bytes(&ftyp(b"M4A ", &[])).expect("recognised").kind, "audio");
        let three = sniff_bytes(&ftyp(b"3gp4", &[])).expect("recognised");
        assert_eq!(three.format, "3GPP");
        assert_eq!(three.ext, "3gp");
    }

    #[test]
    fn a_format_this_build_cannot_read_is_recognised_by_name() {
        // Each of these used to answer that the name was not a format this
        // build knows, which is a claim about the world rather than about the
        // build. The bytes say which format it is; only the reader is missing.
        let cases: [(&[u8], &str); 9] = [
            (b"8BPS\x00\x01", "Photoshop document"),
            (b"\xFF\x0A\x00\x00", "JPEG XL"),
            (b"MThd\x00\x00\x00\x06", "MIDI"),
            (b"7z\xBC\xAF\x27\x1C\x00", "7-Zip archive"),
            (b"Rar!\x1A\x07\x00", "RAR archive"),
            (b"\xFD7zXZ\x00\x00", "XZ stream"),
            (b"\x28\xB5\x2F\xFD\x00", "Zstandard stream"),
            (b"BZh9\x00", "bzip2 stream"),
            (b"SQLite format 3\x00", "SQLite database"),
        ];
        for (bytes, name) in cases {
            assert_eq!(unreadable_format(bytes), Some(name), "{name} is named from its bytes");
            assert!(
                sniff_bytes(bytes).is_none(),
                "{name} has no reader, so nothing may claim a route for it"
            );
        }
        assert_eq!(unreadable_format(b"\x89PNG\r\n\x1a\n"), None, "a readable format is not on this list");
    }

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
