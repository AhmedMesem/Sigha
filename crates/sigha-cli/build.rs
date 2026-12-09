//! The program icon, compiled into the executable on Windows and nowhere else.
//!
//! Windows reads an exe's icon out of the resource section of the file, so the
//! icon has to be compiled and linked in, not shipped beside the program. The
//! resource compiler is the one the platform ships: `windres` from the GNU
//! toolchain, `rc.exe` from the Windows SDK. No crate is involved.
//!
//! Everything below is behind a target check, so a Linux or macOS build does not
//! look at the resource at all.
//!
//! `rc.exe` is found by search, not by name. It ships with the Windows SDK, and
//! the SDK is on PATH only inside a Visual Studio developer shell: a plain
//! `cargo build` on a developer's machine, and a plain `run:` step on a CI
//! runner, both have the SDK installed and neither has it on PATH. Searching the
//! SDK's own directories is therefore the normal case, not a workaround for CI.
//!
//! The same rule applies on every machine. If the search finds no resource
//! compiler, the build continues without an icon and says so twice in the build
//! log, naming every place it looked. An icon is not worth a build that cannot
//! start, and a build that quietly drops the icon is worse than one that
//! announces it: this is the loud floor, on a developer's machine and on a
//! runner alike.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=sigha.rc");
    println!("cargo:rerun-if-changed=../../assets/icons/sigha.ico");

    // CARGO_CFG_WINDOWS is set for the target being built, not the host.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let manifest = PathBuf::from(env("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    let rc = manifest.join("sigha.rc");
    let out = PathBuf::from(env("OUT_DIR"));
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();

    let ico = root.join("assets/icons/sigha.ico");
    if !ico.is_file() {
        panic!(
            "the program icon is missing: {} is not a file, so a Windows build would produce \
             an exe with no icon",
            ico.display()
        );
    }

    let searched = if target_env == "msvc" {
        // rc.exe writes a .res that the linker accepts directly.
        match find_rc() {
            Some(rc_exe) => {
                // A positive line as well as the warnings below: a runner log should
                // say which resource compiler was used, not only stay silent when the
                // search succeeded. cargo:warning is the only channel a build script
                // has that always reaches the log.
                println!("cargo:warning=resource compiler: {rc_exe}");
                let outfile = out.join("sigha-icon.res");
                let status = Command::new(&rc_exe)
                    .current_dir(&root)
                    .arg("/nologo")
                    .arg("/fo")
                    .arg(&outfile)
                    .arg(format!("/I{}", root.display()))
                    .arg(&rc)
                    .status()
                    .unwrap_or_else(|e| panic!("{rc_exe} could not be started ({e})"));
                if !status.success() {
                    panic!("{} failed with {status} while compiling {}", rc_exe, rc.display());
                }
                println!("cargo:rustc-link-arg={}", outfile.display());
                return;
            }
            None => rc_search_note(),
        }
    } else {
        // windres writes a COFF object that the linker accepts as an input.
        // A cross toolchain names it <triple>-windres; a native one just windres.
        let outfile = out.join("sigha-icon.o");
        let candidates = [format!("{target}-windres"), "windres".to_string()];
        let mut tried = Vec::new();
        for compiler in &candidates {
            match run_windres(compiler, &root, &rc, &outfile) {
                Ok(()) => {
                    println!("cargo:warning=resource compiler: {compiler}");
                    println!("cargo:rustc-link-arg={}", outfile.display());
                    return;
                }
                Err(Why::NotFound(e)) => tried.push(format!("{compiler}: {e}")),
                Err(Why::Failed(what)) => panic!("{what}"),
            }
        }
        format!("{} (searched: {})", candidates.join(" nor "), tried.join("; "))
    };

    println!(
        "cargo:warning=no resource compiler: {searched}. This build produces an exe with no \
         icon. Install the Windows SDK (rc.exe) or the GNU binutils for the target (windres) \
         to get one."
    );
    println!("cargo:warning=sigha.exe is being built without its icon: {searched}");
}

/// Every place the Windows SDK's resource compiler is looked for, in order.
fn rc_search_note() -> String {
    let mut places = vec!["rc.exe on PATH".to_string()];
    places.extend(rc_search_dirs().iter().map(|d| d.display().to_string()));
    format!("rc.exe was not found (searched: {})", places.join(", "))
}

/// The directories that can hold the SDK's rc.exe, newest SDK version first.
fn rc_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // Set by a Visual Studio developer shell, and the most exact answer when it is.
    for var in ["WindowsSdkVerBinPath", "WindowsSdkDir"] {
        let Ok(v) = std::env::var(var) else { continue };
        if v.is_empty() {
            continue;
        }
        let p = PathBuf::from(&v);
        if var == "WindowsSdkDir" {
            for arch in ["x64", "x86"] {
                for ver in sdk_versions(&p.join("bin")) {
                    dirs.push(p.join("bin").join(ver).join(arch));
                }
            }
        } else {
            dirs.push(p);
        }
    }

    // The install the runner and a developer machine both have, with no shell to
    // export it: the SDK lives under Windows Kits, and each version under bin.
    let mut kits = Vec::new();
    if let Ok(pf) = std::env::var("ProgramFiles(x86)") {
        kits.push(PathBuf::from(&pf).join("Windows Kits/10"));
        kits.push(PathBuf::from(&pf).join("Windows Kits/8.1"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        kits.push(PathBuf::from(&pf).join("Windows Kits/10"));
    }
    for kit in kits {
        let bin = kit.join("bin");
        for arch in ["x64", "x86"] {
            for ver in sdk_versions(&bin) {
                dirs.push(bin.join(ver).join(arch));
            }
        }
        // 8.1 has no version directory: bin/x64/rc.exe.
        for arch in ["x64", "x86"] {
            dirs.push(bin.join(arch));
        }
    }

    dirs.retain(|d| d.is_dir());
    dirs
}

/// Version directories under a Kits `bin`, highest first. A name that is not a
/// dotted number is not a version and is skipped.
fn sdk_versions(bin: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(bin) else { return Vec::new() };
    let mut versions: Vec<(Vec<u64>, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let parts: Option<Vec<u64>> = name.split('.').map(|p| p.parse::<u64>().ok()).collect();
        match parts {
            Some(p) if !p.is_empty() && entry.path().is_dir() => versions.push((p, name)),
            _ => {}
        }
    }
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.into_iter().map(|(_, name)| name).collect()
}

fn find_rc() -> Option<String> {
    // A name with no directory is left to the OS to resolve, which is PATH.
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some("rc.exe".to_string());
    }
    for dir in rc_search_dirs() {
        let candidate = dir.join("rc.exe");
        if candidate.is_file() && Command::new(&candidate).arg("/?").output().is_ok() {
            return Some(candidate.display().to_string());
        }
    }
    None
}

enum Why {
    NotFound(std::io::Error),
    Failed(String),
}

fn run_windres(compiler: &str, root: &Path, rc: &Path, out: &Path) -> Result<(), Why> {
    let status = Command::new(compiler)
        .current_dir(root)
        .arg("-I")
        .arg(root)
        .arg("-i")
        .arg(rc)
        .arg("-o")
        .arg(out)
        .arg("-O")
        .arg("coff")
        .status()
        .map_err(Why::NotFound)?;
    if status.success() {
        Ok(())
    } else {
        Err(Why::Failed(format!(
            "{compiler} failed with {status} while compiling {}",
            rc.display()
        )))
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set; this is not a cargo build"))
}
