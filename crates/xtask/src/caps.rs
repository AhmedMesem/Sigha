//! The capabilities matrix, and the proof that its declaration is the tree's.
//!
//! `gates/caps/rows.tsv` declares two things per row: which outside tool the row
//! can be compared against, and what survives a trip back through the inverse
//! direction. Everything else about a row is derived here from the tree, and a
//! row that disagrees with the tree is a failure:
//!
//! - the row set comes from `INPUT_EXTS` (`src/matrix.rs`) and `TARGET_EXTS`
//!   (`src/lib.rs`), with the formats this build cannot read removed;
//! - `direction` comes from which list the format is in, and `input` from the
//!   direction;
//! - `inverse` comes from the other list, so a row that says it has no inverse
//!   when the tree has a writer for it is a row that lies;
//! - `corpus` comes from the fixture directories that hold a file with the
//!   row's extension.
//!
//! A field that can be derived is not declared, because a hand-written copy of
//! a tree fact is the thing this file exists to stop. What is declared is
//! proved: a reference tool has to be named somewhere in the tree, and the
//! roundtrip kind has to agree with whether the inverse exists at all.
//!
//! A generated test is only as strong as the corpus its row names. Generation
//! removes the writing, it does not create coverage, and the count of rows with
//! no corpus is printed on every run for that reason.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const ROWS: &str = "gates/caps/rows.tsv";
const UNREAD: &str = "gates/caps/declared-but-unread.tsv";
const NO_FIXTURE: &str = "gates/caps/no-fixture.tsv";
const MATRIX: &str = "src/matrix.rs";
const LIB: &str = "src/lib.rs";
const IMGCONV: &str = "src/imgconv.rs";
const FIXTURES: &str = "fixtures";

/// The three kinds a roundtrip can be, and `-` for a row with no inverse.
const KINDS: [&str; 4] = ["bytes", "model", "declared-loss", "-"];

/// Why a format this build names cannot be read.
const UNREAD_KINDS: [&str; 2] = ["no-reader", "no-decoder"];

/// A ceiling, not a pin: the count may fall and may not rise. A format added to
/// `INPUT_EXTS` with no reader has to arrive here, and one that gains a reader
/// has to leave.
const UNREAD_CEILING: usize = 55;

/// Rows with no fixture. Also a ceiling: a format arrives with a sample or it
/// arrives with nothing generated for it, and the second is the state this
/// number counts.
const NO_FIXTURE_CEILING: usize = 20;

/// The document kinds whose formats this build reads, from `kind_of` in
/// `src/matrix.rs`. The `office` kind is the five legacy extensions and is not
/// in this list: it is named and refused.
const DOC_KINDS: [&str; 12] = [
    "docx", "odt", "epub", "xlsx", "pptx", "pdf", "md", "rtf", "csv", "tsv", "html", "txt",
];

/// Extensions that are another name for the same row. A row is a format, not a
/// spelling, and the alias map is the only place that is written down.
const ALIASES: [(&str, &str); 7] = [
    ("jpg", "jpeg"),
    ("tif", "tiff"),
    ("markdown", "md"),
    ("mdown", "md"),
    ("mkd", "md"),
    ("htm", "html"),
    ("text", "txt"),
];

struct Row {
    id: String,
    format: String,
    direction: String,
    reference: Vec<String>,
    roundtrip: String,
}

impl Row {
    fn inverse(&self) -> String {
        let other = if self.direction == "read" { "write" } else { "read" };
        format!("{}/{other}", self.format)
    }
}

fn canonical(ext: &str) -> String {
    ALIASES
        .iter()
        .find(|(a, _)| *a == ext)
        .map(|(_, b)| b.to_string())
        .unwrap_or_else(|| ext.to_string())
}

/// The string array a `pub const NAME: &[&str]` holds in a source file.
fn str_list(text: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let needle = format!("const {name}");
    let Some(at) = text.find(&needle) else {
        return out;
    };
    let Some(open) = text[at..].find('[') else {
        return out;
    };
    let rest = &text[at + open..];
    let Some(close) = rest.find("];") else {
        return out;
    };
    let mut body = &rest[..close];
    while let Some(i) = body.find('"') {
        let after = &body[i + 1..];
        let Some(j) = after.find('"') else { break };
        out.push(after[..j].to_string());
        body = &after[j + 1..];
    }
    out
}

/// `(ext, kind)` pairs from `INPUT_EXTS`.
fn input_exts(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let needle = "const INPUT_EXTS";
    let Some(at) = text.find(needle) else {
        return out;
    };
    let Some(close) = text[at..].find("];") else {
        return out;
    };
    let body = &text[at..at + close];
    let mut rest = body;
    while let Some(i) = rest.find("(\"") {
        let after = &rest[i + 2..];
        let Some(j) = after.find('"') else { break };
        let ext = after[..j].to_string();
        let tail = &after[j + 1..];
        let Some(k) = tail.find('"') else { break };
        let after_kind = &tail[k + 1..];
        let Some(m) = after_kind.find('"') else { break };
        let kind = after_kind[..m].to_string();
        out.push((ext, kind));
        rest = &after_kind[m + 1..];
    }
    out
}

/// Every `.rs` file under the directories the tree keeps source in.
fn sources(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.join("src"), root.join("crates"), root.join("tests")];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some("rs") {
                if let Ok(t) = std::fs::read_to_string(&p) {
                    out.push((p, t));
                }
            }
        }
    }
    out
}

/// The fixture directories that hold a file with this extension, as a derived
/// corpus. Empty when the tree has no sample of the format.
fn corpus(root: &Path, format: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![root.join(FIXTURES)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()).map(canonical).as_deref()
                == Some(format)
            {
                if let Ok(rel) = p.parent().unwrap_or(&p).strip_prefix(root) {
                    out.insert(rel.display().to_string());
                }
            }
        }
    }
    out
}

/// The row ids in a one-column file.
fn read_ids(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains('\t') {
            return Err(format!(
                "{}:{}: this file is one row id per line",
                path.display(),
                n + 1
            ));
        }
        out.push(line.trim().to_string());
    }
    Ok(out)
}

fn read_rows(path: &Path) -> Result<Vec<Row>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 3 {
            return Err(format!(
                "{}:{}: a row is id, reference, roundtrip; this line has {}",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        let (format, direction) = match f[0].split_once('/') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => {
                return Err(format!(
                    "{}:{}: `{}` is not `<format>/<direction>`",
                    path.display(),
                    n + 1,
                    f[0]
                ))
            }
        };
        if !KINDS.contains(&f[2]) {
            return Err(format!(
                "{}:{}: `{}` is not a roundtrip kind; the four are {}",
                path.display(),
                n + 1,
                f[2],
                KINDS.join(", ")
            ));
        }
        let reference = if f[1].trim() == "-" {
            Vec::new()
        } else {
            f[1].split(',').map(|s| s.trim().to_string()).collect()
        };
        out.push(Row {
            id: f[0].to_string(),
            format,
            direction,
            reference,
            roundtrip: f[2].to_string(),
        });
    }
    Ok(out)
}

fn read_unread(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 2 || !UNREAD_KINDS.contains(&f[1]) {
            return Err(format!(
                "{}:{}: a row is ext and one of {}; this line is `{line}`",
                path.display(),
                n + 1,
                UNREAD_KINDS.join(", ")
            ));
        }
        out.push((f[0].to_string(), f[1].to_string()));
    }
    Ok(out)
}

pub fn run(args: &[String]) -> i32 {
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(p) => root = PathBuf::from(p),
                    None => {
                        eprintln!("caps: --root needs a directory");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("caps: unknown argument `{other}`");
                eprintln!("usage: cargo xtask caps [--check] [--root DIR]");
                return 2;
            }
        }
        i += 1;
    }

    let matrix_text = match std::fs::read_to_string(root.join(MATRIX)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("caps: {MATRIX}: {e}");
            return 2;
        }
    };
    let lib_text = match std::fs::read_to_string(root.join(LIB)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("caps: {LIB}: {e}");
            return 2;
        }
    };
    let imgconv_text = match std::fs::read_to_string(root.join(IMGCONV)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("caps: {IMGCONV}: {e}");
            return 2;
        }
    };

    // The formats this build reads, from the tree's own lists.
    let inputs = input_exts(&matrix_text);
    let targets: Vec<String> = str_list(&lib_text, "TARGET_EXTS");
    let image_reads = str_list(&imgconv_text, "READ_EXTS");
    let mut audio_reads = str_list(&matrix_text, "AUDIO_DECODES");
    audio_reads.extend(str_list(&matrix_text, "AUDIO_BY_CODEC"));
    let video_reads = str_list(&matrix_text, "VIDEO_DECODES");
    let mesh_reads = str_list(&matrix_text, "MESH_READS");
    let draw_reads = str_list(&matrix_text, "DRAWING_READS");
    if inputs.is_empty() || targets.is_empty() || image_reads.is_empty() {
        eprintln!("caps: could not read INPUT_EXTS, TARGET_EXTS or READ_EXTS from the tree");
        return 2;
    }

    let readable: BTreeSet<String> = inputs
        .iter()
        .filter(|(ext, kind)| {
            image_reads.contains(ext)
                || audio_reads.contains(ext)
                || video_reads.contains(ext)
                || mesh_reads.contains(ext)
                || draw_reads.contains(ext)
                || DOC_KINDS.contains(&kind.as_str())
        })
        .map(|(ext, _)| canonical(ext))
        .collect();
    let unreadable: Vec<String> = inputs
        .iter()
        .map(|(ext, _)| ext.clone())
        .filter(|ext| !readable.contains(&canonical(ext)))
        .collect();

    // The row set the tree implies.
    let mut derived: BTreeSet<String> = BTreeSet::new();
    for format in &readable {
        derived.insert(format!("{format}/read"));
    }
    for t in &targets {
        derived.insert(format!("{}/write", canonical(t)));
    }

    let rows = match read_rows(&root.join(ROWS)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("caps: {e}");
            return 2;
        }
    };
    let no_fixture = match read_ids(&root.join(NO_FIXTURE)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("caps: {e}");
            return 2;
        }
    };
    let unread = match read_unread(&root.join(UNREAD)) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("caps: {e}");
            return 2;
        }
    };

    let mut failures: Vec<String> = Vec::new();
    let declared: BTreeSet<String> = rows.iter().map(|r| r.id.clone()).collect();
    for id in derived.difference(&declared) {
        failures.push(format!(
            "row `{id}`: the tree has this format and direction, and {ROWS} does not"
        ));
    }
    for id in declared.difference(&derived) {
        failures.push(format!(
            "row `{id}`: {ROWS} declares it and the tree has no such format and direction"
        ));
    }

    let sources = sources(&root);
    let mut with_corpus = 0usize;
    let mut with_reference = 0usize;
    for row in &rows {
        if !derived.contains(&row.id) {
            continue;
        }
        // The inverse is the tree's, not the row's.
        let inverse = row.inverse();
        let has_inverse = derived.contains(&inverse);
        if has_inverse && row.roundtrip == "-" {
            failures.push(format!(
                "row `{}`: says there is no roundtrip, and `{inverse}` exists",
                row.id
            ));
        }
        if !has_inverse && row.roundtrip != "-" {
            failures.push(format!(
                "row `{}`: says the roundtrip is `{}`, and `{inverse}` does not exist",
                row.id, row.roundtrip
            ));
        }
        // A reference tool has to be named somewhere in the tree.
        for tool in &row.reference {
            let named = sources
                .iter()
                .any(|(_, text)| text.contains(tool.as_str()));
            if !named {
                failures.push(format!(
                    "row `{}`: names the reference `{tool}`, and nothing in the tree mentions it",
                    row.id
                ));
            }
        }
        if !row.reference.is_empty() {
            with_reference += 1;
        }
        if !corpus(&root, &row.format).is_empty() {
            with_corpus += 1;
        }
    }

    // The rows with nothing to generate from.
    let without: BTreeSet<String> = rows
        .iter()
        .filter(|r| corpus(&root, &r.format).is_empty())
        .map(|r| r.id.clone())
        .collect();
    let declared_without: BTreeSet<String> = no_fixture.iter().cloned().collect();
    for id in without.difference(&declared_without) {
        failures.push(format!(
            "row `{id}`: has no fixture, and {NO_FIXTURE} does not say so"
        ));
    }
    for id in declared_without.difference(&without) {
        failures.push(format!(
            "row `{id}`: {NO_FIXTURE} says it has no fixture, and the tree has one"
        ));
    }
    if no_fixture.len() > NO_FIXTURE_CEILING {
        failures.push(format!(
            "{} rows with no fixture, and the ceiling is {NO_FIXTURE_CEILING}: a format arrived with no sample",
            no_fixture.len()
        ));
    }

    // The formats the build names and cannot read.
    let unread_derived: BTreeSet<String> = unreadable.iter().cloned().collect();
    let unread_declared: BTreeSet<String> = unread.iter().map(|(e, _)| e.clone()).collect();
    for ext in unread_derived.difference(&unread_declared) {
        failures.push(format!(
            "extension `{ext}`: in INPUT_EXTS with no reader, and {UNREAD} does not say so"
        ));
    }
    for ext in unread_declared.difference(&unread_derived) {
        failures.push(format!(
            "extension `{ext}`: {UNREAD} says it cannot be read, and the tree reads it"
        ));
    }
    if unread.len() > UNREAD_CEILING {
        failures.push(format!(
            "{} unread extensions, and the ceiling is {UNREAD_CEILING}: a format with no reader arrived",
            unread.len()
        ));
    }

    let reads = rows.iter().filter(|r| r.direction == "read").count();
    let writes = rows.iter().filter(|r| r.direction == "write").count();
    let by_kind: BTreeMap<&str, usize> = UNREAD_KINDS
        .iter()
        .map(|k| (*k, unread.iter().filter(|(_, kk)| kk == k).count()))
        .collect();
    println!(
        "caps: {} rows ({reads} read, {writes} write) from {} input extensions and {} targets; \
         {with_reference} name a reference, {with_corpus} have a corpus",
        rows.len(),
        inputs.len(),
        targets.len()
    );
    let formats_without: BTreeSet<&str> = no_fixture
        .iter()
        .filter_map(|id| id.split('/').next())
        .collect();
    println!(
        "caps: {} rows have no fixture ({} formats with zero coverage), ceiling {NO_FIXTURE_CEILING}",
        no_fixture.len(),
        formats_without.len()
    );
    println!(
        "caps: {} extensions in INPUT_EXTS with no reader ({}), ceiling {UNREAD_CEILING}",
        unread.len(),
        by_kind
            .iter()
            .map(|(k, n)| format!("{n} {k}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if failures.is_empty() {
        println!("caps: 0 failures");
        return 0;
    }
    for f in &failures {
        println!("caps: {f}");
    }
    println!("caps: {} failure(s)", failures.len());
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRIX: &str = "\
pub const INPUT_EXTS: &[(&str, &str)] = &[
    (\"png\", \"image\"),
    (\"jpg\", \"image\"),
    (\"docx\", \"docx\"),
    (\"dwg\", \"drawing\"),
];
const IMAGE_TARGETS: &[&str] = &[\"png\", \"jpg\"];
pub const AUDIO_DECODES: &[&str] = &[\"wav\", \"flac\"];
";

    /// The pair parser reads both strings of a pair, not the first one twice.
    #[test]
    fn input_exts_reads_the_pair() {
        assert_eq!(
            input_exts(MATRIX),
            vec![
                ("png".to_string(), "image".to_string()),
                ("jpg".to_string(), "image".to_string()),
                ("docx".to_string(), "docx".to_string()),
                ("dwg".to_string(), "drawing".to_string()),
            ]
        );
    }

    /// A string list stops at its own bracket: the list after it is not part of
    /// it. This is how `IMAGE_TARGETS` would otherwise absorb `AUDIO_DECODES`.
    #[test]
    fn a_string_list_ends_at_its_own_bracket() {
        assert_eq!(
            str_list(MATRIX, "IMAGE_TARGETS"),
            vec!["png".to_string(), "jpg".to_string()]
        );
        assert_eq!(
            str_list(MATRIX, "AUDIO_DECODES"),
            vec!["wav".to_string(), "flac".to_string()]
        );
        assert!(str_list(MATRIX, "NOT_THERE").is_empty());
    }

    /// A row is a format, not a spelling: `jpg` and `jpeg` are one row, and a
    /// name that is not an alias is itself.
    #[test]
    fn an_alias_is_the_same_row() {
        assert_eq!(canonical("jpg"), "jpeg");
        assert_eq!(canonical("markdown"), "md");
        assert_eq!(canonical("pdf"), "pdf");
        assert_eq!(canonical("dwg"), "dwg");
    }
}
