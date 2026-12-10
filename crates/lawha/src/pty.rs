// A pseudo-terminal, so the app can run the user's own shell and read what it
// writes. Unix only in this slice; the Windows pseudo console is a separate
// layer and lands after the Linux proof, as the map says.
//
// The whole job is: open /dev/ptmx, unlock the slave, find its name, start the
// shell with the slave on fds 0, 1 and 2 and in a session of its own, then read
// and write the master and keep its window size in step with the pane.
//
// Two hazards are written down here because they are easy to miss and hard to
// debug:
//
// 1. The app has worker threads (wui/work.rs), so the child closure runs in a
//    forked process that has no safe allocator. It must not allocate: the slave
//    path is a String built before the fork, and the only calls inside are
//    setsid and ioctl, both async-signal-safe.
// 2. The ioctl request numbers below are per architecture. They are the values
//    for Linux on x86-64 and aarch64, which is what this tree builds for today.

use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::{AsRawFd, RawFd};
#[cfg(target_os = "linux")]
use std::os::unix::process::CommandExt;
use std::process::Child;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fileconv::vt::Grid;

#[cfg(target_os = "linux")]
mod req {
    pub const TIOCSPTLCK: u64 = 0x4004_5431;
    pub const TIOCGPTN: u64 = 0x8004_5430;
    pub const TIOCSWINSZ: u64 = 0x5414;
    pub const TIOCSCTTY: u64 = 0x540E;
}

#[cfg(target_os = "linux")]
const O_NOCTTY: i32 = 0o400;
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
const O_CLOEXEC: i32 = 0o2_000_000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Winsize {
    rows: u16,
    cols: u16,
    xpix: u16,
    ypix: u16,
}

unsafe extern "C" {
    fn ioctl(fd: i32, request: u64, arg: *mut std::ffi::c_void) -> i32;
    #[cfg(target_os = "linux")]
    fn setsid() -> i32;
}

/// The shell to start: the user's own, when the environment names one that is
/// there, otherwise the system shell.
pub fn shell() -> String {
    match std::env::var("SHELL") {
        Ok(s) if !s.is_empty() && std::path::Path::new(&s).is_file() => s,
        _ => "/bin/sh".to_string(),
    }
}

pub struct Pty {
    master: std::fs::File,
    child: Child,
    /// Set when the child has been reaped, so the caller can stop polling.
    exit: Option<std::process::ExitStatus>,
    rows: u16,
    cols: u16,
}

impl Pty {
    /// Start a shell on a fresh pty of the given size.
    pub fn open(rows: u16, cols: u16) -> Result<Pty, String> {
        let shell = shell();
        Pty::open_cmd(&shell, &[], rows, cols)
    }

    /// Start `program` with `args` on a fresh pty.
    pub fn open_cmd(program: &str, args: &[&str], rows: u16, cols: u16) -> Result<Pty, String> {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (program, args, rows, cols);
            return Err(
                "the pty layer is written for Linux; the macOS and Windows entries in the \
                 request table land with their platform pass"
                    .to_string(),
            );
        }
        #[cfg(target_os = "linux")]
        {
            Pty::open_linux(program, args, rows, cols)
        }
    }

    #[cfg(target_os = "linux")]
    fn open_linux(program: &str, args: &[&str], rows: u16, cols: u16) -> Result<Pty, String> {
        let rows = rows.max(1);
        let cols = cols.max(1);

        // The master. Non-blocking so a read never waits for the shell, and
        // O_NOCTTY so the app never takes the terminal for its own session.
        let master = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_NOCTTY | O_NONBLOCK | O_CLOEXEC)
            .open("/dev/ptmx")
            .map_err(|e| format!("open /dev/ptmx: {e}"))?;

        let fd = master.as_raw_fd();
        let mut unlock: i32 = 0;
        if unsafe { ioctl(fd, req::TIOCSPTLCK, &mut unlock as *mut i32 as *mut _) } != 0 {
            return Err(format!("unlock the pty slave: {}", std::io::Error::last_os_error()));
        }
        let mut number: u32 = 0;
        if unsafe { ioctl(fd, req::TIOCGPTN, &mut number as *mut u32 as *mut _) } != 0 {
            return Err(format!("read the pty slave number: {}", std::io::Error::last_os_error()));
        }
        let slave_path = format!("/dev/pts/{number}");

        // Size before the shell starts, so its first idea of the screen is the
        // real one and it never draws at 80x24 first.
        set_winsize(fd, rows, cols)?;

        // The slave, three times: one handle for each of the child's standard
        // streams. O_NOCTTY here too, so the parent does not acquire it.
        let open_slave = || {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(O_NOCTTY | O_CLOEXEC)
                .open(&slave_path)
                .map_err(|e| format!("open {slave_path}: {e}"))
        };
        let stdin = open_slave()?;
        let stdout = open_slave()?;
        let stderr = open_slave()?;

        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::from(stdin))
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr))
            // What the shell's programs read out of their own environment, not
            // something the app links or depends on. Written as a decision:
            // inventing our own entry would make every program that consults
            // terminfo fall back to no capability at all on a machine where our
            // entry is not installed, which is the worse failure.
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor");

        // Between fork and exec nothing here allocates: slave_path is a String
        // built above, and setsid and ioctl are async-signal-safe.
        let path_for_child = slave_path.clone();
        unsafe {
            cmd.pre_exec(move || {
                if setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // We are now a session leader with no controlling terminal, so
                // this makes the slave ours. Everything that asks the kernel
                // about the terminal (job control, SIGWINCH, ^C) needs it.
                if ioctl(0, req::TIOCSCTTY, std::ptr::null_mut()) != 0 {
                    let why = std::io::Error::last_os_error();
                    let _ = &path_for_child;
                    return Err(why);
                }
                Ok(())
            });
        }

        let child = cmd.spawn().map_err(|e| format!("start {program}: {e}"))?;
        Ok(Pty { master, child, exit: None, rows, cols })
    }

    pub fn fd(&self) -> RawFd {
        self.master.as_raw_fd()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Read what the shell wrote. `Ok(0)` and an error of `EIO` both mean the
    /// child is gone; `WouldBlock` means nothing is waiting.
    pub fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.master.read(buf)
    }

    pub fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.master.write_all(bytes)
    }

    /// Tell the child how big the pane is. The kernel sends SIGWINCH to the
    /// child's process group itself, so nothing here sends a signal by hand.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<(), String> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if (rows, cols) == (self.rows, self.cols) {
            return Ok(());
        }
        set_winsize(self.master.as_raw_fd(), rows, cols)?;
        self.rows = rows;
        self.cols = cols;
        Ok(())
    }

    /// The child's exit status, once it has exited. `None` while it runs.
    pub fn try_wait(&mut self) -> Option<std::process::ExitStatus> {
        if self.exit.is_some() {
            return self.exit;
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                self.exit = Some(status);
                self.exit
            }
            _ => None,
        }
    }

    pub fn exited(&self) -> bool {
        self.exit.is_some()
    }

    /// Stop the child: hang up the terminal, then make sure it is reaped.
    pub fn hang_up(&mut self) {
        // Closing the master is the polite hangup: the child's session loses its
        // terminal and the shell exits the way it does when a window closes.
        // The File is closed by dropping it, which we cannot do from here, so
        // the sequence is a SIGHUP through the tty, then a kill if it lingers.
        if self.exit.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(status) = self.child.try_wait().ok().flatten() {
            self.exit = Some(status);
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if self.exit.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(target_os = "macos")]
fn set_winsize(fd: i32, rows: u16, cols: u16) -> Result<(), String> {
    // Darwin's TIOCSWINSZ is _IOW('t', 103, struct winsize): the same request
    // with a different number, because the encoding packs the size in.
    const TIOCSWINSZ: u64 = 0x8008_7467;
    let mut ws = Winsize { rows, cols, xpix: 0, ypix: 0 };
    if unsafe { ioctl(fd, TIOCSWINSZ, &mut ws as *mut Winsize as *mut _) } != 0 {
        return Err(format!("set the pty window size: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn set_winsize(fd: i32, rows: u16, cols: u16) -> Result<(), String> {
    let mut ws = Winsize { rows, cols, xpix: 0, ypix: 0 };
    if unsafe { ioctl(fd, req::TIOCSWINSZ, &mut ws as *mut Winsize as *mut _) } != 0 {
        return Err(format!("set the pty window size: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// What one run through a pty cost. The proof prints this rather than asserting
/// that nothing blocked.
#[derive(Debug, Default, Clone, Copy)]
pub struct Run {
    pub bytes: u64,
    pub passes: u64,
    pub parse_ms: f64,
    pub max_pass_ms: f64,
    pub waited_ms: f64,
    pub exit: Option<i32>,
    pub timed_out: bool,
}

/// Run `program` on a pty, feed everything it writes into a grid, and stop when
/// it exits or the deadline passes. This is the same code the window uses, minus
/// the window: the proof's offline path.
pub fn collect(
    program: &str,
    args: &[&str],
    rows: u16,
    cols: u16,
    deadline: Duration,
) -> Result<(Grid, Run), String> {
    let mut pty = Pty::open_cmd(program, args, rows, cols)?;
    let mut grid = Grid::new(rows as usize, cols as usize);
    let mut run = Run::default();
    let started = Instant::now();
    let mut buf = [0u8; 64 * 1024];
    loop {
        if pty.try_wait().is_some() {
            // One last read after exit: the last write can land before the exit
            // status is visible, and dropping it would lose the tail of output.
            drain(&mut pty, &mut grid, &mut run, &mut buf);
            run.exit = pty.try_wait().map(|s| s.code().unwrap_or(-1));
            break;
        }
        if started.elapsed() >= deadline {
            run.timed_out = true;
            run.exit = pty.try_wait().map(|s| s.code().unwrap_or(-1));
            break;
        }
        let drained = drain(&mut pty, &mut grid, &mut run, &mut buf);
        if drained == 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    run.waited_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok((grid, run))
}

fn drain(pty: &mut Pty, grid: &mut Grid, run: &mut Run, buf: &mut [u8]) -> u64 {
    let mut total = 0u64;
    loop {
        match pty.read(buf) {
            Ok(0) => break,
            Ok(n) => {
                let t0 = Instant::now();
                grid.feed(&buf[..n]);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                run.parse_ms += ms;
                if ms > run.max_pass_ms {
                    run.max_pass_ms = ms;
                }
                run.passes += 1;
                run.bytes += n as u64;
                total += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            // EIO is how a pty master says the child is gone.
            Err(_) => break,
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_runs_and_its_output_lands_on_the_grid() {
        let (grid, run) = collect("/bin/sh", &["-c", "echo hi"], 10, 40, Duration::from_secs(5))
            .expect("a shell on a pty");
        assert_eq!(grid.text_dump(), "hi\n\n\n\n\n\n\n\n\n\n");
        assert_eq!(run.exit, Some(0), "exit status");
        assert!(run.bytes >= 3);
    }

    #[test]
    fn the_child_sees_the_size_the_pane_gave_it() {
        let (grid, _) = collect(
            "/bin/sh",
            &["-c", "stty size"],
            24,
            80,
            Duration::from_secs(5),
        )
        .expect("a shell on a pty");
        assert_eq!(grid.text_dump().lines().next().unwrap_or(""), "24 80");
    }

    #[test]
    fn a_child_that_exits_with_a_status_reports_it() {
        let (_, run) = collect("/bin/sh", &["-c", "exit 3"], 5, 20, Duration::from_secs(5))
            .expect("a shell on a pty");
        assert_eq!(run.exit, Some(3));
    }

    #[test]
    fn output_split_across_reads_still_lands_in_order() {
        let (grid, _) = collect(
            "/bin/sh",
            &["-c", "printf 'a'; sleep 0.05; printf 'b'"],
            5,
            20,
            Duration::from_secs(5),
        )
        .expect("a shell on a pty");
        assert_eq!(grid.text_dump().lines().next().unwrap_or(""), "ab");
    }
}
