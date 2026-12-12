mod build;
mod casts;
mod clippy;
mod claims;
mod contracts;
mod clippy_sites;
mod gates;
mod fixtures;
mod generated;
mod graph;
mod guard;
mod git_identity;
mod hooks;
mod prepush;
mod push;
#[allow(dead_code)]
mod json;
mod lanes;
mod laws;
mod prove;
mod map;
mod matrix;
mod wiring;
mod memory;
mod mutate;
mod perf;
mod predictions;
mod queue;
mod ra_baseline;
mod ra_diagnostics;
mod ra_real;
mod shaders;
mod shot;
mod tables;
mod test_measurements;
mod thread_sweep;
mod verify;

pub(crate) fn repo_root() -> Option<std::path::PathBuf> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() { None } else { Some(std::path::PathBuf::from(path)) }
}

/// Prove the binary is the one the tree would build.
///
/// `cargo xtask` builds before it runs, so this is belt and braces there. It is
/// not belt and braces when the binary is run directly: on 11 December a
/// negative test passed because `./target/debug/xtask` was older than the edit
/// it was testing, and a gate that answers from a stale binary answers about a
/// tree nobody is looking at. Two things, because they fail differently: a
/// refusal stops it, and the stamp on every run makes the version visible in
/// the output somebody quotes.
fn build_stamp() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("no current_exe: {e}"))?;
    let built = exe.metadata().and_then(|m| m.modified()).map_err(|e| format!("no mtime on the binary: {e}"))?;
    let root = crate::repo_root().ok_or_else(|| "not inside the repository".to_string())?;
    let mut newest: Option<(std::time::SystemTime, String)> = None;
    let mut stack = vec![root.join("crates/xtask")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().and_then(|n| n.to_str()) != Some("target") {
                    stack.push(path);
                }
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext != "rs" && ext != "toml" {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else { continue };
            if newest.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                newest = Some((modified, path.display().to_string()));
            }
        }
    }
    if let Some((when, path)) = newest
        && when > built {
            return Err(format!(
                "the binary was built before {path} changed, so every answer it gives is about a \
                 tree nobody is looking at; build it (cargo build -p xtask) and run it again"
            ));
        }
    // The digest is the fingerprint: two runs that print the same one ran the
    // same binary, whatever the path or the clock says.
    let digest = std::fs::read(&exe)
        .map(|b| sigha_hash::md5::md5(&b).iter().map(|x| format!("{x:02x}")).collect::<String>())
        .unwrap_or_else(|_| "no-digest".to_string());
    Ok(format!("{} md5 {digest}", exe.display()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match build_stamp() {
        Ok(exe) => println!("xtask: {}", exe),
        Err(why) => {
            eprintln!("xtask: {why}");
            std::process::exit(3);
        }
    }
    match args.first().map(|s| s.as_str()) {
        Some("build") => std::process::exit(build::run(&args[1..])),
        Some("gate") | Some("gates") => {
            eprintln!(
                "xtask: there is no gate any more. Nothing has to pass before a push; CI's \
                 required checks are the only automatic barrier, and they run after the push \
                 rather than before it."
            );
            eprintln!("xtask: every check it ran is still here, one command each:");
            eprintln!("  cargo xtask tables --check              the six checks that read the tree against a list");
            eprintln!("  cargo xtask mutate --check              the mutation run");
            eprintln!("  cargo xtask fuzz                        every reader, every crash ever found");
            eprintln!("  cargo xtask harness-checks              the harness binaries");
            eprintln!("  cargo xtask warnings                    distinct warnings against the pin");
            eprintln!("  cargo xtask git-identity --trailers     the trailers on the commits ahead of main");
            eprintln!("  cargo xtask memory-graph --check        the edge list and MEMORY.md");
            eprintln!("  cargo xtask ra-real --fail-on-errors    the bar a landing is measured by");
            eprintln!("  cargo xtask clippy --check              the clippy count, the cast list, and the documents");
            eprintln!("xtask: nothing runs them for you, and nothing refuses a push over them.");
            std::process::exit(2);
        }
        Some("harness-checks") => std::process::exit(gates::harness_checks()),
        Some("warnings") => std::process::exit(gates::warnings()),
        Some("fuzz") => std::process::exit(gates::fuzz()),
        Some("sweeps") => {
            eprintln!(
                "xtask: `sweeps` was retired on 12 December 2026 with the root crate's test \
                 targets: `decoder_sweep` was the last one, and it left with the tests no cell \
                 names (6bf224d). `cargo test --workspace` runs every test the tree still has."
            );
            std::process::exit(2);
        }
        Some("casts") => std::process::exit(casts::run(&args[1..])),
        Some("tables") => std::process::exit(tables::run(&args[1..])),
        Some("clippy") => std::process::exit(clippy::run(&args[1..])),
        Some("claims") => std::process::exit(claims::run(&args[1..])),
        Some("lanes") => std::process::exit(lanes::run(&args[1..])),
        Some("generated") => std::process::exit(generated::run(&args[1..])),
        Some("clippy-sites") => std::process::exit(clippy_sites::run(&args[1..])),
        Some("clippy-pin-scan") => std::process::exit(clippy_sites::pin_scan()),
        Some("contracts") => std::process::exit(contracts::run(&args[1..])),
        Some("laws") => std::process::exit(laws::run(&args[1..])),
        Some("matrix") => std::process::exit(matrix::run(&args[1..])),
        Some("fixtures") => std::process::exit(fixtures::run(&args[1..])),
        Some("checks-wired") => std::process::exit(wiring::run(&args[1..])),
        Some("prove") => std::process::exit(prove::run(&args[1..])),
        Some("ra-diagnostics") => std::process::exit(ra_diagnostics::run(&args[1..])),
        Some("ra-baseline") => std::process::exit(ra_baseline::run(&args[1..])),
        Some("ra-real") => std::process::exit(ra_real::run(&args[1..])),
        Some("regen-shaders") => std::process::exit(shaders::run(&args[1..])),
        Some("shot") => std::process::exit(shot::run(&args[1..])),
        Some("thread-sweep") => std::process::exit(thread_sweep::run(&args[1..])),
        Some("queue") => std::process::exit(queue::run(&args[1..])),
        Some("hooks") => std::process::exit(hooks::run(&args[1..])),
        Some("prepush") => std::process::exit(prepush::run(&args[1..])),
        Some("push") => std::process::exit(push::run(&args[1..])),
        Some("git-identity") => std::process::exit(git_identity::run(&args[1..])),
        Some("mutate") => std::process::exit(mutate::run(&args[1..])),
        Some("test-measurements") => std::process::exit(test_measurements::run(&args[1..])),
        Some("predictions") => std::process::exit(predictions::run()),
        Some("perf") => std::process::exit(perf::run(&args[1..])),
        Some("memory-graph") => std::process::exit(memory::run(&args[1..])),
        Some("map") | Some("find") => std::process::exit(map::run(&args)),
        Some("graph") => std::process::exit(graph::graph_run(&args[1..])),
        Some("callers") => std::process::exit(graph::callers(&args[1..])),
        Some("verify") => std::process::exit(verify::run(&args[1..])),
        Some(
            gone @ ("suite" | "fast" | "test-warnings" | "external-sites"
            | "compare-results" | "measure" | "make-indirect-cf"),
        ) => {
            eprintln!("xtask: `{gone}` was removed on 2026-12-08 with the tests, examples, fixtures and documents it ran or measured, so there is nothing here for it to do");
            std::process::exit(2);
        }
        _ => {
            eprintln!("usage: cargo xtask build [--release] [--cpu v2|v3] [-- CARGO ARGS]");
            eprintln!("       cargo xtask ra-diagnostics <workspace root> <captured file>");
            eprintln!("       cargo xtask ra-baseline");
            eprintln!("       cargo xtask ra-real [--fail|--fail-on-errors]");
            eprintln!("       cargo xtask regen-shaders [--translator PATH]");
            eprintln!("       cargo xtask shot OUT.png [--demo NAME] [-- args...]");
            eprintln!("       cargo xtask thread-sweep [MODEL.gguf MMPROJ.gguf] [--threads 1,2,4] [--tokens N]");
            eprintln!("       cargo xtask queue --order FILE [--batch N] [--dry-run] [--remote NAME] [--base SHA]");
            eprintln!("       cargo xtask prepush [--check] [--range A..B] [--remote NAME]");
            eprintln!("       cargo xtask git-identity [--check | --trailers [--range A..B]]");
            eprintln!("       cargo xtask mutate [--list] [--sample N] [--only FILE] [--check [FILE]]");
            eprintln!("       cargo xtask harness-checks");
            eprintln!("       cargo xtask warnings");
            eprintln!("       cargo xtask fuzz");
        eprintln!("       cargo xtask predictions");
            eprintln!("       cargo xtask perf --self-test | --write-baseline | --check [--tolerance 0.35]");
        eprintln!("       cargo xtask memory-graph [--file PATH] [--check]");
            eprintln!("       cargo xtask map [--no-symbols] [--root DIR]");
            eprintln!("       cargo xtask graph [--write|--check] [--png] [--dependents NAME]");
            eprintln!("       cargo xtask find NAME [--root DIR] [--defs-only]");
    eprintln!("       cargo xtask callers NAME [--depth N] [--root DIR]");
        eprintln!("       cargo xtask verify -p PACKAGE [-p PACKAGE ...] [--list] [--dry-run]");
            eprintln!("       cargo xtask tables --check");
            eprintln!("       cargo xtask clippy --check");
            eprintln!("       cargo xtask clippy-sites [--by-file] [--exclude PATH]... [--log FILE]");
            eprintln!("       cargo xtask claims [--check] [--list] [--root DIR] | --self-test");
            eprintln!("       cargo xtask clippy-pin-scan");
            eprintln!("       cargo xtask laws [--check] [--list castwrite|catchall] [--root DIR]");
            eprintln!("       cargo xtask matrix [--check] [--root DIR]");
            std::process::exit(2);
        }
    }
}
