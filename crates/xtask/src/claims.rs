//! `claims`: every function in the input surface says what it claims, or why it
//! has no claim to make.
//!
//! The owner's plan for the input surface has four layers: a bound or a cast
//! becomes a type first, then the `claim!` macro, then the rows a measurement
//! writes, and burhan last. This is the second layer's enforcement. A function
//! in the surface that says nothing is the state the plan exists to end, and the
//! only thing that stops it coming back is a gate that refuses the next one.
//!
//! The surface is code that takes bytes from outside: format readers and
//! writers, decoders, parsers, containers. It is written down once, below, as
//! the crates whose subject that is plus the root crate's own format files, and
//! each entry carries the reason it is in the list. UI code, demo code and build
//! tooling are not in it. `crates/lawha` is the window, `crates/xtask` is the
//! tool that runs this, `crates/burhan` is a proof checker, and `tests/`,
//! `examples/` and `benches/` are not bytes that ship. Including any of them
//! would drown the number the pin is about.
//!
//! The crate list is checked against the workspace and not against the disk:
//! every member of the root `Cargo.toml` has a row saying in or out with the
//! reason, a member with no row fails, and a row for a crate the workspace no
//! longer has fails too. A new crate with a reader in it therefore cannot
//! arrive without a decision, which is the hole a hand-kept list leaves.
//!
//! A function in the surface says one of two things. There is no third:
//!
//! - `claim!(...)`, the registry's macro, in the block of doc lines and
//!   attributes above the function or anywhere in its body. The registry is
//!   `crates/sigha-claims`; this module
//!   does not keep a second copy of it and does not check what a claim says,
//!   only that the function has one.
//! - `no-claim: <the reason>`, a doc line in the block above the function, for
//!   a function that has no claim to make yet. The reason has to be specific
//!   enough for a reader to check: "the byte count depends on the strip table
//!   which nothing validates yet" is a reason, "not done yet" is not, and the
//!   empty reason, the bare `no-claim:` and a list of placeholders are refused
//!   as no marker at all.
//!
//! A function with neither fails, and the failure names it by file and line. A
//! function carrying a marker whose reason is a placeholder fails too, because
//! a marker that states nothing is the silent function with extra words.
//!
//! The marker is the ledger on purpose. The check reads lines: it does not
//! parse the tree, does not resolve types and does not know what a claim means.
//! A whole-tree semantic scan would cost a compile of every crate on every run
//! and would still have to guess, and the guess is the thing the marker exists
//! to replace with a sentence somebody wrote.
//!
//! The count of functions with neither is pinned in `crates/xtask/src/gates.rs`
//! as `CLAIM_PIN`, measured on the commit that wrote it, and it may only go
//! down: a count above the pin is a function that arrived silent, and a count
//! below it is a pin nobody lowered, which is a ceiling rather than a ratchet.
//! Both directions fail, like `CLIPPY_PIN`.
//!
//! What the pin cannot see is a swap: delete one silent function, add another,
//! and the count is the same, so the gate stays green. A list of every function
//! by name would catch that, and it would grow with the repository, one row per
//! function, which is the debt this marker exists to avoid paying twice. The
//! count is the trade, and it catches the case that matters: a net addition,
//! which is what new code is.
//!
//! ```text
//! cargo xtask claims              the surface against CLAIM_PIN
//! cargo xtask claims --list       every function with neither, file and line
//! cargo xtask claims --self-test  the four verdicts, on a tree forged for it
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What a workspace member contributes to the surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Surface {
    /// Every file under the crate's `src/` is in it: the crate's subject is
    /// bytes from outside.
    Whole,
    /// The crate holds the window and the format files both, so its files are
    /// decided one by one by the name rules below.
    ByName,
    /// Nothing in it takes bytes from outside.
    None,
}

/// Every crate the workspace has, with the decision and the reason.
///
/// The list is checked against the members of the root `Cargo.toml`, in both
/// directions: a member with no row fails, and a row for a crate the workspace
/// no longer has fails. That is what keeps a hand-kept list honest, and it is
/// the difference between a decision and a list nobody maintains: a new crate
/// with a reader in it cannot arrive without somebody saying which it is.
const CRATES: [(&str, Surface, &str); 29] = [
    (
        ".",
        Surface::ByName,
        "the application crate: its own format files, by the name rules below, are the surface, and the window, the command line and the glue beside them are not",
    ),
    ("crates/sigha-formats", Surface::Whole, "the document formats, a reader and a writer for each"),
    ("crates/sigha-codecs", Surface::Whole, "the media decoders, the containers and the OCR tables"),
    ("crates/sigha-squashfs", Surface::Whole, "the squashfs v4 read half, an AppImage's payload"),
    ("crates/sigha-net", Surface::Whole, "the bytes that come back: HTTP, TLS, DER, PEM, X.509, a URL"),
    ("crates/sigha-ocr", Surface::Whole, "the OCR runner: a model file and a page image"),
    ("crates/sigha-text", Surface::Whole, "the fonts a document names: CFF, charstring, the OpenType tables"),
    ("crates/sigha-scene", Surface::Whole, "the mesh formats: obj, stl, ply, gltf"),
    ("crates/sigha-base", Surface::Whole, "the byte-level base: LZW, endian, the digests"),
    ("crates/sigha-json", Surface::Whole, "the JSON reader and writer: it parses bytes a document names"),
    ("crates/sigha-base64", Surface::Whole, "the encoding: it decodes bytes an image or a document carries"),
    ("crates/sigha-model", Surface::None, "the document model: it holds what a reader produced and reads no byte itself"),
    ("crates/sigha-audio", Surface::None, "the sample types: a container hands them to it already read"),
    ("crates/sigha-unit", Surface::None, "lengths and their units: numbers a caller hands in, not bytes"),
    ("crates/sigha-hash", Surface::Whole, "the digests the base carried: sha256, md5 and the checksums a format states"),
    ("crates/sigha-compress", Surface::Whole, "the compression the base carried: deflate, zlib, LZW and the inflate paths"),
    ("crates/sigha-draw", Surface::Whole, "DWG and DXF, the precision formats"),
    ("crates/sigha-ipc", Surface::None, "the framing between the application and an agent: a tool call, not a file"),
    ("crates/sigha-cli", Surface::None, "the command line: it chooses which reader runs and reads no byte itself"),
    ("crates/sigha-matrix-check", Surface::None, "the support matrix's own checker"),
    ("crates/sigha-raster", Surface::None, "the drawing vocabulary turned into pixels: it takes commands, not bytes"),
    ("crates/sigha-fuzz", Surface::None, "the fuzz driver: it feeds the readers, so the bytes it carries are the readers' input"),
    ("crates/sigha-guardmax", Surface::None, "a measurement instrument over one run of the readers"),
    ("crates/sigha-appimage", Surface::None, "the AppImage launcher and packer: it builds and starts the program"),
    ("crates/lawha", Surface::None, "the window"),
    ("crates/xtask", Surface::None, "the build tool that runs this check"),
    ("crates/burhan", Surface::None, "the proof checker"),
    (
        "crates/sigha-claims",
        Surface::None,
        "the claim registry: the macro a claim is written with and the row a measurement writes, reading no byte itself",
    ),
    ("tests/harness", Surface::None, "the harness binaries: they drive the readers from outside, and counting the driver would count the same work twice"),
];

/// The root crate's format files by name: a reader or a writer at the end of the
/// name, which is the same convention `laws` uses for its `readers` list.
const ROOT_SUFFIX: [&str; 2] = ["_read.rs", "_write.rs"];
/// The root crate's format files by the family at the front of the name.
const ROOT_PREFIX: [&str; 4] = ["pdf_", "font_", "shaper", "jbig2"];
/// The root crate's format files with neither a suffix nor a family, each one a
/// reader or a writer in its own right.
const ROOT_NAMED: [&str; 11] = [
    "src/ccitt.rs",
    "src/docx_edit.rs",
    "src/meta.rs",
    "src/repair.rs",
    "src/shaping_data.rs",
    "src/sniff.rs",
    "src/svg.rs",
    "src/vt/parse.rs",
    "src/xlsx_edit.rs",
    "src/zip_dir.rs",
    "src/zlib.rs",
];
/// The root crate's format directories.
const ROOT_DIRS: [&str; 2] = ["src/fetch/", "src/webp/"];
/// The root crate's files a directory above would otherwise pull in and that are
/// not the surface: the command line of the fetch route, which is the caller of
/// the parsers beside it and not one of them.
const ROOT_EXCLUDED: [&str; 1] = ["src/fetch/cli.rs"];
/// A file that is a test, wherever it sits.
const TEST_SUFFIX: [&str; 2] = ["_tests.rs", "_test.rs"];

/// What a function in the surface says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    /// A `claim!` above it or in its body.
    Claim,
    /// A `no-claim:` line above it, with a reason a reader can check.
    NoClaim,
    /// A `no-claim:` line whose reason is empty or a placeholder.
    NoReason,
    /// Nothing.
    Nothing,
}

#[derive(Debug)]
struct Site {
    file: String,
    line: usize,
    name: String,
    says: Says,
}

/// One survey of the surface: what is in it, and what each function says.
struct Report {
    members: usize,
    whole: usize,
    by_name: usize,
    out: usize,
    files: usize,
    functions: usize,
    claimed: usize,
    marked: usize,
    silent: Vec<Site>,
    /// Markers that state nothing: counted as silent, and named apart so the
    /// failure can say which mistake it is.
    no_reason: Vec<Site>,
    per_group: BTreeMap<String, (usize, usize)>,
}

pub fn run(args: &[String]) -> i32 {
    let mut list = false;
    let mut forge = false;
    let mut root = crate::repo_root().unwrap_or_else(|| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => {}
            "--list" => list = true,
            "--self-test" => forge = true,
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(v) => root = PathBuf::from(v),
                    None => {
                        eprintln!("{}", USAGE);
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("claims: unknown argument `{other}`");
                eprintln!("{USAGE}");
                return 2;
            }
        }
        i += 1;
    }
    if forge {
        return self_test();
    }
    let report = match survey(&root) {
        Ok(r) => r,
        Err(Refusal::Broken(e)) => {
            eprintln!("claims: {e}");
            return 2;
        }
        Err(Refusal::Refused(lines)) => {
            for line in lines {
                eprintln!("{line}");
            }
            return 1;
        }
    };
    print_report(&report, crate::gates::CLAIM_PIN);
    if list {
        for site in &report.silent {
            println!("claims:   {}:{} {}", site.file, site.line, site.name);
        }
    }
    match verdict(&report, crate::gates::CLAIM_PIN) {
        Ok(()) => 0,
        Err(lines) => {
            for line in lines {
                eprintln!("{line}");
            }
            1
        }
    }
}

const USAGE: &str = "usage: cargo xtask claims [--check] [--list] [--root DIR] | --self-test";

/// The two decisions, apart from the printing: whether the markers that are
/// there state a reason, and whether the count is the pin. A function returns
/// the lines to print so a test can drive it without reading stdout.
fn verdict(report: &Report, pin: usize) -> Result<(), Vec<String>> {
    let mut out = Vec::new();
    for site in &report.no_reason {
        out.push(format!(
            "claims: {}:{} {} carries a `no-claim:` marker that states no reason; say what would have to be known before it can claim anything, in a sentence a reader can check",
            site.file, site.line, site.name
        ));
    }
    let count = report.silent.len();
    if count > pin {
        out.push(format!(
            "claims: {count} functions in the input surface have neither a claim nor a `no-claim:` reason, against a pin of {pin}; the count may only go down, so this one has to say which it is"
        ));
        for site in report.silent.iter().take(40) {
            out.push(format!("claims:   {}:{} {}", site.file, site.line, site.name));
        }
        if count > 40 {
            out.push(format!("claims:   and {} more; `cargo xtask claims --list` prints every one", count - 40));
        }
        out.push(
            "claims: write `claim!(...)` for what it holds, or a doc line `/// no-claim: <the specific reason>` above it; `cargo xtask claims --list | grep <your file>` names the one you added"
                .to_string(),
        );
    } else if count < pin {
        out.push(format!(
            "claims: {count} functions with neither, against a pin of {pin}; the pin is stale, lower CLAIM_PIN in crates/xtask/src/gates.rs to {count}"
        ));
    }
    if out.is_empty() { Ok(()) } else { Err(out) }
}

fn print_report(report: &Report, pin: usize) {
    println!(
        "claims: {} workspace members: {} in the surface whole, {} by name, {} out of it",
        report.members, report.whole, report.by_name, report.out
    );
    for (group, (files, functions)) in &report.per_group {
        println!("claims: {group:<24} {files:>4} files {functions:>6} functions");
    }
    println!(
        "claims: {} files, {} functions in the surface: {} with a claim, {} with a no-claim reason, {} with neither; the pin is {pin}",
        report.files,
        report.functions,
        report.claimed,
        report.marked,
        report.silent.len()
    );
}

/// Why a survey stopped: a tree that cannot be read, or a crate list that does
/// not decide every member. The two are different answers, and only the second
/// is the check refusing the tree.
enum Refusal {
    Broken(String),
    Refused(Vec<String>),
}

impl Refusal {
    fn describe(&self) -> String {
        match self {
            Refusal::Broken(e) => e.clone(),
            Refusal::Refused(lines) => lines.join("; "),
        }
    }
}

/// Every function in the surface, and what it says.
fn survey(root: &Path) -> Result<Report, Refusal> {
    let rows = crate_rows(root)?;
    let files = surface(root, &rows)?;
    let mut report = Report {
        members: rows.len(),
        whole: rows.iter().filter(|(_, c, _)| *c == Surface::Whole).count(),
        by_name: rows.iter().filter(|(_, c, _)| *c == Surface::ByName).count(),
        out: rows.iter().filter(|(_, c, _)| *c == Surface::None).count(),
        files: files.len(),
        functions: 0,
        claimed: 0,
        marked: 0,
        silent: Vec::new(),
        no_reason: Vec::new(),
        per_group: BTreeMap::new(),
    };
    for rel in &files {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| Refusal::Broken(format!("{rel}: {e}")))?;
        let group = group_of(rel);
        let sites = scan(rel, &text);
        let entry = report.per_group.entry(group).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += sites.len();
        report.functions += sites.len();
        for site in sites {
            let says = site.says;
            match says {
                Says::Claim => report.claimed += 1,
                Says::NoClaim => report.marked += 1,
                Says::NoReason => report.no_reason.push(Site {
                    file: site.file.clone(),
                    line: site.line,
                    name: site.name.clone(),
                    says,
                }),
                Says::Nothing => {}
            }
            if matches!(says, Says::Nothing | Says::NoReason) {
                report.silent.push(site);
            }
        }
    }
    Ok(report)
}

/// The group a path belongs to, for the per-line table: the crate, or the root
/// crate for the format files it holds.
fn group_of(rel: &str) -> String {
    match rel.split_once('/') {
        Some(("crates", rest)) => match rest.split_once('/') {
            Some((crate_name, _)) => format!("crates/{crate_name}"),
            None => rel.to_string(),
        },
        _ => "src (root crate)".to_string(),
    }
}

/// Every file in the surface, as paths relative to `root`, sorted.
fn surface(root: &Path, rows: &[(&'static str, Surface, &'static str)]) -> Result<Vec<String>, Refusal> {
    let mut out: Vec<String> = Vec::new();
    for (member, class, _) in rows {
        if *class == Surface::None {
            continue;
        }
        let base = if *member == "." { root.to_path_buf() } else { root.join(member) };
        let src = base.join("src");
        if !src.is_dir() {
            if *class == Surface::ByName {
                continue;
            }
            return Err(Refusal::Broken(format!(
                "{member} is in the surface and has no src/ directory; the list and the tree disagree"
            )));
        }
        let mut all: Vec<String> = Vec::new();
        walk(&src, root, &mut all).map_err(Refusal::Broken)?;
        if *class == Surface::ByName {
            all.retain(|rel| root_in_scope(rel));
        }
        out.extend(all);
    }
    out.retain(|rel| !is_test_file(rel));
    out.sort();
    out.dedup();
    Ok(out)
}

/// The crate list against the workspace, in both directions.
fn crate_rows(root: &Path) -> Result<Vec<(&'static str, Surface, &'static str)>, Refusal> {
    let members = workspace_members(root).map_err(Refusal::Broken)?;
    let mut rows = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for member in &members {
        match CRATES.iter().find(|(m, _, _)| m == member) {
            Some(row) => rows.push(*row),
            None => problems.push(format!(
                "claims: {member} is a workspace member and the crate list does not decide it; add a row saying whether it is in the surface, and why"
            )),
        }
    }
    for (member, _, _) in CRATES {
        if !members.iter().any(|m| m == member) {
            problems.push(format!(
                "claims: {member} is in the crate list and is not a workspace member any more; the list and Cargo.toml disagree"
            ));
        }
    }
    if problems.is_empty() { Ok(rows) } else { Err(Refusal::Refused(problems)) }
}

/// The workspace members, read from the root `Cargo.toml` and not from a
/// listing of the disk: a directory nobody added to the workspace is not built
/// and is not the surface either.
fn workspace_members(root: &Path) -> Result<Vec<String>, String> {
    let path = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: Vec<String> = Vec::new();
    let mut in_workspace = false;
    let mut in_members = false;
    let mut has_package = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_workspace = t == "[workspace]";
            has_package |= t == "[package]";
            if in_members {
                return Err(format!("{}: the members array is not closed", path.display()));
            }
            continue;
        }
        if in_workspace && !in_members && t.starts_with("members") {
            let Some((_, rest)) = t.split_once('=') else { continue };
            let rest = rest.trim();
            let Some(rest) = rest.strip_prefix('[') else { continue };
            in_members = !rest.contains(']');
            push_members(rest, &mut out);
            continue;
        }
        if in_members {
            in_members = !t.contains(']');
            push_members(t, &mut out);
        }
    }
    // The root package is a member of its own workspace whether or not the
    // array names it, and it is the one with the window in it.
    if has_package {
        out.push(".".to_string());
    }
    let mut expanded: Vec<String> = Vec::new();
    for member in out {
        if member.contains('*') {
            expanded.extend(expand_glob(root, &member)?);
        } else {
            expanded.push(member);
        }
    }
    expanded.sort();
    expanded.dedup();
    if expanded.is_empty() {
        return Err(format!("{}: no workspace members found", path.display()));
    }
    Ok(expanded)
}

/// The paths in one line of the members array.
fn push_members(line: &str, out: &mut Vec<String>) {
    let line = match line.split_once('#') {
        Some((before, _)) => before,
        None => line,
    };
    for item in line.split(',') {
        let item = item.trim().trim_end_matches(']').trim().trim_matches('"').trim();
        if !item.is_empty() {
            out.push(item.to_string());
        }
    }
}

/// `crates/*` and nothing more clever: a member is a path, and the one shape
/// worth expanding is a directory of crates.
fn expand_glob(root: &Path, member: &str) -> Result<Vec<String>, String> {
    let Some((dir, pattern)) = member.rsplit_once('/') else {
        return Err(format!("{member}: a member with a glob and no directory"));
    };
    let entries = std::fs::read_dir(root.join(dir)).map_err(|e| format!("{dir}: {e}"))?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let matches = match pattern.split_once('*') {
            Some((head, tail)) => name.starts_with(head) && name.ends_with(tail),
            None => name == pattern,
        };
        if matches && entry.path().join("Cargo.toml").is_file() {
            out.push(format!("{dir}/{name}"));
        }
    }
    if out.is_empty() {
        return Err(format!("{member}: no directory matches"));
    }
    Ok(out)
}

/// Whether one of the root crate's own files is a format file.
fn root_in_scope(rel: &str) -> bool {
    if ROOT_EXCLUDED.contains(&rel) || is_test_file(rel) {
        return false;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if ROOT_SUFFIX.iter().any(|s| name.ends_with(s)) {
        return true;
    }
    if ROOT_PREFIX.iter().any(|p| name.starts_with(p)) {
        return true;
    }
    if ROOT_NAMED.contains(&rel) {
        return true;
    }
    ROOT_DIRS.iter().any(|d| rel.starts_with(d))
}

fn is_test_file(rel: &str) -> bool {
    if TEST_SUFFIX.iter().any(|s| rel.ends_with(s)) {
        return true;
    }
    rel.split('/').any(|part| part == "tests" || part == "examples" || part == "benches")
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| format!("{}: not under {}", path.display(), root.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        out.push(rel);
    }
    Ok(())
}

/// What each function in one file says. Text only: no parse, no types, no
/// resolution. The one place it looks past a line is the body, because a claim
/// is usually written where the arithmetic it is about sits, and finding the
/// body's end needs the braces.
fn scan(rel: &str, text: &str) -> Vec<Site> {
    let lines: Vec<&str> = text.lines().collect();
    let end = test_module_cut(&lines);
    let starts = line_starts(text);
    let mut fns: Vec<(usize, String)> = Vec::new();
    for (i, line) in lines.iter().enumerate().take(end) {
        if let Some(name) = fn_name(line) {
            fns.push((i, name));
        }
    }
    let mut out: Vec<Site> = Vec::with_capacity(fns.len());
    for (i, name) in &fns {
        let block_start = block_above(&lines, *i);
        let block = lines[block_start..=*i].join("\n");
        let body_end = body_end(text, starts[*i]);
        let body = &text[starts[*i]..body_end];
        let marker = marker_reason(&block);
        let says = match marker {
            Some(reason) if reason_is_specific(&reason) => Says::NoClaim,
            Some(_) => Says::NoReason,
            None if block.contains("claim!") || body.contains("claim!") => Says::Claim,
            None => Says::Nothing,
        };
        out.push(Site { file: rel.to_string(), line: i + 1, name: name.clone(), says });
    }
    out
}

/// The byte offset of the first character of each line.
fn line_starts(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            out.push(i + 1);
        }
    }
    out
}

/// The byte offset just past the `}` that closes the block a function opens, or
/// the end of the file when the braces never close. Strings, char literals and
/// both kinds of comment are skipped, because a brace inside one of them is not
/// a brace: `"}"` in a parser's table would otherwise end the function at the
/// first row.
fn body_end(text: &str, start: usize) -> usize {
    let b = text.as_bytes();
    let mut i = start;
    let mut depth: i32 = 0;
    let mut opened = false;
    while i < b.len() {
        match b[i] {
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
            }
            b'"' => {
                i += 1;
                while i < b.len() {
                    if b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            // A char literal closes within three bytes; anything else is a
            // lifetime, and `&'a [u8]` in a signature must not swallow the rest
            // of the file looking for a quote.
            b'\'' if i + 2 < b.len() && b[i + 1] == b'\\' => {
                i += 2;
                while i < b.len() && b[i] != b'\'' {
                    i += 1;
                }
                i += 1;
            }
            b'\'' if i + 2 < b.len() && b[i + 2] == b'\'' => i += 3,
            b'{' => {
                depth += 1;
                opened = true;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if opened && depth <= 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The reason on the first `no-claim:` line in a block, if there is one.
fn marker_reason(block: &str) -> Option<String> {
    for line in block.lines() {
        if let Some(at) = line.find("no-claim:") {
            return Some(line[at + "no-claim:".len()..].trim().to_string());
        }
    }
    None
}

/// Whether a reason says something a reader can check. A reason has to be a
/// sentence about the code, so the empty one, a handful of words and the
/// placeholders that mean "nobody looked" are all refused. The list is short on
/// purpose: a longer one would be a style guide, and this is a gate.
fn reason_is_specific(reason: &str) -> bool {
    let reason = reason.trim().trim_end_matches(['.', ';', ',']).trim();
    if reason.is_empty() {
        return false;
    }
    if reason.split_whitespace().count() < 3 {
        return false;
    }
    let lower = reason.to_ascii_lowercase();
    const PLACEHOLDERS: [&str; 8] = [
        "todo",
        "tbd",
        "not done yet",
        "not yet",
        "later",
        "n/a",
        "unfinished",
        "not examined",
    ];
    !PLACEHOLDERS.contains(&lower.as_str())
}

/// Where the file's test module starts, or the line count when it has none.
/// A `#[cfg(test)]` on a `mod` is the test module and everything under it is
/// test code; on a single function it is not, and the function stays in the
/// count like any other, because the counter cannot tell it apart without a
/// parse and a wrong exclusion is a hole in the surface.
fn test_module_cut(lines: &[&str]) -> usize {
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if !t.starts_with("#[cfg(test)]") {
            continue;
        }
        let rest = t.trim_start_matches("#[cfg(test)]").trim();
        if rest.starts_with("mod ") || rest.starts_with("pub mod ") {
            return i;
        }
        if !rest.is_empty() {
            continue;
        }
        for next in lines.iter().skip(i + 1) {
            let t = next.trim();
            if t.is_empty() || t.starts_with("//") || t.starts_with("#[") {
                continue;
            }
            if t.starts_with("mod ") || t.starts_with("pub mod ") {
                return i;
            }
            break;
        }
    }
    lines.len()
}

/// The name on a `fn` definition line. A declaration in a trait has no body and
/// is not a function this check can ask anything of, so it is not one.
fn fn_name(line: &str) -> Option<String> {
    let t = line.trim();
    if t.starts_with("//") || t.starts_with('*') || t.starts_with("/*") {
        return None;
    }
    let mut rest = t;
    loop {
        let stripped = [
            "pub(crate) ",
            "pub(super) ",
            "pub ",
            "const ",
            "async ",
            "unsafe ",
            "default ",
            "extern \"C\" ",
            "extern \"Rust\" ",
        ]
        .iter()
        .find_map(|q| rest.strip_prefix(q));
        match stripped {
            Some(r) => rest = r,
            None => break,
        }
    }
    let rest = rest.strip_prefix("fn ")?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        return None;
    }
    if t.trim_end().ends_with(';') {
        return None;
    }
    Some(name)
}

/// The first line of the block of doc lines and attributes above a function.
fn block_above(lines: &[&str], i: usize) -> usize {
    let mut j = i;
    while j > 0 {
        let t = lines[j - 1].trim();
        let attached = t.starts_with("///")
            || t.starts_with("//")
            || t.starts_with("claim!")
            || t.starts_with("#[")
            || t.starts_with("/*")
            || t.starts_with('*')
            || t.ends_with("*/");
        if !attached {
            break;
        }
        j -= 1;
    }
    j
}

/// The four verdicts on a tree forged for them, because a gate that has never
/// refused anything is a sentence. The forged tree holds one function of each
/// kind, and the ones that must not be counted at all: a window function, a test
/// in a `#[cfg(test)]` module, and a file under `tests/`.
fn self_test() -> i32 {
    let root = std::env::temp_dir().join(format!("xtask-claims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut wrote: Vec<(String, &str)> = vec![
        (
            "crates/sigha-formats/src/reader.rs".to_string(),
            "/// Reads a length.\npub fn length(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             /// no-claim: the byte count depends on the strip table which nothing validates yet\n\
             pub fn strip_bytes(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             /// no-claim: todo\npub fn vague(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             /// no-claim:\npub fn empty(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             claim!(len <= MAX);\npub fn held(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             pub fn held_in_body(b: &[u8]) -> usize {\n    claim!(b.len() <= MAX);\n    b.len()\n}\n\n\
             pub fn skips(b: &[u8]) -> usize {\n    b.len()\n}\n\n\
             #[cfg(test)]\nmod tests {\n    fn a_test() {\n        assert!(true);\n    }\n}\n",
        ),
        (
            "crates/lawha/src/window.rs".to_string(),
            "pub fn paint(&self) {}\npub fn resize(&mut self) {}\n",
        ),
        (
            "crates/sigha-formats/tests/suite.rs".to_string(),
            "fn a_test_that_is_not_the_surface() {}\n",
        ),
        (
            "src/pdf_read.rs".to_string(),
            "pub fn read_page(b: &[u8]) -> usize {\n    b.len()\n}\n",
        ),
        (
            "src/cli.rs".to_string(),
            "pub fn parse_args() -> usize {\n    0\n}\n",
        ),
    ];
    // Every crate the workspace has, because a row with no directory is a list
    // the tree disagrees with and the survey refuses before it counts. And the
    // root manifest, because the crate list is checked against it and not
    // against the disk: that check is the one that has to be forged here too.
    for (member, _, _) in CRATES {
        if member == "." {
            continue;
        }
        let dir = root.join(member).join("src");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("claims --self-test: could not make {}: {e}", dir.display());
            return 1;
        }
    }
    if let Err(e) = std::fs::write(root.join("Cargo.toml"), manifest(Some("crates/newcodec"), None)) {
        eprintln!("claims --self-test: could not write the manifest: {e}");
        return 1;
    }
    // A member the list does not decide is the hole a hand-kept list would
    // leave, so the forged tree has one and the check has to refuse it.
    let undecided = match survey(&root) {
        Err(Refusal::Refused(lines)) => lines.join(" "),
        _ => String::new(),
    };
    // And the other direction: a row the workspace no longer backs is a list
    // that stopped being true.
    if let Err(e) = std::fs::write(root.join("Cargo.toml"), manifest(None, Some("tests/harness"))) {
        eprintln!("claims --self-test: could not write the manifest: {e}");
        return 1;
    }
    let stale = match survey(&root) {
        Err(Refusal::Refused(lines)) => lines.join(" "),
        _ => String::new(),
    };
    if let Err(e) = std::fs::write(root.join("Cargo.toml"), manifest(None, None)) {
        eprintln!("claims --self-test: could not write the manifest: {e}");
        return 1;
    }
    for (rel, text) in wrote.drain(..) {
        let path = root.join(&rel);
        if let Some(parent) = path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            eprintln!("claims --self-test: could not make {}: {e}", parent.display());
            return 1;
        }
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("claims --self-test: could not write {}: {e}", path.display());
            return 1;
        }
    }
    let report = match survey(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("claims --self-test: {}", e.describe());
            return 1;
        }
    };
    let mut failures: Vec<String> = Vec::new();
    let mut check = |what: &str, got: bool| {
        if !got {
            failures.push(what.to_string());
        }
    };
    // The forged tree has eight functions in the surface: seven in the format
    // reader and one in the root crate's reader file. The window, the test
    // module, the tests/ file and the CLI are not in the surface, and if any of
    // them were counted the total would say so.
    check(
        "the forged tree has exactly eight functions in the surface",
        report.functions == 8,
    );
    check(
        "a workspace member the crate list does not decide is refused, by name",
        undecided.contains("crates/newcodec"),
    );
    check(
        "a row the workspace no longer backs is refused, by name",
        stale.contains("tests/harness"),
    );
    check("two functions carry a claim", report.claimed == 2);
    check("one function carries a reason", report.marked == 1);
    check("five functions are silent", report.silent.len() == 5);
    check("two markers state no reason", report.no_reason.len() == 2);
    let silent_names: Vec<&str> = report.silent.iter().map(|s| s.name.as_str()).collect();
    check(
        "the silent ones are the three unmarked functions and the two vague markers",
        silent_names == vec!["length", "vague", "empty", "skips", "read_page"],
    );
    check(
        "the window, the test module, the tests/ file and the CLI are not counted",
        !report
            .silent
            .iter()
            .chain(report.no_reason.iter())
            .any(|s| s.name.contains("paint") || s.name.contains("a_test") || s.name.contains("parse_args")),
    );
    // The pin, both ways.
    check("a count above the pin refuses", verdict(&report, report.silent.len() - 1).is_err());
    check("a count below the pin refuses", verdict(&report, report.silent.len() + 1).is_err());
    let at_pin = verdict(&report, report.silent.len());
    check(
        "the pin refuses while a marker states no reason, even at the right count",
        at_pin.is_err(),
    );
    // With the two vague markers repaired the same tree passes at its count.
    let repaired = root.join("crates/sigha-formats/src/reader.rs");
    let text = std::fs::read_to_string(&repaired).unwrap_or_default();
    let text = text
        .replace("no-claim: todo", "no-claim: the strip table has no validator and no fixture")
        .replace("/// no-claim:\n", "/// no-claim: the trailer is not parsed yet, so nothing bounds it\n");
    if let Err(e) = std::fs::write(&repaired, &text) {
        eprintln!("claims --self-test: could not rewrite {}: {e}", repaired.display());
        return 1;
    }
    let report = match survey(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("claims --self-test: {}", e.describe());
            return 1;
        }
    };
    check(
        "a repaired marker is accepted and the count is the same",
        report.no_reason.is_empty() && report.silent.len() == 3,
    );
    check(
        "the tree with every marker stating a reason passes at its own count",
        verdict(&report, report.silent.len()).is_ok(),
    );
    let _ = std::fs::remove_dir_all(&root);
    if failures.is_empty() {
        println!(
            "claims --self-test: 14 checks, 0 failed; the four verdicts, both pin directions and both directions of the crate list refuse what they should"
        );
        0
    } else {
        for f in &failures {
            eprintln!("claims --self-test: FAILED: {f}");
        }
        eprintln!("claims --self-test: {} checks failed", failures.len());
        1
    }
}

/// The root manifest of the forged tree: the members the list knows, plus one
/// the list does not decide when `extra` names it, and minus one the list does
/// decide when `skip` names it. The two directions of the crate check, and the
/// tree the four verdicts are read on.
fn manifest(extra: Option<&str>, skip: Option<&str>) -> String {
    let mut out = String::from("[workspace]\nmembers = [\n");
    for (member, _, _) in CRATES {
        if member == "." || Some(member) == skip {
            continue;
        }
        out.push_str(&format!("    \"{member}\",\n"));
    }
    if let Some(extra) = extra {
        out.push_str(&format!("    \"{extra}\",\n"));
    }
    out.push_str("]\n\n[package]\nname = \"sigha\"\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_needs_a_reason_a_reader_can_check() {
        assert!(!reason_is_specific(""));
        assert!(!reason_is_specific("todo"));
        assert!(!reason_is_specific("not done yet"));
        assert!(!reason_is_specific("later."));
        assert!(!reason_is_specific("two words"));
        assert!(reason_is_specific("the strip table has no validator yet"));
    }

    #[test]
    fn a_trait_declaration_is_not_a_function() {
        assert_eq!(fn_name("    fn len(&self) -> usize;"), None);
        assert_eq!(fn_name("pub fn len(&self) -> usize {"), Some("len".to_string()));
        assert_eq!(fn_name("    /// fn in a doc line"), None);
        assert_eq!(fn_name("pub(crate) const fn rows() -> usize {"), Some("rows".to_string()));
    }

    #[test]
    fn a_claim_above_a_function_binds_to_it_and_not_to_the_one_before() {
        let text = "pub fn a() {}\n\nclaim!(x <= MAX);\npub fn b() {}\n";
        let sites = scan("crates/sigha-formats/src/x.rs", text);
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[0].says, Says::Nothing);
        assert_eq!(sites[1].says, Says::Claim);
    }

    #[test]
    fn the_test_module_is_not_the_surface() {
        let text = "pub fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";
        assert_eq!(scan("crates/sigha-formats/src/x.rs", text).len(), 1);
    }

    #[test]
    fn the_root_crate_counts_its_format_files_and_not_its_window() {
        assert!(root_in_scope("src/pdf_read.rs"));
        assert!(root_in_scope("src/font_subset.rs"));
        assert!(root_in_scope("src/fetch/m3u8.rs"));
        assert!(root_in_scope("src/vt/parse.rs"));
        assert!(!root_in_scope("src/fetch/cli.rs"));
        assert!(!root_in_scope("src/cli.rs"));
        assert!(!root_in_scope("src/vk/pipeline.rs"));
        assert!(!root_in_scope("src/pdf_table_tests.rs"));
    }
}
