











pub struct Features {
    
    pub joining: bool,
    
    pub lam_alef: bool,
    
    pub marks: bool,
    
    pub rtl: bool,
}

const NONE: Features = Features { joining: false, lam_alef: false, marks: false, rtl: false };
const ARABIC_SCRIPT: Features = Features { joining: true, lam_alef: true, marks: true, rtl: true };


pub struct Language {
    
    pub code: &'static str,
    
    pub tessdata: &'static str,
    
    pub native: &'static str,
    pub rtl: bool,
    
    pub sample: &'static str,
    pub features: Features,
    
    
    pub text_shaping: bool,
    
    
    pub distinctive: &'static [char],
}



fn is_arabic_script(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}')
}
fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{00C0}'..='\u{024F}')
}
fn is_devanagari(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{097F}')
}
fn is_bengali(c: char) -> bool {
    matches!(c, '\u{0980}'..='\u{09FF}')
}
fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{323AF}'
    )
}



pub const LANGUAGES: &[Language] = &[
    Language {
        code: "en",
        tessdata: "eng",
        native: "English",
        rtl: false,
        sample: "English text",
        features: NONE,
        text_shaping: true,
        distinctive: &[],
    },
    Language {
        code: "zh",
        tessdata: "chi_sim",
        native: "Chinese (Simplified)",
        rtl: false,
        sample: "简体中文 OCR",
        features: NONE,
        text_shaping: false,
        distinctive: &[],
    },
    Language {
        code: "hi",
        tessdata: "hin",
        native: "Hindi",
        rtl: false,
        sample: "नमस्ते दुनिया",
        features: NONE,
        text_shaping: false,
        distinctive: &[],
    },
    Language {
        code: "es",
        tessdata: "spa",
        native: "español",
        rtl: false,
        sample: "español niño",
        features: NONE,
        text_shaping: true,
        distinctive: &['ñ', '¡', '¿'],
    },
    Language {
        code: "ar",
        tessdata: "ara",
        native: "العربية",
        rtl: true,
        sample: "السَّلامُ عَلَيْكُم",
        features: ARABIC_SCRIPT,
        text_shaping: true,
        distinctive: &['ة', 'ى', 'ؤ', 'ئ', 'إ', 'أ'],
    },
    Language {
        code: "fr",
        tessdata: "fra",
        native: "français",
        rtl: false,
        sample: "l'œuvre française",
        features: NONE,
        text_shaping: true,
        distinctive: &['œ', 'ë', 'ï', 'û', 'ÿ'],
    },
    Language {
        code: "bn",
        tessdata: "ben",
        native: "Bengali",
        rtl: false,
        sample: "বাংলা ভাষা",
        features: NONE,
        text_shaping: false,
        distinctive: &[],
    },
    Language {
        code: "pt",
        tessdata: "por",
        native: "português",
        rtl: false,
        sample: "português, ação",
        features: NONE,
        text_shaping: true,
        distinctive: &['ã', 'õ'],
    },
    Language {
        code: "ru",
        tessdata: "rus",
        native: "русский",
        rtl: false,
        sample: "добрый день",
        features: NONE,
        text_shaping: true,
        distinctive: &['ы', 'э', 'ё', 'ъ', 'щ'],
    },
    
    
    
    
    
    Language {
        code: "id",
        tessdata: "ind",
        native: "Bahasa Indonesia",
        rtl: false,
        sample: "Bahasa Indonesia",
        features: NONE,
        text_shaping: true,
        distinctive: &[],
    },
];


pub struct Hit {
    pub code: &'static str,
    
    
    pub score: usize,
    
    pub block_letters: usize,
    
    
    pub distinctive_letters: usize,
    pub distinctive_found: Vec<char>,
}




pub fn detect(text: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = LANGUAGES
        .iter()
        .map(|lang| {
            let in_block: fn(char) -> bool = match lang.code {
                "ar" => is_arabic_script,
                "ru" => is_cyrillic,
                "zh" => is_han,
                "hi" => is_devanagari,
                "bn" => is_bengali,
                _ => is_latin,
            };
            let mut block_letters = 0;
            let mut distinctive_found: Vec<char> = Vec::new();
            let mut distinctive_letters = 0;
            for c in text.chars() {
                if in_block(c) {
                    block_letters += 1;
                }
                if lang.distinctive.contains(&c) {
                    distinctive_letters += 1;
                    if !distinctive_found.contains(&c) {
                        distinctive_found.push(c);
                    }
                }
            }
            Hit {
                code: lang.code,
                score: distinctive_letters * DISTINCTIVE_WEIGHT + block_letters,
                block_letters,
                distinctive_letters,
                distinctive_found,
            }
        })
        .collect();
    hits.retain(|h| h.score > 0);
    
    hits.sort_by_key(|h| std::cmp::Reverse(h.score));
    hits
}




pub const UNCERTAIN_NUM: usize = 3;
pub const UNCERTAIN_DEN: usize = 4;



pub const DISTINCTIVE_WEIGHT: usize = 4;




pub fn is_uncertain(top: &Hit, second: Option<&Hit>) -> bool {
    match second {
        Some(s) => s.score * UNCERTAIN_DEN >= top.score * UNCERTAIN_NUM,
        None => false,
    }
}






pub fn evidence_ar(top: &Hit, second: Option<&Hit>) -> String {
    if is_uncertain(top, second) {
        return "غير مؤكد".to_string();
    }
    if top.distinctive_found.is_empty() {
        return "مرجّح: بلا حروف مميزة".to_string();
    }
    let letters: Vec<String> = top.distinctive_found.iter().map(|c| c.to_string()).collect();
    format!("واضح: حروف مميزة ({})", letters.join(" "))
}






pub fn evidence_en(top: &Hit, second: Option<&Hit>) -> String {
    if is_uncertain(top, second) {
        return "uncertain".to_string();
    }
    if top.distinctive_found.is_empty() {
        return "likely: no distinctive letters".to_string();
    }
    let letters: Vec<String> = top.distinctive_found.iter().map(|c| c.to_string()).collect();
    format!("clear: distinctive letters ({})", letters.join(" "))
}


pub fn by_code(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.code == code)
}



pub fn by_tessdata(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.tessdata == code)
}
