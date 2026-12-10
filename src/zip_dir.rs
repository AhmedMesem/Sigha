//! `--zip-dir`: a zip written by this program's own writer, read back by its own
//! reader before the command says it wrote one.
//!
//! The packaging job needs a zip of the Windows download, and it used to get one
//! from the `zip` package, then list it with `unzip -l`. Both halves are here:
//! `zip_write` writes and `zip` reads, and the only thing missing was a command
//! that takes a directory. The listing printed at the end is the reader's answer
//! about the file on disk, not the writer's memory of what it meant to write, so
//! a writer that got the directory wrong cannot print a clean listing for it.

use std::path::{Path, PathBuf};

use sigha_formats::zip::read_directory;
use sigha_formats::zip_write::ZipWriter;

/// How deep a tree may go. Nothing that is packaged is deeper than a few levels,
/// and a limit keeps a directory that somehow points back into itself from being
/// a walk with no end.
const MAX_DEPTH: u8 = 32;

/// One file on disk, with the name it takes inside the archive.
struct Listed {
    name: String,
    path: PathBuf,
    bytes: u64,
}

pub fn run(dir: Option<String>, out: Option<String>) -> i32 {
    let (dir, out) = match (dir, out) {
        (Some(dir), Some(out)) => (dir, out),
        _ => {
            eprintln!("--zip-dir needs a directory and the archive to write: sigha --zip-dir <dir> <out.zip>");
            return 2;
        }
    };
    match build(&dir, &out) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(why) => {
            eprintln!("sigha: {why}");
            1
        }
    }
}

/// Write `out` from the files under `dir`, then read `out` back and describe it.
fn build(dir: &str, out: &str) -> Result<String, String> {
    let root = Path::new(dir);
    if !root.is_dir() {
        return Err(match root.exists() {
            true => format!("{dir}: not a directory"),
            false => format!("{dir}: no such directory"),
        });
    }
    // An archive written inside the tree it archives is a file that is listed by
    // the walk and then changes the tree it came from: the second archive of the
    // same tree differs from the first because the first is now in it. Refused by
    // name, before anything is walked or written.
    let root_real = root.canonicalize().map_err(|e| format!("{dir}: {e}"))?;
    let out_path = Path::new(out);
    let out_dir = match out_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if let Ok(out_real) = out_dir.canonicalize() {
        if out_real.starts_with(&root_real) {
            return Err(format!(
                "{out}: the archive is inside {dir}, the directory it archives, so it would be packed into itself"
            ));
        }
    }

    let files = list(root)?;
    let mut zip = ZipWriter::new();
    let mut payload = 0u64;
    for f in &files {
        let bytes = std::fs::read(&f.path).map_err(|e| format!("{}: {e}", f.path.display()))?;
        // A file that changed size between the listing and the read is a file that
        // was being written while it was packaged, and the archive would hold one
        // moment of it under a name that promises another.
        if bytes.len() as u64 != f.bytes {
            return Err(format!(
                "{}: {} bytes when it was listed and {} when it was read, so something is writing to it while the archive is built",
                f.path.display(),
                f.bytes,
                bytes.len()
            ));
        }
        zip.add(&f.name, &bytes).map_err(|e| format!("{}: {e}", f.name))?;
        payload += bytes.len() as u64;
    }
    let bytes = zip.finish().map_err(|e| format!("the archive: {e}"))?;

    // Written beside the name and renamed onto it: a failure here leaves whatever
    // archive was there, not half of a new one under the same name.
    let writing = PathBuf::from(format!("{out}.writing-{}", std::process::id()));
    if let Err(e) = std::fs::write(&writing, &bytes) {
        let _ = std::fs::remove_file(&writing);
        return Err(format!("{}: {e}", writing.display()));
    }
    if let Err(e) = std::fs::rename(&writing, out) {
        let _ = std::fs::remove_file(&writing);
        return Err(format!("{out}: {e}"));
    }

    let read = std::fs::read(out).map_err(|e| format!("{out}: {e}"))?;
    let parts = read_directory(&read)
        .map_err(|e| format!("{out}: the archive this program just wrote does not read back: {e}"))?;
    let written: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    let found: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    if written != found {
        return Err(format!(
            "{out}: the archive reads back with {} name(s) where {} were written, or with different ones, so the file on disk is not the archive this command meant to write",
            found.len(),
            written.len()
        ));
    }

    let mut text = String::new();
    for f in &files {
        text.push_str(&format!("  {}  {}\n", f.name, f.bytes));
    }
    text.push_str(&format!(
        "{} files, {payload} bytes into {out} ({} bytes); the reader found the same {} names in the same order\n",
        files.len(),
        bytes.len(),
        found.len()
    ));
    Ok(text)
}

fn list(root: &Path) -> Result<Vec<Listed>, String> {
    let mut out = Vec::new();
    walk(root, root, &mut out, 0)?;
    out.sort_by(|a, b| a.name.cmp(&b.name));
    if out.is_empty() {
        return Err(format!("{}: nothing to put in an archive: no files under it", root.display()));
    }
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<Listed>, depth: u8) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{}: deeper than {MAX_DEPTH} directories", dir.display()));
    }
    let read = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in read {
        paths.push(entry.map_err(|e| format!("{}: {e}", dir.display()))?.path());
    }
    // Sorted at every level, and sorted again as a whole by `list`, so the archive
    // is the same bytes whatever order the filesystem hands its entries back in.
    paths.sort();
    for path in paths {
        let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(format!(
                "{}: a symbolic link, and an archive built here holds files only: a link would travel as a path that means something else on the machine that opens the archive",
                path.display()
            ));
        }
        if kind.is_dir() {
            walk(root, &path, out, depth + 1)?;
            continue;
        }
        if !kind.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| format!("{}: outside {}", path.display(), root.display()))?;
        let mut name = String::new();
        for part in rel.components() {
            let piece = part
                .as_os_str()
                .to_str()
                .ok_or_else(|| format!("{}: a name that is not UTF-8", path.display()))?;
            if !name.is_empty() {
                name.push('/');
            }
            name.push_str(piece);
        }
        out.push(Listed { name, path, bytes: meta.len() });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sigha-zip-dir-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// An archive path beside the tree rather than in it. An archive inside the
    /// tree is refused on purpose, so a test that wants an archive written has to
    /// put it outside.
    fn outside(d: &Path, name: &str) -> PathBuf {
        let tag = d.file_name().unwrap().to_string_lossy().to_string();
        d.with_file_name(format!("{tag}-{name}"))
    }

    #[test]
    fn a_directory_becomes_an_archive_that_reads_back_with_the_same_names() {
        let d = dir("plain");
        std::fs::create_dir_all(d.join("assets/fonts")).unwrap();
        std::fs::write(d.join("sigha.exe"), b"MZ a file, not really an exe").unwrap();
        std::fs::write(d.join("NOTICE"), b"the notices").unwrap();
        std::fs::write(d.join("assets/fonts/a.ttf"), vec![7u8; 5000]).unwrap();
        let out = outside(&d, "out.zip");
        let text = build(d.to_str().unwrap(), out.to_str().unwrap()).unwrap();
        assert!(text.contains("3 files"), "{text}");
        assert!(text.contains("the reader found the same 3 names"), "{text}");
        let bytes = std::fs::read(&out).unwrap();
        let parts = read_directory(&bytes).unwrap();
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["NOTICE", "assets/fonts/a.ttf", "sigha.exe"], "{text}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_archive_inside_the_tree_it_archives_is_refused_and_named() {
        let d = dir("inside");
        std::fs::write(d.join("a.txt"), b"first").unwrap();
        let out = d.join("out.zip");
        let why = build(d.to_str().unwrap(), out.to_str().unwrap()).unwrap_err();
        assert!(why.contains("inside"), "{why}");
        assert!(why.contains("out.zip"), "{why}");
        assert!(!out.exists(), "an archive was written inside the tree it archives");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_same_tree_twice_gives_the_same_bytes() {
        let d = dir("twice");
        std::fs::write(d.join("b.txt"), b"second").unwrap();
        std::fs::write(d.join("a.txt"), b"first").unwrap();
        let one = outside(&d, "one.zip");
        let two = outside(&d, "two.zip");
        build(d.to_str().unwrap(), one.to_str().unwrap()).unwrap();
        build(d.to_str().unwrap(), two.to_str().unwrap()).unwrap();
        assert_eq!(std::fs::read(&one).unwrap(), std::fs::read(&two).unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_directory_is_refused_rather_than_written_as_an_empty_archive() {
        let d = dir("empty");
        let out = outside(&d, "out.zip");
        let why = build(d.to_str().unwrap(), out.to_str().unwrap()).unwrap_err();
        assert!(why.contains("nothing to put in an archive"), "{why}");
        assert!(!out.exists(), "an archive was written for a directory with nothing in it");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_path_that_is_not_a_directory_says_which_of_the_two_it_is() {
        let d = dir("notadir");
        let file = d.join("a.txt");
        std::fs::write(&file, b"x").unwrap();
        let why = build(file.to_str().unwrap(), outside(&d, "out.zip").to_str().unwrap()).unwrap_err();
        assert!(why.contains("not a directory"), "{why}");
        let why = build(d.join("gone").to_str().unwrap(), outside(&d, "out.zip").to_str().unwrap()).unwrap_err();
        assert!(why.contains("no such directory"), "{why}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_refused_and_named() {
        let d = dir("link");
        std::fs::write(d.join("real.txt"), b"bytes").unwrap();
        std::os::unix::fs::symlink(d.join("real.txt"), d.join("link.txt")).unwrap();
        let out = outside(&d, "out.zip");
        let why = build(d.to_str().unwrap(), out.to_str().unwrap()).unwrap_err();
        assert!(why.contains("a symbolic link"), "{why}");
        assert!(why.contains("link.txt"), "{why}");
        assert!(!out.exists(), "an archive was written for a tree with a link in it");
        let _ = std::fs::remove_dir_all(&d);
    }
}
