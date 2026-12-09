use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::font_parse::Font;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Arabic,
    Latin,
    /// The face a terminal grid draws with: fixed advance, and the line-drawing
    /// and block characters a shell and a curses program use. It is chosen by
    /// measurement, not by name alone: see mono_advance below.
    Mono,
}

impl Slot {
    
    fn rel(self) -> &'static str {
        match self {
            Slot::Arabic => "fonts/NotoNaskhArabic-Regular.ttf",
            Slot::Latin => "fonts/LiberationSans-Regular.ttf",
            Slot::Mono => "fonts/DejaVuSansMono-Regular.ttf",
        }
    }

    fn rel_bold(self) -> &'static str {
        match self {
            Slot::Arabic => "fonts/NotoNaskhArabic-Bold.ttf",
            Slot::Latin => "fonts/LiberationSans-Bold.ttf",
            Slot::Mono => "fonts/DejaVuSansMono-Bold.ttf",
        }
    }

    fn probe(self) -> &'static str {
        match self {
            Slot::Arabic => "ابتثجحخدذرزسشصضطظعغفقكلمنهوي٠١٢٣٤٥٦٧٨٩",
            Slot::Latin => "AaBbGgQqWw0123456789",
            // Letters and digits of different widths in a proportional face, plus
            // the line-drawing and block characters a terminal cannot do without.
            Slot::Mono => "iMl1W0┌─│┐█▀▄",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Slot::Arabic => "Arabic",
            Slot::Latin => "Latin",
            Slot::Mono => "Mono",
        }
    }

    fn families(self) -> &'static [&'static str] {
        match self {
            Slot::Arabic => &[
                "Noto Naskh Arabic",
                "Noto Sans Arabic",
                "Amiri",
                "Scheherazade",
                "DejaVu Sans",
                "Noto Sans",
                "FreeSans",
                "Geeza Pro",
                "Traditional Arabic",
                "Segoe UI",
                "Arial",
            ],
            Slot::Latin => &[
                "Liberation Sans",
                "DejaVu Sans",
                "Noto Sans",
                "FreeSans",
                "Arial",
                "Helvetica",
                "Segoe UI",
                "Roboto",
                "Carlito",
                "Open Sans",
            ],
            // Ordered by what was measured: the first three hold every
            // line-drawing and block character and one advance for every glyph,
            // the rest are candidates the probe below can reject.
            Slot::Mono => &[
                "DejaVu Sans Mono",
                "Liberation Mono",
                "Noto Sans Mono",
                "Ubuntu Mono",
                "FreeMono",
                "Cousine",
                "Consolas",
                "Menlo",
                "Monaco",
                "Courier New",
            ],
        }
    }
}

pub struct Face {
    pub bytes: Vec<u8>,
    
    pub origin: String,
    pub from_system: bool,
    
    pub bold_missing: bool,
    
    pub weight: u16,
    pub italic: bool,
}

struct Candidate {
    path: PathBuf,
    family: String,
    weight: u16,
    italic: bool,
    arabic: bool,
    latin: bool,
    mono: bool,
}

pub fn face(slot: Slot) -> Result<Face, String> {
    face_styled(slot, false)
}

/// Where a face would come from, without reading it. This is the search
/// `face_styled` runs, so a caller that only needs to know whether the writer
/// can draw a slot asks this and gets the writer's own answer, in the writer's
/// own order, instead of a second copy of the order that agrees by accident.
pub struct Found {
    pub path: PathBuf,
    pub from_system: bool,
    pub bold_missing: bool,
    pub weight: u16,
    pub italic: bool,
}

pub fn find_styled(slot: Slot, bold: bool) -> Result<Found, String> {
    let rel = if bold { slot.rel_bold() } else { slot.rel() };
    if let Some(path) = crate::util::asset(rel) {
        return Ok(Found {
            path: PathBuf::from(path),
            from_system: false,
            bold_missing: false,
            weight: 400,
            italic: false,
        });
    }
    if bold {
        
        if let Some(path) = crate::util::asset(slot.rel()) {
            return Ok(Found {
                path: PathBuf::from(path),
                from_system: false,
                bold_missing: true,
                weight: 400,
                italic: false,
            });
        }
    }
    let faces = system_faces();
    let wanted = if bold { 700 } else { 400 };
    let fits = |c: &Candidate| match slot {
        Slot::Arabic => c.arabic,
        Slot::Latin => c.latin,
        Slot::Mono => c.mono,
    };
    let mut pool: Vec<&Candidate> = faces.iter().filter(|c| fits(c)).collect();
    if pool.is_empty() {
        return Err(no_face_message(slot));
    }
    
    let mut bold_missing = false;
    if bold {
        let bold_pool: Vec<&Candidate> = pool.iter().copied().filter(|c| c.weight >= 600).collect();
        if bold_pool.is_empty() {
            bold_missing = true;
        } else {
            pool = bold_pool;
        }
    }
    pool.sort_by(|a, b| rank(slot, a, wanted).cmp(&rank(slot, b, wanted)));
    let chosen = pool[0];
    Ok(Found {
        path: chosen.path.clone(),
        from_system: true,
        bold_missing,
        weight: chosen.weight,
        italic: chosen.italic,
    })
}

pub fn face_styled(slot: Slot, bold: bool) -> Result<Face, String> {
    let found = find_styled(slot, bold)?;
    let origin = found.path.display().to_string();
    let bytes = std::fs::read(&found.path).map_err(|e| format!("{origin}: {e}"))?;
    say(slot, bold, &origin, found.from_system, found.bold_missing, found.weight, found.italic);
    Ok(Face {
        bytes,
        origin,
        from_system: found.from_system,
        bold_missing: found.bold_missing,
        weight: found.weight,
        italic: found.italic,
    })
}

fn rank(slot: Slot, c: &Candidate, wanted: u16) -> (usize, u16, u8, String) {
    let family_rank = slot
        .families()
        .iter()
        .position(|f| c.family.eq_ignore_ascii_case(f))
        .unwrap_or(usize::MAX);
    let weight_gap = c.weight.abs_diff(wanted);
    (family_rank, weight_gap, c.italic as u8, c.path.display().to_string())
}

fn say(
    slot: Slot,
    bold: bool,
    origin: &str,
    from_system: bool,
    bold_missing: bool,
    weight: u16,
    italic: bool,
) {
    
    static SAID: std::sync::Mutex<Vec<(Slot, bool)>> = std::sync::Mutex::new(Vec::new());
    {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if said.contains(&(slot, bold)) {
            return;
        }
        said.push((slot, bold));
    }
    let asked = if bold { " bold" } else { "" };
    let place = if from_system { "from the system" } else { "from the tree" };
    let mut line = format!(
        "sigha: {}{asked} face = {origin} ({place}; weight {weight}{})",
        slot.label(),
        if italic { ", italic" } else { "" }
    );
    if bold_missing {
        line.push_str("; no bold face on this machine can draw it, so this regular face stands in");
    }
    if !bold && !bold_missing && (weight != 400 || italic) {
        line.push_str("; this machine has no regular upright face for this slot, so this one stands in");
    }
    eprintln!("{line}");
}

fn no_face_message(slot: Slot) -> String {
    let dirs: Vec<String> = font_dirs().iter().map(|d| d.display().to_string()).collect();
    format!(
        "no {} face: the tree ships no fonts, and none of the system font directories has one \
         that can draw this slot. Looked in: {}. Put a .ttf in assets/fonts beside the binary, \
         or set FILECONV_ASSETS to a folder holding fonts/{}.",
        slot.label(),
        if dirs.is_empty() { "(no directory could be resolved)".to_string() } else { dirs.join(", ") },
        slot.rel().trim_start_matches("fonts/")
    )
}

fn font_dirs() -> Vec<PathBuf> {
    if let Ok(v) = std::env::var("FILECONV_FONT_DIRS") {
        eprintln!(
            "sigha: FILECONV_FONT_DIRS is set to {v:?}: the system font directories are overridden"
        );
        return dirs_from_override(&v);
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let push = |dirs: &mut Vec<PathBuf>, p: PathBuf| {
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    #[cfg(target_os = "windows")]
    {
        if let Some(w) = std::env::var_os("WINDIR") {
            push(&mut dirs, PathBuf::from(w).join("Fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            push(&mut dirs, PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(h) = &home {
            push(&mut dirs, h.join("Library").join("Fonts"));
        }
        push(&mut dirs, PathBuf::from("/Library/Fonts"));
        push(&mut dirs, PathBuf::from("/System/Library/Fonts"));
        push(&mut dirs, PathBuf::from("/System/Library/Fonts/Supplemental"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
            push(&mut dirs, PathBuf::from(x).join("fonts"));
        }
        if let Some(h) = &home {
            push(&mut dirs, h.join(".local").join("share").join("fonts"));
            push(&mut dirs, h.join(".fonts"));
        }
        push(&mut dirs, PathBuf::from("/usr/share/fonts"));
        push(&mut dirs, PathBuf::from("/usr/local/share/fonts"));
        push(&mut dirs, PathBuf::from("/usr/share/X11/fonts"));
    }
    dirs
}

/// FILECONV_FONT_DIRS replaces the system font directories outright: the value
/// is a list in the platform's separator, and an empty value means none at all.
fn dirs_from_override(v: &str) -> Vec<PathBuf> {
    std::env::split_paths(v).filter(|p| !p.as_os_str().is_empty()).collect()
}

#[cfg(test)]
mod mono_tests {
    use super::*;

    /// The terminal's face is chosen by measurement. On a machine with no such
    /// face the terminal refuses and says why, so a miss here is not a failure
    /// of the code, but a face that is found and cannot draw a grid is.
    #[test]
    fn the_mono_slot_finds_a_face_that_can_hold_a_grid() {
        let Ok(f) = face(Slot::Mono) else { return };
        let font = Font::parse(&f.bytes).expect("the chosen face parses");
        assert!(
            font.glyph_index(0x2500).is_some(),
            "{} has no line drawing, so a grid drawn with it would be half empty",
            f.origin
        );
        assert!(
            font.glyph_index(0x2588).is_some(),
            "{} has no block elements",
            f.origin
        );
        assert!(mono_advance(&font), "{} does not have one advance", f.origin);
    }
}

#[cfg(test)]
mod font_dirs_tests {
    use super::dirs_from_override;
    use std::path::PathBuf;

    #[test]
    fn an_empty_override_leaves_no_directories() {
        assert!(dirs_from_override("").is_empty());
    }

    #[test]
    fn an_override_is_read_as_a_platform_list() {
        let got = dirs_from_override(&std::env::join_paths(["/a", "/b"]).unwrap().to_string_lossy());
        assert_eq!(got, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}

fn system_faces() -> &'static Vec<Candidate> {
    static FACES: OnceLock<Vec<Candidate>> = OnceLock::new();
    FACES.get_or_init(|| {
        let mut out: Vec<Candidate> = Vec::new();
        let mut budget = Budget::default();
        for dir in font_dirs() {
            walk(&dir, 0, &mut out, &mut budget);
            if out.iter().any(|c| c.arabic && c.weight == 400 && !c.italic)
                && out.iter().any(|c| c.latin && c.weight == 400 && !c.italic)
                && out.iter().any(|c| c.mono && c.weight == 400 && !c.italic)
            {
                break;
            }
        }
        out
    })
}

#[derive(Default)]
struct Budget {
    files: u32,
    bytes: u64,
}

const MAX_FILES: u32 = 4000;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

impl Budget {
    fn spent(&self) -> bool {
        self.files >= MAX_FILES || self.bytes >= MAX_TOTAL_BYTES
    }
}

const MAX_DEPTH: u8 = 4;

const MAX_BYTES: u64 = 24 * 1024 * 1024;

fn walk(dir: &Path, depth: u8, out: &mut Vec<Candidate>, budget: &mut Budget) {
    if depth > MAX_DEPTH || budget.spent() {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, depth + 1, out, budget);
            continue;
        }
        if !is_face_file(&path) {
            continue;
        }
        let Ok(meta) = path.metadata() else { continue };
        
        if !meta.is_file() {
            continue;
        }
        if meta.len() > MAX_BYTES {
            continue;
        }
        budget.files += 1;
        budget.bytes += meta.len();
        if budget.spent() {
            return;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(font) = Font::parse(&bytes) else { continue };
        if font.is_cff() {
            continue;
        }
        let arabic = Slot::Arabic.probe().chars().all(|c| font.glyph_index(c as u32).is_some())
            && gsub_has_arab(&font);
        let latin = Slot::Latin.probe().chars().all(|c| font.glyph_index(c as u32).is_some());
        // A monospaced face is not a family name: it is one advance for every
        // glyph, and the characters a grid is drawn with present.
        let mono = Slot::Mono.probe().chars().all(|c| font.glyph_index(c as u32).is_some())
            && mono_advance(&font);
        if !arabic && !latin && !mono {
            continue;
        }
        let (weight, italic) = style_of(&font);
        let family = family_name(&font).unwrap_or_else(|| {
            path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        });
        out.push(Candidate { path, family, weight, italic, arabic, latin, mono });
    }
}

/// One advance for every glyph, checked on letters and digits that differ in
/// width in a proportional face. This is the measurement that makes a face a
/// terminal face; a family name alone does not.
fn mono_advance(font: &Font) -> bool {
    let mut want: Option<u16> = None;
    for c in "iMl1W0m".chars() {
        let Some(g) = font.glyph_index(c as u32) else { return false };
        let Some(a) = font.glyph_hor_advance(g) else { return false };
        match want {
            None => want = Some(a),
            Some(w) if w == a => {}
            _ => return false,
        }
    }
    want.is_some()
}

fn gsub_has_arab(font: &Font) -> bool {
    gsub_has_script(font, b"arab")
}

fn gsub_has_script(font: &Font, tag: &[u8; 4]) -> bool {
    let Some(t) = font.table(b"GSUB") else { return false };
    let Some(off) = t.get(4..6) else { return false };
    let list = u16::from_be_bytes([off[0], off[1]]) as usize;
    let Some(count) = t.get(list..list + 2) else { return false };
    let count = u16::from_be_bytes([count[0], count[1]]) as usize;
    for i in 0..count {
        let rec = list + 2 + i * 6;
        let Some(record) = t.get(rec..rec + 4) else { return false };
        if record == tag {
            return true;
        }
    }
    false
}

fn is_face_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("ttf") | Some("otf")
    )
}

fn style_of(font: &Font) -> (u16, bool) {
    let weight = font
        .table(b"OS/2")
        .and_then(|t| t.get(4..6))
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .unwrap_or(400);
    let mut italic = font
        .table(b"OS/2")
        .and_then(|t| t.get(62..64))
        .map(|b| u16::from_be_bytes([b[0], b[1]]) & 0x0001 != 0)
        .unwrap_or(false);
    if !italic {
        italic = font
            .table(b"head")
            .and_then(|t| t.get(44..46))
            .map(|b| u16::from_be_bytes([b[0], b[1]]) & 0x0002 != 0)
            .unwrap_or(false);
    }
    (weight, italic)
}

fn family_name(font: &Font) -> Option<String> {
    let t = font.table(b"name")?;
    let count = u16::from_be_bytes([*t.get(2)?, *t.get(3)?]) as usize;
    let storage = u16::from_be_bytes([*t.get(4)?, *t.get(5)?]) as usize;
    let mut best: Option<(u8, String)> = None;
    for i in 0..count {
        let rec = 6 + i * 12;
        let platform = u16::from_be_bytes([*t.get(rec)?, *t.get(rec + 1)?]);
        let name_id = u16::from_be_bytes([*t.get(rec + 6)?, *t.get(rec + 7)?]);
        let len = u16::from_be_bytes([*t.get(rec + 8)?, *t.get(rec + 9)?]) as usize;
        let off = u16::from_be_bytes([*t.get(rec + 10)?, *t.get(rec + 11)?]) as usize;
        if name_id != 1 {
            continue;
        }
        let start = storage + off;
        let bytes = t.get(start..start + len)?;
        let (pref, text) = match platform {
            3 => (0u8, utf16be(bytes)),
            1 => (1u8, bytes.iter().map(|b| *b as char).collect::<String>()),
            _ => continue,
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if best.as_ref().map(|(p, _)| pref < *p).unwrap_or(true) {
            best = Some((pref, text));
        }
    }
    best.map(|(_, s)| s).or_else(|| font.postscript_name())
}

fn utf16be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six faces the program ships in assets/fonts.
    ///
    /// The machine that runs the tests and the machine that installs a package are
    /// the two places this program has no system face to fall back on, so the files
    /// in the tree are what has to answer. A name below that is missing, that does
    /// not parse, or that reports a different family than its file name claims is a
    /// face the program would look for and not find.
    #[test]
    fn every_shipped_face_parses_and_reports_the_family_its_name_claims() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        let cases: [(&str, &str, bool); 6] = [
            ("NotoNaskhArabic-Regular.ttf", "Noto Naskh Arabic", false),
            ("NotoNaskhArabic-Bold.ttf", "Noto Naskh Arabic", true),
            ("LiberationSans-Regular.ttf", "Liberation Sans", false),
            ("LiberationSans-Bold.ttf", "Liberation Sans", true),
            ("DejaVuSansMono-Regular.ttf", "DejaVu Sans Mono", false),
            ("DejaVuSansMono-Bold.ttf", "DejaVu Sans Mono", true),
        ];
        for (name, family, bold) in cases {
            let path = dir.join(name);
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|e| panic!("{} is not in the tree: {e}", path.display()));
            let font = Font::parse(&bytes).unwrap_or_else(|e| panic!("{name} does not parse: {e:?}"));
            let got = family_name(&font).unwrap_or_else(|| panic!("{name} carries no family name"));
            assert_eq!(got, family, "{name} reports the family {got}");
            let (weight, italic) = style_of(&font);
            assert!(!italic, "{name} is not an italic file");
            if bold {
                assert!(weight >= 600, "{name} is the bold file, weight {weight}");
            } else {
                assert!(weight <= 500, "{name} is the regular file, weight {weight}");
            }
        }
    }
}
