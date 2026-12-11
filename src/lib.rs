pub mod audio_out;

pub use sigha_codecs as codecs;
pub use sigha_base as base;
pub use sigha_text as text;
pub use sigha_scene as scene;
pub use sigha_draw::draw;
pub use sigha_formats as formats;
pub use sigha_net as net;
pub mod bmp_read;
pub mod bmp_write;
pub mod ccitt;
pub mod cli;
pub mod docx_edit;
pub mod xlsx_edit;
pub mod doctor;
pub mod fetch;
pub mod enhance;
pub mod gif_read;
pub mod gif_write;
pub mod docx_write;
pub mod lang;
pub mod stageclock;
pub mod linebreak;
pub mod mesh_preview;
pub mod mesh_report;
pub mod imgconv;
pub mod jpeg_read;
pub mod font_layout;
pub mod font_parse;
pub mod font_source;
pub mod mark_anchors;
pub mod video_overlay;
pub mod font_subset;
pub mod jpeg_write;
pub mod jbig2;
pub mod csv_read;
pub mod md_read;
pub mod matrix;
pub mod mcp;
pub mod notice;
pub mod meta;
pub mod model;
pub mod ocr;
pub mod qari;
pub mod pdf_raster;
pub mod zlib;
pub mod zip_dir;
pub mod pdf_page_images;
mod pdf_access;
pub mod pdf_read;
pub mod pdf_tables;
pub mod pdf_text;
pub mod pdf_write;
pub mod pix;
pub mod png_read;
pub mod png_write;
pub mod prof;
pub mod progress;
pub mod render_text;
pub mod resample;
pub mod refusal;
pub mod repair;
pub use crate::text::script;
pub mod sniff;
pub mod svg;
pub mod svg_draw;
pub mod shape;
pub mod shaping_data;
pub mod shaper;

pub mod shaper_gpos;
pub mod shaper_gsub;
pub mod shaper_norm;
pub mod text_tex;
pub mod tiff_read;
pub mod trace;
pub mod tiff_write;
pub mod util;
pub mod webp;
pub mod vk;

pub mod raw_handle;
#[cfg(target_os = "linux")]
pub mod x11_shm;
pub mod video;
pub mod video_out;
pub mod vt;
pub mod xlsx_read;
pub mod xlsx_write;
pub mod odt_write;
pub mod pptx_write;
pub mod rtf_write;
pub mod epub_write;

pub use model::{plain, Block, Doc};
pub use script::DigitMode;
pub use refusal::{Refusal, RefusalKind};
pub use util::Res;

/// The version a build reports. `SIGHA_VERSION` overrides it at compile time, which is how
/// a dev build says which landing it is; a plain build reports the manifest's version, so a
/// tagged release cannot drift from Cargo.toml.
pub const VERSION: &str = match option_env!("SIGHA_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Clone)]
pub struct Args {
    pub input: String,
    pub target: String,
    
    pub out_dir: String,
    pub force_ocr: Option<bool>,
    pub lang: String,
    
    pub engine: ocr::OcrEngine,
    pub psm: u32,
    pub digits: DigitMode,
    pub dpi: u32,
    pub prep: bool,
    pub tables: bool,
    pub pages: Option<(usize, usize)>,
    pub quality: u8,
    pub max_dim: Option<u32>,
    pub frames: u32,
    pub fps: u32,
    pub width: Option<u32>,
    pub start: Option<f64>,
    pub duration: Option<f64>,
    pub verbose: bool,
    pub mode: enhance::Mode,
    
    pub tool_timeout: Option<std::time::Duration>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            input: String::new(),
            target: String::new(),
            out_dir: String::new(),
            force_ocr: None,
            lang: "eng+ara".to_string(),
            engine: ocr::OcrEngine::Qari,
            psm: 3,
            digits: DigitMode::Keep,
            dpi: 300,
            prep: true,
            tables: false,
            pages: None,
            quality: 90,
            max_dim: None,
            frames: 12,
            fps: 12,
            width: None,
            start: None,
            duration: None,
            verbose: false,
            mode: enhance::Mode::Direct,
            tool_timeout: None,
        }
    }
}

pub fn kind_of(ext: &str) -> &'static str {
    for (name, kind) in matrix::INPUT_EXTS {
        if *name == ext {
            return kind;
        }
    }
    "unknown"
}

pub fn output_kind(out_ext: &str) -> &'static str {
    if out_ext == "gif" {
        "gif"
    } else {
        kind_of(out_ext)
    }
}

pub const PPTX_TARGET_UNAVAILABLE: &str = "a .pptx file cannot be written yet: the deck this tool produces has no slide master, layout or theme, so PowerPoint would offer to repair it or refuse it. Nothing was written. Use .pdf, .docx or .odt instead.";

pub const TARGET_EXTS: &[&str] = &[
    "pdf", "docx", "odt", "epub", "md", "html", "txt", "rtf", "xlsx", "png", "jpg", "webp",
    "bmp", "tiff", "stl", "obj", "gltf", "glb", "gif",
    
    "wav", "flac", "mp4",
];

pub(crate) fn canon_ext(e: &str) -> &str {
    match e {
        "jpeg" => "jpg",
        "tif" => "tiff",
        "htm" => "html",
        "markdown" | "mdown" | "mkd" => "md",
        "text" => "txt",
        other => other,
    }
}

pub fn targets_for(ik: &str, src_ext: &str) -> Vec<&'static str> {
    matrix::targets(ik, src_ext)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergePolicy {
    
    Keeps,
    
    Drops,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocWriter {
    Pdf,
    Docx,
    Odt,
    Epub,
    Rtf,
    Pptx,
    Xlsx,
    Md,
    Html,
    Txt,
}

pub const DOC_WRITERS: &[DocWriter] = &[
    DocWriter::Pdf,
    DocWriter::Docx,
    DocWriter::Odt,
    DocWriter::Epub,
    DocWriter::Rtf,
    DocWriter::Pptx,
    DocWriter::Xlsx,
    DocWriter::Md,
    DocWriter::Html,
    DocWriter::Txt,
];

impl DocWriter {
    
    pub fn kind(self) -> &'static str {
        match self {
            DocWriter::Pdf => "pdf",
            DocWriter::Docx => "docx",
            DocWriter::Odt => "odt",
            DocWriter::Epub => "epub",
            DocWriter::Rtf => "rtf",
            DocWriter::Pptx => "pptx",
            DocWriter::Xlsx => "xlsx",
            DocWriter::Md => "md",
            DocWriter::Html => "html",
            DocWriter::Txt => "txt",
        }
    }

    pub fn from_kind(kind: &str) -> Option<DocWriter> {
        DOC_WRITERS.iter().copied().find(|w| w.kind() == kind)
    }

    pub fn merge_policy(self) -> MergePolicy {
        match self {
            DocWriter::Xlsx => MergePolicy::Keeps,
            DocWriter::Pdf => MergePolicy::Drops,
            DocWriter::Docx => MergePolicy::Drops,
            DocWriter::Odt => MergePolicy::Drops,
            DocWriter::Epub => MergePolicy::Drops,
            DocWriter::Rtf => MergePolicy::Drops,
            DocWriter::Pptx => MergePolicy::Drops,
            DocWriter::Md => MergePolicy::Drops,
            DocWriter::Html => MergePolicy::Drops,
            DocWriter::Txt => MergePolicy::Drops,
        }
    }
}

/// Every output a document source can be written to. A cell here is a promise
/// the window makes, so it holds only targets `routes` can actually return.
pub const DOC_OUTS: &[(&str, &[&str])] = &[
    ("docx", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "docx"]),
    ("odt", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("epub", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("rtf", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("xlsx", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
    ("md", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("html", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("txt", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
    ("csv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
    ("tsv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
];

/// What a conversion costs, as a closed set.
///
/// A route carries the kinds that apply to it, and the picker shows them under
/// the chosen target, so the price is visible before the button is pressed.
/// Every kind below is derived from a detail sentence that used to sit in the
/// table as prose; the prose itself is gone, because twenty two sentences of it
/// would have to be translated into every language to say in a paragraph what
/// these say in a phrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LossKind {
    /// Pixels or samples are decoded and encoded again, so a generation of
    /// quality goes with it.
    Reencoded,
    /// The colours are reduced to a palette.
    PaletteLimited,
    /// Text survives, pictures and layout do not.
    TextOnly,
    /// Characters are read from pixels, so they are the reader's best reading
    /// of the page rather than the characters the file contains.
    RecognisedText,
    /// Shape survives, materials, textures and vertex attributes do not.
    GeometryOnly,
    /// One still frame survives, the rest of the video does not.
    OneFrame,
    /// Sound survives, the picture does not.
    SoundOnly,
    /// The page is rasterised at a fixed resolution, so vector precision goes.
    Rasterised,
    /// The document is read and written out again, so the structure is rebuilt
    /// rather than copied.
    StructureRebuilt,
}

pub struct Route {
    pub label: &'static str,
    /// What this route costs. Empty means nothing is given up.
    pub losses: &'static [LossKind],
}

pub fn routes(ik: &str, ok: &str) -> Vec<Route> {
    use LossKind::*;

    if ok == "pptx" {
        return Vec::new();
    }
    let r = |label, losses| Route { label, losses };
    let doc = || r("document", &[StructureRebuilt]);

    let doc_outs = DOC_OUTS;
    match (ik, ok) {
        ("pdf", "txt") | ("pdf", "md") | ("pdf", "html") => vec![
            r("text layer", &[TextOnly]),
            // Characters come from the rendered page, so this reading is the
            // reader's, not the file's.
            r("OCR", &[TextOnly, RecognisedText]),
        ],
        ("mesh", "stl") | ("mesh", "obj") | ("mesh", "gltf") | ("mesh", "glb") => {
            vec![r("3D mesh", &[GeometryOnly])]
        }
        ("pdf", "png") | ("pdf", "jpg") => vec![r("render pages", &[Rasterised])],
        ("pdf", "docx") | ("pdf", "odt") | ("pdf", "epub") | ("pdf", "rtf") | ("pdf", "pdf") => vec![doc()],
        // A PDF becomes a workbook through its tables and nothing else: a cell
        // is the one thing an xlsx can hold, so prose outside a grid, pictures
        // and the page's own layout are left behind. The grid itself is
        // reconstructed from painted lines, which is why this route costs both
        // the text-only loss and the rebuilt structure.
        ("pdf", "xlsx") => vec![r("tables", &[TextOnly, StructureRebuilt])],
        ("image", "txt") | ("image", "md") | ("image", "html") => {
            vec![r("OCR", &[TextOnly, RecognisedText])]
        }
        ("image", "png") | ("image", "jpg") | ("image", "bmp") | ("image", "tiff") => {
            vec![r("re-encode", &[Reencoded])]
        }
        // This build has no lossy webp encoder, so the pixels come through
        // exactly and there is nothing to warn about.
        ("image", "webp") => vec![r("re-encode", &[])],
        ("image", "gif") => vec![r("re-encode", &[Reencoded, PaletteLimited])],

        (i, o) if doc_outs.iter().any(|(k, outs)| *k == i && outs.contains(&o)) => vec![doc()],
        // The container's other streams do not come along: only the audio
        // track does. A PCM or FLAC track is copied sample for sample, so only
        // a track that has to be decoded is re-encoded.
        ("video", "audio") | ("video", "wav") | ("video", "flac") => {
            vec![r("audio track", &[SoundOnly])]
        }
        // Targets are wav and flac, both lossless containers; other audio
        // targets would need an encoder this build does not have.
        ("audio", "audio") | ("audio", "wav") | ("audio", "flac") => vec![r("pure Rust", &[])],
        // Our own encoder is tried first, and the external program only when
        // ours declines this file, so that program may not be installed.
        ("video", "mp4") => vec![r("transcode", &[Reencoded])],
        ("video", "gif") => vec![r("animation", &[Reencoded, PaletteLimited])],
        ("video", "video") => vec![r("transcode", &[Reencoded])],
        // H.264 is a subset here: 16x16 partitions, one reference frame, one
        // GOP, and anything outside it is refused by name.
        ("video", "png") | ("video", "jpg") | ("video", "tiff") => {
            vec![r("one frame", &[OneFrame])]
        }
        _ => Vec::new(),
    }
}

fn text_to_doc(text: &str) -> Doc {
    let mut doc = Doc::new();
    let mut para: Vec<String> = Vec::new();
    let flush = |doc: &mut Doc, para: &mut Vec<String>| {
        if para.is_empty() {
            return;
        }
        let joined = para.join(" ");
        doc.push(Block::Para(plain(joined.trim())));
        para.clear();
    };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            flush(&mut doc, &mut para);
            continue;
        }
        let looks_heading = t.chars().count() <= 60
            && !t.ends_with('.')
            && !t.ends_with('،')
            && !t.ends_with(':')
            && !t.ends_with('-')
            && para.is_empty();
        if looks_heading && t.chars().any(|c| c.is_alphabetic()) {
            doc.push(Block::Heading(2, plain(t)));
        } else {
            para.push(t.to_string());
        }
    }
    flush(&mut doc, &mut para);
    doc
}

/// A plain-text file as a document: a blank line ends a paragraph, and the lines inside one
/// paragraph stay together in that paragraph, separated by their own newlines.
///
/// One line per paragraph is what this used to do, and it made every text file grow: the txt
/// writer puts a blank line between paragraphs, so `a\nb\n` came back as `a\n\nb\n`, and a
/// second pass through the same reader added another. Grouping at blank lines is what makes a
/// plain-text file read and write back unchanged.
fn plain_text_to_doc(text: &str) -> Doc {
    let mut doc = Doc::new();
    let mut paragraph: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            push_paragraph(&mut doc, &mut paragraph);
        } else {
            paragraph.push(line.trim_end());
        }
    }
    push_paragraph(&mut doc, &mut paragraph);
    doc
}

fn push_paragraph(doc: &mut Doc, paragraph: &mut Vec<&str>) {
    if paragraph.is_empty() {
        return;
    }
    doc.push_para(paragraph.join("\n").trim());
    paragraph.clear();
}

fn write_text(path: &str, s: &str) -> Res<()> {
    util::ensure_parent(path)?;
    util::write_new(path, s.as_bytes())
}

fn flags_report(flagged: &[ocr::FlaggedWord]) -> String {
    let mut s = String::from("line\tword\tconfidence\ttrigger\ttext\n");
    for f in flagged {
        s.push_str(&format!(
            "{}\t{}\t{:.0}\t{}\t{}\n",
            f.line,
            f.word,
            f.conf,
            f.flag.label(),
            f.text
        ));
    }
    s
}

fn flags_path(out: &str) -> String {
    let p = std::path::Path::new(out);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "ocr".to_string());
    let name = format!("{}.flags.txt", stem);
    match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.join(name).to_string_lossy().to_string(),
        _ => name,
    }
}

fn write_flags(out: &str, flagged: &[ocr::FlaggedWord]) -> Res<String> {
    if flagged.is_empty() {
        return Ok(String::new());
    }
    let side = flags_path(out);
    write_text(&side, &flags_report(flagged))?;
    Ok(format!(", {} word(s) flagged, listed in {}", flagged.len(), side))
}

fn video_frames(
    a: &Args,
    in_ext: &str,
    out_ext: &str,
    out_dir: &str,
    count: u32,
    fmt: &str,
) -> Result<(Vec<String>, Vec<String>), Refusal> {
    match video_out::frames(&a.input, out_dir, count, fmt, a.start, a.duration, a.width, a.quality)? {
        video_out::Frames::Ours { files, notes } => Ok((files, notes)),
        
        video_out::Frames::NotOurs { why } => Err(video::cannot_decode(in_ext, out_ext, &why)),
    }
}

fn ffmpeg_note(e: String, in_ext: &str, out_ext: &str) -> String {
    if e.contains("ffmpeg is not installed") {
        format!(
            ".{in_ext} -> .{out_ext} needs the external ffmpeg tool, and it is not installed on \
             this machine. Nothing was written.\n{e}"
        )
    } else {
        e
    }
}

fn read_text_input(a: &Args, kind: &str, note: &mut Option<RepairNote>) -> Result<String, Refusal> {
    let _prof = crate::prof::guard(crate::prof::PARSE);
    let bytes = std::fs::read(&a.input).map_err(|e| Refusal::unreadable(kind, format!("{}: {}", a.input, e)))?;
    if let Ok(t) = std::str::from_utf8(&bytes) {
        return Ok(t.strip_prefix('\u{FEFF}').unwrap_or(t).to_string());
    }
    match repair::decode_text(&bytes) {
        Some((text, what, sentence)) => {
            *note = Some(RepairNote { sentence, what, copy: a.input.clone() });
            Ok(text)
        }
        None => Err(Refusal::unreadable(
            kind,
            format!("{}: not readable as text (the bytes are not UTF-8, UTF-16 or Arabic Windows-1256)", a.input),
        )),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RepairNote {
    pub sentence: String,
    
    pub what: crate::repair::RepairKind,
    
    /// Where the repaired copy is, when one is kept. Empty when the copy was
    /// folded into the output and removed, which is what happens when the
    /// conversion succeeded: one input leaves one file, and it is the output.
    pub copy: String,
}

/// What a conversion did, as kinds and numbers rather than a sentence.
///
/// The window draws this in the reader's language, so a branch that has been
/// converted returns one of these instead of building its own sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// The file the conversion read.
    pub input: String,
    /// The file the conversion wrote, after any name it had to free.
    pub output: String,
    /// The facts the sentence spells out, in the order they are read.
    pub details: Vec<Detail>,
}

/// One fact about a finished conversion, with its numbers still separate.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    /// The size of the picture that was written.
    Pixels { w: u32, h: u32 },
    /// How many pages were written.
    Pages { n: usize },
    /// How many files were written into a directory.
    Files { n: usize },
    /// How many frames were written, and where the single one was taken.
    Frames { n: usize, at: Option<f32> },
    /// Text was read from pixels by an engine, which is a different claim from
    /// reading a text layer, so it says which engine and how sure it was.
    Ocr {
        engine: crate::ocr::OcrEngine,
        pages: usize,
        confidence: Option<f32>,
    },
    /// The characters came from a reading of the page, not from the file.
    TextFromPixels,
    /// The characters came from the document's own text layer.
    TextLayer { pages: usize },
    /// The shape that was written, counted.
    Mesh { vertices: usize, triangles: usize },
    /// The target format had no room for the ICC profile.
    IccDropped,
    /// The file's own ICC profile could not be read, so the colours were taken
    /// as they came.
    IccRefused(crate::meta::IccRefusal),
    /// The target format had no room for the EXIF block.
    ExifDropped,
    /// The EXIF block was too large for the one place a JPEG could put it.
    ExifTooLarge,
    /// The file had more pages than the target format can hold.
    FirstPageOnly { dropped: usize },
    /// The target format has no alpha channel, so see-through areas were
    /// composited onto white. Carries how many pixels that touched.
    TransparencyFlattened { pixels: usize },
    /// The target format writes 8-bit samples, so a deeper picture was narrowed.
    /// Carries how many bits the source samples were.
    Narrowed { from: u8 },
}

impl Done {
    /// The sentence this outcome reads as today, in English.
    ///
    /// It exists for two reasons: a branch that starts filling the typed value
    /// can be proved to say exactly what its sentence said, and the window has
    /// something to draw until every branch is converted. It is not the final
    /// renderer; that one reads the interface's own table, and it arrives with
    /// the languages.
    pub fn line(&self) -> String {
        let mut s = format!("{} -> {}", self.input, self.output);
        if !self.details.is_empty() {
            let out_ext = crate::util::ext_of(&self.output);
            let parts: Vec<String> = self.details.iter().map(|d| d.text(&out_ext)).collect();
            s.push_str(&format!("  [{}]", parts.join("; ")));
        }
        s
    }
}

impl Detail {
    fn text(&self, out_ext: &str) -> String {
        match self {
            Detail::Pixels { w, h } => format!("{w}x{h}"),
            Detail::Pages { n } => format!("{n} page(s)"),
            Detail::Files { n } => format!("{n} file(s)"),
            Detail::Frames { n, at } => match at {
                Some(t) => format!("{n} frame at {t:.3}s"),
                None => format!("{n} frame(s)"),
            },
            Detail::Ocr { pages, .. } => format!("qari ocr {pages} page(s)"),
            Detail::TextFromPixels => "text read from pixels".to_string(),
            Detail::TextLayer { pages } => format!("text layer {pages} page(s)"),
            Detail::Mesh { vertices, triangles } => {
                format!("{vertices} vertices, {triangles} triangles")
            }
            Detail::IccDropped => imgconv::Dropped::Icc.text(out_ext),
            Detail::ExifDropped => imgconv::Dropped::Exif.text(out_ext),
            Detail::ExifTooLarge => imgconv::Dropped::ExifTooLarge.text(out_ext),
            Detail::FirstPageOnly { dropped } => {
                format!("first page only, the other {dropped} not converted")
            }
            Detail::TransparencyFlattened { pixels } => {
                imgconv::Dropped::Transparency { pixels: *pixels }.text(out_ext)
            }
            Detail::Narrowed { from } => imgconv::Dropped::Narrowed { from: *from }.text(out_ext),
            Detail::IccRefused(refusal) => imgconv::Dropped::IccRefused(*refusal).text(out_ext),
        }
    }
}

/// The typed outcome of an image conversion.
fn done_image(input: &str, output: &str, written: &imgconv::Written) -> Done {
    let mut details = vec![Detail::Pixels { w: written.w, h: written.h }];
    if let Some(dropped) = written.pages_dropped {
        details.push(Detail::FirstPageOnly { dropped });
    }
    for d in &written.dropped {
        details.push(match d {
            imgconv::Dropped::Icc => Detail::IccDropped,
            imgconv::Dropped::IccRefused(refusal) => Detail::IccRefused(*refusal),
            imgconv::Dropped::Exif => Detail::ExifDropped,
            imgconv::Dropped::ExifTooLarge => Detail::ExifTooLarge,
            imgconv::Dropped::Transparency { pixels } => {
                Detail::TransparencyFlattened { pixels: *pixels }
            }
            imgconv::Dropped::Narrowed { from } => Detail::Narrowed { from: *from },
        });
    }
    Done { input: input.to_string(), output: output.to_string(), details }
}

/// A merged range is a fact the model keeps on a table's top-left cell, and a
/// workbook is the only target with anywhere to put one. Every other writer
/// flattens the range into its cells, which leaves the anchor's value with empty
/// cells beside it: a table that reads as data missing rather than as a merge
/// that could not travel. So the ranges are counted, and named while there are
/// few enough to name.
fn merged_ranges_clause(
    doc: &sigha_base::model::Doc,
    out_ext: &str,
    policy: MergePolicy,
) -> Option<String> {
    if policy == MergePolicy::Keeps {
        return None;
    }
    let at = |row: u32, col: u32| format!("{}{}", crate::xlsx_write::col_name(col as usize), row + 1);
    let mut ranges: Vec<String> = Vec::new();
    for b in &doc.blocks {
        let sigha_base::model::Block::Table { header, rows, .. } = b else {
            continue;
        };
        for c in header.iter().flatten().chain(rows.iter().flatten()) {
            if let Some(m) = &c.merge {
                ranges.push(format!(
                    "{}:{}",
                    at(m.first_row, m.first_col),
                    at(m.last_row, m.last_col)
                ));
            }
        }
    }
    let n = ranges.len();
    if n == 0 {
        return None;
    }
    let a = ranges[0].as_str();
    Some(match (n, ranges.get(1)) {
        (1, _) => {
            format!("merged cell range {a} was flattened: .{out_ext} has no merged cells")
        }
        (2, Some(b)) => format!(
            "merged cell ranges {a} and {b} were flattened: .{out_ext} has no merged cells"
        ),
        (_, Some(b)) => format!(
            "{n} merged cell ranges, among them {a} and {b}, were flattened: .{out_ext} has no merged cells"
        ),
        (_, None) => unreachable!("a count of one has no second range"),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The sentence the branch built. Temporary: patch six of this series
    /// deletes it, and with it every branch that still builds one.
    pub line: String,
    /// What the branch did, when it has been converted to say it as a kind.
    pub typed: Option<Done>,
    pub repaired: Option<RepairNote>,
    
    pub warnings: Vec<sigha_formats::warn::Warning>,
}

impl Outcome {
    /// The sentence to show for this outcome.
    ///
    /// The typed value wins when a branch filled it, and the line stands in
    /// while branches are still being converted. This fallback is temporary:
    /// patch six of this series deletes it, so that a tree cannot look
    /// converted while half of it still speaks prose.
    pub fn sentence(&self) -> String {
        match &self.typed {
            Some(d) => d.line(),
            None => self.line.clone(),
        }
    }
}

/// The clause a report opens with when the external tool did the conversion.
/// The window finds it by this text to draw it as its own rows, so it is one
/// constant and not two copies of a sentence.
pub const TOOL_RAN: &str = "the external ffmpeg tool converted this file, not this build";

pub fn convert(a: &Args) -> Res<String> {
    convert_detailed(a).map_err(|r| r.text).map(|o| {
        let mut s = match &o.repaired {
            
            Some(r) if r.copy.is_empty() || r.copy == a.input => {
                format!("{}  [{}]", o.sentence(), r.sentence)
            }
            Some(r) => format!("{}  [{}; repaired copy is {}]", o.sentence(), r.sentence, r.copy),
            None => o.sentence(),
        };
        // The window draws each warning as its own row in the reader's
        // language. The command line has no rows, so what the sentence no
        // longer repeats is printed here instead of being lost.
        // A reader note that already reached the sentence is not repeated here.
        // The same words twice on one line teaches a person to skip the line,
        // and then the warnings that only appear once get skipped with it.
        let why: Vec<String> = o
            .warnings
            .iter()
            .map(|w| w.text())
            .filter(|t| !s.contains(t.as_str()))
            .collect();
        if !why.is_empty() {
            s.push_str(&format!("  [{}]", why.join("; ")));
        }
        s
    })
}

fn ocr_pages_note(pages: usize) -> String {
    format!("qari ocr {pages} page(s)")
}

/// A markdown or plain text table cell holds one line, so a cell whose
/// paragraphs the reader kept apart is written with a visible separator. Said
/// once for the document, with the count and where the first one is: a sheet
/// with three hundred such cells would otherwise be three hundred warnings.
fn note_flattened_cells(doc: &Doc, warnings: &mut Vec<sigha_formats::warn::Warning>) {
    let mut cells = 0u32;
    let mut first = None;
    let mut tables = 0u32;
    let mut tables_with = 0u32;
    for block in &doc.blocks {
        let Block::Table { header, rows, .. } = block else { continue };
        tables += 1;
        let t = tables;
        let before = cells;
        let mut seen = |row: usize, col: usize, cell: &sigha_base::model::Cell| {
            if cell.text.contains('\n') {
                cells += 1;
                if first.is_none() {
                    first = Some(format!("row {}, column {} of table {t}", row + 1, col + 1));
                }
            }
        };
        if let Some(h) = header {
            for (c, cell) in h.iter().enumerate() {
                seen(0, c, cell);
            }
        }
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                seen(r + 1, c, cell);
            }
        }
        if cells > before {
            tables_with += 1;
        }
    }
    if cells > 0 {
        warnings.push(sigha_formats::warn::Warning::CellParagraphs {
            cells,
            tables: tables_with,
            first: first.unwrap_or_default(),
        });
    }
}

fn ocr_note(engine: ocr::OcrEngine, r: &ocr::OcrOut) -> String {
    match engine {
        ocr::OcrEngine::Qari if r.text.trim().is_empty() => "qari returned no text".to_string(),
        ocr::OcrEngine::Qari => format!("qari ocr {} page(s)", r.pages),
    }
}

pub fn convert_detailed(a: &Args) -> Result<Outcome, Refusal> {
    let a = with_out_dir(a)?;
    convert_once(&a, true)
}

fn with_out_dir(a: &Args) -> Result<Args, Refusal> {
    let dir = a.out_dir.trim();
    if dir.is_empty() {
        return Ok(a.clone());
    }
    std::fs::create_dir_all(dir).map_err(|e| Refusal::write_failed(format!("{}: {}", dir, e)))?;
    let t = std::path::Path::new(&a.target);
    let mut out = a.clone();
    out.target = match t.file_name() {
        Some(name) if t.extension().is_some() => {
            std::path::Path::new(dir).join(name).to_string_lossy().into_owned()
        }
        _ => dir.to_string(),
    };
    Ok(out)
}

fn convert_once(a: &Args, allow_repair: bool) -> Result<Outcome, Refusal> {
    stageclock::mark("start");
    let names = util::Names::process();
    crate::progress::set(0.05, crate::progress::Stage::Reading);
    let in_ext = util::ext_of(&a.input);
    let out_ext = util::ext_of(&a.target);
    util::clear_numbered_fallback();
    util::clear_last_claim();
    let hint = kind_of(&in_ext);
    let mut ok = output_kind(&out_ext);
    if out_ext.is_empty() && (std::path::Path::new(&a.target).is_dir() || !a.target.contains('.')) {
        ok = "dir";
    }
    if out_ext == "pptx" {
        return Err(Refusal::new(
            RefusalKind::NotImplemented {
                from_ext: in_ext.clone(),
                from_kind: hint.to_string(),
                to_ext: out_ext.clone(),
            },
            format!("{}: {}", a.input, PPTX_TARGET_UNAVAILABLE),
        ));
    }
    if !std::path::Path::new(&a.input).is_file() {
        return Err(Refusal::new(
            RefusalKind::InputNotFound,
            format!("input not found: {}", a.input),
        ));
    }
    
    let id = sniff::identify(&a.input).map_err(|e| Refusal::unreadable(hint, e))?;
    stageclock::mark("identify");
    let (ik, sniff_note) = match id.kind(hint) {
        Some(k) => {
            let note = match id.disagreement(hint, &in_ext) {
                Some(d) => format!("  [{d}]"),
                None => String::new(),
            };
            (k, note)
        }
        None => {
            // Recognised and not carried is not the same sentence as not
            // recognised. The bytes say what the file is; only the reader is
            // missing, and the refusal says which half is missing.
            if let Some(name) = id.unreadable() {
                return Err(Refusal::new(
                    RefusalKind::RecognisedNotCarried {
                        format: name.to_string(),
                        name_ext: in_ext.clone(),
                    },
                    format!(
                        "{}: this build recognised this file as {} by its first bytes, and has no reader for it, so nothing was written.",
                        a.input, name
                    ),
                ));
            }
            if hint == "unknown" {
                return Err(Refusal::new(
                    RefusalKind::Unidentified { name_ext: in_ext.clone() },
                    format!(
                        "could not identify this file: the first bytes are {} and the name .{} is not a format this build knows. Nothing was written.",
                        id.hex(),
                        in_ext
                    ),
                ));
            }
            (
                hint,
                format!("  [content not recognised; going by the .{in_ext} name]"),
            )
        }
    };

    let enhancer = enhance::for_mode(a.mode);
    let ectx = enhance::Ctx {
        source_kind: ik,
        lang: &a.lang,
    };

    let job_scratch = util::Scratch::beside(&util::temp_dir()).map_err(Refusal::write_failed)?;
    let ocr_opts = ocr::OcrOpts {
        engine: a.engine,
        lang: a.lang.clone(),
        psm: a.psm,
        digits: a.digits,
        dpi: a.dpi,
        prep: a.prep,
        tables: a.tables,
        verbose: a.verbose,
        scratch: Some(job_scratch.path().to_string_lossy().to_string()),
        tool_timeout: a.tool_timeout,
    };

    let mut doc_warnings: Vec<sigha_formats::warn::Warning> = Vec::new();
    let mut typed_out: Option<Done> = None;
    let mut text_note: Option<RepairNote> = None;
    let result = (|| -> Result<String, Refusal> {
        match (ik, ok) {
        
        ("image", "image") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            let (written, notes) = imgconv::convert_read(&a.input, &out, a.quality, a.max_dim).map_err(|e| {
                if e.starts_with(&a.input) {
                    Refusal::unreadable("image", e)
                } else {
                    Refusal::write_failed(e)
                }
            })?;
            
            doc_warnings.extend(notes);
            let done = done_image(&a.input, &out, &written);
            typed_out = Some(done.clone());
            Ok(done.line())
        }
        ("image", "txt") | ("image", "md") | ("image", "html") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            let r = ocr::ocr_image_file(&a.input, &ocr_opts)
                .map_err(|e| Refusal::tool_or(e, RefusalKind::Unreadable { kind: "image".into() }))?;
            let r = ocr::OcrOut {
                text: enhancer.clean_text(&r.text, &ectx)?,
                ..r
            };
            let body = match out_ext.as_str() {
                "md" => {
                    let mut s = r.text.clone();
                    for t in &r.tables {
                        s.push_str("\n\n");
                        s.push_str(&ocr::table_to_markdown(t));
                    }
                    s
                }
                "html" => render_text::to_html(&text_to_doc(&r.text)),
                _ => r.text.clone(),
            };
            
            if r.text.trim().is_empty() && r.tables.is_empty() {
                return Err(Refusal::new(
                    RefusalKind::NoTextFound,
                    format!(
                        "{}: no text found in the image; nothing was written. If the text is \
                         in another language, name it with --lang",
                        a.input
                    ),
                ));
            }
            write_text(&out, &body).map_err(Refusal::write_failed)?;
            stageclock::mark("write");
            let flags = write_flags(&out, &r.flagged)?;
            Ok(format!("{} -> {}  [{}{}]", a.input, out, ocr_note(a.engine, &r), flags))
        }
        
        ("audio", "audio") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            audio_out::convert(&a.input, &out, &in_ext, &out_ext, "audio", a.start, a.duration)
        }
        
        ("video", "audio") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            audio_out::convert(&a.input, &out, &in_ext, &out_ext, "video", a.start, a.duration)
        }
        
        ("image", "gif") => {
            let out = names.resolve(&a.input, &a.target, "gif")?;
            let (written, notes) = imgconv::convert_read(&a.input, &out, a.quality, a.max_dim).map_err(|e| {
                if e.starts_with(&a.input) {
                    Refusal::unreadable("image", e)
                } else {
                    Refusal::write_failed(e)
                }
            })?;
            doc_warnings.extend(notes);
            let done = done_image(&a.input, &out, &written);
            typed_out = Some(done.clone());
            Ok(done.line())
        }
        
        ("video", "gif") => {
            let out = names.resolve(&a.input, &a.target, "gif")?;
            let line = video::to_gif(
                &a.input,
                &out,
                a.fps,
                a.width.unwrap_or(480),
                a.start,
                a.duration,
            )?;
            Ok(format!("{} -> {}  [{}]", a.input, out, line))
        }
        ("video", "dir") => {
            let scratch = util::Scratch::beside(&a.target).map_err(Refusal::write_failed)?;
            let scratch_dir = scratch.path().to_string_lossy().to_string();
            let (made, notes) = video_frames(a, &in_ext, &out_ext, &scratch_dir, a.frames, "png")?;
            let files = move_to_free_names(&made, &a.target)?;
            let mut line = format!("{} -> {}/frame-*.png  [{} frames]", a.input, a.target, files.len());
            for note in &notes {
                line.push_str(&format!("  [{}]", note));
            }
            Ok(line)
        }
        ("pdf", "dir") => {
            let prefix = util::stem_of(&a.input);
            let scratch = util::Scratch::beside(&a.target).map_err(Refusal::write_failed)?;
            let scratch_dir = scratch.path().to_string_lossy().to_string();
            let made = pdf_read::render_pages(&a.input, &scratch_dir, &prefix, "png", a.dpi)?;
            let paths: Vec<String> = made.iter().map(|o| o.file.clone()).collect();
            let files = move_to_free_names(&paths, &a.target)?;
            
            let mut line = format!("{} -> {}/{}-page-*.png  [{} page(s)]", a.input, a.target, prefix, files.len());
            for o in made.iter().filter(|o| o.note.is_some()) {
                line.push_str(&format!("  [page {}: {}]", o.page, o.note.as_deref().unwrap_or("")));
            }
            
            for o in &made {
                for why in &o.pictures {
                    doc_warnings.push(sigha_formats::warn::Warning::PictureDropped {
                        page: o.page as u32,
                        why: why.clone(),
                    });
                }
                for why in &o.text {
                    doc_warnings.push(sigha_formats::warn::Warning::TextDropped {
                        page: o.page as u32,
                        why: why.clone(),
                    });
                }
            }
            Ok(line)
        }
        ("video", "image") => {
            let fmt = if out_ext == "jpg" || out_ext == "jpeg" {
                "jpg"
            } else if out_ext == "tiff" || out_ext == "tif" {
                "tiff"
            } else {
                "png"
            };
            
            if !std::path::Path::new(&a.target).is_dir() && !out_ext.is_empty() {
                let parent = std::path::Path::new(&a.target)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ".".to_string());
                
                let scratch = util::Scratch::beside(&parent).map_err(Refusal::write_failed)?;
                let scratch_dir = scratch.path().to_string_lossy().to_string();
                let (files, notes) = video_frames(a, &in_ext, &out_ext, &scratch_dir, 1, fmt)?;
                let made = files
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("no frame came out of {}", a.input))?;
                let out = names.resolve(&a.input, &a.target, &out_ext)?;
                std::fs::rename(&made, &out)
                    .map_err(|e| Refusal::write_failed(format!("could not move the frame to {}: {e}", out)))?;
                let mut line = format!("{} -> {}  [1 frame at {:.3}s]", a.input, out, video::frame_times(1, a.start.unwrap_or(0.0), 0.0)[0]);
                for note in &notes {
                    line.push_str(&format!("  [{}]", note));
                }
                return Ok(line);
            }
            let dir = a.target.clone();
            let scratch = util::Scratch::beside(&dir).map_err(Refusal::write_failed)?;
            let scratch_dir = scratch.path().to_string_lossy().to_string();
            let (made, notes) = video_frames(a, &in_ext, &out_ext, &scratch_dir, a.frames, fmt)?;
            let files = move_to_free_names(&made, &dir)?;
            let mut line = format!(
                "{} -> {}/frame-*.{}  [{} frames]",
                a.input,
                dir,
                fmt,
                files.len()
            );
            for note in &notes {
                line.push_str(&format!("  [{}]", note));
            }
            Ok(line)
        }
        
        ("mesh", "mesh") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            // 3MF is a package of OPC parts, so its codec lives with the other
            // container formats and not in the mesh module.
            let (mesh, report) = if in_ext == "3mf" {
                let bytes = std::fs::read(&a.input)
                    .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                sigha_formats::threemf::read(&bytes)
                    .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?
            } else {
                crate::scene::mesh::read_path(std::path::Path::new(&a.input))
                    .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?
            };
            let written: crate::scene::mesh::Written = if out_ext == "3mf" {
                sigha_formats::threemf::write(&mesh)
                    .map_err(|e| Refusal::write_failed(format!("{}: {}", out, e)))?
            } else {
                match out_ext.as_str() {
                    "stl" => crate::scene::mesh::stl::write_binary(&mesh),
                    "obj" => crate::scene::mesh::obj::write(&mesh),
                    "ply" => crate::scene::mesh::ply::write_binary(&mesh),
                    "glb" => crate::scene::mesh::gltf::write_glb(&mesh),
                    "gltf" => crate::scene::mesh::gltf::write_gltf_embedded(&mesh),
                    other => {
                        return Err(Refusal::write_failed(format!(
                            "{}: this build writes stl, obj, ply, gltf, glb and 3mf, and nothing for .{}",
                            out, other
                        )))
                    }
                }
                .map_err(|e| Refusal::write_failed(format!("{}: {}", out, e)))?
            };
            util::write_new(&out, &written.bytes).map_err(Refusal::write_failed)?;
            let mut line = format!("{} -> {}", a.input, out);
            for n in report.warnings() {
                line.push_str(&format!("  [{}]", n.text));
            }
            for n in written.report.warnings() {
                line.push_str(&format!("  [{}]", n.text));
            }
            
            let mut dropped: Vec<&str> = Vec::new();
            for (kind, what) in [
                (crate::scene::mesh::loss::Kind::Materials, "materials"),
                (crate::scene::mesh::loss::Kind::TextureCoordinates, "texture coordinates"),
                (crate::scene::mesh::loss::Kind::VertexAttributes, "vertex attributes"),
            ] {
                if report.losses.iter().any(|l| l.kind == kind) && !dropped.contains(&what) {
                    dropped.push(what);
                }
            }
            if !dropped.is_empty() {
                line.push_str(&format!("  [geometry only, {} not carried over]", dropped.join(", ")));
            }
            // A convention the file did not state is an assumption the target
            // forced, and it is printed every time rather than only when it is
            // unusual: for a 3D file, units and up axis are the difference
            // between a model that is the right size and one that is not. It
            // comes from the preview's panel, not from a second copy of the
            // sentence, and it never shares a line with a loss.
            let panel = crate::mesh_report::panel(&mesh, &report, Some(&written.report), &in_ext, &out_ext);
            for a in panel.assumptions.iter().chain(panel.losses.iter()) {
                line.push_str(&format!("  [{}]", a));
            }
            
            let all = crate::scene::mesh::loss::rows(&in_ext, &out_ext);
            let announced: Vec<&str> = all.iter().filter(|(_, r)| !r.is_silent()).map(|(_, r)| r.short).collect();
            let mut unsaid: Vec<&str> = Vec::new();
            for (side, r) in &all {
                if *side == crate::scene::mesh::loss::Side::Model {
                    continue;
                }
                if r.is_silent() && !announced.contains(&r.short) && !unsaid.contains(&r.short) {
                    unsaid.push(r.short);
                }
            }
            if !unsaid.is_empty() {
                line.push_str(&format!("  [also not carried: {}]", unsaid.join(", ")));
            }

            if out_ext == "stl" {
                let said: Vec<&str> = ["stl.f32", "stl.vertex_normals_averaged"]
                    .iter()
                    .filter_map(|code| written.report.notes.iter().find(|n| n.code == *code))
                    .map(|n| n.text.as_str())
                    .collect();
                if !said.is_empty() {
                    line.push_str(&format!("  [{}]", said.join("; ")));
                }
            }
            Ok(line)
        }
        ("video", "video") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            let parent = std::path::Path::new(&out)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| ".".to_string());
            let scratch = util::Scratch::beside(&parent).map_err(Refusal::write_failed)?;
            let leaf = std::path::Path::new(&out)
                .file_name()
                .map(|n| n.to_owned())
                .unwrap_or_else(|| std::ffi::OsString::from("out"));
            let made = scratch.path().join(leaf);
            let made_s = made.to_string_lossy().into_owned();
            let did = video::transcode(
                &a.input,
                &made_s,
                a.start,
                a.duration,
                a.tool_timeout,
                Some(Box::new(|p: f32| {
                    crate::progress::set(0.05 + 0.95 * p, crate::progress::Stage::Encoding);
                })),
            )
            .map_err(|e| Refusal::tool_or(ffmpeg_note(e, &in_ext, &out_ext), RefusalKind::Failed))?;
            std::fs::rename(&made, &out).map_err(|e| {
                Refusal::write_failed(format!(
                    "the conversion finished but {} could not be moved to {}: {e}. Nothing was written at {}.",
                    made_s, out, out
                ))
            })?;
            crate::progress::set(1.0, crate::progress::Stage::Encoding);
            Ok(match did {
                video::Did::Ours(made) => {
                    // The output's size and rate, and where the rate came from,
                    // are what a person has to know to judge the result. The
                    // rate is worked out, so the line says it was worked out
                    // rather than stating it as if the source had said it.
                    let mut line = format!(
                        "{} -> {}  [{}x{}, {} fps",
                        a.input, out, made.width, made.height, made.fps
                    );
                    line.push_str(match made.fps_basis {
                        video::FpsBasis::TwoFrames => {
                            ", taken from the gap between the first two frames of the source"
                        }
                        video::FpsBasis::Assumed => ", assumed: the source states no frame timing",
                    });
                    if made.cut_short_ms > 0 {
                        // Asked for a window the clip cannot fill: say how much
                        // is missing instead of handing back a shorter file as
                        // if it were what was asked for.
                        line.push_str(&format!(
                            "; the clip ends {:.3}s before the window asked for, so the cut stops there",
                            f64::from(made.cut_short_ms) / 1000.0
                        ));
                    }
                    line.push(']');
                    line
                }
                // A run the external tool did is not a run this build did, and
                // the report is the only place a person can see the difference,
                // so it says which path ran and the reason our path stepped
                // aside rather than a generic line both runs would share.
                video::Did::Tool { why } => format!(
                    "{} -> {}  [{TOOL_RAN}: {why}]",
                    a.input, out
                ),
            })
        }
        
        ("pdf", "image") => {
            let dir = if std::path::Path::new(&a.target).is_dir() || out_ext.is_empty() {
                a.target.clone()
            } else {
                std::path::Path::new(&a.target)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ".".to_string())
            };
            let fmt = if out_ext == "jpg" || out_ext == "jpeg" {
                "jpg"
            } else if out_ext == "tiff" || out_ext == "tif" {
                "tiff"
            } else {
                "png"
            };
            let prefix = if out_ext.is_empty() {
                util::stem_of(&a.input)
            } else {
                util::stem_of(&a.target)
            };
            
            let named = !out_ext.is_empty() && !std::path::Path::new(&a.target).is_dir();
            let scratch = util::Scratch::beside(&dir).map_err(Refusal::write_failed)?;
            let render_dir = scratch.path().to_string_lossy().to_string();
            let made = pdf_read::render_pages(&a.input, &render_dir, &prefix, fmt, a.dpi)
                .map_err(|e| Refusal::unreadable("pdf", e))?;
            stageclock::mark("render");
            let real: Vec<String> = made.iter().map(|o| o.file.clone()).filter(|f| !f.is_empty()).collect();
            let notes: String = made
                .iter()
                .filter(|o| o.note.is_some())
                .map(|o| format!("  [page {}: {}]", o.page, o.note.as_deref().unwrap_or("")))
                .collect();
            
            for o in &made {
                for why in &o.pictures {
                    doc_warnings.push(sigha_formats::warn::Warning::PictureDropped {
                        page: o.page as u32,
                        why: why.clone(),
                    });
                }
                for why in &o.text {
                    doc_warnings.push(sigha_formats::warn::Warning::TextDropped {
                        page: o.page as u32,
                        why: why.clone(),
                    });
                }
            }
            if named {
                if real.len() == 1 {
                    
                    let out = names.resolve(&a.input, &a.target, &out_ext)?;
                    std::fs::rename(&real[0], &out)
                        .map_err(|e| Refusal::write_failed(format!("could not move the page to {}: {e}", out)))?;
                    stageclock::mark("write");
                    return Ok(format!("{} -> {}  [1 page]{notes}", a.input, out));
                }
                let mut moved = 0usize;
                for f in &real {
                    let name = std::path::Path::new(f).file_name().map(|n| n.to_owned()).unwrap_or_default();
                    let dest = names.reserve(&std::path::Path::new(&dir).join(name).to_string_lossy())?;
                    std::fs::rename(f, &dest)
                        .map_err(|e| Refusal::write_failed(format!("could not move the page to {}: {e}", dest)))?;
                    moved += 1;
                }
                stageclock::mark("write");
                return Ok(format!("{} -> {}/{}*.{}  [{} page(s)]{notes}", a.input, dir, prefix, fmt, moved));
            }
            let moved = move_to_free_names(&real, &dir)?;
            stageclock::mark("write");
            Ok(format!(
                "{} -> {}/{}*.{}  [{} page(s)]{notes}",
                a.input,
                dir,
                prefix,
                fmt,
                moved.len()
            ))
        }
        ("pdf", "txt") | ("pdf", "md") | ("pdf", "html") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            let total = pdf_read::page_count(&a.input).map_err(|e| Refusal::unreadable("pdf", e))?;
            let (from, to) = match a.pages {
                Some((f, l)) => (f.max(1), l.min(total.max(1)).max(1)),
                None => (1, total.max(1)),
            };
            
            let (pages, report) = pdf_read::page_texts(&a.input);
            stageclock::mark("parse");
            let xref_rebuilt = report.rebuilt;
            // How much of the text the reader could not read, carried out of the
            // read so the report can say it. Said as a count and not as a
            // verdict: nothing here decides how much loss is too much, so a page
            // whose text is a fraction of what was drawn is still read from the
            // layer and still says how much of it is missing.
            let text_loss = (report.dropped, report.total);
            doc_warnings.extend(report.warnings);
            
            if xref_rebuilt && allow_repair {
                return Err(Refusal::unreadable(
                    "pdf",
                    format!(
                        "{}: the cross-reference could not be read; the objects can only be found by scanning the file",
                        a.input
                    ),
                ));
            }
            let forced = a.force_ocr;
            let mut text = String::new();
            let mut notes: Vec<String> = Vec::new();
            if xref_rebuilt {
                
                notes.push(
                    "the cross-reference could not be read; the objects were found by scanning the file"
                        .to_string(),
                );
            }
            if text_loss.0 > 0 {
                notes.push(format!(
                    "{} of {} characters in the text layer could not be read",
                    text_loss.0, text_loss.1
                ));
            }
            
            for (page, cause) in pdf_read::failed_pages(&pages) {
                notes.push(format!("page {page}: {}", pdf_read::cause_note(cause)));
            }
            let mut layer_pages = 0usize;
            let mut ocr_pages = 0usize;
            // Pages the reader called a scan and OCR could not take, and the
            // reason the first run gave. They are named in the output rather
            // than refused: a document is not refused over the pages that need
            // OCR when the rest of it reads.
            let mut needs_ocr: Vec<usize> = Vec::new();
            let mut ocr_reason: Option<String> = None;
            let mut ocr_flags: Vec<ocr::FlaggedWord> = Vec::new();

            // A page with any text of its own keeps it. `Absent` used to mean
            // two different things - no text at all, and text shorter than
            // PAGE_MIN_CHARS - and a title page with three words was read as a
            // scan and sent to OCR, which is how a document whose every page
            // reads came to be refused over its cover. The threshold still means
            // "probably a scan" and is still reported, but it no longer decides
            // that the page's text is thrown away.
            let use_layer = |t: &str| match forced {
                Some(true) => false,
                Some(false) => true,
                None => {
                    !t.trim().is_empty()
                        && !matches!(
                            pdf_read::layer_verdict(t, &a.lang),
                            pdf_read::LayerVerdict::Garbage
                        )
                }
            };

            let mut p = from;
            while p <= to {
                let t = pdf_read::page_text(&pages, p - 1);
                if use_layer(&t) {
                    if t.trim().is_empty() {
                        notes.push(format!("page {p} has no text layer and OCR was not allowed"));
                    } else {
                        text.push_str(t.trim_end());
                        text.push('\n');
                        layer_pages += 1;
                        
                        let bad = pdf_read::unreadable_chars(&t);
                        if bad > 0 {
                            notes.push(format!(
                                "page {p}: the text layer has {bad} character(s) that are not readable text; kept as it is"
                            ));
                        }
                        let thin = t.chars().filter(|c| !c.is_whitespace()).count();
                        if thin < pdf_read::PAGE_MIN_CHARS {
                            notes.push(format!(
                                "page {p}: the text layer has only {thin} character(s), so this page may be a scan; its text is kept as it is"
                            ));
                        }
                        if let pdf_read::LayerVerdict::WrongScript { wanted } =
                            pdf_read::layer_verdict(&t, &a.lang)
                        {
                            notes.push(format!(
                                "page {p}: the text layer has no {wanted} text; kept as it is, and the page was not read as an image"
                            ));
                        }
                    }
                    p += 1;
                    continue;
                }
                
                let mut run: Vec<(usize, pdf_read::LayerVerdict)> =
                    vec![(p, pdf_read::layer_verdict(&t, &a.lang))];
                let mut q = p;
                while q < to {
                    let next = q + 1;
                    let t2 = pdf_read::page_text(&pages, next - 1);
                    if use_layer(&t2) {
                        break;
                    }
                    run.push((next, pdf_read::layer_verdict(&t2, &a.lang)));
                    q = next;
                }
                let first = run[0].0;
                let last = run[run.len() - 1].0;
                let r = match ocr::ocr_pdf_file(&a.input, &ocr_opts, Some(first), Some(last)) {
                    Ok(r) => r,
                    Err(e) => {
                        // The `?` that used to be here turned a page that needs
                        // OCR into a refusal of the whole document, and the
                        // sentence it printed was about the OCR model rather
                        // than about the page. The pages are recorded and the
                        // run is skipped; what the document gets instead is
                        // decided after the loop, in words about the document.
                        for (page, _) in &run {
                            needs_ocr.push(*page);
                        }
                        ocr_reason.get_or_insert(e);
                        p = last + 1;
                        continue;
                    }
                };
                // Pages the engine was pointed at are not pages it read.
                // Counting the first as the second is how "ocr 1 page(s),
                // confidence 0%" came to be printed for a page nothing was
                // read from; the page is named below instead.
                ocr_pages += r.pages_read;
                let read_something = !r.text.trim().is_empty();
                
                let line_base = text.lines().count();
                for mut f in r.flagged.iter().cloned() {
                    f.line += line_base;
                    ocr_flags.push(f);
                }
                if read_something {
                    text.push_str(r.text.trim_end());
                    text.push('\n');
                }
                if out_ext == "md" {
                    for t in &r.tables {
                        text.push_str("\n\n");
                        text.push_str(&ocr::table_to_markdown(t));
                    }
                }
                for (pg, v) in &run {
                    if let pdf_read::LayerVerdict::Garbage = v {
                        notes.push(format!(
                            "page {pg}: the text layer is not readable text; read it as an image instead"
                        ));
                    }
                    if !read_something {
                        notes.push(format!("page {pg} read nothing from either route"));
                    }
                }
                p = last + 1;
            }

            if !needs_ocr.is_empty() {
                // The reader's own cap, said before anything about OCR: the
                // text is in the file and this build stopped short of it, so
                // "every page needs OCR" would send the person after a scan
                // that does not exist.
                if pdf_read::nesting_stopped(&pages) {
                    return Err(Refusal::tool_or(
                        format!(
                            "{}: the text is nested deeper than this reader follows ({} nested forms), so no page's text could be read",
                            a.input,
                            sigha_formats::pdf_text::MAX_FORM_DEPTH
                        ),
                        RefusalKind::Unreadable { kind: "pdf".into() },
                    ));
                }
                let why = ocr_reason.unwrap_or_default();
                if layer_pages == 0 {
                    // Nothing read, so there is nothing to convert and an
                    // honest refusal is the answer: it says the whole document
                    // needs OCR and names the reason, instead of blaming one
                    // page for a document that has no text layer anywhere.
                    return Err(Refusal::tool_or(
                        format!(
                            "{}: every page needs OCR - no page of it carries text that can be read - and {why}",
                            a.input
                        ),
                        RefusalKind::Unreadable { kind: "pdf".into() },
                    ));
                }
                notes.push(format!(
                    "{} need OCR and were not converted: {why}",
                    pdf_read::pages_list(&needs_ocr)
                ));
            }
            let note = if ocr_pages > 0 && layer_pages > 0 {
                format!(
                    "text layer {layer_pages} page(s), {}",
                    ocr_pages_note(ocr_pages)
                )
            } else if ocr_pages > 0 {
                ocr_pages_note(ocr_pages)
            } else {
                format!("text layer {layer_pages} page(s)")
            };
            let note = if notes.is_empty() {
                note
            } else {
                format!("{}; {}", note, notes.join("; "))
            };
            
            let text = text.trim_end().to_string();
            let body = match out_ext.as_str() {
                "md" => render_text::to_md(&text_to_doc(&text)),
                "html" => render_text::to_html(&text_to_doc(&text)),
                _ => text.clone(),
            };
            if body.trim().is_empty() {
                return Err(Refusal::new(
                    RefusalKind::NoTextFound,
                    format!(
                        "{}: no text found on pages {from}-{to}, from the text layer; the pages were not read as images",
                        a.input
                    ),
                ));
            }
            write_text(&out, &body).map_err(Refusal::write_failed)?;
            stageclock::mark("write");
            let flags = write_flags(&out, &ocr_flags)?;
            Ok(format!("{} -> {}  [{}{}]", a.input, out, note, flags))
        }
        
        // A table is the only thing on a PDF page this target can carry, so the
        // tables are what is read: the reader refuses rather than guess when the
        // rules do not close, and that refusal is the answer here too, because a
        // workbook of cells placed by a guess is worse than no workbook.
        ("pdf", "xlsx") => {
            // The reader's own sentence is the refusal: it names which page had
            // no text layer, or that the rules did not close. The kind is the
            // general one and not `Unreadable` on purpose, because the repair
            // path exists for files that did not parse, and a file whose grid
            // did not close parsed perfectly well.
            let tables = pdf_tables::read(&a.input)
                .map_err(|e| Refusal::new(RefusalKind::Failed, format!("{}: {e}", a.input)))?;
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            let mut doc = Doc::new();
            let mut cells = 0usize;
            let notes: Vec<String> = tables.warnings.clone();
            for t in tables.tables {
                cells += t.rows().iter().map(|r| r.len()).sum::<usize>();
                let mut block = t.block;
                if let Block::Table { name, .. } = &mut block {
                    // The sheet a table becomes is named for the table, so a
                    // workbook of three tables has three tabs a reader can
                    // recognise rather than Sheet1 to Sheet3.
                    *name = Some(t.name);
                }
                doc.blocks.push(block);
            }
            let bytes = xlsx_write::write(&doc).map_err(Refusal::write_failed)?;
            util::ensure_parent(&out).map_err(Refusal::write_failed)?;
            util::write_new(&out, &bytes).map_err(Refusal::write_failed)?;
            let mut note = format!("{} table(s), {cells} cells", doc.blocks.len());
            if !notes.is_empty() {
                note.push_str(&format!("; {}", notes.join("; ")));
            }
            Ok(format!("{} -> {}  [{note}]", a.input, out))
        }
        ("docx", "pdf") | ("docx", "md") | ("docx", "html") | ("docx", "txt") | ("odt", "pdf")
        | ("docx", "odt") | ("odt", "odt") | ("epub", "odt") | ("rtf", "odt") | ("xlsx", "odt")
        | ("docx", "epub") | ("odt", "epub") | ("epub", "epub") | ("rtf", "epub") | ("xlsx", "epub")
        | ("pptx", "epub") | ("md", "epub") | ("html", "epub") | ("txt", "epub") | ("csv", "epub")
        | ("tsv", "epub") | ("pdf", "epub")
        | ("pptx", "odt") | ("md", "odt") | ("html", "odt") | ("txt", "odt") | ("csv", "odt")
        | ("tsv", "odt") | ("pdf", "odt")
        | ("odt", "md") | ("odt", "html") | ("odt", "txt") | ("epub", "pdf") | ("epub", "md")
        | ("epub", "html") | ("epub", "txt") | ("rtf", "pdf") | ("rtf", "md") | ("rtf", "html")
        | ("rtf", "txt") | ("xlsx", "pdf")
        | ("pptx", "pdf") | ("pptx", "md") | ("pptx", "html") | ("pptx", "txt")
        | ("xlsx", "md") | ("xlsx", "html") | ("xlsx", "txt") | ("md", "pdf") | ("md", "docx")
        | ("md", "md") | ("md", "html") | ("md", "txt") | ("html", "pdf") | ("html", "docx")
        | ("html", "md") | ("html", "html") | ("html", "txt") | ("txt", "pdf") | ("txt", "docx")
        | ("txt", "md") | ("txt", "html") | ("txt", "txt") | ("csv", "pdf")
        | ("csv", "md") | ("csv", "html") | ("csv", "txt") | ("tsv", "pdf")
        | ("tsv", "md") | ("tsv", "html") | ("tsv", "txt") | ("pdf", "pdf") | ("pdf", "docx")
        | ("csv", "xlsx") | ("tsv", "xlsx") | ("xlsx", "xlsx")
        | ("docx", "rtf") | ("odt", "rtf") | ("epub", "rtf") | ("rtf", "rtf")
        | ("xlsx", "rtf") | ("pptx", "rtf") | ("md", "rtf") | ("html", "rtf")
        | ("txt", "rtf") | ("csv", "rtf") | ("tsv", "rtf") | ("pdf", "rtf")
        | ("docx", "pptx") | ("odt", "pptx") | ("epub", "pptx") | ("rtf", "pptx")
        | ("xlsx", "pptx") | ("pptx", "pptx") | ("md", "pptx") | ("html", "pptx")
        | ("txt", "pptx") | ("csv", "pptx") | ("tsv", "pptx") | ("pdf", "pptx") => {
            
            let mut warnings: Vec<String> = Vec::new();
            let mut doc = match ik {
                "docx" | "odt" | "epub" | "rtf" => {
                    let bytes = std::fs::read(&a.input)
                        .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                    let parsed = sigha_formats::read_doc(&bytes)
                        .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                    doc_warnings = parsed
                        .warnings
                        .iter()
                        .filter_map(|w| sigha_formats::warn::Warning::parse(w))
                        .collect();
                    warnings = parsed.warnings;
                    parsed.doc
                }
                "xlsx" => {
                    let read = xlsx_read::read(&a.input)
                        .map_err(|e| Refusal::unreadable("xlsx", e))?;
                    warnings.extend(read.notes);
                    read.doc
                }
                "pptx" => {
                    let bytes = std::fs::read(&a.input)
                        .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                    let parsed = sigha_formats::read_doc(&bytes)
                        .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                    doc_warnings = parsed
                        .warnings
                        .iter()
                        .filter_map(|w| sigha_formats::warn::Warning::parse(w))
                        .collect();
                    warnings = parsed.warnings;
                    parsed.doc
                }
                "md" => md_read::parse(&read_text_input(a, "md", &mut text_note)?),
                "html" => {
                    let text = read_text_input(a, "html", &mut text_note)?;
                    sigha_formats::html::parse_doc(text.as_bytes(), sigha_formats::html::Limits::DEFAULT)
                        .map_err(|e| Refusal::unreadable("html", e.to_string()))?
                }
                "csv" | "tsv" => {
                    let text = read_text_input(a, ik, &mut text_note)?;
                    csv_read::read_text(&text, csv_read::delimiter_for(ik))
                }
                
                "pdf" => {
                    
                    let text = pdf_read::extract_text_best(&a.input)
                        .map_err(|e| Refusal::unreadable("pdf", e))?;
                    let n = text.chars().filter(|c| !c.is_whitespace()).count();
                    let bad = text
                        .chars()
                        .filter(|c| {
                            let u = *c as u32;
                            u == 0xFFFD || (0xE000..=0xF8FF).contains(&u)
                        })
                        .count();
                    if n == 0 || bad * 20 > n {
                        return Err(Refusal::new(
                            RefusalKind::NoTextFound,
                            format!("{}: no text layer to read, and the page was not read as an image", a.input),
                        ));
                    }
                    text_to_doc(&text)
                }
                _ => plain_text_to_doc(&read_text_input(a, "txt", &mut text_note)?),
            };
            stageclock::mark("parse");
            if doc.blocks.is_empty() {
                return Err(Refusal::new(
                    RefusalKind::EmptyDocument,
                    format!("{}: nothing to convert (empty document)", a.input),
                ));
            }
            doc.dedupe_headings();
            enhancer.improve(&mut doc, &ectx)?;
            stageclock::mark("prepare");
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            let writer = DocWriter::from_kind(&out_ext).ok_or_else(|| {
                Refusal::write_failed(format!("{}: no document writer for .{}", a.input, out_ext))
            })?;
            match writer {
                DocWriter::Pdf => {
                    let report = pdf_write::render(&doc, &out).map_err(Refusal::write_failed)?;
                    
                    if !report.pictures_replaced.is_empty() {
                        let w = sigha_formats::warn::Warning::PictureReplaced {
                            pictures: report.pictures_replaced,
                        };
                        doc_warnings.push(w);
                    }
                    // A format that names faces comes out in faces this program
                    // carries, not in the ones it names, because the file does
                    // not carry them and this program picks a face by script
                    // rather than by name. Said, so a person comparing the two
                    // documents knows why the letters look different; a plain
                    // text source names no face and has nothing to say here.
                    if !report.faces.is_empty() && names_faces(ik) {
                        doc_warnings.push(sigha_formats::warn::Warning::FaceSubstituted {
                            face: report.faces.join(", "),
                        });
                    }
                }
                DocWriter::Docx => docx_write::write(&doc, &out).map_err(Refusal::write_failed)?,
                DocWriter::Odt => odt_write::write(&doc, &out).map_err(Refusal::write_failed)?,
                DocWriter::Epub => {
                    
                    let modified = std::fs::metadata(&a.input).and_then(|m| m.modified()).ok();
                    epub_write::write_modified(&doc, &out, modified).map_err(Refusal::write_failed)?
                }
                DocWriter::Rtf => rtf_write::write(&doc, &out).map_err(Refusal::write_failed)?,
                DocWriter::Pptx => pptx_write::write(&doc, &out).map_err(Refusal::write_failed)?,
                DocWriter::Xlsx => {
                    let bytes = xlsx_write::write(&doc).map_err(Refusal::write_failed)?;
                    util::ensure_parent(&out).map_err(Refusal::write_failed)?;
                    util::write_new(&out, &bytes).map_err(Refusal::write_failed)?;
                }
                DocWriter::Md => {
                    // A markdown table cell holds one line, so a cell whose
                    // paragraphs the reader kept apart is written with a visible
                    // separator between them. Said once for the document, with
                    // the count and where the first one is: a sheet with three
                    // hundred of them would otherwise be three hundred lines of
                    // warning.
                    note_flattened_cells(&doc, &mut doc_warnings);
                    write_text(&out, &render_text::to_md(&doc)).map_err(Refusal::write_failed)?
                }
                DocWriter::Html => {
                    write_text(&out, &render_text::to_html(&doc)).map_err(Refusal::write_failed)?
                }
                DocWriter::Txt => {
                    note_flattened_cells(&doc, &mut doc_warnings);
                    write_text(&out, &render_text::to_txt(&doc)).map_err(Refusal::write_failed)?
                }
            }
            stageclock::mark("write");
            let mut note = format!("{} blocks", doc.blocks.len());
            if let Some(clause) = merged_ranges_clause(&doc, &out_ext, writer.merge_policy()) {
                note.push_str(&format!("; {clause}"));
            }
            if !warnings.is_empty() {
                
                note.push_str(&format!("; {}", warnings.join("; ")));
            }
            Ok(format!("{} -> {}  [{}]", a.input, out, note))
        }
        (i, o) => Err(Refusal::new(
            RefusalKind::NotImplemented {
                from_ext: in_ext.clone(),
                from_kind: i.to_string(),
                to_ext: out_ext.clone(),
            },
            format!(
                "not implemented: .{} -> .{} ({} -> {}). Both formats are known, this pair has no \
                 converter yet; nothing was written. `sigha --matrix` prints the support matrix that says what works.",
                in_ext, out_ext, i, o
            ),
        )),
        }
    })();
    
    let mut result = match result {
        Ok(m) if sniff_note.is_empty() => Ok(m),
        Ok(m) => Ok(format!("{m}{sniff_note}")),
        Err(e) if sniff_note.is_empty() => Err(e),
        Err(e) => Err(e.with_suffix(&sniff_note)),
    };
    
    if let (Ok(line), Some(taken)) = (&mut result, util::numbered_fallback()) {
        line.push_str(&format!(" [{} was taken, so a new name was used]", taken));
    }

    if allow_repair
        && let Err(first) = &result {
            
            let read_failed = match &first.kind {
                RefusalKind::Unreadable { .. } => true,
                RefusalKind::NotImplemented { from_kind, .. } => from_kind == "zip",
                // A file this build recognised and does not carry is not a
                // damaged file, so repairing it would be work done to a file
                // that is exactly what it says it is. Named here rather than
                // left to the wildcard, because the wildcard would answer the
                // same way for the wrong reason.
                RefusalKind::RecognisedNotCarried { .. } => false,
                _ => false,
            };
            if !read_failed {
                return Err(first.clone());
            }
            
            let dest = {
                let t = std::path::Path::new(&a.target);
                let d = match t.extension() {
                    Some(_) => t.parent().map(|p| p.to_path_buf()),
                    None => Some(t.to_path_buf()),
                }
                .unwrap_or_default();
                if d.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { d }
            };
            match repair::attempt(ik, std::path::Path::new(&a.input), &dest) {
                Ok(rep) => {
                let mut retry = a.clone();
                retry.input = rep.path.to_string_lossy().to_string();
                
                let held = util::hold_last_claim();
                let outcome = convert_once(&retry, false);
                if let Some(name) = held {
                    util::release_name(&name);
                }
                return match outcome {
                    Ok(mut o) => {
                        
                        o.line = o.line.replace(&rep.path.display().to_string(), &a.input);
                        // The copy did its job: the conversion read it and wrote
                        // the output. One input leaves one file, so the copy
                        // goes. It is kept only when the conversion failed,
                        // which is the branch below.
                        let _ = std::fs::remove_file(&rep.path);
                        let note = RepairNote {
                            sentence: rep.sentence,
                            what: rep.what,
                            copy: String::new(),
                        };
                        o.repaired = Some(note);
                        Ok(o)
                    }
                    Err(second) => {
                        // The repair worked, so the copy it built stays on the
                        // disk: it is the only thing this run produced, and it
                        // is the file the person handed over, readable. What
                        // they need first is why the conversion stopped, which
                        // is not why the file was repaired; the repair comes
                        // after that, as its own sentence, naming the copy.
                        let cause = second
                            .text
                            .replace(&rep.path.display().to_string(), &a.input);
                        // The first line names the file a person handed over,
                        // whatever stopped the conversion. A cause about the
                        // machine rather than the file (a missing OCR engine,
                        // say) arrives without the name, and a person who
                        // handed over one file still has to see which one this
                        // is about.
                        let cause = if cause.starts_with(&format!("{}: ", a.input)) {
                            cause
                        } else {
                            format!("{}: {}", a.input, cause)
                        };
                        Err(Refusal::new(
                            RefusalKind::RepairFailed {
                                what: rep.what,
                                inner: Box::new(second.kind.clone()),
                                copy: rep.path.display().to_string(),
                            },
                            format!(
                                "{}\nthe file itself was repaired ({}), and the repaired copy is saved at {}. Nothing was written to {}.",
                                cause,
                                rep.sentence,
                                rep.path.display(),
                                a.target
                            ),
                        ))
                    }
                };
                }
                Err(repair::Miss::NotWritten { what, folder, reason }) => {
                    // Nothing was converted, and the folder is why. The refusal
                    // the conversion already gave is the reason the file needed
                    // repairing, so it stays in the sentence as exactly that and
                    // never as the reason the run stopped. A person told their
                    // file is unreadable when the folder refused the copy stops
                    // looking for a folder and deletes a file that has already
                    // been repaired, which is this tool causing a wrong belief
                    // rather than failing to explain one.
                    let mut cause = first
                        .text
                        .strip_prefix(&format!("{}: ", a.input))
                        .unwrap_or(&first.text)
                        .trim_end_matches('.')
                        .to_string();
                    // The cause arrives as the second half of a sentence the
                    // conversion built ("<input>: the cross-reference ..."), and
                    // here it starts a sentence of its own.
                    if let Some(c) = cause.chars().next() {
                        let up = c.to_uppercase().to_string();
                        cause.replace_range(0..c.len_utf8(), &up);
                    }
                    return Err(Refusal::new(
                        RefusalKind::RepairNotWritten { what, folder: folder.display().to_string() },
                        format!(
                            "{}: nothing was converted. The repaired copy could not be written into {} ({}). {}, so the file needs repairing before it can be converted; the repair itself worked, and running the same file into a folder you can write to will convert it.",
                            a.input,
                            folder.display(),
                            reason,
                            cause
                        ),
                    ));
                }
                Err(repair::Miss::NotNeeded) => {}
            }
            
            if matches!(&first.kind, RefusalKind::NotImplemented { from_kind, .. } if from_kind == "zip")
                && matches!(in_ext.as_str(), "docx" | "xlsx" | "pptx")
            {
                return Err(Refusal::unreadable(
                    &in_ext,
                    format!(
                        "{}: this .{} file is damaged (its archive is cut off or broken) and could not be repaired. Nothing was written.",
                        a.input, in_ext
                    ),
                ));
            }
        }
    crate::prof::report();
    result.map(|line| Outcome { line, typed: typed_out, repaired: text_note, warnings: doc_warnings })
}

/// Whether a source format names the faces its text is set in. A format that
/// does has a face to lose when the PDF writer sets the text in its own; plain
/// text has none, and a note about a substituted face there would be noise
/// about nothing.
fn names_faces(kind: &str) -> bool {
    matches!(
        kind,
        "docx" | "odt" | "rtf" | "epub" | "pdf" | "pptx" | "xlsx" | "html"
    )
}

fn move_to_free_names(files: &[String], dir: &str) -> Result<Vec<String>, Refusal> {
    let names = util::Names::process();
    let mut out = Vec::new();
    for f in files.iter().filter(|f| !f.is_empty()) {
        let name = std::path::Path::new(f).file_name().map(|n| n.to_owned()).unwrap_or_default();
        let dest = names.reserve(&std::path::Path::new(dir).join(name).to_string_lossy())?;
        std::fs::rename(f, &dest)
            .map_err(|e| Refusal::write_failed(format!("could not move {} to {}: {e}", f, dest)))?;
        out.push(dest);
    }
    Ok(out)
}

pub fn build_stamp() -> String {
    format!("{}+{}", env!("SIGHA_GIT_SHA"), env!("SIGHA_GIT_DIRTY"))
}

#[cfg(test)]
mod text_roundtrip_tests;

#[cfg(test)]
mod xlsx_roundtrip_tests;

#[cfg(test)]
mod pdf_render_loss_tests;

// `#[cfg(test)]` like every module around it. Without it the module is compiled
// into the library on every build, its three `#[test]` functions are not, and the
// two helpers they share - `squeezed_doc` and `render_text` - have no caller: the
// warnings gate counted 2 against a pin of 0, and both were these. The tests did
// run in a test build; what was missing was the attribute that says this file is
// a test file.
#[cfg(test)]
mod pdf_table_tests;

#[cfg(test)]
mod docx_break_tests;

#[cfg(test)]
mod docx_heading_tests;

#[cfg(test)]
mod rtf_table_tests;

#[cfg(test)]
mod typed_tests;

// The clipboard reply these cases drive is the X11 one, so the module is only
// there where that reply is: on macOS the import below names a module that was
// configured out, and `--all-targets` is part of the gate on every platform.
#[cfg(all(test, target_os = "linux"))]
#[cfg(test)]
mod version_tests {
    #[test]
    fn the_version_is_never_empty_and_is_one_of_the_two_shapes() {
        let v: &str = super::VERSION;
        assert!(!v.is_empty(), "a build must report a version");
        let parts: Vec<&str> = v.split('.').collect();
        let semver = parts.len() == 3
            && parts.iter().all(|p| !p.is_empty() && p.chars().next().unwrap().is_ascii_digit());
        let dev = v.starts_with(env!("CARGO_PKG_VERSION")) && v.contains("-dev.");
        assert!(semver || dev, "unexpected version shape: {v}");
        // every build that does not set the variable is a plain build, and a plain build
        // reports the manifest's version: this is the fallback path, checked by not setting it
        if option_env!("SIGHA_VERSION").is_none() {
            assert_eq!(v, env!("CARGO_PKG_VERSION"), "a plain build reports the manifest version");
        }
    }
}
