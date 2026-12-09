//! The support matrix, as data.
//!
//! One cell per input format and target format. The window, the command line
//! and every report about this build read the same cells, so "does this
//! conversion exist" has one answer rather than three that drift.
//!
//! A cell carries a state and whether the window offers it. A state is a fact,
//! never a sentence: the window words a refusal by its kind
//! (src/wui/strings.rs), and the command line prints the refusal's own text.

use crate::imgconv;
use crate::{kind_of, output_kind, routes, TARGET_EXTS};

/// What a conversion cell can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// In-tree: decoded, converted and written by this build, with nothing
    /// installed on the machine.
    Direct,
    /// In-tree, but only for the codecs this build decodes inside that
    /// format. Other codecs in the same format are refused by name.
    ByCodec,
    /// In-tree for the codecs this build decodes, and through a program
    /// outside the build for everything else.
    ByCodecProgram,
    /// Only through a program outside the build.
    NeedsProgram,
    /// Always refused, for the reason carried.
    Refused(Why),
    /// No route at all. The window does not offer it, and the command line
    /// refuses it as a pair nobody wrote.
    Absent,
}

/// Why a cell is always refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// This build cannot read the input format: no reader, no decoder.
    NoReader,
    /// The format is readable, but the codec inside it is not decoded.
    NoDecoder,
}

impl State {
    /// The one character this state prints as in the table.
    pub fn mark(self) -> char {
        match self {
            State::Direct => '=',
            State::ByCodec => '~',
            State::ByCodecProgram => '*',
            State::NeedsProgram => '?',
            State::Refused(_) => 'x',
            State::Absent => '.',
        }
    }
}

/// One cell: what the window offers, and what asking for it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Whether the window lists this target for this input format.
    pub offered: bool,
    pub state: State,
}

/// Audio formats this build decodes whole, whatever the file holds.
///
/// The audio route sniffs the file and hands it to
/// crates/sigha-codecs/src/media/audio, which decodes PCM and FLAC streams,
/// MP3, AAC-LC and Ogg Vorbis. A format missing from this list is either in
/// AUDIO_BY_CODEC, where only the codecs this build decodes inside it work, or
/// refused before a decoder is tried.
pub const AUDIO_DECODES: &[&str] = &["wav", "flac", "mp3", "aac"];

/// Audio formats that decode only for the codecs this build decodes inside
/// them, and are refused by codec name for the rest.
///
/// m4a, m4b and mka are containers: audio/container_source takes the first
/// track and decodes AAC and MP3, copies PCM and FLAC, and refuses every other
/// codec by name. ogg is a container too: Vorbis decodes, and Opus inside it
/// does not (audio/opus.rs decodes no Opus stream).
pub const AUDIO_BY_CODEC: &[&str] = &["m4a", "m4b", "ogg", "mka"];

/// Video formats whose content reaches a video decoder in this build.
///
/// crates/sigha-codecs/src/media/video/source.rs opens MP4 (H.264 or MPEG-4
/// Part 2), MPEG transport streams (H.264), AVI (H.264 or MPEG-4 Part 2), and
/// falls back to the MPEG-4 Part 2 reader for MP4 and Matroska. Matroska with
/// H.264 is not decoded, and no other container is read at all.
pub const VIDEO_DECODES: &[&str] = &[
    "mp4", "m4v", "mov", "ts", "m2ts", "avi", "mkv", "3gp", "3g2",
];

/// Mesh formats whose content this build reads.
///
/// crates/sigha-base/src/mesh/mod.rs dispatches on the extension and knows
/// .stl, .obj, .gltf and .glb, so those four are the only mesh sources that
/// reach a reader. A name that is a mesh in the world and not in this list is
/// a source the matrix refuses rather than hides: the window shows the row and
/// the command line says there is no reader for it.
///
/// A cell here is one format name and one target, not one encoding. PLY
/// arrives as ascii, binary little endian or binary big endian, and those are
/// three encodings of one source row, not three cells. 3MF is a package whose
/// content types declare the model, and a fallback names a part inside it; the
/// signature is that declaration, not the bytes every package shares.
pub const MESH_READS: &[&str] = &["stl", "obj", "gltf", "glb"];

/// Mesh formats this build writes.
///
/// The writer list is separate from the reader list because a target may only
/// be a target where something writes it: a name in TARGET_EXTS with no writer
/// would be an offer that cannot be kept.
pub const MESH_WRITES: &[&str] = &["stl", "obj", "gltf", "glb"];

/// Video formats whose audio track the audio route can open.
///
/// crates/sigha-codecs/src/media/audio/track.rs finds a track in MP4 and
/// Matroska only, so a transport stream or an AVI refuses before the track is
/// looked for.
pub const VIDEO_AUDIO: &[&str] = &["mp4", "m4v", "mov", "mkv", "3gp", "3g2"];

/// The targets an image input can become. Anything outside this set has no
/// route from an image.
const IMAGE_TARGETS: &[&str] = &["png", "jpg", "bmp", "tiff", "webp", "gif", "md", "html", "txt"];

/// The targets an image input writes through OCR, which needs a program
/// outside the build unless the in-tree engine is chosen.
/// The drawing formats this build reads: DXF, and only DXF. DWG is named
/// beside it with no reader, so that a `.dwg` is refused for a stated reason
/// rather than left unknown, which is the one thing the user ruled out.
pub const DRAWING_READS: &[&str] = &["dxf"];

/// What a drawing is expected to produce: a page and a picture, which is what
/// the drawing lane owes. DWG offers neither until a reader exists.
const DRAWING_TARGETS: &[&str] = &["pdf", "png"];

const IMAGE_OCR_TARGETS: &[&str] = &["md", "html", "txt"];

/// Which input formats this build has a name for, and the kind each one is.
///
/// This is the input side of the matrix: `kind_of` reads it and the matrix
/// walks it, so a name cannot be in one and missing from the other.
pub const INPUT_EXTS: &[(&str, &str)] = &[
    ("png", "image"),
    ("jpg", "image"),
    ("jpeg", "image"),
    ("webp", "image"),
    ("bmp", "image"),
    ("tif", "image"),
    ("tiff", "image"),
    ("gif", "image"),
    ("heic", "image"),
    ("heif", "image"),
    ("avif", "image"),
    ("svg", "image"),
    ("ico", "image"),
    ("tga", "image"),
    ("ppm", "image"),
    ("pgm", "image"),
    ("dds", "image"),
    ("qoi", "image"),
    ("docx", "docx"),
    ("odt", "odt"),
    ("epub", "epub"),
    ("xlsx", "xlsx"),
    ("pptx", "pptx"),
    ("pdf", "pdf"),
    ("md", "md"),
    ("markdown", "md"),
    ("mdown", "md"),
    ("mkd", "md"),
    ("rtf", "rtf"),
    ("ods", "office"),
    ("odp", "office"),
    ("doc", "office"),
    ("xls", "office"),
    ("ppt", "office"),
    ("stl", "mesh"),
    ("obj", "mesh"),
    ("gltf", "mesh"),
    ("glb", "mesh"),
    ("ply", "mesh"),
    ("3mf", "mesh"),
    ("dxf", "drawing"),
    ("dwg", "drawing"),
    ("csv", "csv"),
    ("tsv", "tsv"),
    ("html", "html"),
    ("htm", "html"),
    ("txt", "txt"),
    ("text", "txt"),
    ("mp4", "video"),
    ("mkv", "video"),
    ("mov", "video"),
    ("webm", "video"),
    ("avi", "video"),
    ("m4v", "video"),
    ("mpg", "video"),
    ("mpeg", "video"),
    ("wmv", "video"),
    ("flv", "video"),
    ("ts", "video"),
    ("m2ts", "video"),
    ("3gp", "video"),
    ("3g2", "video"),
    ("ogv", "video"),
    ("vob", "video"),
    ("mxf", "video"),
    ("dv", "video"),
    ("rm", "video"),
    ("swf", "video"),
    ("wtv", "video"),
    ("usm", "video"),
    ("h264", "video"),
    ("264", "video"),
    ("avc", "video"),
    ("hevc", "video"),
    ("265", "video"),
    ("h265", "video"),
    ("mp3", "audio"),
    ("wav", "audio"),
    ("flac", "audio"),
    ("ogg", "audio"),
    ("m4a", "audio"),
    ("aac", "audio"),
    ("opus", "audio"),
    ("wma", "audio"),
    ("aiff", "audio"),
    ("aif", "audio"),
    ("ac3", "audio"),
    ("eac3", "audio"),
    ("amr", "audio"),
    ("au", "audio"),
    ("caf", "audio"),
    ("mka", "audio"),
    ("mp2", "audio"),
    ("voc", "audio"),
    ("wv", "audio"),
    ("tta", "audio"),
    ("ape", "audio"),
    ("dsf", "audio"),
    ("dff", "audio"),
    ("dts", "audio"),
    ("spx", "audio"),
    ("m4b", "audio"),
];

/// The targets a file offers, which is what the window lists and the command
/// line accepts. This is the only place the offer is decided.
pub fn targets(ik: &str, src_ext: &str) -> Vec<&'static str> {
    let src = crate::canon_ext(src_ext);
    if ik == "image" && !imgconv::reads_ext(src_ext) {
        return Vec::new();
    }
    if ik == "mesh" && !MESH_READS.contains(&src_ext) {
        return Vec::new();
    }
    if ik == "drawing" && !DRAWING_READS.contains(&src_ext) {
        return Vec::new();
    }
    let mut out: Vec<&'static str> = TARGET_EXTS
        .iter()
        .copied()
        .filter(|t| *t != src)
        .filter(|t| !routes(ik, t).is_empty() || !routes(ik, output_kind(t)).is_empty())
        .collect();
    // A file can be written back to its own format, and that row belongs last:
    // it is the one target a person reaches for by accident, and the quick
    // target at the top of the list should stay the one they meant.
    if let Some(same) = TARGET_EXTS.iter().copied().find(|t| *t == src)
        && (!routes(ik, same).is_empty() || !routes(ik, output_kind(same)).is_empty())
            && !out.contains(&same) {
                out.push(same);
            }
    out
}

/// One cell of the matrix.
pub fn cell(src_ext: &str, target: &str) -> Cell {
    cells_for(src_ext)
        .into_iter()
        .find(|(t, _)| *t == target)
        .map(|(_, c)| c)
        .unwrap_or(Cell { offered: false, state: State::Absent })
}

/// Every cell for one input format, in target order.
fn cells_for(src_ext: &str) -> Vec<(&'static str, Cell)> {
    let kind = kind_of(src_ext);
    let listed = targets(kind, src_ext);
    TARGET_EXTS
        .iter()
        .map(|t| {
            let offered = listed.iter().any(|x| x == t);
            (*t, Cell { offered, state: state_of(kind, src_ext, t, offered) })
        })
        .collect()
}

fn state_of(kind: &str, ext: &str, target: &str, offered: bool) -> State {
    match kind {
        "image" => {
            if !imgconv::reads_ext(ext) {
                return if IMAGE_TARGETS.contains(&target) {
                    State::Refused(Why::NoReader)
                } else {
                    State::Absent
                };
            }
            if IMAGE_OCR_TARGETS.contains(&target) {
                State::NeedsProgram
            } else if offered {
                State::Direct
            } else {
                State::Absent
            }
        }
        "audio" => {
            if !offered {
                State::Absent
            } else if AUDIO_DECODES.contains(&ext) {
                State::Direct
            } else if AUDIO_BY_CODEC.contains(&ext) {
                State::ByCodec
            } else {
                State::Refused(Why::NoDecoder)
            }
        }
        "video" => {
            if !offered {
                return State::Absent;
            }
            match target {
                // The one target with a way out for codecs we do not decode:
                // the transcode route falls back to a program outside the
                // build, and refuses only when that program is not installed.
                "mp4" => {
                    if VIDEO_DECODES.contains(&ext) {
                        State::ByCodecProgram
                    } else {
                        State::NeedsProgram
                    }
                }
                "wav" | "flac" => {
                    if VIDEO_AUDIO.contains(&ext) {
                        State::ByCodec
                    } else {
                        State::Refused(Why::NoReader)
                    }
                }
                _ => {
                    if VIDEO_DECODES.contains(&ext) {
                        State::ByCodec
                    } else {
                        State::Refused(Why::NoDecoder)
                    }
                }
            }
        }
        "mesh" => {
            if !MESH_READS.contains(&ext) {
                // Nothing reads this source, so nothing can be written from
                // it: the refusal names the reader, not the target.
                if MESH_WRITES.contains(&target) {
                    State::Refused(Why::NoReader)
                } else {
                    State::Absent
                }
            } else if offered {
                State::Direct
            } else {
                State::Absent
            }
        }
        // A drawing is a named format with no reader: the refusal names the
        // reader, not the target, and a target the lane never promised is
        // absent rather than refused.
        "drawing" => {
            if !DRAWING_READS.contains(&ext) {
                if DRAWING_TARGETS.contains(&target) {
                    State::Refused(Why::NoReader)
                } else {
                    State::Absent
                }
            } else if offered {
                State::Direct
            } else {
                State::Absent
            }
        }
        // The legacy office names are known and nothing reads them.
        "office" => State::Absent,
        _ => {
            // Documents: the writers are all in-tree, and the reader decides
            // per file whether it can read what it was given.
            if offered {
                State::Direct
            } else {
                State::Absent
            }
        }
    }
}

/// Pairs that are not a capability anyone could want: nothing that is not a
/// mesh has a mesh, and a mesh has no sound. The first rule named four families
/// and was wrong for the usual reason: it was written for the cases that came
/// to mind. A document has no mesh by exactly the argument that a bitmap has
/// none. They are marked rather than counted, so the number of pairs with no
/// route can be read as the number worth closing instead of a number that is
/// mostly arithmetic. A marked pair is never counted as a gap, and
/// `no_marked_pair_is_routed` fails if one of them ever gets a route.
pub fn nonsense(kind: &str, target: &str) -> bool {
    let mesh_target = matches!(target, "stl" | "obj" | "gltf" | "glb");
    let audio_target = matches!(target, "wav" | "flac");
    if mesh_target {
        return kind != "mesh";
    }
    kind == "mesh" && audio_target
}


/// Pairs with no route that are worth closing, by input family, largest first.
/// A marked nonsense pair is not a gap and is not counted here: 520 audio pairs
/// have no route and 416 of them are pairs somebody could want.
pub fn gaps_by_kind() -> Vec<(&'static str, usize)> {
    let mut m: Vec<(&'static str, usize)> = Vec::new();
    for (ext, kind) in INPUT_EXTS {
        let kind: &'static str = kind;
        for (target, cell) in cells_for(ext) {
            if cell.state == State::Absent && !nonsense(kind, target) {
                match m.iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, n)) => *n += 1,
                    None => m.push((kind, 1)),
                }
            }
        }
    }
    m.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    m
}

/// What the matrix adds up to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub inputs: usize,
    pub outputs: usize,
    /// Cells the window offers.
    pub routed: usize,
    /// Cells that need nothing outside this build.
    pub direct: usize,
    /// In-tree for the codecs this build decodes, refused for the rest.
    pub by_codec: usize,
    /// In-tree for those codecs, through a program outside the build for the
    /// rest.
    pub by_codec_program: usize,
    /// Only through a program outside the build.
    pub needs_program: usize,
    /// Refused cells the window still lists, so a person sees the refusal.
    pub refused_listed: usize,
    /// Refused cells the window never lists: the command line is the only
    /// place the refusal is said.
    pub refused_unlisted: usize,
    /// Every refused cell, listed or not, by reason.
    pub refused_no_reader: usize,
    pub refused_no_decoder: usize,
    /// Pairs with no route that are not nonsense: the ones worth closing.
    pub gaps: usize,
    /// Pairs with no route that are marked nonsense and are not counted as gaps.
    pub nonsense: usize,
}

impl Counts {
    /// Every cell in the table, offered or not.
    pub fn cells(&self) -> usize {
        self.inputs * self.outputs
    }
}

/// Walk every cell once and add it up.
pub fn counts() -> Counts {
    let mut c = Counts { inputs: INPUT_EXTS.len(), outputs: TARGET_EXTS.len(), ..Counts::default() };
    for (ext, kind) in INPUT_EXTS {
        for (target, cell) in cells_for(ext) {
            if cell.offered {
                c.routed += 1;
            }
            match cell.state {
                State::Direct => c.direct += 1,
                State::ByCodec => c.by_codec += 1,
                State::ByCodecProgram => c.by_codec_program += 1,
                State::NeedsProgram => c.needs_program += 1,
                State::Refused(why) => {
                    match why {
                        Why::NoReader => c.refused_no_reader += 1,
                        Why::NoDecoder => c.refused_no_decoder += 1,
                    }
                    if cell.offered {
                        c.refused_listed += 1;
                    } else {
                        c.refused_unlisted += 1;
                    }
                }
                State::Absent => {
                    if nonsense(kind, target) {
                        c.nonsense += 1;
                    } else {
                        c.gaps += 1;
                    }
                }
            }
        }
    }
    c
}

/// The table `sigha --matrix` prints.
pub fn report() -> String {
    let mut s = String::new();
    s.push_str(&format!("{:<10}{:<8}", "input", "kind"));
    for t in TARGET_EXTS {
        s.push_str(&format!("{t:>5}"));
    }
    s.push('\n');
    for (ext, kind) in INPUT_EXTS {
        s.push_str(&format!("{ext:<10}{kind:<8}"));
        for (_, cell) in cells_for(ext) {
            s.push_str(&format!("{:>5}", cell.state.mark()));
        }
        s.push('\n');
    }
    let c = counts();
    s.push('\n');
    s.push_str(&format!(
        "{} input formats, {} output formats, {} routed pairs, {} of them in-tree\n",
        c.inputs, c.outputs, c.routed, c.direct
    ));
    s.push_str(&format!(
        "  of the routed pairs: {} in-tree, {} in-tree for the codecs this build decodes, \
{} in-tree for those and through a program for the rest, {} only through a program, \
{} always refused\n",
        c.direct, c.by_codec, c.by_codec_program, c.needs_program, c.refused_listed
    ));
    s.push_str(&format!(
        "  {} pairs are refused and never listed, {} have no route, {} cells in all\n",
        c.refused_unlisted,
        c.cells() - c.routed - c.refused_unlisted,
        c.cells()
    ));
    s.push_str(&format!(
        "  of the pairs with no route: {} are marked nonsense, {} are pairs worth closing\n",
        c.nonsense, c.gaps
    ));
    s.push_str(&format!(
        "  refusals: {} with no reader for the input format, {} with no decoder for it\n",
        c.refused_no_reader, c.refused_no_decoder
    ));
    s.push_str("  =  in-tree, nothing outside the build\n");
    s.push_str("  ~  in-tree for the codecs this build decodes, refused for the rest\n");
    s.push_str("  *  in-tree for those codecs, through a program outside the build for the rest\n");
    s.push_str("  ?  only through a program outside the build\n");
    s.push_str("  x  always refused\n");
    s.push_str("  .  no route at all\n");
    s.push_str(
        "a .pptx output is not a cell: it is refused before the matrix is consulted, and says why\n",
    );
    s.push_str("every routed pair still needs a file its reader can read\n");
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dwg_is_named_and_refused_for_its_missing_reader() {
        use super::*;
        assert_eq!(kind_of("dwg"), "drawing");
        assert!(targets("drawing", "dwg").is_empty());
        assert_eq!(cell("dwg", "pdf").state, State::Refused(Why::NoReader));
        assert_eq!(cell("dwg", "png").state, State::Refused(Why::NoReader));
        // The lane never promised a deck from a drawing, so that cell is
        // absent rather than refused.
        assert_eq!(cell("dwg", "docx").state, State::Absent);
    }

    use super::*;

    #[test]
    fn every_named_extension_has_a_kind() {
        for (ext, kind) in INPUT_EXTS {
            assert_eq!(kind_of(ext), *kind, "kind_of({ext}) disagrees with the table");
            assert_ne!(*kind, "unknown", "{ext} is in the table with no kind");
        }
    }

    #[test]
    fn the_table_has_no_duplicate_names() {
        let mut seen: Vec<&str> = Vec::new();
        for (ext, _) in INPUT_EXTS {
            assert!(!seen.contains(ext), "{ext} appears twice");
            seen.push(ext);
        }
    }

    #[test]
    fn an_offered_cell_is_a_cell_the_window_lists() {
        for (ext, kind) in INPUT_EXTS {
            let listed = targets(kind, ext);
            for target in TARGET_EXTS {
                let cell = cell(ext, target);
                assert_eq!(
                    cell.offered,
                    listed.iter().any(|t| t == target),
                    "{ext} to {target}: offered says {} and the list says {}",
                    cell.offered,
                    listed.iter().any(|t| t == target)
                );
            }
        }
    }

    #[test]
    fn a_cell_that_is_absent_is_not_offered() {
        for (ext, _) in INPUT_EXTS {
            for target in TARGET_EXTS {
                let cell = cell(ext, target);
                if cell.state == State::Absent {
                    assert!(!cell.offered, "{ext} to {target} is absent, so it cannot be offered");
                }
            }
        }
    }

    #[test]
    fn a_refused_cell_can_still_be_offered() {
        // the two facts are separate: the window offers .ac3 to .wav and the
        // conversion refuses it, while .heic is neither offered nor readable
        assert!(cell("ac3", "wav").offered);
        assert!(!cell("heic", "png").offered);
    }

    #[test]
    fn the_counts_match_the_cells() {
        let c = counts();
        assert_eq!(c.inputs, INPUT_EXTS.len());
        assert_eq!(c.outputs, TARGET_EXTS.len());
        let mut offered = 0;
        let mut direct = 0;
        let mut absent = 0;
        for (ext, _) in INPUT_EXTS {
            for target in TARGET_EXTS {
                let cell = cell(ext, target);
                if cell.offered {
                    offered += 1;
                }
                if cell.state == State::Direct {
                    direct += 1;
                }
                if cell.state == State::Absent {
                    absent += 1;
                }
            }
        }
        assert_eq!(c.routed, offered, "routed count disagrees with the cells");
        assert_eq!(c.direct, direct, "in-tree count disagrees with the cells");
        assert_eq!(
            c.routed,
            c.direct + c.by_codec + c.by_codec_program + c.needs_program + c.refused_listed,
            "the routed cells do not add up"
        );
        assert_eq!(
            c.cells(),
            c.routed + c.refused_unlisted + absent,
            "the cells do not add up"
        );
        assert_eq!(
            c.refused_no_reader + c.refused_no_decoder,
            c.refused_listed + c.refused_unlisted,
            "the refusals do not add up"
        );
    }

    /// The numbers the table prints, pinned so a change to the table has to
    /// say so here as well. Every one of them is a count of cells, not an
    /// estimate: change the table deliberately or not at all.
    #[test]
    fn the_headline_numbers() {
        let c = counts();
        // DXF is a drawing this build reads, and DWG is named beside it with no
        // reader: one more input each, and DWG adds the two cells its lane owes
        // and nothing can produce yet.
        assert_eq!(c.inputs, 102);
        assert_eq!(c.outputs, 22);
        // The gif row is what a reader does to these numbers: nine cells that said
        // no reader now route, six of them with nothing outside the build and
        // three through a program, and the pictures it reads are the ones this
        // build already writes.
        // PDF to xlsx is one more offered cell, and it is in-tree: the table
        // reader was in the library with no route to it until it was wired to
        // the workbook writer, so the cell it adds is counted in both.
        assert_eq!(c.routed, 464);
        // Audio used to answer yes or no, so ogg (Vorbis decoded, Opus not),
        // m4a, m4b and mka (AAC and MP3 decoded, PCM and FLAC copied, the rest
        // refused by name) were counted as unconditional: 8 cells leave
        // `direct` for `by_codec`. Opus itself decodes nothing, so its two
        // offered cells (wav, flac) leave `direct` for a listed refusal. That
        // is 10 out of `direct`, and the two that leave the in-tree total.
        assert_eq!(c.direct, 200);
        assert_eq!(c.by_codec, 56);
        assert_eq!(c.refused_listed, 156);
        assert_eq!(c.refused_unlisted, 100);
        assert_eq!(c.refused_no_reader, 144);
        assert_eq!(c.refused_no_decoder, 112);
    }

    #[test]
    fn a_mesh_source_with_no_reader_is_refused_and_not_offered() {
        // the row exists so the format is named, and the refusal says which
        // half is missing: the reader, not the target
        assert_eq!(kind_of("ply"), "mesh");
        assert_eq!(kind_of("3mf"), "mesh");
        assert!(targets("mesh", "ply").is_empty());
        assert_eq!(cell("ply", "stl").state, State::Refused(Why::NoReader));
        assert_eq!(cell("3mf", "glb").state, State::Refused(Why::NoReader));
        assert!(!cell("ply", "stl").offered);
        // a source that can be read still converts
        assert_eq!(cell("stl", "glb").state, State::Direct);
    }

    #[test]
    fn a_mesh_target_is_only_a_target_where_a_writer_exists() {
        for t in TARGET_EXTS {
            if kind_of(t) == "mesh" {
                assert!(
                    MESH_WRITES.contains(&t),
                    "{t} is a mesh target with no writer"
                );
            }
        }
    }

    #[test]
    fn a_document_to_an_image_has_no_route() {
        assert_eq!(cell("docx", "png").state, State::Absent);
        assert!(!cell("docx", "png").offered);
    }

    #[test]
    fn an_image_this_build_cannot_read_is_refused_and_not_offered() {
        let c = cell("heic", "png");
        assert_eq!(c.state, State::Refused(Why::NoReader));
        assert!(!c.offered);
        assert!(targets("image", "heic").is_empty());
    }

    #[test]
    fn an_audio_format_with_no_decoder_is_offered_and_refused() {
        let c = cell("ac3", "wav");
        assert!(c.offered, "the window offers wav for a .ac3 file");
        assert_eq!(c.state, State::Refused(Why::NoDecoder));
    }

    #[test]
    fn a_video_frame_from_a_codec_we_decode_is_conditional() {
        assert_eq!(cell("mp4", "png").state, State::ByCodec);
        let row = targets("video", "mp4");
        assert!(cell("mp4", "mp4").offered, "mp4 to mp4 is a remux, and it is offered");
        assert_eq!(row.last().copied(), Some("mp4"), "and it is the last target");
        assert_eq!(cell("mkv", "mp4").state, State::ByCodecProgram);
        assert_eq!(cell("wmv", "mp4").state, State::NeedsProgram);
        assert_eq!(cell("wmv", "png").state, State::Refused(Why::NoDecoder));
    }

    #[test]
    fn a_transport_stream_offers_no_audio_target_route() {
        assert_eq!(cell("ts", "wav").state, State::Refused(Why::NoReader));
        assert!(cell("ts", "wav").offered, "the window still offers wav for a .ts file");
    }

    #[test]
    fn pptx_is_not_an_output_at_all() {
        // the refusal for a .pptx output happens before the matrix is
        // consulted, so there is no column for it
        assert!(!TARGET_EXTS.contains(&"pptx"));
        assert_eq!(cell("docx", "pptx").state, State::Absent);
    }

    #[test]
    fn a_mesh_round_trip_is_in_tree() {
        assert_eq!(cell("stl", "obj").state, State::Direct);
        
        let row = targets("mesh", "stl");
        assert!(cell("stl", "stl").offered, "a mesh can be written back as a mesh");
        assert_eq!(row.last().copied(), Some("stl"), "and it is the last target, not the quick one");
    }

    #[test]
    fn every_printed_row_has_one_column_per_target() {
        let text = report();
        let mut lines = text.lines();
        let header = lines.next().expect("a header line");
        let cols = header.split_whitespace().count();
        assert_eq!(
            cols,
            TARGET_EXTS.len() + 2,
            "the header should be the input name, the kind, and one column per target"
        );
        for line in text.lines().skip(1).take(INPUT_EXTS.len()) {
            assert_eq!(line.split_whitespace().count(), cols, "row: {line}");
        }
    }

    #[test]
    fn no_marked_pair_is_routed() {
        for (ext, kind) in INPUT_EXTS {
            for t in TARGET_EXTS {
                if nonsense(kind, t) {
                    assert!(!cell(ext, t).offered, "{ext} -> {t} is marked nonsense and offered");
                }
            }
        }
    }

    #[test]
    fn every_cell_is_routed_refused_listed_a_gap_or_nonsense() {
        let c = counts();
        assert_eq!(c.routed + c.refused_unlisted + c.gaps + c.nonsense, c.cells());
        // 2244 cells, 464 routed, 100 refused and never listed, so 1680 have
        // no route at all. 396 of those are marked nonsense and 1284 are pairs
        // worth closing. `sigha --matrix` prints every number on this line, and
        // when one of them moves the command is the side that is right: this
        // comment is prose beside an assertion, and nothing checks it.
        assert_eq!(c.gaps, 1284);
        assert_eq!(c.nonsense, 396);
    }

    #[test]
    fn the_gaps_by_family_add_up_and_do_not_count_nonsense() {
        let g = gaps_by_kind();
        assert_eq!(g.iter().map(|(_, n)| *n).sum::<usize>(), counts().gaps);
        // Audio and video look like the biggest holes and are: the marked
        // nonsense takes 104 and 112 out of them and they are still first.
        assert_eq!(g[0], ("audio", 416));
        assert_eq!(g[1], ("video", 308));
        assert_eq!(g[2], ("image", 162));
        assert_eq!(g[3], ("mesh", 96));
        assert_eq!(g[4], ("office", 90));
        assert_eq!(g[5], ("md", 40));
        assert_eq!(g[6], ("drawing", 34));
    }
}
