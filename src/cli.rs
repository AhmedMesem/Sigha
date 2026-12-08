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
