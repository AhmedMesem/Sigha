//! The program that runs an AppImage without FUSE.
//!
//! An AppImage is a runtime, a squashfs payload and a footer, and this is the
//! runtime: it reads the footer, checks that the payload is the length the image
//! says it is, extracts the tree once into the user's cache under a name taken
//! from the file's own digest, checks every file against the manifest inside the
//! payload, and then becomes the program it extracted. Nothing is mounted, so
//! nothing needs `/dev/fuse`, a kernel module, or a container that allows one.
//!
//! The cache is checked on every run, not only when it is written: the manifest
//! names every file with its size and its sha256, and a tree that does not match
//! it is thrown away and extracted again. That is the only integrity there is,
//! because the footer carries no checksum of its own.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use sigha_base::hash::sha2::sha256;
use sigha_squashfs::appimage;
use sigha_squashfs::{Image, Kind};

/// The file inside the payload that names every file in it.
const MANIFEST: &str = "sigha-files.sha256";

/// Where the program sits in the tree.
const PROGRAM: &str = "usr/bin/sigha";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let code = match run(&args) {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("sigha: {why}");
            1
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("this program cannot find itself: {e}"))?;
    let file = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let image = appimage::open(&file)?;

    // Asking for the tree rather than running it: the same thing the AppImage
    // runtime answers, and the way out for someone whose machine will not run
    // this at all.
    if args.iter().any(|a| a == "--appimage-extract") {
        let into = Path::new("squashfs-root");
        let _ = std::fs::remove_dir_all(into);
        extract(&image, into)?;
        println!("extracted to {}", into.display());
        return Ok(());
    }

    let key = digest(&file);
    let cache = tree(&file, &cache_root()?, &key)?;

    let program = cache.join(PROGRAM);
    if !program.exists() {
        return Err(format!("the payload has no {PROGRAM} in it"));
    }
    // Everything the program was given, except the flag today's AppImage runtime
    // accepts for running without FUSE, which this never needed.
    let pass: Vec<&String> = args[1..].iter().filter(|a| *a != "--appimage-extract-and-run").collect();
    let error = exec_into(&program, &pass, &exe);
    Err(format!("{}: {error}", program.display()))
}

/// The extracted tree for this image, checked against its own manifest.
///
/// A tree that does not match the manifest is replaced, not reported. The check
/// exists to keep a damaged tree from being run, and refusing it left the
/// program unusable until the user found the directory and deleted it by hand:
/// the cache is keyed by the image's own bytes, so the same image always came
/// back to the same damage. The old tree is moved aside first because renaming
/// onto a name that is taken fails, and the name that is taken here is the
/// damaged tree itself.
fn tree(file: &[u8], root: &Path, key: &str) -> Result<PathBuf, String> {
    let image = appimage::open(file)?;
    let cache = root.join(key);
    if verify(&cache).is_err() {
        let temporary = root.join(format!(".tmp-{}-{}", std::process::id(), key));
        let _ = std::fs::remove_dir_all(&temporary);
        extract(&image, &temporary)?;
        verify(&temporary)?;
        let replaced = root.join(format!(".old-{}-{}", std::process::id(), key));
        let _ = std::fs::remove_dir_all(&replaced);
        let moved = std::fs::rename(&cache, &replaced).is_ok();
        if let Err(e) = std::fs::rename(&temporary, &cache) {
            // Put the old tree back rather than leave the name empty, and say
            // what this program could not do. The damage that started this is
            // not the answer: it was on its way out.
            if moved {
                let _ = std::fs::rename(&replaced, &cache);
            }
            let _ = std::fs::remove_dir_all(&temporary);
            return Err(format!(
                "{}: a checked tree was extracted but could not be put in place: {e}",
                cache.display()
            ));
        }
        let _ = std::fs::remove_dir_all(&replaced);
    }
    Ok(cache)
}

/// The digest the cache is keyed by: the file's own bytes, so two different
/// images never share a directory and the same image always does.
fn digest(file: &[u8]) -> String {
    let mut out = String::with_capacity(32);
    for byte in sha256(file).iter().take(16) {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn cache_root() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir).join("sigha/appimage"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home).join(".cache/sigha/appimage"));
    }
    Err("neither XDG_CACHE_HOME nor HOME is set, so there is nowhere to extract to".to_string())
}

/// Write the image's tree under `into`, with the modes it records.
fn extract(image: &Image<'_>, into: &Path) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    for entry in image.entries()? {
        let path = into.join(&entry.path);
        match entry.kind {
            Kind::Dir => std::fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?,
            Kind::File => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
                }
                let bytes = image.read(&entry.path)?;
                std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                set_mode(&path, u32::from(entry.mode))?;
            }
            Kind::Other => return Err(format!("{}: not a file or a directory, and this will not make one", entry.path)),
        }
    }
    Ok(())
}

/// Check a tree against the manifest the payload carries.
fn verify(root: &Path) -> Result<(), String> {
    let manifest = root.join(MANIFEST);
    let text = std::fs::read_to_string(&manifest)
        .map_err(|e| format!("{}: {e}, so the tree is not one this program wrote", manifest.display()))?;
    let mut seen = 0usize;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Some((want, name)) = line.split_once("  ") else {
            return Err(format!("{}: a line that is not a digest and a path: {line:?}", manifest.display()));
        };
        let path = root.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let got = hex(&sha256(&bytes));
        if got != want {
            return Err(format!("{name}: {got} where the manifest says {want}"));
        }
        // The mode is not in the manifest, so it is set from the tree's own
        // record at extraction and not checked here; a program that is not
        // executable is refused below, by name.
        seen += 1;
    }
    if seen == 0 {
        return Err(format!("{}: no files in it", manifest.display()));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The mode a file should come out of the image with. Only the executable bit is
/// acted on: everything else in a payload is read by this program and written by
/// it, and a setuid bit in an archive that arrived from outside is not something
/// to reproduce.
pub fn mode_of(mode: u32) -> u32 {
    if mode & 0o111 != 0 { 0o755 } else { 0o644 }
}

fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    set_permissions(path, mode_of(mode)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Become the program that was extracted, which is what makes the runtime one
/// process rather than a wrapper holding a child. `exec` replaces this process
/// and only returns if it failed.
#[cfg(unix)]
fn exec_into(program: &Path, args: &[&String], argv0: &Path) -> std::io::Error {
    Command::new(program).args(args).arg0(argv0).exec()
}

/// An AppImage is a Unix format and this crate is built on Windows only so the
/// workspace's tests compile there. There is no `exec` and no `arg0`, so the
/// launcher runs the program as a child and exits with its code - the same thing
/// a user sees, by a route this does not ship.
#[cfg(not(unix))]
fn exec_into(program: &Path, args: &[&String], _argv0: &Path) -> std::io::Error {
    match Command::new(program).args(args).status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => e,
    }
}

#[cfg(unix)]
fn set_permissions(path: &Path, mode: u32) -> std::io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// No execute bit exists on Windows; see `exec_into`.
#[cfg(not(unix))]
fn set_permissions(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use sigha_squashfs::File;

    const BLOCK: u32 = 131_072;

    /// A payload with the manifest the packer writes into it, so a tree extracted
    /// from it can be checked the way a real one is.
    fn image() -> Vec<u8> {
        let files: [(&str, &[u8]); 2] = [
            ("usr/bin/sigha", b"#!/bin/sh\necho new\n"),
            ("AppRun", b"#!/bin/sh\n"),
        ];
        let mut manifest = String::new();
        for (name, bytes) in files {
            manifest.push_str(&format!("{}  {name}\n", hex(&sha256(bytes))));
        }
        let mut list: Vec<File<'_>> = files
            .iter()
            .map(|(path, bytes)| File { path, bytes, mode: 0o755 })
            .collect();
        list.push(File { path: MANIFEST, bytes: manifest.as_bytes(), mode: 0o644 });
        let payload = sigha_squashfs::write(&list, BLOCK).expect("the writer makes a payload");
        let mut out = vec![0x7fu8; 64];
        let offset = out.len() as u64;
        out.extend_from_slice(&payload);
        out.extend_from_slice(b"AI\x02");
        out.extend_from_slice(&offset.to_le_bytes());
        out
    }

    fn root(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sigha-appimage-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a temporary directory");
        d
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .expect("the directory is there")
            .map(|e| e.expect("an entry").file_name().to_string_lossy().to_string())
            .collect();
        out.sort();
        out
    }

    /// A cached file whose bytes changed is replaced, not reported. The cache is
    /// keyed by the image's own bytes, so refusing left the same image broken on
    /// every run until the user found the directory and deleted it by hand.
    #[test]
    fn a_changed_file_in_the_cache_is_replaced() {
        let root = root("changed");
        let file = image();
        let cache = tree(&file, &root, "k").expect("the first run extracts");
        let program = cache.join("usr/bin/sigha");
        std::fs::write(&program, b"tampered").expect("the cached file is writable");
        let again = tree(&file, &root, "k").expect("a damaged cache is repaired, not reported");
        assert_eq!(again, cache, "the tree keeps its name");
        let bytes = std::fs::read(&program).expect("the file is back");
        assert_eq!(bytes, b"#!/bin/sh\necho new\n", "the tree on disk is the image's tree");
        assert_eq!(names(&root), vec!["k".to_string()], "no temporary tree was left behind");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A cached file that is gone is the same case.
    #[test]
    fn a_missing_file_in_the_cache_is_replaced() {
        let root = root("missing");
        let file = image();
        let cache = tree(&file, &root, "k").expect("the first run extracts");
        std::fs::remove_file(cache.join("AppRun")).expect("the cached file is removable");
        tree(&file, &root, "k").expect("a cache with a file missing is repaired, not reported");
        let bytes = std::fs::read(cache.join("AppRun")).expect("the file is back");
        assert_eq!(bytes, b"#!/bin/sh\n", "the tree on disk is the image's tree");
        assert_eq!(names(&root), vec!["k".to_string()], "no temporary tree was left behind");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A tree that matches is not touched at all: the check runs on every run, so
    /// a repair that fired on a healthy tree would extract the payload on every
    /// launch. Same inode and same modification time is the evidence that nothing
    /// was written, and an empty .tmp/.old list is the evidence that nothing was
    /// extracted beside it.
    #[test]
    fn a_healthy_tree_is_not_touched() {
        let root = root("healthy");
        let file = image();
        let cache = tree(&file, &root, "k").expect("the first run extracts");
        let program = cache.join("usr/bin/sigha");
        let before = std::fs::metadata(&program).expect("the file is there");
        let entries = names(&root);
        std::thread::sleep(std::time::Duration::from_millis(20));
        tree(&file, &root, "k").expect("a healthy tree is fine");
        let after = std::fs::metadata(&program).expect("the file is there");
        assert_eq!(before.ino(), after.ino(), "the file was rewritten");
        assert_eq!(before.modified().ok(), after.modified().ok(), "the file was rewritten");
        assert_eq!(names(&root), entries, "a run on a healthy tree left something behind");
        assert_eq!(entries, vec!["k".to_string()], "the first run left only the tree");
        let _ = std::fs::remove_dir_all(&root);
    }
}
