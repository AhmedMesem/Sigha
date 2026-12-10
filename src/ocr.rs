//! The image-to-text route.
//!
//! This build carries no OCR reader. The engine this route used to drive is not
//! part of the tree, and the reader that replaces it is not built yet, so the
//! route says exactly that in one sentence rather than failing somewhere inside
//! a conversion. The sentence is one constant because it is said on three
//! surfaces - the command line, the window and the JSON report - and three
//! copies of it would drift into three wordings.

use crate::script::DigitMode;
use crate::util::Res;

/// What every surface says when this build is asked to read text out of a
/// picture. It names what is not there, not what failed, and it says nothing
/// was written, which is the fact a person needs.
pub const NO_READER: &str =
    "this build carries no OCR reader: it cannot read text out of a picture, so nothing was written";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OcrEngine {
    #[default]
    Qari,
}

#[derive(Clone)]
pub struct OcrOpts {
    pub engine: OcrEngine,
    pub lang: String,
    pub psm: u32,
    pub digits: DigitMode,
    pub dpi: u32,
    pub prep: bool,
    pub tables: bool,
    pub verbose: bool,
    pub scratch: Option<String>,
    pub tool_timeout: Option<std::time::Duration>,
}

impl Default for OcrOpts {
    fn default() -> Self {
        OcrOpts {
            engine: OcrEngine::Qari,
            lang: "eng+ara".to_string(),
            psm: 3,
            digits: DigitMode::Keep,
            dpi: 300,
            prep: true,
            tables: false,
            verbose: false,
            scratch: None,
            tool_timeout: None,
        }
    }
}

#[derive(Debug)]
pub struct OcrOut {
    pub text: String,
    pub mean_conf: f32,
    /// Pages the route was pointed at.
    pub pages: usize,
    /// Pages it read text from. A page it was pointed at and read nothing from
    /// is counted in `pages` and not here: the two are different facts.
    pub pages_read: usize,
    pub tables: Vec<Vec<Vec<String>>>,
    pub flagged: Vec<FlaggedWord>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flag {
    pub low_confidence: bool,
    pub missing_characters: bool,
}

impl Flag {
    pub fn any(&self) -> bool {
        self.low_confidence || self.missing_characters
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.low_confidence {
            parts.push("low confidence");
        }
        if self.missing_characters {
            parts.push("missing characters");
        }
        parts.join(", ")
    }
}

#[derive(Clone, Debug)]
pub struct FlaggedWord {
    pub line: usize,
    pub word: usize,
    pub text: String,
    pub conf: f32,
    pub flag: Flag,
}

pub const CONF_FLOOR: f32 = 60.0;

pub fn table_to_markdown(t: &[Vec<String>]) -> String {
    if t.is_empty() {
        return String::new();
    }
    let cols = t.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut s = String::new();
    s.push_str("| ");
    for i in 0..cols {
        s.push_str(t[0].get(i).map(|x| x.as_str()).unwrap_or(""));
        s.push_str(" | ");
    }
    s.push('\n');
    s.push('|');
    for _ in 0..cols {
        s.push_str(" --- |");
    }
    s.push('\n');
    for r in t.iter().skip(1) {
        s.push_str("| ");
        for i in 0..cols {
            s.push_str(r.get(i).map(|x| x.as_str()).unwrap_or(""));
            s.push_str(" | ");
        }
        s.push('\n');
    }
    s
}

pub(crate) fn scratch_for(o: &OcrOpts) -> Res<(String, Option<crate::util::Scratch>)> {
    match &o.scratch {
        Some(p) => {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {}", p, e))?;
            Ok((p.clone(), None))
        }
        None => {
            let g = crate::util::Scratch::beside(&crate::util::temp_dir())?;
            let p = g.path().to_string_lossy().to_string();
            Ok((p, Some(g)))
        }
    }
}

/// The languages this build can read. It can read none, and the window asks.
pub fn ocr_image_file(_path: &str, _o: &OcrOpts) -> Res<OcrOut> {
    Err(NO_READER.to_string())
}

pub fn ocr_image_file_with_langs(_path: &str, _o: &OcrOpts, _langs: &[String]) -> Res<OcrOut> {
    Err(NO_READER.to_string())
}

pub fn ocr_pdf_file(
    _path: &str,
    _o: &OcrOpts,
    _first: Option<usize>,
    _last: Option<usize>,
) -> Res<OcrOut> {
    Err(NO_READER.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route refuses with the sentence, and it refuses before anything is
    /// written: there is no output to clean up after a refusal.
    #[test]
    fn the_image_route_says_this_build_carries_no_ocr_reader() {
        let o = OcrOpts::default();
        let said = ocr_image_file("a-picture.png", &o).expect_err("there is no reader here");
        assert_eq!(said, NO_READER, "one sentence, and this is the sentence");
        let said = ocr_image_file_with_langs("a-picture.png", &o, &[]).expect_err("no reader");
        assert_eq!(said, NO_READER);
        let said = ocr_pdf_file("a-document.pdf", &o, None, None).expect_err("no reader");
        assert_eq!(said, NO_READER);
    }
}
