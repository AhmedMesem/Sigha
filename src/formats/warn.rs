






#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    
    NoteMissing,
    
    PictureLinked,
    
    DrawingEmpty,
    
    PictureMissing { part: String },
    
    NotAPicture { part: String },
    
    SizeMismatch { name: String },
    
    ChecksumMismatch { name: String },
    
    ImageIncomplete,
    
    
    CommentDropped { count: u32 },
    
    
    OcrEngineDigits { major: u32, minor: u32 },
    
    
    PictureReplaced { pictures: Vec<ReplacedPicture> },
    
    
    
    PictureDropped { page: u32, why: String },
}


#[derive(Clone, Debug, PartialEq)]
pub struct ReplacedPicture {
    
    pub part: String,
    
    pub media_type: String,
    
    pub page: u32,
}

impl ReplacedPicture {
    fn text(&self) -> String {
        format!("{} ({}) on page {}", self.part, self.media_type, self.page)
    }

    fn parse(s: &str) -> Option<ReplacedPicture> {
        let (head, page) = s.rsplit_once(" on page ")?;
        let page = page.parse::<u32>().ok()?;
        let (part, media_type) = head.rsplit_once(" (")?;
        let media_type = media_type.strip_suffix(')')?;
        Some(ReplacedPicture { part: part.to_string(), media_type: media_type.to_string(), page })
    }
}

impl Warning {
    
    pub fn text(&self) -> String {
        match self {
            Warning::NoteMissing => "a note reference points at a note the document does not have".into(),
            Warning::PictureLinked => "a picture linked from outside the document was dropped".into(),
            Warning::DrawingEmpty => "a drawing with no picture in it was dropped".into(),
            Warning::PictureMissing { part } => format!("a picture is missing from the document: {part}"),
            Warning::NotAPicture { part } => format!("a file named as a picture is not one and was dropped: {part}"),
            Warning::SizeMismatch { name } => format!("{name}: size does not match the directory; read anyway"),
            Warning::ChecksumMismatch { name } => format!("{name}: checksum does not match; read anyway"),
            Warning::ImageIncomplete => "the image data ends early, so part of the picture is missing".into(),
            Warning::PictureDropped { page, why } => format!("page {}: {}", page, why),
            Warning::CommentDropped { count: 1 } => {
                "a comment in this document was not carried over, so the converted file has none of it".into()
            }
            Warning::CommentDropped { count } => {
                format!("{count} comments in this document were not carried over, so the converted file has none of them")
            }
            Warning::PictureReplaced { pictures } if pictures.len() == 1 => {
                format!("a picture could not be read and is a line of text: {}", pictures[0].text())
            }
            Warning::PictureReplaced { pictures } => format!(
                "{} pictures could not be read and are lines of text: {}",
                pictures.len(),
                pictures.iter().map(|p| p.text()).collect::<Vec<_>>().join("; ")
            ),
            Warning::OcrEngineDigits { major, minor } => format!(
                "the OCR engine is tesseract {major}.{minor}, which misreads Arabic digits: numbers and percentages here may be wrong (5.x reads them correctly)"
            ),
        }
    }

    
    
    pub fn parse(s: &str) -> Option<Warning> {
        const A: &str = "a picture is missing from the document: ";
        const B: &str = "a file named as a picture is not one and was dropped: ";
        const C: &str = ": size does not match the directory; read anyway";
        const D: &str = ": checksum does not match; read anyway";
        for w in [
            Warning::NoteMissing,
            Warning::PictureLinked,
            Warning::DrawingEmpty,
            Warning::ImageIncomplete,
            Warning::CommentDropped { count: 1 },
        ] {
            if w.text() == s {
                return Some(w);
            }
        }
        if let Some(p) = s.strip_prefix(A) {
            return Some(Warning::PictureMissing { part: p.to_string() });
        }
        if let Some(p) = s.strip_prefix(B) {
            return Some(Warning::NotAPicture { part: p.to_string() });
        }
        if let Some(n) = s.strip_suffix(C) {
            return Some(Warning::SizeMismatch { name: n.to_string() });
        }
        if let Some(n) = s.strip_suffix(D) {
            return Some(Warning::ChecksumMismatch { name: n.to_string() });
        }
        
        
        
        if let Some(rest) = s.strip_prefix("page ") {
            if let Some((n, why)) = rest.split_once(": ") {
                if let Ok(page) = n.parse::<u32>() {
                    return Some(Warning::PictureDropped { page, why: why.to_string() });
                }
            }
        }
        const E: &str = " comments in this document were not carried over, so the converted file has none of them";
        if let Some(n) = s.strip_suffix(E) {
            if let Ok(count) = n.parse::<u32>() {
                return Some(Warning::CommentDropped { count });
            }
        }
        const P: &str = "a picture could not be read and is a line of text: ";
        if let Some(rest) = s.strip_prefix(P) {
            return Some(Warning::PictureReplaced { pictures: vec![ReplacedPicture::parse(rest)?] });
        }
        const Q: &str = " pictures could not be read and are lines of text: ";
        if let Some((n, rest)) = s.split_once(Q) {
            if let Ok(count) = n.parse::<usize>() {
                let pictures: Vec<ReplacedPicture> =
                    rest.split("; ").map(ReplacedPicture::parse).collect::<Option<_>>()?;
                if pictures.len() == count {
                    return Some(Warning::PictureReplaced { pictures });
                }
            }
        }
        const F: &str = "the OCR engine is tesseract ";
        const G: &str = ", which misreads Arabic digits: numbers and percentages here may be wrong (5.x reads them correctly)";
        if let Some(v) = s.strip_prefix(F).and_then(|r| r.strip_suffix(G)) {
            if let Some((major, minor)) = v.split_once('.') {
                if let (Ok(major), Ok(minor)) = (major.parse::<u32>(), minor.parse::<u32>()) {
                    return Some(Warning::OcrEngineDigits { major, minor });
                }
            }
        }
        None
    }
}

