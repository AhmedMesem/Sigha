//! The largest value each numeric guard in the tree was asked to decide, over
//! one run of the readers.
//!
//! This is a measurement instrument, not a limit. It refuses nothing, it changes
//! no decision, and it is off until `enable` is called: with it off every site
//! pays one relaxed load of a `bool` and nothing else, and with it on every site
//! pays one `fetch_max`.
//!
//! The question it answers is the one a constant cannot answer on its own: a
//! guard is written as a number, and the number is only right if it sits near
//! the largest value the format can put in front of it. A run of the corpus with
//! the instrument on prints, for every guard, the largest value it saw, and that
//! is the number a limit can be measured against instead of chosen against.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// One name per guard, in the order of [`GUARDS`]. The names are the site and
/// the constant, because a number on its own does not say what it bounds.
pub const PDF_MAX_OBJECTS_ENTRIES: usize = 0;
pub const PDF_MAX_OBJECTS_FOUND: usize = 1;
pub const PDF_ARRAY_ITEMS: usize = 2;
pub const PDF_DEPTH: usize = 3;
pub const PDF_STREAM_DECODED: usize = 4;
pub const PDF_STREAM_ASCII85: usize = 5;
pub const RASTER_RENDER_BYTES: usize = 6;
pub const PIXELS_RENDER_BUDGET: usize = 7;
pub const PDF_FORM_DEPTH: usize = 8;
pub const JBIG2_REFINE_AREA: usize = 9;
pub const JBIG2_HUFF_COUNTS: usize = 10;
pub const JBIG2_TABLE_LINES: usize = 11;
pub const FONT_COMPONENT_DEPTH: usize = 12;
pub const PDF_READ_DECODED_PIXELS: usize = 13;
pub const PDF_READ_CANVAS_PIXELS: usize = 14;
pub const PDF_READ_IMAGE_SIDE: usize = 15;
pub const FONT_SOURCE_DEPTH: usize = 16;
pub const FONT_SOURCE_FILE_BYTES: usize = 17;
pub const FONT_SOURCE_BUDGET: usize = 18;
pub const MP4_TRUN_SAMPLES: usize = 19;
pub const PIXELS_MAX: usize = 20;
pub const PDF_READ_PAGE_CHARS: usize = 21;
pub const PDF_READ_SAMPLE_SCALE: usize = 22;
pub const PDF_READ_UNREADABLE_CHAR: usize = 23;
pub const UIICON_CONTRAST: usize = 24;
pub const UIICON_SRGB_FORWARD: usize = 25;
pub const UIICON_SRGB_INVERSE: usize = 26;
pub const MPEGTS_PES_HEAD: usize = 27;
pub const MPEGTS_PES_DTS: usize = 28;
pub const MPEGTS_DURATION_RATE: usize = 29;
pub const UTIL_HUMAN_SIZE: usize = 30;
pub const UTIL_PID: usize = 31;
pub const BITWRITER_BITS: usize = 32;

/// The guard each index above names.
pub const GUARDS: [&str; 33] = [
    "pdf.rs:470 MAX_OBJECTS, the object map",
    "pdf.rs:890 MAX_OBJECTS, the objects a scan found",
    "pdf.rs:1141 1_000_000 items in one array",
    "pdf.rs:1113 MAX_DEPTH, the parser",
    "pdf.rs:1274 MAX_STREAM, a decoded stream",
    "pdf.rs:1494 MAX_STREAM, ascii_85",
    "pdf_raster.rs:2216 MAX_RENDER_BYTES",
    "pixels.rs:48 MAX_RENDER_BYTES, rgb_fits_render_budget",
    "pdf_raster.rs:2779 MAX_FORM_DEPTH",
    "jbig2.rs:524 1 << 26, a refined region",
    "jbig2.rs:857 65536 / 262144, huffman counts",
    "jbig2.rs:1263 4096 lines in a custom table",
    "font.rs:635 MAX_COMPONENT_DEPTH",
    "pdf_read.rs:264 MAX_DECODED_PIXELS",
    "pdf_read.rs:331 MAX_CANVAS_PIXELS",
    "pdf_read.rs:559 u32::MAX as i64, an image side",
    "font_source.rs:473 MAX_DEPTH, the font walk",
    "font_source.rs:492 MAX_BYTES, one font file",
    "font_source.rs:464 MAX_FILES / MAX_TOTAL_BYTES",
    "mp4.rs:597 5_000_000 samples in a fragment",
    "pixels.rs:118 MAX_PIXELS",
    "pdf_read.rs:952 PAGE_MIN_CHARS",
    "pdf_read.rs:680 v * 255 / max, one sample",
    "pdf_read.rs:817 an unreadable character",
    "uiicon.rs:421 MARK_MIN_CONTRAST",
    "uiicon.rs:359 0.040_45, srgb_linear",
    "uiicon.rs:368 0.003_130_8, linear_srgb",
    "mpegts.rs:696 the PES head",
    "mpegts.rs:720 hdr_len >= 10",
    "mpegts.rs:799 rate > 0, a duration",
    "util.rs:576 human_size",
    "util.rs:937 i32::MAX as u32, a pid",
    "media/util.rs:143 bits <= 32 || bits <= 64",
];

static MAX: [AtomicU64; GUARDS.len()] = [const { AtomicU64::new(0) }; GUARDS.len()];

static ON: AtomicBool = AtomicBool::new(false);

/// Turn the instrument on or off. Off is the default and the shipped state.
pub fn enable(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Record one value a guard was asked to decide. The largest one wins.
#[inline]
pub fn note(guard: usize, value: u64) {
    if ON.load(Ordering::Relaxed) && guard < GUARDS.len() {
        MAX[guard].fetch_max(value, Ordering::Relaxed);
    }
}

/// Every guard with the largest value it saw, in the order of [`GUARDS`].
pub fn report() -> Vec<(&'static str, u64)> {
    GUARDS
        .iter()
        .enumerate()
        .map(|(i, name)| (*name, MAX[i].load(Ordering::Relaxed)))
        .collect()
}

/// The report as one line per guard: the name, a tab, the largest value.
pub fn report_text() -> String {
    report()
        .into_iter()
        .map(|(name, max)| format!("{name}\t{max}\n"))
        .collect()
}

/// One site's decision, at the site.
///
/// ```ignore
/// _ => { law!(catchall); Ok(None) }
/// ```
///
/// ```ignore
/// law!(halfmb, "the write is loop-carried and comes after the call");
/// st.mvd_abs[0][i] = dx.unsigned_abs();
/// ```
#[macro_export]
macro_rules! law {
    (catchall) => {
        const _: () = ();
    };
    (lzw) => {
        const _: () = ();
    };
    (halfmb, $why:literal) => {
        const _: () = ();
    };
    (kinds, $what:literal) => {
        const _: () = ();
    };
    // A limit site: the class is the declaration's own word, so a site's class
    // cannot live in a file beside it. `unclassified` is a word too - it says
    // nobody has read this one yet, which is a fact and not an absence.
    // `not-a-limit` is one of the classes the list always allowed, and a hyphen is
    // not an identifier: the word needs arms of its own so a site can say it where
    // the site is, spelled the way the vocabulary spells it.
    (limits, not-a-limit) => {
        const _: () = ();
    };
    (limits, not-a-limit, $why:literal) => {
        const _: () = ();
    };
    (limits, $class:ident) => {
        const _: () = ();
    };
    (limits, $class:ident, $why:literal) => {
        const _: () = ();
    };
}
