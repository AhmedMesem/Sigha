use fileconv::ocr::OcrEngine;

pub const DEFAULT_LANG: &str = "eng+ara";

pub struct Row {
    pub code: String,
    pub tessdata: String,
    pub name: String,
    pub rtl: bool,
    pub sample: String,
    
    pub available: bool,
}

pub struct Guess {
    pub code: String,
    
    pub evidence: String,
    
    pub unsure: bool,
}

pub fn rows(installed: &[String]) -> Vec<Row> {
    fileconv::lang::LANGUAGES
        .iter()
        .map(|l| Row {
            code: l.code.to_string(),
            tessdata: l.tessdata.to_string(),
            name: l.native.to_string(),
            rtl: l.rtl,
            sample: l.sample.to_string(),
            available: model_available(l.tessdata, installed),
        })
        .collect()
}

pub fn model_available(tessdata: &str, installed: &[String]) -> bool {
    tessdata
        .split('+')
        .all(|m| installed.iter().any(|i| i == m))
}

pub fn installed_models() -> Vec<String> {
    // No engine ships, so no language model is installed anywhere: every row in
    // the picker is a language this build cannot read, which is what it says.
    Vec::new()
}

pub fn guess(text: &str, lang: crate::strings::Lang) -> Option<Guess> {
    let hits = fileconv::lang::detect(text);
    let top = hits.first()?;
    if no_evidence(top) {
        return None;
    }
    let second = hits.get(1);
    Some(Guess {
        code: top.code.to_string(),
        
        evidence: match lang {
            crate::strings::Lang::Ar => fileconv::lang::evidence_ar(top, second),
            crate::strings::Lang::En
            | crate::strings::Lang::Fr
            | crate::strings::Lang::De
            | crate::strings::Lang::Es
            | crate::strings::Lang::Tr
            | crate::strings::Lang::Ru
            | crate::strings::Lang::Uk
            | crate::strings::Lang::Fa
            | crate::strings::Lang::Pt => fileconv::lang::evidence_en(top, second),
        },
        
        unsure: fileconv::lang::is_uncertain(top, second),
    })
}

fn no_evidence(h: &fileconv::lang::Hit) -> bool {
    h.score == 0
}

pub struct Picker {
    pub chosen: Option<String>,
    pub scroll: f32,
    pub rows: Vec<Row>,
    pub guess: Option<Guess>,
    engine: OcrEngine,
    
    qari: Result<(), fileconv::qari::Unavailable>,
}

impl Picker {
    pub fn new() -> Picker {
        Picker::with_installed(&installed_models())
    }

    pub fn with_installed(installed: &[String]) -> Picker {
        Picker::with_state(installed, fileconv::qari::status().map(|_| ()))
    }

    pub fn with_state(installed: &[String], qari: Result<(), fileconv::qari::Unavailable>) -> Picker {
        Picker {
            chosen: None,
            scroll: 0.0,
            rows: rows(installed),
            guess: None,
            engine: OcrEngine::default(),
            qari,
        }
    }

    pub fn engine(&self) -> OcrEngine {
        self.engine
    }

    pub fn qari_state(&self) -> &Result<(), fileconv::qari::Unavailable> {
        &self.qari
    }

    pub fn choose_engine(&mut self, engine: OcrEngine) {
        if engine == OcrEngine::Qari && self.qari.is_err() {
            return;
        }
        self.engine = engine;
    }

    pub fn languages_enabled(&self) -> bool {
        false
    }

    pub fn tessdata(&self) -> String {
        
        if self.engine == OcrEngine::Qari {
            return "ara".to_string();
        }
        let code = match (&self.chosen, &self.guess) {
            (Some(c), _) => c.clone(),
            (None, Some(g)) if !g.unsure => g.code.clone(),
            _ => return DEFAULT_LANG.to_string(),
        };
        fileconv::lang::by_code(&code)
            .map(|l| l.tessdata.to_string())
            .unwrap_or(code)
    }

    pub fn choose(&mut self, code: Option<String>) {
        self.chosen = code;
    }

    pub fn set_text(&mut self, text: &str, lang: crate::strings::Lang) {
        self.guess = guess(text, lang);
    }

    pub fn name_of(&self, code: &str) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| r.code == code)
            .map(|r| r.name.as_str())
    }

    pub fn guess_name(&self) -> Option<String> {
        let g = self.guess.as_ref()?;
        Some(self.name_of(&g.code).unwrap_or(&g.code).to_string())
    }
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}
