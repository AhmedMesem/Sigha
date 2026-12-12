// A terminal session: the child on a pty, the grid it writes into, and the
// encoding of keys back to it. The view is in term_view.rs; this is the part
// that owns the process and the bytes.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;
use std::time::Instant;

use super::input::{Event, Key};
#[cfg(unix)]
use super::pty::Pty;
#[cfg(not(unix))]
use self::non_unix_pty::Pty;
use fileconv::vt::Grid;

/// How much output one pass will parse before handing the frame back. A flood
/// is rendered as fast as the machine can, but each pass returns to the event
/// loop, which is where keys are waiting.
const PASS_BUDGET: usize = 256 * 1024;

#[derive(Clone, Copy, Default)]
struct Mods {
    ctrl: bool,
    shift: bool,
    alt: bool,
}

pub struct Term {
    pty: Pty,
    /// The grid is shared with the view, which borrows it while painting.
    /// Nothing holds a borrow across a call: the reader borrows to write, the
    /// painter borrows to read, and both are on the same thread.
    pub grid: Rc<RefCell<Grid>>,
    pub bytes: u64,
    pub passes: u64,
    pub parse_ms: f64,
    pub max_pass_ms: f64,
    /// The child's exit code, once it is gone.
    pub exit: Option<i32>,
    mods: Mods,
    rows: usize,
    cols: usize,
    /// Everything the child wrote, when a proof run asked for it. Off by
    /// default: a flood must not grow a buffer nobody asked to keep.
    capture: Option<std::io::BufWriter<std::fs::File>>,
}

impl Term {
    pub fn open(rows: usize, cols: usize) -> Result<Term, String> {
        let pty = Pty::open(rows as u16, cols as u16)?;
        Ok(Term {
            pty,
            grid: Rc::new(RefCell::new(Grid::new(rows, cols))),
            bytes: 0,
            passes: 0,
            parse_ms: 0.0,
            max_pass_ms: 0.0,
            exit: None,
            mods: Mods::default(),
            rows,
            cols,
            capture: None,
        })
    }

    pub fn fd(&self) -> crate::wake::Fd {
        self.pty.fd()
    }

    pub fn pid(&self) -> u32 {
        self.pty.pid()
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Read what the child wrote into the grid. Returns true when there may be
    /// more waiting, so the caller asks for another frame at once.
    pub fn drain(&mut self) -> bool {
        let mut buf = [0u8; 64 * 1024];
        let mut total = 0usize;
        let mut failed_sink = false;
        loop {
            match self.pty.read(&mut buf) {
                Ok(0) => {
                    self.note_exit();
                    return false;
                }
                Ok(n) => {
                    let t0 = Instant::now();
                    let answer = {
                        let mut grid = self.grid.borrow_mut();
                        grid.feed(&buf[..n]);
                        // A status report or a device attributes request is
                        // answered from the same pass that read it, so the
                        // program asking is never left waiting on a frame.
                        grid.take_reply()
                    };
                    if !answer.is_empty() {
                        self.write(&answer);
                    }
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    self.parse_ms += ms;
                    if ms > self.max_pass_ms {
                        self.max_pass_ms = ms;
                    }
                    if let Some(sink) = self.capture.as_mut()
                        && sink.write_all(&buf[..n]).is_err() {
                            // A capture that cannot be written is not worth
                            // stopping the session over; drop it and say so.
                            failed_sink = true;
                        }
                    if failed_sink {
                        self.capture = None;
                        eprintln!("term: capture failed; the replay will not be written");
                    }
                    self.passes += 1;
                    self.bytes += n as u64;
                    total += n;
                    if total >= PASS_BUDGET {
                        sigha_guardmax::law!(limits, unclassified);
                        return true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return false,
                // A pty master reports the child's death as EIO.
                Err(_) => {
                    self.note_exit();
                    return false;
                }
            }
        }
    }

    fn note_exit(&mut self) {
        if self.exit.is_none() {
            self.exit = self.pty.try_wait().map(|s| s.code().unwrap_or(-1));
            if self.exit.is_none() {
                // The read said the child is gone but the status is not visible
                // yet; the next pass picks it up.
            }
        }
    }

    /// Keep the child's idea of the screen in step with the pane.
    pub fn fit(&mut self, rows: usize, cols: usize) -> Result<(), String> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if rows == self.rows && cols == self.cols {
            return Ok(());
        }
        self.grid.borrow_mut().resize(rows, cols);
        self.pty.resize(rows as u16, cols as u16)?;
        self.rows = rows;
        self.cols = cols;
        Ok(())
    }

    /// Encode one event for the child. Returns true when it was consumed.
    pub fn key(&mut self, ev: &Event) -> bool {
        match ev {
            Event::Modifiers { ctrl, shift, alt, .. } => {
                self.mods = Mods { ctrl: *ctrl, shift: *shift, alt: *alt };
                false
            }
            Event::Text(c) => {
                let mut buf = [0u8; 8];
                let s = c.encode_utf8(&mut buf);
                let mut out = Vec::with_capacity(s.len() + 1);
                if self.mods.alt {
                    out.push(0x1b);
                }
                out.extend_from_slice(s.as_bytes());
                self.write(&out);
                true
            }
            Event::Key { key, pressed: true } => {
                let bytes: &[u8] = match key {
                    Key::Enter => b"\r",
                    Key::Tab if self.mods.shift => b"\x1b[Z",
                    Key::Backspace => b"\x7f",
                    Key::Escape => b"\x1b",
                    Key::Left => b"\x1b[D",
                    Key::Right => b"\x1b[C",
                    Key::Up => b"\x1b[A",
                    Key::Down => b"\x1b[B",
                    Key::Home => b"\x1b[H",
                    Key::End => b"\x1b[F",
                    Key::Delete => b"\x1b[3~",
                    Key::PageUp => b"\x1b[5~",
                    Key::PageDown => b"\x1b[6~",
                    _ => b"",
                };
                if bytes.is_empty() {
                    return false;
                }
                self.write(bytes);
                true
            }
            Event::KeyCode { code, pressed: true } => {
                // Ctrl and a letter: the byte is the letter with its top bits
                // cleared, and the physical key is the right thing to match on,
                // because Ctrl+C must be Ctrl+C whatever the layout says the
                // key would type. Plain letters come through Event::Text, so
                // nothing is sent twice.
                if !self.mods.ctrl {
                    return false;
                }
                match ctrl_byte(*code) {
                    Some(b) => {
                        self.write(&[b]);
                        true
                    }
                    None => false,
                }
            }
            Event::PasteRequested => true,
            _ => false,
        }
    }

    /// What a paste turns into on the wire. Wrapped only when the program asked
    /// for mode 2004: sending the escapes to a program that did not ask puts
    /// them in its input as literal characters.
    pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
        if !bracketed {
            return text.as_bytes().to_vec();
        }
        let mut bytes = Vec::with_capacity(text.len() + 12);
        bytes.extend_from_slice(b"\x1b[200~");
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(b"\x1b[201~");
        bytes
    }

    /// Paste into the child, asking the grid whether the program wants it
    /// wrapped. This is the only place a paste becomes bytes.
    pub fn paste(&mut self, text: &str) {
        let bracketed = self.grid.borrow().bracketed_paste;
        let bytes = Term::paste_bytes(text, bracketed);
        self.write(&bytes);
    }

    /// Type a line at the child and press Return. The instruments drive a
    /// shell the way a person does; the window goes through key() instead.
    pub fn type_line(&mut self, line: &str) {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\r');
        self.write(&bytes);
    }

    /// Keep a copy of everything the child wrote, so the same screen can be
    /// rebuilt offline from those bytes and nothing else.
    pub fn set_capture(&mut self, path: &str) -> Result<(), String> {
        let f = std::fs::File::create(path).map_err(|e| format!("capture {path}: {e}"))?;
        self.capture = Some(std::io::BufWriter::new(f));
        Ok(())
    }

    /// Bytes a terminal protocol produced, straight to the child. A mouse
    /// report is not a paste: it is already the program's own protocol, so it
    /// goes out exactly as encoded.
    pub fn send_bytes(&mut self, bytes: &[u8]) {
        self.write(bytes);
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.exit.is_some() {
            return;
        }
        // A write to a pty master is small and the child's input buffer is
        // large; a short write here would drop a keypress, so a failure is
        // remembered rather than hidden.
        if let Err(e) = self.pty.write_all(bytes)
            && e.kind() != std::io::ErrorKind::WouldBlock {
                self.exit = self.pty.try_wait().map(|s| s.code().unwrap_or(-1));
            }
    }

    pub fn hang_up(&mut self) {
        self.pty.hang_up();
    }
}

/// The control byte for a physical key, when Ctrl is held. `None` for keys that
/// carry no control meaning.
fn ctrl_byte(evdev: u16) -> Option<u8> {
    let c = match evdev {
        16 => b'q', 17 => b'w', 18 => b'e', 19 => b'r', 20 => b't', 21 => b'y',
        22 => b'u', 23 => b'i', 24 => b'o', 25 => b'p',
        30 => b'a', 31 => b's', 32 => b'd', 33 => b'f', 34 => b'g', 35 => b'h',
        36 => b'j', 37 => b'k', 38 => b'l',
        44 => b'z', 45 => b'x', 46 => b'c', 47 => b'v', 48 => b'b', 49 => b'n',
        50 => b'm',
        26 => b'[', 27 => b']', 43 => b'\\', 41 => b'`',
        57 => b' ',
        _ => return None,
    };
    Some(c & 0x1f)
}
/// The pseudo console is a separate layer and is not in this tree yet: the note
/// at the top of `wui/pty.rs` says so, and it lands after the Linux proof. On a
/// platform without it the terminal stays compiled and reports the missing
/// layer where a session would start, instead of the whole build failing on an
/// import. Nothing here pretends a child was started: `open` is the only way to
/// get one, and it always answers with the reason.
#[cfg(not(unix))]
mod non_unix_pty {
    use std::process::ExitStatus;

    // One line on purpose: the window audit reads string literals out of the
    // source, and a continuation makes the literal it sees differ from the
    // sentence registered in the words table by a run of spaces.
    const WHY: &str = "the terminal needs a pseudo console, which this tree does not have on this platform yet";

    pub struct Pty;

    impl Pty {
        pub fn open(_rows: u16, _cols: u16) -> Result<Pty, String> {
            Err(WHY.to_string())
        }
        pub fn fd(&self) -> crate::wake::Fd {
            std::ptr::null_mut()
        }
        pub fn pid(&self) -> u32 {
            0
        }
        pub fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Ok(0)
        }
        pub fn write_all(&mut self, _bytes: &[u8]) -> std::io::Result<()> {
            Ok(())
        }
        pub fn resize(&mut self, _rows: u16, _cols: u16) -> Result<(), String> {
            Err(WHY.to_string())
        }
        pub fn try_wait(&mut self) -> Option<ExitStatus> {
            None
        }
        pub fn hang_up(&mut self) {}
    }
}
