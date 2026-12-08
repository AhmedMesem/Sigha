#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fileconv::util::Res;
use fileconv::wui;
use fileconv::wui::text::{Font, Fonts};

fn main() {
    let mut opts = wui::DemoOpts::default();
    let mut args = std::env::args().skip(1);
    
    let mut paths: Vec<String> = Vec::new();
    let mut get: Option<String> = None;
    let mut out: Option<String> = None;
    let mut net = fileconv::net::Options::default();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--doctor" => std::process::exit(fileconv::doctor::run()),
            "--fetch" => std::process::exit(fileconv::fetch::cli::run(args.collect())),
            "--matrix" => {
                print!("{}", fileconv::matrix::report());
                std::process::exit(0);
            }
            "--get" => get = args.next(),
            "--out" => out = args.next(),
            "--deadline-ms" => net.deadline = std::time::Duration::from_millis(number(args.next(), "--deadline-ms")),
            "--max-bytes" => net.max_bytes = number(args.next(), "--max-bytes"),
            "--resume-from" => net.resume_from = number(args.next(), "--resume-from"),
            "--shot" => opts.shot = args.next(),
            "--term-cmd" => opts.term.cmd = args.next(),
            "--term-dump" => opts.term.dump = args.next(),
            "--term-capture" => opts.term.capture = args.next(),
            "--term-replay" => opts.term.replay = args.next(),
            "--term-rows" => opts.term.rows = number(args.next(), "--term-rows") as usize,
            "--term-cols" => opts.term.cols = number(args.next(), "--term-cols") as usize,
            "--term-settle-ms" => opts.term.settle_ms = number(args.next(), "--term-settle-ms"),
            "--term-timeout-ms" => opts.term.timeout_ms = number(args.next(), "--term-timeout-ms"),
            "--bench" => opts.bench = args.next().and_then(|s| s.parse().ok()),
            "--idle" => opts.idle = args.next().and_then(|s| s.parse().ok()),
            "--tick" => opts.tick = args.next().and_then(|s| s.parse().ok()),
            "--size" => {
                if let Some(s) = args.next() {
                    if let Some((w, h)) = s.split_once('x') {
                        opts.width = w.parse().unwrap_or(opts.width);
                        opts.height = h.parse().unwrap_or(opts.height);
                        opts.size_set = true;
                    }
                }
            }
            other if !other.starts_with('-') => paths.push(other.to_string()),
            other => {
                eprintln!("unknown arg: {other}");
                eprintln!("usage: sigha <input> <output> | wui [--shot out.png] [--bench N] [--idle N] [--tick N] [--size WxH] | --doctor | --matrix");
                eprintln!("       wui --term-cmd <cmd> [--term-dump out.txt] [--term-capture out.bin] [--term-rows R] [--term-cols C]");
                eprintln!("       wui --term-replay out.bin [--term-dump out.txt] [--term-rows R] [--term-cols C]");
                eprintln!("SIGHA_SCENE=term with --shot paints the terminal tab");
                eprintln!("       sigha --get <url> --out <path> [--deadline-ms N] [--max-bytes N] [--resume-from N]");
                eprintln!("       sigha --fetch <address> --root <dir> --out <file> [--cap N] [--workers N] [--attempts N]");
                eprintln!("       a live stream is refused by name: it has no last frame to check, and a file this program cannot check is not one it will call whole");
                eprintln!("SIGHA_BACKEND=vulkan|cpu pins a renderer; any other value, or a pinned backend that cannot start or is not the one drawing, exits 2");
                std::process::exit(2);
            }
        }
    }

    if let Some(url) = get {
        let Some(out) = out else {
            eprintln!("--get needs --out <path> to write the bytes to");
            std::process::exit(2);
        };
        std::process::exit(fileconv::cli::fetch_to(&url, &out, &net));
    }

    if !paths.is_empty() {
        std::process::exit(fileconv::cli::convert_paths(&paths));
    }

    match run(opts) {
        Ok(()) => {}
        Err(e) => {
            fileconv::trace::log("window", &e);
            eprintln!("wui: {e}");
            std::process::exit(1);
        }
    }
}

fn number(value: Option<String>, flag: &str) -> u64 {
    match value.as_deref().map(|s| s.parse::<u64>()) {
        Some(Ok(n)) => n,
        _ => {
            eprintln!("{flag} needs a number");
            std::process::exit(2);
        }
    }
}

fn run(opts: wui::DemoOpts) -> Res<()> {
    
    let arabic = fileconv::font_source::face(fileconv::font_source::Slot::Arabic)?;
    let latin = fileconv::font_source::face(fileconv::font_source::Slot::Latin)?;
    // The terminal's face is optional: a machine with no fixed-advance face
    // that can hold a grid gets a terminal that says so, not a broken grid.
    let mono = fileconv::font_source::face(fileconv::font_source::Slot::Mono)
        .ok()
        .and_then(|f| Font::from_bytes(f.bytes).ok());
    let fonts = Fonts {
        arabic: Font::from_bytes(arabic.bytes)?,
        latin: Font::from_bytes(latin.bytes)?,
        mono,
    };
    wui::run(opts, fonts)
}
