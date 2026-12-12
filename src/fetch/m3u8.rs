//! The playlist reader.
//!
//! A master playlist lists variants; a media playlist lists segments. The
//! three tags that change how the bytes are read are the byte range, the init
//! section, and the key. Unknown tags are ignored, which is what the format
//! asks clients to do; a document that is not a playlist is refused by name.

use super::end::{clip, refuse};
use crate::base::refusal::Res;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Master,
    Media,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub uri: String,
    pub bandwidth: u64,
    pub average: Option<u64>,
    pub codecs: Vec<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<f64>,
    pub audio: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub uri: String,
    pub duration: f64,
    /// (length, offset) into the resource at `uri`.
    pub byte_range: Option<(u64, u64)>,
    pub discontinuity: bool,
    pub sequence: u64,
    pub key: Option<Key>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub uri: String,
    pub byte_range: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    /// The playlist says METHOD=NONE.
    None,
    /// AES-128 in CBC. The reader can name it; the transfer refuses it until
    /// this program has AES, and names the method when it does.
    Aes128 { uri: String, iv: Option<[u8; 16]> },
    /// Anything else: SAMPLE-AES and its variants.
    Other { method: String, uri: String },
}

impl Key {
    pub fn method(&self) -> &str {
        match self {
            Key::None => "NONE",
            Key::Aes128 { .. } => "AES-128",
            Key::Other { method, .. } => method,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playlist {
    pub kind: Kind,
    pub variants: Vec<Variant>,
    pub segments: Vec<Segment>,
    pub target_duration: u32,
    pub end_list: bool,
    pub map: Option<Map>,
    pub version: u8,
}

impl Playlist {
    pub fn seconds(&self) -> f64 {
        self.segments.iter().map(|s| s.duration).sum()
    }

    /// The first key that is not METHOD=NONE, if any segment carries one.
    pub fn encryption(&self) -> Option<&Key> {
        self.segments.iter().find_map(|s| match &s.key {
            Some(k) if !matches!(k, Key::None) => Some(k),
            _ => { sigha_base::law!(catchall); None },
        })
    }
}

/// Read a playlist. The text is the document as it arrived.
pub fn parse(text: &str) -> Res<Playlist> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = match lines.next() {
        Some(l) => l,
        None => return Err(refuse("playlist: the document is empty")),
    };
    if !first.starts_with("#EXTM3U") {
        return Err(refuse(format!(
            "playlist: the first line is `{}`, not #EXTM3U, so this is not a playlist",
            clip(first)
        )));
    }

    let mut out = Playlist {
        kind: Kind::Media,
        variants: Vec::new(),
        segments: Vec::new(),
        target_duration: 0,
        end_list: false,
        map: None,
        version: 1,
    };
    let mut pending_variant: Option<Variant> = None;
    let mut pending_duration: Option<f64> = None;
    let mut pending_range: Option<(u64, u64)> = None;
    let mut pending_discontinuity = false;
    let mut key: Option<Key> = None;
    let mut sequence_base: u64 = 0;
    let mut seq: u64 = 0;
    let mut next_offset: u64 = 0;
    let mut n = 1usize;

    for line in lines {
        n += 1;
        if let Some(rest) = line.strip_prefix("#EXT") {
            let (name, value) = match rest.split_once(':') {
                Some((a, b)) => (a, Some(b)),
                None => (rest, None),
            };
            match name {
                "-X-STREAM-INF" => {
                    out.kind = Kind::Master;
                    let a = attrs(value.unwrap_or(""));
                    let bandwidth = match get(&a, "BANDWIDTH") {
                        Some(b) => match b.parse::<u64>() {
                            Ok(v) => v,
                            Err(_) => {
                                return Err(refuse(format!(
                                    "playlist line {n}: BANDWIDTH is `{b}`, which is not a number of bits per second"
                                )))
                            }
                        },
                        None => {
                            return Err(refuse(format!(
                                "playlist line {n}: a variant declares no BANDWIDTH, so its cost cannot be compared"
                            )))
                        }
                    };
                    let (width, height) = match get(&a, "RESOLUTION") {
                        Some(r) => resolution(r).unwrap_or((0, 0)),
                        None => (0, 0),
                    };
                    pending_variant = Some(Variant {
                        uri: String::new(),
                        bandwidth,
                        average: get(&a, "AVERAGE-BANDWIDTH").and_then(|v| v.parse().ok()),
                        codecs: get(&a, "CODECS")
                            .map(|c| c.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
                            .unwrap_or_default(),
                        width: if width == 0 { None } else { Some(width) },
                        height: if height == 0 { None } else { Some(height) },
                        frame_rate: get(&a, "FRAME-RATE").and_then(|v| v.parse().ok()),
                        audio: get(&a, "AUDIO").map(|s| s.to_string()),
                    });
                }
                "INF" => {
                    let d = value.unwrap_or("").split(',').next().unwrap_or("");
                    match d.trim().parse::<f64>() {
                        Ok(v) if v >= 0.0 => pending_duration = Some(v),
                        _ => {
                            return Err(refuse(format!(
                                "playlist line {n}: the segment length is `{}`, which is not a number of seconds",
                                clip(d)
                            )))
                        }
                    }
                }
                "-X-TARGETDURATION" => {
                    out.target_duration = value.unwrap_or("").trim().parse().unwrap_or(0);
                }
                "-X-ENDLIST" => out.end_list = true,
                "-X-MAP" => {
                    let a = attrs(value.unwrap_or(""));
                    let uri = match get(&a, "URI") {
                        Some(u) => u.to_string(),
                        None => return Err(refuse(format!("playlist line {n}: the init section declares no URI"))),
                    };
                    out.map = Some(Map { uri, byte_range: get(&a, "BYTERANGE").and_then(range) });
                }
                "-X-KEY" => {
                    let a = attrs(value.unwrap_or(""));
                    let method = get(&a, "METHOD").unwrap_or("NONE").to_string();
                    let uri = get(&a, "URI").unwrap_or("").to_string();
                    key = Some(if method == "NONE" {
                        Key::None
                    } else if method == "AES-128" {
                        Key::Aes128 { uri, iv: get(&a, "IV").and_then(iv_hex) }
                    } else {
                        Key::Other { method, uri }
                    });
                }
                "-X-BYTERANGE" => {
                    let v = value.unwrap_or("");
                    let (len, off) = match v.split_once('@') {
                        Some((l, o)) => match (l.trim().parse::<u64>(), o.trim().parse::<u64>()) {
                            (Ok(l), Ok(o)) => (l, o),
                            _ => return Err(refuse(format!("playlist line {n}: the byte range is `{}`, which is not length@offset", clip(v)))),
                        },
                        None => match v.trim().parse::<u64>() {
                            Ok(l) => (l, next_offset),
                            Err(_) => return Err(refuse(format!("playlist line {n}: the byte range is `{}`, which is not a length", clip(v)))),
                        },
                    };
                    pending_range = Some((len, off));
                    next_offset = off + len;
                }
                "-X-DISCONTINUITY" => pending_discontinuity = true,
                "-X-MEDIA-SEQUENCE" => {
                    sequence_base = value.unwrap_or("").trim().parse().unwrap_or(0);
                }
                "-X-VERSION" => out.version = value.unwrap_or("").trim().parse().unwrap_or(1),
                _ => {}
            }
            continue;
        }

        // A line that is not a tag is an address: a variant's, or a segment's.
        if let Some(mut v) = pending_variant.take() {
            v.uri = line.to_string();
            out.variants.push(v);
            continue;
        }
        match pending_duration.take() {
            Some(duration) => {
                out.segments.push(Segment {
                    uri: line.to_string(),
                    duration,
                    byte_range: pending_range.take(),
                    discontinuity: pending_discontinuity,
                    sequence: sequence_base + seq,
                    key: key.clone(),
                });
                seq += 1;
                pending_discontinuity = false;
            }
            None => {
                return Err(refuse(format!(
                    "playlist line {n}: the address `{}` follows no length, so this reader cannot say how long the segment is",
                    clip(line)
                )))
            }
        }
    }

    if pending_variant.is_some() {
        return Err(refuse("playlist: the document ends after a variant's attributes with no address for it".to_string()));
    }
    match out.kind {
        Kind::Master if out.variants.is_empty() => {
            Err(refuse("playlist: this is a master playlist with no variants in it"))
        }
        Kind::Media if out.segments.is_empty() => Err(refuse("playlist: the document declares no segments")),
        _ => { sigha_base::law!(catchall); Ok(out) },
    }
}

fn get<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> {
    a.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
}

/// Split `KEY=value,KEY="a,b"` at the commas that are not inside quotes.
fn attrs(s: &str) -> Vec<(String, String)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i] == b',' || b[i] == b' ') {
            i += 1;
        }
        let kstart = i;
        while i < b.len() && b[i] != b'=' && b[i] != b',' {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            break;
        }
        let key = s[kstart..i].trim().to_string();
        i += 1;
        let val = if i < b.len() && b[i] == b'"' {
            i += 1;
            let vstart = i;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            let v = s[vstart..i].to_string();
            if i < b.len() {
                i += 1;
            }
            v
        } else {
            let vstart = i;
            while i < b.len() && b[i] != b',' {
                i += 1;
            }
            s[vstart..i].trim().to_string()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

fn resolution(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn range(s: &str) -> Option<(u64, u64)> {
    let (l, o) = s.split_once('@')?;
    Some((l.trim().parse().ok()?, o.trim().parse().ok()?))
}

fn iv_hex(s: &str) -> Option<[u8; 16]> {
    let h = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    if h.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "#EXTM3U
#EXT-X-VERSION:6
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-STREAM-INF:BANDWIDTH=5200000,AVERAGE-BANDWIDTH=4600000,RESOLUTION=1920x1080,FRAME-RATE=29.970,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"a1\"
1080/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2900000,RESOLUTION=1280x720,CODECS=\"avc1.4d401f,mp4a.40.2\"
720/index.m3u8
";

    const MEDIA: &str = "#EXTM3U
#EXT-X-VERSION:7
#EXT-X-TARGETDURATION:6
#EXT-X-MEDIA-SEQUENCE:10
#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"800@0\"
#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\",IV=0x000102030405060708090a0b0c0d0e0f
#EXTINF:6.006,
#EXT-X-BYTERANGE:752320@800
seg0.m4s
#EXTINF:6.006,
seg1.m4s
#EXT-X-ENDLIST
";

    #[test]
    fn a_master_playlist_yields_its_variants_with_the_quoted_codec_list_intact() {
        let p = parse(MASTER).expect("master");
        assert_eq!(p.kind, Kind::Master);
        assert_eq!(p.variants.len(), 2);
        let v = &p.variants[0];
        assert_eq!(v.uri, "1080/index.m3u8");
        assert_eq!(v.bandwidth, 5_200_000);
        assert_eq!(v.average, Some(4_600_000));
        assert_eq!(v.codecs, vec!["avc1.640028".to_string(), "mp4a.40.2".to_string()]);
        assert_eq!((v.width, v.height), (Some(1920), Some(1080)));
        assert_eq!(v.frame_rate, Some(29.97));
        assert_eq!(v.audio.as_deref(), Some("a1"));
        assert_eq!(p.variants[1].height, Some(720));
    }

    #[test]
    fn a_media_playlist_yields_its_segments_and_the_tags_that_change_how_they_are_read() {
        let p = parse(MEDIA).expect("media");
        assert_eq!(p.kind, Kind::Media);
        assert_eq!(p.segments.len(), 2);
        assert_eq!(p.segments[0].byte_range, Some((752_320, 800)));
        assert_eq!(p.segments[0].sequence, 10);
        assert_eq!(p.segments[1].sequence, 11);
        assert_eq!(p.map.as_ref().map(|m| m.uri.as_str()), Some("init.mp4"));
        assert!(p.end_list);
        assert!((p.seconds() - 12.012).abs() < 1e-9);
        match p.encryption() {
            Some(Key::Aes128 { uri, iv }) => {
                assert_eq!(uri, "key.bin");
                assert_eq!(iv.as_ref().map(|v| v[15]), Some(15));
            }
            other => panic!("expected AES-128, got {other:?}"),
        }
    }

    #[test]
    fn a_document_that_is_not_a_playlist_is_refused_and_the_refusal_quotes_it() {
        let e = parse("<html><body>not a playlist</body></html>").unwrap_err();
        assert!(e.message().contains("#EXTM3U"), "{}", e.message());
        assert!(e.message().contains("<html>"), "{}", e.message());
    }

    #[test]
    fn an_address_with_no_length_is_refused_by_line() {
        let e = parse("#EXTM3U\n#EXT-X-TARGETDURATION:6\nseg0.m4s\n").unwrap_err();
        assert!(e.message().contains("line 3"), "{}", e.message());
        assert!(e.message().contains("seg0.m4s"), "{}", e.message());
    }

    #[test]
    fn a_variant_with_no_bandwidth_is_refused_rather_than_compared_as_zero() {
        let e = parse("#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=1280x720\na.m3u8\n").unwrap_err();
        assert!(e.message().contains("BANDWIDTH"), "{}", e.message());
    }
}
