#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ar,
    Fr,
    De,
    Es,
    Tr,
    Ru,
    Uk,
    Fa,
    Pt,
}

pub struct LangInfo {
    pub lang: Lang,
    pub code: &'static str,
    pub native: &'static str,
    pub rtl: bool,
}

pub const ALL: &[LangInfo] = &[
    LangInfo { lang: Lang::En, code: "en", native: "English", rtl: false },
    LangInfo { lang: Lang::Ar, code: "ar", native: "العربية", rtl: true },
    LangInfo { lang: Lang::De, code: "de", native: "Deutsch", rtl: false },
    LangInfo { lang: Lang::Es, code: "es", native: "Español", rtl: false },
    LangInfo { lang: Lang::Fa, code: "fa", native: "فارسی", rtl: true },
    LangInfo { lang: Lang::Fr, code: "fr", native: "Français", rtl: false },
    LangInfo { lang: Lang::Pt, code: "pt", native: "Português", rtl: false },
    LangInfo { lang: Lang::Ru, code: "ru", native: "Русский", rtl: false },
    LangInfo { lang: Lang::Tr, code: "tr", native: "Türkçe", rtl: false },
    LangInfo { lang: Lang::Uk, code: "uk", native: "Українська", rtl: false },
];

/// How many languages the surface holds: `ALL`'s length, pinned at compile
/// time below, so a language added to one list and not the other fails
/// `cargo check -p lawha` instead of a test run.
pub const LANGS: usize = 10;

// The list and the count that says how long it is, in one place and checked
// before any test runs. `const` and outside a test module for that reason.
const _: () = assert!(ALL.len() == LANGS);

pub struct SettingRow {
    pub code: &'static str,
    pub native: &'static str,
    
    pub label: &'static str,
    pub rtl: bool,
    
    pub lang: Option<Lang>,
    
    pub sample: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotYet {
    
    NoStrings,
    
    NoGlyphs,
}

pub const SETTINGS: &[SettingRow] = &[
    SettingRow { code: "en", label: "English", native: "English", rtl: false, lang: Some(Lang::En), sample: "Interface language" },
    SettingRow { code: "zh", label: "Chinese", native: "中文", rtl: false, lang: None, sample: "界面语言" },
    SettingRow { code: "es", label: "Spanish", native: "Español", rtl: false, lang: Some(Lang::Es), sample: "Idioma de la interfaz" },
    SettingRow { code: "hi", label: "Hindi", native: "हिन्दी", rtl: false, lang: None, sample: "इंटरफ़ेस भाषा" },
    SettingRow { code: "fr", label: "French", native: "Français", rtl: false, lang: Some(Lang::Fr), sample: "Langue de l'interface" },
    SettingRow { code: "ar", label: "Arabic", native: "العربية", rtl: true, lang: Some(Lang::Ar), sample: "لغة الواجهة" },
    SettingRow { code: "bn", label: "Bengali", native: "বাংলা", rtl: false, lang: None, sample: "ইন্টারফেস ভাষা" },
    SettingRow { code: "pt", label: "Portuguese", native: "Português", rtl: false, lang: Some(Lang::Pt), sample: "Idioma da interface" },
    SettingRow { code: "ru", label: "Russian", native: "Русский", rtl: false, lang: Some(Lang::Ru), sample: "Язык интерфейса" },
    SettingRow { code: "ur", label: "Urdu", native: "اردو", rtl: true, lang: None, sample: "زبانِ رابطہ" },
    SettingRow { code: "de", label: "German", native: "Deutsch", rtl: false, lang: Some(Lang::De), sample: "Sprache der Oberfläche" },
    SettingRow { code: "tr", label: "Turkish", native: "Türkçe", rtl: false, lang: Some(Lang::Tr), sample: "Arayüz dili" },
    SettingRow { code: "uk", label: "Ukrainian", native: "Українська", rtl: false, lang: Some(Lang::Uk), sample: "Мова інтерфейсу" },
    SettingRow { code: "fa", label: "Persian", native: "فارسی", rtl: true, lang: Some(Lang::Fa), sample: "زبان رابط" },
];

impl SettingRow {
    
    pub fn state(&self, cover: bool) -> Result<Lang, NotYet> {
        
        if !cover {
            Err(NotYet::NoGlyphs)
        } else {
            match self.lang {
                None => Err(NotYet::NoStrings),
                Some(l) => Ok(l),
            }
        }
    }
}

impl Lang {
    
    pub fn from_env() -> Lang {
        let want = std::env::var("SIGHA_UI_LANG").unwrap_or_default();
        Lang::resolve(&want)
    }

    pub fn resolve(want: &str) -> Lang {
        let want = want.trim().replace('_', "-").to_lowercase();
        ALL.iter()
            .find(|l| want == l.code || want.starts_with(&format!("{}-", l.code)))
            .map(|l| l.lang)
            .unwrap_or(Lang::En)
    }

    pub fn info(self) -> &'static LangInfo {
        ALL.iter()
            .find(|l| l.lang == self)
            .expect("every Lang is in ALL")
    }

    pub fn rtl(self) -> bool {
        self.info().rtl
    }
}

#[derive(Clone, Copy)]
pub enum Noun {
    Object,
    Entry,
    ReplacementChar,
    Chunk,
    BadChunk,
    File,
    Format,
    Block,
    Path,
}

pub fn counted(lang: Lang, noun: Noun, n: usize) -> String {
    match lang {
        Lang::En => {
            let (one, many) = match noun {
                Noun::Object => ("object", "objects"),
                Noun::Entry => ("entry", "entries"),
                Noun::ReplacementChar => ("unreadable character", "unreadable characters"),
                Noun::Chunk => ("chunk", "chunks"),
                Noun::BadChunk => ("unreadable chunk", "unreadable chunks"),
                Noun::File => ("file", "files"),
                Noun::Format => ("format", "formats"),
                Noun::Block => ("block", "blocks"),
                Noun::Path => ("path", "paths"),
            };
            format!("{} {}", num(lang, n), if n == 1 { one } else { many })
        }
        Lang::Ar => {
            
            let f: [&str; 4] = match noun {
                Noun::Object => ["كائن واحد", "كائنان", "كائنات", "كائناً"],
                Noun::Entry => ["مدخل واحد", "مدخلان", "مداخل", "مدخلاً"],
                Noun::ReplacementChar => ["حرف واحد", "حرفين", "حروف", "حرفاً"],
                Noun::Chunk => ["مقطع واحد", "مقطعان", "مقاطع", "مقطعاً"],
                Noun::BadChunk => ["مقطع تالف واحد", "مقطعان تالفان", "مقاطع تالفة", "مقطعاً تالفاً"],
                Noun::File => ["ملف واحد", "ملفان", "ملفات", "ملفاً"],
                Noun::Format => ["صيغة واحدة", "صيغتان", "صيغ", "صيغةً"],
                Noun::Block => ["كتلة واحدة", "كتلتان", "كتل", "كتلةً"],
                Noun::Path => ["مسار واحد", "مساران", "مسارات", "مساراً"],
            };
            match n {
                1 => f[0].to_string(),
                2 => f[1].to_string(),
                3..=10 => format!("{} {}", num(lang, n), f[2]),
                _ => format!("{} {}", num(lang, n), f[3]),
            }
        }
        Lang::Pt => {
            let (one, many) = match noun {
                Noun::Object => ("objeto", "objetos"),
                Noun::Entry => ("entrada", "entradas"),
                Noun::ReplacementChar => ("caractere ilegível", "caracteres ilegíveis"),
                Noun::Chunk => ("trecho", "trechos"),
                Noun::BadChunk => ("trecho ilegível", "trechos ilegíveis"),
                Noun::File => ("arquivo", "arquivos"),
                Noun::Format => ("formato", "formatos"),
                Noun::Block => ("bloco", "blocos"),
                Noun::Path => ("caminho", "caminhos"),
            };
            format!("{} {}", num(lang, n), if n == 1 { one } else { many })
        }
        Lang::Fr => {
            let (one, many) = match noun {
                Noun::Object => ("objet", "objets"),
                Noun::Entry => ("entrée", "entrées"),
                Noun::ReplacementChar => ("caractère illisible", "caractères illisibles"),
                Noun::Chunk => ("morceau", "morceaux"),
                Noun::BadChunk => ("morceau illisible", "morceaux illisibles"),
                Noun::File => ("fichier", "fichiers"),
                Noun::Format => ("format", "formats"),
                Noun::Block => ("bloc", "blocs"),
                Noun::Path => ("chemin", "chemins"),
            };
            two_forms(lang, n, one, many)
        }
        Lang::De => {
            let (one, many) = match noun {
                Noun::Object => ("Objekt", "Objekte"),
                Noun::Entry => ("Eintrag", "Einträge"),
                Noun::ReplacementChar => ("unlesbares Zeichen", "unlesbare Zeichen"),
                Noun::Chunk => ("Abschnitt", "Abschnitte"),
                Noun::BadChunk => ("unlesbarer Abschnitt", "unlesbare Abschnitte"),
                Noun::File => ("Datei", "Dateien"),
                Noun::Format => ("Format", "Formate"),
                Noun::Block => ("Block", "Blöcke"),
                Noun::Path => ("Pfad", "Pfade"),
            };
            two_forms(lang, n, one, many)
        }
        Lang::Es => {
            let (one, many) = match noun {
                Noun::Object => ("objeto", "objetos"),
                Noun::Entry => ("entrada", "entradas"),
                Noun::ReplacementChar => ("carácter ilegible", "caracteres ilegibles"),
                Noun::Chunk => ("fragmento", "fragmentos"),
                Noun::BadChunk => ("fragmento ilegible", "fragmentos ilegibles"),
                Noun::File => ("archivo", "archivos"),
                Noun::Format => ("formato", "formatos"),
                Noun::Block => ("bloque", "bloques"),
                Noun::Path => ("ruta", "rutas"),
            };
            two_forms(lang, n, one, many)
        }
        Lang::Tr => {
            
            let w = match noun {
                Noun::Object => "nesne",
                Noun::Entry => "kayıt",
                Noun::ReplacementChar => "okunamayan karakter",
                Noun::Chunk => "parça",
                Noun::BadChunk => "okunamayan parça",
                Noun::File => "dosya",
                Noun::Format => "biçim",
                Noun::Block => "blok",
                Noun::Path => "yol",
            };
            one_form(lang, n, w)
        }
        Lang::Fa => {
            
            let w = match noun {
                Noun::Object => "شیء",
                Noun::Entry => "ورودی",
                Noun::ReplacementChar => "نویسه ناخوانا",
                Noun::Chunk => "قطعه",
                Noun::BadChunk => "قطعه ناخوانا",
                Noun::File => "فایل",
                Noun::Format => "قالب",
                Noun::Block => "بلوک",
                Noun::Path => "مسیر",
            };
            one_form(lang, n, w)
        }
        Lang::Ru => {
            let (one, few, many) = match noun {
                Noun::Object => ("объект", "объекта", "объектов"),
                Noun::Entry => ("запись", "записи", "записей"),
                Noun::ReplacementChar => ("нечитаемый символ", "нечитаемых символа", "нечитаемых символов"),
                Noun::Chunk => ("фрагмент", "фрагмента", "фрагментов"),
                Noun::BadChunk => ("нечитаемый фрагмент", "нечитаемых фрагмента", "нечитаемых фрагментов"),
                Noun::File => ("файл", "файла", "файлов"),
                Noun::Format => ("формат", "формата", "форматов"),
                Noun::Block => ("блок", "блока", "блоков"),
                Noun::Path => ("путь", "пути", "путей"),
            };
            three_forms(lang, n, one, few, many)
        }
        Lang::Uk => {
            let (one, few, many) = match noun {
                Noun::Object => ("об'єкт", "об'єкта", "об'єктів"),
                Noun::Entry => ("запис", "записи", "записів"),
                Noun::ReplacementChar => ("нечитабельний символ", "нечитабельні символи", "нечитабельних символів"),
                Noun::Chunk => ("фрагмент", "фрагменти", "фрагментів"),
                Noun::BadChunk => ("нечитабельний фрагмент", "нечитабельні фрагменти", "нечитабельних фрагментів"),
                Noun::File => ("файл", "файли", "файлів"),
                Noun::Format => ("формат", "формати", "форматів"),
                Noun::Block => ("блок", "блоки", "блоків"),
                Noun::Path => ("шлях", "шляхи", "шляхів"),
            };
            three_forms(lang, n, one, few, many)
        }
    }
}

pub fn skipped_line(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{} skipped", counted(lang, Noun::Path, n)),
        Lang::Ar => match n {
            1 => "تم تخطي مسار واحد".to_string(),
            2 => "تم تخطي مساران".to_string(),
            _ => format!("تم تخطي {}", counted(lang, Noun::Path, n)),
        },
        
        Lang::Pt => two_forms(lang, n, "caminho ignorado", "caminhos ignorados"),
        Lang::Fr => two_forms(lang, n, "chemin ignoré", "chemins ignorés"),
        Lang::De => two_forms(lang, n, "Pfad übersprungen", "Pfade übersprungen"),
        Lang::Es => two_forms(lang, n, "ruta omitida", "rutas omitidas"),
        Lang::Tr => one_form(lang, n, "yol atlandı"),
        Lang::Fa => one_form(lang, n, "مسیر نادیده گرفته شد"),
        Lang::Ru => three_forms(lang, n, "путь пропущен", "пути пропущено", "путей пропущено"),
        Lang::Uk => three_forms(lang, n, "шлях пропущено", "шляхи пропущено", "шляхів пропущено"),
    }
}

pub fn hidden_line(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{} hidden", counted(lang, Noun::File, n)),
        Lang::Ar => match n {
            1 => "ملف واحد مخفي".to_string(),
            2 => "ملفان مخفيان".to_string(),
            3..=10 => format!("{} ملفات مخفية", crate::strings::num(lang, n)),
            _ => format!("{} ملفًا مخفيًا", crate::strings::num(lang, n)),
        },
        Lang::Pt => two_forms(lang, n, "arquivo oculto", "arquivos ocultos"),
        Lang::Fr => two_forms(lang, n, "fichier masqué", "fichiers masqués"),
        Lang::De => two_forms(lang, n, "Datei versteckt", "Dateien versteckt"),
        Lang::Es => two_forms(lang, n, "archivo oculto", "archivos ocultos"),
        Lang::Tr => one_form(lang, n, "dosya gizli"),
        Lang::Fa => one_form(lang, n, "پرونده پنهان"),
        Lang::Ru => three_forms(lang, n, "файл скрыт", "файла скрыто", "файлов скрыто"),
        Lang::Uk => three_forms(lang, n, "файл приховано", "файли приховано", "файлів приховано"),
    }
}

struct StageWords {
    reading: &'static str,
    cleaning: &'static str,
    recognizing: &'static str,
    assembling: &'static str,
    
    encoding: &'static str,
    page: &'static str,
    of: &'static str,
}

fn stage_words(lang: Lang) -> StageWords {
    match lang {
        Lang::En => StageWords {
            reading: "reading input",
            cleaning: "cleaning up the image",
            recognizing: "recognizing text",
            assembling: "assembling text",
            encoding: "encoding",
            page: "page",
            of: "of",
        },
        Lang::Ar => StageWords {
            reading: "قراءة الملف",
            cleaning: "تنظيف الصورة",
            recognizing: "التعرف على النص",
            assembling: "تجميع النص",
            encoding: "ترميز النص",
            page: "صفحة",
            of: "من",
        },
        Lang::Pt => StageWords {
            reading: "lendo a entrada",
            cleaning: "limpando a imagem",
            recognizing: "reconhecendo o texto",
            assembling: "montando o texto",
            encoding: "codificando o texto",
            page: "página",
            of: "de",
        },
        Lang::Fr => StageWords {
            reading: "lecture du fichier",
            cleaning: "nettoyage de l'image",
            recognizing: "reconnaissance du texte",
            assembling: "assemblage du texte",
            encoding: "encodage du texte",
            page: "page",
            of: "sur",
        },
        Lang::De => StageWords {
            reading: "Eingabe wird gelesen",
            cleaning: "Bild wird bereinigt",
            recognizing: "Text wird erkannt",
            assembling: "Text wird zusammengesetzt",
            encoding: "Text wird kodiert",
            page: "Seite",
            of: "von",
        },
        Lang::Es => StageWords {
            reading: "leyendo la entrada",
            cleaning: "limpiando la imagen",
            recognizing: "reconociendo el texto",
            assembling: "ensamblando el texto",
            encoding: "codificando el texto",
            page: "página",
            of: "de",
        },
        Lang::Tr => StageWords {
            reading: "girdi okunuyor",
            cleaning: "görüntü temizleniyor",
            recognizing: "metin tanınıyor",
            assembling: "metin birleştiriliyor",
            encoding: "metin kodlanıyor",
            page: "sayfa",
            of: "/",
        },
        Lang::Ru => StageWords {
            reading: "чтение входного файла",
            cleaning: "очистка изображения",
            recognizing: "распознавание текста",
            assembling: "сборка текста",
            encoding: "кодирование текста",
            page: "страница",
            of: "из",
        },
        Lang::Uk => StageWords {
            reading: "читання вхідного файлу",
            cleaning: "очищення зображення",
            recognizing: "розпізнавання тексту",
            assembling: "збирання тексту",
            encoding: "кодування тексту",
            page: "сторінка",
            of: "з",
        },
        Lang::Fa => StageWords {
            reading: "خواندن ورودی",
            cleaning: "پاک‌سازی تصویر",
            recognizing: "تشخیص متن",
            assembling: "ترکیب متن",
            encoding: "رمزگذاری متن",
            page: "صفحه",
            of: "از",
        },
    }
}

pub fn stage_line(lang: Lang, st: fileconv::progress::Stage) -> Option<String> {
    use fileconv::progress::Stage;
    let w = stage_words(lang);
    Some(match st {
        Stage::None => return None,
        Stage::Reading => w.reading.to_string(),
        Stage::Cleaning => w.cleaning.to_string(),
        Stage::Recognizing => w.recognizing.to_string(),
        Stage::Assembling => w.assembling.to_string(),
        
        Stage::Encoding => w.encoding.to_string(),
        
        Stage::Page { n, of } => match lang {
            Lang::Ar => format!("{} {} {} {}", w.page, num(lang, n), w.of, num(lang, of)),
            Lang::En | Lang::Fr | Lang::De | Lang::Es | Lang::Tr | Lang::Ru | Lang::Uk | Lang::Fa | Lang::Pt => {
                format!("{} {} {} {}", w.page, n, w.of, of)
            }
        },
    })
}

struct SizeWords {
    b: &'static str,
    kb: &'static str,
    mb: &'static str,
    sep: char,
}

fn size_words(lang: Lang) -> SizeWords {
    match lang {
        Lang::En => SizeWords { b: "B", kb: "KB", mb: "MB", sep: '.' },
        Lang::Ar => SizeWords { b: "ب", kb: "ك.ب", mb: "م.ب", sep: '٫' },
        Lang::Fr => SizeWords { b: "o", kb: "ko", mb: "Mo", sep: ',' },
        Lang::De => SizeWords { b: "B", kb: "kB", mb: "MB", sep: ',' },
        Lang::Es => SizeWords { b: "B", kb: "KB", mb: "MB", sep: ',' },
        Lang::Tr => SizeWords { b: "B", kb: "KB", mb: "MB", sep: ',' },
        Lang::Ru => SizeWords { b: "Б", kb: "КБ", mb: "МБ", sep: ',' },
        Lang::Uk => SizeWords { b: "Б", kb: "КБ", mb: "МБ", sep: ',' },
        Lang::Fa => SizeWords { b: "ب", kb: "ک.ب", mb: "م.ب", sep: '٫' },
        Lang::Pt => SizeWords { b: "B", kb: "KB", mb: "MB", sep: ',' },
    }
}

pub fn size_text(lang: Lang, bytes: u64) -> String {
    let w = size_words(lang);
    let (n, unit) = if bytes < 1024 {
        sigha_base::law!(limits, unclassified);
        (bytes.to_string(), w.b)
    } else if bytes < 1024 * 1024 {
        sigha_base::law!(limits, unclassified);
        (format!("{}", (bytes + 512) / 1024), w.kb)
    } else {
        let tenths = (bytes * 10 + 524_288) / 1_048_576;
        (format!("{}{}{}", tenths / 10, w.sep, tenths % 10), w.mb)
    };
    
    let n = digits_in(lang, &n);
    format!("{n} {unit}")
}

fn two_forms(lang: Lang, n: usize, one: &str, many: &str) -> String {
    format!("{} {}", num(lang, n), if n == 1 { one } else { many })
}

fn one_form(lang: Lang, n: usize, word: &str) -> String {
    format!("{} {}", num(lang, n), word)
}

fn three_forms(lang: Lang, n: usize, one: &str, few: &str, many: &str) -> String {
    let (tens, hundreds) = (n % 10, n % 100);
    let word = if tens == 1 && hundreds != 11 {
        one
    } else if (2..=4).contains(&tens) && !(12..=14).contains(&hundreds) {
        few
    } else {
        many
    };
    format!("{} {}", num(lang, n), word)
}

/// Digits belong to the language they are written in: interface chrome uses the
/// numerals of the interface language, and a previewed document keeps whatever
/// digits the document itself contains, because a preview that rewrites its
/// digits is a preview that lies about the file.
pub(crate) fn num(lang: Lang, n: usize) -> String {
    digits_in(lang, &n.to_string())
}

fn digits_in(lang: Lang, s: &str) -> String {
    let base = match lang {
        Lang::Ar => '\u{660}',
        Lang::Fa => '\u{6f0}',
        Lang::En | Lang::Fr | Lang::De | Lang::Es | Lang::Tr | Lang::Ru | Lang::Uk | Lang::Pt => {
            return s.to_string()
        }
    };
    s.chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_u32(base as u32 + d).unwrap_or(c),
            None => c,
        })
        .collect()
}

fn format_name(lang: Lang, kind_or_ext: &str) -> String {
    match (lang, kind_or_ext) {
        (Lang::Ar, "image") => "صورة".to_string(),
        (Lang::En, "image") => "image".to_string(),
        (Lang::Fr, "image") => "image".to_string(),
        (Lang::De, "image") => "Bild".to_string(),
        (Lang::Es, "image") => "imagen".to_string(),
        (Lang::Tr, "image") => "görüntü".to_string(),
        (Lang::Fa, "image") => "تصویر".to_string(),
        (Lang::Ru, "image") => "изображение".to_string(),
        (Lang::Uk, "image") => "зображення".to_string(),
        (_, other) => other.trim_start_matches('.').to_uppercase(),
    }
}

/// The sentence the window draws for a warning. Warnings are English only: one
/// text per warning, kept beside the warning itself, and the interface language
/// does not change it. The language stays in the signature so no caller has to
/// know that, and so a translation can be added here without touching them.
pub fn warning_words(_lang: Lang, w: &fileconv::formats::warn::Warning) -> String {
    w.text()
}

fn source_name<'a>(ext: &'a str, kind: &'a str) -> &'a str {
    if fileconv::kind_of(ext) == kind {
        ext
    } else {
        kind
    }
}

pub fn refusal_words(lang: Lang, kind: &fileconv::RefusalKind) -> String {
    use fileconv::RefusalKind as R;
    match (lang, kind) {
        (Lang::Pt, R::InputNotFound) => "O arquivo não está lá. Nada foi escrito.".into(),
        (Lang::Pt, R::Unidentified { name_ext }) => format!(
            "O conteúdo não é um formato que esta versão conhece, e o nome (.{name_ext}) também não. Nada foi escrito."
        ),
        (Lang::Pt, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "Converter {} para {} ainda não está disponível. Nada foi escrito.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Pt, R::EmptyDocument) => "O arquivo não tem nada para converter.".into(),
        (Lang::Pt, R::NoTextFound) => {
            "Nenhum texto foi encontrado no arquivo. Se for uma digitalização, ele precisa de reconhecimento de texto (OCR).".into()
        }
        (Lang::Pt, R::ToolMissing { tool }) => format!(
            "Esta conversão precisa de {tool}, e ele não está instalado nesta máquina. Nada foi escrito."
        ),
        (Lang::Pt, R::LanguageDataMissing { lang }) => format!(
            "Os dados de idioma do OCR para {lang} não estão instalados, então nada foi lido."
        ),
        (Lang::Pt, R::Unreadable { kind }) => format!(
            "O arquivo não pôde ser lido como {}. Ele pode estar danificado, ou não ser o que o nome diz.",
            format_name(lang, kind)
        ),
        (Lang::Pt, R::WriteFailed) => {
            "O resultado não pôde ser escrito. Verifique se a pasta aceita escrita e tem espaço.".into()
        }
        (Lang::Pt, R::RepairFailed { inner, .. }) => format!(
            "Nada foi convertido. O arquivo em si foi reparado e é legível; a cópia reparada foi salva. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Pt, R::ConverterStopped { path }) => {
            format!("O conversor parou enquanto trabalhava em {path}. Nada foi escrito.")
        }
        (Lang::Pt, R::Failed) => "A conversão parou antes de terminar.".into(),
        (Lang::En, R::InputNotFound) => "The file is not there. Nothing was written.".into(),
        (Lang::Ar, R::InputNotFound) => "الملف غير موجود. لم يُكتب شيء.".into(),
        (Lang::Fr, R::InputNotFound) => "Le fichier n'est pas là. Rien n'a été écrit.".into(),
        (Lang::De, R::InputNotFound) => "Die Datei ist nicht da. Es wurde nichts geschrieben.".into(),
        (Lang::Es, R::InputNotFound) => "El archivo no está. No se escribió nada.".into(),
        (Lang::Tr, R::InputNotFound) => "Dosya yok. Hiçbir şey yazılmadı.".into(),
        (Lang::Ru, R::InputNotFound) => "Файла нет. Ничего не записано.".into(),
        (Lang::Uk, R::InputNotFound) => "Файлу немає. Нічого не записано.".into(),
        (Lang::Fa, R::InputNotFound) => "پرونده وجود ندارد. چیزی نوشته نشد.".into(),
        (Lang::En, R::Unidentified { name_ext }) => format!(
            "The content is not a format this build knows, and neither is the name (.{name_ext}). Nothing was written."
        ),
        (Lang::Ar, R::Unidentified { name_ext }) => format!(
            "محتوى الملف ليس صيغة معروفة، واسمه (.{name_ext}) لا يدل على صيغة نعرفها. لم يُكتب شيء."
        ),
        (Lang::Fr, R::Unidentified { name_ext }) => format!(
            "Le contenu n'est pas un format que cette version connaît, et le nom (.{name_ext}) non plus. Rien n'a été écrit."
        ),
        (Lang::De, R::Unidentified { name_ext }) => format!(
            "Der Inhalt ist kein Format, das dieser Build kennt, und der Name (.{name_ext}) auch nicht. Es wurde nichts geschrieben."
        ),
        (Lang::Es, R::Unidentified { name_ext }) => format!(
            "El contenido no es un formato que esta compilación conozca, y el nombre (.{name_ext}) tampoco. No se escribió nada."
        ),
        (Lang::Tr, R::Unidentified { name_ext }) => format!(
            "İçerik bu derlemenin bildiği bir biçim değil, adı (.{name_ext}) da değil. Hiçbir şey yazılmadı."
        ),
        (Lang::Ru, R::Unidentified { name_ext }) => format!(
            "Содержимое — не формат, который знает эта сборка, и имя (.{name_ext}) тоже. Ничего не записано."
        ),
        (Lang::Uk, R::Unidentified { name_ext }) => format!(
            "Вміст — не формат, який знає ця збірка, і ім'я (.{name_ext}) теж. Нічого не записано."
        ),
        (Lang::Fa, R::Unidentified { name_ext }) => format!(
            "محتوا قالبی شناخته‌شده برای این نسخه نیست و نام (.{name_ext}) هم نیست. چیزی نوشته نشد."
        ),
        (Lang::En, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "Converting {} to {} is not available yet. Nothing was written.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Ar, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "التحويل من {} إلى {} غير متاح بعد. لم يُكتب شيء.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Fr, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "La conversion de {} en {} n'est pas encore disponible. Rien n'a été écrit.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::De, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "Die Konvertierung von {} nach {} ist noch nicht verfügbar. Es wurde nichts geschrieben.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Es, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "La conversión de {} a {} aún no está disponible. No se escribió nada.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Tr, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "{} biçiminden {} biçimine dönüştürme henüz yok. Hiçbir şey yazılmadı.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Ru, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "Конвертация из {} в {} пока недоступна. Ничего не записано.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Uk, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "Конвертація з {} у {} поки недоступна. Нічого не записано.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::Fa, R::NotImplemented { from_ext, from_kind, to_ext }) => format!(
            "تبدیل از {} به {} هنوز در دسترس نیست. چیزی نوشته نشد.",
            format_name(lang, source_name(from_ext, from_kind)),
            format_name(lang, to_ext)
        ),
        (Lang::En, R::EmptyDocument) => "The file has nothing in it to convert.".into(),
        (Lang::Ar, R::EmptyDocument) => "الملف فارغ، فلا شيء فيه للتحويل.".into(),
        (Lang::Fr, R::EmptyDocument) => "Le fichier ne contient rien à convertir.".into(),
        (Lang::De, R::EmptyDocument) => "Die Datei enthält nichts zum Konvertieren.".into(),
        (Lang::Es, R::EmptyDocument) => "El archivo no contiene nada que convertir.".into(),
        (Lang::Tr, R::EmptyDocument) => "Dosyada dönüştürülecek bir şey yok.".into(),
        (Lang::Ru, R::EmptyDocument) => "В файле нет ничего, что можно конвертировать.".into(),
        (Lang::Uk, R::EmptyDocument) => "У файлі немає нічого, що можна конвертувати.".into(),
        (Lang::Fa, R::EmptyDocument) => "پرونده چیزی برای تبدیل ندارد.".into(),
        (Lang::En, R::NoTextFound) => {
            "No text was found in the file. If it is a scan, it needs text recognition (OCR).".into()
        }
        (Lang::Ar, R::NoTextFound) => {
            "لم يُعثر على نص في الملف. إن كان ممسوحاً ضوئياً فهو يحتاج إلى قراءة الحروف (OCR).".into()
        }
        (Lang::Fr, R::NoTextFound) => {
            "Aucun texte trouvé dans le fichier. S'il s'agit d'un scan, il faut la reconnaissance de texte (OCR).".into()
        }
        (Lang::De, R::NoTextFound) => {
            "In der Datei wurde kein Text gefunden. Wenn es ein Scan ist, braucht er Texterkennung (OCR).".into()
        }
        (Lang::Es, R::NoTextFound) => {
            "No se encontró texto en el archivo. Si es un escaneo, necesita reconocimiento de texto (OCR).".into()
        }
        (Lang::Tr, R::NoTextFound) => {
            "Dosyada metin bulunamadı. Taramaysa metin tanıma (OCR) gerekir.".into()
        }
        (Lang::Ru, R::NoTextFound) => {
            "В файле не найден текст. Если это скан, нужно распознавание текста (OCR).".into()
        }
        (Lang::Uk, R::NoTextFound) => {
            "У файлі не знайдено тексту. Якщо це скан, потрібне розпізнавання тексту (OCR).".into()
        }
        (Lang::Fa, R::NoTextFound) => {
            "متنی در پرونده یافت نشد. اگر اسکن است، به تشخیص متن (OCR) نیاز دارد.".into()
        }
        (Lang::En, R::ToolMissing { tool }) => format!(
            "This conversion needs {tool}, and it is not installed on this machine. Nothing was written."
        ),
        (Lang::Ar, R::ToolMissing { tool }) => format!(
            "هذا التحويل يحتاج إلى أداة {tool}، وهي غير مثبتة على هذا الجهاز. لم يُكتب شيء."
        ),
        (Lang::Fr, R::ToolMissing { tool }) => format!(
            "Cette conversion nécessite {tool}, qui n'est pas installé sur cette machine. Rien n'a été écrit."
        ),
        (Lang::De, R::ToolMissing { tool }) => format!(
            "Diese Konvertierung braucht {tool}, und es ist auf diesem Rechner nicht installiert. Es wurde nichts geschrieben."
        ),
        (Lang::Es, R::ToolMissing { tool }) => format!(
            "Esta conversión necesita {tool}, y no está instalado en esta máquina. No se escribió nada."
        ),
        (Lang::Tr, R::ToolMissing { tool }) => format!(
            "Bu dönüştürme {tool} gerektiriyor ve bu makinede kurulu değil. Hiçbir şey yazılmadı."
        ),
        (Lang::Ru, R::ToolMissing { tool }) => format!(
            "Для этой конвертации нужен {tool}, а он не установлен на этом компьютере. Ничего не записано."
        ),
        (Lang::Uk, R::ToolMissing { tool }) => format!(
            "Для цієї конвертації потрібен {tool}, а він не встановлений на цьому комп'ютері. Нічого не записано."
        ),
        (Lang::Fa, R::ToolMissing { tool }) => format!(
            "این تبدیل به {tool} نیاز دارد و روی این دستگاه نصب نیست. چیزی نوشته نشد."
        ),
        (Lang::En, R::LanguageDataMissing { lang }) => format!(
            "The OCR language data for {lang} is not installed, so nothing was read."
        ),
        (Lang::Ar, R::LanguageDataMissing { .. }) => {
            "بيانات لغة التعرّف الضوئي غير مثبتة، فلم يُقرأ شيء.".into()
        }
        (Lang::Fr, R::LanguageDataMissing { lang }) => format!(
            "Les données de langue {lang} pour la reconnaissance de texte ne sont pas installées, rien n'a été lu."
        ),
        (Lang::De, R::LanguageDataMissing { lang }) => format!(
            "Die Sprachdaten {lang} für die Texterkennung fehlen, es wurde nichts gelesen."
        ),
        (Lang::Es, R::LanguageDataMissing { lang }) => format!(
            "Faltan los datos de idioma {lang} para el reconocimiento de texto, no se leyó nada."
        ),
        (Lang::Tr, R::LanguageDataMissing { lang }) => format!(
            "Metin tanıma için {lang} dil verisi kurulu değil, hiçbir şey okunmadı."
        ),
        (Lang::Ru, R::LanguageDataMissing { lang }) => format!(
            "Данные языка {lang} для распознавания текста не установлены, ничего не прочитано."
        ),
        (Lang::Uk, R::LanguageDataMissing { lang }) => format!(
            "Дані мови {lang} для розпізнавання тексту не встановлені, нічого не прочитано."
        ),
        (Lang::Fa, R::LanguageDataMissing { lang }) => format!(
            "داده‌های زبان {lang} برای تشخیص متن نصب نیست و چیزی خوانده نشد."
        ),
        (Lang::En, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "The bytes are {format}, which this build recognises and does not read yet. Nothing was written."
        ),
        (Lang::Ar, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "البايتات تدل على {format}، وهذه النسخة تتعرف عليه ولا تقرأه بعد. لم يُكتب شيء."
        ),
        (Lang::Fr, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Les octets sont du {format}, que cette version reconnaît et ne lit pas encore. Rien n'a été écrit."
        ),
        (Lang::De, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Die Bytes sind {format}, das dieser Build erkennt und noch nicht liest. Es wurde nichts geschrieben."
        ),
        (Lang::Es, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Los bytes son {format}, que esta compilación reconoce y todavía no lee. No se escribió nada."
        ),
        (Lang::Tr, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Baytlar {format}; bu derleme onu tanıyor ama henüz okumuyor. Hiçbir şey yazılmadı."
        ),
        (Lang::Ru, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Байты — это {format}; эта сборка распознаёт его, но пока не читает. Ничего не записано."
        ),
        (Lang::Uk, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Байти — це {format}; ця збірка розпізнає його, але поки не читає. Нічого не записано."
        ),
        (Lang::Fa, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "بایت‌ها {format} هستند؛ این نسخه آن را می‌شناسد ولی هنوز نمی‌خواند. چیزی نوشته نشد."
        ),
        (Lang::Pt, R::RecognisedNotCarried { format, name_ext: _ }) => format!(
            "Os bytes são {format}, que esta versão reconhece e ainda não lê. Nada foi escrito."
        ),
        (Lang::En, R::Unreadable { kind }) => format!(
            "The file could not be read as {}. It may be damaged, or not what its name says.",
            format_name(lang, kind)
        ),
        (Lang::Ar, R::Unreadable { kind }) => format!(
            "تعذرت قراءة الملف كـ {}. قد يكون تالفاً أو من صيغة أخرى.",
            format_name(lang, kind)
        ),
        (Lang::Fr, R::Unreadable { kind }) => format!(
            "Le fichier n'a pas pu être lu comme {}. Il est peut-être endommagé, ou pas ce que son nom indique.",
            format_name(lang, kind)
        ),
        (Lang::De, R::Unreadable { kind }) => format!(
            "Die Datei konnte nicht als {} gelesen werden. Sie ist vielleicht beschädigt oder nicht das, was ihr Name sagt.",
            format_name(lang, kind)
        ),
        (Lang::Es, R::Unreadable { kind }) => format!(
            "No se pudo leer el archivo como {}. Puede estar dañado o no ser lo que dice su nombre.",
            format_name(lang, kind)
        ),
        (Lang::Tr, R::Unreadable { kind }) => format!(
            "Dosya {} olarak okunamadı. Bozuk olabilir ya da adının söylediği şey olmayabilir.",
            format_name(lang, kind)
        ),
        (Lang::Ru, R::Unreadable { kind }) => format!(
            "Файл не удалось прочитать как {}. Возможно, он повреждён или не соответствует имени.",
            format_name(lang, kind)
        ),
        (Lang::Uk, R::Unreadable { kind }) => format!(
            "Файл не вдалося прочитати як {}. Можливо, він пошкоджений або не відповідає імені.",
            format_name(lang, kind)
        ),
        (Lang::Fa, R::Unreadable { kind }) => format!(
            "پرونده به‌عنوان {} خوانده نشد. ممکن است خراب باشد یا همان چیزی نباشد که نامش می‌گوید.",
            format_name(lang, kind)
        ),
        (Lang::En, R::WriteFailed) => {
            "The result could not be written. Check that the folder can be written to and has room.".into()
        }
        (Lang::Ar, R::WriteFailed) => {
            "تعذرت كتابة الملف الناتج. تأكد أن المجلد يقبل الكتابة وفيه مساحة.".into()
        }
        (Lang::Fr, R::WriteFailed) => {
            "Le résultat n'a pas pu être écrit. Vérifiez que le dossier est accessible en écriture et qu'il a de la place.".into()
        }
        (Lang::De, R::WriteFailed) => {
            "Das Ergebnis konnte nicht geschrieben werden. Prüfen Sie, ob der Ordner beschreibbar ist und Platz hat.".into()
        }
        (Lang::Es, R::WriteFailed) => {
            "No se pudo escribir el resultado. Comprueba que la carpeta permita escribir y tenga espacio.".into()
        }
        (Lang::Tr, R::WriteFailed) => {
            "Sonuç yazılamadı. Klasörün yazılabilir olduğundan ve yer olduğundan emin olun.".into()
        }
        (Lang::Ru, R::WriteFailed) => {
            "Не удалось записать результат. Проверьте, что в папку можно писать и в ней есть место.".into()
        }
        (Lang::Uk, R::WriteFailed) => {
            "Не вдалося записати результат. Перевірте, що в теку можна писати і в ній є місце.".into()
        }
        (Lang::Fa, R::WriteFailed) => {
            "نتیجه نوشته نشد. بررسی کنید که پوشه قابل نوشتن است و فضا دارد.".into()
        }
        // The order is the person's question, in the order they ask it: the
        // conversion produced nothing, the file itself is repaired and readable,
        // the copy is saved, and only then why the conversion stopped. The copy
        // path is not in this sentence: the window keeps the repaired copy in
        // its own record and shows the path from there, and a path written here
        // would be a second one.
        (Lang::En, R::RepairFailed { inner, .. }) => format!(
            "Nothing was converted. The file itself was repaired, so it is readable, and the repaired copy was saved. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Ar, R::RepairFailed { inner, .. }) => format!(
            "لم يُحوَّل شيء. أُصلح الملف نفسه فصار مقروءًا، وحُفظت النسخة المُصلَحة. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Fr, R::RepairFailed { inner, .. }) => format!(
            "Rien n'a été converti. Le fichier lui-même a été réparé et il est lisible ; la copie réparée a été enregistrée. {}",
            refusal_words(lang, inner)
        ),
        (Lang::De, R::RepairFailed { inner, .. }) => format!(
            "Es wurde nichts umgewandelt. Die Datei selbst wurde repariert und ist lesbar; die reparierte Kopie wurde gespeichert. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Es, R::RepairFailed { inner, .. }) => format!(
            "No se convirtió nada. El archivo en sí se reparó y es legible; la copia reparada quedó guardada. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Tr, R::RepairFailed { inner, .. }) => format!(
            "Hiçbir şey dönüştürülmedi. Dosyanın kendisi onarıldı ve okunabilir; onarılan kopya kaydedildi. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Ru, R::RepairFailed { inner, .. }) => format!(
            "Ничего не преобразовано. Сам файл исправлен и читается; исправленная копия сохранена. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Uk, R::RepairFailed { inner, .. }) => format!(
            "Нічого не перетворено. Сам файл виправлено, він читається; виправлену копію збережено. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Fa, R::RepairFailed { inner, .. }) => format!(
            "هیچ چیز تبدیل نشد. خود فایل تعمیر شد و خوانا است؛ نسخه تعمیرشده ذخیره شد. {}",
            refusal_words(lang, inner)
        ),
        // The order is the person's question, in the order they ask it: what
        // happened (nothing was converted), why (this folder refused the copy),
        // that the file is recoverable (it is repaired and readable), and what
        // to do about it. The folder is in the kind rather than in the refusal
        // text because this sentence is built from the kind, and a sentence that
        // names the file and hides the folder sends people to look at the file.
        (Lang::En, R::RepairNotWritten { folder, .. }) => format!(
            "Nothing was converted. The repaired copy could not be written into {folder}. The file itself is repaired and readable, so run it again with a folder you can write to."
        ),
        (Lang::Ar, R::RepairNotWritten { folder, .. }) => format!(
            "لم يُحوَّل شيء. تعذّر كتابة النسخة المُصلَحة في {folder}. الملف نفسه أُصلح وصار مقروءًا، فأعِد تشغيله بمجلد يمكنك الكتابة فيه."
        ),
        (Lang::Fr, R::RepairNotWritten { folder, .. }) => format!(
            "Rien n'a été converti. La copie réparée n'a pas pu être écrite dans {folder}. Le fichier lui-même est réparé et lisible : relancez-le vers un dossier où vous pouvez écrire."
        ),
        (Lang::De, R::RepairNotWritten { folder, .. }) => format!(
            "Es wurde nichts umgewandelt. Die reparierte Kopie konnte nicht in {folder} geschrieben werden. Die Datei selbst ist repariert und lesbar; führen Sie sie erneut in einen Ordner aus, in den Sie schreiben können."
        ),
        (Lang::Es, R::RepairNotWritten { folder, .. }) => format!(
            "No se convirtió nada. La copia reparada no se pudo escribir en {folder}. El archivo en sí está reparado y es legible; vuelve a ejecutarlo en una carpeta donde puedas escribir."
        ),
        (Lang::Tr, R::RepairNotWritten { folder, .. }) => format!(
            "Hiçbir şey dönüştürülmedi. Onarılan kopya {folder} içine yazılamadı. Dosyanın kendisi onarıldı ve okunabilir; yazabildiğiniz bir klasöre yeniden çalıştırın."
        ),
        (Lang::Ru, R::RepairNotWritten { folder, .. }) => format!(
            "Ничего не преобразовано. Исправленную копию не удалось записать в {folder}. Сам файл исправлен и читается; запустите его снова в папку, куда можно писать."
        ),
        (Lang::Uk, R::RepairNotWritten { folder, .. }) => format!(
            "Нічого не перетворено. Виправлену копію не вдалося записати в {folder}. Сам файл виправлено й він читається; запустіть його знову в теку, куди можна писати."
        ),
        (Lang::Fa, R::RepairNotWritten { folder, .. }) => format!(
            "هیچ چیز تبدیل نشد. نسخه تعمیرشده در {folder} نوشته نشد. خود فایل تعمیر شده و خوانا است؛ آن را دوباره در پوشهای که میتوانید در آن بنویسید اجرا کنید."
        ),
        (Lang::Pt, R::RepairNotWritten { folder, .. }) => format!(
            "Nada foi convertido. A cópia reparada não pôde ser escrita em {folder}. O arquivo em si está reparado e legível; execute-o de novo numa pasta onde você possa escrever."
        ),
        (Lang::En, R::ConverterStopped { path }) => {
            format!("The converter stopped while it was working on {path}. Nothing was written.")
        }
        (Lang::Ar, R::ConverterStopped { path }) => {
            format!("توقف التحويل أثناء العمل على {path}. لم يُكتب شيء.")
        }
        (Lang::Fr, R::ConverterStopped { path }) => {
            format!("Le convertisseur s'est arrêté pendant qu'il travaillait sur {path}. Rien n'a été écrit.")
        }
        (Lang::De, R::ConverterStopped { path }) => {
            format!("Die Umwandlung wurde bei der Arbeit an {path} abgebrochen. Es wurde nichts geschrieben.")
        }
        (Lang::Es, R::ConverterStopped { path }) => {
            format!("El conversor se detuvo mientras trabajaba en {path}. No se escribió nada.")
        }
        (Lang::Tr, R::ConverterStopped { path }) => {
            format!("Dönüşüm {path} üzerinde çalışırken durdu. Hiçbir şey yazılmadı.")
        }
        (Lang::Ru, R::ConverterStopped { path }) => {
            format!("Преобразователь остановился во время работы с {path}. Ничего не записано.")
        }
        (Lang::Uk, R::ConverterStopped { path }) => {
            format!("Перетворювач зупинився під час роботи з {path}. Нічого не записано.")
        }
        (Lang::Fa, R::ConverterStopped { path }) => {
            format!("تبدیل هنگام کار روی {path} متوقف شد. چیزی نوشته نشد.")
        }
        (Lang::En, R::Failed) => "The conversion stopped before it finished.".into(),
        (Lang::Ar, R::Failed) => "توقف التحويل قبل أن يكتمل.".into(),
        (Lang::Fr, R::Failed) => "La conversion s'est arrêtée avant la fin.".into(),
        (Lang::De, R::Failed) => "Die Konvertierung wurde vor dem Ende abgebrochen.".into(),
        (Lang::Es, R::Failed) => "La conversión se detuvo antes de terminar.".into(),
        (Lang::Tr, R::Failed) => "Dönüştürme bitmeden durdu.".into(),
        (Lang::Ru, R::Failed) => "Конвертация остановилась до завершения.".into(),
        (Lang::Uk, R::Failed) => "Конвертація зупинилася до завершення.".into(),
        (Lang::Fa, R::Failed) => "تبدیل پیش از پایان متوقف شد.".into(),
    }
}

pub struct S {
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) home_tab: &'static str,
    pub(crate) terminal: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) no_pty_console: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) actions: &'static str,
    pub(crate) open_files: &'static str,
    
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) open_files_header: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) add_selected: &'static str,
    pub(crate) up: &'static str,
    
    pub(crate) menu: [&'static str; 8],
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) start_title: &'static str,
    pub(crate) drop_here: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) paste_hint: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) paste_action: &'static str,
    pub(crate) paste_no_path: &'static str,
    pub(crate) paste_empty: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) or_pick: &'static str,
    
    pub(crate) page_of: &'static str,
    
    pub(crate) convert_word: &'static str,
    
    pub(crate) edit_word: &'static str,
    pub(crate) view_word: &'static str,
    
    pub(crate) info_word: &'static str,
    
    pub(crate) details_word: &'static str,
    
    pub(crate) save_word: &'static str,
    
    pub(crate) new_folder_word: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) rename_word: &'static str,

    pub(crate) new_file_word: &'static str,
    pub(crate) create_word: &'static str,
    pub(crate) name_word: &'static str,
    pub(crate) name_taken_word: &'static str,
    
    pub(crate) rep_xref: &'static str,
    pub(crate) rep_zip: &'static str,
    pub(crate) rep_jpeg: &'static str,
    pub(crate) rep_utf8: &'static str,
    pub(crate) rep_cp1256: &'static str,
    pub(crate) rep_utf16: &'static str,
    pub(crate) rep_png: &'static str,
    pub(crate) rep_png_dropped: &'static str,
    
    pub(crate) not_available: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) lang_arabic: &'static str,
    pub(crate) no_preview: &'static str,
    pub(crate) preview_loading: &'static str,
    
    pub(crate) unreadable: &'static str,
    pub(crate) err_path_missing: &'static str,
    pub(crate) err_path_unreadable: &'static str,
    
    pub(crate) not_found: &'static str,
    pub(crate) text_not_drawn: &'static str,
    
    pub(crate) unread_page_one: &'static str,
    pub(crate) unread_pages_two: &'static str,
    pub(crate) unread_pages_many: &'static str,
    pub(crate) pages_shown_of: &'static str,
    
    pub(crate) needs_password: &'static str,
    
    pub(crate) content_is_not: &'static str,
    
    pub(crate) repaired: &'static str,
    
    pub(crate) failed: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) ocr: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) ocr_off: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) ocr_on: &'static str,
    
    pub(crate) converting: &'static str,
    pub(crate) ready: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) back: &'static str,
    pub(crate) folder: &'static str,
    pub(crate) ready_add: &'static str,
    pub(crate) unsupported: &'static str,
    pub(crate) picker_header: &'static str,
    pub(crate) picker_auto: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) picker_manual: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) picker_not_detected: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) picker_none_yet: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) picker_uncertain: &'static str,
    
    pub(crate) picker_model_missing: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) picker_detected: &'static str,
    
    pub(crate) engine_header: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) engine_qari_sub: &'static str,
    
    pub(crate) picker_qari_no_models: &'static str,
    pub(crate) picker_qari_no_avx2: &'static str,
    pub(crate) picker_qari_not_x86: &'static str,
    
    pub(crate) picker_qari_arabic_only: &'static str,
    
    pub(crate) new_tab: &'static str,
    pub(crate) settings: &'static str,
    
    pub(crate) interface_language: &'static str,
    
    pub(crate) ui_lang_no_strings: &'static str,
    pub(crate) ui_lang_no_glyphs: &'static str,
    
    pub(crate) files_mode: &'static str,
    pub(crate) folders_mode: &'static str,
    pub(crate) open_folder: &'static str,
    pub(crate) empty_folder: &'static str,
    
    pub(crate) hidden_shown: &'static str,
    pub(crate) add_word: &'static str,
    pub(crate) cancel_word: &'static str,
    
    pub(crate) no_folder: &'static str,
    
    pub(crate) tabs: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) waiting: &'static str,
    pub(crate) done: &'static str,
    pub(crate) edit_saved: &'static str,
    pub(crate) edit_unsaved: &'static str,
    pub(crate) edit_nothing_to_undo: &'static str,
    pub(crate) edit_no_paragraph_join: &'static str,
    pub(crate) edit_refused: &'static str,
    pub(crate) edit_refused_position: &'static str,
    pub(crate) edit_select_first: &'static str,
}

pub static EN: S = S {
    home_tab: "Home",
    terminal: "Terminal",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Actions",
    open_files: "Open files",
    open_files_header: "Open files",
    add_selected: "Add selected",
    up: "Up",
    menu: [
        "Convert selection",
        "Add files",
        "Select all",
        "Clear selection",
        "Remove selected",
        "Clear list",
        "Home",
        "Close tab",
    ],
    start_title: "Start converting",
    drop_here: "Drop files here",
    paste_hint: "or paste with Ctrl+V",
    paste_action: "Paste",
    paste_no_path: "no file path on the clipboard",
    paste_empty: "the clipboard is empty",
    or_pick: "or pick a file from the list in the sidebar",
    page_of: "{} of {}",
    convert_word: "Convert",
    edit_word: "Edit",
    view_word: "View",
    info_word: "Info",
    details_word: "Show details",
    save_word: "Save",
    new_folder_word: "New folder",
    rename_word: "Rename",
    new_file_word: "New file",
    create_word: "Create",
    name_word: "Name",
    name_taken_word: "a file with that name is already here",
    rep_xref: "rebuilt xref, {} recovered",
    rep_zip: "rebuilt central directory, {} recovered",
    rep_jpeg: "closed a truncated tail with an end-of-image marker",
    rep_utf8: "Could not read some characters in the file (count: {}); a placeholder mark was put in their place.",
    rep_cp1256: "The file is not UTF-8. It was read as Windows-1256 Arabic, a guess ({} characters decoded).",
    rep_utf16: "The file is UTF-16 text, read as such ({} characters).",
    rep_png: "CRC recomputed on {}",
    rep_png_dropped: ", {} dropped",
    not_available: "Not available yet",
    lang_arabic: "Arabic",
    no_preview: "No preview for this file",
    preview_loading: "Preparing the preview",
    unreadable: "This file could not be read",
    err_path_missing: "This path does not exist",
    err_path_unreadable: "This folder cannot be read",
    not_found: "This file was not found",
    text_not_drawn: "Text not drawn",
        unread_page_one: "One page could not be read",
        unread_pages_two: "Two pages could not be read",
        unread_pages_many: "{} pages could not be read",
        pages_shown_of: "{} of {} pages shown",
        needs_password: "This file needs a password",
    content_is_not: "The content is {}, the name says .{}",
    repaired: "repaired",
    failed: "failed",
    ocr: "OCR",
    ocr_off: "off",
    ocr_on: "on",
    converting: "converting",
    ready: "ready",
    back: "Back",
    folder: "folder",
    ready_add: "ready",
    unsupported: "unsupported",
    picker_header: "OCR language",
    picker_auto: "Auto (detected)",
    picker_manual: "manual choice",
    picker_not_detected: "not detected yet — eng+ara will be used",
    picker_none_yet: "nothing detected yet",
    picker_uncertain: "Uncertain",
    picker_model_missing: "model not installed",
    picker_detected: "Detected",
    engine_header: "OCR engine",
    engine_qari_sub: "unverified: no test has run it, Arabic only",
    picker_qari_no_models: "no reader: Qari is unverified and this build ships no model",
    picker_qari_no_avx2: "this CPU lacks AVX2",
    picker_qari_not_x86: "needs an x86-64 CPU",
    picker_qari_arabic_only: "Qari is unverified and ships no model, so language choice is off",
    new_tab: "Start",
    settings: "Settings",
    interface_language: "Interface language",
    ui_lang_no_strings: "Not translated yet",
    ui_lang_no_glyphs: "The window cannot draw this script yet",
    files_mode: "Files",
    folders_mode: "Folders",
    open_folder: "Open folder",
    empty_folder: "This folder is empty",
    add_word: "Add",
    hidden_shown: "Showing hidden",
    cancel_word: "Cancel",
    no_folder: "No folder open",
    tabs: "Tabs",
    waiting: "Waiting",
    done: "Done",
    edit_saved: "saved",
    edit_unsaved: "unsaved edits",
    edit_nothing_to_undo: "nothing to undo",
    edit_no_paragraph_join: "this editor changes the text inside a paragraph; adding or joining paragraphs is not built yet, so the document is unchanged",
    edit_refused: "that edit would change more than the text it was asked to change, so the document is unchanged",
    edit_refused_position: "the editor could not find the text it was about to change, so nothing was changed; reopen the document and try again",
    edit_select_first: "select some text first, then ask for the style",
};

pub static AR: S = S {
    home_tab: "الرئيسية",
    terminal: "الطرفية",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "الإجراءات",
    open_files: "افتح ملفات",
    open_files_header: "الملفات المفتوحة",
    add_selected: "أضف المحدد",
    up: "أعلى",
    menu: [
        "تحويل المحدد",
        "إضافة ملفات",
        "تحديد الكل",
        "إلغاء التحديد",
        "إزالة المحدد",
        "مسح القائمة",
        "الرئيسية",
        "إغلاق التبويب",
    ],
    start_title: "ابدأ التحويل",
    drop_here: "اسحب الملفات هنا",
    paste_hint: "أو الصق بـ Ctrl+V",
    paste_action: "لصق",
    paste_no_path: "لا يوجد مسار ملف في الحافظة",
    paste_empty: "الحافظة فارغة",
    or_pick: "أو اختر ملفاً من قائمة الملفات في الشريط الجانبي",
    page_of: "{} من {}",
    convert_word: "تحويل",
    edit_word: "تعديل",
    view_word: "عرض",
    info_word: "معلومات",
    details_word: "إظهار التفاصيل",
    save_word: "حفظ",
    new_folder_word: "مجلد جديد",
    rename_word: "إعادة تسمية",
    new_file_word: "ملف جديد",
    create_word: "إنشاء",
    name_word: "الاسم",
    name_taken_word: "يوجد ملف بهذا الاسم هنا بالفعل",
    rep_xref: "أُعيد بناء جدول المراجع، واستُرجع {}",
    rep_zip: "أُعيد بناء فهرس الأرشيف، واستُرجع {}",
    rep_jpeg: "أُغلق ذيل مقطوع بعلامة نهاية الصورة",
    rep_utf8: "تعذّرت قراءة بعض الأحرف في الملف (العدد: {})، واستُبدلت بعلامة.",
    rep_cp1256: "الملف ليس بترميز UTF-8. قُرئ على أنه عربي بترميز Windows-1256، وهذا تخمين (عدد الأحرف: {}).",
    rep_utf16: "الملف نصّ بترميز UTF-16 وقُرئ على هذا الأساس (عدد الأحرف: {}).",
    rep_png: "أُعيد حساب الفحص على {}",
    rep_png_dropped: "، وأُسقط {}",
    not_available: "غير متاح بعد",
    lang_arabic: "العربية",
    no_preview: "لا توجد معاينة لهذا الملف",
    preview_loading: "جارٍ تحضير المعاينة",
    unreadable: "تعذر قراءة الملف",
    err_path_missing: "المسار غير موجود",
    err_path_unreadable: "لا يمكن قراءة هذا المجلد",
    not_found: "الملف غير موجود",
    text_not_drawn: "النص لم يُرسم",
        unread_page_one: "صفحة واحدة تعذرت قراءتها",
        unread_pages_two: "صفحتان تعذرت قراءتهما",
        unread_pages_many: "{} صفحات تعذرت قراءتها",
        pages_shown_of: "معروض {} من {} صفحة",
        needs_password: "هذا الملف يحتاج كلمة سر",
    content_is_not: "المحتوى {} والاسم يقول .{}",
    repaired: "أُصلح",
    failed: "تعذر",
    ocr: "التعرف",
    ocr_off: "بدون",
    ocr_on: "مع",
    converting: "يحوَّل الآن",
    ready: "جاهز للتحويل",
    back: "رجوع",
    folder: "مجلد",
    ready_add: "جاهز",
    unsupported: "غير مدعوم",
    picker_header: "لغة التعرف",
    picker_auto: "تلقائي (من الكشف)",
    picker_manual: "اختيار يدوي",
    picker_not_detected: "لم يُكتشف بعد — سيُستخدم eng+ara",
    picker_none_yet: "لا كشف بعد",
    picker_uncertain: "غير مؤكد",
    picker_model_missing: "النموذج غير مثبّت",
    picker_detected: "الكشف",
    engine_header: "محرك التعرف",
    engine_qari_sub: "غير متحقق: لا اختبار شغّله، العربية فقط",
    picker_qari_no_models: "لا قارئ: قاري غير متحقق وهذا البناء لا يشحن نموذجًا",
    picker_qari_no_avx2: "هذا المعالج لا يدعم AVX2",
    picker_qari_not_x86: "يحتاج إلى معالج x86-64",
    picker_qari_arabic_only: "قاري غير متحقق ولا يشحن نموذجًا، لذا اختيار اللغة معطّل",
    new_tab: "ابدأ",
    settings: "الإعدادات",
    interface_language: "لغة الواجهة",
    ui_lang_no_strings: "لم تُترجم بعد",
    ui_lang_no_glyphs: "النافذة لا ترسم هذا الخط بعد",
    files_mode: "ملفات",
    folders_mode: "مجلدات",
    open_folder: "افتح مجلد",
    empty_folder: "هذا المجلد فارغ",
    add_word: "إضافة",
    hidden_shown: "إظهار المخفي",
    cancel_word: "إلغاء",
    no_folder: "لم يُفتح مجلد",
    tabs: "التبويبات",
    waiting: "في الانتظار",
    done: "تم",
    edit_saved: "تم الحفظ",
    edit_unsaved: "تعديلات غير محفوظة",
    edit_nothing_to_undo: "لا شيء للتراجع عنه",
    edit_no_paragraph_join: "هذا المحرر يغيّر النص داخل الفقرة؛ إضافة الفقرات أو دمجها لم يُبنَ بعد، فالملف كما هو",
    edit_refused: "هذا التعديل كان سيغيّر أكثر من النص المطلوب تغييره، فالملف كما هو",
    edit_refused_position: "لم يجد المحرر النص الذي كان سيعدّله، فلم يتغيّر شيء؛ افتح الملف من جديد وحاول مرة أخرى",
    edit_select_first: "حدّد نصًا أولًا ثم اطلب التنسيق",
};

pub static FR: S = S {
    home_tab: "Accueil",
    terminal: "Terminal",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Actions",
    open_files: "Ouvrir des fichiers",
    open_files_header: "Fichiers ouverts",
    add_selected: "Ajouter la sélection",
    up: "Haut",
    menu: [
        "Convertir la sélection",
        "Ajouter des fichiers",
        "Tout sélectionner",
        "Effacer la sélection",
        "Retirer la sélection",
        "Vider la liste",
        "Accueil",
        "Fermer l'onglet",
    ],
    start_title: "Commencer la conversion",
    drop_here: "Déposez les fichiers ici",
    paste_hint: "ou collez avec Ctrl+V",
    paste_action: "Coller",
    paste_no_path: "aucun chemin de fichier dans le presse-papiers",
    paste_empty: "le presse-papiers est vide",
    or_pick: "ou choisissez un fichier dans la liste latérale",
    page_of: "{} sur {}",
    convert_word: "Convertir",
    edit_word: "Modifier",
    view_word: "Voir",
    info_word: "Infos",
    details_word: "Voir les détails",
    save_word: "Enregistrer",
    new_folder_word: "Nouveau dossier",
    rename_word: "Renommer",
    new_file_word: "Nouveau fichier",
    create_word: "Créer",
    name_word: "Nom",
    name_taken_word: "un fichier de ce nom est déjà là",
    rep_xref: "xref reconstruit, {} récupérés",
    rep_zip: "répertoire central reconstruit, {} récupérés",
    rep_jpeg: "queue tronquée fermée avec un marqueur de fin d'image",
    rep_utf8: "Certains caractères du fichier sont illisibles (nombre : {}) ; un marqueur de substitution les remplace.",
    rep_cp1256: "Le fichier n'est pas en UTF-8. Il a été lu comme de l'arabe Windows-1256, une estimation ({} caractères décodés).",
    rep_utf16: "Le fichier est un texte UTF-16, lu comme tel ({} caractères).",
    rep_png: "CRC recalculé sur {}",
    rep_png_dropped: ", {} ignorés",
    not_available: "Pas encore disponible",
    lang_arabic: "Arabe",
    no_preview: "Aucun aperçu pour ce fichier",
    preview_loading: "Préparation de l'aperçu",
    unreadable: "Ce fichier n'a pas pu être lu",
    err_path_missing: "Ce chemin n'existe pas",
    err_path_unreadable: "Ce dossier ne peut pas être lu",
    not_found: "Fichier introuvable",
    text_not_drawn: "Texte non dessiné",
        unread_page_one: "Une page n'a pas pu être lue",
        unread_pages_two: "Deux pages n'ont pas pu être lues",
        unread_pages_many: "{} pages n'ont pas pu être lues",
        pages_shown_of: "{} pages sur {} affichées",
        needs_password: "Ce fichier demande un mot de passe",
    content_is_not: "Le contenu est {}, le nom dit .{}",
    repaired: "réparé",
    failed: "échoué",
    ocr: "OCR",
    ocr_off: "non",
    ocr_on: "oui",
    converting: "conversion en cours",
    ready: "prêt",
    back: "Retour",
    folder: "dossier",
    ready_add: "prêt",
    unsupported: "incompatible",
    picker_header: "Langue OCR",
    picker_auto: "Auto (détectée)",
    picker_manual: "choix manuel",
    picker_not_detected: "pas encore détectée — eng+ara sera utilisé",
    picker_none_yet: "rien de détecté pour l'instant",
    picker_uncertain: "Incertain",
    picker_model_missing: "modèle non installé",
    picker_detected: "Détectée",
    engine_header: "Moteur OCR",
    engine_qari_sub: "non vérifié : aucun test ne l'a exécuté, arabe uniquement",
    picker_qari_no_models: "aucun lecteur : Qari n'est pas vérifié et ce build ne fournit aucun modèle",
    picker_qari_no_avx2: "ce processeur ne prend pas en charge AVX2",
    picker_qari_not_x86: "nécessite un processeur x86-64",
    picker_qari_arabic_only: "Qari n'est pas vérifié et ne fournit aucun modèle, donc le choix de langue est désactivé",
    new_tab: "Démarrer",
    settings: "Réglages",
    interface_language: "Langue de l'interface",
    ui_lang_no_strings: "Pas encore traduit",
    ui_lang_no_glyphs: "La fenêtre ne sait pas encore dessiner cette écriture",
    files_mode: "Fichiers",
    folders_mode: "Dossiers",
    open_folder: "Ouvrir le dossier",
    empty_folder: "Ce dossier est vide",
    add_word: "Ajouter",
    hidden_shown: "Affichage des fichiers cachés",
    cancel_word: "Annuler",
    no_folder: "Aucun dossier ouvert",
    tabs: "Onglets",
    waiting: "En attente",
    done: "Terminé",
    edit_saved: "enregistré",
    edit_unsaved: "modifications non enregistrées",
    edit_nothing_to_undo: "rien à annuler",
    edit_no_paragraph_join: "cet éditeur change le texte à l'intérieur d'un paragraphe ; ajouter ou fusionner des paragraphes n'est pas encore fait, le fichier reste inchangé",
    edit_refused: "cette modification toucherait plus que le texte demandé, le fichier reste inchangé",
    edit_refused_position: "l'éditeur n'a pas trouvé le texte qu'il allait modifier, rien n'a été changé ; rouvrez le fichier et réessayez",
    edit_select_first: "sélectionnez d'abord du texte, puis demandez le style",
};

pub static DE: S = S {
    home_tab: "Start",
    terminal: "Terminal",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Aktionen",
    open_files: "Dateien öffnen",
    open_files_header: "Offene Dateien",
    add_selected: "Auswahl hinzufügen",
    up: "Nach oben",
    menu: [
        "Auswahl konvertieren",
        "Dateien hinzufügen",
        "Alle auswählen",
        "Auswahl aufheben",
        "Auswahl entfernen",
        "Liste leeren",
        "Start",
        "Tab schließen",
    ],
    start_title: "Konvertierung starten",
    drop_here: "Dateien hier ablegen",
    paste_hint: "oder mit Strg+V einfügen",
    paste_action: "Einfügen",
    paste_no_path: "kein Dateipfad in der Zwischenablage",
    paste_empty: "die Zwischenablage ist leer",
    or_pick: "oder eine Datei aus der Liste in der Seitenleiste wählen",
    page_of: "{} von {}",
    convert_word: "Konvertieren",
    edit_word: "Bearbeiten",
    view_word: "Ansehen",
    info_word: "Info",
    details_word: "Details zeigen",
    save_word: "Speichern",
    new_folder_word: "Neuer Ordner",
    rename_word: "Umbenennen",
    new_file_word: "Neue Datei",
    create_word: "Erstellen",
    name_word: "Name",
    name_taken_word: "eine Datei mit diesem Namen gibt es hier schon",
    rep_xref: "xref neu aufgebaut, {} wiederhergestellt",
    rep_zip: "zentraler Katalog neu aufgebaut, {} wiederhergestellt",
    rep_jpeg: "abgeschnittenes Ende mit einer Ende-Markierung geschlossen",
    rep_utf8: "Einige Zeichen in der Datei konnten nicht gelesen werden (Anzahl: {}); sie wurden durch eine Ersatzmarke ersetzt.",
    rep_cp1256: "Die Datei ist nicht UTF-8. Sie wurde als Windows-1256-Arabisch gelesen, eine Schätzung ({} Zeichen dekodiert).",
    rep_utf16: "Die Datei ist UTF-16-Text und wurde als solcher gelesen ({} Zeichen).",
    rep_png: "CRC neu berechnet für {}",
    rep_png_dropped: ", {} verworfen",
    not_available: "Noch nicht verfügbar",
    lang_arabic: "Arabisch",
    no_preview: "Keine Vorschau für diese Datei",
    preview_loading: "Vorschau wird vorbereitet",
    unreadable: "Diese Datei konnte nicht gelesen werden",
    err_path_missing: "Diesen Pfad gibt es nicht",
    err_path_unreadable: "Dieser Ordner lässt sich nicht lesen",
    not_found: "Datei nicht gefunden",
    text_not_drawn: "Text nicht gezeichnet",
        unread_page_one: "Eine Seite konnte nicht gelesen werden",
        unread_pages_two: "Zwei Seiten konnten nicht gelesen werden",
        unread_pages_many: "{} Seiten konnten nicht gelesen werden",
        pages_shown_of: "{} von {} Seiten angezeigt",
        needs_password: "Diese Datei braucht ein Passwort",
    content_is_not: "Der Inhalt ist {}, der Name sagt .{}",
    repaired: "repariert",
    failed: "fehlgeschlagen",
    ocr: "OCR",
    ocr_off: "aus",
    ocr_on: "an",
    converting: "wird konvertiert",
    ready: "bereit",
    back: "Zurück",
    folder: "Ordner",
    ready_add: "bereit",
    unsupported: "inkompatibel",
    picker_header: "OCR-Sprache",
    picker_auto: "Automatisch (erkannt)",
    picker_manual: "manuelle Wahl",
    picker_not_detected: "noch nicht erkannt — eng+ara wird verwendet",
    picker_none_yet: "noch nichts erkannt",
    picker_uncertain: "Unsicher",
    picker_model_missing: "Modell nicht installiert",
    picker_detected: "Erkannt",
    engine_header: "OCR-Engine",
    engine_qari_sub: "ungeprüft: kein Test hat ihn ausgeführt, nur Arabisch",
    picker_qari_no_models: "kein Leser: Qari ist ungeprüft und dieser Build liefert kein Modell",
    picker_qari_no_avx2: "dieser Prozessor unterstützt kein AVX2",
    picker_qari_not_x86: "benötigt einen x86-64-Prozessor",
    picker_qari_arabic_only: "Qari ist ungeprüft und liefert kein Modell, daher ist die Sprachwahl aus",
    new_tab: "Start",
    settings: "Einstellungen",
    interface_language: "Sprache der Oberfläche",
    ui_lang_no_strings: "Noch nicht übersetzt",
    ui_lang_no_glyphs: "Das Fenster kann diese Schrift noch nicht zeichnen",
    files_mode: "Dateien",
    folders_mode: "Ordner",
    open_folder: "Ordner öffnen",
    empty_folder: "Dieser Ordner ist leer",
    add_word: "Hinzufügen",
    hidden_shown: "Versteckte anzeigen",
    cancel_word: "Abbrechen",
    no_folder: "Kein Ordner geöffnet",
    tabs: "Tabs",
    waiting: "Warten",
    done: "Fertig",
    edit_saved: "gespeichert",
    edit_unsaved: "ungespeicherte Änderungen",
    edit_nothing_to_undo: "nichts rückgängig zu machen",
    edit_no_paragraph_join: "dieser Editor ändert Text innerhalb eines Absatzes; Absätze hinzufügen oder zusammenführen ist noch nicht gebaut, die Datei bleibt unverändert",
    edit_refused: "diese Änderung würde mehr ändern als den Text, um den es ging; die Datei bleibt unverändert",
    edit_refused_position: "der Editor konnte den Text, den er ändern wollte, nicht finden; es wurde nichts geändert. Datei neu öffnen und erneut versuchen",
    edit_select_first: "erst Text auswählen, dann die Formatierung anfordern",
};

pub static ES: S = S {
    home_tab: "Inicio",
    terminal: "Terminal",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Acciones",
    open_files: "Abrir archivos",
    open_files_header: "Archivos abiertos",
    add_selected: "Añadir selección",
    up: "Subir",
    menu: [
        "Convertir selección",
        "Añadir archivos",
        "Seleccionar todo",
        "Borrar selección",
        "Quitar selección",
        "Vaciar la lista",
        "Inicio",
        "Cerrar pestaña",
    ],
    start_title: "Empezar a convertir",
    drop_here: "Suelta los archivos aquí",
    paste_hint: "o pega con Ctrl+V",
    paste_action: "Pegar",
    paste_no_path: "no hay ruta de archivo en el portapapeles",
    paste_empty: "el portapapeles está vacío",
    or_pick: "o elige un archivo de la lista lateral",
    page_of: "{} de {}",
    convert_word: "Convertir",
    edit_word: "Editar",
    view_word: "Ver",
    info_word: "Información",
    details_word: "Ver detalles",
    save_word: "Guardar",
    new_folder_word: "Nueva carpeta",
    rename_word: "Renombrar",
    new_file_word: "Archivo nuevo",
    create_word: "Crear",
    name_word: "Nombre",
    name_taken_word: "ya hay un archivo con ese nombre aquí",
    rep_xref: "xref reconstruido, {} recuperados",
    rep_zip: "directorio central reconstruido, {} recuperados",
    rep_jpeg: "cola truncada cerrada con un marcador de fin de imagen",
    rep_utf8: "No se pudieron leer algunos caracteres del archivo (cantidad: {}); se puso una marca de sustitución en su lugar.",
    rep_cp1256: "El archivo no es UTF-8. Se leyó como árabe Windows-1256, una estimación ({} caracteres decodificados).",
    rep_utf16: "El archivo es texto UTF-16 y se leyó como tal ({} caracteres).",
    rep_png: "CRC recalculado en {}",
    rep_png_dropped: ", {} descartados",
    not_available: "Aún no disponible",
    lang_arabic: "Árabe",
    no_preview: "Sin vista previa para este archivo",
    preview_loading: "Preparando la vista previa",
    unreadable: "No se pudo leer este archivo",
    err_path_missing: "Esta ruta no existe",
    err_path_unreadable: "No se puede leer esta carpeta",
    not_found: "Archivo no encontrado",
    text_not_drawn: "Texto no dibujado",
        unread_page_one: "No se pudo leer una página",
        unread_pages_two: "No se pudieron leer dos páginas",
        unread_pages_many: "No se pudieron leer {} páginas",
        pages_shown_of: "{} de {} páginas mostradas",
        needs_password: "Este archivo necesita una contraseña",
    content_is_not: "El contenido es {}, el nombre dice .{}",
    repaired: "reparado",
    failed: "fallido",
    ocr: "OCR",
    ocr_off: "no",
    ocr_on: "sí",
    converting: "convirtiendo",
    ready: "listo",
    back: "Atrás",
    folder: "carpeta",
    ready_add: "listo",
    unsupported: "incompatible",
    picker_header: "Idioma de OCR",
    picker_auto: "Auto (detectado)",
    picker_manual: "elección manual",
    picker_not_detected: "aún no detectado — se usará eng+ara",
    picker_none_yet: "nada detectado aún",
    picker_uncertain: "Incierto",
    picker_model_missing: "modelo no instalado",
    picker_detected: "Detectado",
    engine_header: "Motor de OCR",
    engine_qari_sub: "sin verificar: ninguna prueba lo ha ejecutado, solo árabe",
    picker_qari_no_models: "sin lector: Qari no está verificado y esta compilación no incluye modelo",
    picker_qari_no_avx2: "este procesador no admite AVX2",
    picker_qari_not_x86: "necesita un procesador x86-64",
    picker_qari_arabic_only: "Qari no está verificado y no incluye modelo, así que la elección de idioma está desactivada",
    new_tab: "Inicio",
    settings: "Configuración",
    interface_language: "Idioma de la interfaz",
    ui_lang_no_strings: "Aún sin traducir",
    ui_lang_no_glyphs: "La ventana aún no dibuja esta escritura",
    files_mode: "Archivos",
    folders_mode: "Carpetas",
    open_folder: "Abrir carpeta",
    empty_folder: "Esta carpeta está vacía",
    add_word: "Añadir",
    hidden_shown: "Mostrando ocultos",
    cancel_word: "Cancelar",
    no_folder: "Ninguna carpeta abierta",
    tabs: "Pestañas",
    waiting: "Esperando",
    done: "Hecho",
    edit_saved: "guardado",
    edit_unsaved: "cambios sin guardar",
    edit_nothing_to_undo: "nada que deshacer",
    edit_no_paragraph_join: "este editor cambia el texto dentro de un párrafo; añadir o unir párrafos aún no está hecho, así que el archivo queda igual",
    edit_refused: "ese cambio tocaría más que el texto que se pidió cambiar, así que el archivo queda igual",
    edit_refused_position: "el editor no encontró el texto que iba a cambiar, así que no se cambió nada; vuelve a abrir el archivo e inténtalo otra vez",
    edit_select_first: "selecciona texto primero y luego pide el estilo",
};

pub static TR: S = S {
    home_tab: "Giriş",
    terminal: "Uçbirim",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Eylemler",
    open_files: "Dosya aç",
    open_files_header: "Açık dosyalar",
    add_selected: "Seçilenleri ekle",
    up: "Yukarı",
    menu: [
        "Seçimi dönüştür",
        "Dosya ekle",
        "Tümünü seç",
        "Seçimi temizle",
        "Seçilenleri kaldır",
        "Listeyi temizle",
        "Giriş",
        "Sekmeyi kapat",
    ],
    start_title: "Dönüştürmeye başla",
    drop_here: "Dosyaları buraya bırakın",
    paste_hint: "veya Ctrl+V ile yapıştırın",
    paste_action: "Yapıştır",
    paste_no_path: "panoda dosya yolu yok",
    paste_empty: "pano boş",
    or_pick: "veya kenar çubuğundaki listeden bir dosya seçin",
    page_of: "{} / {}",
    convert_word: "Dönüştür",
    edit_word: "Düzenle",
    view_word: "Görüntüle",
    info_word: "Bilgi",
    details_word: "Ayrıntıları göster",
    save_word: "Kaydet",
    new_folder_word: "Yeni klasör",
    rename_word: "Yeniden adlandır",
    new_file_word: "Yeni dosya",
    create_word: "Oluştur",
    name_word: "Ad",
    name_taken_word: "bu adda bir dosya zaten burada",
    rep_xref: "xref yeniden kuruldu, {} kurtarıldı",
    rep_zip: "merkezi dizin yeniden kuruldu, {} kurtarıldı",
    rep_jpeg: "kesik kuyruk bir görüntü sonu işaretiyle kapatıldı",
    rep_utf8: "Dosyadaki bazı karakterler okunamadı (sayı: {}); yerlerine bir yedek işaret kondu.",
    rep_cp1256: "Dosya UTF-8 değil. Windows-1256 Arapçası olarak okundu, bir tahmin ({} karakter çözüldü).",
    rep_utf16: "Dosya UTF-16 metni ve öyle okundu ({} karakter).",
    rep_png: "CRC yeniden hesaplandı: {}",
    rep_png_dropped: ", {} atıldı",
    not_available: "Henüz yok",
    lang_arabic: "Arapça",
    no_preview: "Bu dosya için önizleme yok",
    preview_loading: "Önizleme hazırlanıyor",
    unreadable: "Bu dosya okunamadı",
    err_path_missing: "Bu yol yok",
    err_path_unreadable: "Bu klasör okunamıyor",
    not_found: "Dosya bulunamadı",
    text_not_drawn: "Metin çizilmedi",
        unread_page_one: "Bir sayfa okunamadı",
        unread_pages_two: "İki sayfa okunamadı",
        unread_pages_many: "{} sayfa okunamadı",
        pages_shown_of: "{} / {} sayfa gösteriliyor",
        needs_password: "Bu dosya bir parola istiyor",
    content_is_not: "İçerik {}, ad ise .{} diyor",
    repaired: "onarıldı",
    failed: "başarısız",
    ocr: "OCR",
    ocr_off: "kapalı",
    ocr_on: "açık",
    converting: "dönüştürülüyor",
    ready: "hazır",
    back: "Geri",
    folder: "klasör",
    ready_add: "hazır",
    unsupported: "desteklenmiyor",
    picker_header: "OCR dili",
    picker_auto: "Otomatik (algılanan)",
    picker_manual: "elle seçim",
    picker_not_detected: "henüz algılanmadı — eng+ara kullanılacak",
    picker_none_yet: "henüz algılanan yok",
    picker_uncertain: "Belirsiz",
    picker_model_missing: "model kurulu değil",
    picker_detected: "Algılandı",
    engine_header: "OCR motoru",
    engine_qari_sub: "doğrulanmadı: hiçbir test çalıştırmadı, yalnızca Arapça",
    picker_qari_no_models: "okuyucu yok: Qari doğrulanmadı ve bu derleme model içermiyor",
    picker_qari_no_avx2: "bu işlemci AVX2 desteklemiyor",
    picker_qari_not_x86: "x86-64 işlemci gerekir",
    picker_qari_arabic_only: "Qari doğrulanmadı ve model içermiyor, bu yüzden dil seçimi kapalı",
    new_tab: "Başlangıç",
    settings: "Ayarlar",
    interface_language: "Arayüz dili",
    ui_lang_no_strings: "Henüz çevrilmedi",
    ui_lang_no_glyphs: "Pencere bu yazıyı henüz çizemiyor",
    files_mode: "Dosyalar",
    folders_mode: "Klasörler",
    open_folder: "Klasörü aç",
    empty_folder: "Bu klasör boş",
    add_word: "Ekle",
    hidden_shown: "Gizliler gösteriliyor",
    cancel_word: "İptal",
    no_folder: "Açık klasör yok",
    tabs: "Sekmeler",
    waiting: "Bekleniyor",
    done: "Bitti",
    edit_saved: "kaydedildi",
    edit_unsaved: "kaydedilmemiş değişiklikler",
    edit_nothing_to_undo: "geri alınacak bir şey yok",
    edit_no_paragraph_join: "bu düzenleyici paragrafın içindeki metni değiştirir; paragraf eklemek ya da birleştirmek henüz yapılmadı, dosya olduğu gibi kalır",
    edit_refused: "bu değişiklik istenen metinden fazlasını değiştirirdi, dosya olduğu gibi kalır",
    edit_refused_position: "düzenleyici değiştireceği metni bulamadı, bu yüzden hiçbir şey değişmedi; dosyayı yeniden açıp tekrar deneyin",
    edit_select_first: "önce metni seçin, sonra biçimi isteyin",
};

pub static RU: S = S {
    home_tab: "Главная",
    terminal: "Терминал",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Действия",
    open_files: "Открыть файлы",
    open_files_header: "Открытые файлы",
    add_selected: "Добавить выбранное",
    up: "Вверх",
    menu: [
        "Конвертировать выбранное",
        "Добавить файлы",
        "Выбрать все",
        "Снять выбор",
        "Убрать выбранное",
        "Очистить список",
        "Главная",
        "Закрыть вкладку",
    ],
    start_title: "Начать конвертацию",
    drop_here: "Перетащите файлы сюда",
    paste_hint: "или вставьте с помощью Ctrl+V",
    paste_action: "Вставить",
    paste_no_path: "в буфере обмена нет пути к файлу",
    paste_empty: "буфер обмена пуст",
    or_pick: "или выберите файл из списка на боковой панели",
    page_of: "{} из {}",
    convert_word: "Конвертировать",
    edit_word: "Изменить",
    view_word: "Просмотр",
    info_word: "Инфо",
    details_word: "Показать сведения",
    save_word: "Сохранить",
    new_folder_word: "Новая папка",
    rename_word: "Переименовать",
    new_file_word: "Новый файл",
    create_word: "Создать",
    name_word: "Имя",
    name_taken_word: "файл с таким именем здесь уже есть",
    rep_xref: "xref перестроен, восстановлено: {}",
    rep_zip: "центральный каталог перестроен, восстановлено: {}",
    rep_jpeg: "обрезанный хвост закрыт маркером конца изображения",
    rep_utf8: "Некоторые символы в файле не удалось прочитать (количество: {}); на их место поставлена замещающая метка.",
    rep_cp1256: "Файл не в UTF-8. Он был прочитан как арабский Windows-1256, это предположение (декодировано символов: {}).",
    rep_utf16: "Файл — текст UTF-16, прочитан как таковой (символов: {}).",
    rep_png: "CRC пересчитан для {}",
    rep_png_dropped: ", отброшено: {}",
    not_available: "Пока недоступно",
    lang_arabic: "Арабский",
    no_preview: "Нет предпросмотра для этого файла",
    preview_loading: "Готовим предпросмотр",
    unreadable: "Этот файл не удалось прочитать",
    err_path_missing: "Этого пути нет",
    err_path_unreadable: "Эту папку нельзя прочитать",
    not_found: "Файл не найден",
    text_not_drawn: "Текст не нарисован",
        unread_page_one: "Не удалось прочитать одну страницу",
        unread_pages_two: "Не удалось прочитать две страницы",
        unread_pages_many: "Не удалось прочитать страниц: {}",
        pages_shown_of: "Показано страниц: {} из {}",
        needs_password: "Этому файлу нужен пароль",
    content_is_not: "Содержимое — {}, а имя говорит .{}",
    repaired: "исправлен",
    failed: "не удалось",
    ocr: "OCR",
    ocr_off: "выкл",
    ocr_on: "вкл",
    converting: "конвертируется",
    ready: "готов",
    back: "Назад",
    folder: "папка",
    ready_add: "готово",
    unsupported: "несовместим",
    picker_header: "Язык OCR",
    picker_auto: "Авто (определён)",
    picker_manual: "выбор вручную",
    picker_not_detected: "ещё не определён — будет использован eng+ara",
    picker_none_yet: "пока ничего не определено",
    picker_uncertain: "Неясно",
    picker_model_missing: "модель не установлена",
    picker_detected: "Определён",
    engine_header: "Движок OCR",
    engine_qari_sub: "не проверено: ни один тест его не запускал, только арабский",
    picker_qari_no_models: "чтеца нет: Qari не проверен, и эта сборка не содержит модели",
    picker_qari_no_avx2: "этот процессор не поддерживает AVX2",
    picker_qari_not_x86: "нужен процессор x86-64",
    picker_qari_arabic_only: "Qari не проверен и не содержит модели, поэтому выбор языка отключён",
    new_tab: "Старт",
    settings: "Настройки",
    interface_language: "Язык интерфейса",
    ui_lang_no_strings: "Ещё не переведено",
    ui_lang_no_glyphs: "Окно пока не рисует это письмо",
    files_mode: "Файлы",
    folders_mode: "Папки",
    open_folder: "Открыть папку",
    empty_folder: "Эта папка пуста",
    add_word: "Добавить",
    hidden_shown: "Показаны скрытые",
    cancel_word: "Отмена",
    no_folder: "Папка не открыта",
    tabs: "Вкладки",
    waiting: "Ожидание",
    done: "Готово",
    edit_saved: "сохранено",
    edit_unsaved: "несохранённые правки",
    edit_nothing_to_undo: "нечего отменять",
    edit_no_paragraph_join: "этот редактор меняет текст внутри абзаца; добавлять или соединять абзацы ещё не сделано, поэтому файл остаётся как был",
    edit_refused: "эта правка изменила бы больше, чем текст, о котором просили, поэтому файл остаётся как был",
    edit_refused_position: "редактор не нашёл текст, который собирался изменить, поэтому ничего не изменено; откройте файл заново и попробуйте ещё раз",
    edit_select_first: "сначала выделите текст, потом просите оформление",
};

pub static UK: S = S {
    home_tab: "Головна",
    terminal: "Термінал",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Дії",
    open_files: "Відкрити файли",
    open_files_header: "Відкриті файли",
    add_selected: "Додати вибране",
    up: "Угору",
    menu: [
        "Конвертувати вибране",
        "Додати файли",
        "Вибрати все",
        "Зняти вибір",
        "Прибрати вибране",
        "Очистити список",
        "Головна",
        "Закрити вкладку",
    ],
    start_title: "Почати конвертацію",
    drop_here: "Перетягніть файли сюди",
    paste_hint: "або вставте через Ctrl+V",
    paste_action: "Вставити",
    paste_no_path: "у буфері обміну немає шляху до файлу",
    paste_empty: "буфер обміну порожній",
    or_pick: "або виберіть файл зі списку на бічній панелі",
    page_of: "{} з {}",
    convert_word: "Конвертувати",
    edit_word: "Редагувати",
    view_word: "Перегляд",
    info_word: "Інфо",
    details_word: "Показати відомості",
    save_word: "Зберегти",
    new_folder_word: "Нова тека",
    rename_word: "Перейменувати",
    new_file_word: "Новий файл",
    create_word: "Створити",
    name_word: "Ім'я",
    name_taken_word: "файл з таким ім'ям тут уже є",
    rep_xref: "xref перебудовано, відновлено: {}",
    rep_zip: "центральний каталог перебудовано, відновлено: {}",
    rep_jpeg: "обрізаний хвіст закрито маркером кінця зображення",
    rep_utf8: "Деякі символи у файлі не вдалося прочитати (кількість: {}); на їхнє місце поставлено замінну позначку.",
    rep_cp1256: "Файл не в UTF-8. Його прочитано як арабський Windows-1256, це припущення (розкодовано символів: {}).",
    rep_utf16: "Файл — текст UTF-16, прочитаний як такий (символів: {}).",
    rep_png: "CRC перераховано для {}",
    rep_png_dropped: ", відкинуто: {}",
    not_available: "Поки недоступно",
    lang_arabic: "Арабська",
    no_preview: "Немає попереднього перегляду для цього файлу",
    preview_loading: "Готуємо попередній перегляд",
    unreadable: "Цей файл не вдалося прочитати",
    err_path_missing: "Цього шляху немає",
    err_path_unreadable: "Цю теку не можна прочитати",
    not_found: "Файл не знайдено",
    text_not_drawn: "Текст не намальовано",
        unread_page_one: "Не вдалося прочитати одну сторінку",
        unread_pages_two: "Не вдалося прочитати дві сторінки",
        unread_pages_many: "Не вдалося прочитати сторінок: {}",
        pages_shown_of: "Показано сторінок: {} з {}",
        needs_password: "Цьому файлу потрібен пароль",
    content_is_not: "Вміст — {}, а ім'я каже .{}",
    repaired: "виправлено",
    failed: "не вдалося",
    ocr: "OCR",
    ocr_off: "вимк",
    ocr_on: "увімк",
    converting: "конвертується",
    ready: "готовий",
    back: "Назад",
    folder: "тека",
    ready_add: "готово",
    unsupported: "несумісний",
    picker_header: "Мова OCR",
    picker_auto: "Авто (визначено)",
    picker_manual: "ручний вибір",
    picker_not_detected: "ще не визначено — буде використано eng+ara",
    picker_none_yet: "поки нічого не визначено",
    picker_uncertain: "Невпевнено",
    picker_model_missing: "модель не встановлена",
    picker_detected: "Визначено",
    engine_header: "Рушій OCR",
    engine_qari_sub: "не перевірено: жоден тест його не запускав, лише арабська",
    picker_qari_no_models: "читача немає: Qari не перевірено, і ця збірка не містить моделі",
    picker_qari_no_avx2: "цей процесор не підтримує AVX2",
    picker_qari_not_x86: "потрібен процесор x86-64",
    picker_qari_arabic_only: "Qari не перевірено і він не містить моделі, тому вибір мови вимкнено",
    new_tab: "Старт",
    settings: "Налаштування",
    interface_language: "Мова інтерфейсу",
    ui_lang_no_strings: "Ще не перекладено",
    ui_lang_no_glyphs: "Вікно ще не малює це письмо",
    files_mode: "Файли",
    folders_mode: "Теки",
    open_folder: "Відкрити теку",
    empty_folder: "Ця тека порожня",
    add_word: "Додати",
    hidden_shown: "Показано приховані",
    cancel_word: "Скасувати",
    no_folder: "Теку не відкрито",
    tabs: "Вкладки",
    waiting: "Очікування",
    done: "Готово",
    edit_saved: "збережено",
    edit_unsaved: "незбережені зміни",
    edit_nothing_to_undo: "нічого скасовувати",
    edit_no_paragraph_join: "цей редактор змінює текст усередині абзацу; додавати або з'єднувати абзаци ще не зроблено, тому файл лишається як був",
    edit_refused: "ця правка змінила б більше, ніж текст, про який просили, тому файл лишається як був",
    edit_refused_position: "редактор не знайшов текст, який збирався змінити, тому нічого не змінено; відкрийте файл заново і спробуйте ще раз",
    edit_select_first: "спершу виділіть текст, потім просіть оформлення",
};

pub static FA: S = S {
    home_tab: "خانه",
    terminal: "پایانه",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "کنش‌ها",
    open_files: "باز کردن پرونده‌ها",
    open_files_header: "پرونده‌های باز",
    add_selected: "افزودن انتخاب‌شده‌ها",
    up: "بالا",
    menu: [
        "تبدیل انتخاب‌شده",
        "افزودن پرونده‌ها",
        "انتخاب همه",
        "پاک کردن انتخاب",
        "حذف انتخاب‌شده‌ها",
        "پاک کردن فهرست",
        "خانه",
        "بستن زبانه",
    ],
    start_title: "شروع تبدیل",
    drop_here: "پرونده‌ها را اینجا رها کنید",
    paste_hint: "یا با Ctrl+V جای‌گذاری کنید",
    paste_action: "جای‌گذاری",
    paste_no_path: "مسیر پرونده‌ای در حافظه موقت نیست",
    paste_empty: "حافظه موقت خالی است",
    or_pick: "یا پرونده‌ای از فهرست نوار کناری برگزینید",
    page_of: "{} از {}",
    convert_word: "تبدیل",
    edit_word: "ویرایش",
    view_word: "نمایش",
    info_word: "اطلاعات",
    details_word: "نمایش جزئیات",
    save_word: "ذخیره",
    new_folder_word: "پوشه جدید",
    rename_word: "تغییر نام",
    new_file_word: "فایل جدید",
    create_word: "ساختن",
    name_word: "نام",
    name_taken_word: "فایلی با این نام همینجا هست",
    rep_xref: "xref بازسازی شد، {} بازیابی شد",
    rep_zip: "فهرست مرکزی بازسازی شد، {} بازیابی شد",
    rep_jpeg: "دم بریده‌شده با نشانه پایان تصویر بسته شد",
    rep_utf8: "خواندن برخی نویسه‌های پرونده ممکن نشد (تعداد: {})؛ به جای آن‌ها نشانه جایگزین گذاشته شد.",
    rep_cp1256: "پرونده UTF-8 نیست. به‌صورت عربی Windows-1256 خوانده شد، یک حدس ({} نویسه بازخوانی شد).",
    rep_utf16: "پرونده متن UTF-16 است و همان‌طور خوانده شد ({} نویسه).",
    rep_png: "CRC دوباره محاسبه شد برای {}",
    rep_png_dropped: "، {} حذف شد",
    not_available: "هنوز در دسترس نیست",
    lang_arabic: "عربی",
    no_preview: "پیش‌نمایشی برای این پرونده نیست",
    preview_loading: "در حال آماده‌سازی پیش‌نمایش",
    unreadable: "این پرونده خوانده نشد",
    err_path_missing: "این مسیر وجود ندارد",
    err_path_unreadable: "این پوشه خوانده نمی‌شود",
    not_found: "پرونده پیدا نشد",
    text_not_drawn: "متن ترسیم نشد",
        unread_page_one: "یک صفحه خوانده نشد",
        unread_pages_two: "دو صفحه خوانده نشد",
        unread_pages_many: "{} صفحه خوانده نشد",
        pages_shown_of: "{} از {} صفحه نمایش داده شد",
        needs_password: "این پرونده به گذرواژه نیاز دارد",
    content_is_not: "محتوا {} است، اما نام می‌گوید .{}",
    repaired: "تعمیر شد",
    failed: "ناموفق",
    ocr: "OCR",
    ocr_off: "خاموش",
    ocr_on: "روشن",
    converting: "در حال تبدیل",
    ready: "آماده",
    back: "بازگشت",
    folder: "پوشه",
    ready_add: "آماده",
    unsupported: "ناسازگار",
    picker_header: "زبان OCR",
    picker_auto: "خودکار (تشخیص‌داده‌شده)",
    picker_manual: "انتخاب دستی",
    picker_not_detected: "هنوز تشخیص داده نشده — eng+ara استفاده می‌شود",
    picker_none_yet: "هنوز چیزی تشخیص داده نشده",
    picker_uncertain: "نامطمئن",
    picker_model_missing: "مدل نصب نیست",
    picker_detected: "تشخیص",
    engine_header: "موتور OCR",
    engine_qari_sub: "تأیید نشده: هیچ آزمونی آن را اجرا نکرده، فقط عربی",
    picker_qari_no_models: "خواننده‌ای نیست: قاری تأیید نشده و این ساخت هیچ مدلی همراه ندارد",
    picker_qari_no_avx2: "این پردازنده AVX2 ندارد",
    picker_qari_not_x86: "به پردازنده x86-64 نیاز دارد",
    picker_qari_arabic_only: "قاری تأیید نشده و مدلی همراه ندارد، بنابراین انتخاب زبان خاموش است",
    new_tab: "شروع",
    settings: "تنظیمات",
    interface_language: "زبان رابط",
    ui_lang_no_strings: "هنوز ترجمه نشده",
    ui_lang_no_glyphs: "پنجره هنوز این خط را نمیکشد",
    files_mode: "پرونده‌ها",
    folders_mode: "پوشه‌ها",
    open_folder: "باز کردن پوشه",
    empty_folder: "این پوشه خالی است",
    add_word: "افزودن",
    hidden_shown: "نمایش پنهان‌ها",
    cancel_word: "لغو",
    no_folder: "پوشه‌ای باز نشده است",
    tabs: "زبانه‌ها",
    waiting: "در انتظار",
    done: "انجام شد",
    edit_saved: "ذخیره شد",
    edit_unsaved: "تغییرهای ذخیره‌نشده",
    edit_nothing_to_undo: "چیزی برای بازگرداندن نیست",
    edit_no_paragraph_join: "این ویرایشگر متنِ درون یک بند را عوض می‌کند؛ افزودن یا پیوستن بندها هنوز ساخته نشده، پس پرونده همان می‌ماند",
    edit_refused: "این تغییر بیش از متنی که خواسته شده بود را عوض می‌کرد، پس پرونده همان می‌ماند",
    edit_refused_position: "ویرایشگر متنی را که می‌خواست عوض کند پیدا نکرد، پس چیزی عوض نشد؛ پرونده را دوباره باز کنید و یک بار دیگر امتحان کنید",
    edit_select_first: "اول متن را انتخاب کنید، بعد قالب را بخواهید",
};

static PT: S = S {
    home_tab: "Início",
    terminal: "Terminal",
    no_pty_console: "the terminal needs a pseudo console, which this tree does not have on this platform yet",
    actions: "Ações",
    open_files: "Abrir arquivos",
    open_files_header: "Arquivos abertos",
    add_selected: "Adicionar selecionados",
    up: "Acima",
    menu: ["Converter seleção", "Adicionar arquivos", "Selecionar tudo", "Limpar seleção", "Remover selecionados", "Limpar lista", "Início", "Fechar aba"],
    start_title: "Comece a converter",
    drop_here: "Solte os arquivos aqui",
    paste_hint: "ou cole com Ctrl+V",
    paste_action: "Colar",
    paste_no_path: "não há caminho de arquivo na área de transferência",
    paste_empty: "a área de transferência está vazia",
    or_pick: "ou escolha um arquivo na lista da barra lateral",
    page_of: "{} de {}",
    convert_word: "Converter",
    edit_word: "Editar",
    view_word: "Ver",
    info_word: "Info",
    details_word: "Mostrar detalhes",
    save_word: "Salvar",
    new_folder_word: "Nova pasta",
    rename_word: "Renomear",
    new_file_word: "Novo arquivo",
    create_word: "Criar",
    name_word: "Nome",
    name_taken_word: "já existe um arquivo com esse nome aqui",
    rep_xref: "xref reconstruído, {} recuperados",
    rep_zip: "diretório central reconstruído, {} recuperados",
    rep_jpeg: "cauda truncada fechada com um marcador de fim de imagem",
    rep_utf8: "Não foi possível ler alguns caracteres do arquivo (quantidade: {}); um símbolo provisório foi colocado no lugar deles.",
    rep_cp1256: "O arquivo não está em UTF-8. Foi lido como árabe Windows-1256, um palpite ({} caracteres decodificados).",
    rep_utf16: "O arquivo é texto UTF-16, lido como tal ({} caracteres).",
    rep_png: "CRC recalculado em {}",
    rep_png_dropped: ", {} descartados",
    not_available: "Ainda não disponível",
    lang_arabic: "Árabe",
    no_preview: "Sem prévia para este arquivo",
    preview_loading: "Preparando a prévia",
    unreadable: "Não foi possível ler este arquivo",
    err_path_missing: "Este caminho não existe",
    err_path_unreadable: "Não é possível ler esta pasta",
    not_found: "Este arquivo não foi encontrado",
    text_not_drawn: "Texto não desenhado",
    unread_page_one: "Não foi possível ler uma página",
    unread_pages_two: "Não foi possível ler duas páginas",
    unread_pages_many: "Não foi possível ler {} páginas",
    pages_shown_of: "{} de {} páginas exibidas",
    needs_password: "Este arquivo precisa de uma senha",
    content_is_not: "O conteúdo é {}, o nome diz .{}",
    repaired: "reparado",
    failed: "falhou",
    ocr: "OCR",
    ocr_off: "desativado",
    ocr_on: "ativado",
    converting: "convertendo",
    ready: "pronto",
    back: "Voltar",
    folder: "pasta",
    ready_add: "pronto",
    unsupported: "não suportado",
    picker_header: "Idioma do OCR",
    picker_auto: "Automático (detectado)",
    picker_manual: "escolha manual",
    picker_not_detected: "ainda não detectado — eng+ara serão usados",
    picker_none_yet: "nada detectado ainda",
    picker_uncertain: "Incerto",
    picker_model_missing: "modelo não instalado",
    picker_detected: "Detectado",
    engine_header: "Mecanismo de OCR",
    engine_qari_sub: "não verificado: nenhum teste o executou, apenas árabe",
    picker_qari_no_models: "sem leitor: Qari não foi verificado e esta compilação não traz modelo",
    picker_qari_no_avx2: "esta CPU não tem AVX2",
    picker_qari_not_x86: "precisa de uma CPU x86-64",
    picker_qari_arabic_only: "Qari não foi verificado e não traz modelo, por isso a escolha de idioma está desativada",
    new_tab: "Início",
    settings: "Configurações",
    interface_language: "Idioma da interface",
    ui_lang_no_strings: "Ainda não traduzido",
    ui_lang_no_glyphs: "A janela ainda não consegue desenhar este alfabeto",
    files_mode: "Arquivos",
    folders_mode: "Pastas",
    open_folder: "Abrir pasta",
    empty_folder: "Esta pasta está vazia",
    hidden_shown: "Mostrando ocultos",
    add_word: "Adicionar",
    cancel_word: "Cancelar",
    no_folder: "Nenhuma pasta aberta",
    tabs: "Abas",
    waiting: "Aguardando",
    done: "Concluído",
    edit_saved: "guardado",
    edit_unsaved: "alterações por guardar",
    edit_nothing_to_undo: "nada para desfazer",
    edit_no_paragraph_join: "este editor muda o texto dentro de um parágrafo; acrescentar ou juntar parágrafos ainda não está feito, por isso o ficheiro fica como está",
    edit_refused: "essa alteração mudaria mais do que o texto pedido, por isso o ficheiro fica como está",
    edit_refused_position: "o editor não encontrou o texto que ia alterar, por isso nada foi mudado; abra o ficheiro outra vez e tente de novo",
    edit_select_first: "selecione texto primeiro e depois peça o estilo",
};

/// The phrases the picker shows under the chosen target, one per loss kind, in
/// the order the kinds are declared. Short on purpose: these sit in a small
/// panel and each one answers "what do I give up", not "how does it work".
pub fn loss_phrase(lang: Lang, k: fileconv::LossKind) -> &'static str {
    use fileconv::LossKind::*;
    let t: [&'static str; 9] = match lang {
        Lang::En => [
            "re-encoded",
            "palette limited",
            "text only",
            "characters read from pixels",
            "geometry only",
            "one frame only",
            "sound only",
            "fixed resolution",
            "structure rebuilt",
        ],
        Lang::Ar => [
            "معاد ترميزه",
            "لوحة ألوان محدودة",
            "النص فقط",
            "حروف مقروءة من البكسلات",
            "الهندسة فقط",
            "إطار واحد فقط",
            "الصوت فقط",
            "دقة ثابتة",
            "بنية معاد بناؤها",
        ],
        Lang::Fr => [
            "réencodé",
            "palette limitée",
            "texte seulement",
            "caractères lus dans les pixels",
            "géométrie seulement",
            "une seule image",
            "son seulement",
            "résolution fixe",
            "structure reconstruite",
        ],
        Lang::De => [
            "neu kodiert",
            "begrenzte Farbpalette",
            "nur Text",
            "Zeichen aus Pixeln gelesen",
            "nur Geometrie",
            "nur ein Einzelbild",
            "nur Ton",
            "feste Auflösung",
            "Struktur neu aufgebaut",
        ],
        Lang::Es => [
            "recodificado",
            "paleta limitada",
            "solo texto",
            "caracteres leídos de los píxeles",
            "solo geometría",
            "solo un fotograma",
            "solo sonido",
            "resolución fija",
            "estructura reconstruida",
        ],
        Lang::Tr => [
            "yeniden kodlanır",
            "sınırlı palet",
            "yalnız metin",
            "piksellerden okunan karakterler",
            "yalnız geometri",
            "yalnız tek kare",
            "yalnız ses",
            "sabit çözünürlük",
            "yapı yeniden kurulur",
        ],
        Lang::Ru => [
            "перекодируется",
            "ограниченная палитра",
            "только текст",
            "символы прочитаны с пикселей",
            "только геометрия",
            "только один кадр",
            "только звук",
            "фиксированное разрешение",
            "структура пересобрана",
        ],
        Lang::Uk => [
            "перекодовується",
            "обмежена палітра",
            "лише текст",
            "символи прочитано з пікселів",
            "лише геометрія",
            "лише один кадр",
            "лише звук",
            "фіксована роздільність",
            "структуру перезібрано",
        ],
        Lang::Fa => [
            "دوباره رمزگذاری می‌شود",
            "پالت محدود",
            "فقط متن",
            "نویسه‌ها از پیکسل‌ها خوانده می‌شوند",
            "فقط هندسه",
            "فقط یک فریم",
            "فقط صدا",
            "تفکیک‌پذیری ثابت",
            "ساختار بازسازی می‌شود",
        ],
        Lang::Pt => [
            "recodificado",
            "paleta limitada",
            "só texto",
            "caracteres lidos dos pixels",
            "só geometria",
            "só um quadro",
            "só som",
            "resolução fixa",
            "estrutura reconstruída",
        ],
    };
    t[match k {
        Reencoded => 0,
        PaletteLimited => 1,
        TextOnly => 2,
        RecognisedText => 3,
        GeometryOnly => 4,
        OneFrame => 5,
        SoundOnly => 6,
        Rasterised => 7,
        StructureRebuilt => 8,
    }]
}

pub fn s(lang: Lang) -> &'static S {
    match lang {
        Lang::En => &EN,
        Lang::Ar => &AR,
        Lang::Fr => &FR,
        Lang::De => &DE,
        Lang::Es => &ES,
        Lang::Tr => &TR,
        Lang::Ru => &RU,
        Lang::Uk => &UK,
        Lang::Pt => &PT,
        Lang::Fa => &FA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A slot still holding the English word is a slot nobody filled: every
    // language but English carries its own word for this stage.
    #[test]
    fn every_language_but_english_has_its_own_encoding_word() {
        for info in ALL {
            let w = stage_words(info.lang);
            assert!(
                !w.encoding.trim().is_empty(),
                "{:?} has no word for this stage",
                info.lang
            );
            if info.lang != Lang::En {
                assert_ne!(
                    w.encoding, "encoding",
                    "{:?} still shows the English word",
                    info.lang
                );
            }
        }
    }

}

/// The guard for the refusal sentences: every kind, every language.
///
/// The tuple match in `refusal_words` has no wildcard arm, so the compiler
/// already refuses a kind that exists in the enum and nowhere else. What the
/// compiler cannot see is a sentence that is present and empty, or one that
/// drops the fact its kind carries, and that is what this walks.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod every_kind_has_a_sentence {
    use super::*;
    use fileconv::RefusalKind as R;

    /// One instance of every kind the code can produce.
    ///
    /// This list is only as long as someone remembered, which is why `word`
    /// below matches the same kinds with no wildcard arm: a kind added to the
    /// enum stops this module compiling until it is added here as well.
    fn one_of_each() -> Vec<R> {
        vec![
            R::InputNotFound,
            R::Unidentified { name_ext: "psd".into() },
            R::NotImplemented { from_ext: "aiff".into(), from_kind: "audio".into(), to_ext: "png".into() },
            R::RecognisedNotCarried { format: "Photoshop document".into(), name_ext: "psd".into() },
            R::EmptyDocument,
            R::NoTextFound,
            R::ToolMissing { tool: "a program".into() },
            R::LanguageDataMissing { lang: "ar".into() },
            R::Unreadable { kind: "image".into() },
            R::WriteFailed,
            R::RepairFailed {
                what: fileconv::base::refusal::RepairKind::JpegTail,
                inner: Box::new(R::WriteFailed),
                copy: "/tmp/repaired.pdf".into(),
            },
            R::RepairNotWritten { what: fileconv::base::refusal::RepairKind::JpegTail, folder: "/tmp".into() },
            R::Failed,
            R::ConverterStopped { path: "report.docx".into() },
        ]
    }

    /// The name of each kind, matched with no wildcard arm on purpose.
    fn word(k: &R) -> &'static str {
        match k {
            R::InputNotFound => "input_not_found",
            R::Unidentified { .. } => "unidentified",
            R::NotImplemented { .. } => "not_implemented",
            R::RecognisedNotCarried { .. } => "recognised_not_carried",
            R::EmptyDocument => "empty_document",
            R::NoTextFound => "no_text_found",
            R::ToolMissing { .. } => "tool_missing",
            R::LanguageDataMissing { .. } => "language_data_missing",
            R::Unreadable { .. } => "unreadable",
            R::WriteFailed => "write_failed",
            R::RepairFailed { .. } => "repair_failed",
            R::RepairNotWritten { .. } => "repair_not_written",
            R::Failed => "failed",
            R::ConverterStopped { .. } => "converter_stopped",
        }
    }

    #[test]
    fn every_kind_has_a_sentence_in_every_language() {
        let kinds = one_of_each();
        let mut pairs = 0usize;
        for info in ALL {
            for k in &kinds {
                let s = refusal_words(info.lang, k);
                pairs += 1;
                assert!(
                    !s.trim().is_empty(),
                    "{} has no sentence for {}",
                    info.code,
                    word(k)
                );
                assert!(
                    !s.contains("{}") && !s.contains('{'),
                    "{} for {} still holds a format placeholder: {s}",
                    info.code,
                    word(k)
                );
            }
        }
        assert_eq!(pairs, kinds.len() * ALL.len(), "every pair is walked");
    }

    #[test]
    fn a_sentence_that_carries_a_fact_states_it() {
        for info in ALL {
            // A format the build recognised has to be named in the sentence, or
            // the person is told nothing they did not already know from the name
            // of their own file.
            let k = R::RecognisedNotCarried {
                format: "Photoshop document".into(),
                name_ext: "psd".into(),
            };
            let s = refusal_words(info.lang, &k);
            assert!(
                s.contains("Photoshop document"),
                "{} does not name the format it recognised: {s}",
                info.code
            );
        }
    }
}
