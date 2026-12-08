















use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_MODEL: &str = "Qari-OCR-0.2.2.1-VL-2B-Instruct-merged.Q4_K_M.gguf";
const DEFAULT_MMPROJ: &str = "Qari-OCR-0.2.2.1-VL-2B-Instruct-merged.mmproj-Q8_0.gguf";

#[derive(Debug)]
struct Row {
    threads: usize,
    vision: f64,
    prefill: f64,
    decode: f64,
    rate: f64,
}

pub fn run(args: &[String]) -> i32 {
    let mut positional: Vec<&str> = Vec::new();
    let mut threads = vec![1usize, 2, 4];
    let mut tokens = 40usize;
    let mut bin: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--threads" => match it.next().map(|v| parse_threads(v)) {
                Some(Some(list)) => threads = list,
                _ => {
                    eprintln!("xtask thread-sweep: --threads wants a list like 1,2,4");
                    return 2;
                }
            },
            "--tokens" => match it.next().and_then(|v| v.parse().ok()) {
                Some(n) => tokens = n,
                None => {
                    eprintln!("xtask thread-sweep: --tokens wants a count");
                    return 2;
                }
            },
            "--bin" => match it.next() {
                Some(p) => bin = Some(PathBuf::from(p)),
                None => {
                    eprintln!("xtask thread-sweep: --bin wants a path");
                    return 2;
                }
            },
            other if other.starts_with("--") => {
                eprintln!("xtask thread-sweep: unknown argument {other}");
                return 2;
            }
            other => positional.push(other),
        }
    }
    let model = positional.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_MODEL));
    let mmproj = positional.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_MMPROJ));

    let Some(root) = crate::repo_root() else {
        eprintln!("thread-sweep: not inside the repository");
        return 2;
    };
    let page = root.join("crates/sigha-codecs/data/page2.ppm");
    if !page.is_file() {
        eprintln!("thread-sweep: missing page {}", page.display());
        return 2;
    }
    let Some(bin) = bin.or_else(|| release_binary(&root)) else {
        eprintln!(
            "thread-sweep: no release binary at {} (cargo build --release -p sigha-codecs)",
            target_dir(&root).join("release/sigha-ocr").display()
        );
        return 2;
    };
    
    
    if !model.is_file() {
        eprintln!(
            "thread-sweep: missing model {} (this repository does not carry the GGUF; pass MODEL.gguf MMPROJ.gguf)",
            model.display()
        );
        return 2;
    }
    if !mmproj.is_file() {
        eprintln!("thread-sweep: missing mmproj {}", mmproj.display());
        return 2;
    }

    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    println!(
        "cores: {cores}   page: crates/sigha-codecs/data/page2.ppm   model: {}   decode tokens: {tokens}",
        model.display()
    );
    println!(
        "{:<8} {:>9} {:>10} {:>9} {:>12} {:>9}",
        "threads", "vision_s", "prefill_s", "decode_s", "decode_tok_s", "total_s"
    );

    for t in &threads {
        let out = Command::new(&bin)
            .arg("ocr")
            .arg("--model")
            .arg(&model)
            .arg("--mmproj")
            .arg(&mmproj)
            .arg("--image")
            .arg(&page)
            .arg("--max-tokens")
            .arg(tokens.to_string())
            .arg("--threads")
            .arg(t.to_string())
            .output();
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                eprintln!("thread-sweep: cannot run {}: {e}", bin.display());
                return 1;
            }
        };
        
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        if !out.status.success() {
            eprintln!("thread-sweep: {} thread(s) failed ({})", t, out.status);
            for line in err.lines().rev().take(3).collect::<Vec<_>>().iter().rev() {
                eprintln!("  {line}");
            }
            return 1;
        }
        let row = match parse_row(*t, &err) {
            Ok(row) => row,
            Err(why) => {
                
                eprintln!("thread-sweep: {t} thread(s): {why}");
                for line in err.lines().rev().take(5).collect::<Vec<_>>().iter().rev() {
                    eprintln!("  {line}");
                }
                return 1;
            }
        };
        println!(
            "{:<8} {:>9.1} {:>10.1} {:>9.1} {:>12.1} {:>9.1}",
            row.threads,
            row.vision,
            row.prefill,
            row.decode,
            row.rate,
            row.vision + row.prefill + row.decode
        );
    }
    0
}

fn parse_threads(value: &str) -> Option<Vec<usize>> {
    let mut list = Vec::new();
    for part in value.split([',', ' ']).filter(|p| !p.is_empty()) {
        list.push(part.parse().ok()?);
    }
    if list.is_empty() {
        None
    } else {
        Some(list)
    }
}

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => root.join("target"),
    }
}

fn release_binary(root: &Path) -> Option<PathBuf> {
    let candidate = target_dir(root).join("release/sigha-ocr");
    candidate.is_file().then_some(candidate)
}


fn number_after(line: &str, needle: &str) -> Option<f64> {
    let rest = &line[line.find(needle)? + needle.len()..];
    let token = rest.split_whitespace().next()?;
    token.parse().ok()
}

fn parse_row(threads: usize, stderr: &str) -> Result<Row, String> {
    let mut vision = None;
    let mut prefill = None;
    let mut decode = None;
    let mut rate = None;
    for line in stderr.lines() {
        let line = line.trim();
        if line.starts_with("vision") && line.ends_with(" s") {
            
            let mut parts = line.split_whitespace().rev();
            let unit = parts.next();
            if unit == Some("s") {
                vision = parts.next().and_then(|v| v.parse::<f64>().ok());
            }
        } else if line.starts_with("prefill") {
            prefill = number_after(line, "tokens in ");
        } else if line.starts_with("decode") && line.contains("tok/s") {
            decode = number_after(line, "tokens in ");
            rate = line
                .split('(')
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|v| v.parse::<f64>().ok());
        }
    }
    let vision = vision.ok_or("no vision timing line in the output")?;
    let prefill = prefill.ok_or("no prefill timing line in the output")?;
    let decode = decode.ok_or("no decode timing line in the output")?;
    let rate = rate.ok_or("no decode rate in the output")?;
    Ok(Row { threads, vision, prefill, decode, rate })
}

