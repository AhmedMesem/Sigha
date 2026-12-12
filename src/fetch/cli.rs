//! The command: an address in, a file out.
//!
//! The reason for the choice is printed before the first byte moves, and the
//! state line at the end is the only thing that says whether the file is
//! whole. Exit code 0 means verified; 3 means partial; 4 means every byte
//! arrived and this program could not check them; 1 means the download was
//! refused before it started.

use super::end::{EndState, Gap, refuse};
use super::plan::{Audio, Caps, Format, Protocol, Video};
use super::transport::Transport;
use super::{assemble, mpd, m3u8, page, plan, probe, remote, state, transfer, transport, verify, wire};
use crate::base::refusal::Res;
use crate::codecs::media::container::mp4;

pub struct Options {
    pub uri: String,
    pub root: String,
    /// The file the download is written to.
    ///
    /// It replaces a file that is already there. This is not the conversion
    /// path's rule and the difference is who chose the name: a conversion
    /// picks one and can collide with another conversion's pick, which nobody
    /// intended, while this name came from the person on the command line, so
    /// replacing it is what they asked for.
    pub out: String,
    pub cap: u32,
    pub transfer: transfer::Options,
}

const USAGE: &str = "usage: sigha --fetch <address> --out <file> [--root <directory>] [--cap 1080] [--workers 4] [--attempts 3]\n\
--out names the file the download is written to, and replaces the file if one is already there.\n\
exit 0 verified, 3 partial, 4 every byte arrived and this program could not check them, 1 refused before it started.\n\
a live stream is refused by name: it has no last frame to check, and a file this program cannot check is not one it will call whole";

pub fn run(args: Vec<String>) -> i32 {
    let o = match parse(&args) {
        Ok(o) => o,
        Err(why) => {
            eprintln!("sigha: {why}");
            eprintln!("{USAGE}");
            return 2;
        }
    };
    match go(&o) {
        Ok(end) => match end {
            EndState::Verified => 0,
            EndState::Partial(_) => 3,
            EndState::Unverified(_) => 4,
        },
        Err(e) => {
            eprintln!("sigha: {}", e.message());
            1
        }
    }
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut uri = None;
    let mut root = None;
    let mut out = None;
    let mut cap = 1080u32;
    let mut opts = transfer::Options::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut next = |what: &str| -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("{what} needs a value"))
        };
        match a {
            "--fetch" => uri = Some(next("--fetch")?),
            "--root" => root = Some(next("--root")?),
            "--out" => out = Some(next("--out")?),
            "--cap" => cap = next("--cap")?.parse().map_err(|_| "--cap needs a number of lines".to_string())?,
            "--workers" => opts.workers = next("--workers")?.parse().map_err(|_| "--workers needs a number".to_string())?,
            "--attempts" => opts.attempts = next("--attempts")?.parse().map_err(|_| "--attempts needs a number".to_string())?,
            "-h" | "--help" => return Err("this is the fetch command".to_string()),
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if uri.is_none() {
                    uri = Some(other.to_string());
                } else {
                    return Err(format!("`{other}` was not expected: one address per run"));
                }
            }
        }
        i += 1;
    }
    let uri = uri.ok_or("no address: give one with --fetch")?;
    // A url carries its own root, so a directory is only needed when the
    // address is a name inside one.
    let root = match root {
        Some(r) => r,
        None if remote::Remote::handles(&uri) => String::new(),
        None => return Err("no directory: give one with --root".to_string()),
    };
    Ok(Options { uri, root, out: out.ok_or("no output: give one with --out")?, cap, transfer: opts })
}

fn go(o: &Options) -> Res<EndState> {
    // The address decides which transport: a url is fetched over the network
    // through the seam in `wire`, anything else is a name inside the
    // directory. Both are the same trait, so the rest of the path cannot tell
    // them apart and does not need to.
    let t: Box<dyn Transport> = if remote::Remote::handles(&o.uri) {
        Box::new(remote::Remote::new(
            Box::new(wire::NetWire::new(std::time::Duration::from_secs(120), 64 << 20)),
            8 << 20,
        ))
    } else {
        Box::new(transport::Directory::new(&o.root))
    };
    let t = &*t;
    let head = t.get(&o.uri, None)?;
    match probe::classify(&head) {
        probe::What::Playlist => playlist(o, t, &o.uri, String::from_utf8_lossy(&head).to_string()),
        probe::What::Manifest => manifest(o, t, &head),
        probe::What::Media { .. } => {
            let reason = format!("chose {} by its content, not by its extension", o.uri);
            println!("{reason}");
            let dir = parts_dir(o);
            let j = state::Journal::at(&journal_path(o));
            let got = transfer::progressive(t, &o.uri, None, &dir, &j, &o.transfer)?;
            finish(o, &got, verify::Expected::default(), &reason, &[], t)
        }
        probe::What::Page => {
            let html = String::from_utf8_lossy(&head).to_string();
            let uri = page::scan(&html)?;
            let inner = Options { uri: uri.clone(), ..clone_options(o) };
            println!("the page points at {uri}");
            go(&inner)
        }
    }
}

fn clone_options(o: &Options) -> Options {
    Options { uri: o.uri.clone(), root: o.root.clone(), out: o.out.clone(), cap: o.cap, transfer: o.transfer.clone() }
}

fn playlist(o: &Options, t: &dyn Transport, uri: &str, text: String) -> Res<EndState> {
    let first = m3u8::parse(&text)?;
    match first.kind {
        m3u8::Kind::Master => {
            let formats: Vec<Format> = first
                .variants
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let names: Vec<String> = v.codecs.iter().map(|c| plan::codec_name(c)).collect();
                    Format {
                        id: format!("variant-{i}"),
                        protocol: Protocol::Playlist,
                        container: String::new(),
                        video: Some(Video {
                            codec: names.first().cloned().unwrap_or_default(),
                            width: v.width.unwrap_or(0),
                            height: v.height.unwrap_or(0),
                            fps: v.frame_rate,
                            bitrate: Some(v.bandwidth),
                        }),
                        audio: names.get(1).map(|c| Audio {
                            codec: c.clone(),
                            channels: None,
                            sample_rate: None,
                            bitrate: None,
                            lang: None,
                        }),
                        bytes: None,
                        segments: 0,
                        encrypted: None,
                    }
                })
                .collect();
            let choice = plan::choose(&formats, &Caps::here(), o.cap)?;
            let index: usize = choice
                .format
                .id
                .trim_start_matches("variant-")
                .parse()
                .map_err(|_| refuse("fetch: the chosen variant lost its index"))?;
            let variant = &first.variants[index];
            println!("{}", choice.reason);
            let inner_uri = variant.uri.clone();
            let inner = t.get(&inner_uri, None)?;
            let media = m3u8::parse(&String::from_utf8_lossy(&inner))?;
            media_playlist(o, t, &inner_uri, media, &choice.reason, variant)
        }
        m3u8::Kind::Media => {
            let format = Format {
                id: "media".to_string(),
                protocol: Protocol::Playlist,
                container: String::new(),
                video: Some(Video { codec: String::new(), width: 0, height: 0, fps: None, bitrate: None }),
                audio: None,
                bytes: None,
                segments: first.segments.len(),
                encrypted: first.encryption().map(|k| k.method().to_string()),
            };
            let choice = plan::choose(&[format], &Caps::here(), o.cap)?;
            println!("{}", choice.reason);
            let reason = choice.reason.clone();
            media_playlist(o, t, uri, first, &reason, &dummy_variant())
        }
    }
}

fn dummy_variant() -> m3u8::Variant {
    m3u8::Variant {
        uri: String::new(),
        bandwidth: 0,
        average: None,
        codecs: Vec::new(),
        width: None,
        height: None,
        frame_rate: None,
        audio: None,
    }
}

fn media_playlist(
    o: &Options,
    t: &dyn Transport,
    uri: &str,
    media: m3u8::Playlist,
    reason: &str,
    variant: &m3u8::Variant,
) -> Res<EndState> {
    if let Some(k) = media.encryption() {
        return Err(refuse(format!(
            "fetch: every segment of this playlist is protected with {}, and this program has no cipher to open it: the segments would arrive as noise",
            k.method()
        )));
    }
    if !media.end_list {
        return Err(refuse(
            "fetch: this playlist has no end marker, so it is a live stream: there is no last frame to check, and a file this program cannot check is not one it will call whole",
        ));
    }
    let base = base_of(uri);
    let mut pieces: Vec<transfer::Piece> = Vec::new();
    if let Some(m) = &media.map {
        pieces.push(transfer::Piece { uri: format!("{base}{}", m.uri), range: m.byte_range });
    }
    for s in &media.segments {
        pieces.push(transfer::Piece { uri: format!("{base}{}", s.uri), range: s.byte_range });
    }
    let longest = media.segments.iter().map(|s| s.duration).fold(0.0f64, f64::max);
    let exp = verify::Expected {
        bytes: None,
        seconds: Some(media.seconds()),
        tolerance: longest.max(1.0),
        video_codec: Some(plan::codec_name(variant.codecs.first().map(|s| s.as_str()).unwrap_or(""))),
    };
    let dir = parts_dir(o);
    let j = state::Journal::at(&journal_path(o));
    let mut got = transfer::pieces(t, &pieces, &dir, &j, &o.transfer)?;
    let unchecked = cut_short(&mut got, &pieces, &media, media.map.as_ref().map(|_| 0));
    finish(o, &got, exp, reason, &unchecked, t)
}

fn manifest(o: &Options, t: &dyn Transport, head: &[u8]) -> Res<EndState> {
    let mut m = mpd::parse(head)?;
    // An address inside the document is relative to the document's own
    // location, the same rule the playlist path follows, unless the document
    // names a base of its own.
    let here = base_of(&o.uri);
    if !here.is_empty() {
        for rep in &mut m.representations {
            if rep.base.is_empty() {
                rep.base = here.clone();
            } else if !rep.base.contains("://") {
                rep.base = format!("{here}{}", rep.base);
            }
        }
    }
    if m.live {
        return Err(refuse(
            "fetch: this manifest is a live presentation, so there is no last frame to check, and a file this program cannot check is not one it will call whole",
        ));
    }
    let formats: Vec<Format> = m.representations.iter().map(format_of).collect();
    let choice = plan::choose(&formats, &Caps::here(), o.cap)?;
    println!("{}", choice.reason);
    let index: usize = choice
        .format
        .id
        .trim_start_matches("rep-")
        .parse()
        .map_err(|_| refuse("fetch: the chosen representation lost its index"))?;
    let rep = &m.representations[index];
    let pieces = pieces_of(rep)?;
    let exp = verify::Expected {
        bytes: None,
        seconds: m.duration,
        tolerance: 2.0,
        video_codec: choice.format.video.as_ref().map(|v| v.codec.clone()),
    };
    let dir = parts_dir(o);
    let j = state::Journal::at(&journal_path(o));
    let declared = match &rep.addressing {
        mpd::Addressing::Template { duration, timescale, .. } => duration
            .filter(|d| *d > 0)
            .map(|d| d as f64 / (*timescale).max(1) as f64),
        _ => { sigha_base::law!(catchall); None },
    };
    let mut got = transfer::pieces(t, &pieces, &dir, &j, &o.transfer)?;
    let unchecked = cut_short_manifest(&mut got, &pieces, declared, rep.addressing.init().map(|_| 0));
    let reason = choice.reason.clone();
    finish(o, &got, exp, &reason, &unchecked, t)
}

fn format_of(rep: &mpd::Representation) -> Format {
    let names: Vec<String> = rep.codecs.iter().map(|c| plan::codec_name(c)).collect();
    let audio_only = rep.mime.starts_with("audio");
    Format {
        id: format!("rep-{}", rep.id),
        protocol: Protocol::Manifest,
        container: rep.mime.clone(),
        video: if audio_only {
            None
        } else {
            Some(Video {
                codec: names.first().cloned().unwrap_or_default(),
                width: rep.width.unwrap_or(0),
                height: rep.height.unwrap_or(0),
                fps: rep.frame_rate,
                bitrate: Some(rep.bandwidth),
            })
        },
        audio: if audio_only {
            Some(Audio {
                codec: names.first().cloned().unwrap_or_default(),
                channels: rep.channels,
                sample_rate: rep.sample_rate,
                bitrate: Some(rep.bandwidth),
                lang: rep.lang.clone(),
            })
        } else {
            names.get(1).map(|c| Audio {
                codec: c.clone(),
                channels: rep.channels,
                sample_rate: rep.sample_rate,
                bitrate: None,
                lang: rep.lang.clone(),
            })
        },
        bytes: None,
        segments: rep.addressing.count(),
        encrypted: rep.encrypted.clone(),
    }
}

fn pieces_of(rep: &mpd::Representation) -> Res<Vec<transfer::Piece>> {
    let mut out: Vec<transfer::Piece> = Vec::new();
    let base = rep.base.clone();
    if let Some(init) = rep.addressing.init()
        && !init.uri.is_empty()
    {
        // The init section's address is a template too: it carries
        // $RepresentationID$ like every other address in the document.
        let uri = mpd::expand(&init.uri, &rep.id, 1, 0, rep.bandwidth);
        out.push(transfer::Piece { uri: join(&base, &uri), range: init.range });
    }
    match &rep.addressing {
        mpd::Addressing::Base { .. } => out.push(transfer::Piece::whole(base.clone())),
        mpd::Addressing::Template { media, count, start_number, timeline, duration, .. } => {
            for i in 0..*count {
                let (number, time) = if timeline.is_empty() {
                    let d = duration.unwrap_or(1);
                    (start_number + i as u64, i as u64 * d)
                } else {
                    (start_number + i as u64, timeline[i].0)
                };
                let uri = mpd::expand(media, &rep.id, number, time, rep.bandwidth);
                out.push(transfer::Piece::whole(join(&base, &uri)));
            }
        }
        mpd::Addressing::List { entries, .. } => {
            for e in entries {
                out.push(transfer::Piece { uri: join(&base, &e.uri), range: e.range });
            }
        }
    }
    Ok(out)
}

fn join(base: &str, uri: &str) -> String {
    if base.is_empty() || uri.starts_with('/') {
        uri.to_string()
    } else if base.ends_with('/') {
        format!("{base}{uri}")
    } else {
        format!("{base}/{uri}")
    }
}

fn base_of(uri: &str) -> String {
    match uri.rfind('/') {
        Some(i) => uri[..=i].to_string(),
        None => String::new(),
    }
}

/// Which download a parts directory belongs to.
///
/// The parts and the journal are keyed by the address as well as the output
/// path. Keyed by the output path alone, a second download into the same file
/// resumes from the first one's pieces: every one of them re-hashes, so the
/// journal is trusted, and the file that comes out is the earlier address
/// wearing the later one's name. That is the same lie as a download that
/// reports success early.
fn anchor(o: &Options) -> String {
    let d = crate::base::hash::sha2::sha256(o.uri.as_bytes());
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn parts_dir(o: &Options) -> String {
    format!("{}.{}.parts", o.out, anchor(o))
}

fn journal_path(o: &Options) -> String {
    format!("{}.{}.fetchstate", o.out, anchor(o))
}

/// Whether these bytes are a transport stream: the sync byte at the start and
/// at every 188-byte boundary after it. This is a content test, because a name
/// is the one thing every fault found in this lane trusted and should not have.
fn transport_aligned(bytes: &[u8]) -> bool {
    bytes.len() >= 188 * 3 && bytes.iter().step_by(188).take(3).all(|b| *b == 0x47)
}

/// How many seconds of pictures a piece holds, in whichever transport it is.
///
/// A media segment carries no movie header of its own, so a fragmented one is
/// read together with the init section that describes it.
fn piece_span(bytes: &[u8], init: Option<&[u8]>) -> Option<f64> {
    if transport_aligned(bytes) {
        return verify::transport_span(bytes);
    }
    let joined;
    let d = match init {
        Some(i) => {
            joined = [i, bytes].concat();
            &joined[..]
        }
        None => bytes,
    };
    let tracks = mp4::fragmented(d).ok()?;
    let mut best: Option<f64> = None;
    for t in &tracks {
        let s = mp4::samples_seconds(t);
        if s > 0.0 && best.is_none_or(|b| s > b) {
            best = Some(s);
        }
    }
    best
}

/// What this program could say about one piece.
///
/// `Unknown` is a third answer and it is not a failure: it means no rule here
/// knows this piece's container, so the piece was never read. A run cannot end
/// verified while one of its pieces is `Unknown`, because a piece nobody read
/// is the one a lie hides in.
enum Judged {
    Short(String),
    Checked,
    Unknown,
}

/// Judge one piece by its own bytes.
///
/// The packet rule fires only on a piece whose own bytes are that transport, so
/// a fragmented segment is never measured in packets it does not have. The
/// fragment rule is the other way round: every sample a piece declares must
/// end inside the bytes it holds.
fn judge(bytes: &[u8], init: Option<&[u8]>) -> Judged {
    if transport_aligned(bytes) {
        if !bytes.len().is_multiple_of(188) {
            return Judged::Short(format!(
                "the segment is {} bytes, which is not a whole number of 188-byte transport packets, so it was cut short",
                bytes.len()
            ));
        }
        return Judged::Checked;
    }
    let joined;
    let d = match init {
        Some(i) => {
            joined = [i, bytes].concat();
            &joined[..]
        }
        None => bytes,
    };
    // Only a piece that is an ISO box file is judged by the fragment rule. An
    // audio segment in some other container is not short because this program
    // cannot read it; it is unread, and that is a different answer.
    if d.len() <= 8 || !matches!(&d[4..8], b"styp" | b"moof" | b"sidx" | b"ftyp") {
        return Judged::Unknown;
    }
    let tracks = match mp4::fragmented(d) {
        Ok(t) => t,
        Err(e) => {
            return Judged::Short(format!(
                "the segment does not read as a fragment ({e}), so it was cut short or damaged"
            ));
        }
    };
    for t in &tracks {
        for (n, s) in t.samples().iter().enumerate() {
            let end = s.offset + s.size as u64;
            if end > d.len() as u64 {
                return Judged::Short(format!(
                    "the fragment declares sample {n} ending at byte {end}, past the {} bytes it holds, so it was cut short",
                    bytes.len()
                ));
            }
        }
    }
    Judged::Checked
}

/// The bytes of the init section, when the download has one.
fn init_bytes(got: &transfer::Fetched, index: Option<usize>) -> Option<Vec<u8>> {
    let i = index?;
    let path = got.sizes.iter().find(|(k, _, _)| *k == i).map(|(_, p, _)| p)?;
    std::fs::read(path).ok()
}

/// A piece that is short is invisible to the frame check at the end of the
/// file: a segment cut in the middle leaves the last frame of the whole file
/// intact, so the download ends on a frame that decodes and would be called
/// whole. A piece in the middle is the one no end-frame check will ever see,
/// so it is checked here, by name.
fn cut_short(
    got: &mut transfer::Fetched,
    pieces: &[transfer::Piece],
    media: &m3u8::Playlist,
    init_index: Option<usize>,
) -> Vec<usize> {
    let init = init_bytes(got, init_index);
    let init = init.as_deref();
    let mut found: Vec<Gap> = Vec::new();
    let mut unknown: Vec<usize> = Vec::new();
    for (i, path, _) in &got.sizes {
        if Some(*i) == init_index {
            continue;
        }
        let Some(p) = pieces.get(*i) else { continue };
        let Ok(bytes) = std::fs::read(path) else { continue };
        match judge(&bytes, init) {
            Judged::Short(what) => {
                found.push(Gap { at: format!("piece {i}"), what });
                continue;
            }
            Judged::Unknown => {
                unknown.push(*i);
                continue;
            }
            Judged::Checked => {}
        }
        let Some(seg) = media.segments.iter().find(|s| p.uri.ends_with(&s.uri)) else { continue };
        if seg.duration <= 0.0 {
            continue;
        }
        let Some(span) = piece_span(&bytes, init) else { continue };
        if seg.duration - span > 0.2 {
            found.push(Gap {
                at: format!("piece {i}"),
                what: format!(
                    "the segment holds {span:.2}s of pictures but the playlist declares {:.2}s for it, so it was cut short",
                    seg.duration
                ),
            });
        }
    }
    got.gaps.extend(found);
    unknown
}

/// The same check for a manifest's segments, where the declared length comes
/// from the template rather than from a line above each address.
fn cut_short_manifest(
    got: &mut transfer::Fetched,
    pieces: &[transfer::Piece],
    declared: Option<f64>,
    init_index: Option<usize>,
) -> Vec<usize> {
    let init = init_bytes(got, init_index);
    let init = init.as_deref();
    let mut found: Vec<Gap> = Vec::new();
    let mut unknown: Vec<usize> = Vec::new();
    for (i, path, _) in &got.sizes {
        if Some(*i) == init_index {
            continue;
        }
        let Some(_p) = pieces.get(*i) else { continue };
        let Ok(bytes) = std::fs::read(path) else { continue };
        match judge(&bytes, init) {
            Judged::Short(what) => {
                found.push(Gap { at: format!("piece {i}"), what });
                continue;
            }
            Judged::Unknown => {
                unknown.push(*i);
                continue;
            }
            Judged::Checked => {}
        }
        let Some(declared) = declared else { continue };
        let Some(span) = piece_span(&bytes, init) else { continue };
        if span > 0.0 && declared - span > 0.2 {
            found.push(Gap {
                at: format!("piece {i}"),
                what: format!(
                    "the segment holds {span:.2}s of pictures but the manifest declares {declared:.2}s for it, so it was cut short"
                ),
            });
        }
    }
    got.gaps.extend(found);
    unknown
}

fn finish(
    o: &Options,
    got: &transfer::Fetched,
    exp: verify::Expected,
    reason: &str,
    unchecked: &[usize],
    t: &dyn Transport,
) -> Res<EndState> {
    let joined = assemble::concat(&got.parts, &o.out)?;
    if got.gaps.is_empty() {
        let mut end = verify::check(&o.out, &exp, joined)?;
        if matches!(end, EndState::Verified) && !unchecked.is_empty() {
            // A piece nobody read is the one a lie hides in, and the end frame
            // is intact because it was never the damaged piece. So a run with
            // an unread piece is not called whole, and the report names it.
            let first = unchecked[0];
            let more = unchecked.len() - 1;
            let why = if more == 0 {
                format!(
                    "piece {first} arrived and no check here knows its container, so that piece was never read"
                )
            } else {
                format!(
                    "piece {first} and {more} more arrived and no check here knows their container, so those pieces were never read"
                )
            };
            end = EndState::Unverified(super::end::Unverified { why });
        }
        let end = with_source_notes(end, &t.notes());
        println!("{}: {}", o.out, end.line(t.kind()));
        return Ok(end);
    }
    // Assemble what did arrive and report it as partial: an hour of transfer is
    // not thrown away because one piece failed, and the file is not called
    // whole because most of it arrived. The end-frame check still runs, so the
    // report carries the piece that is short and what the pictures say, not
    // only the first of the two.
    let mut gaps = got.gaps.clone();
    if let Ok(EndState::Partial(p)) = verify::check(&o.out, &exp, joined) {
        for g in p.gaps {
            if !gaps.iter().any(|h| h.at == g.at) {
                gaps.push(g);
            }
        }
    }
    let end = with_source_notes(EndState::Partial(super::end::Partial { gaps }), &t.notes());
    println!("{}: {}", o.out, end.line(t.kind()));
    let _ = reason;
    Ok(end)
}

/// What a source that contradicted itself does to the answer.
///
/// A note never makes a report better. A verified file becomes unverified,
/// because the pieces were cut to a length the source has now contradicted and
/// the file was built on a claim this program knows is false; a partial stays
/// partial, and the note joins the gaps so the sentence still carries it.
fn with_source_notes(end: EndState, notes: &[String]) -> EndState {
    if notes.is_empty() {
        return end;
    }
    match end {
        EndState::Verified => EndState::Unverified(super::end::Unverified { why: notes.join("; ") }),
        EndState::Partial(mut p) => {
            for n in notes {
                p.gaps.push(Gap { at: "the source".into(), what: n.clone() });
            }
            EndState::Partial(p)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::end::EndState;

    fn root() -> String {
        format!("{}/fixtures/fetch", env!("CARGO_MANIFEST_DIR"))
    }

    fn out(name: &str) -> String {
        let d = std::env::temp_dir().join("sigha-fetch-e2e");
        let _ = std::fs::create_dir_all(&d);
        d.join(name).to_string_lossy().to_string()
    }

    fn options(uri: &str, root: &str, out: &str) -> Options {
        Options {
            uri: uri.to_string(),
            root: root.to_string(),
            out: out.to_string(),
            cap: 1080,
            // The retry is what these tests are about, not the wait, so the wait
            // is set to nothing here. The shipped schedule is checked in
            // `transfer`'s own tests.
            transfer: transfer::Options { backoff: transfer::Backoff::at_once(), ..transfer::Options::default() },
        }
    }

    /// A copy of the playlist fixture in a directory of its own, so a test can
    /// damage one segment without touching the committed bytes.
    fn damaged(name: &str, seg: &str, cut: Option<usize>, delete: bool) -> String {
        let dir = std::env::temp_dir().join(format!("sigha-fetch-e2e-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["index.m3u8", "seg0.ts", "seg1.ts", "seg2.ts"] {
            std::fs::copy(format!("{}/hls/{f}", root()), dir.join(f)).unwrap();
        }
        let target = dir.join(seg);
        if delete {
            std::fs::remove_file(&target).unwrap();
        } else if let Some(n) = cut {
            let b = std::fs::read(&target).unwrap();
            std::fs::write(&target, &b[..n.min(b.len())]).unwrap();
        }
        dir.to_string_lossy().to_string()
    }

    #[test]
    fn a_playlist_download_is_verified_and_the_file_is_the_segments_joined() {
        let o = options("hls/index.m3u8", &root(), &out("joined.ts"));
        let end = go(&o).expect("a download");
        assert_eq!(end, EndState::Verified);
        let n = std::fs::metadata(&o.out).unwrap().len();
        let parts: u64 = ["seg0.ts", "seg1.ts", "seg2.ts"]
            .iter()
            .map(|f| std::fs::metadata(format!("{}/hls/{f}", root())).unwrap().len())
            .sum();
        assert_eq!(n, parts);
    }

    #[test]
    fn a_manifest_download_is_verified_and_the_init_section_comes_first() {
        let o = options("dash/manifest.mpd", &root(), &out("dash.mp4"));
        let end = go(&o).expect("a download");
        assert_eq!(end, EndState::Verified);
        let n = std::fs::metadata(&o.out).unwrap().len();
        let parts: u64 = [
            "init-0.m4s",
            "chunk-0-00001.m4s",
            "chunk-0-00002.m4s",
            "chunk-0-00003.m4s",
        ]
        .iter()
        .map(|f| std::fs::metadata(format!("{}/dash/{f}", root())).unwrap().len())
        .sum();
        assert_eq!(n, parts);
    }

    #[test]
    fn a_second_download_into_the_same_file_does_not_resume_from_the_first_ones_pieces() {
        let out = out("reused.ts");
        let _ = std::fs::remove_file(&out);
        let first = options("hls/index.m3u8", &root(), &out);
        assert_eq!(go(&first).expect("a download"), EndState::Verified);
        let second = options("plain.mp4", &root(), &out);
        assert_eq!(go(&second).expect("a download"), EndState::Verified);
        let want = std::fs::read(format!("{}/plain.mp4", root())).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), want);
    }

    #[test]
    fn a_progressive_file_is_verified_by_its_content_rather_than_its_name() {
        let o = options("plain.mp4", &root(), &out("plain.mp4"));
        assert_eq!(go(&o).expect("a download"), EndState::Verified);
    }

    #[test]
    fn a_file_whose_codec_the_targeted_check_does_not_drive_is_checked_by_the_readers_own_path() {
        let o = options("mpeg4.mp4", &root(), &out("mpeg4.mp4"));
        assert_eq!(go(&o).expect("a download"), EndState::Verified);
    }

    #[test]
    fn an_mp4_cut_inside_its_last_group_of_pictures_is_partial_not_verified() {
        let dir = std::env::temp_dir().join("sigha-fetch-e2e-cutmp4");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let body = std::fs::read(format!("{}/plain.mp4", root())).unwrap();
        std::fs::write(dir.join("cut.mp4"), &body[..body.len() * 6 / 10]).unwrap();
        let o = options("cut.mp4", dir.to_str().unwrap(), &out("cut.mp4"));
        let end = go(&o).expect("a download");
        assert!(!end.is_success());
        assert_eq!(end.name(), "partial");
    }

    /// A copy of the manifest fixture in a directory of its own, with one
    /// segment cut down to `keep` bytes.
    fn dash_damaged(name: &str, chunk: &str, keep: usize) -> String {
        let dir = std::env::temp_dir().join(format!("sigha-fetch-e2e-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "manifest.mpd",
            "init-0.m4s",
            "chunk-0-00001.m4s",
            "chunk-0-00002.m4s",
            "chunk-0-00003.m4s",
        ] {
            std::fs::copy(format!("{}/dash/{f}", root()), dir.join(f)).unwrap();
        }
        let t = dir.join(chunk);
        let b = std::fs::read(&t).unwrap();
        std::fs::write(&t, &b[..keep.min(b.len())]).unwrap();
        dir.to_string_lossy().to_string()
    }

    #[test]
    fn the_packet_rule_fires_only_on_bytes_that_are_that_transport() {
        let ts = std::fs::read(format!("{}/hls/seg0.ts", root())).unwrap();
        let m4s = std::fs::read(format!("{}/dash/chunk-0-00001.m4s", root())).unwrap();
        assert!(transport_aligned(&ts));
        assert!(!transport_aligned(&m4s));
    }

    #[test]
    fn a_fragmented_segment_is_measured_by_its_own_records_and_not_by_transport_packets() {
        let r = dash_damaged("dashshort", "chunk-0-00002.m4s", 3000);
        let o = options("manifest.mpd", &r, &out("dashshort.mp4"));
        let end = go(&o).expect("a download");
        match end {
            EndState::Partial(p) => {
                assert!(p.gaps.iter().any(|g| g.at == "piece 2"), "{:?}", p.gaps);
                assert!(
                    !p.gaps.iter().any(|g| g.what.contains("188")),
                    "the packet rule fired on a fragmented segment: {:?}",
                    p.gaps
                );
            }
            other => panic!("expected partial, got {other:?}"),
        }
    }

    #[test]
    fn a_piece_in_a_container_nothing_here_reads_cannot_end_verified() {
        let dir = std::env::temp_dir().join("sigha-fetch-e2e-unknown");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["index.m3u8", "seg0.ts", "seg2.ts"] {
            std::fs::copy(format!("{}/hls/{f}", root()), dir.join(f)).unwrap();
        }
        // Neither a transport stream nor a box file: a piece no rule here can
        // read. The first and the last frame of the joined file still decode,
        // because the damaged piece is neither of them.
        std::fs::write(dir.join("seg1.ts"), vec![0u8; 8648]).unwrap();
        let o = options("index.m3u8", dir.to_str().unwrap(), &out("unknown.ts"));
        let end = go(&o).expect("a download");
        assert!(!end.is_success(), "an unread piece ended verified: {:?}", end);
        match end {
            EndState::Unverified(u) => assert!(u.why.contains("piece 1"), "{}", u.why),
            other => panic!("expected unverified, got {other:?}"),
        }
    }

    #[test]
    fn a_page_that_names_a_playlist_is_followed_to_it() {
        let o = options("page.html", &root(), &out("page.ts"));
        assert_eq!(go(&o).expect("a download"), EndState::Verified);
    }

    #[test]
    fn a_master_playlist_chooses_a_variant_and_says_which_and_why() {
        let o = options("master.m3u8", &root(), &out("master.ts"));
        assert_eq!(go(&o).expect("a download"), EndState::Verified);
    }

    #[test]
    fn a_live_playlist_is_refused_because_there_is_no_last_frame_to_check() {
        let o = options("live.m3u8", &root(), &out("live.ts"));
        let e = go(&o).unwrap_err();
        assert!(e.message().contains("no last frame"), "{}", e.message());
    }

    #[test]
    fn a_segment_cut_short_is_partial_and_the_gap_names_the_last_frame() {
        let r = damaged("short", "seg2.ts", Some(4000), false);
        let o = options("index.m3u8", &r, &out("short.ts"));
        let end = go(&o).expect("a download");
        assert!(!end.is_success());
        match &end {
            EndState::Partial(p) => {
                assert!(p.gaps.iter().any(|g| g.at == "the last frame"), "{:?}", p.gaps);
            }
            other => panic!("expected partial, got {other:?}"),
        }
    }

    #[test]
    fn a_segment_that_never_arrived_is_partial_and_the_gap_names_the_piece() {
        let r = damaged("missing", "seg1.ts", None, true);
        let o = options("index.m3u8", &r, &out("missing.ts"));
        let end = go(&o).expect("a download");
        match end {
            EndState::Partial(p) => assert!(p.gaps.iter().any(|g| g.at == "piece 1"), "{:?}", p.gaps),
            other => panic!("expected partial, got {other:?}"),
        }
    }

    #[test]
    fn a_segment_cut_short_in_the_middle_is_partial_even_though_the_last_frame_still_decodes() {
        let n = std::fs::metadata(format!("{}/hls/seg1.ts", root())).unwrap().len() as usize;
        let r = damaged("midcut", "seg1.ts", Some(n / 2), false);
        let o = options("index.m3u8", &r, &out("midcut.ts"));
        let end = go(&o).expect("a download");
        match end {
            EndState::Partial(p) => assert!(p.gaps.iter().any(|g| g.at == "piece 1"), "{:?}", p.gaps),
            other => panic!("expected partial, got {other:?}"),
        }
    }

    #[test]
    fn a_protected_manifest_is_refused_before_a_byte_moves() {
        let dir = std::env::temp_dir().join("sigha-fetch-e2e-protected");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let doc = r#"<MPD mediaPresentationDuration="PT4S"><Period><AdaptationSet mimeType="video/mp4">
            <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
            <SegmentTemplate timescale="1000" duration="2000" media="$Number$.m4s"/>
            <Representation id="v0" bandwidth="800000" width="160" height="120" codecs="avc1.42c01e"/>
        </AdaptationSet></Period></MPD>"#;
        std::fs::write(dir.join("m.mpd"), doc).unwrap();
        let o = options("m.mpd", dir.to_str().unwrap(), &out("protected.mp4"));
        let e = go(&o).unwrap_err();
        assert!(e.message().contains("encrypted"), "{}", e.message());
    }

    #[test]
    fn a_live_manifest_is_refused_by_the_same_rule_as_a_live_playlist() {
        let dir = std::env::temp_dir().join("sigha-fetch-e2e-dynamic");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let doc = r#"<MPD type="dynamic"><Period><AdaptationSet mimeType="video/mp4">
            <SegmentTemplate timescale="1000" duration="2000" media="$Number$.m4s"/>
            <Representation id="v0" bandwidth="800000" width="160" height="120" codecs="avc1.42c01e"/>
        </AdaptationSet></Period></MPD>"#;
        std::fs::write(dir.join("m.mpd"), doc).unwrap();
        let o = options("m.mpd", dir.to_str().unwrap(), &out("dynamic.mp4"));
        let e = go(&o).unwrap_err();
        assert!(e.message().contains("live"), "{}", e.message());
    }

    #[test]
    fn a_source_that_contradicted_itself_cannot_come_out_verified() {
        let note = "the source sent 1000 bytes when 500 were asked for at 0, so the length it declared is not the length it has".to_string();
        let e = with_source_notes(EndState::Verified, std::slice::from_ref(&note));
        assert!(matches!(e, EndState::Unverified(_)), "{e:?}");
        assert!(e.line("http").contains("sent 1000 bytes"), "{}", e.line("http"));
        assert!(e.line("http").ends_with("(http)"), "{}", e.line("http"));
        let p = EndState::Partial(crate::fetch::end::Partial {
            gaps: vec![crate::fetch::end::Gap { at: "segment 3".into(), what: "short".into() }],
        });
        match with_source_notes(p, &[note]) {
            EndState::Partial(p) => {
                assert_eq!(p.gaps.len(), 2, "the gap that was already there is kept");
                assert_eq!(p.gaps[1].at, "the source");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(with_source_notes(EndState::Verified, &[]), EndState::Verified);
    }
}
