// The terminal's proof instruments: run a command in a real child on a real
// pty, write the grid out as text and as per-cell attributes, and keep the
// child's bytes so the same screen can be rebuilt offline from them. They sit
// in the product binary on purpose: the grid they dump is the one the window
// paints, not a copy of it.

use std::io::Write;
use std::time::{Duration, Instant};

use fileconv::util::Res;
use fileconv::vt::Grid;

use super::term::Term;

/// What the command line asked the terminal instruments to do. All of it is
/// off by default, so the ordinary window path costs nothing.
#[derive(Clone)]
pub struct ProbeOpts {
    /// A command to type at the child.
    pub cmd: Option<String>,
    /// Where the grid dump goes. Nothing written when absent.
    pub dump: Option<String>,
    /// Where the child's own bytes go, for the offline replay.
    pub capture: Option<String>,
    /// Bytes to replay into a fresh grid instead of running anything.
    pub replay: Option<String>,
    /// Grid size. Zero means the default, which is the size a pane opens with.
    pub rows: usize,
    pub cols: usize,
    /// How long a quiet child has to stay quiet before the dump is taken.
    pub settle_ms: u64,
    /// Give up on a child that will not settle.
    pub timeout_ms: u64,
    /// A second size to move the child to after the first command, which is
    /// how a divider drag reaches the child in the window. The dump then holds
    /// what the child printed before the move and after it.
    pub resize: Option<(usize, usize)>,
    /// A second command, typed after the resize.
    pub then: Option<String>,
}

impl Default for ProbeOpts {
    fn default() -> Self {
        ProbeOpts {
            cmd: None,
            dump: None,
            capture: None,
            replay: None,
            rows: 0,
            cols: 0,
            // A shell needs a moment to draw a line and answer; a dump taken
            // before it stops talking is a dump of a half-drawn screen.
            settle_ms: 120,
            timeout_ms: 20_000,
            resize: None,
            then: None,
        }
    }
}

impl ProbeOpts {
    pub fn rows(&self) -> usize {
        if self.rows == 0 {
            24
        } else {
            self.rows
        }
    }

    pub fn cols(&self) -> usize {
        if self.cols == 0 {
            80
        } else {
            self.cols
        }
    }
}

/// True when the command line asked for a terminal instrument rather than a
/// window.
pub fn wanted(opts: &ProbeOpts) -> bool {
    opts.cmd.is_some() || opts.replay.is_some()
}

pub fn run(opts: &ProbeOpts) -> Res<()> {
    if let Some(path) = &opts.replay {
        let bytes = std::fs::read(path).map_err(|e| format!("replay {path}: {e}"))?;
        let mut grid = Grid::new(opts.rows(), opts.cols());
        // The live session parses in passes and the replay does not, so this
        // also proves the grid does not depend on where the passes fell.
        grid.feed(&bytes);
        let dump = dump_text(&grid, opts.rows(), opts.cols());
        write_out(opts.dump.as_deref(), &dump)?;
        println!(
            "term: replayed {} bytes into a {}x{} grid",
            bytes.len(),
            opts.rows(),
            opts.cols()
        );
        return Ok(());
    }
    let cmd = opts
        .cmd
        .clone()
        .ok_or_else(|| "the terminal instrument needs a command".to_string())?;
    let mut term = Term::open(opts.rows(), opts.cols())?;
    if let Some(path) = &opts.capture {
        term.set_capture(path)?;
    }
    drive(&mut term, &cmd, opts.settle_ms, opts.timeout_ms);
    if let Some((rows, cols)) = opts.resize {
        // The same call the window makes when the divider moves: the grid, then
        // the child's own idea of the screen through the pty.
        term.fit(rows, cols)?;
        println!("term: resized to {rows}x{cols}");
        if let Some(next) = &opts.then {
            drive(&mut term, next, opts.settle_ms, opts.timeout_ms);
        }
    }
    let dump = {
        let grid = term.grid.borrow();
        dump_text(&grid, opts.rows(), opts.cols())
    };
    write_out(opts.dump.as_deref(), &dump)?;
    println!(
        "term: {:?} bytes={} passes={} parse_ms={:.2} max_pass_ms={:.2} exit={:?}",
        cmd, term.bytes, term.passes, term.parse_ms, term.max_pass_ms, term.exit
    );
    term.hang_up();
    Ok(())
}

/// Type a command at a live child and wait for it to finish talking.
///
/// The first output is waited for, because a shell draws its prompt before it
/// reads a line: typing sooner puts the echo and the answer on the wrong rows
/// and makes the dump depend on how fast the machine started the shell.
pub fn drive(term: &mut Term, cmd: &str, settle_ms: u64, timeout_ms: u64) {
    let settle = Duration::from_millis(settle_ms.max(20));
    let start = Instant::now();
    let ready = Duration::from_millis(3000);
    while term.bytes == 0 && start.elapsed() < ready {
        term.drain();
        std::thread::sleep(Duration::from_millis(2));
    }
    term.type_line(cmd);
    let mut seen = term.bytes;
    let mut quiet = Instant::now();
    let deadline = Duration::from_millis(timeout_ms.max(2_000));
    while start.elapsed() < deadline {
        term.drain();
        if term.bytes != seen {
            seen = term.bytes;
            quiet = Instant::now();
        } else if quiet.elapsed() >= settle {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The dump both sides of the offline comparison are written in: the size the
/// grid was built at, then the text, then the attributes, then any line whose
/// script needs joining and cannot be drawn joined here.
pub fn dump_text(grid: &Grid, rows: usize, cols: usize) -> String {
    let mut out = String::new();
    out.push_str(&format!("# term grid {rows}x{cols}\n"));
    out.push_str(&grid.text_dump());
    out.push_str("# attrs\n");
    out.push_str(&grid.attrs_dump());
    let needs_joining = grid.unjoined_rows();
    if !needs_joining.is_empty() {
        out.push_str(&format!("# needs-joining rows {needs_joining:?}\n"));
    }
    out
}

fn write_out(path: Option<&str>, body: &str) -> Res<()> {
    match path {
        Some(p) => {
            let mut f = std::fs::File::create(p).map_err(|e| format!("write {p}: {e}"))?;
            f.write_all(body.as_bytes())
                .map_err(|e| format!("write {p}: {e}"))?;
            println!("term: dump {p}");
            Ok(())
        }
        None => {
            print!("{body}");
            Ok(())
        }
    }
}
