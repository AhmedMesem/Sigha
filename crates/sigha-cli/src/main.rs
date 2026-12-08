#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fileconv::util::Res;
use fileconv::wui;
use fileconv::wui::text::{Font, Fonts};

fn main() {
    let mut opts = wui::DemoOpts::default();
    let mut args = std::env::args().skip(1);
    
    let mut paths: Vec<String> = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--doctor" => std::process::exit(fileconv::doctor::run()),
            "--matrix" => {
                print!("{}", fileconv::matrix::report());
                std::process::exit(0);
            }
            "--shot" => opts.shot = args.next(),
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
                eprintln!("SIGHA_BACKEND=vulkan|cpu pins a renderer; any other value, or a pinned backend that cannot start or is not the one drawing, exits 2");
                std::process::exit(2);
            }
        }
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

fn run(opts: wui::DemoOpts) -> Res<()> {
    
    let arabic = fileconv::font_source::face(fileconv::font_source::Slot::Arabic)?;
    let latin = fileconv::font_source::face(fileconv::font_source::Slot::Latin)?;
    let fonts = Fonts {
        arabic: Font::from_bytes(arabic.bytes)?,
        latin: Font::from_bytes(latin.bytes)?,
    };
    wui::run(opts, fonts)
}
