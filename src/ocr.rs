use crate::script::{self, DigitMode};
use crate::util::{which, Res};
use crate::pix::{L8, Pix};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OcrEngine {
    #[default]
    Tesseract,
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
    pub tessdata: Option<String>,
    pub verbose: bool,
    
    pub scratch: Option<String>,
    
    pub tool_timeout: Option<std::time::Duration>,
}

fn tool_limit(o: &OcrOpts) -> std::time::Duration {
    o.tool_timeout
        .unwrap_or(std::time::Duration::from_secs(900))
}

impl Default for OcrOpts {
    fn default() -> Self {
        OcrOpts {
            engine: OcrEngine::Tesseract,
            lang: "eng+ara".to_string(),
            psm: 3,
            digits: DigitMode::Keep,
            dpi: 300,
            prep: true,
            tables: false,
            tessdata: None,
            verbose: false,
            scratch: None,
            tool_timeout: None,
        }
    }
}

pub struct OcrOut {
    pub text: String,
    pub mean_conf: f32,
    /// Pages the engine was pointed at.
    pub pages: usize,
    /// Pages it read text from. A page it was pointed at and read nothing from
    /// is counted in `pages` and not here: the two are different facts, and the
    /// note a person reads has to say which one happened.
    pub pages_read: usize,
    pub tables: Vec<Vec<Vec<String>>>,
    
    pub flagged: Vec<FlaggedWord>,
    
    pub reread: Reread,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flag {
    
    pub low_confidence: bool,
    
    pub missing_characters: bool,

    /// A number the Arabic model read in a way the picture does not support:
    /// one glyph came back as two digits, and the Latin model could not settle
    /// what the number is. The number is left as read and flagged here, because
    /// a guessed number is worse than one someone checks.
    pub unreadable_number: bool,
}

impl Flag {
    pub fn any(&self) -> bool {
        self.low_confidence || self.missing_characters || self.unreadable_number
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.low_confidence {
            parts.push("low confidence");
        }
        if self.missing_characters {
            parts.push("missing characters");
        }
        if self.unreadable_number {
            parts.push("unreadable number");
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

#[derive(Clone)]
struct Word {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    conf: f32,
    text: String,
    block: i32,
    par: i32,
    line: i32,
    /// Set when the number in this word could not be settled and is being
    /// carried as read, so the flag travels with the word to the report.
    suspect: bool,
}

pub fn tesseract_bin() -> Option<String> {
    which("tesseract")
}

pub fn tesseract_search() -> crate::util::WhichTrace {
    crate::util::which_traced("tesseract")
}

pub fn missing_engine_message(t: &crate::util::WhichTrace, verbose: bool) -> String {
    let mut s = String::from(
        "the OCR engine is not installed: no tesseract program was found, so nothing was read.",
    );
    if cfg!(target_os = "windows") {
        s.push_str("\ninstall it with: winget install UB-Mannheim.TesseractOCR");
    } else if cfg!(target_os = "macos") {
        s.push_str("\ninstall it with: brew install tesseract tesseract-lang");
    } else {
        s.push_str(
            "\ninstall it with: sudo apt install tesseract-ocr tesseract-ocr-ara   (Debian/Ubuntu)",
        );
        s.push_str("\n                 sudo dnf install tesseract tesseract-langpack-ara  (Fedora)");
    }
    if verbose {
        s.push_str("\nsearched, in this order:");
        for d in &t.dirs {
            s.push_str(&format!("\n  {d}"));
        }
    } else {
        s.push_str(&format!("\n[searched: {}]", t.dirs.join(", ")));
    }
    s.push_str(&format!("\n[looked for: {}]", t.names.join(", ")));
    s
}

pub fn language_data_message(missing: &[String]) -> String {
    let mut msg = format!("language data missing: {}", missing.join(", "));
    msg.push_str(&format!(
        "\nlooked for: {}",
        missing
            .iter()
            .map(|l| format!("{l}.traineddata"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    msg.push_str("\ntessdata folders, in the order they are read:");
    for (dir, holds) in tessdata_folders() {
        let has = if holds.is_empty() { "nothing".to_string() } else { holds.join(", ") };
        msg.push_str(&format!("\n  {dir}  ({has})"));
    }
    match crate::util::asset_dir("tessdata") {
        Some(b) => msg.push_str(&format!(
            "\nput {}.traineddata in {b} - a model there is read without touching the system install",
            missing[0]
        )),
        None => msg.push_str(&format!(
            "\nthere is no assets/tessdata folder beside the binary: create one and put {}.traineddata \
             in it - a model there is read without touching the system install",
            missing[0]
        )),
    }
    for l in missing {
        msg.push_str(&format!(
            "\ninstall it with: sudo apt install tesseract-ocr-{}   (Debian/Ubuntu; macOS: brew install tesseract-lang)",
            l.replace('_', "-")
        ));
    }
    msg
}

/// The refusal for a `--tessdata` folder that cannot serve the language asked
/// for: it names the folder that was given and the model that is not in it, and
/// it says the folder came from the setting rather than from us, because the
/// person who set it is the one who can change it.
fn override_missing_message(dir: &std::path::Path, missing: &[String]) -> String {
    let names: Vec<String> = missing.iter().map(|l| format!("{l}.traineddata")).collect();
    let found = if dir.is_dir() {
        format!("{} does not hold {}", dir.display(), names.join(", "))
    } else {
        format!("{} is not a folder", dir.display())
    };
    let mut msg = format!("the OCR language data is not where the setting points: {found}");
    msg.push_str(&format!(
        "\nlooked in: {} and {}",
        dir.display(),
        dir.join("tessdata").display()
    ));
    for l in missing {
        msg.push_str(&format!(
            "\ninstall it with: sudo apt install tesseract-ocr-{}   (Debian/Ubuntu; macOS: brew install tesseract-lang)",
            l.replace('_', "-")
        ));
    }
    msg.push_str(
        "\nthe folder came from --tessdata; without it the program looks for the language in the \
         tessdata folders it knows",
    );
    msg
}

const PROBE_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

pub fn engine_version() -> Option<(u32, u32)> {
    static V: std::sync::OnceLock<Option<(u32, u32)>> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        
        let mut c = std::process::Command::new("tesseract");
        c.arg("--version");
        let o = crate::util::output_within(&mut c, PROBE_LIMIT).ok()?;
        let mut s = String::from_utf8_lossy(&o.stdout).to_string();
        s.push_str(&String::from_utf8_lossy(&o.stderr));
        parse_version(&s)
    })
}

pub fn parse_version(s: &str) -> Option<(u32, u32)> {
    let line = s
        .lines()
        .map(str::trim)
        .find(|l| l.to_ascii_lowercase().starts_with("tesseract "))?;
    let rest = line["tesseract ".len()..].trim();
    let mut it = rest.split('.');
    let major = leading_number(it.next()?)?;
    let minor = leading_number(it.next()?)?;
    Some((major, minor))
}

fn leading_number(s: &str) -> Option<u32> {
    let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if d.is_empty() {
        None
    } else {
        d.parse().ok()
    }
}

pub const DIGITS_FIRST_GOOD: (u32, u32) = (5, 0);

pub fn numeric_token(s: &str) -> bool {
    let s = s.trim();
    let body = s.strip_suffix('%').unwrap_or(s);
    let body = body.strip_prefix(['+', '-']).unwrap_or(body);
    if body.is_empty() {
        return false;
    }
    let mut after_digit = false;
    for c in body.chars() {
        if c.is_numeric() {
            after_digit = true;
        } else if matches!(c, ',' | '.' | '/') {
            if !after_digit {
                return false;
            }
            after_digit = false;
        } else {
            return false;
        }
    }
    after_digit
}

pub fn number_core(s: &str) -> (usize, usize) {
    let keep = |c: char| c.is_numeric() || matches!(c, '%' | '+' | '-');
    let start = s.char_indices().find(|(_, c)| keep(*c)).map(|(i, _)| i).unwrap_or(s.len());
    let end = s
        .char_indices()
        .rev()
        .find(|(_, c)| keep(*c))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(start);
    (start, end.max(start))
}

fn percent_token(s: &str) -> bool {
    s.strip_suffix('%').is_some_and(numeric_token)
}

pub fn percent_at_the_end(s: &str) -> String {
    match s.strip_prefix('%') {
        Some(rest) if numeric_token(rest) && !rest.contains('%') => format!("{rest}%"),
        _ => s.to_string(),
    }
}

fn percents_at_the_end(words: &mut [Word]) {
    for w in words.iter_mut() {
        let fixed = percent_at_the_end(&w.text);
        if fixed != w.text {
            w.text = fixed;
        }
    }
}

pub fn accept_reread(word: &str, again: &str) -> bool {
    if !word.chars().any(char::is_numeric) || word.chars().any(char::is_alphabetic) {
        return false;
    }
    let ordered = percent_at_the_end(again);
    
    let seen = digits_of(word);
    let again_digits = digits_of(&ordered);
    if again_digits.is_empty() || !seen.contains(&again_digits) {
        return false;
    }
    if !numeric_token(word) {
        return numeric_token(&ordered);
    }
    if word.contains('/') && !percent_token(word) && percent_token(&ordered) {
        return true;
    }
    
    !word.contains('%')
        && percent_token(&ordered)
        && word.chars().all(|c| c.is_numeric())
        && again_digits.chars().count() < seen.chars().count()
}

fn digits_of(s: &str) -> String {
    s.chars().filter(|c| c.is_numeric()).collect()
}

pub const REREAD_CAP: usize = 40;

pub const REREAD_BUDGET_MS: u128 = 800;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reread {
    pub tried: usize,
    pub accepted: usize,
    
    pub capped: bool,
    
    pub timed_out: bool,
    
    pub skipped: usize,
    
    pub one_pass: bool,
}

impl Reread {
    pub fn any(&self) -> bool {
        self.tried > 0 || self.capped || self.timed_out
    }

    pub fn note(&self) -> String {
        if !self.any() {
            return String::new();
        }
        let how = if self.one_pass { " in one pass" } else { "" };
        let mut s = format!("{} digit token(s) re-read{how}, {} accepted", self.tried, self.accepted);
        if self.capped {
            s.push_str(&format!(
                ", the cap of {REREAD_CAP} stopped it - {} token(s) were not re-read",
                self.skipped
            ));
        } else if self.timed_out {
            s.push_str(&format!(
                ", the {REREAD_BUDGET_MS} ms budget stopped it - {} token(s) were not re-read",
                self.skipped
            ));
        }
        s
    }
}

pub fn wants_reread(word: &str) -> bool {
    
    let (a, b) = number_core(word);
    
    if word[..a].chars().chain(word[b..].chars()).any(char::is_alphabetic) {
        return false;
    }
    let word = &word[a..b];
    if !word.chars().any(char::is_numeric) || word.chars().any(char::is_alphabetic) {
        return false;
    }
    let number_shaped = word
        .chars()
        .all(|c| c.is_numeric() || matches!(c, ',' | '.' | '/' | '%' | '+' | '-'));
    if !number_shaped {
        return false;
    }
    if word.contains('/') && !percent_token(word) {
        return true;
    }
    
    word.chars().all(|c| c.is_numeric()) && word.chars().filter(|c| c.is_numeric()).count() >= 2
}

/// A successful exit is not proof that the language loaded.
///
/// Tesseract 5 keeps looking along its own path after a `TESSDATA_PREFIX` it
/// cannot use, so a prefix that holds nothing can end as an empty read rather
/// than an error; tesseract 4 stops instead. Both say on stderr that the data
/// file could not be opened or the language could not be loaded, and that
/// sentence is the difference between "this page has nothing on it" and "the
/// data for this language is not here". It is read only when the read came back
/// empty, so a page that did read is never turned into a failure over a model
/// the engine did not need.
fn could_not_load_language(stderr: &str, lang: &str) -> Option<String> {
    let said = stderr.lines().map(str::trim).find(|l| {
        l.starts_with("Error opening data file")
            || l.starts_with("Failed loading language")
            || l.starts_with("Could not initialize tesseract")
    })?;
    Some(format!(
        "the OCR engine could not load the language data for {lang}: {said}\nthat is the language \
         data and not the page: install it, or point --tessdata at a folder that holds it"
    ))
}

fn run_tesseract_line(img_path: &str, o: &OcrOpts, tessdata: &Option<String>, psm: u32) -> Res<String> {
    run_tesseract_lang(img_path, &o.lang, o, tessdata, psm)
}

fn run_tesseract_lang(
    img_path: &str,
    lang: &str,
    o: &OcrOpts,
    tessdata: &Option<String>,
    psm: u32,
) -> Res<String> {
    let mut cmd = std::process::Command::new("tesseract");
    cmd.arg(img_path)
        .arg("stdout")
        .arg("-l")
        .arg(lang)
        .arg("--oem")
        .arg("1")
        .arg("--psm")
        .arg(psm.to_string())
        .arg("-c")
        .arg("preserve_interword_spaces=1");
    if let Some(d) = tessdata {
        cmd.env("TESSDATA_PREFIX", d);
    }
    let out = crate::util::output_within(&mut cmd, tool_limit(o))
        .map_err(|e| format!("tesseract {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "tesseract failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty()
        && let Some(why) = could_not_load_language(&String::from_utf8_lossy(&out.stderr), lang)
    {
        return Err(why);
    }
    Ok(text)
}

fn crop_box(w: &Word, page: &L8, orig: &L8, map: PrepMap) -> L8 {
    let x0 = (w.left - 6).max(0);
    let y0 = (w.top - 6).max(0);
    let x1 = ((w.left + w.width + 6).max(0)).min(page.width() as i32);
    let y1 = ((w.top + w.height + 6).max(0)).min(page.height() as i32);
    if x1 <= x0 || y1 <= y0 {
        return L8::from_pixel(1, 1, [255u8]);
    }
    let c = if map.exact {
        let (ox0, oy0, ox1, oy1) = map.to_orig(x0, y0, x1, y1, orig.width(), orig.height());
        if ox1 <= ox0 || oy1 <= oy0 {
            return L8::from_pixel(1, 1, [255u8]);
        }
        L8::from_fn(ox1 - ox0, oy1 - oy0, |x, y| orig.get_pixel(ox0 + x, oy0 + y))
    } else {
        L8::from_fn((x1 - x0) as u32, (y1 - y0) as u32, |x, y| {
            page.get_pixel((x0 as u32) + x, (y0 as u32) + y)
        })
    };
    if c.width() < 1200 && c.height() < 400 {
        scale_l8(&c, c.width() * 2, c.height() * 2, crate::resample::Kernel::Lanczos3)
    } else {
        c
    }
}

fn reread_strip(boxes: &[L8], o: &OcrOpts, tmp: &str, tessdata: &Option<String>) -> Option<Vec<String>> {
    const GAP: u32 = 30;
    const MARGIN: u32 = 10;
    let w = boxes.iter().map(|b| b.width()).max()? + 2 * MARGIN;
    let h: u32 = boxes.iter().map(|b| b.height() + GAP).sum::<u32>() + GAP;
    let mut strip = L8::from_pixel(w, h, [255u8]);
    let mut y = GAP;
    for b in boxes {
        for yy in 0..b.height() {
            for xx in 0..b.width() {
                strip.put_pixel(xx + MARGIN, y + yy, b.get_pixel(xx, yy));
            }
        }
        y += b.height() + GAP;
    }
    let p = std::path::Path::new(tmp).join("strip.png");
    crate::imgconv::save_pix(&Pix::L8(strip), &p.to_string_lossy()).ok()?;
    let out = run_tesseract_line(&p.to_string_lossy(), o, tessdata, 6).ok()?;
    let lines: Vec<String> = out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() == boxes.len() {
        Some(lines)
    } else {
        None
    }
}

fn apply_reread(word: &mut String, again: &str) -> bool {
    let (a, b) = number_core(word);
    let (c, d) = number_core(again);
    if b <= a || d <= c {
        return false;
    }
    if !accept_reread(&word[a..b], &again[c..d]) {
        return false;
    }
    
    let core = &again[c..d];
    if !core
        .chars()
        .all(|c| c.is_numeric() || matches!(c, ',' | '.' | '/' | '%' | '+' | '-'))
    {
        return false;
    }
    let fixed = percent_at_the_end(core);
    let new = format!("{}{}{}", &word[..a], fixed, &word[b..]);
    *word = new;
    true
}

fn reread_digits(
    words: &mut [Word],
    page: &L8,
    orig: &L8,
    map: PrepMap,
    o: &OcrOpts,
    tmp: &str,
    tessdata: &Option<String>,
) -> Reread {
    let mut r = Reread::default();
    
    let mut rtl: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    for w in words.iter() {
        if script::is_rtl_text(&w.text) {
            rtl.insert((w.block, w.par, w.line));
        }
    }
    let mut todo: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            wants_reread(&w.text) && (w.text.contains('/') || rtl.contains(&(w.block, w.par, w.line)))
        })
        .map(|(i, _)| i)
        .collect();
    if todo.is_empty() {
        return r;
    }
    if todo.len() > REREAD_CAP {
        r.capped = true;
        r.skipped = todo.len() - REREAD_CAP;
        todo.truncate(REREAD_CAP);
    }

    if map.exact {
        let boxes: Vec<L8> = todo.iter().map(|&i| crop_box(&words[i], page, orig, map)).collect();
        if let Some(lines) = reread_strip(&boxes, o, tmp, tessdata) {
            r.one_pass = true;
            for (k, line) in lines.iter().enumerate() {
                r.tried += 1;
                if apply_reread(&mut words[todo[k]].text, line) {
                    r.accepted += 1;
                }
            }
            return r;
        }
    }

    let started = std::time::Instant::now();
    for (n, &i) in todo.iter().enumerate() {
        if r.tried == REREAD_CAP {
            r.capped = true;
            r.skipped += todo.len() - n;
            break;
        }
        if started.elapsed().as_millis() >= REREAD_BUDGET_MS {
            r.timed_out = true;
            r.skipped += todo.len() - n;
            break;
        }
        let crop = crop_box(&words[i], page, orig, map);
        r.tried += 1;
        let p = std::path::Path::new(tmp).join(format!("token-{n}.png"));
        if crate::imgconv::save_pix(&Pix::L8(crop), &p.to_string_lossy()).is_err() {
            continue;
        }
        let psm = if map.exact { 8 } else { 7 };
        let Ok(again) = run_tesseract_line(&p.to_string_lossy(), o, tessdata, psm) else {
            continue;
        };
        if apply_reread(&mut words[i].text, &again) {
            r.accepted += 1;
        }
    }
    r
}

/// The Arabic traineddata reads the percent sign as two ASCII digits: the sign
/// is not in its character set as a sign, so "12%" comes back as "9612" and the
/// number is wrong before anything downstream can see a percent at all. What
/// comes back is shaped like a number rather than like a mistake, so no
/// confidence floor and no shape check catches it on its own.
///
/// So every number on a page with Arabic on it is put to the Latin model, which
/// reads the sign correctly, and taken only when it comes back as exactly the
/// digits the Arabic model produced with a percent sign beside them. Where the
/// picture holds no percent the number stands as read. Where it holds one and
/// the digits do not line up, the word is flagged, never guessed: a number
/// someone checks is worth more than a number that looks fine.
pub const PERCENT_LANG: &str = "eng";

/// The most words this pass will put to the Latin model on one page, so a page
/// full of numbers costs a bounded amount of time. Past it a word stands as
/// read: it was a number worth asking about, not a number known to be wrong.
pub const PERCENT_CAP: usize = 40;

/// What the Latin model made of a word the Arabic model read as digits.
enum PercentVerdict {
    /// The sign was the two leading characters: the digits line up.
    Fixed,
    /// There is a percent sign in the picture but the reading does not line up
    /// with it, or there is no Latin model installed to ask.
    Unclear,
    /// Nothing percent-shaped here; the word is a number as read.
    Quiet,
}

fn percent_reading(arabic: &str, again: &str) -> PercentVerdict {
    let tail: String = arabic.chars().skip(2).collect();
    // The crop is read in visual order, where the sign sits to the left of the
    // digits; the text is written in logical order, where it sits to the right.
    let ordered = percent_at_the_end(again.trim());
    let body = ordered.as_str();
    match body.strip_suffix('%') {
        Some(head) => {
            if !head.is_empty() && head == tail {
                PercentVerdict::Fixed
            } else {
                PercentVerdict::Unclear
            }
        }
        None => {
            if body.contains('%') || body.contains('\u{066a}') {
                PercentVerdict::Unclear
            } else {
                PercentVerdict::Quiet
            }
        }
    }
}

/// A word that is only a number. Any such word is worth putting to the Latin
/// model on a page the Arabic model read, because the two digits it invents for
/// a percent sign look exactly like a number: "9612" is not shaped like a
/// mistake, it is shaped like a year.
fn number_token(w: &Word) -> bool {
    let digits = w.text.chars().filter(|c| c.is_numeric()).count();
    digits >= 3
        && w.text
            .chars()
            .all(|c| c.is_numeric() || matches!(c, '.' | ','))
}

/// Whether the Latin model can be asked. The job's own tessdata folder is a
/// fact about this run and is checked first; past that the answer comes from the
/// languages the caller says are installed, never from a second look at the
/// machine, so a caller can say "none" and mean it.
fn latin_installed(tessdata: &Option<String>, langs: &[String]) -> bool {
    if let Some(d) = tessdata {
        let p = std::path::Path::new(d).join(format!("{PERCENT_LANG}.traineddata"));
        if p.is_file() {
            return true;
        }
    }
    langs.iter().any(|x| x == PERCENT_LANG)
}

fn percent_pass(
    words: &mut [Word],
    page: &L8,
    orig: &L8,
    map: PrepMap,
    o: &OcrOpts,
    tmp: &str,
    tessdata: &Option<String>,
    langs: &[String],
) {
    // The defect belongs to the Arabic model, so a page with no Arabic on it is
    // left alone rather than sent through a second pass for nothing.
    if !words
        .iter()
        .any(|w| w.text.chars().any(script::is_arabic_letter))
    {
        return;
    }
    let mut todo: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| number_token(w))
        .map(|(i, _)| i)
        .collect();
    if todo.is_empty() {
        return;
    }
    if !latin_installed(tessdata, langs) {
        // Without the Latin model there is no safe read of a percent number:
        // the Arabic model turns the sign into two digits at ordinary
        // confidence, so any number on the page could be one. Every one of them
        // is flagged and none is rewritten. Nothing here tries to guess which
        // numbers held a sign from the ink, because a guess dressed as a check
        // is how a wrong number gets through.
        for &i in &todo {
            words[i].suspect = true;
        }
        return;
    }
    if todo.len() > PERCENT_CAP {
        todo.truncate(PERCENT_CAP);
    }
    let started = std::time::Instant::now();
    for (n, &i) in todo.iter().enumerate() {
        if started.elapsed().as_millis() >= REREAD_BUDGET_MS {
            // Past the budget the rest are left exactly as read: they were
            // numbers worth asking about, not numbers known to be wrong, and a
            // flag that fires on a machine being slow is not a flag.
            break;
        }
        let crop = crop_box(&words[i], page, orig, map);
        let p = std::path::Path::new(tmp).join(format!("percent-{n}.png"));
        if crate::imgconv::save_pix(&Pix::L8(crop), &p.to_string_lossy()).is_err() {
            // The picture could not be handed over. That says nothing about the
            // number, so it stands as read rather than being flagged.
            continue;
        }
        let psm = if map.exact { 8 } else { 7 };
        let again = match run_tesseract_lang(&p.to_string_lossy(), PERCENT_LANG, o, tessdata, psm) {
            Ok(s) => s,
            // A model that did not answer is not evidence about the number.
            Err(_) => continue,
        };
        match percent_reading(&words[i].text, &again) {
            PercentVerdict::Fixed => {
                let tail: String = words[i].text.chars().skip(2).collect();
                words[i].text = format!("{tail}%");
            }
            PercentVerdict::Unclear => words[i].suspect = true,
            PercentVerdict::Quiet => {}
        }
    }
}

pub fn digits_warning(
    engine: OcrEngine,
    version: Option<(u32, u32)>,
) -> Option<sigha_formats::warn::Warning> {
    if engine != OcrEngine::Tesseract {
        return None;
    }
    let (major, minor) = version?;
    if (major, minor) >= DIGITS_FIRST_GOOD {
        return None;
    }
    Some(sigha_formats::warn::Warning::OcrEngineDigits { major, minor })
}

pub fn system_langs() -> Vec<String> {
    system_langs_probed().unwrap_or_default()
}

pub fn system_langs_probed() -> Res<Vec<String>> {
    let mut c = std::process::Command::new("tesseract");
    c.arg("--list-langs");
    let out = crate::util::output_within(&mut c, PROBE_LIMIT)
        .map_err(|e| language_list_message(&e.to_string()))?;
    let s = String::from_utf8_lossy(&out.stdout).to_string()
        + &String::from_utf8_lossy(&out.stderr);
    let mut langs = Vec::new();
    for line in s.lines() {
        let l = line.trim();
        if l.is_empty() || l.to_ascii_lowercase().starts_with("list of") {
            continue;
        }
        if l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            langs.push(l.to_string());
        }
    }
    langs.sort();
    langs.dedup();
    Ok(langs)
}

pub fn language_list_message(why: &str) -> String {
    format!(
        "the OCR engine did not answer `tesseract --list-langs`, so this build cannot tell which \
         languages are installed: {why}\nnothing was read from the picture, because the language \
         it needs cannot be confirmed installed. Run `tesseract --list-langs` yourself: if that \
         prints a list, the program answering is not the one this build found."
    )
}

pub fn bundled_langs() -> Vec<String> {
    let dir = match crate::util::asset_dir("tessdata") {
        Some(d) => d,
        None => return Vec::new(),
    };
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(base) = n.strip_suffix(".traineddata") {
                v.push(base.to_string());
            }
        }
    }
    v.sort();
    v
}

fn system_tessdata_dir() -> Option<String> {
    
    let mut c = std::process::Command::new("tesseract");
    c.arg("--print-tessdata-dir");
    if let Ok(o) = crate::util::output_within(&mut c, PROBE_LIMIT) {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if std::path::Path::new(&s).is_dir() {
            return Some(s);
        }
    }
    for c in TESSDATA_CANDIDATES {
        if std::path::Path::new(c).is_dir() {
            return Some(c.to_string());
        }
    }
    None
}

const TESSDATA_CANDIDATES: [&str; 5] = [
    "/usr/share/tesseract-ocr/5/tessdata",
    "/usr/share/tesseract-ocr/4.00/tessdata",
    "/usr/share/tessdata",
    "/usr/local/share/tessdata",
    "/opt/homebrew/share/tessdata",
];

fn models_in(dir: &std::path::Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(base) = n.strip_suffix(".traineddata") {
                v.push(base.to_string());
            }
        }
    }
    v.sort();
    v
}

/// Which of `langs` have no model in `dir`.
///
/// Both layouts are read, because the same variable means two things to the two
/// engines in the field: tesseract 4 reads `TESSDATA_PREFIX` as the tessdata
/// folder itself, and tesseract 5 as the folder that holds `tessdata`. A folder
/// that serves the language in either layout is a folder an engine can use, so
/// this is a check about the models and not about a version.
fn models_missing(dir: &std::path::Path, langs: &[String]) -> Vec<String> {
    langs
        .iter()
        .filter(|l| {
            let name = format!("{l}.traineddata");
            !dir.join(&name).is_file() && !dir.join("tessdata").join(&name).is_file()
        })
        .cloned()
        .collect()
}

fn tessdata_folders() -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = Vec::new();
    let mut push = |d: String| {
        if v.iter().any(|(x, _)| *x == d) {
            return;
        }
        let models = models_in(std::path::Path::new(&d));
        v.push((d, models));
    };
    if let Some(d) = system_tessdata_dir() {
        push(d);
    }
    for c in TESSDATA_CANDIDATES {
        if std::path::Path::new(c).is_dir() {
            push(c.to_string());
        }
    }
    if let Some(b) = crate::util::asset_dir("tessdata") {
        push(b);
    }
    v
}

fn tessdata_dir(langs: &[String], override_dir: Option<&str>, tmp: &str) -> Res<Option<String>> {
    if let Some(d) = override_dir {
        // A folder the caller named is used only if it can serve the language
        // that was asked for. It used to be returned unchecked, and what that
        // cost was not small: an engine that keeps looking along its own path
        // after a prefix it cannot use reads the page from models nobody chose,
        // or reads nothing and leaves the page described as blank. Both answers
        // hide the one thing the person can act on, which is that the folder
        // they gave does not hold the language. Checked here, the sentence is
        // ours, it names the folder, and it is said before the engine starts
        // and before any page is called empty.
        let dir = std::path::Path::new(d);
        let missing = if dir.is_dir() {
            models_missing(dir, langs)
        } else {
            langs.to_vec()
        };
        if !missing.is_empty() {
            return Err(override_missing_message(dir, &missing));
        }
        return Ok(Some(d.to_string()));
    }
    let sys = system_langs_probed()?;
    let missing: Vec<&String> = langs.iter().filter(|l| !sys.contains(l)).collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let bundled = crate::util::asset_dir("tessdata");
    let mut have_all = true;
    for l in &missing {
        let ok = bundled
            .as_ref()
            .map(|d| std::path::Path::new(d).join(format!("{}.traineddata", l)).is_file())
            .unwrap_or(false);
        if !ok {
            have_all = false;
        }
    }
    if !have_all {
        let names: Vec<String> = missing.iter().map(|s| s.to_string()).collect();
        return Err(language_data_message(&names));
    }
    
    let merged = std::path::Path::new(tmp).join("tessdata");
    std::fs::create_dir_all(&merged).map_err(|e| format!("{}: {}", merged.display(), e))?;
    let mut wanted: Vec<&String> = langs.iter().collect();
    let osd = "osd".to_string();
    wanted.push(&osd);
    let sysdir = system_tessdata_dir();
    for l in &wanted {
        let name = format!("{l}.traineddata");
        if let Some(d) = &sysdir {
            copy_model(&std::path::Path::new(d).join(&name), &merged.join(&name))?;
        }
        if let Some(b) = &bundled {
            copy_model(&std::path::Path::new(b).join(&name), &merged.join(&name))?;
        }
    }
    
    for l in langs {
        let name = format!("{l}.traineddata");
        if !merged.join(&name).is_file() {
            return Err(format!(
                "language data could not be prepared: {name} is not in the job's tessdata folder \
                 ({}). The file was present when it was looked for, so it moved or vanished while \
                 the job was starting; run the conversion again. Nothing was written.",
                merged.display()
            ));
        }
    }
    Ok(Some(merged.to_string_lossy().to_string()))
}

fn copy_model(src: &std::path::Path, dst: &std::path::Path) -> Res<()> {
    
    if dst.exists() || !src.is_file() {
        return Ok(());
    }
    std::fs::copy(src, dst).map(|_| ()).map_err(|e| {
        format!(
            "language data could not be prepared: {} -> {}: {e}\n\
             The file is present; copying it into this job's own tessdata folder failed. \
             That is a folder that cannot be written, a full disk, or an install that is not \
             whole - not a missing language, and not something a TESSDATA_PREFIX setting \
             would change. Nothing was written.",
            src.display(),
            dst.display()
        )
    })
}

fn to_gray(img: &Pix) -> L8 {
    img.to_luma8()
}

fn otsu(gray: &L8) -> u8 {
    let mut hist = [0u32; 256];
    for p in gray.pixels() {
        hist[p[0] as usize] += 1;
    }
    let total: u32 = gray.width() * gray.height();
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, c)| i as f64 * *c as f64)
        .sum();
    let mut sum_b = 0.0;
    let mut w_b = 0u32;
    let mut best = 0u8;
    let mut best_var = -1.0;
    for (t, count) in hist.iter().enumerate() {
        w_b += *count;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as f64 * *count as f64;
        let m_b = sum_b / w_b as f64;
        let m_f = (sum - sum_b) / w_f as f64;
        let var = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            best = t as u8;
        }
    }
    best
}

fn is_photo_like(gray: &L8) -> bool {
    let mut hist = [0u32; 256];
    let mut n = 0u32;
    for (i, p) in gray.pixels().enumerate() {
        if i % 7 == 0 {
            hist[p[0] as usize] += 1;
            n += 1;
        }
    }
    if n == 0 {
        return false;
    }
    let levels = hist.iter().filter(|c| **c > n / 500).count();
    levels > 24
}

fn rotate_gray(img: &L8, deg: f32) -> L8 {
    let (w, h) = (img.width(), img.height());
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let a = deg.to_radians();
    let (s, c) = (a.sin(), a.cos());
    let mut out = L8::from_pixel(w, h, [255u8]);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let sx = cx + dx * c + dy * s;
            let sy = cy - dx * s + dy * c;
            if sx >= 0.0 && sy >= 0.0 && sx < w as f32 && sy < h as f32 {
                out.put_pixel(x, y, img.get_pixel(sx as u32, sy as u32));
            }
        }
    }
    out
}

fn row_score(img: &L8) -> f64 {
    let mut rows = vec![0f64; img.height() as usize];
    for (y, row) in img.rows().enumerate() {
        let mut ink = 0f64;
        for v in row {
            ink += (255 - *v as i32) as f64;
        }
        rows[y] = ink;
    }
    let mean = rows.iter().sum::<f64>() / rows.len().max(1) as f64;
    rows.iter().map(|v| (v - mean) * (v - mean)).sum()
}

fn estimate_skew(gray: &L8) -> f32 {
    let small = if gray.width() > 500 {
        let k = 500.0 / gray.width() as f32;
        let nh = ((gray.height() as f32 * k) as u32).max(1);
        scale_l8(gray, 500, nh, crate::resample::Kernel::Triangle)
    } else {
        gray.clone()
    };
    let t = otsu(&small);
    let mut bin = small.clone();
    for p in bin.pixels_mut() {
        p[0] = if p[0] < t { 0 } else { 255 };
    }
    let mut best_angle = 0.0f32;
    let mut best_score = -1.0f64;
    let mut a = -6.0f32;
    while a <= 6.0 {
        let r = rotate_gray(&bin, a);
        let s = row_score(&r);
        if s > best_score {
            best_score = s;
            best_angle = a;
        }
        a += 0.5;
    }
    best_angle
}

fn pad(img: &L8, px: u32) -> L8 {
    let (w, h) = (img.width() + 2 * px, img.height() + 2 * px);
    let mut out = L8::from_pixel(w, h, [255u8]);
    for y in 0..img.height() {
        for x in 0..img.width() {
            out.put_pixel(x + px, y + px, img.get_pixel(x, y));
        }
    }
    out
}

fn scale_l8(img: &L8, w: u32, h: u32, k: crate::resample::Kernel) -> L8 {
    let out = crate::resample::pix(&Pix::L8(img.clone()), w as usize, h as usize, k);
    match out {
        Pix::L8(b) => b,
        other => other.to_luma8(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrepMap {
    pub scale: f32,
    pub pad: u32,
    pub exact: bool,
}

impl PrepMap {
    
    pub fn to_orig(&self, x0: i32, y0: i32, x1: i32, y1: i32, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let f = |v: i32, n: u32| -> u32 {
            let o = ((v as f32 - self.pad as f32) / self.scale).round();
            (o.max(0.0) as u32).min(n)
        };
        (f(x0, w), f(y0, h), f(x1, w), f(y1, h))
    }
}

fn preprocess(g: &L8, verbose: bool) -> (L8, PrepMap) {
    let mut g = g.clone();
    let mut scale = 1.0f32;
    let mut exact = true;
    if g.width() > 4000 {
        let k = 4000.0 / g.width() as f32;
        let nh = ((g.height() as f32 * k) as u32).max(1);
        g = scale_l8(&g, 4000, nh, crate::resample::Kernel::Triangle);
        scale *= k;
    }
    let photo = is_photo_like(&g);
    if photo {
        let t = otsu(&g);
        for p in g.pixels_mut() {
            p[0] = if p[0] < t { 0 } else { 255 };
        }
        let angle = estimate_skew(&g);
        if angle.abs() >= 0.4 {
            if verbose {
                eprintln!("  deskew: {:.1} deg", angle);
            }
            g = rotate_gray(&g, angle);
            exact = false;
        }
    }
    if g.width() < 1100 {
        let k = (1100.0 / g.width() as f32).min(3.0);
        let nw = (g.width() as f32 * k) as u32;
        let nh = (g.height() as f32 * k) as u32;
        g = scale_l8(&g, nw, nh, crate::resample::Kernel::Lanczos3);
        scale *= k;
        if verbose {
            eprintln!("  upscaled to {}x{}", nw, nh);
        }
    }
    (pad(&g, 24), PrepMap { scale, pad: 24, exact })
}

fn run_tesseract(img_path: &str, o: &OcrOpts, tessdata: &Option<String>) -> Res<Vec<Word>> {
    let mut cmd = std::process::Command::new("tesseract");
    cmd.arg(img_path)
        .arg("stdout")
        .arg("-l")
        .arg(&o.lang)
        .arg("--oem")
        .arg("1")
        .arg("--psm")
        .arg(o.psm.to_string())
        .arg("-c")
        .arg("preserve_interword_spaces=1")
        
        .arg("-c")
        .arg("tessedit_create_tsv=1");
    if let Some(d) = tessdata {
        cmd.env("TESSDATA_PREFIX", d);
    }
    let out = crate::util::output_within(&mut cmd, tool_limit(o)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut {
            
            return format!("tesseract {e}");
        }
        format!(
            "cannot run tesseract: {}\ninstall it with: sudo apt install tesseract-ocr tesseract-ocr-ara",
            e
        )
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("tesseract failed: {}", err));
    }
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let words = parse_tsv(&s);
    if words.is_empty()
        && let Some(why) = could_not_load_language(&stderr, &o.lang)
    {
        return Err(why);
    }
    Ok(words)
}

fn parse_tsv(s: &str) -> Vec<Word> {
    let mut words = Vec::new();
    for (i, line) in s.lines().enumerate() {
        if i == 0 {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 {
            continue;
        }
        if f[0] != "5" {
            continue;
        }
        let text = f[11].trim();
        if text.is_empty() {
            continue;
        }
        let conf: f32 = f[10].parse().unwrap_or(-1.0);
        if conf < 0.0 {
            continue;
        }
        words.push(Word {
            left: f[6].parse().unwrap_or(0),
            top: f[7].parse().unwrap_or(0),
            width: f[8].parse().unwrap_or(0),
            height: f[9].parse().unwrap_or(0),
            conf,
            text: text.to_string(),
            block: f[2].parse().unwrap_or(0),
            par: f[3].parse().unwrap_or(0),
            line: f[4].parse().unwrap_or(0),
            suspect: false,
        });
    }
    words
}

fn clean_line(s: &str, o: &OcrOpts) -> String {
    let mut t = script::presentation_to_base(s);
    if t.chars().any(script::is_arabic_letter) {
        t = script::strip_tatweel(&t);
    }
    t = script::map_digits(&t, o.digits);
    script::tidy_spaces(&t)
}

fn visible_chars(s: &str) -> usize {
    s.chars()
        .filter(|c| !matches!(*c as u32, 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069))
        .count()
}

fn ink_runs(g: &crate::pix::L8, w: &Word) -> usize {
    let (gw, gh) = (g.width() as i32, g.height() as i32);
    let x0 = w.left.max(0);
    let y0 = w.top.max(0);
    let x1 = (w.left + w.width).min(gw);
    let y1 = (w.top + w.height).min(gh);
    if x1 <= x0 || y1 <= y0 {
        return 0;
    }
    let mut runs = 0usize;
    let mut inked = false;
    for x in x0..x1 {
        let dark = (y0..y1).any(|y| g.get_pixel(x as u32, y as u32)[0] < 160);
        if dark && !inked {
            runs += 1;
        }
        inked = dark;
    }
    runs
}

fn word_flag(w: &Word, runs: usize) -> Flag {
    let chars = visible_chars(&w.text);
    Flag {
        low_confidence: w.conf < CONF_FLOOR,
        
        missing_characters: chars > 0 && runs > chars,
        unreadable_number: w.suspect,
    }
}

fn assemble(words: &[Word], o: &OcrOpts, ink: &dyn Fn(&Word) -> usize) -> (String, f32, Vec<FlaggedWord>) {
    if words.is_empty() {
        return (String::new(), 0.0, Vec::new());
    }
    
    let mut keys: Vec<(i32, i32, i32)> = words.iter().map(|w| (w.block, w.par, w.line)).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut lines: Vec<Vec<&Word>> = Vec::new();
    for k in keys {
        let mut ws: Vec<&Word> = words
            .iter()
            .filter(|w| (w.block, w.par, w.line) == k)
            .collect();
        if ws.is_empty() {
            continue;
        }
        let text: String = ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let rtl = script::is_rtl_text(&text);
        ws.sort_by_key(|w| w.left);
        if rtl {
            ws.reverse();
        }
        lines.push(ws);
    }
    
    lines.sort_by_key(|l| l.iter().map(|w| w.top).min().unwrap_or(0));

    let heights: Vec<i32> = lines
        .iter()
        .map(|l| l.iter().map(|w| w.height).max().unwrap_or(20))
        .collect();
    let mut sorted_h = heights.clone();
    sorted_h.sort_unstable();
    let median_h = sorted_h.get(sorted_h.len() / 2).copied().unwrap_or(20).max(8);

    let mut out = String::new();
    let mut flagged: Vec<FlaggedWord> = Vec::new();
    let mut line_no = 0usize;
    let mut prev_bottom: Option<i32> = None;
    let mut conf_sum = 0.0f64;
    let mut conf_n = 0usize;
    for (i, l) in lines.iter().enumerate() {
        let top = l.iter().map(|w| w.top).min().unwrap_or(0);
        let bottom = l.iter().map(|w| w.top + w.height).max().unwrap_or(0);
        if let Some(pb) = prev_bottom
            && top - pb > (median_h as f32 * 0.85) as i32 {
                out.push('\n');
            }
        let raw: String = l
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let cleaned = clean_line(&raw, o);
        if !cleaned.is_empty() {
            out.push_str(&cleaned);
            out.push('\n');
            line_no += 1;
            for (wi, w) in l.iter().enumerate() {
                let flag = word_flag(w, ink(w));
                if flag.any() {
                    flagged.push(FlaggedWord {
                        line: line_no,
                        word: wi + 1,
                        text: w.text.clone(),
                        conf: w.conf,
                        flag,
                    });
                }
            }
        }
        for w in l {
            conf_sum += w.conf as f64;
            conf_n += 1;
        }
        prev_bottom = Some(bottom);
        let _ = i;
    }
    let mean = if conf_n > 0 {
        (conf_sum / conf_n as f64) as f32
    } else {
        0.0
    };
    (out.trim_end().to_string(), mean, flagged)
}

fn detect_table(words: &[Word]) -> Option<Vec<Vec<String>>> {
    if words.len() < 9 {
        return None;
    }
    let minx = words.iter().map(|w| w.left).min()?;
    let maxx = words.iter().map(|w| w.left + w.width).max()?;
    let span = (maxx - minx).max(1) as usize;
    if span < 80 {
        return None;
    }
    let bin = 4usize;
    let n = span / bin + 1;
    let mut cov = vec![0u32; n];
    for w in words {
        let a = (w.left - minx) as usize / bin;
        let b = ((w.left + w.width - minx) as usize / bin).min(n - 1);
        for c in cov.iter_mut().take(b + 1).skip(a) {
            *c += 1;
        }
    }
    let mut gutters: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < n {
        if cov[i] == 0 {
            let s = i;
            while i < n && cov[i] == 0 {
                i += 1;
            }
            if i - s >= 7 && s > 0 && i < n {
                gutters.push((s + i) / 2);
            }
        } else {
            i += 1;
        }
    }
    if gutters.is_empty() || gutters.len() > 6 {
        return None;
    }
    
    let mut ws: Vec<&Word> = words.iter().collect();
    ws.sort_by_key(|w| w.top);
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    for w in ws {
        let center = w.top + w.height / 2;
        let mut placed = false;
        if let Some(last) = rows.last_mut() {
            let lc = last[0].top + last[0].height / 2;
            let h = last[0].height.max(w.height).max(8);
            if (center - lc).abs() < h / 2 {
                last.push(w);
                placed = true;
            }
        }
        if !placed {
            rows.push(vec![w]);
        }
    }
    if rows.len() < 3 {
        return None;
    }
    let mut grid: Vec<Vec<String>> = Vec::new();
    for r in &rows {
        let mut cells: Vec<Vec<&Word>> = vec![Vec::new(); gutters.len() + 1];
        for w in r {
            let cx = w.left + w.width / 2;
            let mut col = 0;
            for (gi, g) in gutters.iter().enumerate() {
                if (cx - minx) as usize > *g {
                    col = gi + 1;
                }
            }
            cells[col].push(w);
        }
        let mut row: Vec<String> = Vec::new();
        for mut c in cells {
            c.sort_by_key(|w| w.left);
            let t: String = c.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            row.push(t);
        }
        grid.push(row);
    }
    let filled = grid
        .iter()
        .filter(|r| r.iter().filter(|c| !c.is_empty()).count() >= 2)
        .count();
    if filled < 3 || (filled as f32) < grid.len() as f32 * 0.6 {
        return None;
    }
    
    let joined: String = grid.iter().flatten().cloned().collect::<Vec<_>>().join(" ");
    if script::is_rtl_text(&joined) {
        for r in grid.iter_mut() {
            r.reverse();
        }
    }
    Some(grid)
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

pub fn ocr_image_file(path: &str, o: &OcrOpts) -> Res<OcrOut> {
    let langs = system_langs_probed().unwrap_or_default();
    ocr_image_file_with_langs(path, o, &langs)
}

/// The same read, told which languages are installed rather than asking. The
/// percent pass has to know whether the Latin model is there before it can say
/// whether a number can be trusted, and a caller that already asked should not
/// make the program ask twice.
pub fn ocr_image_file_with_langs(path: &str, o: &OcrOpts, langs: &[String]) -> Res<OcrOut> {
    if o.engine == OcrEngine::Qari {
        return crate::qari::ocr_image_file(path, o);
    }
    if tesseract_bin().is_none() {
        return Err(missing_engine_message(&tesseract_search(), o.verbose));
    }
    let (tmp, _own) = scratch_for(o)?;
    let img = crate::imgconv::read_picture(path)?;
    crate::progress::set(0.2, crate::progress::Stage::Cleaning);
    
    let gray = to_gray(&img);
    let (g, mut map) = if o.prep {
        preprocess(&gray, o.verbose)
    } else {
        (pad(&gray, 16), PrepMap { scale: 1.0, pad: 16, exact: true })
    };
    
    let mut used = g.clone();
    let prepped = std::path::Path::new(&tmp).join("prepped.png");
    crate::imgconv::save_pix(&crate::pix::Pix::L8(g), &prepped.to_string_lossy())?;
    let tessdata = tessdata_dir(&split_langs(&o.lang), o.tessdata.as_deref(), &tmp)?;
    crate::progress::set(0.55, crate::progress::Stage::Recognizing);
    let mut words = run_tesseract(&prepped.to_string_lossy(), o, &tessdata)?;
    if words.is_empty() {
        
        let raw = pad(&to_gray(&img), 16);
        let raw_path = std::path::Path::new(&tmp).join("raw.png");
        if crate::imgconv::save_pix(&crate::pix::Pix::L8(raw.clone()), &raw_path.to_string_lossy()).is_ok() {
            words = run_tesseract(&raw_path.to_string_lossy(), o, &tessdata)?;
            used = raw;
            map = PrepMap { scale: 1.0, pad: 16, exact: true };
        }
    }
    crate::progress::set(0.9, crate::progress::Stage::Assembling);
    percents_at_the_end(&mut words);
    let reread = reread_digits(&mut words, &used, &gray, map, o, &tmp, &tessdata);
    percent_pass(&mut words, &used, &gray, map, o, &tmp, &tessdata, langs);
    let (text, conf, flagged) = assemble(&words, o, &|w| ink_runs(&used, w));
    let tables = if o.tables {
        detect_table(&words).into_iter().collect()
    } else {
        Vec::new()
    };
    let read = if text.trim().is_empty() { 0 } else { 1 };
    Ok(OcrOut {
        text,
        mean_conf: conf,
        pages: 1,
        pages_read: read,
        tables,
        flagged,
        reread,
    })
}

pub fn ocr_pdf_file(path: &str, o: &OcrOpts, first: Option<usize>, last: Option<usize>) -> Res<OcrOut> {
    if o.engine == OcrEngine::Qari {
        return crate::qari::ocr_pdf_file(path, o, first, last);
    }
    if tesseract_bin().is_none() {
        return Err(missing_engine_message(&tesseract_search(), o.verbose));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let doc = crate::pdf_raster::Doc::open(path, &bytes)?;
    let total = doc.page_count();
    let from = first.unwrap_or(1).max(1);
    let to = last.unwrap_or(total).min(total);
    let (tmp, _own) = scratch_for(o)?;
    let tessdata = tessdata_dir(&split_langs(&o.lang), o.tessdata.as_deref(), &tmp)?;
    let langs = system_langs_probed().unwrap_or_default();
    let mut out = String::new();
    let mut conf_sum = 0.0f32;
    let mut conf_n = 0usize;
    let mut tables = Vec::new();
    let mut pages_done = 0usize;
    let mut pages_read = 0usize;
    let mut flagged: Vec<FlaggedWord> = Vec::new();
    let mut reread = Reread::default();
    for p in from..=to {
        if o.verbose {
            eprintln!("  ocr page {}/{}", p, to);
        }
        let img = crate::pdf_read::page_to_image(&doc, p, o.dpi, &tmp)?;
        let di = crate::imgconv::read_picture(&img)?;
        let gray = to_gray(&di);
        let (g, mut map) = if o.prep {
            preprocess(&gray, o.verbose)
        } else {
            (pad(&gray, 16), PrepMap { scale: 1.0, pad: 16, exact: true })
        };
        let mut used = g.clone();
        let prepped = std::path::Path::new(&tmp).join(format!("prepped-{:03}.png", p));
        crate::imgconv::save_pix(&crate::pix::Pix::L8(g), &prepped.to_string_lossy())?;
        crate::progress::set(
            0.05 + 0.9 * (p - from) as f32 / (to - from + 1).max(1) as f32,
            crate::progress::Stage::Page { n: p, of: to },
        );
        let mut words = run_tesseract(&prepped.to_string_lossy(), o, &tessdata)?;
        if words.is_empty() {
            let raw = pad(&to_gray(&di), 16);
            let raw_path = std::path::Path::new(&tmp).join(format!("raw-{:03}.png", p));
            if crate::imgconv::save_pix(&crate::pix::Pix::L8(raw.clone()), &raw_path.to_string_lossy()).is_ok() {
                words = run_tesseract(&raw_path.to_string_lossy(), o, &tessdata)?;
                used = raw;
                map = PrepMap { scale: 1.0, pad: 16, exact: true };
            }
        }
        percents_at_the_end(&mut words);
        let page_reread = reread_digits(&mut words, &used, &gray, map, o, &tmp, &tessdata);
        percent_pass(&mut words, &used, &gray, map, o, &tmp, &tessdata, &langs);
        reread.tried += page_reread.tried;
        reread.accepted += page_reread.accepted;
        reread.capped |= page_reread.capped;
        let (text, conf, page_flags) = assemble(&words, o, &|w| ink_runs(&used, w));
        let line_base = out.lines().count();
        for mut f in page_flags {
            
            f.line += line_base;
            flagged.push(f);
        }
        if !text.trim().is_empty() {
            out.push_str(&text);
            out.push_str("\n\n");
            pages_read += 1;
            // The confidence is the confidence of what was read, so a page that
            // read nothing is not averaged in as a page read at zero.
            conf_sum += conf;
            conf_n += 1;
        }
        pages_done += 1;
        if o.tables
            && let Some(t) = detect_table(&words) {
                tables.push(t);
            }
    }
    Ok(OcrOut {
        text: out.trim_end().to_string(),
        mean_conf: if conf_n > 0 { conf_sum / conf_n as f32 } else { 0.0 },
        pages: pages_done,
        pages_read,
        tables,
        flagged,
        reread,
    })
}

fn split_langs(s: &str) -> Vec<String> {
    s.split('+')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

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

#[cfg(test)]
mod override_dir_tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sigha-tessdata-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a scratch directory");
        d
    }

    /// The folder a caller names is checked before the engine is started, and
    /// the sentence names the folder, because that is what the person who set
    /// `--tessdata` can change.
    #[test]
    fn a_folder_that_is_not_there_is_not_used_as_tessdata() {
        let root = scratch("absent");
        let asked = root.join("not-here").to_string_lossy().to_string();
        let tmp = root.to_string_lossy().to_string();
        let said = tessdata_dir(&["ara".to_string()], Some(&asked), &tmp)
            .expect_err("a folder that is not there cannot serve the language");
        assert!(
            said.contains("not-here") && said.contains("is not a folder"),
            "the sentence names the folder that was given and says what is wrong with it: {said}"
        );
    }

    /// A folder that is there and does not hold the language is the other half
    /// of the same check: the model is named, so the person knows what to put
    /// in it.
    #[test]
    fn a_folder_without_the_model_says_which_model() {
        let root = scratch("empty");
        let asked = root.to_string_lossy().to_string();
        let said = tessdata_dir(&["ara".to_string()], Some(&asked), &asked)
            .expect_err("a folder with no ara in it cannot serve Arabic");
        assert!(
            said.contains("ara.traineddata"),
            "the sentence names the model that is not there: {said}"
        );
        assert!(
            said.contains("empty"),
            "and the folder it looked in: {said}"
        );
    }

    #[test]
    fn a_folder_that_holds_the_model_is_the_folder_used() {
        let root = scratch("present");
        std::fs::write(root.join("ara.traineddata"), b"a stand-in, not a model")
            .expect("a stand-in model");
        let asked = root.to_string_lossy().to_string();
        let got = tessdata_dir(&["ara".to_string()], Some(&asked), &asked);
        assert!(
            got.is_ok(),
            "a folder that holds ara is the folder to use: {got:?}"
        );
    }
}
