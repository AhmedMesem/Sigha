#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fileconv::util::Res;
use lawha as wui;
use lawha::text::{Font, Fonts};

/// The usage text, printed by --help on stdout and by an unknown argument on
/// stderr. One copy, so the two cannot drift apart.
const USAGE: &str = concat!(
    "usage: sigha <input> <output> converts | sigha <file> opens the window on that file | no positional paths opens the window [--open <file>] [--shot out.png] [--bench N] [--idle N] [--tick N] [--size WxH] [--frames] | --doctor | --matrix | --pe <file.exe> | --elf <file.so>\n",
    "       --term-cmd <cmd> with SIGHA_SCENE=term and --shot paints the terminal tab\n",
    "       the grid dumper is harness/bin/term_probe, not this binary\n",
    "       sigha --mcp [--root DIR]... [--allow-direct-writes]\n",
    "                                      (the tool server on stdin and stdout, for an agent;\n",
    "                                       with no --root it may touch no path at all, and without\n",
    "                                       --allow-direct-writes it will not replace a file that is there)\n",
    "       sigha --zip-dir <dir> <out.zip> writes every file under <dir> into a zip and reads it back\n",
    "       sigha --get <url> --out <path> [--deadline-ms N] [--max-bytes N] [--resume-from N]\n",
    "       --max-bytes N refuses a response larger than N bytes; it does not cut one short\n",
    "       sigha --fetch <address> --root <dir> --out <file> [--cap N] [--workers N] [--attempts N]\n",
    "       a live stream is refused by name: it has no last frame to check, and a file this program cannot check is not one it will call whole\n",
    "SIGHA_BACKEND=vulkan|cpu pins a renderer; any other value, or a pinned backend that cannot start or is not the one drawing, exits 2\n",
    "       sigha --help prints this and exits 0; sigha --version prints the version and exits 0\n",
    "       sigha --licenses prints the third-party notices this program carries and exits 0\n",
);

fn main() {
    let mut opts = wui::DemoOpts::default();
    let mut args = std::env::args().skip(1);
    let mut paths: Vec<String> = Vec::new();
    let mut open: Option<String> = None;
    let mut get: Option<String> = None;
    let mut out: Option<String> = None;
    let mut net = fileconv::net::Options::default();
    let mut roots: Vec<String> = Vec::new();
    let mut mcp = false;
    let mut allow_direct_writes = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "--version" | "-V" => {
                // the commit, not only compiled in: an installed package whose file name
                // has been lost is identified by the binary or by nothing, and the file
                // names carry it only for the artifact somebody still has a name for
                println!("sigha {} ({})", fileconv::VERSION, fileconv::build_stamp());
                std::process::exit(0);
            }
            "--doctor" => std::process::exit(fileconv::doctor::run()),
            // A bare exe carries no NOTICE beside it, so it has to be able to produce
            // its own: the licence obligation travels with the binary, not with a zip.
            "--licenses" => {
                print!("{}", fileconv::notice::TEXT);
                std::process::exit(0);
            }
            "--mcp" => mcp = true,
            "--allow-direct-writes" => allow_direct_writes = true,
            "--root" => match args.next() {
                Some(dir) => roots.push(dir),
                None => {
                    eprintln!("--root needs a directory: the folder the tool server may use");
                    std::process::exit(2);
                }
            },
            "--fetch" => std::process::exit(fileconv::fetch::cli::run(args.collect())),
            "--pe" => std::process::exit(pe_report(args.next())),
            "--elf" => std::process::exit(elf_report(args.next())),
            "--zip-dir" => std::process::exit(fileconv::zip_dir::run(args.next(), args.next())),
            "--matrix" => {
                print!("{}", fileconv::matrix::report());
                std::process::exit(0);
            }
            "--get" => get = args.next(),
            "--out" => out = args.next(),
            "--deadline-ms" => net.deadline = std::time::Duration::from_millis(number(args.next(), "--deadline-ms")),
            "--max-bytes" => net.max_bytes = number(args.next(), "--max-bytes"),
            "--resume-from" => net.resume_from = number(args.next(), "--resume-from"),
            "--open" => match args.next() {
                Some(file) => open = Some(file),
                None => {
                    eprintln!("--open needs a file: the one the window should open");
                    std::process::exit(2);
                }
            },
            "--shot" => opts.shot = args.next(),
            "--term-cmd" => opts.term.cmd = args.next(),
            "--bench" => opts.bench = args.next().and_then(|s| s.parse().ok()),
            "--frames" => opts.frames = true,
            "--idle" => opts.idle = args.next().and_then(|s| s.parse().ok()),
            "--tick" => opts.tick = args.next().and_then(|s| s.parse().ok()),
            "--size" => {
                if let Some(s) = args.next()
                    && let Some((w, h)) = s.split_once('x') {
                        opts.width = w.parse().unwrap_or(opts.width);
                        opts.height = h.parse().unwrap_or(opts.height);
                        opts.size_set = true;
                    }
            }
            other if !other.starts_with('-') => paths.push(other.to_string()),
            other => {
                eprintln!("unknown arg: {other}");
                eprint!("{USAGE}");
                std::process::exit(2);
            }
        }
    }

    if mcp {
        std::process::exit(fileconv::mcp::serve_stdio(roots, allow_direct_writes));
    }

    if !roots.is_empty() {
        eprintln!("--root is a folder the tool server may use, and it only means something with --mcp");
        std::process::exit(2);
    }

    if allow_direct_writes {
        eprintln!("--allow-direct-writes is a decision about the tool server, and it only means something with --mcp");
        std::process::exit(2);
    }

    if let Some(url) = get {
        let Some(out) = out else {
            eprintln!("--get needs --out <path> to write the bytes to");
            std::process::exit(2);
        };
        std::process::exit(fileconv::cli::fetch_to(&url, &out, &net));
    }

    match fileconv::cli::launch(&paths, open.as_deref()) {
        Ok(fileconv::cli::Launch::Window(file)) => opts.open = file,
        Ok(fileconv::cli::Launch::Convert) => {
            std::process::exit(fileconv::cli::convert_paths(&paths));
        }
        Err(why) => {
            // One line naming the path, then no window: an empty window over a
            // file that is not there is worse than a sentence saying so.
            eprintln!("sigha: {why}");
            std::process::exit(2);
        }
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

fn number(value: Option<String>, flag: &str) -> u64 {    match value.as_deref().map(|s| s.parse::<u64>()) {
        Some(Ok(n)) => n,
        _ => {
            eprintln!("{flag} needs a number");
            std::process::exit(2);
        }
    }
}

/// Read a Windows executable or library and print what its headers, sections
/// and tables say. The report goes to stdout; a file that cannot be read says
/// why on stderr and exits 1.
fn pe_report(path: Option<String>) -> i32 {
    let Some(path) = path else {
        eprintln!("--pe needs a file to read");
        return 2;
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("sigha: {path}: {e}");
            return 1;
        }
    };
    match fileconv::formats::pe::read(&bytes) {
        Ok(pe) => {
            print!("{}", pe.report(&path, bytes.len()));
            0
        }
        Err(e) => {
            eprintln!("sigha: {path}: {e}");
            1
        }
    }
}

/// Read a Unix executable, shared object or object file and print what its
/// header, segments, sections, dynamic entries and symbols say. The report goes
/// to stdout; a file that cannot be read says why on stderr and exits 1.
fn elf_report(path: Option<String>) -> i32 {
    let Some(path) = path else {
        eprintln!("--elf needs a file to read");
        return 2;
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("sigha: {path}: {e}");
            return 1;
        }
    };
    match fileconv::formats::elf::read(&bytes) {
        Ok(elf) => {
            print!("{}", elf.report(&path, bytes.len()));
            0
        }
        Err(e) => {
            eprintln!("sigha: {path}: {e}");
            1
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
