//! Build an AppImage from a directory: the launcher, the payload, the footer.
//!
//! `sigha-appimage-pack <appdir> <launcher> <out>` writes `<out>` as the
//! launcher's own bytes, then a squashfs image of `<appdir>`, then the eleven
//! bytes that say where the image starts. No external program is run, and the
//! only thing it needs to be told is where the runtime it is packing came from.
//!
//! The manifest `sigha-files.sha256` is written into the tree before the image
//! is made, so it travels inside the payload where the runtime can check the
//! extracted tree against it. It is the only integrity an AppImage has: the
//! footer has no checksum.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use sigha_base::hash::sha2::sha256;
use sigha_squashfs::{write, File};

const MANIFEST: &str = "sigha-files.sha256";
const BLOCK: u32 = 131_072;
const FOOTER: [u8; 3] = *b"AI\x02";

fn main() {
    if let Err(why) = run() {
        eprintln!("sigha-appimage-pack: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [appdir, launcher, out] = args.as_slice() else {
        return Err("usage: sigha-appimage-pack <appdir> <launcher> <out>".to_string());
    };
    let appdir = Path::new(appdir);
    let launcher_bytes = std::fs::read(launcher).map_err(|e| format!("{launcher}: {e}"))?;
    if launcher_bytes.get(0..4) != Some(b"\x7fELF".as_slice()) {
        return Err(format!("{launcher}: not an ELF, and the runtime at the front of an AppImage has to be one"));
    }

    let mut files = collect(appdir)?;
    // The manifest is written before the image is made, and lists every file
    // except itself: a manifest that named its own digest could not be written.
    let mut text = String::new();
    for (name, bytes) in &files {
        text.push_str(&format!("{}  {name}\n", hex(&sha256(bytes))));
    }
    std::fs::write(appdir.join(MANIFEST), text.as_bytes())
        .map_err(|e| format!("{}: {e}", appdir.join(MANIFEST).display()))?;
    files.push((MANIFEST.to_string(), text.into_bytes()));

    let list: Vec<File<'_>> = files
        .iter()
        .map(|(name, bytes)| File { path: name.as_str(), bytes: bytes.as_slice(), mode: mode_of(appdir, name) })
        .collect();
    let payload = write(&list, BLOCK)?;

    let mut image = launcher_bytes;
    let offset = image.len() as u64;
    image.extend_from_slice(&payload);
    image.extend_from_slice(&FOOTER);
    image.extend_from_slice(&offset.to_le_bytes());

    let temporary = PathBuf::from(format!("{out}.writing-{}", std::process::id()));
    std::fs::write(&temporary, &image).map_err(|e| format!("{}: {e}", temporary.display()))?;
    set_executable(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
    std::fs::rename(&temporary, out).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{} files, payload {} bytes, image {} bytes, runtime {} bytes, footer 11 bytes",
        list.len(),
        payload.len(),
        image.len(),
        offset
    );
    Ok(())
}

/// Every file under `root`, in name order, with the bytes to put in the image.
fn collect(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    walk(root, root, &mut paths, 0)?;
    paths.sort();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let name = path
            .strip_prefix(root)
            .map_err(|_| format!("{}: outside {}", path.display(), root.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        if name == MANIFEST {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push((name, bytes));
    }
    if out.is_empty() {
        return Err(format!("{}: nothing to pack: no files under it", root.display()));
    }
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>, depth: u8) -> Result<(), String> {
    if depth > 32 {
        return Err(format!("{}: deeper than 32 directories", dir.display()));
    }
    let read = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in read {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(format!(
                "{}: a symbolic link, and an image built here holds files only: a link would travel as a path that means something else on the machine that opens it",
                path.display()
            ));
        }
        if kind.is_dir() {
            walk(root, &path, out, depth + 1)?;
        } else if kind.is_file() {
            out.push(path);
        } else {
            return Err(format!("{}: not a regular file", path.display()));
        }
    }
    Ok(())
}

/// Only the executable bit travels. Everything else in a payload is read by the
/// runtime and written by it, and a setuid bit in a tree that arrived from
/// outside is not something to reproduce.
fn mode_of(root: &Path, name: &str) -> u16 {
    let path = root.join(name);
    #[cfg(unix)]
    {
        match std::fs::metadata(&path) {
            Ok(meta) if meta.permissions().mode() & 0o111 != 0 => 0o755,
            _ => 0o644,
        }
    }
    // There is no execute bit to read on Windows. An AppImage is a Unix format,
    // so the entry that comes out of a tree packed there is not one this runtime
    // will ever start; the packer still writes the image, and this crate still
    // compiles and tests on the platform, which is what the Windows suite needs.
    #[cfg(not(unix))]
    {
        let _ = path;
        0o644
    }
}

/// The image is written to a temporary file and given the execute bit before it
/// is renamed into place, so a reader never sees a half-written program that
/// already looks runnable.
#[cfg(unix)]
fn set_executable(path: &Path) -> std::io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// No execute bit exists on Windows. The file is still written and renamed; see
/// `mode_of` for why the packer compiles there at all.
#[cfg(not(unix))]
fn set_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
