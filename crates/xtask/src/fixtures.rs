//! A declared format with no real fixture is a format nobody has ever opened.
//!
//! The tree says which formats it opens and writes in two lists (`INPUT_EXTS` in
//! `src/matrix.rs` and `TARGET_EXTS` in `src/lib.rs`). A format on either list
//! is an offer to the person using the build. An offer with no file behind it is
//! code that has never been run on its own format, and at the size this tree is
//! headed for, "never run" is the whole of the risk.
//!
//! ## What counts as declared
//!
//! A **format**, not a row, and not an extension spelling. The format set is
//! derived from the tree and nothing here is written down twice:
//!
//! - the names come from `INPUT_EXTS` and `TARGET_EXTS`;
//! - a name is a spelling, so `jpg`/`jpeg` and `tif`/`tiff` are one format, and
//!   the alias map is read out of `canon_ext` in `src/lib.rs` rather than copied;
//! - an input with no reader is not declared *here*. It is a name with no code
//!   behind it: `gates/caps/declared-but-unread.tsv` is where it lives, and its
//!   fixture arrives with the reader that needs it. The count is printed beside
//!   the number so the exclusion is visible on every run.
//!
//! ## What counts as a real fixture
//!
//! A file under `fixtures/` whose extension names the format, and which passes
//! all four of these:
//!
//! 1. **git has it.** A file that exists only in the working tree is a test that
//!    passes on one machine. `git ls-files` decides, not the directory walk.
//! 2. **its bytes are the recorded bytes.** The path is a line in
//!    `fixtures/SHA256SUMS` and the digest of the file on disk is the one the
//!    line holds. The record already exists and the suite already checks it
//!    (`tests/fixtures_are_what_was_committed.rs`); a format whose only sample
//!    is unrecorded has a sample that a checkout can rewrite without anything
//!    noticing.
//! 3. **it is a sample and not a placeholder.** At least `MIN_SAMPLE` bytes.
//!    The smallest real sample in the tree is 53 bytes, so the floor filters a
//!    file somebody `touch`ed and does not judge how much content a format
//!    needs.
//! 4. **the bytes name the format**, when the tree's own table can name it from
//!    bytes. `sigha_kinds::sniff` is the table the sniffer, the matrix and the
//!    fuzz corpus already read, so the check is the build's own answer to "what
//!    is this file" and not a second magic table. A zip document is named by
//!    the part names `ZIP_PARTS` holds. A format the table cannot name from
//!    bytes (`csv`, `txt`, `obj`, `gltf`, `dxf`, ...) is counted by extension
//!    alone, and the number of formats counted that way is printed on every run.
//!
//! What this gate does **not** decide: whether a test opens the file. That is a
//! different question with a weaker signal (a path can be built at run time and
//! a corpus can be a directory scan), and the number of covered formats whose
//! sample no source names is printed beside the rest for the next patch.
//!
//! ## The list, and the ceiling
//!
//! `gates/fixtures/no-real-fixture.tsv` holds the declared formats that have no
//! real fixture, one line each with the reason. It is checked in both
//! directions: a format with no real fixture and no row fails, and a row whose
//! format gained one fails. The count has a ceiling, so the list can shrink and
//! cannot grow: a format arrives with a sample, or it arrives with a row
//! somebody wrote on purpose.
//!
//! A zero measurement is a failure, not a pass. Zero declared formats, zero
//! files under `fixtures/`, zero lines in the record or an empty alias map all
//! mean this command read nothing, and a check that read nothing has not
//! checked anything.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const LIST: &str = "gates/fixtures/no-real-fixture.tsv";
const MANIFEST: &str = "fixtures/SHA256SUMS";
const FIXTURES: &str = "fixtures";
const MATRIX: &str = "src/matrix.rs";
const LIB: &str = "src/lib.rs";
const IMGCONV: &str = "src/imgconv.rs";
/// The capabilities matrix, when this tree has it. Its format set is derived
/// from the same two lists, and the two derivations are checked against each
/// other rather than trusted to agree.
const CAPS_ROWS: &str = "gates/caps/rows.tsv";

/// A sample shorter than this is a placeholder. The smallest real sample in the
/// tree is 53 bytes (an m3u8 playlist), so this is below it on purpose.
const MIN_SAMPLE: u64 = 16;

/// A ceiling, not a pin: the number of declared formats with no real fixture
/// may fall and may not rise.
const CEILING: usize = 15;

/// Why a declared format has no real fixture. The reasons are closed: a row
/// with any other word is a failure, so the list cannot describe a gap in a
/// way nothing checks.
const REASONS: [&str; 6] = [
    "absent",
    "untracked",
    "unrecorded",
    "changed",
    "short",
    "wrong-bytes",
];

/// The document kinds whose formats this build reads, from `kind_of` in
/// `src/matrix.rs`. The `office` kind is not in this list: it is named and
/// refused. This is the same predicate `crates/xtask/src/caps.rs` derives its
/// rows with, and `caps_rows` below fails when the two disagree.
const DOC_KINDS: [&str; 12] = [
    "docx", "odt", "epub", "xlsx", "pptx", "pdf", "md", "rtf", "csv", "tsv", "html", "txt",
];

/// The string list a `const NAME: &[&str] = &[ ... ]` holds. The `:` in the
/// needle is what keeps a doc comment that mentions the name from being read as
/// the declaration.
fn str_list(text: &str, name: &str) -> Vec<String> {
    let needle = format!("const {name}:");
    let Some(at) = text.find(&needle) else {
        return Vec::new();
    };
    let Some(open) = text[at..].find("= &[") else {
        return Vec::new();
    };
    let rest = &text[at + open + 4..];
    let Some(close) = rest.find(']') else {
        return Vec::new();
    };
    quoted(&rest.as_bytes()[..close])
}

/// The `(ext, kind)` pairs of `INPUT_EXTS`.
fn input_exts(text: &str) -> Vec<(String, String)> {
    let needle = "const INPUT_EXTS:";
    let Some(at) = text.find(needle) else {
        return Vec::new();
    };
    let Some(open) = text[at..].find("= &[") else {
        return Vec::new();
    };
    let rest = &text[at + open + 4..];
    let Some(close) = rest.find("];") else {
        return Vec::new();
    };
    let body = &rest[..close];
    let mut out = Vec::new();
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

/// Every quoted string in a slice of source.
fn quoted(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    let mut rest = text.as_ref();
    while let Some(i) = rest.find('"') {
        let after = &rest[i + 1..];
        let Some(j) = after.find('"') else { break };
        out.push(after[..j].to_string());
        rest = &after[j + 1..];
    }
    out
}

/// The alias map, read out of `canon_ext` in `src/lib.rs`: every arm that maps
/// one quoted name to another. A hand-written copy of this map is the drift
/// this command exists to stop, so it is parsed rather than written again.
fn aliases(text: &str) -> BTreeMap<String, String> {
    let Some(at) = text.find("fn canon_ext") else {
        return BTreeMap::new();
    };
    let rest = &text[at..];
    let Some(close) = rest.find("\n}") else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for line in rest[..close].lines() {
        let line = line.trim();
        let Some(arrow) = line.find("=>") else { continue };
        let left = quoted(&line.as_bytes()[..arrow]);
        let right = quoted(&line.as_bytes()[arrow..]);
        // An arm can name several spellings: `"markdown" | "mdown" => "md"`.
        // Every one of them is the same format.
        if let Some(b) = right.first() {
            for a in left {
                out.insert(a, b.clone());
            }
        }
    }
    out
}

/// A format is a format, not a spelling: `jpeg` is `jpg` under the tree's own
/// map.
fn canonical(map: &BTreeMap<String, String>, ext: &str) -> String {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    map.get(&ext).cloned().unwrap_or(ext)
}

/// Every file under `fixtures/`, sorted so a run is reproducible.
fn every_fixture(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.join(FIXTURES)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The paths git has, from the index. `git ls-files` and not the directory
/// walk: a fixture that only exists on the machine that made it is a test that
/// passes there and nowhere else.
fn tracked(root: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let out = Command::new("git")
        .args(["ls-files", "-z", "--", FIXTURES])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// The record of the fixture bytes: `path -> digest`.
fn recorded(root: &Path) -> Result<BTreeMap<PathBuf, String>, String> {
    let path = root.join(MANIFEST);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash, path)) = line.split_once("  ") else {
            return Err(format!(
                "{}: a line is not `<sha256>  <path>`: {line}",
                path.display()
            ));
        };
        out.insert(PathBuf::from(path), hash.to_string());
    }
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the bytes name this format, from the tree's own table. `None` when
/// the table cannot say, and then the extension is the only evidence there is.
///
/// A signature is a family, not a row: matroska audio (`mka`) and matroska
/// video (`mkv`) are two rows over one signature, and the first row in the
/// table wins the walk. So the test is that the sniffed row has the same
/// signature as the format's row, not that it is the same row.
///
/// `None` when the sniffed bytes fit no row at all. A file the table cannot
/// name is not a file proven to be something else: an MP3 behind an ID3v2 tag
/// is the case that matters, and it is counted rather than failed.
fn bytes_name(bytes: &[u8], format: &str) -> Option<bool> {
    if let Some(kind) = sigha_kinds::by_ext(format)
        && kind.identifiable()
    {
        return sigha_kinds::sniff(past_tag(bytes)).map(|named| named.magic == kind.magic);
    }
    // A zip document is named by the part names inside it, which the table
    // holds as data for exactly this reason.
    if let Some((part, _, _)) = sigha_kinds::ZIP_PARTS
        .iter()
        .find(|(_, ext, _)| *ext == format)
    {
        return Some(contains(bytes, part.as_bytes()));
    }
    None
}

/// A file can carry an ID3v2 tag in front of its own bytes, and the tag header
/// states its length in four seven-bit bytes, so the format starts after it.
/// The same rule as `mpeg_audio_frame` in `src/sniff.rs`: a tagged MP3 is an
/// MP3, and the table is applied to the frame rather than to the tag.
fn past_tag(b: &[u8]) -> &[u8] {
    if !b.starts_with(b"ID3") {
        return b;
    }
    let Some(tag) = b.get(6..10) else {
        return b;
    };
    if tag.iter().any(|byte| byte & 0x80 != 0) {
        return b;
    }
    let size =
        (tag[0] as usize) << 21 | (tag[1] as usize) << 14 | (tag[2] as usize) << 7 | tag[3] as usize;
    b.get(10 + size..).unwrap_or(b)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Why this file is not a real fixture, or `None` when it is one.
fn verdict(path: &Path, root: &Path, format: &str, tracked: &BTreeSet<PathBuf>, recorded: &BTreeMap<PathBuf, String>) -> Option<&'static str> {
    let rel = path.strip_prefix(root).unwrap_or(path).to_path_buf();
    if !tracked.contains(&rel) {
        return Some("untracked");
    }
    let Some(hash) = recorded.get(&rel) else {
        return Some("unrecorded");
    };
    let Ok(bytes) = std::fs::read(path) else {
        return Some("unrecorded");
    };
    if hex(&sigha_base::hash::sha2::sha256(&bytes)) != *hash {
        return Some("changed");
    }
    if (bytes.len() as u64) < MIN_SAMPLE {
        return Some("short");
    }
    match bytes_name(&bytes, format) {
        Some(true) | None => None,
        Some(false) => Some("wrong-bytes"),
    }
}

/// The source text of everything that runs, for the "does anything name it"
/// count. Comments are included: a name in a comment beside the test is still a
/// claim a person made, and this number is printed, not enforced.
fn sources(root: &Path) -> String {
    let mut out = String::new();
    let mut stack = vec![root.join("src"), root.join("crates"), root.join("tests")];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some("rs")
                && let Ok(t) = std::fs::read_to_string(&p)
            {
                out.push_str(&t);
                out.push('\n');
            }
        }
    }
    out
}

fn named(path: &Path, root: &Path, sources: &str) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let parent = rel.parent().and_then(|p| p.to_str()).unwrap_or("");
    (!name.is_empty() && sources.contains(name))
        || sources.contains(&rel.display().to_string())
        || (!parent.is_empty() && sources.contains(parent))
}

/// The format set the capabilities matrix declares, when this tree has one.
fn caps_formats(root: &Path, map: &BTreeMap<String, String>) -> Option<BTreeSet<String>> {
    let text = std::fs::read_to_string(root.join(CAPS_ROWS)).ok()?;
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(id) = line.split('\t').next() else {
            continue;
        };
        if let Some((format, _)) = id.split_once('/') {
            out.insert(canonical(map, format));
        }
    }
    Some(out)
}

/// The rows of the list file: `format<TAB>reason`.
fn read_list(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 2 || !REASONS.contains(&f[1]) {
            return Err(format!(
                "{}:{}: a row is `<format><TAB><reason>`, and the reasons are {}; this line is `{line}`",
                path.display(),
                n + 1,
                REASONS.join(", ")
            ));
        }
        out.insert(f[0].to_string(), f[1].to_string());
    }
    Ok(out)
}

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut explain = false;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check = true,
            "--explain" => explain = true,
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(d) => root = PathBuf::from(d),
                    None => {
                        eprintln!("fixtures: --root needs a directory");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("fixtures: unknown argument `{other}`");
                eprintln!("usage: cargo xtask fixtures [--check] [--explain] [--root DIR]");
                return 2;
            }
        }
        i += 1;
    }

    let matrix_text = match std::fs::read_to_string(root.join(MATRIX)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fixtures: {MATRIX}: {e}");
            return 2;
        }
    };
    let lib_text = match std::fs::read_to_string(root.join(LIB)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fixtures: {LIB}: {e}");
            return 2;
        }
    };
    let imgconv_text = match std::fs::read_to_string(root.join(IMGCONV)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fixtures: {IMGCONV}: {e}");
            return 2;
        }
    };

    let map = aliases(&lib_text);
    let inputs = input_exts(&matrix_text);
    let targets: Vec<String> = str_list(&lib_text, "TARGET_EXTS");
    let image_reads = str_list(&imgconv_text, "READ_EXTS");
    let mut audio_reads = str_list(&matrix_text, "AUDIO_DECODES");
    audio_reads.extend(str_list(&matrix_text, "AUDIO_BY_CODEC"));
    let video_reads = str_list(&matrix_text, "VIDEO_DECODES");
    let mesh_reads = str_list(&matrix_text, "MESH_READS");
    let draw_reads = str_list(&matrix_text, "DRAWING_READS");

    let mut failures: Vec<String> = Vec::new();
    // A zero measurement is a failure: a parse that read nothing has not
    // checked anything, and silence would read as a pass.
    if map.is_empty() {
        failures.push(format!(
            "{LIB}: no alias map was read out of `canon_ext`, so every format is compared under its own spelling"
        ));
    }
    for (what, empty) in [
        ("INPUT_EXTS", inputs.is_empty()),
        ("TARGET_EXTS", targets.is_empty()),
        ("READ_EXTS", image_reads.is_empty()),
    ] {
        if empty {
            failures.push(format!(
                "the tree's {what} read as empty, so no format was declared"
            ));
        }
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
        .map(|(ext, _)| canonical(&map, ext))
        .collect();
    let declared_inputs: BTreeSet<String> = inputs.iter().map(|(e, _)| e.clone()).collect();
    let unread: BTreeSet<String> = declared_inputs
        .iter()
        .filter(|ext| !readable.contains(&canonical(&map, ext)))
        .map(|ext| canonical(&map, ext))
        .collect();
    let written: BTreeSet<String> = targets.iter().map(|t| canonical(&map, t)).collect();
    let declared: BTreeSet<String> = readable.union(&written).cloned().collect();

    if let Some(caps) = caps_formats(&root, &map) {
        for format in caps.difference(&declared) {
            failures.push(format!(
                "`{format}`: {CAPS_ROWS} has a row for it, and {MATRIX} and {LIB} declare no such format"
            ));
        }
        for format in declared.difference(&caps) {
            failures.push(format!(
                "`{format}`: {MATRIX} and {LIB} declare it, and {CAPS_ROWS} has no row for it"
            ));
        }
    }

    let list_path = root.join(LIST);
    let list = match read_list(&list_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("fixtures: {e}");
            return 2;
        }
    };
    let tracked = match tracked(&root) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fixtures: {e}");
            return 2;
        }
    };
    let recorded = match recorded(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("fixtures: {e}");
            return 2;
        }
    };
    if recorded.is_empty() {
        failures.push(format!(
            "{MANIFEST} read as empty, so no fixture's bytes are recorded"
        ));
    }

    let files = every_fixture(&root);
    if files.is_empty() {
        failures.push(format!(
            "no file was found under {FIXTURES}, so nothing was checked"
        ));
    }
    let sources = sources(&root);

    let mut by_format: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in &files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| canonical(&map, e))
            .unwrap_or_default();
        by_format.entry(ext).or_default().push(path.clone());
    }

    let mut real: BTreeSet<String> = BTreeSet::new();
    let mut by_bytes = 0usize;
    let mut by_extension = 0usize;
    let mut unnamed: Vec<String> = Vec::new();
    let mut unopened: Vec<String> = Vec::new();
    let mut gaps: BTreeMap<String, String> = BTreeMap::new();
    for format in &declared {
        let candidates = by_format.get(format).cloned().unwrap_or_default();
        let mut found: Vec<&PathBuf> = Vec::new();
        let mut why: Option<&'static str> = None;
        for path in &candidates {
            match verdict(path, &root, format, &tracked, &recorded) {
                None => found.push(path),
                Some(reason) => {
                    // The first reason a candidate failed is the one reported;
                    // a format whose every candidate fails reports the first.
                    if why.is_none() {
                        why = Some(reason);
                    }
                }
            }
        }
        if explain {
            let verdicts: Vec<String> = candidates
                .iter()
                .map(|p| {
                    let v = verdict(p, &root, format, &tracked, &recorded);
                    format!(
                        "{}: {}",
                        p.strip_prefix(&root).unwrap_or(p).display(),
                        v.unwrap_or("real")
                    )
                })
                .collect();
            println!(
                "fixtures: {format}: {} candidate(s){}",
                candidates.len(),
                if verdicts.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", verdicts.join("; "))
                }
            );
        }
        if found.is_empty() {
            gaps.insert(format.clone(), why.unwrap_or("absent").to_string());
            continue;
        }
        real.insert(format.clone());
        match bytes_name(&std::fs::read(found[0]).unwrap_or_default(), format) {
            Some(true) => by_bytes += 1,
            None => {
                by_extension += 1;
                unnamed.push(format.clone());
            }
            Some(false) => by_extension += 1,
        }
        if !found.iter().any(|p| named(p, &root, &sources)) {
            unopened.push(format.clone());
        }
    }

    // Both directions, and the ceiling.
    for (format, reason) in &gaps {
        match list.get(format) {
            Some(row) => {
                if row != reason {
                    failures.push(format!(
                        "`{format}`: {LIST} says `{row}` and the tree says `{reason}`"
                    ));
                }
            }
            None => failures.push(format!(
                "`{format}`: declared and has no real fixture ({reason}), and {LIST} does not say so"
            )),
        }
    }
    for format in list.keys() {
        if !declared.contains(format) {
            failures.push(format!(
                "`{format}`: {LIST} names it and {MATRIX} and {LIB} do not declare it"
            ));
        } else if real.contains(format) {
            failures.push(format!(
                "`{format}`: {LIST} says it has no real fixture, and the tree has one"
            ));
        }
    }
    if list.len() > CEILING {
        failures.push(format!(
            "{} declared formats with no real fixture, and the ceiling is {CEILING}: a format arrived with no sample",
            list.len()
        ));
    }

    let both = readable.intersection(&written).count();
    println!(
        "fixtures: {} declared formats ({} with a reader, {} written, {both} both) from {} input extensions and {} targets; {} have a real fixture",
        declared.len(),
        readable.len(),
        written.len(),
        inputs.len(),
        targets.len(),
        real.len(),
    );
    println!(
        "fixtures: {by_bytes} of the {} are named by their bytes, {by_extension} by extension alone; the table cannot name these from bytes: {}",
        real.len(),
        if unnamed.is_empty() {
            "none".to_string()
        } else {
            unnamed.join(", ")
        }
    );
    println!(
        "fixtures: {} files under {FIXTURES}/ ({} tracked, {} recorded, {} with a digest that disagrees)",
        files.len(),
        files
            .iter()
            .filter(|p| tracked.contains(&p.strip_prefix(&root).unwrap_or(p).to_path_buf()))
            .count(),
        files
            .iter()
            .filter(|p| recorded.contains_key(&p.strip_prefix(&root).unwrap_or(p).to_path_buf()))
            .count(),
        files
            .iter()
            .filter(|p| {
                let rel = p.strip_prefix(&root).unwrap_or(p).to_path_buf();
                match (recorded.get(&rel), std::fs::read(p)) {
                    (Some(h), Ok(b)) => hex(&sigha_base::hash::sha2::sha256(&b)) != *h,
                    _ => false,
                }
            })
            .count(),
    );
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for reason in &gaps {
        *reasons.entry(reason.1.as_str()).or_insert(0) += 1;
    }
    println!(
        "fixtures: {} declared formats have no real fixture ({}), ceiling {CEILING}; {} unread extensions are named and not counted",
        gaps.len(),
        if reasons.is_empty() {
            "none".to_string()
        } else {
            reasons
                .iter()
                .map(|(r, n)| format!("{n} {r}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
        unread.len(),
    );
    println!(
        "fixtures: {} of {} covered formats have a sample no source names: {}",
        unopened.len(),
        real.len(),
        if unopened.is_empty() {
            "none".to_string()
        } else {
            unopened.join(", ")
        }
    );

    if failures.is_empty() {
        println!("fixtures: 0 failures");
        return 0;
    }
    for f in &failures {
        println!("fixtures: {f}");
    }
    println!("fixtures: {} failure(s)", failures.len());
    // `--check` is the mode a workflow runs; a run without it prints the same
    // verdict, because there is nothing here to write. The flag exists so the
    // wiring check can see that this command has one.
    let _ = check;
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRIX: &str = "\
/// `const TARGET_EXTS:` in a comment is not the declaration.
pub const INPUT_EXTS: &[(&str, &str)] = &[
    (\"png\", \"image\"),
    (\"jpeg\", \"image\"),
    (\"docx\", \"docx\"),
    (\"dwg\", \"drawing\"),
];
pub const AUDIO_DECODES: &[&str] = &[\"wav\", \"flac\"];
";

    const LIB: &str = "\
pub const TARGET_EXTS: &[&str] = &[\"png\", \"jpg\"];
pub(crate) fn canon_ext(e: &str) -> &str {
    match e {
        \"jpeg\" => \"jpg\",
        \"tif\" => \"tiff\",
        other => other,
    }
}
";

    /// The pair parser reads both strings of a pair, not the first one twice.
    #[test]
    fn input_exts_reads_the_pair() {
        assert_eq!(
            input_exts(MATRIX),
            vec![
                ("png".to_string(), "image".to_string()),
                ("jpeg".to_string(), "image".to_string()),
                ("docx".to_string(), "docx".to_string()),
                ("dwg".to_string(), "drawing".to_string()),
            ]
        );
    }

    /// A list stops at its own bracket, and a doc comment that names the const
    /// is not the const.
    #[test]
    fn a_list_ends_at_its_own_bracket() {
        assert_eq!(
            str_list(MATRIX, "AUDIO_DECODES"),
            vec!["wav".to_string(), "flac".to_string()]
        );
        assert_eq!(
            str_list(LIB, "TARGET_EXTS"),
            vec!["png".to_string(), "jpg".to_string()]
        );
        assert!(str_list(MATRIX, "NOT_THERE").is_empty());
    }

    /// The alias map is the tree's, and a spelling that is not in it is itself.
    #[test]
    fn the_alias_map_is_read_from_the_tree() {
        let map = aliases(LIB);
        assert_eq!(canonical(&map, "jpeg"), "jpg");
        assert_eq!(canonical(&map, ".TIF"), "tiff");
        assert_eq!(canonical(&map, "png"), "png");
        assert!(canonical(&aliases(MATRIX), "jpeg") == "jpeg");
    }

    /// The bytes decide: a PNG named `.jpg` is not a jpeg, and a PNG named
    /// `.png` is.
    #[test]
    fn the_bytes_name_the_format() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
        assert_eq!(bytes_name(png, "png"), Some(true));
        assert_eq!(bytes_name(png, "jpg"), Some(false));
        // A format the table cannot name from bytes has no answer, and the
        // caller counts it by extension.
        assert_eq!(bytes_name(b"a,b,c\n", "csv"), None);
        // A zip document is named by a part name, not by the zip signature.
        let docx = b"PK\x03\x04\x14\x00\x00\x00word/document.xml";
        assert_eq!(bytes_name(docx, "docx"), Some(true));
        assert_eq!(bytes_name(b"PK\x03\x04not a word file", "docx"), Some(false));
    }

    /// A row with a reason nothing defines is a row that describes a gap in a
    /// way no check reads, so it is refused.
    #[test]
    fn a_reason_must_be_one_of_the_closed_set() {
        let dir = std::env::temp_dir().join("xtask-fixtures-reason");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("list.tsv");
        std::fs::write(&path, "png\tgone\n").unwrap();
        assert!(read_list(&path).is_err());
        std::fs::write(&path, "png\tabsent\n").unwrap();
        let rows = read_list(&path).unwrap();
        assert_eq!(rows.get("png").map(String::as_str), Some("absent"));
        let _ = std::fs::remove_file(&path);
    }
}
