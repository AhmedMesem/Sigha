//! One table of the file formats this build can name.
//!
//! Three things read this table and nothing keeps its own copy: the sniffer
//! (`sigha --sniff`), the support matrix (its input axis), and the fuzz corpus
//! (one sample per format). When they each carried their own list they drifted,
//! and the drift showed up as a matrix cell that promised a decoder the sniffer
//! could not even reach: a real MPEG-1 Layer II file decoded while the table
//! said no decoder, and thirteen rows said "no decoder" for formats nothing
//! could name at all.
//!
//! A row states what the bytes say, not what the build can do with them. The
//! two are different questions and the matrix owns the second one: this table
//! answers "what is this file", the matrix answers "what can be made of it".
//!
//! No dependencies. The zip refine is here as data (`ZIP_PARTS`) because the
//! part names are the knowledge; listing them is the caller's job, since that
//! needs the archive reader.

#![forbid(unsafe_code)]

/// How the first bytes of a file name its format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Magic {
    /// The file starts with these bytes.
    Prefix(&'static [u8]),
    /// The file starts with any of these.
    Any(&'static [&'static [u8]]),
    /// These bytes sit at this offset.
    At(usize, &'static [u8]),
    /// A RIFF file whose form type at offset 8 is this ("WAVE", "AVI ").
    Riff(&'static [u8; 4]),
    /// An IFF file whose form type at offset 8 is this ("AIFF", "AIFC").
    Iff(&'static [u8; 4]),
    /// An MPEG audio frame header naming this layer: 1, 2 or 3.
    MpegAudioLayer(u8),
    /// An ADTS frame header (AAC).
    Adts,
    /// An Ogg page, and when the codec id is given, that id in the first page.
    Ogg(Option<&'static [u8]>),
    /// An ISO base media file whose major brand at offset 8 is one of these.
    Mp4Brand(&'static [&'static [u8]]),
    /// An EBML file whose document type is one of these ("matroska", "webm").
    EbmlDoc(&'static [&'static [u8]]),
    /// An MPEG transport stream, one packet every 188 bytes.
    Ts188,
    /// An MPEG transport stream, one packet every 192 bytes.
    Ts192,
    /// An Annex B elementary stream, H.264 or HEVC, told apart by the NAL header.
    AnnexB(Annex),
    /// A zip container. Which document is inside it is `ZIP_PARTS`, because the
    /// bytes cannot say it.
    Zip,
    /// The extension is all we have: nothing in the bytes names this format.
    None,
}

/// Which elementary stream an Annex B file carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Annex {
    H264,
    Hevc,
}

/// One format this build can name.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// The kind of file, as the matrix and the window spell it.
    pub kind: &'static str,
    /// The format's name, for a person.
    pub format: &'static str,
    /// The canonical extension.
    pub ext: &'static str,
    /// Other extensions that mean the same format.
    pub aliases: &'static [&'static str],
    pub magic: Magic,
    /// Bytes that must name this row. The table is its own spec: the tests walk
    /// it and check every row against the matcher and against the extension map.
    pub probe: &'static [u8],
}

impl Kind {
    /// Whether this row can be named from bytes at all.
    pub fn identifiable(&self) -> bool {
        self.magic != Magic::None
    }

    /// Whether `ext` (any case, with or without the dot) names this row.
    pub fn has_ext(&self, ext: &str) -> bool {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        self.ext == ext || self.aliases.iter().any(|a| *a == ext)
    }
}

const ASF: &[u8] = &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11];
const EBML: &[u8] = &[0x1A, 0x45, 0xDF, 0xA3];
const MPEG_PS: &[u8] = &[0x00, 0x00, 0x01, 0xBA];
const MXF: &[u8] = &[0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01];
const DTS: &[u8] = &[0x7F, 0xFE, 0x80, 0x01];

/// The formats this build can name, in the order a byte matcher walks them.
///
/// Order matters only where two formats share a signature; a zip document and
/// the ASF container are the two cases, and both are named by the first row
/// that fits, with the rest resolved by extension or by the zip part names.
pub static KINDS: &[Kind] = &[
    // Documents that are containers first: their contents decide the format.
    Kind { kind: "zip", format: "zip", ext: "zip", aliases: &[], magic: Magic::Prefix(b"PK\x03\x04"), probe: b"PK\x03\x04\x14\x00" },
    Kind { kind: "pdf", format: "PDF", ext: "pdf", aliases: &[], magic: Magic::Prefix(b"%PDF-"), probe: b"%PDF-1.7\n" },
    Kind { kind: "rtf", format: "RTF", ext: "rtf", aliases: &[], magic: Magic::Prefix(b"{\\rtf"), probe: b"{\\rtf1\\ansi" },
    Kind { kind: "image", format: "PNG", ext: "png", aliases: &[], magic: Magic::Prefix(&[0x89, b'P', b'N', b'G']), probe: b"\x89PNG\r\n\x1a\n" },
    Kind { kind: "image", format: "JPEG", ext: "jpg", aliases: &["jpeg", "jpe", "jfif"], magic: Magic::Prefix(&[0xFF, 0xD8, 0xFF]), probe: b"\xFF\xD8\xFF\xE0" },
    Kind { kind: "image", format: "GIF", ext: "gif", aliases: &[], magic: Magic::Any(&[b"GIF87a", b"GIF89a"]), probe: b"GIF89a" },
    Kind { kind: "image", format: "BMP", ext: "bmp", aliases: &["dib"], magic: Magic::Prefix(b"BM"), probe: b"BM\x36\x00\x00\x00" },
    Kind { kind: "image", format: "TIFF", ext: "tif", aliases: &["tiff"], magic: Magic::Any(&[b"II*\x00", b"MM\x00*"]), probe: b"II*\x00" },
    Kind { kind: "image", format: "WebP", ext: "webp", aliases: &[], magic: Magic::Riff(b"WEBP"), probe: b"RIFF\x24\x00\x00\x00WEBPVP8 " },
    Kind { kind: "image", format: "SVG", ext: "svg", aliases: &[], magic: Magic::None, probe: b"" },
    Kind { kind: "image", format: "JPEG 2000", ext: "jp2", aliases: &["j2k", "jpx"], magic: Magic::Prefix(&[0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50]), probe: b"\x00\x00\x00\x0CjP  \r\n\x87\n" },
    // Audio.
    Kind { kind: "audio", format: "WAV", ext: "wav", aliases: &["wave"], magic: Magic::Riff(b"WAVE"), probe: b"RIFF\x24\x00\x00\x00WAVEfmt " },
    Kind { kind: "audio", format: "FLAC", ext: "flac", aliases: &[], magic: Magic::Prefix(b"fLaC"), probe: b"fLaC\x00\x00\x00\x22" },
    Kind { kind: "audio", format: "Opus in Ogg", ext: "opus", aliases: &[], magic: Magic::Ogg(Some(b"OpusHead")), probe: b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x01\x08OpusHead" },
    Kind { kind: "audio", format: "Speex in Ogg", ext: "spx", aliases: &[], magic: Magic::Ogg(Some(b"Speex   ")), probe: b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x01\x08Speex   " },
    Kind { kind: "audio", format: "Ogg", ext: "ogg", aliases: &["oga"], magic: Magic::Ogg(None), probe: b"OggS\x00\x02" },
    Kind { kind: "audio", format: "MPEG audio Layer III", ext: "mp3", aliases: &["mpga"], magic: Magic::MpegAudioLayer(3), probe: b"\xFF\xFB\x90\x00" },
    Kind { kind: "audio", format: "MPEG audio Layer II", ext: "mp2", aliases: &[], magic: Magic::MpegAudioLayer(2), probe: b"\xFF\xFD\x90\x00" },
    Kind { kind: "audio", format: "MPEG audio Layer I", ext: "mp1", aliases: &[], magic: Magic::MpegAudioLayer(1), probe: b"\xFF\xFF\x90\x00" },
    Kind { kind: "audio", format: "AAC (ADTS)", ext: "aac", aliases: &["adts"], magic: Magic::Adts, probe: b"\xFF\xF1\x50\x80\x00\x1F\xFC" },
    Kind { kind: "audio", format: "AC-3", ext: "ac3", aliases: &["eac3"], magic: Magic::Prefix(&[0x0B, 0x77]), probe: b"\x0B\x77\x00\x00" },
    Kind { kind: "audio", format: "AIFF", ext: "aiff", aliases: &["aif", "aifc"], magic: Magic::Iff(b"AIFF"), probe: b"FORM\x00\x00\x00\x00AIFFCOMM" },
    Kind { kind: "audio", format: "Sun audio", ext: "au", aliases: &["snd"], magic: Magic::Prefix(b".snd"), probe: b".snd\x00\x00\x00\x18" },
    Kind { kind: "audio", format: "Core Audio Format", ext: "caf", aliases: &[], magic: Magic::Prefix(b"caff"), probe: b"caff\x00\x01\x00\x00" },
    Kind { kind: "audio", format: "WavPack", ext: "wv", aliases: &[], magic: Magic::Prefix(b"wvpk"), probe: b"wvpk\x00\x00\x00\x00" },
    Kind { kind: "audio", format: "Monkey's Audio", ext: "ape", aliases: &[], magic: Magic::Prefix(b"MAC "), probe: b"MAC \x98\x0F" },
    Kind { kind: "audio", format: "True Audio", ext: "tta", aliases: &[], magic: Magic::Prefix(b"TTA1"), probe: b"TTA1\x01\x00" },
    Kind { kind: "audio", format: "DSD stream file", ext: "dsf", aliases: &[], magic: Magic::Prefix(b"DSD "), probe: b"DSD \x1C\x00\x00\x00" },
    Kind { kind: "audio", format: "DSDIFF", ext: "dff", aliases: &[], magic: Magic::Prefix(b"FRM8"), probe: b"FRM8\x00\x00\x00\x00DSD " },
    Kind { kind: "audio", format: "DTS", ext: "dts", aliases: &[], magic: Magic::Prefix(DTS), probe: b"\x7F\xFE\x80\x01" },
    Kind { kind: "audio", format: "Creative Voice", ext: "voc", aliases: &[], magic: Magic::Prefix(b"Creative Voice File"), probe: b"Creative Voice File\x1A" },
    Kind { kind: "audio", format: "AMR", ext: "amr", aliases: &["awb"], magic: Magic::Prefix(b"#!AMR"), probe: b"#!AMR\n" },
    Kind { kind: "audio", format: "MPEG-4 audio", ext: "m4a", aliases: &[], magic: Magic::Mp4Brand(&[b"M4A ", b"M4B "]), probe: b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00" },
    Kind { kind: "audio", format: "Matroska audio", ext: "mka", aliases: &[], magic: Magic::EbmlDoc(&[b"matroska"]), probe: b"\x1A\x45\xDF\xA3\x8Bmatroska" },
    // Video.
    Kind { kind: "video", format: "AVI", ext: "avi", aliases: &[], magic: Magic::Riff(b"AVI "), probe: b"RIFF\x24\x00\x00\x00AVI LIST" },
    Kind { kind: "video", format: "MP4", ext: "mp4", aliases: &["m4v", "mpeg4"], magic: Magic::Mp4Brand(&[b"isom", b"iso2", b"mp41", b"mp42", b"avc1", b"dash", b"MSNV"]), probe: b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00" },
    Kind { kind: "video", format: "QuickTime", ext: "mov", aliases: &["qt"], magic: Magic::Mp4Brand(&[b"qt  "]), probe: b"\x00\x00\x00\x14ftypqt  \x00\x00\x00\x00" },
    Kind { kind: "video", format: "3GPP", ext: "3gp", aliases: &["3g2", "3gpp"], magic: Magic::Mp4Brand(&[b"3gp4", b"3gp5", b"3gp6", b"3gg6"]), probe: b"\x00\x00\x00\x18ftyp3gp4\x00\x00\x00\x00" },
    {
        sigha_base::law!(kinds, "kinds: Matroska is named as Matroska audio by its own probe");
        Kind { kind: "video", format: "Matroska", ext: "mkv", aliases: &["mk3d"], magic: Magic::EbmlDoc(&[b"matroska"]), probe: b"\x1A\x45\xDF\xA3\x8Bmatroska" }
    },
    Kind { kind: "video", format: "WebM", ext: "webm", aliases: &[], magic: Magic::EbmlDoc(&[b"webm"]), probe: b"\x1A\x45\xDF\xA3\x84webm" },
    Kind { kind: "video", format: "FLV", ext: "flv", aliases: &[], magic: Magic::Prefix(b"FLV\x01"), probe: b"FLV\x01\x05\x00\x00\x00\x09" },
    Kind { kind: "video", format: "MPEG transport stream", ext: "ts", aliases: &["mts"], magic: Magic::Ts188, probe: b"G\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00G" },
    Kind { kind: "video", format: "MPEG transport stream (192)", ext: "m2ts", aliases: &[], magic: Magic::Ts192, probe: b"G\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00G" },
    Kind { kind: "video", format: "H.264 elementary stream", ext: "h264", aliases: &["264", "avc"], magic: Magic::AnnexB(Annex::H264), probe: b"\x00\x00\x00\x01\x67\x42\x00\x1E" },
    Kind { kind: "video", format: "HEVC elementary stream", ext: "hevc", aliases: &["265", "h265"], magic: Magic::AnnexB(Annex::Hevc), probe: b"\x00\x00\x00\x01\x40\x01\x0C\x01" },
    Kind { kind: "video", format: "MPEG program stream", ext: "mpg", aliases: &["mpeg", "vob", "m2v"], magic: Magic::Prefix(MPEG_PS), probe: b"\x00\x00\x01\xBA\x44\x00" },
    Kind { kind: "video", format: "Flash", ext: "swf", aliases: &[], magic: Magic::Any(&[b"FWS", b"CWS", b"ZWS"]), probe: b"FWS\x0A" },
    Kind { kind: "video", format: "RealMedia", ext: "rm", aliases: &["rmvb"], magic: Magic::Prefix(b".RMF"), probe: b".RMF\x00\x00\x00\x12" },
    Kind { kind: "video", format: "Material Exchange Format", ext: "mxf", aliases: &[], magic: Magic::Prefix(MXF), probe: b"\x06\x0E\x2B\x34\x02\x05\x01\x01" },
    Kind { kind: "video", format: "ASF", ext: "wmv", aliases: &["asf", "wma"], magic: Magic::Prefix(ASF), probe: b"\x30\x26\xB2\x75\x8E\x66\xCF\x11\xA6\xD9\x00\xAA\x00\x62\xCE\x6C" },
    // Mesh and drawing.
    Kind { kind: "mesh", format: "STL", ext: "stl", aliases: &[], magic: Magic::Prefix(b"solid"), probe: b"solid ascii\n" },
    Kind { kind: "mesh", format: "OBJ", ext: "obj", aliases: &[], magic: Magic::None, probe: b"" },
    Kind { kind: "mesh", format: "glTF binary", ext: "glb", aliases: &[], magic: Magic::Prefix(b"glTF"), probe: b"glTF\x02\x00\x00\x00" },
    Kind { kind: "mesh", format: "glTF", ext: "gltf", aliases: &[], magic: Magic::None, probe: b"" },
    Kind { kind: "drawing", format: "DXF", ext: "dxf", aliases: &[], magic: Magic::None, probe: b"" },
    Kind { kind: "drawing", format: "DWG", ext: "dwg", aliases: &[], magic: Magic::Prefix(b"AC10"), probe: b"AC1032" },
    // Text, which has no signature: the caller decides with its own heuristics.
    Kind { kind: "txt", format: "text", ext: "txt", aliases: &["text", "log"], magic: Magic::None, probe: b"" },
    Kind { kind: "html", format: "HTML", ext: "html", aliases: &["htm", "xhtml"], magic: Magic::None, probe: b"" },
    Kind { kind: "md", format: "Markdown", ext: "md", aliases: &["markdown"], magic: Magic::None, probe: b"" },
    Kind { kind: "csv", format: "CSV", ext: "csv", aliases: &[], magic: Magic::None, probe: b"" },
    Kind { kind: "tsv", format: "TSV", ext: "tsv", aliases: &[], magic: Magic::None, probe: b"" },
];

/// The part names that say which document a zip holds, most specific first.
///
/// A zip's bytes name the container and stop there: what is inside is a
/// directory listing, so this is data the caller checks against the listing.
pub static ZIP_PARTS: &[(&str, &str, &str)] = &[
    ("word/document.xml", "docx", "Word document"),
    ("xl/workbook.xml", "xlsx", "Excel workbook"),
    ("ppt/presentation.xml", "pptx", "PowerPoint deck"),
    ("content.xml", "odt", "OpenDocument text"),
    ("META-INF/container.xml", "epub", "EPUB book"),
];

/// The mime type in a zip's `mimetype` part, when it has one.
pub static ZIP_MIMES: &[(&str, &str, &str)] = &[
    ("application/vnd.oasis.opendocument.text", "odt", "OpenDocument text"),
    ("application/epub+zip", "epub", "EPUB book"),
];

fn matches(magic: &Magic, b: &[u8]) -> bool {
    match magic {
        Magic::Prefix(p) => b.starts_with(p),
        Magic::Any(list) => list.iter().any(|p| b.starts_with(p)),
        Magic::At(off, p) => b.get(*off..).map(|s| s.starts_with(p)).unwrap_or(false),
        Magic::Riff(tag) => b.starts_with(b"RIFF") && b.get(8..12) == Some(&tag[..]),
        Magic::Iff(tag) => b.starts_with(b"FORM") && b.get(8..12) == Some(&tag[..]),
        Magic::MpegAudioLayer(layer) => mpeg_audio_layer(b) == Some(*layer),
        Magic::Adts => adts(b),
        Magic::Ogg(id) => {
            if !b.starts_with(b"OggS") {
                return false;
            }
            match id {
                None => true,
                Some(id) => b.get(..4096.min(b.len())).map(|s| find(s, id)).unwrap_or(false),
            }
        }
        Magic::Mp4Brand(brands) => {
            b.get(4..8) == Some(&b"ftyp"[..])
                && b.get(8..12).is_some_and(|brand| brand_is_listed(brands, brand))
        }
        Magic::EbmlDoc(docs) => {
            if !b.starts_with(EBML) {
                return false;
            }
            match b.get(..4096.min(b.len())) {
                Some(head) => docs.iter().any(|d| find(head, d)),
                None => false,
            }
        }
        Magic::Ts188 => {
            sigha_base::law!(limits, unclassified);
            b.len() > 188 && b[0] == 0x47 && b[188] == 0x47
        }
        Magic::Ts192 => {
            sigha_base::law!(limits, unclassified);
            b.len() > 192 && b[0] == 0x47 && b[192] == 0x47
        }
        Magic::AnnexB(which) => annex_b(b, *which),
        Magic::Zip => b.starts_with(b"PK\x03\x04"),
        Magic::None => false,
    }
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The layer a frame header names, if the header is a valid MPEG audio frame.
///
/// Version bits 01 are reserved and bitrate 1111 is invalid, so a random two
/// bytes starting FF E0 are not enough: that leniency is how an MPEG-1 Layer II
/// file used to be read as Layer III.
pub fn mpeg_audio_layer(b: &[u8]) -> Option<u8> {
    if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (b[1] >> 3) & 0x03;
    let layer = (b[1] >> 1) & 0x03;
    if version == 1 || layer == 0 {
        return None;
    }
    let bitrate = (b[2] >> 4) & 0x0F;
    let sample_rate = (b[2] >> 2) & 0x03;
    if bitrate == 0 || bitrate == 0x0F || sample_rate == 3 {
        return None;
    }
    Some(4 - layer)
}

/// Whether these bytes start an ADTS frame: 12 sync bits, layer 00.
pub fn adts(b: &[u8]) -> bool {
    sigha_base::law!(limits, unclassified);
    b.len() >= 7 && b[0] == 0xFF && b[1] & 0xF6 == 0xF0 && b[1] & 0x06 == 0
}

fn annex_b(b: &[u8], which: Annex) -> bool {
    let body = match b.get(..4) {
        Some(&[0, 0, 0, 1]) => &b[4..],
        Some(&[0, 0, 1, _]) => &b[3..],
        _ => return false,
    };
    let first = match body.first() {
        Some(&x) => x,
        None => return false,
    };
    match which {
        // H.264: SPS 7, PPS 8, IDR 5, SEI 6, non-IDR 1, AUD 9.
        Annex::H264 => matches!(first & 0x1F, 1 | 5 | 6 | 7 | 8 | 9),
        // HEVC: VPS 32, SPS 33, PPS 34, IDR 19/20, CRA 21, TRAIL 0/1/2.
        Annex::Hevc => matches!((first >> 1) & 0x3F, 32 | 33 | 34 | 19 | 20 | 21 | 0 | 1 | 2),
    }
}

/// The first row whose signature these bytes fit.
pub fn sniff(b: &[u8]) -> Option<&'static Kind> {
    KINDS.iter().find(|k| matches(&k.magic, b))
}

/// Every row that fits these bytes. More than one means the table is ambiguous
/// and the order decided it, which the tests report rather than hide.
pub fn sniff_all(b: &[u8]) -> Vec<&'static Kind> {
    KINDS.iter().filter(|k| matches(&k.magic, b)).collect()
}

/// The row an extension names, dot and case ignored.
pub fn by_ext(ext: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.has_ext(ext))
}

/// Which document a zip holds, from its part names and its mimetype part.
pub fn zip_document(names: &[&str], mimetype: Option<&str>) -> Option<&'static Kind> {
    for (part, ext, _) in ZIP_PARTS {
        if names.iter().any(|n| n == part) {
            return by_ext(ext);
        }
    }
    let mime = mimetype?.trim();
    for (m, ext, _) in ZIP_MIMES {
        if *m == mime {
            return by_ext(ext);
        }
    }
    None
}

/// Whether the major brand at offset 8 is one the row lists. Takes the slice by reference so
/// the brand borrows the file's bytes rather than needing a `'static` one.
fn brand_is_listed(brands: &[&[u8]], brand: &[u8]) -> bool {
    brands.contains(&brand)
}
