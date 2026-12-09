//! The first two commands anyone types.
//!
//! `--help` and `--version` were unknown arguments: the usage block went to
//! stderr and the process exited 2, so the first thing a stranger runs reads as
//! an error. These run the real binary, because the exit status and which stream
//! the text lands on are the whole point, and a function that returns the text
//! would not show either.

use std::process::{Command, Output};

fn sigha(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sigha"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

#[test]
fn help_prints_the_usage_on_stdout_and_exits_zero() {
    let out = sigha(&["--help"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let usage = text(&out.stdout);
    assert!(
        usage.starts_with("usage: sigha"),
        "stdout does not start with the usage line: {usage}"
    );
    assert!(out.stderr.is_empty(), "help wrote to stderr: {}", text(&out.stderr));
    // Both commands are in the usage text, or a person who reads it still does
    // not know they exist.
    assert!(usage.contains("--help") && usage.contains("--version"), "{usage}");
}

#[test]
fn the_short_flags_are_the_same_commands() {
    let help = sigha(&["--help"]);
    let short = sigha(&["-h"]);
    assert_eq!(short.status.code(), Some(0));
    assert_eq!(short.stdout, help.stdout);
    let version = sigha(&["--version"]);
    let short_version = sigha(&["-V"]);
    assert_eq!(short_version.status.code(), Some(0));
    assert_eq!(short_version.stdout, version.stdout);
}

#[test]
fn version_names_the_program_and_the_version_it_was_built_from() {
    let out = sigha(&["--version"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    // the commit is in the line, not only compiled in
    assert_eq!(
        text(&out.stdout),
        format!("sigha {} ({})\n", env!("CARGO_PKG_VERSION"), fileconv::build_stamp())
    );
    let stamp = fileconv::build_stamp();
    let (sha, state) = stamp.split_once('+').expect("the stamp is <sha>+<clean|dirty>");
    assert!(!sha.is_empty(), "the stamp names no commit: {stamp}");
    assert!(
        state == "clean" || state == "dirty" || state == "unknown",
        "unexpected stamp state: {stamp}"
    );
}

#[test]
fn an_unknown_argument_still_exits_two_and_still_says_which_one() {
    let out = sigha(&["--nope"]);
    assert_eq!(out.status.code(), Some(2), "--help swallowed the path that reports a mistake");
    let err = text(&out.stderr);
    assert!(err.contains("unknown arg: --nope"), "{err}");
    assert!(err.contains("usage: sigha"), "the usage did not follow the error: {err}");
    assert!(out.stdout.is_empty(), "an error wrote to stdout: {}", text(&out.stdout));
}
