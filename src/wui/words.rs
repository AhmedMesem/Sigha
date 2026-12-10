// Every sentence the interface shows for a warning lives here: one field per
// kind, one table per language, one render that fills the slots. A language
// that is missing a sentence does not compile, so a new kind of warning cannot
// ship in English only by accident. The sentences are templates where a number
// belongs inside them, and the render fills those slots; a slot left unfilled
// is caught by a test rather than by a brace on screen.

use super::strings::Lang;
use sigha_formats::warn::{ContainerIssue as CI, Warning as W};

/// The number forms a language distinguishes. Arabic has six, Russian three,
/// Turkish one: a template per form, and the language says which counts take
/// which form, so a language is never forced into singular and plural.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountForm {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// A sentence per number form. A form the language does not distinguish holds
/// the same sentence as the one it falls back to, so a count reads the way that
/// language reads it rather than the way English does.
pub struct CountWords {
    pub zero: &'static str,
    pub one: &'static str,
    pub two: &'static str,
    pub few: &'static str,
    pub many: &'static str,
    pub other: &'static str,
}

impl CountWords {
    /// A language with two forms: one, and everything else.
    pub const fn two(one: &'static str, other: &'static str) -> CountWords {
        CountWords { zero: other, one, two: other, few: other, many: other, other }
    }

    /// A language with three forms: one, a few (2 to 4), and the rest. Zero is
    /// counted with the many form, which is how Russian and Ukrainian count it.
    pub const fn three(one: &'static str, few: &'static str, many: &'static str) -> CountWords {
        CountWords { zero: many, one, two: few, few, many, other: many }
    }

    pub const fn single(other: &'static str) -> CountWords {
        CountWords { zero: other, one: other, two: other, few: other, many: other, other }
    }

    pub fn form(&self, f: CountForm) -> &'static str {
        match f {
            CountForm::Zero => self.zero,
            CountForm::One => self.one,
            CountForm::Two => self.two,
            CountForm::Few => self.few,
            CountForm::Many => self.many,
            CountForm::Other => self.other,
        }
    }

    pub fn all(&self) -> [&'static str; 6] {
        [self.zero, self.one, self.two, self.few, self.many, self.other]
    }
}

/// Which form a count takes in a language. Each rule is the language's own:
/// Arabic counts 0, 1, 2, 3 to 10, 11 to 99 and the rest apart; Russian and
/// Ukrainian take a singular for 1 and 21 but not 11, a paucal for 2 to 4 but
/// not 12 to 14, and the plural otherwise; Turkish does not change its noun for
/// a number at all.
///
/// Arabic is the rule that reads the last two digits, the way CLDR states it: a
/// hundred is not "a hundred characters" in the many form, it is one singular
/// noun after a hundred, so 100 takes a form of its own and 103 is counted like
/// 3.
pub fn form_of(lang: Lang, n: usize) -> CountForm {
    match lang {
        Lang::Ar => match n {
            0 => CountForm::Zero,
            1 => CountForm::One,
            2 => CountForm::Two,
            n if (3..=10).contains(&(n % 100)) => CountForm::Few,
            n if (11..=99).contains(&(n % 100)) => CountForm::Many,
            _ => CountForm::Other,
        },
        Lang::Ru | Lang::Uk => {
            if n % 10 == 1 && n % 100 != 11 {
                CountForm::One
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                CountForm::Few
            } else {
                CountForm::Many
            }
        }
        Lang::Tr => CountForm::Other,
        _ => {
            if n == 1 {
                CountForm::One
            } else {
                CountForm::Other
            }
        }
    }
}

pub struct WarningWords {
    pub note_missing: &'static str,
    pub picture_linked: &'static str,
    pub drawing_empty: &'static str,
    pub alt_chunk: &'static str,
    pub nested_table: &'static str,
    pub cell_paragraphs: &'static str,
    pub picture_missing: &'static str,
    pub not_a_picture: &'static str,
    pub size_mismatch: &'static str,
    pub checksum_mismatch: &'static str,
    pub image_incomplete: &'static str,
    pub picture_dropped: &'static str,
    pub text_dropped: &'static str,
    pub comment_dropped: &'static str,
    pub header_dropped: &'static str,
    pub footer_dropped: &'static str,
    pub header_footer_dropped: &'static str,
    pub picture_replaced: &'static str,
    pub ocr_engine_digits: &'static str,
    pub container_trailing: &'static str,
    pub container_skipped_one: &'static str,
    pub container_skipped_many: &'static str,
    /// The two text-loss sentences count characters, so each language writes
    /// them once per number form: a page that lost one character must not read
    /// the noun a language uses for eleven.
    pub text_guessed: CountWords,
    pub text_declared_empty: CountWords,
    /// Said once per written PDF: the text is set in a face this program
    /// carries, not in the face the document names.
    pub face_substituted: &'static str,
    pub streams_over_limit: CountWords,
    pub streams_damaged: CountWords,
}

impl WarningWords {
    pub const COUNT: usize = 46;

    pub fn all(&self) -> [&'static str; Self::COUNT] {
        [
            self.note_missing,
            self.picture_linked,
            self.drawing_empty,
            self.alt_chunk,
            self.nested_table,
            self.cell_paragraphs,
            self.picture_missing,
            self.not_a_picture,
            self.size_mismatch,
            self.checksum_mismatch,
            self.image_incomplete,
            self.picture_dropped,
            self.comment_dropped,
            self.header_dropped,
            self.footer_dropped,
            self.header_footer_dropped,
            self.picture_replaced,
            self.ocr_engine_digits,
            self.container_trailing,
            self.container_skipped_one,
            self.container_skipped_many,
            self.text_guessed.zero,
            self.text_guessed.one,
            self.text_guessed.two,
            self.text_guessed.few,
            self.text_guessed.many,
            self.text_guessed.other,
            self.text_declared_empty.zero,
            self.text_declared_empty.one,
            self.text_declared_empty.two,
            self.text_declared_empty.few,
            self.text_declared_empty.many,
            self.text_declared_empty.other,
            self.face_substituted,
            self.streams_over_limit.zero,
            self.streams_over_limit.one,
            self.streams_over_limit.two,
            self.streams_over_limit.few,
            self.streams_over_limit.many,
            self.streams_over_limit.other,
            self.streams_damaged.zero,
            self.streams_damaged.one,
            self.streams_damaged.two,
            self.streams_damaged.few,
            self.streams_damaged.many,
            self.streams_damaged.other,
        ]
    }
}

// the slots a template declares, read out of the template itself
pub fn slot_names(template: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                if !name.is_empty() && !out.contains(&name) {
                    out.push(name);
                }
                rest = &after[close + 1..];
            }
            None => break,
        }
    }
    out
}

// the slots each kind of warning fills, written out by hand so that the test
// below compares the templates against something the render did not produce
pub const SLOTS: &[(&str, &[&str])] = &[
    ("note_missing", &[]),
    ("picture_linked", &[]),
    ("drawing_empty", &[]),
    ("alt_chunk", &["part"]),
    ("nested_table", &["rows", "first"]),
    ("cell_paragraphs", &["cells", "tables", "first"]),
    ("picture_missing", &[]),
    ("not_a_picture", &[]),
    ("size_mismatch", &[]),
    ("checksum_mismatch", &[]),
    ("image_incomplete", &[]),
    ("picture_dropped", &["page"]),
    ("comment_dropped", &[]),
    ("header_dropped", &[]),
    ("footer_dropped", &[]),
    ("header_footer_dropped", &[]),
    ("picture_replaced", &[]),
    ("ocr_engine_digits", &["major", "minor"]),
    ("container_trailing", &["count"]),
    ("container_skipped_one", &[]),
    ("container_skipped_many", &["count"]),
    ("text_guessed", &["guessed", "total"]),
    ("text_declared_empty", &["missing", "total"]),
    ("face_substituted", &["face"]),
    ("streams_over_limit", &["count"]),
    ("streams_damaged", &["count"]),
];

pub fn fill(template: &str, slots: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (name, value) in slots {
        out = out.replace(&format!("{{{}}}", name), value);
    }
    out
}

static EN: WarningWords = WarningWords {
    note_missing: "A note is referred to that the document does not have.",
    picture_linked: "A picture linked from outside the document was left out.",
    drawing_empty: "A drawing with no picture in it was left out.",
    alt_chunk: "An imported part was not read, so its text is missing: {part}.",
    nested_table: "A table inside a cell has no place in a flat table, so {rows} of its rows became text in that cell; the first is at {first}.",
    cell_paragraphs: "Cells holding more than one paragraph are joined into one line here with a visible separator: {cells} cells in {tables} tables, the first at {first}.",
    picture_missing: "A picture the document names is not in it.",
    not_a_picture: "A file named as a picture is not one, and was left out.",
    size_mismatch: "A part of the file did not match its recorded size, and was read anyway.",
    checksum_mismatch: "A part of the file failed its check, and was read anyway. It may be damaged.",
    image_incomplete: "The image file ends early, so part of the picture is missing.",
    picture_dropped: "A picture on page {page} could not be drawn.",
    text_dropped: "Some text on page {page} could not be drawn.",
    comment_dropped: "Comments in this document were not carried over, so the converted file has none of them.",
    header_dropped: "The header of this document is not part of the body text, so it is left out.",
    footer_dropped: "The footer of this document is not part of the body text, so it is left out.",
    header_footer_dropped: "The header and footer of this document are not part of the body text, so they are left out.",
    picture_replaced: "Pictures in this document could not be read, so lines of text stand where they were.",
    ocr_engine_digits: "The OCR engine on this machine is version {major}.{minor}; it misreads Arabic digits, so numbers and percentages here may be wrong.",
    container_trailing: "The file that holds this video ends {count} bytes short of a whole packet, so its last packets are missing.",
    container_skipped_one: "One entry in this file's stream list was not read, so a stream in it may be missing.",
    container_skipped_many: "{count} entries in this file's stream list were not read, so a stream in it may be missing.",
    text_guessed: CountWords::two(
        "Part of the text in this file was guessed: {guessed} character of {total} is not the character the font defines.",
        "Part of the text in this file was guessed: {guessed} characters of {total} are not the characters the font defines.",
    ),
    text_declared_empty: CountWords::two(
        "Part of the text in this file is missing: {missing} character of {total} has no character in the document itself.",
        "Part of the text in this file is missing: {missing} characters of {total} have no character in the document itself.",
    ),
    face_substituted: "The text in this file is set in a face this program carries, not in the face the document names: {face}.",
    streams_over_limit: CountWords::two(
        "{count} content stream in this file asks for more bytes than this reader will decode, so the text on that page may be missing.",
        "{count} content streams in this file ask for more bytes than this reader will decode, so the text on those pages may be missing.",
    ),
    streams_damaged: CountWords::two(
        "{count} content stream in this file is damaged and could not be decoded, so the text on that page is lost.",
        "{count} content streams in this file are damaged and could not be decoded, so the text on those pages is lost.",
    ),
};

static AR: WarningWords = WarningWords {
    note_missing: "المستند يشير إلى حاشية غير موجودة فيه.",
    picture_linked: "حُذفت صورة مرتبطة من خارج المستند.",
    drawing_empty: "حُذف رسم لا صورة فيه.",
    alt_chunk: "لم يُقرأ جزء مستورد، فنصّه ناقص: {part}.",
    nested_table: "جدول داخل خلية ليس له مكان في جدول مسطّح، فـ{rows} من صفوفه بقت نصًّا في الخلية؛ أولها عند {first}.",
    cell_paragraphs: "خلايا فيها أكثر من باراجراف بتتجمع هنا في سطر واحد بفاصل ظاهر: {cells} خلية في {tables} جدول، أولها عند {first}.",
    picture_missing: "صورة يذكرها المستند غير موجودة فيه.",
    not_a_picture: "حُذف ملف مسمّى صورة وهو ليس صورة.",
    size_mismatch: "جزء من الملف لا يطابق حجمه المسجّل، وقُرئ مع ذلك.",
    checksum_mismatch: "جزء من الملف فشل فحصه، وقُرئ مع ذلك. قد يكون تالفاً.",
    image_incomplete: "ملف الصورة ناقص، لذلك جزء من الصورة غير موجود.",
    picture_dropped: "تعذّر رسم صورة في الصفحة {page}.",
    text_dropped: "تعذّر رسم بعض النص في الصفحة {page}.",
    comment_dropped: "تعليقات في هذا المستند لم تُنقل، فليس في الملف المحوَّل أي منها.",
    header_dropped: "ترويسة هذا المستند ليست جزءًا من نص المتن، فتُترك خارج الملف المحوَّل.",
    footer_dropped: "تذييل هذا المستند ليس جزءًا من نص المتن، فيُترك خارج الملف المحوَّل.",
    header_footer_dropped: "ترويسة هذا المستند وتذييله ليسا جزءًا من نص المتن، فيُتركان خارج الملف المحوَّل.",
    picture_replaced: "صور في هذا المستند تعذّرت قراءتها، فحلّ نص مكانها.",
    ocr_engine_digits: "محرّك التعرّف الضوئي على هذا الجهاز إصدار {major}.{minor}، وهو يقرأ الأرقام العربية خطأً، فقد تكون الأرقام والنسب هنا غير صحيحة.",
    container_trailing: "ينتهي الملف الذي يحتوي هذا الفيديو قبل اكتمال آخر حزمة بـ{count} بايت، لذا فإن الحزم الأخيرة فيه مفقودة.",
    container_skipped_one: "لم يُقرأ مُدخل واحد في قائمة مسارات هذا الملف، لذا قد يكون أحد المسارات مفقودًا.",
    container_skipped_many: "لم تُقرأ {count} مُدخلات في قائمة مسارات هذا الملف، لذا قد تكون بعض المسارات مفقودة.",
    text_guessed: CountWords {
        zero: "لم يُحزر أي حرف من {total} في نص هذا الملف.",
        one: "حُزر حرف واحد من {total} في نص هذا الملف، وهو ليس من الأحرف التي يعرّفها الخط.",
        two: "حُزر حرفان من {total} في نص هذا الملف، وهما ليسا من الأحرف التي يعرّفها الخط.",
        few: "حُزرت {guessed} أحرف من {total} في نص هذا الملف، وليست من الأحرف التي يعرّفها الخط.",
        many: "حُزرت {guessed} حرفًا من {total} في نص هذا الملف، وليست من الأحرف التي يعرّفها الخط.",
        other: "حُزر {guessed} حرف من {total} في نص هذا الملف، وليس من الأحرف التي يعرّفها الخط.",
    },
    text_declared_empty: CountWords {
        zero: "لا حرف مفقود من {total} في نص هذا الملف.",
        one: "حرف واحد من {total} مفقود من نص هذا الملف، ولا يقابله حرف في المستند نفسه.",
        two: "حرفان من {total} مفقودان من نص هذا الملف، ولا يقابلهما حرف في المستند نفسه.",
        few: "{missing} أحرف من {total} مفقودة من نص هذا الملف، ولا يقابلها حرف في المستند نفسه.",
        many: "{missing} حرفًا من {total} مفقودة من نص هذا الملف، ولا يقابلها حرف في المستند نفسه.",
        other: "{missing} حرف من {total} مفقود من نص هذا الملف، ولا يقابله حرف في المستند نفسه.",
    },
    face_substituted: "نص هذا الملف مكتوب بخطّ يحمله هذا البرنامج، لا بالخط الذي يسمّيه المستند: {face}.",
    // Arabic counts a hundred and more with a singular noun in the genitive,
    // which for "مجرى" is written the same as the many form; so the sentence
    // for those counts is built with the partitive "من مجاري المحتوى", and a
    // hundred streams read differently from seventeen.
    streams_over_limit: CountWords {
        zero: "لا مجاري محتوى في هذا الملف تطلب بايتات أكثر مما يفكّه هذا القارئ.",
        one: "مجرى محتوى واحد في هذا الملف يطلب بايتات أكثر مما يفكّه هذا القارئ، لذا قد يكون نصّ صفحاته ناقصًا.",
        two: "مجرّيا محتوى في هذا الملف يطلبان بايتات أكثر مما يفكّه هذا القارئ، لذا قد يكون نصّ صفحاتهما ناقصًا.",
        few: "{count} مجاري محتوى في هذا الملف تطلب بايتات أكثر مما يفكّه هذا القارئ، لذا قد يكون نصّ صفحاتها ناقصًا.",
        many: "{count} مجرى محتوى في هذا الملف تطلب بايتات أكثر مما يفكّه هذا القارئ، لذا قد يكون نصّ صفحاتها ناقصًا.",
        other: "في هذا الملف {count} من مجاري المحتوى تطلب بايتات أكثر مما يفكّه هذا القارئ، لذا قد يكون نصّ صفحاتها ناقصًا.",
    },
    streams_damaged: CountWords {
        zero: "لا مجاري محتوى في هذا الملف تالفة.",
        one: "مجرى محتوى واحد في هذا الملف تالف ولم يُفكّ، لذا فُقد نصّ صفحاته.",
        two: "مجرّيا محتوى في هذا الملف تالفان ولم يُفكّا، لذا فُقد نصّ صفحاتهما.",
        few: "{count} مجاري محتوى في هذا الملف تالفة ولم تُفكّ، لذا فُقد نصّ صفحاتها.",
        many: "{count} مجرى محتوى في هذا الملف تالف ولم يُفكّ، لذا فُقد نصّ صفحاتها.",
        other: "في هذا الملف {count} من مجاري المحتوى تالفة ولم تُفكّ، لذا فُقد نصّ صفحاتها.",
    },
};

static DE: WarningWords = WarningWords {
    note_missing: "Das Dokument verweist auf eine Anmerkung, die es nicht hat.",
    picture_linked: "Ein von außerhalb des Dokuments verknüpftes Bild wurde weggelassen.",
    drawing_empty: "Eine Zeichnung ohne Bild wurde weggelassen.",
    alt_chunk: "Ein eingefügter Teil wurde nicht gelesen, sein Text fehlt: {part}.",
    nested_table: "Eine Tabelle in einer Zelle hat in einer flachen Tabelle keinen Platz, deshalb wurden {rows} ihrer Zeilen Text in dieser Zelle; die erste ist bei {first}.",
    cell_paragraphs: "Zellen mit mehr als einem Absatz werden hier mit einem sichtbaren Trenner zu einer Zeile zusammengefügt: {cells} Zellen in {tables} Tabellen, die erste bei {first}.",
    picture_missing: "Ein Bild, das das Dokument nennt, ist nicht darin.",
    not_a_picture: "Eine als Bild benannte Datei ist keins und wurde weggelassen.",
    size_mismatch: "Ein Teil der Datei stimmte nicht mit seiner verzeichneten Größe überein und wurde trotzdem gelesen.",
    checksum_mismatch: "Ein Teil der Datei bestand seine Prüfung nicht und wurde trotzdem gelesen. Er könnte beschädigt sein.",
    image_incomplete: "Die Bilddatei endet zu früh, ein Teil des Bildes fehlt.",
    picture_dropped: "Ein Bild auf Seite {page} konnte nicht gezeichnet werden.",
    text_dropped: "Text auf Seite {page} konnte nicht gezeichnet werden.",
    comment_dropped: "Kommentare aus diesem Dokument wurden nicht übernommen, die konvertierte Datei enthält keinen davon.",
    header_dropped: "Die Kopfzeile dieses Dokuments gehört nicht zum Textkörper, sie wird deshalb nicht übernommen.",
    footer_dropped: "Die Fußzeile dieses Dokuments gehört nicht zum Textkörper, sie wird deshalb nicht übernommen.",
    header_footer_dropped: "Kopf- und Fußzeile dieses Dokuments gehören nicht zum Textkörper, sie werden deshalb nicht übernommen.",
    picture_replaced: "Bilder in diesem Dokument konnten nicht gelesen werden, an ihrer Stelle steht Text.",
    ocr_engine_digits: "Die Texterkennung auf diesem Rechner ist Version {major}.{minor}; sie liest arabische Ziffern falsch, Zahlen und Prozentwerte hier können also falsch sein.",
    container_trailing: "Die Datei mit diesem Video endet {count} Bytes vor dem Ende eines Pakets, daher fehlen ihre letzten Pakete.",
    container_skipped_one: "Ein Eintrag in der Stromliste dieser Datei wurde nicht gelesen, daher kann ein Strom fehlen.",
    container_skipped_many: "{count} Einträge in der Stromliste dieser Datei wurden nicht gelesen, daher können Ströme fehlen.",
    text_guessed: CountWords::two(
        "Ein Teil des Textes in dieser Datei wurde geraten: {guessed} Zeichen von {total} ist nicht das Zeichen, das die Schrift definiert.",
        "Ein Teil des Textes in dieser Datei wurde geraten: {guessed} Zeichen von {total} sind nicht die Zeichen, die die Schrift definiert.",
    ),
    text_declared_empty: CountWords::two(
        "Ein Teil des Textes in dieser Datei fehlt: {missing} Zeichen von {total} hat im Dokument selbst kein Zeichen.",
        "Ein Teil des Textes in dieser Datei fehlt: {missing} Zeichen von {total} haben im Dokument selbst kein Zeichen.",
    ),
    face_substituted: "Der Text in dieser Datei ist in einer Schrift gesetzt, die dieses Programm mitbringt, nicht in der Schrift, die das Dokument nennt: {face}.",
    streams_over_limit: CountWords::two(
        "{count} Inhaltsstrom in dieser Datei verlangt mehr Bytes, als dieser Leser dekodiert; der Text auf diesen Seiten kann daher fehlen.",
        "{count} Inhaltsströme in dieser Datei verlangen mehr Bytes, als dieser Leser dekodiert; der Text auf diesen Seiten kann daher fehlen.",
    ),
    streams_damaged: CountWords::two(
        "{count} Inhaltsstrom in dieser Datei ist beschädigt und konnte nicht dekodiert werden; der Text auf diesen Seiten fehlt.",
        "{count} Inhaltsströme in dieser Datei sind beschädigt und konnten nicht dekodiert werden; der Text auf diesen Seiten fehlt.",
    ),
};

static ES: WarningWords = WarningWords {
    note_missing: "El documento hace referencia a una nota que no tiene.",
    picture_linked: "Se omitió una imagen enlazada desde fuera del documento.",
    drawing_empty: "Se omitió un dibujo sin imagen.",
    alt_chunk: "No se leyó una parte importada, así que falta su texto: {part}.",
    nested_table: "Una tabla dentro de una celda no cabe en una tabla plana, así que {rows} de sus filas pasaron a ser texto en esa celda; la primera está en {first}.",
    cell_paragraphs: "Las celdas con más de un párrafo se unen aquí en una línea con un separador visible: {cells} celdas en {tables} tablas, la primera en {first}.",
    picture_missing: "Una imagen que el documento nombra no está en él.",
    not_a_picture: "Un archivo nombrado como imagen no lo es, y se omitió.",
    size_mismatch: "Una parte del archivo no coincide con su tamaño registrado, y se leyó de todos modos.",
    checksum_mismatch: "Una parte del archivo no pasó su verificación, y se leyó de todos modos. Puede estar dañada.",
    image_incomplete: "El archivo de imagen termina antes, falta parte de la imagen.",
    picture_dropped: "No se pudo dibujar una imagen de la página {page}.",
    text_dropped: "No se pudo dibujar parte del texto de la página {page}.",
    comment_dropped: "Los comentarios de este documento no se trasladaron, el archivo convertido no contiene ninguno.",
    header_dropped: "El encabezado de este documento no forma parte del cuerpo del texto, así que se deja fuera.",
    footer_dropped: "El pie de página de este documento no forma parte del cuerpo del texto, así que se deja fuera.",
    header_footer_dropped: "El encabezado y el pie de página de este documento no forman parte del cuerpo del texto, así que se dejan fuera.",
    picture_replaced: "No se pudieron leer algunas imágenes de este documento, en su lugar hay texto.",
    ocr_engine_digits: "El motor de reconocimiento de este equipo es la versión {major}.{minor}; lee mal los dígitos árabes, así que los números y porcentajes de aquí pueden estar mal.",
    container_trailing: "El archivo que contiene este vídeo termina {count} bytes antes de completar un paquete, así que faltan sus últimos paquetes.",
    container_skipped_one: "No se leyó una entrada de la lista de flujos de este archivo, así que puede faltar un flujo.",
    container_skipped_many: "No se leyeron {count} entradas de la lista de flujos de este archivo, así que pueden faltar flujos.",
    text_guessed: CountWords::two(
        "Parte del texto de este archivo se adivinó: {guessed} carácter de {total} no es el que define la fuente.",
        "Parte del texto de este archivo se adivinó: {guessed} caracteres de {total} no son los que define la fuente.",
    ),
    text_declared_empty: CountWords::two(
        "Falta parte del texto de este archivo: {missing} carácter de {total} no tiene carácter en el propio documento.",
        "Falta parte del texto de este archivo: {missing} caracteres de {total} no tienen carácter en el propio documento.",
    ),
    face_substituted: "El texto de este archivo está compuesto con una fuente que trae este programa, no con la que nombra el documento: {face}.",
    streams_over_limit: CountWords::two(
        "{count} flujo de contenido de este archivo pide más bytes de los que este lector decodifica, así que el texto de esas páginas puede faltar.",
        "{count} flujos de contenido de este archivo piden más bytes de los que este lector decodifica, así que el texto de esas páginas puede faltar.",
    ),
    streams_damaged: CountWords::two(
        "{count} flujo de contenido de este archivo está dañado y no se pudo decodificar, así que el texto de esas páginas se ha perdido.",
        "{count} flujos de contenido de este archivo están dañados y no se pudieron decodificar, así que el texto de esas páginas se ha perdido.",
    ),
};

static FA: WarningWords = WarningWords {
    note_missing: "سند به حاشیه‌ای اشاره می‌کند که در آن نیست.",
    picture_linked: "تصویر پیوندشده از بیرون سند حذف شد.",
    drawing_empty: "رسمی که تصویری در آن نیست حذف شد.",
    alt_chunk: "یک بخش واردشده خوانده نشد، پس متن آن نیست: {part}.",
    nested_table: "جدولی درون یک خانه در جدول تخت جایی ندارد، پس {rows} سطر آن به متن آن خانه تبدیل شد؛ اولین در {first}.",
    cell_paragraphs: "خانه‌هایی با بیش از یک بند اینجا با یک جداکنندهٔ پیدا در یک خط جمع می‌شوند: {cells} خانه در {tables} جدول، اولین در {first}.",
    picture_missing: "تصویری که سند نام می‌برد در آن نیست.",
    not_a_picture: "پرونده‌ای که به نام تصویر آمده تصویر نیست و حذف شد.",
    size_mismatch: "بخشی از پرونده با اندازه ثبت‌شده‌اش نمی‌خواند و با این حال خوانده شد.",
    checksum_mismatch: "بخشی از پرونده آزمون خود را رد نکرد و با این حال خوانده شد. ممکن است خراب باشد.",
    image_incomplete: "پرونده تصویر زود تمام می‌شود و بخشی از تصویر نیست.",
    picture_dropped: "تصویری در صفحهٔ {page} کشیده نشد.",
    text_dropped: "بخشی از متن صفحهٔ {page} کشیده نشد.",
    comment_dropped: "نظرهای این سند منتقل نشدند و در پرونده تبدیل‌شده هیچ‌کدام نیست.",
    header_dropped: "سرصفحهٔ این سند بخشی از متن بدنه نیست، پس در پروندهٔ تبدیل‌شده نمی‌آید.",
    footer_dropped: "پانویس این سند بخشی از متن بدنه نیست، پس در پروندهٔ تبدیل‌شده نمی‌آید.",
    header_footer_dropped: "سرصفحه و پانویس این سند بخشی از متن بدنه نیستند، پس در پروندهٔ تبدیل‌شده نمی‌آیند.",
    picture_replaced: "تصویرهایی از این سند خوانده نشدند و به‌جای آن‌ها متن آمده است.",
    ocr_engine_digits: "موتور تشخیص متن روی این دستگاه نسخهٔ {major}.{minor} است و رقم‌های عربی را اشتباه می‌خواند، پس عددها و درصدهای اینجا ممکن است نادرست باشند.",
    container_trailing: "فایلی که این ویدیو را در خود دارد {count} بایت پیش از پایان یک بسته تمام می‌شود، پس بسته‌های آخر آن از دست رفته است.",
    container_skipped_one: "یک مورد از فهرست جریان‌های این فایل خوانده نشد، پس ممکن است یک جریان از دست رفته باشد.",
    container_skipped_many: "{count} مورد از فهرست جریان‌های این فایل خوانده نشد، پس ممکن است برخی جریان‌ها از دست رفته باشند.",
    text_guessed: CountWords::two(
        "بخشی از متن این فایل حدس زده شد: {guessed} نویسه از {total}، نویسه‌ای نیست که قلم تعریف می‌کند.",
        "بخشی از متن این فایل حدس زده شد: {guessed} نویسه از {total}، نویسه‌هایی نیستند که قلم تعریف می‌کند.",
    ),
    text_declared_empty: CountWords::two(
        "بخشی از متن این فایل موجود نیست: {missing} نویسه از {total} در خود سند نویسه‌ای ندارد.",
        "بخشی از متن این فایل موجود نیست: {missing} نویسه از {total} در خود سند نویسه‌ای ندارند.",
    ),
    face_substituted: "متن این فایل با قلمی نوشته شده است که این برنامه همراه دارد، نه با قلمی که سند نام می‌برد: {face}.",
    streams_over_limit: CountWords::two(
        "{count} جریان محتوای این فایل بایت‌های بیشتری از آنچه این خواننده رمزگشایی می‌کند می‌خواهد، پس ممکن است متن آن صفحه‌ها ناقص باشد.",
        "{count} از جریان‌های محتوای این فایل بایت‌های بیشتری از آنچه این خواننده رمزگشایی می‌کند می‌خواهند، پس ممکن است متن آن صفحه‌ها ناقص باشد.",
    ),
    streams_damaged: CountWords::two(
        "{count} جریان محتوای این فایل آسیب دیده و رمزگشایی نشد، پس متن آن صفحه‌ها از دست رفت.",
        "{count} از جریان‌های محتوای این فایل آسیب دیده و رمزگشایی نشدند، پس متن آن صفحه‌ها از دست رفت.",
    ),
};

static FR: WarningWords = WarningWords {
    note_missing: "Le document fait référence à une note qu'il n'a pas.",
    picture_linked: "Une image liée de l'extérieur du document a été omise.",
    drawing_empty: "Un dessin sans image a été omis.",
    alt_chunk: "Une partie importée n'a pas été lue, son texte manque : {part}.",
    nested_table: "Un tableau dans une cellule n'a pas sa place dans un tableau plat : {rows} de ses lignes sont devenues du texte dans cette cellule ; la première est à {first}.",
    cell_paragraphs: "Les cellules de plus d'un paragraphe sont réunies ici sur une ligne avec un séparateur visible : {cells} cellules dans {tables} tableaux, la première à {first}.",
    picture_missing: "Une image nommée par le document n'y est pas.",
    not_a_picture: "Un fichier nommé comme une image n'en est pas une, et a été omis.",
    size_mismatch: "Une partie du fichier ne correspond pas à sa taille enregistrée, et a été lue quand même.",
    checksum_mismatch: "Une partie du fichier a échoué à son contrôle, et a été lue quand même. Elle est peut-être endommagée.",
    image_incomplete: "Le fichier image se termine tôt, une partie de l'image manque.",
    picture_dropped: "Une image de la page {page} n'a pas pu être dessinée.",
    text_dropped: "Du texte de la page {page} n'a pas pu être dessiné.",
    comment_dropped: "Des commentaires de ce document n'ont pas été repris, le fichier converti n'en contient aucun.",
    header_dropped: "L'en-tête de ce document ne fait pas partie du corps du texte, il n'est donc pas repris.",
    footer_dropped: "Le pied de page de ce document ne fait pas partie du corps du texte, il n'est donc pas repris.",
    header_footer_dropped: "L'en-tête et le pied de page de ce document ne font pas partie du corps du texte, ils ne sont donc pas repris.",
    picture_replaced: "Des images de ce document n'ont pas pu être lues, un texte les remplace.",
    ocr_engine_digits: "Le moteur de reconnaissance de ce poste est en version {major}.{minor} ; il lit mal les chiffres arabes, donc les nombres et les pourcentages ici peuvent être faux.",
    container_trailing: "Le fichier qui contient cette vidéo s'arrête {count} octets avant la fin d'un paquet, donc ses derniers paquets manquent.",
    container_skipped_one: "Une entrée de la liste des flux de ce fichier n'a pas été lue, donc un flux peut manquer.",
    container_skipped_many: "{count} entrées de la liste des flux de ce fichier n'ont pas été lues, donc des flux peuvent manquer.",
    text_guessed: CountWords::two(
        "Une partie du texte de ce fichier a été devinée : {guessed} caractère sur {total} n'est pas celui que la police définit.",
        "Une partie du texte de ce fichier a été devinée : {guessed} caractères sur {total} ne sont pas ceux que la police définit.",
    ),
    text_declared_empty: CountWords::two(
        "Une partie du texte de ce fichier manque : {missing} caractère sur {total} n'a pas de caractère dans le document lui-même.",
        "Une partie du texte de ce fichier manque : {missing} caractères sur {total} n'ont pas de caractère dans le document lui-même.",
    ),
    face_substituted: "Le texte de ce fichier est composé dans une police que ce programme fournit, et non dans celle que nomme le document : {face}.",
    streams_over_limit: CountWords::two(
        "{count} flux de contenu de ce fichier demande plus d'octets que ce lecteur n'en décode ; le texte de ces pages peut donc manquer.",
        "{count} flux de contenu de ce fichier demandent plus d'octets que ce lecteur n'en décode ; le texte de ces pages peut donc manquer.",
    ),
    streams_damaged: CountWords::two(
        "{count} flux de contenu de ce fichier est endommagé et n'a pas pu être décodé ; le texte de ces pages est perdu.",
        "{count} flux de contenu de ce fichier sont endommagés et n'ont pas pu être décodés ; le texte de ces pages est perdu.",
    ),
};

static RU: WarningWords = WarningWords {
    note_missing: "Документ ссылается на примечание, которого в нём нет.",
    picture_linked: "Изображение, связанное извне документа, было пропущено.",
    drawing_empty: "Рисунок без изображения был пропущен.",
    alt_chunk: "Импортированная часть не прочитана, её текст отсутствует: {part}.",
    nested_table: "Таблица внутри ячейки не помещается в плоскую таблицу, поэтому {rows} её строк стали текстом этой ячейки; первая — в {first}.",
    cell_paragraphs: "Ячейки с более чем одним абзацем объединяются здесь в одну строку с видимым разделителем: {cells} ячеек в {tables} таблицах, первая — в {first}.",
    picture_missing: "Изображение, названное в документе, в нём отсутствует.",
    not_a_picture: "Файл, названный изображением, им не является и был пропущен.",
    size_mismatch: "Часть файла не соответствует записанному размеру и всё же была прочитана.",
    checksum_mismatch: "Часть файла не прошла проверку и всё же была прочитана. Возможно, она повреждена.",
    image_incomplete: "Файл изображения обрывается раньше, часть картинки отсутствует.",
    picture_dropped: "Изображение на странице {page} не удалось нарисовать.",
    text_dropped: "Часть текста на странице {page} не удалось нарисовать.",
    comment_dropped: "Комментарии из этого документа не перенесены, в преобразованном файле их нет.",
    header_dropped: "Верхний колонтитул этого документа не входит в основной текст, поэтому он не переносится.",
    footer_dropped: "Нижний колонтитул этого документа не входит в основной текст, поэтому он не переносится.",
    header_footer_dropped: "Верхний и нижний колонтитулы этого документа не входят в основной текст, поэтому они не переносятся.",
    picture_replaced: "Не удалось прочитать изображения из этого документа, вместо них стоит текст.",
    ocr_engine_digits: "Распознавание текста на этой машине — версии {major}.{minor}; оно неверно читает арабские цифры, поэтому числа и проценты здесь могут быть неверными.",
    container_trailing: "Файл с этим видео обрывается за {count} байт до конца пакета, поэтому его последние пакеты отсутствуют.",
    container_skipped_one: "Одна запись в списке потоков этого файла не была прочитана, поэтому один поток может отсутствовать.",
    container_skipped_many: "{count} записей в списке потоков этого файла не были прочитаны, поэтому часть потоков может отсутствовать.",
    text_guessed: CountWords::three(
        "Часть текста в этом файле угадана: {guessed} символ из {total} — не тот, что определяет шрифт.",
        "Часть текста в этом файле угадана: {guessed} символа из {total} — не те, что определяет шрифт.",
        "Часть текста в этом файле угадана: {guessed} символов из {total} — не те, что определяет шрифт.",
    ),
    text_declared_empty: CountWords::three(
        "Часть текста в этом файле отсутствует: {missing} символ из {total} не имеет символа в самом документе.",
        "Часть текста в этом файле отсутствует: {missing} символа из {total} не имеют символа в самом документе.",
        "Часть текста в этом файле отсутствует: {missing} символов из {total} не имеют символа в самом документе.",
    ),
    face_substituted: "Текст в этом файле набран шрифтом, который поставляет эта программа, а не тем, который называет документ: {face}.",
    streams_over_limit: CountWords {
        zero: "{count} потоков содержимого в этом файле требуют больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
        one: "{count} поток содержимого в этом файле требует больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
        two: "{count} потока содержимого в этом файле требуют больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
        few: "{count} потока содержимого в этом файле требуют больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
        many: "{count} потоков содержимого в этом файле требуют больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
        other: "{count} потоков содержимого в этом файле требуют больше байт, чем декодирует это средство чтения, поэтому текст на этих страницах может отсутствовать.",
    },
    streams_damaged: CountWords {
        zero: "{count} потоков содержимого в этом файле повреждены и не декодированы, поэтому текст на этих страницах потерян.",
        one: "{count} поток содержимого в этом файле повреждён и не декодирован, поэтому текст на этих страницах потерян.",
        two: "{count} потока содержимого в этом файле повреждены и не декодированы, поэтому текст на этих страницах потерян.",
        few: "{count} потока содержимого в этом файле повреждены и не декодированы, поэтому текст на этих страницах потерян.",
        many: "{count} потоков содержимого в этом файле повреждены и не декодированы, поэтому текст на этих страницах потерян.",
        other: "{count} потоков содержимого в этом файле повреждены и не декодированы, поэтому текст на этих страницах потерян.",
    },
};

static TR: WarningWords = WarningWords {
    note_missing: "Belge, sahip olmadığı bir nota başvuruyor.",
    picture_linked: "Belgenin dışından bağlantılı bir resim çıkarıldı.",
    drawing_empty: "İçinde resim olmayan bir çizim çıkarıldı.",
    alt_chunk: "İçe aktarılan bir bölüm okunmadı, metni eksik: {part}.",
    nested_table: "Bir hücrenin içindeki tablo düz bir tabloda yer bulamaz, bu yüzden {rows} satırı o hücrede metne dönüştü; ilki {first} konumunda.",
    cell_paragraphs: "Birden fazla paragraf içeren hücreler burada görünür bir ayırıcıyla tek satırda birleştirilir: {cells} hücre, {tables} tabloda, ilki {first} konumunda.",
    picture_missing: "Belgenin adını verdiği bir resim içinde yok.",
    not_a_picture: "Resim olarak adlandırılan bir dosya resim değil ve çıkarıldı.",
    size_mismatch: "Dosyanın bir bölümü kayıtlı boyutuyla uyuşmuyor ve yine de okundu.",
    checksum_mismatch: "Dosyanın bir bölümü denetimden geçemedi ve yine de okundu. Bozuk olabilir.",
    image_incomplete: "Görüntü dosyası erken bitiyor, resmin bir kısmı eksik.",
    picture_dropped: "{page}. sayfadaki bir resim çizilemedi.",
    text_dropped: "{page}. sayfadaki metnin bir kısmı çizilemedi.",
    comment_dropped: "Bu belgedeki yorumlar aktarılmadı, dönüştürülen dosyada hiçbiri yok.",
    header_dropped: "Bu belgenin üst bilgisi gövde metninin parçası değil, bu yüzden aktarılmıyor.",
    footer_dropped: "Bu belgenin alt bilgisi gövde metninin parçası değil, bu yüzden aktarılmıyor.",
    header_footer_dropped: "Bu belgenin üst ve alt bilgisi gövde metninin parçası değil, bu yüzden aktarılmıyor.",
    picture_replaced: "Bu belgedeki bazı resimler okunamadı, yerlerinde metin duruyor.",
    ocr_engine_digits: "Bu makinedeki metin tanıma sürüm {major}.{minor}; Arap rakamlarını yanlış okuyor, buradaki sayılar ve yüzdeler yanlış olabilir.",
    container_trailing: "Bu videoyu içeren dosya bir paketin sonundan {count} bayt önce bitiyor, bu yüzden son paketleri eksik.",
    container_skipped_one: "Bu dosyanın akış listesindeki bir girdi okunmadı, bu yüzden bir akış eksik olabilir.",
    container_skipped_many: "Bu dosyanın akış listesindeki {count} girdi okunmadı, bu yüzden bazı akışlar eksik olabilir.",
    text_guessed: CountWords::single("Bu dosyadaki metnin bir kısmı tahmin edildi: {total} karakterden {guessed} tanesi yazı tipinin tanımladığı karakterler değil."),
    text_declared_empty: CountWords::single("Bu dosyadaki metnin bir kısmı eksik: {total} karakterden {missing} tanesinin belgenin kendisinde karşılığı yok."),
    face_substituted: "Bu dosyadaki metin, belgenin adını verdiği yazı tipiyle değil, bu programın taşıdığı bir yazı tipiyle dizildi: {face}.",
    streams_over_limit: CountWords::single("Bu dosyadaki {count} içerik akışı bu okuyucunun çözeceğinden daha fazla bayt istiyor; bu sayfalardaki metin eksik olabilir."),
    streams_damaged: CountWords::single("Bu dosyadaki {count} içerik akışı bozuk ve çözülemedi; bu sayfalardaki metin kayboldu."),
};

static UK: WarningWords = WarningWords {
    note_missing: "Документ посилається на примітку, якої в ньому немає.",
    picture_linked: "Зображення, пов'язане ззовні документа, було пропущено.",
    drawing_empty: "Рисунок без зображення було пропущено.",
    alt_chunk: "Імпортовану частину не прочитано, її текст відсутній: {part}.",
    nested_table: "Таблиця всередині клітинки не вміщається в пласку таблицю, тому {rows} її рядків стали текстом цієї клітинки; перший — у {first}.",
    cell_paragraphs: "Клітинки з більш ніж одним абзацом об’єднуються тут в один рядок із видимим розділювачем: {cells} клітинок у {tables} таблицях, перша — у {first}.",
    picture_missing: "Зображення, назване в документі, у ньому відсутнє.",
    not_a_picture: "Файл, названий зображенням, ним не є і був пропущений.",
    size_mismatch: "Частина файлу не відповідає записаному розміру і все ж була прочитана.",
    checksum_mismatch: "Частина файлу не пройшла перевірку і все ж була прочитана. Можливо, вона пошкоджена.",
    image_incomplete: "Файл зображення обривається раніше, частини картинки немає.",
    picture_dropped: "Зображення на сторінці {page} не вдалося намалювати.",
    text_dropped: "Частину тексту на сторінці {page} не вдалося намалювати.",
    comment_dropped: "Коментарі з цього документа не перенесено, у перетвореному файлі їх немає.",
    header_dropped: "Верхній колонтитул цього документа не входить до основного тексту, тому його не перенесено.",
    footer_dropped: "Нижній колонтитул цього документа не входить до основного тексту, тому його не перенесено.",
    header_footer_dropped: "Верхній і нижній колонтитули цього документа не входять до основного тексту, тому їх не перенесено.",
    picture_replaced: "Не вдалося прочитати зображення з цього документа, замість них стоїть текст.",
    ocr_engine_digits: "Розпізнавання тексту на цій машині — версії {major}.{minor}; воно хибно читає арабські цифри, тож числа й відсотки тут можуть бути неправильними.",
    container_trailing: "Файл із цим відео обривається за {count} байтів до кінця пакета, тому його останні пакети відсутні.",
    container_skipped_one: "Один запис у списку потоків цього файлу не прочитано, тому один потік може бути відсутній.",
    container_skipped_many: "{count} записів у списку потоків цього файлу не прочитано, тому частина потоків може бути відсутня.",
    text_guessed: CountWords::three(
        "Частину тексту в цьому файлі вгадано: {guessed} символ із {total} — не той, що визначає шрифт.",
        "Частину тексту в цьому файлі вгадано: {guessed} символи із {total} — не ті, що визначає шрифт.",
        "Частину тексту в цьому файлі вгадано: {guessed} символів із {total} — не ті, що визначає шрифт.",
    ),
    text_declared_empty: CountWords::three(
        "Частина тексту в цьому файлі відсутня: {missing} символ із {total} не має символу в самому документі.",
        "Частина тексту в цьому файлі відсутня: {missing} символи із {total} не мають символу в самому документі.",
        "Частина тексту в цьому файлі відсутня: {missing} символів із {total} не мають символу в самому документі.",
    ),
    face_substituted: "Текст у цьому файлі набрано шрифтом, який постачає ця програма, а не тим, який називає документ: {face}.",
    streams_over_limit: CountWords {
        zero: "{count} потоків вмісту в цьому файлі вимагають більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
        one: "{count} потік вмісту в цьому файлі вимагає більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
        two: "{count} потоки вмісту в цьому файлі вимагають більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
        few: "{count} потоки вмісту в цьому файлі вимагають більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
        many: "{count} потоків вмісту в цьому файлі вимагають більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
        other: "{count} потоків вмісту в цьому файлі вимагають більше байтів, ніж декодує цей засіб читання, тому текст на цих сторінках може бути відсутній.",
    },
    streams_damaged: CountWords {
        zero: "{count} потоків вмісту в цьому файлі пошкоджені й не декодовані, тому текст на цих сторінках втрачено.",
        one: "{count} потік вмісту в цьому файлі пошкоджений і не декодований, тому текст на цих сторінках втрачено.",
        two: "{count} потоки вмісту в цьому файлі пошкоджені й не декодовані, тому текст на цих сторінках втрачено.",
        few: "{count} потоки вмісту в цьому файлі пошкоджені й не декодовані, тому текст на цих сторінках втрачено.",
        many: "{count} потоків вмісту в цьому файлі пошкоджені й не декодовані, тому текст на цих сторінках втрачено.",
        other: "{count} потоків вмісту в цьому файлі пошкоджені й не декодовані, тому текст на цих сторінках втрачено.",
    },
};

// how many languages this table holds. A row added to the settings list
// without a table here, or a table dropped without its row, is a test failure
// rather than a language that silently shows nothing.
pub const TABLE_LANGS: usize = 10;

static PT: WarningWords = WarningWords {
    note_missing: "O documento refere uma nota que ele não tem.",
    picture_linked: "Uma imagem ligada de fora do documento foi deixada de fora.",
    drawing_empty: "Um desenho sem imagem dentro foi deixado de fora.",
    alt_chunk: "Uma parte importada não foi lida, o texto dela está em falta: {part}.",
    nested_table: "Uma tabela dentro de uma célula não cabe numa tabela plana, por isso {rows} das suas linhas passaram a texto nessa célula; a primeira está em {first}.",
    cell_paragraphs: "Células com mais de um parágrafo são reunidas aqui numa linha com um separador visível: {cells} células em {tables} tabelas, a primeira em {first}.",
    picture_missing: "Uma imagem que o documento nomeia não está nele.",
    not_a_picture: "Um arquivo nomeado como imagem não é uma, e foi deixado de fora.",
    size_mismatch: "Uma parte do arquivo não correspondeu ao tamanho registrado, e foi lida assim mesmo.",
    checksum_mismatch: "Uma parte do arquivo falhou na verificação, e foi lida assim mesmo. Pode estar danificada.",
    image_incomplete: "O arquivo de imagem termina antes, então parte da imagem está faltando.",
    picture_dropped: "Uma imagem na página {page} não pôde ser desenhada.",
    text_dropped: "Parte do texto da página {page} não pôde ser desenhada.",
    comment_dropped: "Comentários neste documento não foram transportados, então o arquivo convertido não tem nenhum deles.",
    header_dropped: "O cabeçalho deste documento não faz parte do corpo do texto, então não é transportado.",
    footer_dropped: "O rodapé deste documento não faz parte do corpo do texto, então não é transportado.",
    header_footer_dropped: "O cabeçalho e o rodapé deste documento não fazem parte do corpo do texto, então não são transportados.",
    picture_replaced: "Imagens neste documento não puderam ser lidas, então linhas de texto ocupam o lugar delas.",
    ocr_engine_digits: "O mecanismo de OCR nesta máquina é a versão {major}.{minor}; ele lê errado os dígitos árabes, então números e porcentagens aqui podem estar errados.",
    container_trailing: "O arquivo que contém este vídeo termina {count} bytes antes de um pacote inteiro, então os últimos pacotes estão faltando.",
    container_skipped_one: "Uma entrada na lista de fluxos deste arquivo não foi lida, então um fluxo pode estar faltando.",
    container_skipped_many: "{count} entradas na lista de fluxos deste arquivo não foram lidas, então um fluxo pode estar faltando.",
    text_guessed: CountWords::two(
        "Parte do texto deste arquivo foi adivinhada: {guessed} caractere de {total} não é o que a fonte define.",
        "Parte do texto deste arquivo foi adivinhada: {guessed} caracteres de {total} não são os caracteres que a fonte define.",
    ),
    text_declared_empty: CountWords::two(
        "Falta parte do texto deste arquivo: {missing} caractere de {total} não tem caractere no próprio documento.",
        "Falta parte do texto deste arquivo: {missing} caracteres de {total} não têm caractere no próprio documento.",
    ),
    face_substituted: "O texto deste arquivo foi composto com uma fonte que este programa traz, e não com a que o documento nomeia: {face}.",
    streams_over_limit: CountWords::two(
        "{count} fluxo de conteúdo neste arquivo pede mais bytes do que este leitor decodifica, então o texto dessas páginas pode estar faltando.",
        "{count} fluxos de conteúdo neste arquivo pedem mais bytes do que este leitor decodifica, então o texto dessas páginas pode estar faltando.",
    ),
    streams_damaged: CountWords::two(
        "{count} fluxo de conteúdo neste arquivo está danificado e não pôde ser decodificado, então o texto dessas páginas foi perdido.",
        "{count} fluxos de conteúdo neste arquivo estão danificados e não puderam ser decodificados, então o texto dessas páginas foi perdido.",
    ),
};

pub fn words(lang: Lang) -> &'static WarningWords {
    match lang {
        Lang::En => &EN,
        Lang::Ar => &AR,
        Lang::De => &DE,
        Lang::Es => &ES,
        Lang::Fa => &FA,
        Lang::Fr => &FR,
        Lang::Ru => &RU,
        Lang::Tr => &TR,
        Lang::Uk => &UK,
        Lang::Pt => &PT,
    }
}

pub fn render(lang: Lang, w: &W) -> String {
    let t = words(lang);
    match w {
        W::NoteMissing => t.note_missing.to_string(),
        W::PictureLinked => t.picture_linked.to_string(),
        W::DrawingEmpty => t.drawing_empty.to_string(),
        W::AltChunk { part } => fill(t.alt_chunk, &[("part", part.clone())]),
        W::NestedTable { rows, first } => fill(
            t.nested_table,
            &[("rows", rows.to_string()), ("first", first.clone())],
        ),
        W::CellParagraphs { cells, tables, first } => fill(
            t.cell_paragraphs,
            &[
                ("cells", cells.to_string()),
                ("tables", tables.to_string()),
                ("first", first.clone()),
            ],
        ),
        W::PictureMissing { .. } => t.picture_missing.to_string(),
        W::NotAPicture { .. } => t.not_a_picture.to_string(),
        W::SizeMismatch { .. } => t.size_mismatch.to_string(),
        W::ChecksumMismatch { .. } => t.checksum_mismatch.to_string(),
        W::ImageIncomplete => t.image_incomplete.to_string(),
        W::PictureDropped { page, .. } => fill(t.picture_dropped, &[("page", page.to_string())]),
        W::TextDropped { page, .. } => fill(t.text_dropped, &[("page", page.to_string())]),
        W::CommentDropped { .. } => t.comment_dropped.to_string(),
        W::HeaderFooterDropped { header, footer } => match (*header, *footer) {
            (0, _) => t.footer_dropped.to_string(),
            (_, 0) => t.header_dropped.to_string(),
            _ => t.header_footer_dropped.to_string(),
        },
        W::PictureReplaced { .. } => t.picture_replaced.to_string(),
        W::OcrEngineDigits { major, minor } => fill(t.ocr_engine_digits, &[("major", major.to_string()), ("minor", minor.to_string())]),
        W::ContainerNote { issue: CI::TrailingBytes, count } => fill(t.container_trailing, &[("count", count.to_string())]),
        W::ContainerNote { issue: CI::Skipped, count: 1 } => t.container_skipped_one.to_string(),
        W::ContainerNote { issue: CI::Skipped, count } => fill(t.container_skipped_many, &[("count", count.to_string())]),
        W::TextGuessed { guessed, total } => fill(
            t.text_guessed.form(form_of(lang, *guessed)),
            &[("guessed", guessed.to_string()), ("total", total.to_string())],
        ),
        W::TextDeclaredEmpty { missing, total } => fill(
            t.text_declared_empty.form(form_of(lang, *missing)),
            &[("missing", missing.to_string()), ("total", total.to_string())],
        ),
        W::FaceSubstituted { face } => fill(t.face_substituted, &[("face", face.to_string())]),
        W::StreamsOverLimit { count } => {
            fill(t.streams_over_limit.form(form_of(lang, *count)), &[("count", count.to_string())])
        }
        W::StreamsDamaged { count } => {
            fill(t.streams_damaged.form(form_of(lang, *count)), &[("count", count.to_string())])
        }
    }
}

/// Every template a kind of warning has, one per number form for a counted
/// kind and one for the rest. The slots test below walks these, so a form that
/// drops the number it counts is caught the same way a wrong slot name is.
#[cfg(test)]
fn forms_of(t: &WarningWords, name: &str) -> Vec<&'static str> {
    let counted = |c: &CountWords| c.all().to_vec();
    match name {
        "note_missing" => vec![t.note_missing],
        "picture_linked" => vec![t.picture_linked],
        "drawing_empty" => vec![t.drawing_empty],
        "alt_chunk" => vec![t.alt_chunk],
        "nested_table" => vec![t.nested_table],
        "cell_paragraphs" => vec![t.cell_paragraphs],
        "picture_missing" => vec![t.picture_missing],
        "not_a_picture" => vec![t.not_a_picture],
        "size_mismatch" => vec![t.size_mismatch],
        "checksum_mismatch" => vec![t.checksum_mismatch],
        "image_incomplete" => vec![t.image_incomplete],
        "picture_dropped" => vec![t.picture_dropped],
        "text_dropped" => vec![t.text_dropped],
        "comment_dropped" => vec![t.comment_dropped],
        "header_dropped" => vec![t.header_dropped],
        "footer_dropped" => vec![t.footer_dropped],
        "header_footer_dropped" => vec![t.header_footer_dropped],
        "picture_replaced" => vec![t.picture_replaced],
        "ocr_engine_digits" => vec![t.ocr_engine_digits],
        "container_trailing" => vec![t.container_trailing],
        "container_skipped_one" => vec![t.container_skipped_one],
        "container_skipped_many" => vec![t.container_skipped_many],
        "text_guessed" => counted(&t.text_guessed),
        "text_declared_empty" => counted(&t.text_declared_empty),
        "face_substituted" => vec![t.face_substituted],
        "streams_over_limit" => counted(&t.streams_over_limit),
        "streams_damaged" => counted(&t.streams_damaged),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wui::strings::ALL;

    #[test]
    fn the_table_list_and_the_settings_list_hold_the_same_languages() {
        assert_eq!(ALL.len(), TABLE_LANGS, "a language is in one list and not the other");
    }

    fn tables() -> Vec<(Lang, &'static WarningWords)> {
        ALL.iter().map(|l| (l.lang, words(l.lang))).collect()
    }

    fn samples() -> Vec<W> {
        vec![
            W::NoteMissing,
            W::PictureLinked,
            W::DrawingEmpty,
            W::AltChunk { part: "word/afchunk.html".to_string() },
            W::NestedTable { rows: 3, first: "row 1, column 2 of table 1".to_string() },
            W::CellParagraphs { cells: 312, tables: 9, first: "row 4, column 1 of table 2".to_string() },
            W::PictureMissing { part: "word/media/a.png".to_string() },
            W::NotAPicture { part: "word/media/b.bin".to_string() },
            W::SizeMismatch { name: "part 3".to_string() },
            W::ChecksumMismatch { name: "part 4".to_string() },
            W::ImageIncomplete,
            W::PictureDropped { page: 7, why: "unsupported".to_string() },
            W::CommentDropped { count: 2 },
            W::HeaderFooterDropped { header: 1, footer: 0 },
            W::HeaderFooterDropped { header: 0, footer: 2 },
            W::HeaderFooterDropped { header: 2, footer: 1 },
            W::PictureReplaced { pictures: Vec::new() },
            W::OcrEngineDigits { major: 5, minor: 9 },
            W::ContainerNote { issue: CI::TrailingBytes, count: 41 },
            W::ContainerNote { issue: CI::Skipped, count: 1 },
            W::ContainerNote { issue: CI::Skipped, count: 7 },
            W::TextGuessed { guessed: 12, total: 34 },
            W::TextDeclaredEmpty { missing: 12, total: 34 },
            W::FaceSubstituted { face: "LiberationSans, NotoNaskhArabic".to_string() },
            W::StreamsOverLimit { count: 2 },
            W::StreamsDamaged { count: 1 },
        ]
    }

    #[test]
    fn every_language_has_every_sentence() {
        for (lang, t) in tables() {
            for (i, s) in t.all().iter().enumerate() {
                assert!(!s.trim().is_empty(), "{:?} sentence {} is empty", lang, i);
            }
        }
    }

    #[test]
    fn the_arabic_declared_empty_sentence_names_both_counts() {
        // The Arabic sentence is the one whose noun form follows the number, so
        // it is checked here with a count of that shape rather than left to the
        // table-wide tests, which cannot see a wrong form.
        let w = W::TextDeclaredEmpty { missing: 17, total: 282 };
        let ar = render(Lang::Ar, &w);
        assert!(ar.contains("17") && ar.contains("282"), "a count is missing: {ar}");
        assert!(!ar.contains('{'), "a slot was left unfilled: {ar}");
        assert!(
            ar.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)),
            "the sentence is not in arabic letters: {ar}"
        );
        assert_ne!(ar, render(Lang::En, &w), "the arabic sentence is the english one");
    }

    #[test]
    fn no_language_ships_the_english_sentence_as_its_own() {
        let en = words(Lang::En).all();
        for (lang, t) in tables() {
            if lang == Lang::En {
                continue;
            }
            for (i, s) in t.all().iter().enumerate() {
                assert_ne!(*s, en[i], "{:?} sentence {} is still the english one", lang, i);
            }
        }
    }

    #[test]
    fn a_right_to_left_table_has_no_sentence_without_letters() {
        for (lang, t) in tables() {
            if !lang.rtl() {
                continue;
            }
            for (i, s) in t.all().iter().enumerate() {
                assert!(
                    s.chars().any(|c| c.is_alphanumeric()),
                    "{:?} sentence {} carries no letters at all",
                    lang,
                    i
                );
            }
        }
    }

    #[test]
    fn a_template_declares_only_slots_the_render_fills_and_uses_them_all() {
        for (lang, t) in tables() {
            for (field, filled) in SLOTS {
                let forms = forms_of(t, field);
                assert!(!forms.is_empty(), "{:?} sentence {field} has no template", lang);
                let mut used: Vec<&str> = Vec::new();
                for template in &forms {
                    for name in slot_names(template) {
                        assert!(
                            filled.contains(&name),
                            "{:?} {field} declares {{{name}}} and the render does not fill it",
                            lang
                        );
                        if !used.contains(&name) {
                            used.push(name);
                        }
                    }
                }
                used.sort_unstable();
                let mut expected: Vec<&str> = filled.to_vec();
                expected.sort_unstable();
                assert_eq!(used, expected, "{:?} sentence {field}: the forms use {used:?}", lang);
            }
        }
    }

    #[test]
    fn no_slot_is_left_unfilled_when_a_warning_is_rendered() {
        for (lang, _) in tables() {
            for w in samples() {
                let s = render(lang, &w);
                assert!(
                    !s.contains('{') && !s.contains('}'),
                    "{:?} left a slot in: {}",
                    lang,
                    s
                );
            }
        }
    }

    #[test]
    fn a_stopped_converter_says_which_file_it_stopped_on_in_every_language() {
        for lang in ALL.iter().map(|l| l.lang) {
            let s = crate::wui::strings::refusal_words(
                lang,
                &crate::RefusalKind::ConverterStopped { path: "report.docx".to_string() },
            );
            assert!(s.contains("report.docx"), "{:?} lost the file name: {}", lang, s);
            assert!(
                !s.contains('{') && !s.contains('}'),
                "{:?} left a slot in: {}",
                lang,
                s
            );
        }
    }

    #[test]
    fn a_sentence_changes_exactly_where_the_language_changes_its_form() {
        let counts = [0usize, 1, 2, 3, 11, 100];
        for (lang, t) in tables() {
            // Both counted warnings, so a table that fills one field per form and
            // leaves the other on its default is caught too.
            let fields = [("over the limit", &t.streams_over_limit), ("damaged", &t.streams_damaged)];
            for (which, field) in fields {
                for a in counts {
                    for b in counts {
                        let sa = field.form(form_of(lang, a));
                        let sb = field.form(form_of(lang, b));
                        assert_eq!(
                            sa == sb,
                            form_of(lang, a) == form_of(lang, b),
                            "{lang:?} {which}: counts {a} and {b} take {:?} and {:?} but their sentences {}",
                            form_of(lang, a),
                            form_of(lang, b),
                            if sa == sb { "match" } else { "differ" }
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_language_renders_all_six_counts_without_a_slot_left_over() {
        for lang in ALL.iter().map(|l| l.lang) {
            for n in [0usize, 1, 2, 3, 11, 100] {
                for w in [W::StreamsOverLimit { count: n }, W::StreamsDamaged { count: n }] {
                    let s = render(lang, &w);
                    assert!(!s.contains('{') && !s.contains('}'), "{lang:?} left a slot at {n}: {s}");
                    assert!(!s.trim().is_empty(), "{lang:?} rendered nothing at {n}");
                }
            }
        }
    }

    #[test]
    fn arabic_changes_the_counted_noun_with_the_number() {
        // The counted noun itself changes form with the category, so a template
        // that keeps one noun beside a changing number is wrong in four of the
        // six and wrong the same way in all of them - which a test comparing the
        // sentences to each other cannot see.
        let want = [(1usize, "\u{648}\u{627}\u{62d}\u{62f}"), (2, "\u{645}\u{62c}\u{631}\u{651}\u{64a}\u{627}"), (3, "\u{645}\u{62c}\u{627}\u{631}\u{64a}"), (11, "\u{645}\u{62c}\u{631}\u{649}")];
        for (n, noun) in want {
            let s = render(Lang::Ar, &W::StreamsOverLimit { count: n });
            assert!(s.contains(noun), "count {n} does not use its own noun {noun}: {s}");
        }
    }

    /// How many different sentences the counts below select in each language,
    /// which is how many of its number forms those counts reach.
    const DISTINCT_SENTENCES: &[(Lang, usize)] = &[
        (Lang::En, 2),
        (Lang::Ar, 6),
        (Lang::De, 2),
        (Lang::Es, 2),
        (Lang::Fa, 2),
        (Lang::Fr, 2),
        (Lang::Ru, 3),
        (Lang::Tr, 1),
        (Lang::Uk, 3),
        (Lang::Pt, 2),
    ];

    const COUNTS: [usize; 6] = [0, 1, 2, 3, 11, 100];

    fn lost(lang: Lang, guessed: bool, n: usize) -> String {
        if guessed {
            render(lang, &W::TextGuessed { guessed: n, total: 282 })
        } else {
            render(lang, &W::TextDeclaredEmpty { missing: n, total: 282 })
        }
    }

    fn loss_template(lang: Lang, guessed: bool, n: usize) -> &'static str {
        let t = if guessed { &words(lang).text_guessed } else { &words(lang).text_declared_empty };
        t.form(form_of(lang, n))
    }

    #[test]
    fn a_lost_character_is_counted_in_each_language_own_number_forms() {
        // A page that lost one character read the noun a count of eleven takes,
        // in every language at once, because the two sentences had one template
        // and the template hard-coded one noun. Each language is now asked for
        // zero, one, two, a few and eleven and more, and two counts take the
        // same sentence exactly when they take the same form in that language.
        for (lang, forms) in DISTINCT_SENTENCES {
            for guessed in [true, false] {
                let mut said: Vec<&'static str> = Vec::new();
                for n in COUNTS {
                    let s = lost(*lang, guessed, n);
                    assert!(!s.contains('{') && !s.contains('}'), "{lang:?} at {n} left a slot: {s}");
                    assert!(s.contains("282"), "{lang:?} at {n} lost the total: {s}");
                    let template = loss_template(*lang, guessed, n);
                    let want = fill(
                        template,
                        &[("guessed", n.to_string()), ("missing", n.to_string()), ("total", "282".to_string())],
                    );
                    assert_eq!(s, want, "{lang:?} at {n} did not render the form that count takes");
                    if !said.contains(&template) {
                        said.push(template);
                    }
                }
                assert_eq!(
                    said.len(),
                    *forms,
                    "{lang:?} takes {} of its number forms across {COUNTS:?}, not {forms}",
                    said.len()
                );
                for a in COUNTS {
                    for b in COUNTS {
                        assert_eq!(
                            loss_template(*lang, guessed, a) == loss_template(*lang, guessed, b),
                            form_of(*lang, a) == form_of(*lang, b),
                            "{lang:?}: counts {a} and {b} take {:?} and {:?} and their sentences {}",
                            form_of(*lang, a),
                            form_of(*lang, b),
                            if loss_template(*lang, guessed, a) == loss_template(*lang, guessed, b) {
                                "match"
                            } else {
                                "differ"
                            }
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn arabic_says_a_lost_character_in_the_form_its_number_takes() {
        // The reported reading: a page that lost one character said "1 من 282
        // حرفًا", the noun a count of eleven takes. Each count is checked for
        // the noun of its own form, in both sentences.
        let want = [(1usize, "حرف واحد"), (2, "حرفان"), (3, "أحرف"), (11, "حرفًا"), (100, "حرف من")];
        for (n, noun) in want {
            for guessed in [true, false] {
                let s = lost(Lang::Ar, guessed, n);
                assert!(s.contains(noun), "count {n} does not use its own noun {noun}: {s}");
            }
        }
        let one = lost(Lang::Ar, false, 1);
        assert!(!one.contains("حرفًا"), "one character is not in the many form: {one}");
        assert!(one.contains("282"), "the total is missing: {one}");
        assert!(
            one.contains("مفقود"),
            "one character is missing, not guessed, in this sentence: {one}"
        );
    }

    #[test]
    fn arabic_counts_a_hundred_with_the_singular_and_reads_the_last_two_digits() {
        // CLDR's Arabic rule reads the last two digits: 103 is counted like 3,
        // 111 like 11, and 100 or 1000 take a form of their own. The rule used
        // to send everything from 11 up with the many form, so a hundred streams
        // read as seventeen.
        for (n, form) in [
            (0usize, CountForm::Zero),
            (1, CountForm::One),
            (2, CountForm::Two),
            (3, CountForm::Few),
            (10, CountForm::Few),
            (11, CountForm::Many),
            (99, CountForm::Many),
            (100, CountForm::Other),
            (101, CountForm::Other),
            (102, CountForm::Other),
            (103, CountForm::Few),
            (111, CountForm::Many),
            (200, CountForm::Other),
            (1000, CountForm::Other),
        ] {
            assert_eq!(form_of(Lang::Ar, n), form, "arabic count {n}");
        }
    }

    #[test]
    fn the_slavic_rule_keeps_eleven_to_fourteen_out_of_the_paucal() {
        for lang in [Lang::Ru, Lang::Uk] {
            for n in [1usize, 21, 101, 1001] {
                assert_eq!(form_of(lang, n), CountForm::One, "{lang:?} count {n}");
            }
            for n in [2usize, 3, 4, 22, 24, 102, 1004] {
                assert_eq!(form_of(lang, n), CountForm::Few, "{lang:?} count {n}");
            }
            for n in [0usize, 5, 10, 11, 12, 13, 14, 111, 112, 100, 1000] {
                assert_eq!(form_of(lang, n), CountForm::Many, "{lang:?} count {n}");
            }
        }
    }

    #[test]
    fn arabic_says_a_hundred_streams_apart_from_seventeen() {
        // The many and other forms carry the same noun in this sentence, so the
        // other form is built with the partitive and a hundred reads as its own
        // count rather than as seventeen with a bigger number in front.
        for (over, damaged) in [(17usize, 100usize)] {
            let many = render(Lang::Ar, &W::StreamsOverLimit { count: over });
            let other = render(Lang::Ar, &W::StreamsOverLimit { count: damaged });
            assert_ne!(many, other, "a hundred streams reads as seventeen: {other}");
            assert!(other.contains("من مجاري المحتوى"), "a hundred takes its own sentence: {other}");
            let many = render(Lang::Ar, &W::StreamsDamaged { count: over });
            let other = render(Lang::Ar, &W::StreamsDamaged { count: damaged });
            assert_ne!(many, other, "a hundred damaged streams reads as seventeen: {other}");
        }
    }

}
