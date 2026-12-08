






pub mod audio_out;


pub mod codecs;
pub mod core;
pub mod formats;
pub mod bmp_read;
pub mod bmp_write;
pub mod ccitt;
pub mod cli;
pub mod docx_edit;
pub mod xlsx_edit;
pub mod doctor;
pub mod enhance;
pub mod gif_write;
pub mod docx_write;
pub mod lang;
pub mod linebreak;
pub mod imgconv;
pub mod jpeg_read;
pub mod font_layout;
pub mod font_parse;
pub mod font_source;
pub mod mark_anchors;
pub mod font_subset;
pub mod jpeg_write;
pub mod jbig2;
pub mod csv_read;
pub mod md_read;
pub mod meta;
pub mod model;
pub mod ocr;
pub mod qari;
pub mod pdf_raster;
pub mod zlib;
pub mod pdf_page_images;
mod pdf_access;
pub mod pdf_read;
pub mod pdf_tables;
pub mod pdf_text;
pub mod pdf_write;
pub mod pix;
pub mod png_read;
pub mod png_write;
pub mod pptx_read;
pub mod prof;
pub mod progress;
pub mod render_text;
pub mod resample;
pub mod refusal;
pub mod repair;
pub use crate::core::script;
pub mod sniff;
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
pub mod draw_expand;
pub mod gfx_backend;

pub mod raw_handle;
pub mod gfx_cpu;
pub mod gfx_vk;
#[cfg(target_os = "linux")]
pub mod x11_shm;
pub mod video;
pub mod video_out;
pub mod wui;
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

pub const VERSION: &str = "0.1.0";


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
    pub tessdata: Option<String>,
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
            engine: ocr::OcrEngine::Tesseract,
            psm: 3,
            digits: DigitMode::Keep,
            dpi: 300,
            prep: true,
            tables: false,
            tessdata: None,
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
    match ext {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" | "gif" | "heic" | "heif"
        | "avif" | "svg" | "ico" | "tga" | "ppm" | "pgm" | "dds" | "qoi" => "image",
        "docx" => "docx",
        "odt" => "odt",
        "epub" => "epub",
        "xlsx" => "xlsx",
        "pptx" => "pptx",
        "pdf" => "pdf",
        "md" | "markdown" | "mdown" | "mkd" => "md",
        "rtf" => "rtf",
        "ods" | "odp" | "doc" | "xls" | "ppt" => "office",
        "stl" | "obj" | "gltf" | "glb" => "mesh",
        "csv" => "csv",
        "tsv" => "tsv",
        "html" | "htm" => "html",
        "txt" | "text" => "txt",
        "mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v" | "mpg" | "mpeg" | "wmv" | "flv" | "ts"
        | "m2ts" | "3gp" | "3g2" | "ogv" | "vob" | "mxf" | "dv" | "rm" | "swf" | "wtv" | "usm" => "video",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" | "aiff" | "aif" | "ac3"
        | "eac3" | "amr" | "au" | "caf" | "mka" | "mp2" | "voc" | "wv" | "tta" | "ape" | "dsf"
        | "dff" | "dts" | "spx" | "m4b" => "audio",
        _ => "unknown",
    }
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


fn canon_ext(e: &str) -> &str {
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
    let src = canon_ext(src_ext);
    
    
    
    if ik == "image" && !imgconv::reads_ext(src_ext) {
        return Vec::new();
    }
    TARGET_EXTS
        .iter()
        .copied()
        .filter(|t| *t != src)
        .filter(|t| !routes(ik, t).is_empty() || !routes(ik, output_kind(t)).is_empty())
        .collect()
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


pub const OUTPUT_KINDS: &[&str] = &[
    "pdf", "docx", "odt", "epub", "rtf", "pptx", "md", "html", "txt", "xlsx", "png", "jpg", "tiff", "gif", "audio", "video",
    "stl", "obj", "gltf", "glb",
];





#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    
    pub label: &'static str,
    
    pub detail: &'static str,
}







pub fn routes(ik: &str, ok: &str) -> Vec<Route> {
    
    
    if ok == "pptx" {
        return Vec::new();
    }
    let r = |label, detail| Route { label, detail };
    let doc = || r("document", "read it and write it out");
    
    
    let doc_outs: &[(&str, &[&str])] = &[
        ("docx", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("odt", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("epub", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("rtf", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("xlsx", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf", "pptx"]),
        ("pptx", &["pdf", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("md", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("html", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("txt", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf", "pptx"]),
        ("csv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf", "pptx"]),
        ("tsv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf", "pptx"]),
    ];
    match (ik, ok) {
        
        ("pdf", "txt") | ("pdf", "md") | ("pdf", "html") => vec![
            r("text layer", "embedded text, exact characters"),
            r("OCR", "render each page and read the pixels"),
        ],
        ("mesh", "stl") | ("mesh", "obj") | ("mesh", "gltf") | ("mesh", "glb") => vec![r(
            "3D mesh",
            "read the triangles and write them out; materials and textures are dropped",
        )],
        ("pdf", "png") | ("pdf", "jpg") => {
            vec![r("render pages", "our own renderer at the chosen dpi")]
        }
        ("pdf", "docx") | ("pdf", "odt") | ("pdf", "epub") | ("pdf", "rtf") | ("pdf", "pptx") | ("pdf", "pdf") => vec![doc()],
        ("image", "txt") | ("image", "md") | ("image", "html") => {
            vec![r("OCR", "read the pixels with tesseract")]
        }
        ("image", "png") | ("image", "jpg") | ("image", "webp") | ("image", "bmp")
        | ("image", "tiff") => {
            vec![r("re-encode", "decode and encode at the chosen quality")]
        }
        ("image", "gif") => vec![r("re-encode", "decode and encode, our own palette and LZW")],
        
        
        
        (i, o) if doc_outs.iter().any(|(k, outs)| *k == i && outs.contains(&o)) => vec![doc()],
        ("video", "audio") | ("video", "wav") | ("video", "flac") => vec![r(
            "audio track",
            "the container's audio track: AAC-LC decoded, a PCM or FLAC track copied \
             sample for sample; targets are wav and flac",
        )],
        ("audio", "audio") | ("audio", "wav") | ("audio", "flac") => vec![r(
            "pure Rust",
            "decoded and written in-tree; targets are wav and flac, other audio targets need an encoder this build does not have",
        )],
        
        
        ("video", "mp4") => vec![r("transcode", "through the external ffmpeg")],
        ("video", "gif") => vec![r(
            "animation",
            "palette gif decoded, scaled, quantised and written in-tree; 3.7x slower than ffmpeg on this path",
        )],
        ("video", "video") => vec![r("transcode", "through the external ffmpeg")],
        ("video", "png") | ("video", "jpg") | ("video", "tiff") => {
            vec![r(
                "one frame",
                "our own MPEG-4 Part 2 and H.264 decoders; H.264 is a subset - 16x16 partitions, one reference frame, one GOP - and anything outside it is refused by name",
            )]
        }
        _ => Vec::new(),
    }
}



#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    
    Works,
    
    
    Transitional,
    
    
    
    NativeThenFfmpeg,
    
    NotImplemented,
    
    
    NativeOnly,
    
    InputNotReadable,
}

impl Cell {
    
    
    
    
    
    
    
    pub fn label(self) -> &'static str {
        match self {
            Cell::Works => "works",
            Cell::Transitional => "works via ffmpeg (transitional)",
            Cell::NativeOnly => "works, our own decoder; other codecs refused by name",
            Cell::NativeThenFfmpeg => {
                "works, our own decoder; ffmpeg for other codecs (transitional)"
            }
            Cell::NotImplemented => "not implemented",
            Cell::InputNotReadable => "input not readable",
        }
    }

    
    
    pub fn from_label(word: &str) -> Option<Cell> {
        let word = word.trim();
        match word {
            "works" => Some(Cell::Works),
            "works via ffmpeg (transitional)" => Some(Cell::Transitional),
            "works, our own decoder; other codecs refused by name" => Some(Cell::NativeOnly),
            "works, our own decoder; ffmpeg for other codecs (transitional)" => {
                Some(Cell::NativeThenFfmpeg)
            }
            "not implemented" => Some(Cell::NotImplemented),
            "input not readable" => Some(Cell::InputNotReadable),
            _ => None,
        }
    }
}






pub fn matrix() -> Vec<(&'static str, Vec<(&'static str, Cell)>)> {
    let works: &[(&str, &[&str])] = &[
        ("image", &["png", "jpg", "tiff", "gif", "txt", "md", "html"]),
        ("pdf", &["txt", "md", "html", "docx", "pdf", "png", "jpg", "odt", "epub", "rtf"]),
        ("docx", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("odt", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("epub", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("rtf", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("xlsx", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
        ("pptx", &["pdf", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("md", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("html", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("txt", &["pdf", "docx", "md", "html", "txt", "odt", "epub", "rtf"]),
        ("csv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
        ("tsv", &["pdf", "md", "html", "txt", "xlsx", "odt", "epub", "rtf"]),
        
        
        ("mesh", &["stl", "obj", "gltf", "glb"]),
        
        
        ("audio", &["audio"]),
        
        
        ("video", &["audio"]),
    ];
    
    
    let transitional: &[(&str, &[&str])] = &[
        
        ("video", &["video"]),
    ];
    
    
    
    let native_only: &[(&str, &[&str])] = &[("video", &["png", "jpg", "tiff", "gif"])];
    
    
    
    
    let native_then_ffmpeg: &[(&str, &[&str])] = &[];
    let mut rows = Vec::new();
    for ik in [
        "image", "pdf", "docx", "odt", "epub", "rtf", "xlsx", "pptx", "md", "html", "txt",
        "csv", "tsv", "mesh", "office", "audio", "video",
    ] {
        let cells = OUTPUT_KINDS
            .iter()
            .map(|ok| {
                let cell = if ik == "office" {
                    Cell::InputNotReadable
                } else if works.iter().any(|(k, outs)| *k == ik && outs.contains(ok)) {
                    Cell::Works
                } else if native_only.iter().any(|(k, outs)| *k == ik && outs.contains(ok)) {
                    Cell::NativeOnly
                } else if native_then_ffmpeg.iter().any(|(k, outs)| *k == ik && outs.contains(ok)) {
                    Cell::NativeThenFfmpeg
                } else if transitional.iter().any(|(k, outs)| *k == ik && outs.contains(ok)) {
                    Cell::Transitional
                } else {
                    Cell::NotImplemented
                };
                (*ok, cell)
            })
            .collect();
        rows.push((ik, cells));
    }
    rows
}


pub fn matrix_markdown() -> String {
    let mut out = String::from("| input \\ output |");
    for ok in OUTPUT_KINDS {
        out.push_str(&format!(" {ok} |"));
    }
    out.push('\n');
    out.push_str("|---|");
    for _ in OUTPUT_KINDS {
        out.push_str("---|");
    }
    out.push('\n');
    for (ik, cells) in matrix() {
        out.push_str(&format!("| **{ik}** |"));
        for (_, cell) in cells {
            out.push_str(&format!(" {} |", cell.label()));
        }
        out.push('\n');
    }
    out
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










fn plain_text_to_doc(text: &str) -> Doc {
    let mut doc = Doc::new();
    for line in text.lines() {
        doc.push_para(line.trim());
    }
    doc
}

fn write_text(path: &str, s: &str) -> Res<()> {
    util::ensure_parent(path)?;
    util::write_atomic(path, s.as_bytes())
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
    
    pub copy: String,
}



#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub line: String,
    pub repaired: Option<RepairNote>,
    
    
    
    pub warnings: Vec<crate::formats::warn::Warning>,
}





pub fn convert(a: &Args) -> Res<String> {
    convert_detailed(a).map_err(|r| r.text).map(|o| match &o.repaired {
        
        Some(r) if r.copy == a.input => format!("{}  [{}]", o.line, r.sentence),
        Some(r) => format!("{}  [{}; repaired copy is {}]", o.line, r.sentence, r.copy),
        None => o.line,
    })
}







fn ocr_pages_note(engine: ocr::OcrEngine, pages: usize, conf_sum: f32) -> String {
    match engine {
        ocr::OcrEngine::Tesseract => format!(
            "ocr {pages} page(s), confidence {:.0}%",
            if pages == 0 { 0.0 } else { conf_sum / pages as f32 }
        ),
        ocr::OcrEngine::Qari => format!("qari ocr {pages} page(s)"),
    }
}





fn note_engine_version(
    engine: ocr::OcrEngine,
    warnings: &mut Vec<crate::formats::warn::Warning>,
) -> String {
    match ocr::digits_warning(engine, ocr::engine_version()) {
        Some(w) => {
            let clause = format!("; {}", w.text());
            warnings.push(w);
            clause
        }
        None => String::new(),
    }
}

fn ocr_note(engine: ocr::OcrEngine, r: &ocr::OcrOut) -> String {
    let base = match engine {
        ocr::OcrEngine::Tesseract => format!("ocr {} page(s), confidence {:.0}%", r.pages, r.mean_conf),
        ocr::OcrEngine::Qari if r.text.trim().is_empty() => "qari returned no text".to_string(),
        ocr::OcrEngine::Qari => format!("qari ocr {} page(s)", r.pages),
    };
    match r.reread.note() {
        s if s.is_empty() => base,
        s => format!("{base}; {s}"),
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
    let (ik, sniff_note) = match id.kind(hint) {
        Some(k) => {
            let note = match id.disagreement(hint, &in_ext) {
                Some(d) => format!("  [{d}]"),
                None => String::new(),
            };
            (k, note)
        }
        None => {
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
        tessdata: a.tessdata.clone(),
        verbose: a.verbose,
        scratch: Some(job_scratch.path().to_string_lossy().to_string()),
        tool_timeout: a.tool_timeout,
    };

    
    
    let mut doc_warnings: Vec<crate::formats::warn::Warning> = Vec::new();
    let mut text_note: Option<RepairNote> = None;
    let result = (|| -> Result<String, Refusal> {
        match (ik, ok) {
        
        ("image", "image") => {
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            
            let (dims, cut) = imgconv::convert_read(&a.input, &out, a.quality, a.max_dim).map_err(|e| {
                if e.starts_with(&a.input) {
                    Refusal::unreadable("image", e)
                } else {
                    Refusal::write_failed(e)
                }
            })?;
            
            
            if cut {
                let w = crate::formats::warn::Warning::ImageIncomplete;
                let line = format!("{} -> {}  [{}; {}]", a.input, out, dims, w.text());
                doc_warnings.push(w);
                return Ok(line);
            }
            Ok(format!("{} -> {}  [{}]", a.input, out, dims))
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
            let flags = write_flags(&out, &r.flagged)?;
            let digits = note_engine_version(a.engine, &mut doc_warnings);
            Ok(format!("{} -> {}  [{}{}{}]", a.input, out, ocr_note(a.engine, &r), flags, digits))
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
            let (dims, cut) = imgconv::convert_read(&a.input, &out, a.quality, a.max_dim).map_err(|e| {
                if e.starts_with(&a.input) {
                    Refusal::unreadable("image", e)
                } else {
                    Refusal::write_failed(e)
                }
            })?;
            if cut {
                let w = crate::formats::warn::Warning::ImageIncomplete;
                let line = format!("{} -> {}  [{}; {}]", a.input, out, dims, w.text());
                doc_warnings.push(w);
                return Ok(line);
            }
            Ok(format!("{} -> {}  [{}]", a.input, out, dims))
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
            let (made, notes) = video_frames(&a, &in_ext, &out_ext, &scratch_dir, a.frames, "png")?;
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
                    doc_warnings.push(crate::formats::warn::Warning::PictureDropped {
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
                let (files, notes) = video_frames(&a, &in_ext, &out_ext, &scratch_dir, 1, fmt)?;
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
            let (made, notes) = video_frames(&a, &in_ext, &out_ext, &scratch_dir, a.frames, fmt)?;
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
            let (mesh, report) = crate::core::mesh::read_path(std::path::Path::new(&a.input))
                .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
            let written = match out_ext.as_str() {
                "stl" => crate::core::mesh::stl::write_binary(&mesh),
                "obj" => crate::core::mesh::obj::write(&mesh),
                "glb" => crate::core::mesh::gltf::write_glb(&mesh),
                _ => crate::core::mesh::gltf::write_gltf_embedded(&mesh),
            }
            .map_err(|e| Refusal::write_failed(format!("{}: {}", out, e)))?;
            util::write_atomic(&out, &written.bytes).map_err(Refusal::write_failed)?;
            let mut line = format!("{} -> {}", a.input, out);
            for n in report.warnings() {
                line.push_str(&format!("  [{}]", n.text));
            }
            for n in written.report.warnings() {
                line.push_str(&format!("  [{}]", n.text));
            }
            
            
            let (from, to) = (report.convention, written.report.convention);
            if from.units != to.units || from.up_axis != to.up_axis {
                line.push_str(&format!(
                    "  [nothing rescaled or reoriented: {} -> {}]",
                    from.statement(),
                    to.statement()
                ));
            }
            let mut dropped: Vec<&str> = Vec::new();
            for (code, what) in [
                ("obj.mtllib", "materials"),
                ("obj.usemtl", "materials"),
                ("obj.vt", "texture coordinates"),
                ("gltf.attributes", "vertex attributes"),
            ] {
                if report.has(code) && !dropped.contains(&what) {
                    dropped.push(what);
                }
            }
            if !dropped.is_empty() {
                line.push_str(&format!("  [geometry only, {} not carried over]", dropped.join(", ")));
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
            video::transcode(&a.input, &made_s, a.start, a.duration, a.tool_timeout)
                .map_err(|e| Refusal::tool_or(ffmpeg_note(e, &in_ext, &out_ext), RefusalKind::Failed))?;
            std::fs::rename(&made, &out).map_err(|e| {
                Refusal::write_failed(format!(
                    "the conversion finished but {} could not be moved to {}: {e}. Nothing was written at {}.",
                    made_s, out, out
                ))
            })?;
            Ok(format!("{} -> {}", a.input, out))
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
            let real: Vec<String> = made.iter().map(|o| o.file.clone()).filter(|f| !f.is_empty()).collect();
            let notes: String = made
                .iter()
                .filter(|o| o.note.is_some())
                .map(|o| format!("  [page {}: {}]", o.page, o.note.as_deref().unwrap_or("")))
                .collect();
            
            
            for o in &made {
                for why in &o.pictures {
                    doc_warnings.push(crate::formats::warn::Warning::PictureDropped {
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
                return Ok(format!("{} -> {}/{}*.{}  [{} page(s)]{notes}", a.input, dir, prefix, fmt, moved));
            }
            let moved = move_to_free_names(&real, &dir)?;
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
            
            
            
            
            
            
            let (pages, xref_rebuilt) = pdf_read::page_texts(&a.input);
            
            
            
            
            
            
            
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
            
            
            for (page, cause) in pdf_read::failed_pages(&pages) {
                notes.push(format!("page {page}: {}", pdf_read::cause_note(cause)));
            }
            let mut layer_pages = 0usize;
            let mut ocr_pages = 0usize;
            let mut conf_sum = 0.0f32;
            let mut ocr_flags: Vec<ocr::FlaggedWord> = Vec::new();
            let mut reread_total = ocr::Reread::default();

            
            
            
            let use_layer = |t: &str| match forced {
                Some(true) => false,
                Some(false) => true,
                None => !matches!(
                    pdf_read::layer_verdict(t, &a.lang),
                    pdf_read::LayerVerdict::Absent | pdf_read::LayerVerdict::Garbage
                ),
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
                        if let pdf_read::LayerVerdict::WrongScript { wanted } =
                            pdf_read::layer_verdict(&t, &a.lang)
                        {
                            notes.push(format!(
                                "page {p}: the text layer has no {wanted} text; kept as it is - pass --ocr to read that page as an image instead"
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
                let r = ocr::ocr_pdf_file(&a.input, &ocr_opts, Some(first), Some(last))
                    .map_err(|e| Refusal::tool_or(e, RefusalKind::Unreadable { kind: "pdf".into() }))?;
                ocr_pages += r.pages;
                conf_sum += r.mean_conf * r.pages as f32;
                reread_total.tried += r.reread.tried;
                reread_total.accepted += r.reread.accepted;
                reread_total.capped |= r.reread.capped;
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

            let note = if ocr_pages > 0 && layer_pages > 0 {
                format!(
                    "text layer {layer_pages} page(s), {}",
                    ocr_pages_note(a.engine, ocr_pages, conf_sum)
                )
            } else if ocr_pages > 0 {
                ocr_pages_note(a.engine, ocr_pages, conf_sum)
            } else {
                format!("text layer {layer_pages} page(s)")
            };
            let note = if notes.is_empty() {
                note
            } else {
                format!("{}; {}", note, notes.join("; "))
            };
            
            
            let note = match reread_total.note() {
                s if s.is_empty() => note,
                s => format!("{note}; {s}"),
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
                        "{}: no text found on pages {from}-{to}, from the text layer or by OCR. If it is a scan, run with --ocr",
                        a.input
                    ),
                ));
            }
            write_text(&out, &body).map_err(Refusal::write_failed)?;
            let flags = write_flags(&out, &ocr_flags)?;
            let digits = note_engine_version(a.engine, &mut doc_warnings);
            Ok(format!("{} -> {}  [{}{}{}]", a.input, out, note, flags, digits))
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
                    let parsed = crate::formats::read_doc(&bytes)
                        .map_err(|e| Refusal::unreadable(ik, format!("{}: {}", a.input, e)))?;
                    doc_warnings = parsed
                        .warnings
                        .iter()
                        .filter_map(|w| crate::formats::warn::Warning::parse(w))
                        .collect();
                    warnings = parsed.warnings;
                    parsed.doc
                }
                "xlsx" => xlsx_read::read(&a.input).map_err(|e| Refusal::unreadable("xlsx", e))?,
                "pptx" => {
                    let (doc, notes) =
                        pptx_read::read_noted(&a.input).map_err(|e| Refusal::unreadable("pptx", e))?;
                    warnings = notes;
                    doc
                }
                "md" => md_read::parse(&read_text_input(a, "md", &mut text_note)?),
                "html" => {
                    let text = read_text_input(a, "html", &mut text_note)?;
                    crate::formats::html::parse_doc(text.as_bytes(), crate::formats::html::Limits::DEFAULT)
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
                            format!("{}: no text layer to read. If it is a scan, run with --ocr", a.input),
                        ));
                    }
                    text_to_doc(&text)
                }
                _ => plain_text_to_doc(&read_text_input(a, "txt", &mut text_note)?),
            };
            if doc.blocks.is_empty() {
                return Err(Refusal::new(
                    RefusalKind::EmptyDocument,
                    format!("{}: nothing to convert (empty document)", a.input),
                ));
            }
            doc.dedupe_headings();
            enhancer.improve(&mut doc, &ectx)?;
            let out = names.resolve(&a.input, &a.target, &out_ext)?;
            
            
            
            let writer = DocWriter::from_kind(&out_ext).ok_or_else(|| {
                Refusal::write_failed(format!("{}: no document writer for .{}", a.input, out_ext))
            })?;
            match writer {
                DocWriter::Pdf => {
                    let report = pdf_write::render(&doc, &out).map_err(Refusal::write_failed)?;
                    
                    
                    
                    
                    if !report.pictures_replaced.is_empty() {
                        let w = crate::formats::warn::Warning::PictureReplaced {
                            pictures: report.pictures_replaced,
                        };
                        warnings.push(w.text());
                        doc_warnings.push(w);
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
                    util::write_atomic(&out, &bytes).map_err(Refusal::write_failed)?;
                }
                DocWriter::Md => {
                    write_text(&out, &render_text::to_md(&doc)).map_err(Refusal::write_failed)?
                }
                DocWriter::Html => {
                    write_text(&out, &render_text::to_html(&doc)).map_err(Refusal::write_failed)?
                }
                DocWriter::Txt => {
                    write_text(&out, &render_text::to_txt(&doc)).map_err(Refusal::write_failed)?
                }
            }
            let mut note = format!("{} blocks", doc.blocks.len());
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

    
    
    if allow_repair {
        if let Err(first) = &result {
            
            
            
            
            
            
            
            let read_failed = match &first.kind {
                RefusalKind::Unreadable { .. } => true,
                RefusalKind::NotImplemented { from_kind, .. } => from_kind == "zip",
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
            if let Some(rep) = repair::attempt(ik, std::path::Path::new(&a.input), &dest) {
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
                        let note = RepairNote {
                            sentence: rep.sentence,
                            what: rep.what,
                            copy: rep.path.display().to_string(),
                        };
                        o.repaired = Some(note);
                        Ok(o)
                    }
                    Err(second) => {
                        
                        
                        let _ = std::fs::remove_file(&rep.path);
                        Err(Refusal::new(
                        RefusalKind::RepairFailed {
                            what: rep.what,
                            inner: Box::new(second.kind.clone()),
                        },
                        format!(
                            "{}\nrepair was tried ({}), and the repaired copy still fails: {}",
                            first.text, rep.sentence, second.text
                        ),
                    ))
                    }
                };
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
    }
    crate::prof::report();
    result.map(|line| Outcome { line, repaired: text_note, warnings: doc_warnings })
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
