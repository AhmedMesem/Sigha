//! `cargo xtask clippy --check`: one clippy pass over the workspace, three
//! verdicts.
//!
//! Three checks read the same diagnostics and used to pay for them separately:
//!
//! - `clippy-sites` ran the workspace and counted distinct (file, line, lint,
//!   message) sites against `CLIPPY_PIN`;
//! - `casts` ran the same workspace with `-W clippy::cast_possible_truncation`
//!   and checked `gates/laws/casts.txt` against the narrowings it found;
//! - `clippy-pin-scan` read the documents against the pin, which needs no
//!   compile at all.
//!
//! The two compiles were the same command with one flag between them, and both
//! are full passes over the workspace: a run with the flag re-checks every crate
//! (diagnostics are emitted when a crate is built, not replayed from a cache),
//! and a run without it finds none of the casts at all. So the second command
//! bought a second full compile of a tree the first had just compiled.
//!
//! What this does not do is change what the pin measures. `CLIPPY_PIN` is the
//! count over the default lint set. This run enables one more lint, so the count
//! it prints is the stream with `clippy::cast_possible_truncation` removed, and
//! that is the same set the default run produces: a lint that was off adds its
//! own diagnostics and cannot remove anybody else's. Measured on `27bf695`, the
//! default run and this run's stream with the cast rows removed agree site for
//! site, so the pin is unchanged and `clippy-pin-scan` still refuses a document
//! that restates it.
//!
//! All three run even when one is red, and the exit code is the first red one's:
//! a red step is read to find out which check failed, and a command that stops at
//! its first red answers that question once.

use crate::clippy_sites::{self, CAST_LINT};

const USAGE: &str = "usage: cargo xtask clippy --check";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--help" | "-h" => {
                eprintln!("{USAGE}");
                return 2;
            }
            other => {
                eprintln!("clippy: unknown argument `{other}`");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    if !check {
        eprintln!("clippy: --check is the only mode; {USAGE}");
        return 2;
    }

    let text = match clippy_sites::capture_with(Some(CAST_LINT)) {
        Ok(text) => text,
        Err(code) => return code,
    };

    // The count is a measurement of the tree only if cargo recompiled it: a unit
    // it left fresh is a unit whose diagnostics are not in this stream, and a
    // count of what the target directory had already built is not the pin's
    // count. `casts` has the same problem and did not check it; one check over
    // the shared stream covers both.
    let (fresh, total) = clippy_sites::units(&text);
    if fresh > 0 {
        eprintln!(
            "clippy: {fresh} of {total} units were fresh, so this run holds the diagnostics of {} of {total} units and not of the rest. Neither the site count nor the cast list is a measurement of the tree here. Run it cold: CARGO_TARGET_DIR=$(mktemp -d) cargo xtask clippy --check",
            total - fresh
        );
        return 1;
    }

    let mut red: Vec<&str> = Vec::new();
    let mut verdicts: Vec<String> = Vec::new();

    // The count, over the lint set the pin is written from.
    let mut sites = clippy_sites::collect(&text, &[]);
    sites.retain(|site| site.2 != CAST_LINT);
    clippy_sites::report(&sites, &[], false);
    match clippy_sites::pin_verdict(sites.len(), crate::gates::CLIPPY_PIN) {
        Ok(()) => {
            println!(
                "clippy-sites: {} sites, the pin is {}",
                sites.len(),
                crate::gates::CLIPPY_PIN
            );
            verdicts.push(format!(
                "- clippy-sites: ok - {} sites against a pin of {}",
                sites.len(),
                crate::gates::CLIPPY_PIN
            ));
        }
        Err(msg) => {
            eprintln!("clippy-sites: {msg}");
            verdicts.push(format!("- clippy-sites: **red** - {msg}"));
            red.push("clippy-sites");
        }
    }

    // The cast list, from the same stream: the rows the flag added are the ones
    // `casts` is about, and it reads them without running clippy again.
    if crate::casts::check_text(&text) == 0 {
        verdicts.push("- casts: ok - every narrowing cast is named, or says why it is safe".to_string());
    } else {
        verdicts.push("- casts: **red** - the list and the tree disagree".to_string());
        red.push("casts");
    }

    // The documents, against the pin the count above was measured with.
    if clippy_sites::pin_scan() == 0 {
        verdicts.push(format!(
            "- clippy-pin-scan: ok - no document states a count of its own against the pin of {}",
            crate::gates::CLIPPY_PIN
        ));
    } else {
        verdicts.push("- clippy-pin-scan: **red** - a document states a count of its own".to_string());
        red.push("clippy-pin-scan");
    }

    if red.is_empty() {
        println!("clippy: 3 checks, all ok");
    } else {
        println!("clippy: 3 checks, {} red: {}", red.len(), red.join(", "));
    }
    crate::tables::summary(&verdicts);
    if red.is_empty() { 0 } else { 1 }
}
