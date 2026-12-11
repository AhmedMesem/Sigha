use std::io::Write;

use crate::{convert, Args};

#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    
    Convert { input: String, target: String },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Usage(pub String);

pub fn plan(args: &[String]) -> Result<Plan, Usage> {
    match args {
        [input, target] => {
            if input.is_empty() || target.is_empty() {
                return Err(Usage("an empty path is not a file".into()));
            }
            Ok(Plan::Convert { input: input.clone(), target: target.clone() })
        }
        [] => Err(Usage("no paths: one input and one output".into())),
        [one] => Err(Usage(format!("only {one} was given: a conversion takes an input and an output"))),
        _ => Err(Usage(format!("{} paths were given: a conversion takes one input and one output", args.len()))),
    }
}

/// What the command line asks for once the flags are read.
#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Open the window, on a file when one was named.
    Window(Option<String>),
    /// A conversion: one input and one output, the behaviour paths always had.
    Convert,
}

/// The rule for positional paths, and for `--open`.
///
/// One existing file opens in the window on that file. A person who drags a PDF
/// onto the program expects it to open, and a conversion needs an output path
/// that is not there, so the old answer was a usage line on stderr, from a
/// program built as a GUI binary, into a console that does not exist: silence.
/// Two paths are a conversion, which is what they were. `--open` says the window
/// even when the file could be converted, and a path that is not there is named
/// in one line rather than opening a window on nothing.
pub fn launch(paths: &[String], open: Option<&str>) -> Result<Launch, String> {
    if let Some(p) = open {
        openable(p)?;
        return Ok(Launch::Window(Some(p.to_string())));
    }
    match paths {
        [] => Ok(Launch::Window(None)),
        [one] => {
            openable(one)?;
            Ok(Launch::Window(Some(one.clone())))
        }
        _ => Ok(Launch::Convert),
    }
}

/// A tab needs a file. A missing path and a directory are different answers,
/// because "no such file" sends a person looking for a typo when the path was
/// right and named a folder.
fn openable(p: &str) -> Result<(), String> {
    let path = std::path::Path::new(p);
    if path.is_file() {
        return Ok(());
    }
    if path.exists() {
        Err(format!("not a file: {p}"))
    } else {
        Err(format!("no such file: {p}"))
    }
}

pub fn convert_paths(args: &[String]) -> i32 {
    let plan = match plan(args) {
        Ok(p) => p,
        Err(Usage(why)) => {
            eprintln!("sigha: {why}");
            eprintln!("usage: sigha <input> <output>    the output's extension names the target format");
            return 2;
        }
    };
    match plan {
        Plan::Convert { input, target } => {
            let a = Args { input, target, ..Default::default() };
            match convert(&a) {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(why) => {
                    eprintln!("sigha: {why}");
                    1
                }
            }
        }
    }
}

/// A url fetched through the program a person already has, written to `out`.
///
/// `opts.resume_from` is the length of the file the bytes continue, and the
/// file is appended to only when the server answered a range that starts there.
/// When the server ignored the range and sent the whole file, the file is
/// rewritten from the start: a whole file appended to half a file is a corrupt
/// file that looks finished, which is the worst kind to hand someone.
pub fn fetch_to(url: &str, out: &str, opts: &crate::net::Options) -> i32 {
    let got = match crate::net::fetch(url, opts) {
        Ok(got) => got,
        Err(e) => {
            eprintln!("sigha: {e}");
            return 1;
        }
    };
    let append = opts.resume_from > 0 && !got.range_ignored;
    let from = if append { opts.resume_from } else { 0 };
    if let Err(e) = write_fetched(out, from, &got.bytes) {
        eprintln!("sigha: {e}");
        return 1;
    }
    println!("{}", got.line());
    for hop in &got.redirects {
        println!("  through {hop}");
    }
    0
}

fn write_fetched(path: &str, resume_from: u64, bytes: &[u8]) -> Result<(), String> {
    if resume_from > 0 {
        let have = std::fs::metadata(path)
            .map(|m| m.len())
            .map_err(|e| format!("{path} cannot be read to resume it: {e}"))?;
        if have != resume_from {
            return Err(format!(
                "{path} is {have} bytes and --resume-from says {resume_from}: refusing to append to a file that does not end there"
            ));
        }
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|e| format!("{path}: {e}"))?;
        f.write_all(bytes).map_err(|e| format!("{path}: {e}"))
    } else {
        std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
    }
}

#[cfg(test)]
mod launch_tests {
    use super::{launch, Launch};
    use std::path::PathBuf;

    fn a_file(name: &str) -> String {
        let p = std::env::temp_dir().join(name);
        std::fs::write(&p, b"x").expect("write the fixture");
        p.to_string_lossy().to_string()
    }

    #[test]
    fn no_paths_opens_the_window_on_nothing() {
        assert_eq!(launch(&[], None), Ok(Launch::Window(None)));
    }

    #[test]
    fn one_file_opens_the_window_on_it() {
        let f = a_file("sigha-launch-one.txt");
        assert_eq!(launch(std::slice::from_ref(&f), None), Ok(Launch::Window(Some(f))));
    }

    #[test]
    fn two_paths_stay_a_conversion() {
        let a = a_file("sigha-launch-in.txt");
        assert_eq!(launch(&[a.clone(), "out.jpg".into()], None), Ok(Launch::Convert));
    }

    #[test]
    fn three_paths_stay_a_conversion_so_the_usage_line_names_the_count() {
        let a = a_file("sigha-launch-three.txt");
        assert_eq!(launch(&[a.clone(), a.clone(), a], None), Ok(Launch::Convert));
    }

    #[test]
    fn a_missing_path_is_named_rather_than_opening_an_empty_window() {
        let gone = std::env::temp_dir().join("sigha-launch-not-here.txt");
        let _ = std::fs::remove_file(&gone);
        let err = launch(&[gone.to_string_lossy().to_string()], None).expect_err("must refuse");
        assert!(err.starts_with("no such file: "), "{err}");
    }

    #[test]
    fn a_directory_is_not_a_file_and_says_so() {
        let dir: PathBuf = std::env::temp_dir();
        let err = launch(&[dir.to_string_lossy().to_string()], None).expect_err("must refuse");
        assert!(err.starts_with("not a file: "), "{err}");
    }

    #[test]
    fn open_says_the_window_even_when_the_file_could_be_converted() {
        let f = a_file("sigha-launch-open.png");
        assert_eq!(
            launch(&[], Some(&f)),
            Ok(Launch::Window(Some(f.clone()))),
            "--open with no positional path"
        );
        assert_eq!(
            launch(&[f.clone(), "out.jpg".into()], Some(&f)),
            Ok(Launch::Window(Some(f))),
            "--open wins over a conversion"
        );
    }

    #[test]
    fn open_with_a_missing_path_is_refused() {
        let gone = std::env::temp_dir().join("sigha-launch-open-gone.txt");
        let _ = std::fs::remove_file(&gone);
        assert!(launch(&[], Some(&gone.to_string_lossy())).is_err());
    }
}
