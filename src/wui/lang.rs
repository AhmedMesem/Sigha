







use crate::ocr::OcrEngine;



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
    crate::lang::LANGUAGES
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
    let mut v = crate::ocr::system_langs();
    v.extend(crate::ocr::bundled_langs());
    v.sort();
    v.dedup();
    v
}






pub fn guess(text: &str, lang: crate::wui::strings::Lang) -> Option<Guess> {
    let hits = crate::lang::detect(text);
    let top = hits.first()?;
    if no_evidence(top) {
        return None;
    }
    let second = hits.get(1);
    Some(Guess {
        code: top.code.to_string(),
        
        
        
        
        
        
        
        evidence: match lang {
            crate::wui::strings::Lang::Ar => crate::lang::evidence_ar(top, second),
            crate::wui::strings::Lang::En
            | crate::wui::strings::Lang::Fr
            | crate::wui::strings::Lang::De
            | crate::wui::strings::Lang::Es
            | crate::wui::strings::Lang::Tr
            | crate::wui::strings::Lang::Ru
            | crate::wui::strings::Lang::Uk
            | crate::wui::strings::Lang::Fa => crate::lang::evidence_en(top, second),
        },
        
        unsure: crate::lang::is_uncertain(top, second),
    })
}




fn no_evidence(h: &crate::lang::Hit) -> bool {
    h.score == 0
}



pub struct Picker {
    pub chosen: Option<String>,
    pub scroll: f32,
    pub rows: Vec<Row>,
    pub guess: Option<Guess>,
    engine: OcrEngine,
    
    
    qari: Result<(), crate::qari::Unavailable>,
}

impl Picker {
    pub fn new() -> Picker {
        Picker::with_installed(&installed_models())
    }

    
    pub fn with_installed(installed: &[String]) -> Picker {
        Picker::with_state(installed, crate::qari::status().map(|_| ()))
    }

    
    
    pub fn with_state(installed: &[String], qari: Result<(), crate::qari::Unavailable>) -> Picker {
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

    
    
    pub fn qari_state(&self) -> &Result<(), crate::qari::Unavailable> {
        &self.qari
    }

    
    
    
    pub fn choose_engine(&mut self, engine: OcrEngine) {
        if engine == OcrEngine::Qari && self.qari.is_err() {
            return;
        }
        self.engine = engine;
    }

    
    
    pub fn languages_enabled(&self) -> bool {
        self.engine == OcrEngine::Tesseract
    }

    
    
    pub fn effective(&self) -> String {
        
        if self.engine == OcrEngine::Qari {
            return "ar".to_string();
        }
        match &self.chosen {
            Some(c) => c.clone(),
            None => self
                .guess
                .as_ref()
                .map(|g| g.code.clone())
                .unwrap_or_else(|| DEFAULT_LANG.to_string()),
        }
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
        crate::lang::by_code(&code)
            .map(|l| l.tessdata.to_string())
            .unwrap_or(code)
    }

    
    pub fn choose(&mut self, code: Option<String>) {
        self.chosen = code;
    }

    
    
    
    pub fn set_text(&mut self, text: &str, lang: crate::wui::strings::Lang) {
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

