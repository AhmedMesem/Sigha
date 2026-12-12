//! The real samples this build is checked against, recorded by hash and fetched
//! on demand instead of stored.
//!
//! ## The rule this command exists for
//!
//! On 12 December 2026 the owner of this tree drew the line: **the repository is
//! code**. A file a test needs from the outside world is not code, and it does
//! not go in git - not the bytes, not a copy, not "just a small one". What stays
//! in the repository is the record: one line per sample with its sha256, its
//! length, where it came from and what it is. `gates/fixtures/sources.tsv` is
//! that record, and it is the only thing about a real file that git carries.
//!
//! Two consequences, both of them the point:
//!
//! - **CI opens no real file.** The suite is unit tests over inputs built in
//!   code, so a green run says something about the code and nothing about a file
//!   nobody in that run had. A test that needed a sample and quietly skipped
//!   itself was a green light wired to nothing, and this tree no longer has one.
//! - **the real work is measured by a person, on this machine.** `--fetch`
//!   downloads every recorded sample into `fixtures/` (which git ignores) and
//!   refuses any byte that is not the recorded byte. The program is then run on
//!   those files and the numbers are reported where the work is reported: the
//!   conversation and the todo, not the repository.
//!
//! ## What the command does
//!
//! - `cargo xtask fixtures` prints the state: how many bytes of fixture git
//!   carries (the answer is zero), how many samples the record holds, which of
//!   them are on this machine with the recorded digest, and which declared
//!   formats have no recorded sample at all.
//! - `cargo xtask fixtures --fetch` downloads the ones that are missing.
//! - `cargo xtask fixtures --explain` prints a line per recorded sample.
//!
//! It is a report, not a barrier. Nothing here refuses a push, and the flags are
//! the same ones the old checker took so a muscle memory still works. The exit
//! code is 2 when the record itself cannot be read or is malformed, 1 when a
//! file that is on this machine does not match its recorded digest (a copy that
//! drifted is worth knowing about before it is measured), and 0 otherwise.
//!
//! ## Why the format list is still derived
//!
//! A sample is only interesting for a format this build claims. The declared set
//! comes from the tree and nothing here is written down twice: `INPUT_EXTS` in
//! `src/matrix.rs` and `TARGET_EXTS` in `src/lib.rs`, with the alias map read out
//! of `canon_ext` so `jpg`/`jpeg` are one format. A format with no recorded
//! sample is printed by name on every run, because a format nobody has a real
//! file for is the gap worth seeing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The record: `<sha256> <TAB> <bytes> <TAB> <path> <TAB> <url> <TAB> <what it is>`.
const RECORD: &str = "gates/fixtures/sources.tsv";
/// Where `--fetch` puts the samples. Ignored by git; see `.gitignore`.
const FIXTURES: &str = "fixtures";
const MATRIX: &str = "src/matrix.rs";
const LIB: &str = "src/lib.rs";
const IMGCONV: &str = "src/imgconv.rs";

/// The document kinds whose formats this build reads, from `kind_of` in
/// `src/matrix.rs`. The `office` kind is not in this list: it is named and
/// refused.
const DOC_KINDS: [&str; 12] =
    ["docx", "odt", "epub", "xlsx", "pptx", "pdf", "md", "rtf", "csv", "tsv", "html", "txt"];

/// One recorded sample.
struct Sample {
    sha256: String,
    bytes: u64,
    path: PathBuf,
    url: String,
    what: String,
}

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
/// one quoted name to another. A hand-written copy of this map is the drift this
/// command exists to stop, so it is parsed rather than written again.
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
        if let Some(b) = right.first() {
            for a in left {
                out.insert(a, b.clone());
            }
        }
    }
    out
}

/// A format is a format, not a spelling: `jpeg` is `jpg` under the tree's own map.
fn canonical(map: &BTreeMap<String, String>, ext: &str) -> String {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    map.get(&ext).cloned().unwrap_or(ext)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The record, validated as it is read. A line that is not five fields, a digest
/// that is not sixty-four hex characters, a path outside `fixtures/`, a repeated
/// path or a length of zero is an error and not a row to skip: a record nothing
/// checks is a record that says whatever the last edit wanted it to say.
fn read_record(root: &Path) -> Result<Vec<Sample>, String> {
    let path = root.join(RECORD);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: Vec<Sample> = Vec::new();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 5 {
            return Err(format!(
                "{}:{}: a row is `<sha256><TAB><bytes><TAB><path><TAB><url><TAB><what it is>`, and this line has {} field(s)",
                path.display(),
                n + 1,
                f.len()
            ));
        }
        let (sha, bytes, rel, url, what) = (f[0].trim(), f[1].trim(), f[2].trim(), f[3].trim(), f[4].trim());
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("{}:{}: `{sha}` is not a sha256 in sixty-four hex characters", path.display(), n + 1));
        }
        let Ok(bytes) = bytes.parse::<u64>() else {
            return Err(format!("{}:{}: `{bytes}` is not a byte count", path.display(), n + 1));
        };
        if bytes == 0 {
            return Err(format!("{}:{}: a zero-byte sample is not a sample", path.display(), n + 1));
        }
        let rel = PathBuf::from(rel);
        if !rel.starts_with(FIXTURES) {
            return Err(format!(
                "{}:{}: `{}` is not under {FIXTURES}/, and that is the only place --fetch writes",
                path.display(),
                n + 1,
                rel.display()
            ));
        }
        if !url.starts_with("https://") && !url.starts_with("http://") && !url.starts_with("built:") {
            return Err(format!(
                "{}:{}: `{url}` is neither an http(s) address nor a `built:<recipe>` source",
                path.display(),
                n + 1
            ));
        }
        if !seen.insert(rel.clone()) {
            return Err(format!("{}:{}: `{}` is recorded twice", path.display(), n + 1, rel.display()));
        }
        out.push(Sample {
            sha256: sha.to_ascii_lowercase(),
            bytes,
            path: rel,
            url: url.to_string(),
            what: what.to_string(),
        });
    }
    Ok(out)
}

/// The bytes of a file on this machine, as a sha256, or `None` when it is not
/// there.
fn digest_of(path: &Path) -> Option<(String, u64)> {
    let bytes = std::fs::read(path).ok()?;
    Some((hex(&sigha_base::hash::sha2::sha256(&bytes)), bytes.len() as u64))
}

/// The files git has under `fixtures/`, with their sizes, from the index.
///
/// This is the number the rule is about, and it is printed on every run rather
/// than enforced: the repository carries no fixture bytes, and a run that says
/// `0` is a run where that is still true.
fn tracked(root: &Path) -> Result<Vec<(PathBuf, u64)>, String> {
    let out = Command::new("git")
        .args(["ls-files", "-s", "-z", "--", FIXTURES])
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
    let mut files = Vec::new();
    for entry in String::from_utf8_lossy(&out.stdout).split('\0').filter(|s| !s.is_empty()) {
        // `<mode> <object> <stage>\t<path>`
        let Some((_, path)) = entry.split_once('\t') else { continue };
        let size = std::fs::metadata(root.join(path)).map(|m| m.len()).unwrap_or(0);
        files.push((PathBuf::from(path), size));
    }
    Ok(files)
}

/// Fetch one sample into place and hold it to its recorded digest. The download
/// is a command a person could have typed; it is printed whether it worked or
/// not, so a failure leaves the exact line to run by hand.
fn fetch_one(root: &Path, s: &Sample) -> Result<(), String> {
    let dest = root.join(&s.path);
    if let Some(parent) = dest.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return Err(format!("{}: {e}", parent.display()));
    }
    let curl = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--output"])
        .arg(&dest)
        .arg(&s.url)
        .status();
    let got = match curl {
        Ok(st) if st.success() => true,
        Ok(_) => false,
        Err(_) => {
            // No curl: wget takes the same two arguments.
            match Command::new("wget").args(["--quiet", "--output-document"]).arg(&dest).arg(&s.url).status() {
                Ok(st) => st.success(),
                Err(e) => {
                    return Err(format!(
                        "no curl and no wget ({e}): fetch {} yourself from {} and check it is {} ({} bytes)",
                        s.path.display(),
                        s.url,
                        s.sha256,
                        s.bytes
                    ));
                }
            }
        }
    };
    if !got {
        let _ = std::fs::remove_file(&dest);
        return Err(format!(
            "{}: the download failed; run `curl -fL -o {} {}` and check the sha256 is {}",
            s.path.display(),
            s.path.display(),
            s.url,
            s.sha256
        ));
    }
    match digest_of(&dest) {
        Some((sha, bytes)) if sha == s.sha256 && bytes == s.bytes => Ok(()),
        Some((sha, bytes)) => {
            let _ = std::fs::remove_file(&dest);
            Err(format!(
                "{}: {} bytes with sha256 {sha}, and the record says {} bytes with {}; the copy was removed",
                s.path.display(),
                bytes,
                s.bytes,
                s.sha256
            ))
        }
        None => Err(format!("{}: fetched and then unreadable", s.path.display())),
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut fetch = false;
    let mut explain = false;
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            // Accepted because every habit and every note in this tree says
            // `--check`. There is nothing to check: the report below is the same
            // report, and no exit code from here refuses a push.
            "--check" => {}
            "--fetch" => fetch = true,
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
                eprintln!("usage: cargo xtask fixtures [--fetch] [--explain] [--check] [--root DIR]");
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

    let record = match read_record(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("fixtures: {e}");
            return 2;
        }
    };

    // A zero measurement is printed as a zero, not read as a pass: a parse that
    // found nothing has not checked anything, and silence would read as though
    // it had.
    if map.is_empty() || inputs.is_empty() || targets.is_empty() || image_reads.is_empty() {
        eprintln!(
            "fixtures: the tree's own lists did not parse (alias map {}, INPUT_EXTS {}, TARGET_EXTS {}, READ_EXTS {}), so the format coverage below is empty",
            map.len(),
            inputs.len(),
            targets.len(),
            image_reads.len()
        );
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
        .map(|(ext, _)| canonical(&map, ext))
        .collect();
    let written: BTreeSet<String> = targets.iter().map(|t| canonical(&map, t)).collect();
    let declared: BTreeSet<String> = readable.union(&written).cloned().collect();

    // Which declared format each recorded sample speaks for, from its own path.
    let mut recorded_formats: BTreeSet<String> = BTreeSet::new();
    for s in &record {
        let ext = s.path.extension().and_then(|e| e.to_str()).unwrap_or("");
        recorded_formats.insert(canonical(&map, ext));
    }
    let missing: Vec<String> = declared.difference(&recorded_formats).cloned().collect();

    let tracked = match tracked(&root) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fixtures: {e}");
            return 2;
        }
    };
    let tracked_bytes: u64 = tracked.iter().map(|(_, n)| n).sum();

    let mut fetched = 0usize;
    let mut present = 0usize;
    let mut absent = 0usize;
    let mut disagreed: Vec<String> = Vec::new();
    for s in &record {
        let local = root.join(&s.path);
        if explain {
            println!(
                "fixtures: {} <- {} ({} bytes, {}, {})",
                s.path.display(),
                s.url,
                s.bytes,
                &s.sha256[..12],
                s.what
            );
        }
        if fetch && !local.exists() && s.url.starts_with("built:") {
            // A file an encoder wrote here has a recipe for a source, not an
            // address: there is nothing to download, and the line says how to
            // make it.
            println!("fixtures: {} is built, not downloaded: {}", s.path.display(), &s.url["built:".len()..]);
        } else if fetch && !local.exists() {
            match fetch_one(&root, s) {
                Ok(()) => {
                    fetched += 1;
                    println!("fixtures: fetched {} ({} bytes, digest matches)", s.path.display(), s.bytes);
                }
                Err(e) => {
                    println!("fixtures: {e}");
                    disagreed.push(s.path.display().to_string());
                }
            }
        }
        match digest_of(&local) {
            Some((sha, bytes)) if sha == s.sha256 && bytes == s.bytes => present += 1,
            Some((sha, bytes)) => {
                disagreed.push(format!("{}: {bytes} bytes with {sha}", s.path.display()));
            }
            None => absent += 1,
        }
    }

    println!(
        "fixtures: git carries {tracked_bytes} bytes of fixture in {} file(s); the rule is 0, and this line is the measurement",
        tracked.len()
    );
    let built = record.iter().filter(|s| s.url.starts_with("built:")).count();
    println!(
        "fixtures: the record holds {} sample(s) for {} of {} declared formats; {present} on this machine with the recorded digest, {absent} not fetched, {fetched} fetched now",
        record.len(),
        recorded_formats.len(),
        declared.len()
    );
    println!(
        "fixtures: of the {} recorded, {} have an address to download and {built} are built here from a recipe",
        record.len(),
        record.len() - built
    );
    if !missing.is_empty() {
        println!(
            "fixtures: {} declared format(s) have no recorded sample: {}",
            missing.len(),
            missing.join(", ")
        );
    }
    if !disagreed.is_empty() {
        for line in &disagreed {
            println!("fixtures: DISAGREES {line}");
        }
        println!("fixtures: {} copy/copies do not match the record", disagreed.len());
        return 1;
    }
    println!("fixtures: every copy on this machine matches the record");
    0
}
