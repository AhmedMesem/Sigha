//! What the ocr command does with an argument it cannot use.
//!
//! Four flags take a value the run cannot do without: `--prompt-file` is the
//! question the model is asked, `--max-tokens` bounds the answer, and
//! `--threads` and `--ctx` size the work. A path that cannot be read used to
//! become an empty prompt, and a number that does not parse used to become the
//! value it was already set to, so a mistyped run asked the model nothing or ran
//! with a size the person did not choose, and the only sign was an answer nobody
//! could place. All four are refused now, by name.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sigha-ocr"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn a_prompt_file_that_cannot_be_read_is_refused_by_name() {
    let missing = std::env::temp_dir()
        .join(format!("sigha-ocr-no-such-{}-prompt.txt", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let path = missing.to_str().expect("utf-8 path");
    let out = run(&["ocr", "--model", "model.gguf", "--prompt-file", path]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "a bad argument exits 2: {err}");
    assert!(err.contains("--prompt-file"), "the refusal names the flag: {err}");
    assert!(err.contains(path), "and the path that could not be read: {err}");
}

#[test]
fn a_max_tokens_that_is_not_a_number_is_refused_by_name() {
    let out = run(&["ocr", "--model", "model.gguf", "--max-tokens", "20x8"]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "a bad argument exits 2: {err}");
    assert!(err.contains("--max-tokens"), "the refusal names the flag: {err}");
    assert!(err.contains("20x8"), "and the value as it was typed: {err}");
}

#[test]
fn a_threads_that_is_not_a_number_is_refused_by_name() {
    let out = run(&["ocr", "--model", "model.gguf", "--threads", "four"]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "a bad argument exits 2: {err}");
    assert!(err.contains("--threads"), "the refusal names the flag: {err}");
    assert!(err.contains("four"), "and the value as it was typed: {err}");
}

#[test]
fn a_ctx_that_is_not_a_number_is_refused_by_name() {
    let out = run(&["ocr", "--model", "model.gguf", "--ctx", "8k"]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "a bad argument exits 2: {err}");
    assert!(err.contains("--ctx"), "the refusal names the flag: {err}");
    assert!(err.contains("8k"), "and the value as it was typed: {err}");
}
