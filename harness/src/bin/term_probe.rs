// The terminal's measurement instrument, as its own binary.
//
// The app people install carries no grid dumper: this binary does the dumping,
// and the code it calls is the library's own, so the grid printed here is the
// grid the window paints rather than a second implementation that could drift
// from it.

use fileconv::wui::term_probe::{self, ProbeOpts};

fn main() {
    let mut opts = ProbeOpts::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--cmd" => opts.cmd = args.next(),
            "--dump" => opts.dump = args.next(),
            "--capture" => opts.capture = args.next(),
            "--replay" => opts.replay = args.next(),
            "--rows" => opts.rows = num(args.next(), "--rows") as usize,
            "--cols" => opts.cols = num(args.next(), "--cols") as usize,
            "--settle-ms" => opts.settle_ms = num(args.next(), "--settle-ms"),
            "--resize" => {
                let v = args.next().unwrap_or_default();
                match v.split_once('x').and_then(|(r, c)| {
                    Some((r.parse::<usize>().ok()?, c.parse::<usize>().ok()?))
                }) {
                    Some(rc) => opts.resize = Some(rc),
                    None => {
                        eprintln!("--resize needs rowsxcols, such as 12x50");
                        std::process::exit(2);
                    }
                }
            }
            "--then" => opts.then = args.next(),
            "--timeout-ms" => opts.timeout_ms = num(args.next(), "--timeout-ms"),
            "--help" | "-h" => {
                usage();
                return;
            }
            other => {
                eprintln!("unknown arg: {other}");
                usage();
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = term_probe::run(&opts) {
        eprintln!("term_probe: {e}");
        std::process::exit(1);
    }
}

fn num(value: Option<String>, flag: &str) -> u64 {
    match value.as_deref().map(|s| s.parse::<u64>()) {
        Some(Ok(n)) => n,
        _ => {
            eprintln!("{flag} needs a number");
            std::process::exit(2);
        }
    }
}

fn usage() {
    eprintln!("usage: term_probe --cmd <command> [--dump out.txt] [--capture out.bin] [--rows R] [--cols C]");
    eprintln!("       term_probe --replay out.bin [--dump out.txt] [--rows R] [--cols C]");
    eprintln!("       term_probe --cmd <command> --resize RxC --then <command>   (the divider moving)");
    eprintln!("Runs a command in a real child on a real pty and writes the grid as text and as");
    eprintln!("per-cell attributes, or rebuilds that grid offline from the child's own bytes.");
}
