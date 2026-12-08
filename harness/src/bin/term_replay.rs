// The terminal's second instrument: one scenario, two independent paths to the
// same screen, compared byte for byte.
//
// The first path runs a real child on a real pty and lets the window's own
// reader feed the grid in passes, capturing the child's bytes as they go. The
// second path throws the child away and feeds those same bytes into a fresh
// grid in one go. If the two dumps agree, the screen is a function of the bytes
// and not of how they happened to arrive, which is what makes a VT bug
// reproducible instead of a story about timing.
//
// Why this exists, in one line: every measurement that went wrong on this
// project went wrong by agreeing with itself. This one is built so that it can
// disagree — the second half shares no code with the first except the parser.
//
// usage: term_replay --cmd "printf 'x\n'" [--rows N] [--cols N]
//                    [--settle MS] [--timeout MS] [--keep DIR]
//        term_replay --scenarios          (runs the built-in set)

use fileconv::wui::term_probe::{self, ProbeOpts};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn number(args: &[String], name: &str) -> Option<usize> {
    arg(args, name).and_then(|v| v.parse().ok())
}

/// One scenario: a name and the command a shell is asked to run.
#[derive(Clone)]
struct Case {
    name: &'static str,
    cmd: &'static str,
}

/// The built-in set. Each one is a thing the grid can get wrong in a way that
/// only shows up when the bytes are split differently: colour state that must
/// survive a pass boundary, a wide line that must wrap at the pane's column, an
/// alternate screen that must come back to the same primary screen, and a flood
/// far larger than one pass.
const CASES: &[Case] = &[
    Case { name: "plain", cmd: "printf 'alpha\\nbeta\\n'" },
    Case { name: "colour", cmd: "printf '\\033[31mred\\033[0m \\033[1;44mbold\\033[0m\\n'" },
    Case { name: "wrap", cmd: "printf '%0300d\\n' 0" },
    Case { name: "altscreen", cmd: "printf 'before\\n\\033[?1049hfull screen\\033[?1049lafter\\n'" },
    Case { name: "cursor", cmd: "printf '\\033[?25lhidden\\033[?25h\\n'" },
    Case { name: "flood", cmd: "seq 200000" },
];

/// Run one case through both paths and compare. Returns true when they agree.
fn one(case: &Case, dir: &std::path::Path, rows: usize, cols: usize, settle: u64, timeout: u64, selftest: bool) -> bool {
    let live_dump = dir.join(format!("{}-live.txt", case.name));
    let capture = dir.join(format!("{}-child.bin", case.name));
    let back_dump = dir.join(format!("{}-replay.txt", case.name));

    let mut live = ProbeOpts::default();
    live.cmd = Some(case.cmd.to_string());
    live.capture = Some(capture.to_string_lossy().into_owned());
    live.dump = Some(live_dump.to_string_lossy().into_owned());
    live.rows = rows;
    live.cols = cols;
    live.settle_ms = settle;
    live.timeout_ms = timeout;
    if let Err(e) = term_probe::run(&live) {
        println!("term: {} live half failed: {e}", case.name);
        return false;
    }

    let mut back = ProbeOpts::default();
    back.replay = Some(capture.to_string_lossy().into_owned());
    back.dump = Some(back_dump.to_string_lossy().into_owned());
    back.rows = rows;
    back.cols = cols;
    if let Err(e) = term_probe::run(&back) {
        println!("term: {} replay half failed: {e}", case.name);
        return false;
    }

    let a = std::fs::read_to_string(&live_dump).unwrap_or_default();
    let b = std::fs::read_to_string(&back_dump).unwrap_or_default();
    let bytes = std::fs::metadata(&capture).map(|m| m.len()).unwrap_or(0);
    // A comparison that cannot fail is not a check. Cutting the child's bytes in
    // half must produce a different screen; if it does not, this instrument is
    // measuring nothing and says so.
    let mut can_fail = true;
    if selftest {
        let raw = std::fs::read(&capture).unwrap_or_default();
        let cut = dir.join(format!("{}-cut.bin", case.name));
        let _ = std::fs::write(&cut, &raw[..raw.len() * 3 / 5]);
        let cut_dump = dir.join(format!("{}-cut.txt", case.name));
        let mut short = ProbeOpts::default();
        short.replay = Some(cut.to_string_lossy().into_owned());
        short.dump = Some(cut_dump.to_string_lossy().into_owned());
        short.rows = rows;
        short.cols = cols;
        let _ = term_probe::run(&short);
        let c = std::fs::read_to_string(&cut_dump).unwrap_or_default();
        if c == a {
            println!(
                "term: {} CANNOT FAIL — the first {} of {} bytes produced the same grid as all of them, so the comparison proves nothing",
                case.name,
                raw.len() * 3 / 5,
                raw.len()
            );
            can_fail = false;
        } else {
        println!("term: {} can-fail ok — the first {} of {} bytes gave a different grid, as it must", case.name, raw.len() * 3 / 5, raw.len());
        }
    }
    if a == b {
        println!(
            "term: {} ok — {} bytes of child output, {} lines of grid, identical in both paths",
            case.name,
            bytes,
            a.lines().count()
        );
        return can_fail;
    }
    println!(
        "term: {} DIFFERS — {} bytes of child output, live {} lines, replay {} lines",
        case.name,
        bytes,
        a.lines().count(),
        b.lines().count()
    );
    for (i, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            println!("term: {} first difference at row {i}", case.name);
            println!("term:   live   {x:?}");
            println!("term:   replay {y:?}");
            break;
        }
    }
    false
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rows = number(&args, "--rows").unwrap_or(24);
    let cols = number(&args, "--cols").unwrap_or(80);
    let settle = number(&args, "--settle").unwrap_or(150) as u64;
    let timeout = number(&args, "--timeout").unwrap_or(20_000) as u64;
    let dir = match arg(&args, "--keep") {
        Some(d) => std::path::PathBuf::from(d),
        None => std::env::temp_dir().join(format!("term-replay-{}", std::process::id())),
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("term: cannot make {}: {e}", dir.display());
        std::process::exit(2);
    }

    let selftest = args.iter().any(|a| a == "--selftest");
    let cases: Vec<Case> = match arg(&args, "--cmd") {
        Some(cmd) => vec![Case { name: "given", cmd: Box::leak(cmd.into_boxed_str()) }],
        None => CASES.to_vec(),
    };

    let mut pass = 0;
    for case in &cases {
        if one(case, &dir, rows, cols, settle, timeout, selftest) {
            pass += 1;
        }
    }
    println!(
        "term: determinism {pass} of {} scenarios identical between the live run and the offline replay (grid {rows}x{cols}, dumps in {})",
        cases.len(),
        dir.display()
    );
    if pass != cases.len() {
        std::process::exit(1);
    }
}
