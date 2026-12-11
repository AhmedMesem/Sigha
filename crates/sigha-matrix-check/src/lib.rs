//! Does the support matrix tell the truth?
//!
//! The matrix (`src/matrix.rs`) says, for every input format and target, whether
//! this build converts it, refuses it because there is no reader, or refuses it
//! because there is no decoder. That claim is a fact about the code, and facts
//! about code drift. This crate walks the matrix and asks the route itself, with
//! a small sample file for each input format, and reports where the two differ.
//!
//! What it does not prove: that a real file of each format converts end to end.
//! A sample here only has to be identified as its format, so a decoder can be
//! reached. Proving the conversion itself needs a frozen real file per format,
//! the way the inflate corpus pins its own bytes.
//!
//! The route is `audio_out::convert`, not a parallel copy of it: it is the code
//! the window and the command line run.

use std::path::{Path, PathBuf};

use fileconv::matrix::{cell, State, Why};
use fileconv::refusal::RefusalKind;

/// What the route did with a sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It converted the sample.
    Converted,
    /// It said this build has no decoder or encoder for the pair.
    NoDecoder,
    /// It said the first bytes are not a format this build knows.
    Unidentified,
    /// It reached a reader or a decoder and that reader or decoder refused the
    /// content. For a stub sample this is the healthy answer: the format was
    /// recognised and something was tried.
    Reached(String),
    /// It needs a program outside the build.
    NeedsProgram(String),
    /// Something else stopped it.
    Stopped(String),
}

impl Answer {
    pub fn label(&self) -> &'static str {
        match self {
            Answer::Converted => "converted",
            Answer::NoDecoder => "no-decoder",
            Answer::Unidentified => "unidentified",
            Answer::Reached(_) => "decoder-reached",
            Answer::NeedsProgram(_) => "needs-program",
            Answer::Stopped(_) => "stopped",
        }
    }
}

/// One row of the walk.
#[derive(Clone, Debug)]
pub struct Row {
    pub ext: String,
    pub declared: String,
    pub answer: Answer,
    pub detail: String,
    /// "frozen" when the route was handed a real file an encoder wrote, "stub"
    /// when it was handed only enough bytes to be identified.
    pub source: &'static str,
}

impl Row {
    /// Whether the row's declared state and the route's answer agree.
    ///
    /// A `no-decoder` row that reaches a decoder and is refused there is not a
    /// hard disagreement: the user still gets a refusal. It is a soft note,
    /// because the table claims a decoder is never tried, and one was.
    pub fn agrees(&self) -> bool {
        self.hard() || self.soft()
    }

    /// The table says this row converts, and the route says it cannot even read
    /// the file, or has nothing to decode it with.
    pub fn hard(&self) -> bool {
        let frozen = self.source == "frozen";
        match (&self.declared_state(), &self.answer) {
            (State::Direct | State::ByCodec, Answer::Unidentified | Answer::NoDecoder) => true,
            // A real file is the only thing that proves a row that claims to
            // convert: reaching a decoder is not converting.
            (State::Direct | State::ByCodec, other) if frozen && *other != Answer::Converted => true,
            (State::Refused(Why::NoDecoder), Answer::Unidentified | Answer::Converted) => true,
            (State::Refused(Why::NoReader), Answer::Converted) => true,
            _ => false,
        }
    }

    /// The table says no decoder is tried for this format, and one was.
    pub fn soft(&self) -> bool {
        matches!(
            (&self.declared_state(), &self.answer),
            (State::Refused(Why::NoDecoder), Answer::Reached(_))
        )
    }

    /// The baseline line for this row: extension, declared state, observed answer.
    pub fn key(&self) -> String {
        format!("{} {} {} {}", self.ext, self.source, self.declared, self.answer.label())
    }

    fn declared_state(&self) -> State {
        // Recovered from the printed state, so the row carries one source.
        match self.declared.as_str() {
            "direct" => State::Direct,
            "by-codec" => State::ByCodec,
            "needs-program" => State::NeedsProgram,
            "no-decoder" => State::Refused(Why::NoDecoder),
            "no-reader" => State::Refused(Why::NoReader),
            _ => State::Absent,
        }
    }
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Direct => "direct",
        State::ByCodec => "by-codec",
        State::ByCodecProgram => "by-codec-program",
        State::NeedsProgram => "needs-program",
        State::Refused(Why::NoDecoder) => "no-decoder",
        State::Refused(Why::NoReader) => "no-reader",
        State::Absent => "absent",
    }
}

/// One real file per format, written once by `fixtures/audio/make.sh` with an
/// encoder and frozen here. A format with no line has no encoder in reach, and
/// is walked with a stub instead.
pub fn frozen(ext: &str) -> Option<&'static [u8]> {
    Some(match ext {
        "wav" => include_bytes!("../fixtures/audio/wav.wav"),
        "flac" => include_bytes!("../fixtures/audio/flac.flac"),
        "mp3" => include_bytes!("../fixtures/audio/mp3.mp3"),
        "mp2" => include_bytes!("../fixtures/audio/mp2.mp2"),
        "aac" => include_bytes!("../fixtures/audio/aac.aac"),
        "ogg" => include_bytes!("../fixtures/audio/ogg.ogg"),
        "opus" => include_bytes!("../fixtures/audio/opus.opus"),
        "m4a" => include_bytes!("../fixtures/audio/m4a.m4a"),
        "mka" => include_bytes!("../fixtures/audio/mka.mka"),
        "ac3" => include_bytes!("../fixtures/audio/ac3.ac3"),
        "aiff" => include_bytes!("../fixtures/audio/aiff.aiff"),
        "au" => include_bytes!("../fixtures/audio/au.au"),
        "caf" => include_bytes!("../fixtures/audio/caf.caf"),
        "wma" => include_bytes!("../fixtures/audio/wma.wma"),
        _ => return None,
    })
}

/// The sample written for each input format. A sample only has to be enough for
/// the sniffer to name the format; it is not a decodable file.
/// Counts the scratch directories handed out in this process, so two walks that run at the
/// same time do not write the same sample path.
static SCRATCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn sample(ext: &str) -> Vec<u8> {
    let zeros = |n: usize| vec![0u8; n];
    match ext {
        "wav" => {
            let mut v = Vec::new();
            v.extend_from_slice(b"RIFF");
            v.extend_from_slice(&36u32.to_le_bytes());
            v.extend_from_slice(b"WAVEfmt ");
            v.extend_from_slice(&16u32.to_le_bytes());
            v.extend_from_slice(&1u16.to_le_bytes());
            v.extend_from_slice(&1u16.to_le_bytes());
            v.extend_from_slice(&44100u32.to_le_bytes());
            v.extend_from_slice(&44100u32.to_le_bytes());
            v.extend_from_slice(&1u16.to_le_bytes());
            v.extend_from_slice(&8u16.to_le_bytes());
            v.extend_from_slice(b"data");
            v.extend_from_slice(&0u32.to_le_bytes());
            v
        }
        "flac" => {
            let mut v = b"fLaC".to_vec();
            v.extend_from_slice(&[0x80, 0x00, 0x00, 0x22]);
            v.extend_from_slice(&4096u16.to_be_bytes());
            v.extend_from_slice(&4096u16.to_be_bytes());
            v.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
            let packed: u64 = (44100u64 << 44) | (1u64 << 41) | (15u64 << 36);
            v.extend_from_slice(&packed.to_be_bytes());
            v.extend_from_slice(&zeros(16));
            v
        }
        "mp3" => {
            let mut v = vec![0xFF, 0xFB, 0x90, 0x00];
            v.extend_from_slice(&zeros(200));
            v
        }
        "mp2" => {
            let mut v = vec![0xFF, 0xFD, 0x90, 0x00];
            v.extend_from_slice(&zeros(200));
            v
        }
        "aac" => {
            let mut v = vec![0xFF, 0xF1, 0x50, 0x80, 0x00, 0x1F, 0xFC];
            v.extend_from_slice(&zeros(200));
            v
        }
        "ogg" | "opus" | "spx" => {
            let mut v = b"OggS".to_vec();
            v.push(0);
            v.push(0x02);
            v.extend_from_slice(&zeros(8));
            v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&0u32.to_le_bytes());
            v.extend_from_slice(&zeros(4));
            v.push(1);
            v.push(8);
            v.extend_from_slice(b"OpusHead");
            v.extend_from_slice(&zeros(60));
            v
        }
        "m4a" | "m4b" | "mp4" | "m4v" | "mov" => {
            let mut v = Vec::new();
            v.extend_from_slice(&24u32.to_be_bytes());
            v.extend_from_slice(b"ftypM4A ");
            v.extend_from_slice(&0u32.to_be_bytes());
            v.extend_from_slice(b"M4A isom");
            v
        }
        "mkv" | "mka" | "webm" => {
            let mut v = vec![0x1A, 0x45, 0xDF, 0xA3];
            v.extend_from_slice(&zeros(200));
            v
        }
        "ac3" | "eac3" => {
            let mut v = vec![0x0B, 0x77];
            v.extend_from_slice(&zeros(200));
            v
        }
        "aiff" | "aif" => {
            let mut v = b"FORM".to_vec();
            v.extend_from_slice(&0u32.to_be_bytes());
            v.extend_from_slice(b"AIFF");
            v.extend_from_slice(&zeros(60));
            v
        }
        "au" => {
            let mut v = b".snd".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "caf" => {
            let mut v = b"caff".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "wv" => {
            let mut v = b"wvpk".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "ape" => {
            let mut v = b"MAC ".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "dsf" => {
            let mut v = b"DSD ".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "dff" => {
            let mut v = b"FRM8".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "dts" => {
            let mut v = vec![0x7F, 0xFE, 0x80, 0x01];
            v.extend_from_slice(&zeros(200));
            v
        }
        "amr" => {
            let mut v = b"#!AMR".to_vec();
            v.extend_from_slice(&zeros(60));
            v
        }
        "wma" | "voc" | "tta" => zeros(64),
        _ => zeros(64),
    }
}

/// Run one input format through the audio route at the wav target.
pub fn walk_audio(dir: &Path, ext: &str) -> Row {
    let (bytes, source) = match frozen(ext) {
        Some(f) => (f.to_vec(), "frozen"),
        None => (sample(ext), "stub"),
    };
    walk_bytes(dir, ext, ext, &bytes, source)
}

/// Walk one file against one cell, so a format that carries more than one codec
/// can be probed once per codec while still reading the single cell the matrix
/// has for it.
pub fn walk_bytes(dir: &Path, label: &str, ext: &str, bytes: &[u8], source: &'static str) -> Row {
    let input = dir.join(format!("sample-{label}.{ext}"));
    // Not `sample-{label}.wav`: for the wav row that would be the input's own
    // path, and the route would find its input deleted.
    let output = dir.join(format!("out-{label}.wav"));
    if let Err(e) = std::fs::write(&input, bytes) {
        return Row {
            ext: label.to_string(),
            declared: state_name(cell(ext, "wav").state).to_string(),
            answer: Answer::Stopped(format!("could not write the sample: {e}")),
            detail: String::new(),
            source,
        };
    }
    let _ = std::fs::remove_file(&output);
    let declared = state_name(cell(ext, "wav").state).to_string();
    let answer = match fileconv::audio_out::convert(
        input.to_str().unwrap_or(""),
        output.to_str().unwrap_or(""),
        ext,
        "wav",
        "audio",
        None,
        None,
    ) {
        Ok(_) => Answer::Converted,
        Err(r) => {
            let text = r.text.clone();
            match &r.kind {
                RefusalKind::NotImplemented { .. } => Answer::NoDecoder,
                RefusalKind::Unidentified { .. } => Answer::Unidentified,
                RefusalKind::ToolMissing { .. } => Answer::NeedsProgram(text),
                RefusalKind::Unreadable { .. } if text.contains("not a format this build knows") => {
                    Answer::Unidentified
                }
                _ => Answer::Reached(text),
            }
        }
    };
    let detail = match &answer {
        Answer::Reached(t) | Answer::NeedsProgram(t) | Answer::Stopped(t) => t.clone(),
        _ => String::new(),
    };
    Row { ext: label.to_string(), declared, answer, detail, source }
}

/// Every audio input format the matrix knows, walked in one temporary directory.
pub fn walk_audio_rows() -> Vec<Row> {
    // A directory per call, not one per process. Two tests in `audio_rows.rs` both walk
    // these rows, they run in parallel by default, and every row writes its sample to the
    // same path: one test read `sample-m4a.m4a` while the other was rewriting it, and the
    // answer moved between `unidentified`, `no-decoder` and `converted` from run to run.
    // The same commit passed on a developer machine and failed in the gate, which is a test
    // measuring the schedule rather than the route.
    let dir = std::env::temp_dir().join(format!(
        "sigha-matrix-check-{}-{}",
        std::process::id(),
        SCRATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);
    let mut rows = Vec::new();
    for (ext, kind) in fileconv::matrix::INPUT_EXTS {
        if *kind == "audio" {
            rows.push(walk_audio(&dir, ext));
        }
    }
    // A format with more than one codec inside it gets one probe per codec, so
    // a single cell that cannot tell them apart shows up as what it is.
    rows.push(walk_bytes(
        &dir,
        "mp2-mpeg2",
        "mp2",
        include_bytes!("../fixtures/audio/mp2-mpeg2.mp2"),
        "frozen",
    ));
    let _ = std::fs::remove_dir_all(&dir);
    rows
}

/// The rows whose declared state and observed answer disagree.
pub fn disagreements(rows: &[Row]) -> Vec<&Row> {
    rows.iter().filter(|r| r.hard()).collect()
}

/// The rows the table claims need no decoder and that reached one anyway.
pub fn notes(rows: &[Row]) -> Vec<&Row> {
    rows.iter().filter(|r| r.soft()).collect()
}

/// The baseline: rows that already disagree, recorded so a new disagreement is
/// what breaks the build rather than the ones we know about. The same shape the
/// tree uses for the analyzer's own diagnostics.
pub fn baseline() -> Vec<String> {
    include_str!("../baseline.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// What the baseline says that the walk no longer sees, and what the walk sees
/// that the baseline does not.
pub fn against_baseline(rows: &[Row]) -> (Vec<String>, Vec<String>) {
    let known = baseline();
    let mut seen: Vec<String> = rows
        .iter()
        .filter(|r| r.hard() || r.soft())
        .map(Row::key)
        .collect();
    seen.sort();
    let mut unseen = known.clone();
    unseen.retain(|k| !seen.contains(k));
    let fresh: Vec<String> = seen.iter().filter(|k| !known.contains(k)).cloned().collect();
    (fresh, unseen)
}

pub fn table(rows: &[Row]) -> String {
    let mut out = String::new();
    for row in rows {
        out.push_str(&format!(
            "{:<6} {:<6} declared={:<12} route={:<16} {}{}\n",
            row.ext,
            row.source,
            row.declared,
            row.answer.label(),
            if row.hard() {
                "DISAGREE"
            } else if row.soft() {
                "note: decoder tried"
            } else {
                "ok"
            },
            if row.detail.is_empty() { String::new() } else { format!("  ({})", row.detail) }
        ));
    }
    out
}

/// A path inside the crate, for tests that need a file on disk.
pub fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-matrix-check-{tag}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}
