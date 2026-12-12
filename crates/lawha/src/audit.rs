// The interface sources, walked as sources. Every sentence the window or the
// command line can put in front of a person has to come from the table in
// strings.rs, or be named here with the reason it does not. A sentence written
// where a widget is built, or where a label is handed over, is invisible to the
// surface check, because that check walks the table and these are not in it.
//
// Three ways a literal is allowed to be a sentence of its own:
//   a sink, meaning it is written to a stream for whoever runs the program;
//   a failure, meaning it becomes an error value that travels up the stack;
//   a name in NOT_TEXT, with the reason written next to it.
//
// And one place the walk does not look at all: an item behind #[cfg(test)] is
// not compiled into the product, so nothing inside it can be shown to a person.
// The skip is structural, from the attribute to the brace that closes its item,
// so a sentence written in the product is still counted wherever it sits.
//
// What this does not prove: a sentence turned into an error value and then
// drawn. That is why the reasons the window draws are enums, `PathErr` in
// browser.rs and `Fail` in demo.rs, and the drawing site reads the table.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Call forms that carry console text. The second column is the reason.
pub const SINKS: &[(&str, &str)] = &[
    ("eprintln!(", "a line on the error stream, for whoever is running the program"),
    ("println!(", "a line on the output stream, for whoever is running the program"),
    ("print!(", "a line on the output stream, for whoever is running the program"),
    ("eprint!(", "a line on the error stream, for whoever is running the program"),
    ("trace::log(", "the trace file, written only when tracing is asked for"),
    ("leaving(", "the reason the window loop is leaving, printed on the error stream at exit"),
    ("panic!(", "read only when the program is broken"),
    ("expect(", "read only when the program is broken"),
    ("debug_assert!(", "read only when a build invariant breaks"),
    ("debug_assert_eq!(", "read only when a build invariant breaks"),
    ("debug_assert_ne!(", "read only when a build invariant breaks"),
    ("assert!(", "read only when a build invariant breaks"),
    ("assert_eq!(", "read only when a build invariant breaks"),
    ("assert_ne!(", "read only when a build invariant breaks"),
    ("write!(", "formatted into a string that one of the sinks above prints"),
    ("writeln!(", "formatted into a string that one of the sinks above prints"),
];

/// Macros whose arguments carry no text the window can show. Every macro the
/// sources call has to be on one of the three lists: a macro nobody decided
/// about is a hole, because the walk cannot tell whether its text is read or
/// missed, and it never will.
///
/// The columns are the macro, the file the decision is taken for, and the
/// reason. A star in the file column says the reason is about the macro
/// itself and holds wherever it is called: a list built by `vec!` is a list
/// of values in any file. A named file says the decision was taken for that
/// call site and no other, so a second use of the same macro in a file
/// nobody decided about stops the build and asks for a decision. The reason
/// for the distinction: a star covers a claim about the macro's arguments in
/// general, and a claim about one call site cannot be spent on the next.
pub const NO_TEXT: &[(&str, &str, &str)] = &[
    ("vec!", "*", "builds a list: its arguments are values, not text"),
    (
        "law!",
        "*",
        "a declaration of a decision about the code: it sits where the code is and carries no text the window can show",
    ),
    ("msg!", "*", "an objective c message send: a selector and its parameters"),
    ("matches!", "*", "a test on a pattern: a value and a pattern"),
    ("cfg!", "*", "a compile time switch, read by the compiler and not by a reader"),
    ("addr_of!", "*", "the address of a place in memory"),
    (
        "concat!",
        "src/wui/cad.rs",
        "a fixture path is built at compile time: it names a file the window reads, not text it shows",
    ),
    (
        "env!",
        "src/wui/cad.rs",
        "the manifest directory joins that fixture path: a path, not text the window shows",
    ),
    (
        "concat!",
        "src/wui/draw_export.rs",
        "a fixture path is built at compile time: it names a file the exporter reads, not text it shows",
    ),
    (
        "env!",
        "src/wui/draw_export.rs",
        "the manifest directory joins that fixture path: a path, not text the window shows",
    ),
];

/// Macros whose text is the window's own words. The walk reads their literals
/// as text a reader can see, so a sentence written in one has to be in the
/// table: a missing one fails the audit instead of passing quietly.
pub const SCANNED: &[(&str, &str, &str)] = &[
    (
        "format!",
        "*",
        "a string built in the window's own code, drawn wherever it is handed to a widget",
    ),
];

/// Calls that turn text into an error value. A reason travels up and is printed
/// by whoever could not go on; the window draws reasons from the table.
pub const FAILURES: &[(&str, &str)] = &[
    ("Err(", "the text of an error value, printed by whoever could not go on"),
    ("map_err", "the text of an error value, printed by whoever could not go on"),
    ("ok_or_else", "the text of an error value, printed by whoever could not go on"),
    ("X11Error::Protocol(", "the text of an error value, printed by whoever could not go on"),
    ("Preview::Error(", "the detail kept beside a reason the table draws"),
];

/// Files that still hold interface text outside the table. Each is a defect
/// with a reason, and the check fails when one stops holding any, so a fixed
/// file cannot stay on this list.
pub const HOLES: &[(&str, &str)] = &[];

pub const PDF_BYTES: &str = "pdf syntax: bytes of a file the demo scene builds, not words the window shows";
pub const SAMPLE: &str = "sample content: the document the demo previews, not the window's own words";
pub const NAMED: &str = "a file name the window shows: what it says is the file's own name, not a sentence from the table";
pub const SPECIMEN: &str = "a specimen sheet in the demo build: it labels the sample being measured, not the interface";
pub const TRACE: &str = "a trace line, printed on the error stream when tracing is asked for";
pub const CONSOLE: &str = "a line written to a stream or a dump file for whoever runs the program";
pub const COLUMNS: &str = "columns of a file this build writes, with no words of its own";
pub const JOINED: &str = "table values joined by a separator, with no words of its own";
pub const FALLBACK: &str = "the word used when a library hands back no error text of its own";
pub const SHELL_INPUT: &str = "a shell command a test or an instrument types at the child, not text the window shows";
pub const BACKEND_DETAIL: &str = "the detail of a backend that did not start, printed by whoever could not go on";

/// A note written into the file this build exports: it is read in that file,
/// beside the drawing it describes, and the window never shows it. The
/// sentences are the loss table a person opens next to their exported page.
pub const EXPORT_NOTE: &str = "a note written into the exported file, read beside the drawing and not in the window";

/// A limit site's declaration carries the reason the site's class is what it is.
/// The reason is read in the source by whoever asks why the code may do this, and
/// no path in the window or the command line ever shows it to a person.
pub const LAW_NOTE: &str = "the reason written beside a limit site's declaration: read in the source, never shown in the window";

/// Sentences that are not interface text, each with the reason it is not.
pub const NOT_TEXT: &[(&str, &str)] = &[
    // A limit declaration's reason, moved here from `gates/laws/limits-classes.txt`
    // when the class went to the site. It is a note to a reader of the code.
    (
        "a layout threshold in the window, not a limit on what the tool accepts",
        LAW_NOTE,
    ),
    (
        "no test of `lawha` reaches rebuild (proved by moving the limit)",
        LAW_NOTE,
    ),
    (
        "no test of `lawha` reaches hit_cap (proved by moving the limit)",
        LAW_NOTE,
    ),
    ("no raw display/window handle", BACKEND_DETAIL),
    ("no SIGHA_BACKEND set and no display, so the CPU raster path draws", BACKEND_DETAIL),
    // A test's ignore reason: a developer reads it in `cargo test -- --ignored`
    // and nothing in the window or the command line ever shows it.
    ("<< /Filter /Standard /V 2 /R 3 /Length 128 /P -4 /O <{zeros}> /U <{zeros}> >>", PDF_BYTES),
    ("trailer\n<< /Size {} /Root 1 0 R", PDF_BYTES),
    (" /Encrypt {encrypt_object} 0 R", PDF_BYTES),
    (" /Filter /FlateDecode", PDF_BYTES),
    ("<< /Length {}{} >>\nstream\n", PDF_BYTES),
    ("<< /Type /Catalog /Pages 2 0 R >>", PDF_BYTES),
    ("<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>", PDF_BYTES),
    ("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>", PDF_BYTES),
    ("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 6 0 R >>", PDF_BYTES),
    ("# الفاتورة رقم ٤٥٨\n\nتقرير السنة المالية ٢٠٢٦، الدفعة الأولى.\n\n- البند الأول\n- البند الثاني\n- PDF 2026 — البند المختلط\n", SAMPLE),
    ("ملاحظات الاجتماع\nالبند الأول\nالبند الثاني\n", SAMPLE),
    ("<html dir=\"rtl\"><body><h1>مقال قصير</h1><p>فقرة أولى بالعربية.</p></body></html>", SAMPLE),
    ("الاسم,المبلغ\nأحمد,٢٧\nسارة,٣١\n", SAMPLE),
    ("{len}\t{name}\n", COLUMNS),
    ("تقرير الربع الرابع\n", SAMPLE),
    ("تقرير السنة المالية ٢٠٢٦ — الفاتورة رقم ٤٥٨، الدفعة الأولى", SAMPLE),
    ("التعرف: بدون", SPECIMEN),
    ("التعرّف: بدون", SPECIMEN),
    ("hand doc", SPECIMEN),
    ("conv word", SPECIMEN),
    ("hand pdf", SPECIMEN),
    ("conv pdf", SPECIMEN),
    ("format families", SPECIMEN),
    ("16 px, the row size, in the family hue", SPECIMEN),
    ("16 px, monochrome", SPECIMEN),
    ("48 px, the no-preview glyph, monochrome", SPECIMEN),
    ("app mark", SPECIMEN),
    ("width {w:.1}\n", CONSOLE),
    ("{name} \u{b7} {size}", JOINED),
    ("{qualified} ({n})", NAMED),
    ("{cur} {word}", JOINED),
    ("الفاتورة 2026.pdf", SAMPLE),
    // The demo's edit scene types this into the document it opens, so the words
    // on screen are the file's, not the window's.
    ("Q4 numbers ", SAMPLE),
    ("unknown error", FALLBACK),
    ("echo hello from the terminal", SHELL_INPUT),
    ("# term grid {rows}x{cols}\n", CONSOLE),
    ("# needs-joining rows {needs_joining:?}\n", CONSOLE),
    ("asked for {v}", TRACE),
    ("no SIGHA_BACKEND set, so our Vulkan backend was tried first and ran", TRACE),
    ("no SIGHA_BACKEND set and Vulkan did not start ({vk_err}), so our CPU backend runs", TRACE),
    ("the display's own scale", TRACE),
    ("no source, 1.0", TRACE),
    ("a substituted face", EXPORT_NOTE),
    ("placed with {label} substituted for the font the style names, which the file does not carry", EXPORT_NOTE),
    ("line weights: {stated} of {drawn} drawn entities state a weight; {unknown} do not and are drawn at the {floor:.2} pt floor, half a pixel of a {RASTER_PX:.0} px raster at {page_w_pt:.0} pt across\n", EXPORT_NOTE),
    ("line weights: the drawing does not state its unit, so a stated weight cannot be turned into points - every line is drawn at the {floor:.2} pt floor\n", EXPORT_NOTE),
    ("{scale:.4} pt per unit at {page_w_pt:.0} pt across", EXPORT_NOTE),
    ("line weights: every stated weight is below the floor at this size - the narrowest is {mm:.2} mm, which is {px:.3} pt ({scale_txt}), and the floor is {floor:.2} pt, so this page draws every line at the floor and the file's weights are not visible in it\n", EXPORT_NOTE),
    ("line weights: {below} of {stated} stated weights are below the floor at this size - the narrowest is {mm:.2} mm, which is {px:.3} pt ({scale_txt}), against a floor of {floor:.2} pt, so the floor decides those\n", EXPORT_NOTE),
    ("line weights: the widest stated weight is {wmm:.2} mm, which is {wpx:.3} pt ({scale_txt}), and the floor is {floor:.2} pt\n", EXPORT_NOTE),
    ("hatch fill", EXPORT_NOTE),
    ("export losses, one column per format:\n", EXPORT_NOTE),
    ("  {name:<18} {pdf:<34} {png}\n", EXPORT_NOTE),
    ("PDF ({page_w_pt:.0} pt)", EXPORT_NOTE),
    ("PNG ({px_w:.0} px)", EXPORT_NOTE),
    ("selectable text", EXPORT_NOTE),
    ("no: 0 text operators, glyphs are paths", EXPORT_NOTE),
    ("no: a raster has no text", EXPORT_NOTE),
    ("stroke widths", EXPORT_NOTE),
    ("see the weight row above; floor {:.4} pt", EXPORT_NOTE),
    ("floor {:.4} px", EXPORT_NOTE),
    ("width range", EXPORT_NOTE),
    ("dash pieces", EXPORT_NOTE),
    ("carried: under the piece budget", EXPORT_NOTE),
    ("layer separation", EXPORT_NOTE),
    ("lost: a stroke carries rgb and width", EXPORT_NOTE),
    ("lost: the same", EXPORT_NOTE),
    ("carried: one rgb per stroke", EXPORT_NOTE),
    ("line types", EXPORT_NOTE),
    ("carried: see the linetype row above", EXPORT_NOTE),
    ("text face", EXPORT_NOTE),
    ("substituted: {text_records} records", EXPORT_NOTE),
    ("not drawn: {fills} hatch fill(s)", EXPORT_NOTE),
    ("{}, {page_w_pt:.0} x {page_h_pt:.2} pt", EXPORT_NOTE),
    ("{}, {px_w:.0} x {png_h:.0} px", EXPORT_NOTE),
    ("{} distinct, {:.4} to {:.4} {unit}", EXPORT_NOTE),
    ("linetypes: {} defined, {named_by_layer} named by a layer and {named_by_entity} by an entity, {dashed} drawn record(s) dashed\n", EXPORT_NOTE),
    ("so each dash is shorter than the line is thick and the pattern is applied but not visible at this scale", EXPORT_NOTE),
    ("so the pattern is visible at this scale", EXPORT_NOTE),
    ("linetypes: the shortest dash on this page is {d:.4} pt against a stroke width of {width_of_shortest:.4} pt at {page_w_pt:.0} pt across, {verdict}\n", EXPORT_NOTE),
    ("linetypes: a person who opens this drawing and does not see dashes has no way to tell it from a drawing whose entities name no linetype, and this row is the only thing that does\n", EXPORT_NOTE),
    ("so the pattern is drawn and not visible; it reaches the stroke's width at {visible_at:.1} px per unit, about {:.1}x the fit zoom", EXPORT_NOTE),
    ("so the pattern is visible at fit in that pane", EXPORT_NOTE),
    ("linetypes on screen: at fit in a {pane_w:.0} px pane the shortest dash is {dash_px:.4} px against a {floor_px:.0} px stroke, {on_screen}\n", EXPORT_NOTE),
];

fn tables() -> Vec<PathBuf> {
    vec![
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/strings.rs"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/outcome.rs"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/outcome_golden.rs"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/i18n_tests.rs"),
    ]
}

/// The window sources and the command line, found by walking the directory, so
/// a new file is in the walk the moment it exists.
/// Files that sit in this crate but are not the window's words: the renderers
/// and the drawing exporter. They were outside the walk when they lived in the
/// engine crate, and the walk's subject has not changed, so they stay outside
/// it. Their notes (a line weight that fell to the floor, a face substituted
/// for one the file does not carry) do reach a person, and registering them in
/// the tables is work this walk will ask for the day it is pointed at them.
const NOT_THE_WINDOW: &[&str] = &[
    "draw_expand.rs",
    "gfx_backend.rs",
    "gfx_cpu.rs",
    "gfx_vk.rs",
    "clip_tests.rs",
    "term_sel_tests.rs",
    "route_tests.rs",
];

fn walked() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    let dir = root.join("src");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("the window sources are beside this file")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".rs"))
        .collect();
    names.sort();
    for n in names {
        let p = dir.join(&n);
        if tables().contains(&p) || n == "audit.rs" || NOT_THE_WINDOW.contains(&n.as_str()) {
            // the tables are the register itself, this file is the walk, and the
            // rest are below the window rather than in it
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&p) {
            out.push((n, text));
        }
    }
    let cli = root.join("../../src/cli.rs");
    out.push((
        "cli.rs".to_string(),
        std::fs::read_to_string(cli).expect("the command line source is there"),
    ));
    // The command stream left the window crate for sigha-raster, which both the
    // window and the engine name. It was in this walk before the split and it is
    // still in it.
    let draw = root.join("../../crates/sigha-raster/src/draw.rs");
    out.push((
        "draw.rs".to_string(),
        std::fs::read_to_string(draw).expect("the command stream source is there"),
    ));
    out
}

/// Every string literal in a source file, with the line it starts on. Comments
/// and character literals are skipped, escapes are decoded, and a raw string is
/// reported as raw so a shader or a regex is not read as prose.
/// Every rust source under a directory, as text, for the reach walk.
fn sources_under(dir: &std::path::Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources_under(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs")
            && let Ok(t) = std::fs::read_to_string(&p) {
                out.push(t);
            }
    }
}

/// The functions in one file whose signature says they hand back text.
///
/// A function in these sources that returns a string exists to be shown. The
/// walk does not guess which of them a person ends up reading; it only asks
/// whether anything in the tree names the function at all.
fn text_builders(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find("fn ") {
        let start = at + i + 3;
        at = start;
        let rest = &text[start..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let Some(open) = rest.find('(') else { continue };
        let Some(brace) = rest[open..].find('{') else { continue };
        let signature = &rest[open..open + brace];
        let _ = bytes;
        if signature.contains("-> String") || signature.contains("-> &'static str") {
            out.push(name);
        }
    }
    out
}

/// The words of the tree, and the words that follow `fn`, each counted in one
/// pass.
///
/// This used to ask a helper one question at a time, twice for every function
/// that builds text: once for the bare name and once for the definition. The
/// tree is read whole and is not small, so both maps are built once instead. A
/// word is a run of alphanumerics and underscores, and a definition is the word
/// after `fn ` where `fn` itself starts at a word boundary.
fn word_index(text: &str) -> (
    std::collections::HashMap<&str, usize>,
    std::collections::HashMap<&str, usize>,
) {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut words: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut definitions: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if is_word(c) {
            start.get_or_insert(i);
            continue;
        }
        if let Some(s) = start.take() {
            *words.entry(&text[s..i]).or_insert(0) += 1;
        }
    }
    if let Some(s) = start {
        *words.entry(&text[s..]).or_insert(0) += 1;
    }
    for (i, _) in text.match_indices("fn ") {
        if text[..i].chars().next_back().is_some_and(is_word) {
            continue;
        }
        let rest = &text[i + 3..];
        let len: usize = rest.chars().take_while(|c| is_word(*c)).map(char::len_utf8).sum();
        if len > 0 {
            *definitions.entry(&rest[..len]).or_insert(0) += 1;
        }
    }
    (words, definitions)
}

/// Every function in the interface sources that builds text is named somewhere.
///
/// The sentence walk above finds sentences that never reached the table. It
/// cannot see a single word, and it cannot tell a sentence that is drawn from
/// one that nothing calls: the queue's state words sat in two functions with no
/// caller at all, and that walk never said a word about them.
///
/// This check is about reach, not language. A function in these sources that
/// hands back text exists to be shown, so if nothing in the tree names it, then
/// either a widget lost its caller and left its words behind, or the words were
/// never wired to anything. Both are findings, and neither is fixed by
/// translating.
///
/// Its limit, stated so nobody leans on it further than it goes: it counts a
/// name mentioned anywhere, comments included, and a method whose name is also
/// a field name can hide behind that name. It is a floor on reach, not a proof
/// of it.
#[test]
fn every_function_that_builds_interface_text_is_reached() {
    // Reach is a question about the whole repository, and this crate is one
    // directory inside it: the callers of the command line's helpers are the
    // engine's own sources, two levels up.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut tree: Vec<String> = Vec::new();
    for part in ["src", "crates", "tests"] {
        sources_under(&root.join(part), &mut tree);
    }
    let everywhere = tree.join("\n");
    // The two counts are asked once per builder, and each of them is a scan of
    // every source in the tree. Counting them once, in one pass each, answers
    // the same two questions for every builder without the scans.
    let (words, definitions) = word_index(&everywhere);
    let mut builders = 0usize;
    let mut orphans: Vec<String> = Vec::new();
    for (file, text) in walked() {
        for name in text_builders(&text) {
            builders += 1;
            let defined = definitions.get(name.as_str()).copied().unwrap_or(0);
            let named = words.get(name.as_str()).copied().unwrap_or(0);
            if named <= defined {
                orphans.push(format!("{file}: {name}"));
            }
        }
    }
    assert!(
        builders > 20,
        "the walk found {builders} functions that build text, so it is not reading the sources"
    );
    assert!(
        orphans.is_empty(),
        "these build interface text and nothing in the tree names them: {orphans:?}"
    );
}

fn literals(text: &str) -> Vec<(usize, String, bool)> {
    let b: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < b.len() {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == '/' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == '*' {
            i += 2;
            let mut depth = 1;
            while i < b.len() && depth > 0 {
                if b[i] == '/' && i + 1 < b.len() && b[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if b[i] == '*' && i + 1 < b.len() && b[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if b[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            continue;
        }
        if c == '\'' {
            if i + 1 < b.len() && b[i + 1] == '\\' {
                let mut j = i + 2;
                while j < b.len() && b[j] != '\'' {
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            if i + 2 < b.len() && b[i + 2] == '\'' {
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }
        let raw_start = c == 'r'
            && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
            && i + 1 < b.len()
            && (b[i + 1] == '"' || b[i + 1] == '#');
        if raw_start {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < b.len() && b[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == '"' {
                let start = line;
                let mut k = j + 1;
                let mut end = None;
                while k < b.len() {
                    if b[k] == '"' && b[k + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes {
                        end = Some(k);
                        break;
                    }
                    k += 1;
                }
                if let Some(k) = end {
                    let lit: String = b[j + 1..k].iter().collect();
                    line += lit.matches('\n').count();
                    out.push((start, lit, true));
                    i = k + 1 + hashes;
                    continue;
                }
            }
        }
        if c == '"' {
            let start = line;
            let mut j = i + 1;
            let mut buf = String::new();
            while j < b.len() {
                let d = b[j];
                if d == '\\' && j + 1 < b.len() {
                    let n = b[j + 1];
                    match n {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        'r' => buf.push('\r'),
                        '0' => buf.push('\0'),
                        'u' => {
                            // \u{1f600}
                            let mut k = j + 2;
                            if k < b.len() && b[k] == '{' {
                                k += 1;
                                let mut hex = String::new();
                                while k < b.len() && b[k] != '}' {
                                    hex.push(b[k]);
                                    k += 1;
                                }
                                if let Ok(v) = u32::from_str_radix(&hex, 16)
                                    && let Some(ch) = char::from_u32(v) {
                                        buf.push(ch);
                                    }
                                j = k + 1;
                                continue;
                            }
                            buf.push('u');
                        }
                        other => {
                            if other == '\n' {
                                // A line continuation inside a string: the
                                // newline and the whitespace that follows it
                                // are not part of the value. They are still
                                // lines of the file, and losing the count here
                                // would put every later literal on the wrong
                                // line, so the count is kept and the text is
                                // not: the walk has to read the string the
                                // compiler reads, or a sentence written across
                                // two lines is never recognised in the table.
                                line += 1;
                                let mut k = j + 2;
                                while k < b.len() && (b[k] == ' ' || b[k] == '\t') {
                                    k += 1;
                                }
                                j = k;
                                continue;
                            }
                            buf.push(other)
                        }
                    }
                    j += 2;
                    continue;
                }
                if d == '"' {
                    j += 1;
                    break;
                }
                if d == '\n' {
                    line += 1;
                }
                buf.push(d);
                j += 1;
            }
            out.push((start, buf, false));
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

fn sentence(s: &str) -> bool {
    let t = s.trim();
    if t.chars().count() < 4 {
        return false;
    }
    if t.starts_with('{') && t.ends_with('}') && !t[1..t.len() - 1].contains('{') {
        return false;
    }
    let words: Vec<&str> = t
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphabetic()))
        .collect();
    if words.len() < 2 {
        return false;
    }
    if t.chars().filter(|c| c.is_alphabetic()).count() < 6 {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_alphanumeric() || "_./\\:-".contains(c)) {
        return false;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return false;
    }
    if t.contains('%') && !t.contains(' ') {
        return false;
    }
    true
}

/// Every string the tables hold, in every language.
fn registered() -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    for (_, values) in super::i18n_tests::surface() {
        for v in values {
            out.insert(v);
        }
    }
    // Warnings are not registered here: their sentences live beside the warning
    // in sigha-formats, are English only, and are not drawn from a table this
    // audit walks. What this audit protects is the interface's tables, and those
    // are still walked above.
    out
}

/// The statement a line sits in, so an exemption is the code that carries the
/// literal rather than whatever happens to be near it. A window of lines either
/// side makes the audit's answer depend on the distance between lines: an
/// `assert_eq!` four lines away excuses a literal it has nothing to do with,
/// and inserting a blank line between them changes the verdict.
fn enclosing(lines: &[&str], idx: usize) -> String {
    let mut from = idx;
    while from > 0 {
        let above = lines[from - 1].trim_end();
        // A blank line does not end a statement, and treating it as if it did
        // would make the verdict depend on formatting again.
        if above.ends_with(';') || above.ends_with('{') || above.ends_with('}') {
            break;
        }
        from -= 1;
    }
    lines[from..=idx].join("\n")
}

/// Whether the literal on this 1-based line is carried by a sink or a failure
/// in its own statement.
fn excused(text: &str, line: usize) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return false;
    }
    let idx = line.saturating_sub(1).min(lines.len() - 1);
    let span = enclosing(&lines, idx);
    excused_by(SINKS, &span) || excused_by(FAILURES, &span)
}

fn excused_by(list: &[(&str, &str)], near: &str) -> bool {
    list.iter().any(|(marker, _)| near.contains(marker))
}

/// The characters that are code, each with the line it sits on: comments and the
/// inside of a string or character literal are left out, so a brace written in a
/// message is never counted as a brace in the program.
fn code_chars(text: &str) -> Vec<(char, usize)> {
    let b: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < b.len() {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == '/' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == '*' {
            i += 2;
            let mut depth = 1;
            while i < b.len() && depth > 0 {
                if b[i] == '/' && i + 1 < b.len() && b[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if b[i] == '*' && i + 1 < b.len() && b[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if b[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            continue;
        }
        if c == '\'' {
            if i + 1 < b.len() && b[i + 1] == '\\' {
                let mut j = i + 2;
                while j < b.len() && b[j] != '\'' {
                    if b[j] == '\n' {
                        line += 1;
                    }
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            if i + 2 < b.len() && b[i + 2] == '\'' {
                i += 3;
                continue;
            }
            out.push((c, line));
            i += 1;
            continue;
        }
        let raw_start = c == 'r'
            && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
            && i + 1 < b.len()
            && (b[i + 1] == '"' || b[i + 1] == '#');
        if raw_start {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < b.len() && b[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == '"' {
                let mut k = j + 1;
                let mut end = None;
                while k < b.len() {
                    if b[k] == '"'
                        && b[k + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes
                    {
                        end = Some(k);
                        break;
                    }
                    if b[k] == '\n' {
                        line += 1;
                    }
                    k += 1;
                }
                if let Some(k) = end {
                    i = k + 1 + hashes;
                    continue;
                }
            }
        }
        if c == '"' {
            let mut j = i + 1;
            while j < b.len() {
                if b[j] == '\\' && j + 1 < b.len() {
                    j += 2;
                    continue;
                }
                if b[j] == '"' {
                    break;
                }
                if b[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        out.push((c, line));
        i += 1;
    }
    out
}

/// The lines that sit inside a `#[cfg(test)]` item.
///
/// Code behind `#[cfg(test)]` is not compiled into the product, so nothing in it
/// can ever be shown to a person: an assertion label in a test module is not a
/// sentence the window or the command line can put in front of anyone. The skip
/// is structural, not a text pattern. It runs from the attribute to the brace
/// that closes the item the attribute sits on, so a sentence inside a test
/// module is not counted and a sentence outside one still is.
fn test_only_lines(text: &str) -> BTreeSet<usize> {
    let code = code_chars(text);
    if code.is_empty() {
        return BTreeSet::new();
    }
    let flat: String = code
        .iter()
        .map(|(c, _)| if c.is_ascii() { *c } else { ' ' })
        .collect();
    let mut out = BTreeSet::new();
    let mut from = 0usize;
    while let Some(at) = flat[from..].find("#[cfg(test)]").map(|p| p + from) {
        let Some(open) = flat[at..].find('{').map(|o| o + at) else { break };
        let mut depth = 0i32;
        let mut end = flat.len() - 1;
        for (k, c) in flat[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + k;
                        break;
                    }
                }
                _ => {}
            }
        }
        for l in code[at].1..=code[end].1 {
            out.insert(l);
        }
        from = end + 1;
        if from >= flat.len() {
            break;
        }
    }
    out
}

/// One sentence in one file, with every part of its verdict that does not
/// depend on which entry a caller is asking about: whether the register
/// carries it, whether the list names it, and whether the statement it sits in
/// excuses it.
///
/// The verdicts are taken once and then filtered by name, because the lex and
/// the statement scan are the expensive half of the walk and neither of them
/// knows which entry is in question. Asking for them again per entry meant one
/// pass over the corpus for each entry on the list.
struct Verdict {
    /// The sentence as the walk reports it: `file:line  "literal"`.
    report: String,
    /// The literal itself, for the caller that filters by name.
    lit: String,
    registered: bool,
    named: bool,
    excused: bool,
}

/// The verdicts for one file. The register is passed in because it is a
/// property of the tables and not of the file.
fn verdicts_in(name: &str, text: &str, table: &BTreeSet<&'static str>) -> Vec<Verdict> {
    let mut out = Vec::new();
    if HOLES.iter().any(|(hole, _)| *hole == name) {
        return out;
    }
    let only_tests = test_only_lines(text);
    for (line, lit, raw) in literals(text) {
        if raw || !sentence(&lit) || only_tests.contains(&line) {
            continue;
        }
        let registered = table.contains(lit.as_str());
        let named = NOT_TEXT.iter().any(|(t, _)| *t == lit);
        // A literal the register carries is never an offender, so its
        // statement's verdict would never be read: the scan stays on the
        // literals that can still fail.
        let excused = !registered && excused(text, line);
        let report = format!("{name}:{line}  {lit:?}");
        out.push(Verdict {
            report,
            lit,
            registered,
            named,
            excused,
        });
    }
    out
}

/// The verdicts for every file the walk reads, taken once.
fn corpus() -> Vec<Verdict> {
    let table = registered();
    let mut out = Vec::new();
    for (name, text) in walked() {
        out.extend(verdicts_in(&name, &text, &table));
    }
    out
}

/// The offenders among the verdicts, with one named literal treated as if it
/// were not on the list.
fn offenders_from(verdicts: &[Verdict], skip: Option<&str>) -> Vec<String> {
    verdicts
        .iter()
        .filter(|v| !v.registered && !(v.named && Some(v.lit.as_str()) != skip) && !v.excused)
        .map(|v| v.report.clone())
        .collect()
}

/// Every sentence in one file that would be a defect, with one named literal
/// treated as if it were not on the list, so a test can ask whether its entry is
/// needed.
fn offenders_in(name: &str, text: &str, skip: Option<&str>) -> Vec<String> {
    let verdicts = verdicts_in(name, text, &registered());
    offenders_from(&verdicts, skip)
}

/// Every sentence that would be a defect, with one named literal treated as if
/// it were not on the list, so a test can ask whether its entry is needed.
fn offenders_without(skip: Option<&str>) -> Vec<String> {
    offenders_from(&corpus(), skip)
}

#[test]
fn an_exemption_is_the_statement_that_carries_the_literal() {
    // A literal on its own line, with an unrelated assertion above it, then the
    // same assertion moved further away: the answer does not change with the
    // distance, which is the whole point of pinning it to a statement.
    let close = "fn f() {\n    assert_eq!(a, 1);\n    let s = \"text\";\n}\n";
    let far = "fn f() {\n    assert_eq!(a, 1);\n    let b = 2;\n    let c = 3;\n    let d = 4;\n    let s = \"text\";\n}\n";
    assert!(!excused(close, 3));
    assert!(!excused(far, 6));

    // A sink carries the literal through the statement it opens, however many
    // lines it takes to reach it.
    let sink = "fn f() {\n    println!(\n        \"text\",\n    );\n}\n";
    assert!(excused(sink, 3));

    // A failure value is written the same way.
    let failure = "fn f() {\n    return Err(anyhow!(\n        \"text\"\n    ));\n}\n";
    assert!(excused(failure, 3));

    // And a blank line above does not break the statement it belongs to.
    let spaced = "fn f() {\n    eprintln!(\n\n        \"text\",\n    );\n}\n";
    assert!(excused(spaced, 4));
}

#[test]
fn a_sentence_in_a_test_module_is_not_counted_and_one_outside_it_is() {
    // The same sentence twice: once in a test module, which is not compiled
    // into the product and so cannot be shown to anyone, and once in the code
    // the window or the command line runs. The verdict has to tell them apart.
    let inside = "fn f() {\n    #[cfg(test)]\n    mod tests {\n        #[test]\n        fn g() {\n            let err = run(\"a\").expect_err(\"a sentence written in a test module\");\n            assert!(err.starts_with(\"no such file: \"), \"{err}\");\n        }\n    }\n}\n";
    assert_eq!(
        offenders_in("probe.rs", inside, None),
        Vec::<String>::new(),
        "a sentence inside a test module is not a sentence a person can be shown"
    );

    let outside = "fn f() {\n    let s = \"a sentence written in the product\";\n}\n";
    assert_eq!(
        offenders_in("probe.rs", outside, None).len(),
        1,
        "a sentence outside a test module is still counted"
    );

    // And the skip ends where the item ends: a sentence after the module's
    // closing brace is outside it again.
    let after = "#[cfg(test)]\nmod tests {\n    fn g() {}\n}\n\nfn f() {\n    let s = \"a sentence written after the module\";\n}\n";
    assert_eq!(offenders_in("probe.rs", after, None).len(), 1);
}

#[test]
fn every_sentence_in_the_window_and_command_sources_is_registered_or_named() {
    let bad = offenders_without(None);
    assert!(
        bad.is_empty(),
        "{} sentence(s) the window or the command line can show without the table:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let checked = walked()
        .into_iter()
        .map(|(_, text)| {
            literals(&text)
                .into_iter()
                .filter(|(_, lit, raw)| !raw && sentence(lit))
                .count()
        })
        .sum::<usize>();
    assert!(checked > 100, "the walk only found {checked} sentences, so it is not reading the sources");
}

// A sentence written into an assert_eq! message is not text the window can
// show. Until that call form was on the list the walk could not see it either:
// the check stayed green while a message it exists to read went unread, and
// every test that wanted a sentence there had to be rewritten around the hole.
#[test]
fn a_sentence_in_an_assert_eq_is_excused_and_the_hole_it_fell_through_is_closed() {
    let near = format!(
        "assert_eq!(a, b, \"{}\");",
        ["a", "sentence", "nobody", "registered"].join(" ")
    );
    assert!(
        excused_by(SINKS, &near),
        "a message in an assert_eq! is reported as window text"
    );
    let without: Vec<(&str, &str)> = SINKS
        .iter()
        .copied()
        .filter(|(m, _)| !m.starts_with("assert_"))
        .collect();
    assert!(
        !excused_by(&without, &near),
        "this sentence is excused with no entry for its call form: the hole is open again"
    );
}

#[test]
fn every_named_literal_is_one_the_walk_would_otherwise_fail() {
    // The walk, the lex and the statement each sentence sits in are the same
    // answers whichever entry is being asked about, so they are taken once and
    // every entry filters the same verdicts by name.
    let corpus = corpus();
    let mut redundant = Vec::new();
    for (lit, _) in NOT_TEXT.iter() {
        let without = offenders_from(&corpus, Some(lit));
        if !without.iter().any(|line| line.contains(&format!("{lit:?}"))) {
            redundant.push(*lit);
        }
    }
    assert!(
        redundant.is_empty(),
        "{} entries say something that is not true, because the walk accepts these without them:\n{}",
        redundant.len(),
        redundant.join("\n")
    );
}

#[test]
fn every_excuse_carries_its_reason() {
    for (marker, why) in SINKS.iter().chain(FAILURES.iter()) {
        assert!(!marker.trim().is_empty(), "a sink with no call form");
        assert!(!why.trim().is_empty(), "{} is excused with no reason written", marker);
    }
    for (lit, why) in NOT_TEXT.iter() {
        assert!(!lit.trim().is_empty(), "an empty literal is on the list");
        assert!(!why.trim().is_empty(), "{:?} is on the list with no reason written", lit);
    }
    for (file, why) in HOLES.iter() {
        assert!(!why.trim().is_empty(), "{} is a hole with no reason written", file);
    }
}

#[test]
fn a_named_literal_still_exists() {
    let sources: Vec<String> = walked().into_iter().map(|(_, t)| t).collect();
    for (lit, _) in NOT_TEXT.iter() {
        assert!(
            sources.iter().any(|s| literals(s).iter().any(|(_, l, _)| l == lit)),
            "{:?} is on the list and no longer in the sources: remove the entry",
            lit
        );
    }
}

#[test]
fn a_named_hole_is_still_a_hole() {
    let table = registered();
    for (file, _) in HOLES.iter() {
        let text = walked()
            .into_iter()
            .find(|(n, _)| n == file)
            .map(|(_, t)| t)
            .unwrap_or_else(|| panic!("{file} is named as a hole and is not in the walk"));
        let found = literals(&text)
            .into_iter()
            .any(|(_, lit, raw)| !raw && sentence(&lit) && !table.contains(lit.as_str()));
        assert!(
            found,
            "{file} no longer holds a sentence outside the table: take it off the hole list"
        );
    }
}

#[test]
fn the_walk_covers_the_window_and_the_command_line() {
    let names: Vec<String> = walked().into_iter().map(|(n, _)| n).collect();
    for expected in ["demo.rs", "window.rs", "tree.rs", "browser.rs", "cli.rs"] {
        assert!(names.iter().any(|n| n == expected), "{expected} is not in the walk");
    }
    assert!(names.len() > 20, "the walk read {} files", names.len());
}

/// The names of the macros a source calls, with the bang and no arguments.
/// Comments and string literals are skipped the way `literals` skips them, and
/// a definition is not a call, so `macro_rules!` itself is not one of them.
fn macros_called(text: &str) -> BTreeSet<String> {
    let b: Vec<char> = text.chars().collect();
    let mut out = BTreeSet::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == '/' && i + 1 < b.len() && b[i + 1] == '/' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < b.len() && b[i + 1] == '*' {
            i += 2;
            let mut depth = 1;
            while i < b.len() && depth > 0 {
                if b[i] == '/' && i + 1 < b.len() && b[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if b[i] == '*' && i + 1 < b.len() && b[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if c == '"' {
            i += 1;
            while i < b.len() {
                if b[i] == '\\' {
                    i += 2;
                    continue;
                }
                if b[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // a quote is a character literal, an escaped one, or a lifetime: the
        // last one is a name and must not swallow the code after it, which is
        // what a scanner that reads every quote as an opening one does
        if c == '\'' {
            if i + 1 < b.len() && b[i + 1] == '\\' {
                let mut j = i + 2;
                while j < b.len() && b[j] != '\'' {
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            if i + 2 < b.len() && b[i + 2] == '\'' {
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }
        if c == 'r' && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_')) {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < b.len() && b[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == '"' {
                let mut k = j + 1;
                while k < b.len() {
                    if b[k] == '"' && b[k + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes {
                        break;
                    }
                    k += 1;
                }
                i = (k + 1 + hashes).min(b.len());
                continue;
            }
        }
        if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            let name: String = b[start..i].iter().collect();
            if name != "macro_rules"
                && i + 1 < b.len()
                && b[i] == '!'
                && matches!(b[i + 1], '(' | '[' | '{')
            {
                out.insert(format!("{name}!"));
            }
            continue;
        }
        i += 1;
    }
    out
}

// Whether a macro called from one file has been decided about. A decision
// written for another file does not answer for this one: the same macro can
// carry a path in one place and a sentence in another, and only the place
// that was read is decided.
fn decided(macro_name: &str, file: &str) -> bool {
    let path = source_path(file);
    let on = |list: &[(&str, &str, &str)]| {
        list.iter()
            .any(|(k, f, _)| *k == macro_name && (*f == "*" || *f == path))
    };
    SINKS
        .iter()
        .any(|(k, _)| k.trim_end_matches('(') == macro_name)
        || on(NO_TEXT)
        || on(SCANNED)
}

// The path to open, for a file the walk read by its name alone: the walk
// keeps names so a test can ask whether a file was read, and a person reading
// a failure needs the path they can open.
fn source_path(name: &str) -> String {
    if name == "cli.rs" {
        "src/cli.rs".to_string()
    } else {
        format!("src/wui/{name}")
    }
}

// One line per macro nobody decided about, naming the macro and the file it
// is called from: the person who reads the failure opens that file, and the
// next run has to be shorter than this one.
fn undecided_message(undecided: &[(String, String)]) -> String {
    let mut out = Vec::new();
    for (file, m) in undecided {
        out.push(format!(
            "unknown macro {m} is called from {}: add it to SINKS (its text leaves the window through a stream or an assertion), NO_TEXT (it carries no text the window can show) or SCANNED (the walk must read its text) in src/wui/audit.rs, with the reason next to it",
            source_path(file)
        ));
    }
    out.join("\n")
}

#[test]
fn every_macro_the_sources_call_is_on_a_list_that_says_what_it_carries() {
    let mut undecided: Vec<(String, String)> = Vec::new();
    for (name, text) in walked() {
        for m in macros_called(&text) {
            if !decided(&m, &name) {
                undecided.push((name.clone(), m));
            }
        }
    }
    assert!(undecided.is_empty(), "{}", undecided_message(&undecided));
}

#[test]
fn the_macro_guard_names_the_macro_and_the_file_it_is_called_from() {
    let msg = undecided_message(&[
        ("cad.rs".to_string(), "some_macro".to_string()),
        ("cli.rs".to_string(), "other_macro".to_string()),
    ]);
    let lines: Vec<&str> = msg.lines().collect();
    assert_eq!(lines.len(), 2, "one line per macro: {msg}");
    assert!(
        lines[0].contains("some_macro") && lines[0].contains("src/wui/cad.rs"),
        "the first line names the macro and the file to open: {msg}"
    );
    assert!(
        lines[1].contains("other_macro") && lines[1].contains("src/cli.rs"),
        "the second line names its own macro and file: {msg}"
    );
}

#[test]
fn every_macro_on_the_two_new_lists_has_a_reason_and_is_called() {
    let files = walked();
    for (m, f, why) in NO_TEXT.iter().chain(SCANNED.iter()) {
        assert!(!why.trim().is_empty(), "{m} is on the list with no reason written");
        let called = files.iter().any(|(name, text)| {
            (*f == "*" || source_path(name) == *f) && macros_called(text).contains(*m)
        });
        assert!(
            called,
            "{m} is decided for {f} and nothing calls it there: remove the entry or name the file it is called from"
        );
    }
}

#[test]
fn a_macro_decided_for_one_file_is_not_decided_for_another() {
    assert!(
        decided("env!", "cad.rs"),
        "the fixture path in the drawing code is a decided call"
    );
    assert!(
        !decided("env!", "demo.rs"),
        "the same macro in another file carries something nobody read"
    );
    assert!(
        decided("matches!", "demo.rs"),
        "a decision about the macro itself holds in every file"
    );
}

#[cfg(test)]
mod size_audit {
    use super::*;

    /// A text size as it is written at a call site: a number, or the name of
    /// something that should be a number.
    enum SizeArg {
        Lit(f32),
        Name(String),
    }

    /// Every `Text::new`, `Text::ltr` and `Text::rtl` call in a source, with its
    /// line and its size argument. Parentheses are balanced, so a call whose
    /// arguments run over several lines is read whole: a line regex read those
    /// as absence and reported a lower bound as a count.
    fn text_sizes(src: &str) -> Vec<(usize, SizeArg, String)> {
        let mut out = Vec::new();
        for needle in ["Text::new(", "Text::ltr(", "Text::rtl("] {
            let mut from = 0;
            while let Some(i) = src[from..].find(needle) {
                let at = from + i;
                let start = at + needle.len();
                let bytes = src.as_bytes();
                let mut depth = 1i32;
                let mut j = start;
                while j < src.len() && depth > 0 {
                    match bytes[j] as char {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                let call = &src[start..j.saturating_sub(1)];
                let mut args: Vec<&str> = Vec::new();
                let mut d = 0i32;
                let mut s0 = 0usize;
                for (k, ch) in call.char_indices() {
                    match ch {
                        '(' | '[' | '{' => d += 1,
                        ')' | ']' | '}' => d -= 1,
                        ',' if d == 0 => {
                            args.push(call[s0..k].trim());
                            s0 = k + 1;
                        }
                        _ => {}
                    }
                }
                args.push(call[s0..].trim());
                if let Some(a) = args.get(1) {
                    let line = src[..at].matches('\n').count() + 1;
                    let arg = a.trim();
                    let owner = enclosing_fn(src, at);
                    if let Ok(v) = arg.parse::<f32>() {
                        out.push((line, SizeArg::Lit(v), owner));
                    } else {
                        out.push((line, SizeArg::Name(arg.to_string()), owner));
                    }
                }
                from = j;
            }
        }
        out
    }

    /// The name of the function a byte offset sits inside: the last `fn name(`
    /// before it. Good enough for a source written in functions, and it is only
    /// used to recognise the developer sheets.
    fn enclosing_fn(src: &str, at: usize) -> String {
        let mut name = String::new();
        for l in src[..at].lines() {
            if let Some(i) = l.find("fn ") {
                let rest = &l[i + 3..];
                let n: String =
                    rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if !n.is_empty() {
                    name = n;
                }
            }
        }
        name
    }

    /// A name resolves when some source declares it as a `const NAME:`.
    fn resolves(name: &str, sources: &[(String, String)]) -> bool {
        let short = name.rsplit("::").next().unwrap_or(name);
        let want = format!("const {short}:");
        sources.iter().any(|(_, t)| {
            t.lines().any(|l| l.trim_start().trim_start_matches("pub ").starts_with(&want))
        })
    }

    /// Sizes a call site takes from somewhere this test cannot read, each with
    /// the reason it is not a number here. A growing list is the silent drift
    /// this test exists to stop, so a real site gets fixed rather than listed.
    /// Functions that draw samples at sizes below the floor on purpose.
    const DEV_SHEETS: &[&str] =
        &["glyph_screen", "pair_screen", "fams_screen", "icon_sheet_screen"];

    const SIZE_EXCUSED: &[(&str, &str, &str)] = &[
        ("demo.rs", "px", "the developer glyph sheet draws one sample per size from a loop"),
        ("tree.rs", "self.px", "a widget's own size, set by whoever built it"),
        ("tree.rs", "self.hint_px", "a widget's own hint size, set by whoever built it"),
    ];

    #[test]
    fn every_text_size_in_the_window_is_at_or_above_the_floor() {
        let floor = crate::tree::TEXT_MIN_PX;
        let sources = walked();
        let mut bad: Vec<String> = Vec::new();
        for (name, text) in &sources {
            for (line, arg, owner) in text_sizes(text) {
                if DEV_SHEETS.contains(&owner.as_str()) {
                    continue;
                }
                match arg {
                    SizeArg::Lit(v) if v < floor => {
                        bad.push(format!("{name}:{line}  {v} is below the {floor} floor"));
                    }
                    SizeArg::Lit(_) => {}
                    SizeArg::Name(n) => {
                        if resolves(&n, &sources) {
                            continue;
                        }
                        if !SIZE_EXCUSED.iter().any(|(f, a, _)| *f == name && *a == n) {
                            bad.push(format!("{name}:{line}  {n} does not resolve to a size"));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} text size(s) below the floor or unreadable:\n{}", bad.len(), bad.join("\n"));
    }
}
