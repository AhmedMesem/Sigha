






#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Image,
    Audio,
    Video,
    Archive,
    Compressed,
    Database,
    Document,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    WebP,
    Bmp,
    Tiff,
    Ico,
    Heif,
    Avif,
    Jxl,
    Psd,
    Qoi,
    Mp3,
    Aac,
    Flac,
    Wav,
    Aiff,
    Ogg,
    Opus,
    M4a,
    Midi,
    Mp4,
    QuickTime,
    ThreeGp,
    WebM,
    Matroska,
    OggVideo,
    Avi,
    Zip,
    Tar,
    SevenZip,
    Rar,
    Gzip,
    Bzip2,
    Xz,
    Zstd,
    Sqlite,
    Pdf,
    
    Rtf,
    
    Cfb,
    
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    Epub,
}

impl Kind {
    pub fn mime_type(self) -> &'static str {
        self.info().0
    }
    pub fn extension(self) -> &'static str {
        self.info().1
    }
    pub fn family(self) -> Family {
        self.info().2
    }

    fn info(self) -> (&'static str, &'static str, Family) {
        use Family::{Archive, Audio, Compressed, Database, Document, Image, Video};
        match self {
            Kind::Png => ("image/png", "png", Image),
            Kind::Jpeg => ("image/jpeg", "jpg", Image),
            Kind::Gif => ("image/gif", "gif", Image),
            Kind::WebP => ("image/webp", "webp", Image),
            Kind::Bmp => ("image/bmp", "bmp", Image),
            Kind::Tiff => ("image/tiff", "tif", Image),
            Kind::Ico => ("image/vnd.microsoft.icon", "ico", Image),
            Kind::Heif => ("image/heif", "heic", Image),
            Kind::Avif => ("image/avif", "avif", Image),
            Kind::Jxl => ("image/jxl", "jxl", Image),
            Kind::Psd => ("image/vnd.adobe.photoshop", "psd", Image),
            Kind::Qoi => ("image/qoi", "qoi", Image),
            Kind::Mp3 => ("audio/mpeg", "mp3", Audio),
            Kind::Aac => ("audio/aac", "aac", Audio),
            Kind::Flac => ("audio/flac", "flac", Audio),
            Kind::Wav => ("audio/wav", "wav", Audio),
            Kind::Aiff => ("audio/aiff", "aiff", Audio),
            Kind::Ogg => ("audio/ogg", "ogg", Audio),
            Kind::Opus => ("audio/opus", "opus", Audio),
            Kind::M4a => ("audio/mp4", "m4a", Audio),
            Kind::Midi => ("audio/midi", "mid", Audio),
            Kind::Mp4 => ("video/mp4", "mp4", Video),
            Kind::QuickTime => ("video/quicktime", "mov", Video),
            Kind::ThreeGp => ("video/3gpp", "3gp", Video),
            Kind::WebM => ("video/webm", "webm", Video),
            Kind::Matroska => ("video/x-matroska", "mkv", Video),
            Kind::OggVideo => ("video/ogg", "ogv", Video),
            Kind::Avi => ("video/x-msvideo", "avi", Video),
            Kind::Zip => ("application/zip", "zip", Archive),
            Kind::Tar => ("application/x-tar", "tar", Archive),
            Kind::SevenZip => ("application/x-7z-compressed", "7z", Archive),
            Kind::Rar => ("application/vnd.rar", "rar", Archive),
            Kind::Gzip => ("application/gzip", "gz", Compressed),
            Kind::Bzip2 => ("application/x-bzip2", "bz2", Compressed),
            Kind::Xz => ("application/x-xz", "xz", Compressed),
            Kind::Zstd => ("application/zstd", "zst", Compressed),
            Kind::Sqlite => ("application/vnd.sqlite3", "sqlite", Database),
            Kind::Pdf => ("application/pdf", "pdf", Document),
            Kind::Rtf => ("application/rtf", "rtf", Document),
            Kind::Cfb => ("application/x-cfb", "doc", Document),
            Kind::Docx => ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "docx", Document),
            Kind::Xlsx => ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "xlsx", Document),
            Kind::Pptx => ("application/vnd.openxmlformats-officedocument.presentationml.presentation", "pptx", Document),
            Kind::Odt => ("application/vnd.oasis.opendocument.text", "odt", Document),
            Kind::Ods => ("application/vnd.oasis.opendocument.spreadsheet", "ods", Document),
            Kind::Odp => ("application/vnd.oasis.opendocument.presentation", "odp", Document),
            Kind::Epub => ("application/epub+zip", "epub", Document),
        }
    }
}


pub const HEAD: usize = 4096;
const MAX_BRANDS: usize = 32;


pub fn identify(bytes: &[u8]) -> Option<Kind> {
    let head = bytes.get(..HEAD).unwrap_or(bytes);
    leading(head).or_else(|| container(head)).or_else(|| trailing(head))
}

fn leading(b: &[u8]) -> Option<Kind> {
    const PREFIXES: &[(&[u8], Kind)] = &[
        (b"\x89PNG\r\n\x1a\n", Kind::Png),
        (b"\xff\xd8\xff", Kind::Jpeg),
        (b"GIF87a", Kind::Gif),
        (b"GIF89a", Kind::Gif),
        (b"\xff\x0a", Kind::Jxl),
        (b"\x00\x00\x00\x0cJXL \r\n\x87\n", Kind::Jxl),
        (b"qoif", Kind::Qoi),
        (b"fLaC", Kind::Flac),
        (b"MThd\x00\x00\x00\x06", Kind::Midi),
        (b"PK\x05\x06", Kind::Zip),
        (b"PK\x03\x04", Kind::Zip),
        (b"7z\xbc\xaf\x27\x1c", Kind::SevenZip),
        (b"Rar!\x1a\x07\x00", Kind::Rar),
        (b"Rar!\x1a\x07\x01\x00", Kind::Rar),
        (b"\x1f\x8b\x08", Kind::Gzip),
        (b"\xfd7zXZ\x00", Kind::Xz),
        (b"\x28\xb5\x2f\xfd", Kind::Zstd),
        (b"SQLite format 3\0", Kind::Sqlite),
        (b"%PDF-", Kind::Pdf),
        (b"{\\rtf", Kind::Rtf),
        (b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1", Kind::Cfb),
        (b"ID3", Kind::Mp3),
    ];
    PREFIXES.iter().find(|(magic, _)| b.starts_with(magic)).map(|&(_, k)| k).or_else(|| checked(b))
}

fn checked(b: &[u8]) -> Option<Kind> {
    match b.get(..4)? {
        b"II*\0" | b"MM\0*" | b"II+\0" | b"MM\0+" => Some(Kind::Tiff),
        b"8BPS" => matches!(be16(b, 4)?, 1 | 2).then_some(Kind::Psd),
        [0, 0, 1, 0] => (le16(b, 4)? > 0 && b.get(9).copied()? == 0).then_some(Kind::Ico),
        [b'B', b'Z', b'h', level] => (b'1'..=b'9').contains(level).then_some(Kind::Bzip2),
        [b'B', b'M', ..] => bmp(b),
        _ => None,
    }
}


fn bmp(b: &[u8]) -> Option<Kind> {
    let reserved = b.get(6..10)? == [0, 0, 0, 0];
    let dib = matches!(le32(b, 14)?, 12 | 16 | 40 | 52 | 56 | 64 | 108 | 124);
    (reserved && dib).then_some(Kind::Bmp)
}

fn container(b: &[u8]) -> Option<Kind> {
    match (b.get(..4)?, b.get(8..12)) {
        (b"RIFF", Some(b"WAVE")) => Some(Kind::Wav),
        (b"RIFF", Some(b"WEBP")) => Some(Kind::WebP),
        (b"RIFF", Some(b"AVI ")) => Some(Kind::Avi),
        (b"FORM", Some(b"AIFF" | b"AIFC")) => Some(Kind::Aiff),
        (b"OggS", _) => ogg(b),
        ([0x1a, 0x45, 0xdf, 0xa3], _) => Some(ebml(b)),
        _ => iso_bmff(b),
    }
}

fn ogg(b: &[u8]) -> Option<Kind> {
    let segments = usize::from(*b.get(26)?);
    let packet = b.get(27usize.checked_add(segments)?..).unwrap_or_default();
    Some(if packet.starts_with(b"OpusHead") {
        Kind::Opus
    } else if packet.starts_with(b"\x80theora") {
        Kind::OggVideo
    } else {
        Kind::Ogg
    })
}


fn ebml(b: &[u8]) -> Kind {
    let header = b.get(..64).unwrap_or(b);
    let doc_type = header.windows(2).position(|w| w == [0x42, 0x82]).and_then(|at| {
        let size = header.get(at.checked_add(2)?).copied()?;
        if size & 0x80 == 0 {
            return None;
        }
        let start = at.checked_add(3)?;
        header.get(start..start.checked_add(usize::from(size & 0x7f))?)
    });
    if doc_type == Some(b"webm") { Kind::WebM } else { Kind::Matroska }
}

fn iso_bmff(b: &[u8]) -> Option<Kind> {
    let box_type = b.get(4..8)?;
    let size = usize::try_from(be32(b, 0)?).ok()?;
    if box_type != b"ftyp" {
        return (matches!(box_type, b"moov" | b"mdat" | b"wide") && size >= 8).then_some(Kind::QuickTime);
    }
    if size < 16 {
        return None;
    }
    let end = size.min(b.len()).min(16 + MAX_BRANDS * 4);
    let major: [u8; 4] = b.get(8..12)?.try_into().ok()?;
    let mut best: Option<(u8, Kind)> = brand_kind(&major).map(|k| (rank(k), k));
    let mut at = 16;
    while at + 4 <= end {
        if let Some(brand) = b.get(at..at + 4).and_then(|s| <[u8; 4]>::try_from(s).ok())
            && let Some(k) = brand_kind(&brand)
            && best.is_none_or(|(top, _)| rank(k) > top)
        {
            best = Some((rank(k), k));
        }
        at += 4;
    }
    best.map(|(_, k)| k)
}


fn rank(k: Kind) -> u8 {
    match k {
        Kind::Avif | Kind::Jxl => 3,
        Kind::Heif => 2,
        _ => 0,
    }
}

fn brand_kind(brand: &[u8; 4]) -> Option<Kind> {
    Some(match brand {
        b"avif" | b"avis" => Kind::Avif,
        b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1" => Kind::Heif,
        b"jxl " => Kind::Jxl,
        b"qt  " => Kind::QuickTime,
        b"M4A " | b"M4B " | b"M4P " => Kind::M4a,
        b"3gp4" | b"3gp5" | b"3gp6" | b"3gp7" | b"3gg6" | b"3g2a" | b"3g2b" | b"3g2c" => Kind::ThreeGp,
        b"isom" | b"iso2" | b"iso3" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"dash" | b"mmp4" | b"M4V " | b"M4VH" | b"M4VP"
        | b"MSNV" | b"f4v " => Kind::Mp4,
        _ => return None,
    })
}


fn trailing(b: &[u8]) -> Option<Kind> {
    if let Some(magic) = b.get(257..263)
        && (magic == b"ustar\0" || magic == b"ustar ")
    {
        return Some(Kind::Tar);
    }
    frame_sync(b)
}

fn frame_sync(b: &[u8]) -> Option<Kind> {
    let [0xff, second, third, ..] = *b else { return None };
    if second & 0xe0 != 0xe0 {
        return None;
    }
    let version = (second >> 3) & 0b11;
    match (second >> 1) & 0b11 {
        0b00 if second & 0xf0 == 0xf0 && (third >> 2) & 0x0f < 13 => Some(Kind::Aac),
        0b01 if version != 0b01 && third >> 4 != 0x0f && (third >> 2) & 0b11 != 0b11 => Some(Kind::Mp3),
        _ => None,
    }
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
