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
    LangInfo { lang: Lang::Ru, code: "ru", native: "Русский", rtl: false },
    LangInfo { lang: Lang::Tr, code: "tr", native: "Türkçe", rtl: false },
    LangInfo { lang: Lang::Uk, code: "uk", native: "Українська", rtl: false },
];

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
    SettingRow { code: "pt", label: "Portuguese", native: "Português", rtl: false, lang: None, sample: "Idioma da interface" },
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
            format!("{} {}", n, if n == 1 { one } else { many })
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
                3..=10 => format!("{} {}", crate::wui::strings::ar_digits(n), f[2]),
                _ => format!("{} {}", crate::wui::strings::ar_digits(n), f[3]),
            }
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
            two_forms(n, one, many)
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
            two_forms(n, one, many)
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
            two_forms(n, one, many)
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
            one_form(n, w)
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
            one_form(n, w)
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
            three_forms(n, one, few, many)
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
            three_forms(n, one, few, many)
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
        
        Lang::Fr => two_forms(n, "chemin ignoré", "chemins ignorés"),
        Lang::De => two_forms(n, "Pfad übersprungen", "Pfade übersprungen"),
        Lang::Es => two_forms(n, "ruta omitida", "rutas omitidas"),
        Lang::Tr => one_form(n, "yol atlandı"),
        Lang::Fa => one_form(n, "مسیر نادیده گرفته شد"),
        Lang::Ru => three_forms(n, "путь пропущен", "пути пропущено", "путей пропущено"),
        Lang::Uk => three_forms(n, "шлях пропущено", "шляхи пропущено", "шляхів пропущено"),
    }
}

pub fn hidden_line(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{} hidden", counted(lang, Noun::File, n)),
        Lang::Ar => match n {
            1 => "ملف واحد مخفي".to_string(),
            2 => "ملفان مخفيان".to_string(),
            3..=10 => format!("{} ملفات مخفية", crate::wui::strings::ar_digits(n)),
            _ => format!("{} ملفًا مخفيًا", crate::wui::strings::ar_digits(n)),
        },
        Lang::Fr => two_forms(n, "fichier masqué", "fichiers masqués"),
        Lang::De => two_forms(n, "Datei versteckt", "Dateien versteckt"),
        Lang::Es => two_forms(n, "archivo oculto", "archivos ocultos"),
        Lang::Tr => one_form(n, "dosya gizli"),
        Lang::Fa => one_form(n, "پرونده پنهان"),
        Lang::Ru => three_forms(n, "файл скрыт", "файла скрыто", "файлов скрыто"),
        Lang::Uk => three_forms(n, "файл приховано", "файли приховано", "файлів приховано"),
    }
}

struct StageWords {
    reading: &'static str,
    cleaning: &'static str,
    recognizing: &'static str,
    assembling: &'static str,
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
            page: "page",
            of: "of",
        },
        Lang::Ar => StageWords {
            reading: "قراءة الملف",
            cleaning: "تنظيف الصورة",
            recognizing: "التعرف على النص",
            assembling: "تجميع النص",
            page: "صفحة",
            of: "من",
        },
        Lang::Fr => StageWords {
            reading: "lecture du fichier",
            cleaning: "nettoyage de l'image",
            recognizing: "reconnaissance du texte",
            assembling: "assemblage du texte",
            page: "page",
            of: "sur",
        },
        Lang::De => StageWords {
            reading: "Eingabe wird gelesen",
            cleaning: "Bild wird bereinigt",
            recognizing: "Text wird erkannt",
            assembling: "Text wird zusammengesetzt",
            page: "Seite",
            of: "von",
        },
        Lang::Es => StageWords {
            reading: "leyendo la entrada",
            cleaning: "limpiando la imagen",
            recognizing: "reconociendo el texto",
            assembling: "ensamblando el texto",
            page: "página",
            of: "de",
        },
        Lang::Tr => StageWords {
            reading: "girdi okunuyor",
            cleaning: "görüntü temizleniyor",
            recognizing: "metin tanınıyor",
            assembling: "metin birleştiriliyor",
            page: "sayfa",
            of: "/",
        },
        Lang::Ru => StageWords {
            reading: "чтение входного файла",
            cleaning: "очистка изображения",
            recognizing: "распознавание текста",
            assembling: "сборка текста",
            page: "страница",
            of: "из",
        },
        Lang::Uk => StageWords {
            reading: "читання вхідного файлу",
            cleaning: "очищення зображення",
            recognizing: "розпізнавання тексту",
            assembling: "збирання тексту",
            page: "сторінка",
            of: "з",
        },
        Lang::Fa => StageWords {
            reading: "خواندن ورودی",
            cleaning: "پاک‌سازی تصویر",
            recognizing: "تشخیص متن",
            assembling: "ترکیب متن",
            page: "صفحه",
            of: "از",
        },
    }
}

pub fn stage_line(lang: Lang, st: crate::progress::Stage) -> Option<String> {
    use crate::progress::Stage;
    let w = stage_words(lang);
    Some(match st {
        Stage::None => return None,
        Stage::Reading => w.reading.to_string(),
        Stage::Cleaning => w.cleaning.to_string(),
        Stage::Recognizing => w.recognizing.to_string(),
        Stage::Assembling => w.assembling.to_string(),
        
        Stage::Page { n, of } => match lang {
            Lang::Ar => format!("{} {} {} {}", w.page, ar_digits(n), w.of, ar_digits(of)),
            Lang::En | Lang::Fr | Lang::De | Lang::Es | Lang::Tr | Lang::Ru | Lang::Uk | Lang::Fa => {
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
    }
}

pub fn size_text(lang: Lang, bytes: u64) -> String {
    let w = size_words(lang);
    let (n, unit) = if bytes < 1024 {
        (bytes.to_string(), w.b)
    } else if bytes < 1024 * 1024 {
        (format!("{}", (bytes + 512) / 1024), w.kb)
    } else {
        let tenths = (bytes * 10 + 524_288) / 1_048_576;
        (format!("{}{}{}", tenths / 10, w.sep, tenths % 10), w.mb)
    };
    
    let n = match lang {
        Lang::Ar => ar_digits_in(&n),
        Lang::En | Lang::Fr | Lang::De | Lang::Es | Lang::Tr | Lang::Ru | Lang::Uk | Lang::Fa => n,
    };
    format!("{n} {unit}")
}

fn two_forms(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

fn one_form(n: usize, word: &str) -> String {
    format!("{} {}", n, word)
}

fn three_forms(n: usize, one: &str, few: &str, many: &str) -> String {
    let (tens, hundreds) = (n % 10, n % 100);
    let word = if tens == 1 && hundreds != 11 {
        one
    } else if (2..=4).contains(&tens) && !(12..=14).contains(&hundreds) {
        few
    } else {
        many
    };
    format!("{} {}", n, word)
}

pub fn ar_digits(n: usize) -> String {
    ar_digits_in(&n.to_string())
}

fn ar_digits_in(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_u32('٠' as u32 + d).unwrap_or(c),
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

pub fn warning_words(lang: Lang, w: &sigha_formats::warn::Warning) -> String {
    use sigha_formats::warn::Warning as W;
    use sigha_formats::warn::ContainerIssue as CI;
    match (lang, w) {
        (Lang::En, W::NoteMissing) => "A note is referred to that the document does not have.".into(),
        (Lang::Ar, W::NoteMissing) => "المستند يشير إلى حاشية غير موجودة فيه.".into(),
        (Lang::Fr, W::NoteMissing) => "Le document fait référence à une note qu'il n'a pas.".into(),
        (Lang::De, W::NoteMissing) => "Das Dokument verweist auf eine Anmerkung, die es nicht hat.".into(),
        (Lang::Es, W::NoteMissing) => "El documento hace referencia a una nota que no tiene.".into(),
        (Lang::Tr, W::NoteMissing) => "Belge, sahip olmadığı bir nota başvuruyor.".into(),
        (Lang::Ru, W::NoteMissing) => "Документ ссылается на примечание, которого в нём нет.".into(),
        (Lang::Uk, W::NoteMissing) => "Документ посилається на примітку, якої в ньому немає.".into(),
        (Lang::Fa, W::NoteMissing) => "سند به حاشیه‌ای اشاره می‌کند که در آن نیست.".into(),
        (Lang::En, W::PictureLinked) => "A picture linked from outside the document was left out.".into(),
        (Lang::Ar, W::PictureLinked) => "حُذفت صورة مرتبطة من خارج المستند.".into(),
        (Lang::Fr, W::PictureLinked) => "Une image liée de l'extérieur du document a été omise.".into(),
        (Lang::De, W::PictureLinked) => "Ein von außerhalb des Dokuments verknüpftes Bild wurde weggelassen.".into(),
        (Lang::Es, W::PictureLinked) => "Se omitió una imagen enlazada desde fuera del documento.".into(),
        (Lang::Tr, W::PictureLinked) => "Belgenin dışından bağlantılı bir resim çıkarıldı.".into(),
        (Lang::Ru, W::PictureLinked) => "Изображение, связанное извне документа, было пропущено.".into(),
        (Lang::Uk, W::PictureLinked) => "Зображення, пов'язане ззовні документа, було пропущено.".into(),
        (Lang::Fa, W::PictureLinked) => "تصویر پیوندشده از بیرون سند حذف شد.".into(),
        (Lang::En, W::DrawingEmpty) => "A drawing with no picture in it was left out.".into(),
        (Lang::Ar, W::DrawingEmpty) => "حُذف رسم لا صورة فيه.".into(),
        (Lang::Fr, W::DrawingEmpty) => "Un dessin sans image a été omis.".into(),
        (Lang::De, W::DrawingEmpty) => "Eine Zeichnung ohne Bild wurde weggelassen.".into(),
        (Lang::Es, W::DrawingEmpty) => "Se omitió un dibujo sin imagen.".into(),
        (Lang::Tr, W::DrawingEmpty) => "İçinde resim olmayan bir çizim çıkarıldı.".into(),
        (Lang::Ru, W::DrawingEmpty) => "Рисунок без изображения был пропущен.".into(),
        (Lang::Uk, W::DrawingEmpty) => "Рисунок без зображення було пропущено.".into(),
        (Lang::Fa, W::DrawingEmpty) => "رسمی که تصویری در آن نیست حذف شد.".into(),
        (Lang::En, W::PictureMissing { .. }) => "A picture the document names is not in it.".into(),
        (Lang::Ar, W::PictureMissing { .. }) => "صورة يذكرها المستند غير موجودة فيه.".into(),
        (Lang::Fr, W::PictureMissing { .. }) => "Une image nommée par le document n'y est pas.".into(),
        (Lang::De, W::PictureMissing { .. }) => "Ein Bild, das das Dokument nennt, ist nicht darin.".into(),
        (Lang::Es, W::PictureMissing { .. }) => "Una imagen que el documento nombra no está en él.".into(),
        (Lang::Tr, W::PictureMissing { .. }) => "Belgenin adını verdiği bir resim içinde yok.".into(),
        (Lang::Ru, W::PictureMissing { .. }) => "Изображение, названное в документе, в нём отсутствует.".into(),
        (Lang::Uk, W::PictureMissing { .. }) => "Зображення, назване в документі, у ньому відсутнє.".into(),
        (Lang::Fa, W::PictureMissing { .. }) => "تصویری که سند نام می‌برد در آن نیست.".into(),
        (Lang::En, W::NotAPicture { .. }) => "A file named as a picture is not one, and was left out.".into(),
        (Lang::Ar, W::NotAPicture { .. }) => "حُذف ملف مسمّى صورة وهو ليس صورة.".into(),
        (Lang::Fr, W::NotAPicture { .. }) => "Un fichier nommé comme une image n'en est pas une, et a été omis.".into(),
        (Lang::De, W::NotAPicture { .. }) => "Eine als Bild benannte Datei ist keins und wurde weggelassen.".into(),
        (Lang::Es, W::NotAPicture { .. }) => "Un archivo nombrado como imagen no lo es, y se omitió.".into(),
        (Lang::Tr, W::NotAPicture { .. }) => "Resim olarak adlandırılan bir dosya resim değil ve çıkarıldı.".into(),
        (Lang::Ru, W::NotAPicture { .. }) => "Файл, названный изображением, им не является и был пропущен.".into(),
        (Lang::Uk, W::NotAPicture { .. }) => "Файл, названий зображенням, ним не є і був пропущений.".into(),
        (Lang::Fa, W::NotAPicture { .. }) => "پرونده‌ای که به نام تصویر آمده تصویر نیست و حذف شد.".into(),
        (Lang::En, W::SizeMismatch { .. }) => "A part of the file did not match its recorded size, and was read anyway.".into(),
        (Lang::Ar, W::SizeMismatch { .. }) => "جزء من الملف لا يطابق حجمه المسجّل، وقُرئ مع ذلك.".into(),
        (Lang::Fr, W::SizeMismatch { .. }) => "Une partie du fichier ne correspond pas à sa taille enregistrée, et a été lue quand même.".into(),
        (Lang::De, W::SizeMismatch { .. }) => "Ein Teil der Datei stimmte nicht mit seiner verzeichneten Größe überein und wurde trotzdem gelesen.".into(),
        (Lang::Es, W::SizeMismatch { .. }) => "Una parte del archivo no coincide con su tamaño registrado, y se leyó de todos modos.".into(),
        (Lang::Tr, W::SizeMismatch { .. }) => "Dosyanın bir bölümü kayıtlı boyutuyla uyuşmuyor ve yine de okundu.".into(),
        (Lang::Ru, W::SizeMismatch { .. }) => "Часть файла не соответствует записанному размеру и всё же была прочитана.".into(),
        (Lang::Uk, W::SizeMismatch { .. }) => "Частина файлу не відповідає записаному розміру і все ж була прочитана.".into(),
        (Lang::Fa, W::SizeMismatch { .. }) => "بخشی از پرونده با اندازه ثبت‌شده‌اش نمی‌خواند و با این حال خوانده شد.".into(),
        (Lang::En, W::ChecksumMismatch { .. }) => "A part of the file failed its check, and was read anyway. It may be damaged.".into(),
        (Lang::Ar, W::ChecksumMismatch { .. }) => "جزء من الملف فشل فحصه، وقُرئ مع ذلك. قد يكون تالفاً.".into(),
        (Lang::Fr, W::ChecksumMismatch { .. }) => "Une partie du fichier a échoué à son contrôle, et a été lue quand même. Elle est peut-être endommagée.".into(),
        (Lang::De, W::ChecksumMismatch { .. }) => "Ein Teil der Datei bestand seine Prüfung nicht und wurde trotzdem gelesen. Er könnte beschädigt sein.".into(),
        (Lang::Es, W::ChecksumMismatch { .. }) => "Una parte del archivo no pasó su verificación, y se leyó de todos modos. Puede estar dañada.".into(),
        (Lang::Tr, W::ChecksumMismatch { .. }) => "Dosyanın bir bölümü denetimden geçemedi ve yine de okundu. Bozuk olabilir.".into(),
        (Lang::Ru, W::ChecksumMismatch { .. }) => "Часть файла не прошла проверку и всё же была прочитана. Возможно, она повреждена.".into(),
        (Lang::Uk, W::ChecksumMismatch { .. }) => "Частина файлу не пройшла перевірку і все ж була прочитана. Можливо, вона пошкоджена.".into(),
        (Lang::Fa, W::ChecksumMismatch { .. }) => "بخشی از پرونده آزمون خود را رد نکرد و با این حال خوانده شد. ممکن است خراب باشد.".into(),
        (Lang::En, W::ImageIncomplete) => "The image file ends early, so part of the picture is missing.".into(),
        (Lang::Ar, W::ImageIncomplete) => "ملف الصورة ناقص، لذلك جزء من الصورة غير موجود.".into(),
        (Lang::Fr, W::ImageIncomplete) => "Le fichier image se termine tôt, une partie de l'image manque.".into(),
        (Lang::De, W::ImageIncomplete) => "Die Bilddatei endet zu früh, ein Teil des Bildes fehlt.".into(),
        (Lang::Es, W::ImageIncomplete) => "El archivo de imagen termina antes, falta parte de la imagen.".into(),
        (Lang::Tr, W::ImageIncomplete) => "Görüntü dosyası erken bitiyor, resmin bir kısmı eksik.".into(),
        (Lang::Ru, W::ImageIncomplete) => "Файл изображения обрывается раньше, часть картинки отсутствует.".into(),
        (Lang::Uk, W::ImageIncomplete) => "Файл зображення обривається раніше, частини картинки немає.".into(),
        (Lang::Fa, W::ImageIncomplete) => "پرونده تصویر زود تمام می‌شود و بخشی از تصویر نیست.".into(),
        
        (Lang::En, W::PictureDropped { page, .. }) => format!("A picture on page {page} could not be drawn."),
        (Lang::Ar, W::PictureDropped { page, .. }) => format!("تعذّر رسم صورة في الصفحة {page}."),
        (Lang::Fr, W::PictureDropped { page, .. }) => format!("Une image de la page {page} n'a pas pu être dessinée."),
        (Lang::De, W::PictureDropped { page, .. }) => format!("Ein Bild auf Seite {page} konnte nicht gezeichnet werden."),
        (Lang::Es, W::PictureDropped { page, .. }) => format!("No se pudo dibujar una imagen de la página {page}."),
        (Lang::Tr, W::PictureDropped { page, .. }) => format!("{page}. sayfadaki bir resim çizilemedi."),
        (Lang::Ru, W::PictureDropped { page, .. }) => format!("Изображение на странице {page} не удалось нарисовать."),
        (Lang::Uk, W::PictureDropped { page, .. }) => format!("Зображення на сторінці {page} не вдалося намалювати."),
        (Lang::Fa, W::PictureDropped { page, .. }) => format!("تصویری در صفحهٔ {page} کشیده نشد."),
        
        (Lang::En, W::CommentDropped { .. }) => "Comments in this document were not carried over, so the converted file has none of them.".into(),
        (Lang::Ar, W::CommentDropped { .. }) => "تعليقات في هذا المستند لم تُنقل، فليس في الملف المحوَّل أي منها.".into(),
        (Lang::Fr, W::CommentDropped { .. }) => "Des commentaires de ce document n'ont pas été repris, le fichier converti n'en contient aucun.".into(),
        (Lang::De, W::CommentDropped { .. }) => "Kommentare aus diesem Dokument wurden nicht übernommen, die konvertierte Datei enthält keinen davon.".into(),
        (Lang::Es, W::CommentDropped { .. }) => "Los comentarios de este documento no se trasladaron, el archivo convertido no contiene ninguno.".into(),
        (Lang::Tr, W::CommentDropped { .. }) => "Bu belgedeki yorumlar aktarılmadı, dönüştürülen dosyada hiçbiri yok.".into(),
        (Lang::Ru, W::CommentDropped { .. }) => "Комментарии из этого документа не перенесены, в преобразованном файле их нет.".into(),
        (Lang::Uk, W::CommentDropped { .. }) => "Коментарі з цього документа не перенесено, у перетвореному файлі їх немає.".into(),
        (Lang::Fa, W::CommentDropped { .. }) => "نظرهای این سند منتقل نشدند و در پرونده تبدیل‌شده هیچ‌کدام نیست.".into(),
        
        (Lang::En, W::PictureReplaced { .. }) => {
            "Pictures in this document could not be read, so lines of text stand where they were.".into()
        }
        (Lang::Ar, W::PictureReplaced { .. }) => "صور في هذا المستند تعذّرت قراءتها، فحلّ نص مكانها.".into(),
        (Lang::Fr, W::PictureReplaced { .. }) => {
            "Des images de ce document n'ont pas pu être lues, un texte les remplace.".into()
        }
        (Lang::De, W::PictureReplaced { .. }) => {
            "Bilder in diesem Dokument konnten nicht gelesen werden, an ihrer Stelle steht Text.".into()
        }
        (Lang::Es, W::PictureReplaced { .. }) => {
            "No se pudieron leer algunas imágenes de este documento, en su lugar hay texto.".into()
        }
        (Lang::Tr, W::PictureReplaced { .. }) => {
            "Bu belgedeki bazı resimler okunamadı, yerlerinde metin duruyor.".into()
        }
        (Lang::Ru, W::PictureReplaced { .. }) => {
            "Не удалось прочитать изображения из этого документа, вместо них стоит текст.".into()
        }
        (Lang::Uk, W::PictureReplaced { .. }) => {
            "Не вдалося прочитати зображення з цього документа, замість них стоїть текст.".into()
        }
        (Lang::Fa, W::PictureReplaced { .. }) => {
            "تصویرهایی از این سند خوانده نشدند و به‌جای آن‌ها متن آمده است.".into()
        }
        (Lang::En, W::OcrEngineDigits { major, minor }) => format!(
            "The OCR engine on this machine is version {major}.{minor}; it misreads Arabic digits, so numbers and percentages here may be wrong."
        ),
        (Lang::Ar, W::OcrEngineDigits { major, minor }) => format!(
            "محرّك التعرّف الضوئي على هذا الجهاز إصدار {major}.{minor}، وهو يقرأ الأرقام العربية خطأً، فقد تكون الأرقام والنسب هنا غير صحيحة."
        ),
        (Lang::Fr, W::OcrEngineDigits { major, minor }) => format!(
            "Le moteur de reconnaissance de ce poste est en version {major}.{minor} ; il lit mal les chiffres arabes, donc les nombres et les pourcentages ici peuvent être faux."
        ),
        (Lang::De, W::OcrEngineDigits { major, minor }) => format!(
            "Die Texterkennung auf diesem Rechner ist Version {major}.{minor}; sie liest arabische Ziffern falsch, Zahlen und Prozentwerte hier können also falsch sein."
        ),
        (Lang::Es, W::OcrEngineDigits { major, minor }) => format!(
            "El motor de reconocimiento de este equipo es la versión {major}.{minor}; lee mal los dígitos árabes, así que los números y porcentajes de aquí pueden estar mal."
        ),
        (Lang::Tr, W::OcrEngineDigits { major, minor }) => format!(
            "Bu makinedeki metin tanıma sürüm {major}.{minor}; Arap rakamlarını yanlış okuyor, buradaki sayılar ve yüzdeler yanlış olabilir."
        ),
        (Lang::Ru, W::OcrEngineDigits { major, minor }) => format!(
            "Распознавание текста на этой машине — версии {major}.{minor}; оно неверно читает арабские цифры, поэтому числа и проценты здесь могут быть неверными."
        ),
        (Lang::Uk, W::OcrEngineDigits { major, minor }) => format!(
            "Розпізнавання тексту на цій машині — версії {major}.{minor}; воно хибно читає арабські цифри, тож числа й відсотки тут можуть бути неправильними."
        ),
        (Lang::Fa, W::OcrEngineDigits { major, minor }) => format!(
            "موتور تشخیص متن روی این دستگاه نسخهٔ {major}.{minor} است و رقم‌های عربی را اشتباه می‌خواند، پس عددها و درصدهای اینجا ممکن است نادرست باشند."
        ),
        (Lang::En, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "The file that holds this video ends {count} bytes short of a whole packet, so its last packets are missing."
        ),
        (Lang::Ar, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "ينتهي الملف الذي يحتوي هذا الفيديو قبل اكتمال آخر حزمة بـ{count} بايت، لذا فإن الحزم الأخيرة فيه مفقودة."
        ),
        (Lang::Fr, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "Le fichier qui contient cette vidéo s'arrête {count} octets avant la fin d'un paquet, donc ses derniers paquets manquent."
        ),
        (Lang::De, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "Die Datei mit diesem Video endet {count} Bytes vor dem Ende eines Pakets, daher fehlen ihre letzten Pakete."
        ),
        (Lang::Es, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "El archivo que contiene este vídeo termina {count} bytes antes de completar un paquete, así que faltan sus últimos paquetes."
        ),
        (Lang::Tr, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "Bu videoyu içeren dosya bir paketin sonundan {count} bayt önce bitiyor, bu yüzden son paketleri eksik."
        ),
        (Lang::Ru, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "Файл с этим видео обрывается за {count} байт до конца пакета, поэтому его последние пакеты отсутствуют."
        ),
        (Lang::Uk, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "Файл із цим відео обривається за {count} байтів до кінця пакета, тому його останні пакети відсутні."
        ),
        (Lang::Fa, W::ContainerNote { issue: CI::TrailingBytes, count }) => format!(
            "فایلی که این ویدیو را در خود دارد {count} بایت پیش از پایان یک بسته تمام می‌شود، پس بسته‌های آخر آن از دست رفته است."
        ),
        (Lang::En, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "One entry in this file's stream list was not read, so a stream in it may be missing.".into()
        }
        (Lang::Ar, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "لم يُقرأ مُدخل واحد في قائمة مسارات هذا الملف، لذا قد يكون أحد المسارات مفقودًا.".into()
        }
        (Lang::Fr, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "Une entrée de la liste des flux de ce fichier n'a pas été lue, donc un flux peut manquer.".into()
        }
        (Lang::De, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "Ein Eintrag in der Stromliste dieser Datei wurde nicht gelesen, daher kann ein Strom fehlen.".into()
        }
        (Lang::Es, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "No se leyó una entrada de la lista de flujos de este archivo, así que puede faltar un flujo.".into()
        }
        (Lang::Tr, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "Bu dosyanın akış listesindeki bir girdi okunmadı, bu yüzden bir akış eksik olabilir.".into()
        }
        (Lang::Ru, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "Одна запись в списке потоков этого файла не была прочитана, поэтому один поток может отсутствовать.".into()
        }
        (Lang::Uk, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "Один запис у списку потоків цього файлу не прочитано, тому один потік може бути відсутній.".into()
        }
        (Lang::Fa, W::ContainerNote { issue: CI::Skipped, count: 1 }) => {
            "یک مورد از فهرست جریان‌های این فایل خوانده نشد، پس ممکن است یک جریان از دست رفته باشد.".into()
        }
        (Lang::En, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} entries in this file's stream list were not read, so a stream in it may be missing."
        ),
        (Lang::Ar, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "لم تُقرأ {count} مُدخلات في قائمة مسارات هذا الملف، لذا قد تكون بعض المسارات مفقودة."
        ),
        (Lang::Fr, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} entrées de la liste des flux de ce fichier n'ont pas été lues, donc des flux peuvent manquer."
        ),
        (Lang::De, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} Einträge in der Stromliste dieser Datei wurden nicht gelesen, daher können Ströme fehlen."
        ),
        (Lang::Es, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "No se leyeron {count} entradas de la lista de flujos de este archivo, así que pueden faltar flujos."
        ),
        (Lang::Tr, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "Bu dosyanın akış listesindeki {count} girdi okunmadı, bu yüzden bazı akışlar eksik olabilir."
        ),
        (Lang::Ru, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} записей в списке потоков этого файла не были прочитаны, поэтому часть потоков может отсутствовать."
        ),
        (Lang::Uk, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} записів у списку потоків цього файлу не прочитано, тому частина потоків може бути відсутня."
        ),
        (Lang::Fa, W::ContainerNote { issue: CI::Skipped, count }) => format!(
            "{count} مورد از فهرست جریان‌های این فایل خوانده نشد، پس ممکن است برخی جریان‌ها از دست رفته باشند."
        ),
        (Lang::En, W::TextGuessed { guessed, total }) => format!(
            "Part of the text in this file was guessed: {guessed} of {total} characters are not the characters the font defines."
        ),
        (Lang::Ar, W::TextGuessed { guessed, total }) => format!(
            "جُزء من نص هذا الملف حُزر: {guessed} من {total} حرفًا ليست الأحرف التي يعرّفها الخط."
        ),
        (Lang::Fr, W::TextGuessed { guessed, total }) => format!(
            "Une partie du texte de ce fichier a été devinée : {guessed} caractères sur {total} ne sont pas ceux que la police définit."
        ),
        (Lang::De, W::TextGuessed { guessed, total }) => format!(
            "Ein Teil des Textes in dieser Datei wurde geraten: {guessed} von {total} Zeichen sind nicht die Zeichen, die die Schrift definiert."
        ),
        (Lang::Es, W::TextGuessed { guessed, total }) => format!(
            "Parte del texto de este archivo se adivinó: {guessed} de {total} caracteres no son los que define la fuente."
        ),
        (Lang::Tr, W::TextGuessed { guessed, total }) => format!(
            "Bu dosyadaki metnin bir kısmı tahmin edildi: {total} karakterden {guessed} tanesi yazı tipinin tanımladığı karakterler değil."
        ),
        (Lang::Ru, W::TextGuessed { guessed, total }) => format!(
            "Часть текста в этом файле угадана: {guessed} из {total} символов — не те, что определяет шрифт."
        ),
        (Lang::Uk, W::TextGuessed { guessed, total }) => format!(
            "Частину тексту в цьому файлі вгадано: {guessed} із {total} символів — не ті, що визначає шрифт."
        ),
        (Lang::Fa, W::TextGuessed { guessed, total }) => format!(
            "بخشی از متن این فایل حدس زده شد: {guessed} از {total} نویسه، نویسه‌هایی نیستند که قلم تعریف می‌کند."
        ),

    }
}

fn source_name<'a>(ext: &'a str, kind: &'a str) -> &'a str {
    if crate::kind_of(ext) == kind {
        ext
    } else {
        kind
    }
}

pub fn refusal_words(lang: Lang, kind: &crate::RefusalKind) -> String {
    use crate::RefusalKind as R;
    match (lang, kind) {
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
        (Lang::En, R::RepairFailed { inner, .. }) => format!(
            "A repair was tried and the repaired copy still fails. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Ar, R::RepairFailed { inner, .. }) => format!(
            "جُرّب إصلاح الملف، لكن النسخة المُصلَحة ما زالت تفشل. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Fr, R::RepairFailed { inner, .. }) => format!(
            "Une réparation a été tentée et la copie réparée échoue encore. {}",
            refusal_words(lang, inner)
        ),
        (Lang::De, R::RepairFailed { inner, .. }) => format!(
            "Eine Reparatur wurde versucht, und die reparierte Kopie schlägt weiter fehl. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Es, R::RepairFailed { inner, .. }) => format!(
            "Se intentó una reparación y la copia reparada sigue fallando. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Tr, R::RepairFailed { inner, .. }) => format!(
            "Onarım denendi ama onarılan kopya hâlâ başarısız. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Ru, R::RepairFailed { inner, .. }) => format!(
            "Была попытка восстановления, но восстановленная копия всё равно не работает. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Uk, R::RepairFailed { inner, .. }) => format!(
            "Була спроба відновлення, але відновлена копія все одно не працює. {}",
            refusal_words(lang, inner)
        ),
        (Lang::Fa, R::RepairFailed { inner, .. }) => format!(
            "تعمیر انجام شد، اما نسخه تعمیرشده هنوز شکست می‌خورد. {}",
            refusal_words(lang, inner)
        ),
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
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) actions: &'static str,
    pub(crate) open_files: &'static str,
    
    pub(crate) filter_hint: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) open_files_header: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) add_selected: &'static str,
    pub(crate) up: &'static str,
    
    pub(crate) menu: [&'static str; 8],
    
    pub(crate) start_title: &'static str,
    pub(crate) drop_here: &'static str,
    pub(crate) paste_hint: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) paste_action: &'static str,
    pub(crate) paste_no_path: &'static str,
    pub(crate) paste_empty: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) or_pick: &'static str,
    
    pub(crate) size_ready: &'static str,
    
    pub(crate) page_of: &'static str,
    
    pub(crate) convert_word: &'static str,
    
    pub(crate) edit_word: &'static str,
    pub(crate) view_word: &'static str,
    
    pub(crate) info_word: &'static str,
    
    pub(crate) details_word: &'static str,
    
    pub(crate) save_word: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) new_folder_word: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) rename_word: &'static str,
    
    pub(crate) rep_xref: &'static str,
    pub(crate) rep_zip: &'static str,
    pub(crate) rep_jpeg: &'static str,
    pub(crate) rep_utf8: &'static str,
    pub(crate) rep_cp1256: &'static str,
    pub(crate) rep_utf16: &'static str,
    pub(crate) rep_png: &'static str,
    pub(crate) rep_png_dropped: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) not_available: &'static str,
    
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) lang_arabic: &'static str,
    pub(crate) no_preview: &'static str,
    pub(crate) preview_loading: &'static str,
    
    pub(crate) unreadable: &'static str,
    
    pub(crate) not_found: &'static str,
    
    pub(crate) unread_page_one: &'static str,
    pub(crate) unread_pages_two: &'static str,
    pub(crate) unread_pages_many: &'static str,
    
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
    pub(crate) engine_tesseract_sub: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
    pub(crate) engine_qari_sub: &'static str,
    
    pub(crate) picker_qari_no_models: &'static str,
    pub(crate) picker_qari_no_avx2: &'static str,
    pub(crate) picker_qari_not_x86: &'static str,
    
    pub(crate) picker_qari_arabic_only: &'static str,
    
    pub(crate) new_tab: &'static str,
    pub(crate) settings: &'static str,
    
    pub(crate) explorer: &'static str,
    pub(crate) interface_language: &'static str,
    
    pub(crate) ui_lang_no_strings: &'static str,
    pub(crate) ui_lang_no_glyphs: &'static str,
    
    pub(crate) files_mode: &'static str,
    pub(crate) folders_mode: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "held: the surface is named in HELD in i18n_tests"))]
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
}

pub static EN: S = S {
    home_tab: "Home",
    actions: "Actions",
    open_files: "Open files",
    filter_hint: "Filter files",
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
    size_ready: "Size: {size}",
    page_of: "{} of {}",
    convert_word: "Convert",
    edit_word: "Edit",
    view_word: "View",
    info_word: "Info",
    details_word: "Show details",
    save_word: "Save",
    new_folder_word: "New folder",
    rename_word: "Rename",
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
    not_found: "This file was not found",
        unread_page_one: "One page could not be read",
        unread_pages_two: "Two pages could not be read",
        unread_pages_many: "{} pages could not be read",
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
    engine_tesseract_sub: "fast, every installed language",
    engine_qari_sub: "high accuracy, Arabic only",
    picker_qari_no_models: "model files not found",
    picker_qari_no_avx2: "this CPU lacks AVX2",
    picker_qari_not_x86: "needs an x86-64 CPU",
    picker_qari_arabic_only: "Qari reads Arabic only, language choice is off",
    new_tab: "Start",
    settings: "Settings",
    explorer: "Explorer",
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
};

pub static AR: S = S {
    home_tab: "الرئيسية",
    actions: "الإجراءات",
    open_files: "افتح ملفات",
    filter_hint: "تصفية الملفات",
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
    size_ready: "الحجم: {size}",
    page_of: "{} من {}",
    convert_word: "تحويل",
    edit_word: "تعديل",
    view_word: "عرض",
    info_word: "معلومات",
    details_word: "إظهار التفاصيل",
    save_word: "حفظ",
    new_folder_word: "مجلد جديد",
    rename_word: "إعادة تسمية",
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
    not_found: "الملف غير موجود",
        unread_page_one: "صفحة واحدة تعذرت قراءتها",
        unread_pages_two: "صفحتان تعذرت قراءتهما",
        unread_pages_many: "{} صفحات تعذرت قراءتها",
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
    engine_tesseract_sub: "سريع، كل اللغات المثبّتة",
    engine_qari_sub: "دقة أعلى، العربية فقط",
    picker_qari_no_models: "ملفات النموذج غير موجودة",
    picker_qari_no_avx2: "هذا المعالج لا يدعم AVX2",
    picker_qari_not_x86: "يحتاج إلى معالج x86-64",
    picker_qari_arabic_only: "قاري يقرأ العربية فقط، واختيار اللغة معطّل",
    new_tab: "ابدأ",
    settings: "الإعدادات",
    explorer: "المستكشف",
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
};

pub static FR: S = S {
    home_tab: "Accueil",
    actions: "Actions",
    open_files: "Ouvrir des fichiers",
    filter_hint: "",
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
    size_ready: "Taille : {size}",
    page_of: "{} sur {}",
    convert_word: "Convertir",
    edit_word: "Modifier",
    view_word: "Voir",
    info_word: "Infos",
    details_word: "Voir les détails",
    save_word: "Enregistrer",
    new_folder_word: "Nouveau dossier",
    rename_word: "Renommer",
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
    not_found: "Fichier introuvable",
        unread_page_one: "Une page n'a pas pu être lue",
        unread_pages_two: "Deux pages n'ont pas pu être lues",
        unread_pages_many: "{} pages n'ont pas pu être lues",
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
    engine_tesseract_sub: "rapide, toutes les langues installées",
    engine_qari_sub: "précision accrue, arabe uniquement",
    picker_qari_no_models: "fichiers du modèle introuvables",
    picker_qari_no_avx2: "ce processeur ne prend pas en charge AVX2",
    picker_qari_not_x86: "nécessite un processeur x86-64",
    picker_qari_arabic_only: "Qari lit uniquement l'arabe, le choix de la langue est désactivé",
    new_tab: "Démarrer",
    settings: "Réglages",
    explorer: "Explorateur",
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
};

pub static DE: S = S {
    home_tab: "Start",
    actions: "Aktionen",
    open_files: "Dateien öffnen",
    filter_hint: "",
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
    size_ready: "Größe: {size}",
    page_of: "{} von {}",
    convert_word: "Konvertieren",
    edit_word: "Bearbeiten",
    view_word: "Ansehen",
    info_word: "Info",
    details_word: "Details zeigen",
    save_word: "Speichern",
    new_folder_word: "Neuer Ordner",
    rename_word: "Umbenennen",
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
    not_found: "Datei nicht gefunden",
        unread_page_one: "Eine Seite konnte nicht gelesen werden",
        unread_pages_two: "Zwei Seiten konnten nicht gelesen werden",
        unread_pages_many: "{} Seiten konnten nicht gelesen werden",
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
    engine_tesseract_sub: "schnell, jede installierte Sprache",
    engine_qari_sub: "höhere Genauigkeit, nur Arabisch",
    picker_qari_no_models: "Modelldateien nicht gefunden",
    picker_qari_no_avx2: "dieser Prozessor unterstützt kein AVX2",
    picker_qari_not_x86: "benötigt einen x86-64-Prozessor",
    picker_qari_arabic_only: "Qari liest nur Arabisch, die Sprachwahl ist deaktiviert",
    new_tab: "Start",
    settings: "Einstellungen",
    explorer: "Explorer",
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
};

pub static ES: S = S {
    home_tab: "Inicio",
    actions: "Acciones",
    open_files: "Abrir archivos",
    filter_hint: "",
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
    size_ready: "Tamaño: {size}",
    page_of: "{} de {}",
    convert_word: "Convertir",
    edit_word: "Editar",
    view_word: "Ver",
    info_word: "Información",
    details_word: "Ver detalles",
    save_word: "Guardar",
    new_folder_word: "Nueva carpeta",
    rename_word: "Renombrar",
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
    not_found: "Archivo no encontrado",
        unread_page_one: "No se pudo leer una página",
        unread_pages_two: "No se pudieron leer dos páginas",
        unread_pages_many: "No se pudieron leer {} páginas",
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
    engine_tesseract_sub: "rápido, todos los idiomas instalados",
    engine_qari_sub: "mayor precisión, solo árabe",
    picker_qari_no_models: "archivos del modelo no encontrados",
    picker_qari_no_avx2: "este procesador no admite AVX2",
    picker_qari_not_x86: "necesita un procesador x86-64",
    picker_qari_arabic_only: "Qari lee solo árabe, la elección de idioma está desactivada",
    new_tab: "Inicio",
    settings: "Configuración",
    explorer: "Explorador",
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
};

pub static TR: S = S {
    home_tab: "Giriş",
    actions: "Eylemler",
    open_files: "Dosya aç",
    filter_hint: "",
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
    size_ready: "Boyut: {size}",
    page_of: "{} / {}",
    convert_word: "Dönüştür",
    edit_word: "Düzenle",
    view_word: "Görüntüle",
    info_word: "Bilgi",
    details_word: "Ayrıntıları göster",
    save_word: "Kaydet",
    new_folder_word: "Yeni klasör",
    rename_word: "Yeniden adlandır",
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
    not_found: "Dosya bulunamadı",
        unread_page_one: "Bir sayfa okunamadı",
        unread_pages_two: "İki sayfa okunamadı",
        unread_pages_many: "{} sayfa okunamadı",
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
    engine_tesseract_sub: "hızlı, kurulu her dil",
    engine_qari_sub: "daha yüksek doğruluk, yalnızca Arapça",
    picker_qari_no_models: "model dosyaları bulunamadı",
    picker_qari_no_avx2: "bu işlemci AVX2 desteklemiyor",
    picker_qari_not_x86: "x86-64 işlemci gerekir",
    picker_qari_arabic_only: "Qari yalnızca Arapça okur, dil seçimi kapalı",
    new_tab: "Başlangıç",
    settings: "Ayarlar",
    explorer: "Gezgin",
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
};

pub static RU: S = S {
    home_tab: "Главная",
    actions: "Действия",
    open_files: "Открыть файлы",
    filter_hint: "",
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
    size_ready: "Размер: {size}",
    page_of: "{} из {}",
    convert_word: "Конвертировать",
    edit_word: "Изменить",
    view_word: "Просмотр",
    info_word: "Инфо",
    details_word: "Показать сведения",
    save_word: "Сохранить",
    new_folder_word: "Новая папка",
    rename_word: "Переименовать",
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
    not_found: "Файл не найден",
        unread_page_one: "Не удалось прочитать одну страницу",
        unread_pages_two: "Не удалось прочитать две страницы",
        unread_pages_many: "Не удалось прочитать страниц: {}",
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
    engine_tesseract_sub: "быстрый, все установленные языки",
    engine_qari_sub: "выше точность, только арабский",
    picker_qari_no_models: "файлы модели не найдены",
    picker_qari_no_avx2: "этот процессор не поддерживает AVX2",
    picker_qari_not_x86: "нужен процессор x86-64",
    picker_qari_arabic_only: "Qari читает только арабский, выбор языка отключён",
    new_tab: "Старт",
    settings: "Настройки",
    explorer: "Проводник",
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
};

pub static UK: S = S {
    home_tab: "Головна",
    actions: "Дії",
    open_files: "Відкрити файли",
    filter_hint: "",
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
    size_ready: "Розмір: {size}",
    page_of: "{} з {}",
    convert_word: "Конвертувати",
    edit_word: "Редагувати",
    view_word: "Перегляд",
    info_word: "Інфо",
    details_word: "Показати відомості",
    save_word: "Зберегти",
    new_folder_word: "Нова тека",
    rename_word: "Перейменувати",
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
    not_found: "Файл не знайдено",
        unread_page_one: "Не вдалося прочитати одну сторінку",
        unread_pages_two: "Не вдалося прочитати дві сторінки",
        unread_pages_many: "Не вдалося прочитати сторінок: {}",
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
    engine_tesseract_sub: "швидкий, усі встановлені мови",
    engine_qari_sub: "вища точність, лише арабська",
    picker_qari_no_models: "файли моделі не знайдено",
    picker_qari_no_avx2: "цей процесор не підтримує AVX2",
    picker_qari_not_x86: "потрібен процесор x86-64",
    picker_qari_arabic_only: "Qari читає лише арабську, вибір мови вимкнено",
    new_tab: "Старт",
    settings: "Налаштування",
    explorer: "Провідник",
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
};

pub static FA: S = S {
    home_tab: "خانه",
    actions: "کنش‌ها",
    open_files: "باز کردن پرونده‌ها",
    filter_hint: "",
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
    size_ready: "اندازه: {size}",
    page_of: "{} از {}",
    convert_word: "تبدیل",
    edit_word: "ویرایش",
    view_word: "نمایش",
    info_word: "اطلاعات",
    details_word: "نمایش جزئیات",
    save_word: "ذخیره",
    new_folder_word: "پوشه جدید",
    rename_word: "تغییر نام",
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
    not_found: "پرونده پیدا نشد",
        unread_page_one: "یک صفحه خوانده نشد",
        unread_pages_two: "دو صفحه خوانده نشد",
        unread_pages_many: "{} صفحه خوانده نشد",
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
    engine_tesseract_sub: "سریع، همه زبان‌های نصب‌شده",
    engine_qari_sub: "دقت بالاتر، فقط عربی",
    picker_qari_no_models: "پرونده‌های مدل پیدا نشد",
    picker_qari_no_avx2: "این پردازنده AVX2 ندارد",
    picker_qari_not_x86: "به پردازنده x86-64 نیاز دارد",
    picker_qari_arabic_only: "Qari فقط عربی می‌خواند، انتخاب زبان خاموش است",
    new_tab: "شروع",
    settings: "تنظیمات",
    explorer: "کاوشگر",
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
};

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
        Lang::Fa => &FA,
    }
}
