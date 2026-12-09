//! The program icon, compiled into the executable on Windows and nowhere else.
//!
//! Windows reads an exe's icon out of the resource section of the file, so the
//! icon has to be compiled and linked in, not shipped beside the program. The
//! resource compiler is the one the platform ships: `windres` from the GNU
//! toolchain, `rc.exe` from the Windows SDK. No crate is involved.
//!
//! Everything below is behind a target check, so a Linux or macOS build does not
//! look at the resource at all. A Windows build with no resource compiler fails
//! here with a sentence naming what is missing: an iconless exe that looks like a
//! successful build is the one outcome this must not produce.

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

    if target_env == "msvc" {
        // rc.exe writes a .res that the linker accepts directly.
        let outfile = out.join("sigha-icon.res");
        let status = Command::new("rc.exe")
            .current_dir(&root)
            .arg("/nologo")
            .arg("/fo")
            .arg(&outfile)
            .arg(format!("/I{}", root.display()))
            .arg(&rc)
            .status()
            .unwrap_or_else(|e| {
                panic!(
                    "no resource compiler: rc.exe could not be started ({e}). A Windows build \
                     needs the Windows SDK on PATH, because without it the exe has no icon"
                )
            });
        if !status.success() {
            panic!("rc.exe failed with {status} while compiling {}", rc.display());
        }
        println!("cargo:rustc-link-arg={}", outfile.display());
    } else {
        // windres writes a COFF object that the linker accepts as an input.
        let outfile = out.join("sigha-icon.o");
        // A cross toolchain names it <triple>-windres; a native one just windres.
        let candidates = [format!("{target}-windres"), "windres".to_string()];
        let mut last: Option<String> = None;
        for compiler in &candidates {
            match run_windres(compiler, &root, &rc, &outfile) {
                Ok(()) => {
                    println!("cargo:rustc-link-arg={}", outfile.display());
                    return;
                }
                Err(Why::NotFound(e)) => last = Some(format!("{compiler}: {e}")),
                Err(Why::Failed(what)) => panic!("{what}"),
            }
        }
        panic!(
            "no resource compiler: neither {} could be started ({}). A Windows build needs \
             windres on PATH, because without it the exe has no icon",
            candidates.join(" nor "),
            last.unwrap_or_default()
        );
    }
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
