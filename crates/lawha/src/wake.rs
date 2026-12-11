use std::ffi::c_void;

#[cfg(unix)]
pub type Fd = std::os::fd::RawFd;
#[cfg(windows)]
pub type Fd = std::os::windows::io::RawHandle;

#[cfg(unix)]
#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[cfg(unix)]
const POLLIN: i16 = 0x001;

#[cfg(unix)]
unsafe extern "C" {
    fn pipe(fds: *mut i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
}

#[cfg(unix)]
const F_SETFD: i32 = 2;
#[cfg(unix)]
const F_SETFL: i32 = 4;
#[cfg(unix)]
const FD_CLOEXEC: i32 = 1;

#[cfg(all(unix, target_os = "linux"))]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(all(unix, not(target_os = "linux")))]
const O_NONBLOCK: i32 = 0x0004;

/// A pipe, one byte per wake, read end polled and write end written to.
///
/// It was an eventfd, which exists on Linux and nowhere else: on macOS the app
/// failed to link at all with `Undefined symbols for architecture arm64:
/// "_eventfd"`. A pipe is the same thing everywhere unix is - a file descriptor
/// that turns readable when something writes to it and stays readable until the
/// reader drains it - which is exactly what the loop below asks for.
#[cfg(unix)]
pub struct Waker {
    read: Fd,
    write: Fd,
}

#[cfg(unix)]
impl Waker {
    pub fn new() -> Result<Waker, String> {
        let mut fds = [0i32; 2];
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return Err(format!("pipe: {}", std::io::Error::last_os_error()));
        }
        let (read, write) = (fds[0], fds[1]);
        for fd in [read, write] {
            // Close on exec, and non-blocking so a wake never waits for a reader
            // and a drain never waits for a writer.
            unsafe {
                fcntl(fd, F_SETFD, FD_CLOEXEC);
                let flags = fcntl(fd, F_SETFL, O_NONBLOCK);
                if flags < 0 {
                    let e = std::io::Error::last_os_error();
                    close(read);
                    close(write);
                    return Err(format!("fcntl(O_NONBLOCK): {e}"));
                }
            }
        }
        Ok(Waker { read, write })
    }

    pub fn fd(&self) -> Fd {
        self.read
    }

    pub fn wake(&self) {
        let one: u8 = 1;
        // A full pipe means a wake is already pending and undrained, which is
        // the same state this call was asking for, so a refusal is not an error.
        unsafe {
            write(self.write, &one as *const u8 as *const c_void, 1);
        }
    }

    pub fn drain(&self) {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe { read(self.read, buf.as_mut_ptr() as *mut c_void, buf.len()) };
            if n <= 0 {
                return;
            }
        }
    }
}

#[cfg(unix)]
impl Drop for Waker {
    fn drop(&mut self) {
        unsafe {
            close(self.read);
            close(self.write);
        }
    }
}

#[cfg(unix)]
pub fn wait(fds: &[Fd], timeout: Option<std::time::Duration>) -> Result<Vec<Fd>, String> {
    let mut set: Vec<PollFd> = fds
        .iter()
        .map(|&fd| PollFd { fd, events: POLLIN, revents: 0 })
        .collect();
    let ms = match timeout {
        None => -1,
        Some(d) => {
            
            let ms = d.as_micros().div_ceil(1000);
            ms.min(i32::MAX as u128) as i32
        }
    };
    let n = unsafe { poll(set.as_mut_ptr(), set.len() as u64, ms) };
    if n < 0 {
        let e = std::io::Error::last_os_error();
        
        if e.kind() == std::io::ErrorKind::Interrupted {
            return Ok(Vec::new());
        }
        return Err(format!("poll: {e}"));
    }
    Ok(set
        .iter()
        .filter(|p| p.revents & POLLIN != 0)
        .map(|p| p.fd)
        .collect())
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attrs: *const c_void, manual_reset: i32, initial: i32, name: *const u16) -> Fd;
    fn SetEvent(handle: Fd) -> i32;
    fn ResetEvent(handle: Fd) -> i32;
    fn CloseHandle(handle: Fd) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn MsgWaitForMultipleObjects(
        count: u32,
        handles: *const Fd,
        wait_all: i32,
        milliseconds: u32,
        wake_mask: u32,
    ) -> u32;
}

#[cfg(windows)]
const QS_ALLINPUT: u32 = 0x04FF;
#[cfg(windows)]
const WAIT_OBJECT_0: u32 = 0;
#[cfg(windows)]
const WAIT_TIMEOUT: u32 = 258;
#[cfg(windows)]
const INFINITE: u32 = 0xFFFF_FFFF;

#[cfg(windows)]
pub struct Waker {
    handle: Fd,
}

#[cfg(windows)]
impl Waker {
    pub fn new() -> Result<Waker, String> {
        
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if handle.is_null() {
            return Err(format!("CreateEventW: {}", std::io::Error::last_os_error()));
        }
        Ok(Waker { handle })
    }

    pub fn fd(&self) -> Fd {
        self.handle
    }

    pub fn wake(&self) {
        unsafe {
            SetEvent(self.handle);
        }
    }

    pub fn drain(&self) {
        unsafe {
            ResetEvent(self.handle);
        }
    }
}

#[cfg(windows)]
unsafe impl Send for Waker {}
#[cfg(windows)]
unsafe impl Sync for Waker {}

#[cfg(windows)]
impl Drop for Waker {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
pub fn wait(fds: &[Fd], timeout: Option<std::time::Duration>) -> Result<Vec<Fd>, String> {
    let ms = match timeout {
        Some(d) => d.as_millis().min(INFINITE as u128 - 1) as u32,
        None => INFINITE,
    };
    let n = fds.len() as u32;
    let r = unsafe { MsgWaitForMultipleObjects(n, fds.as_ptr(), 0, ms, QS_ALLINPUT) };
    if r == WAIT_TIMEOUT {
        return Ok(Vec::new());
    }
    if r == WAIT_OBJECT_0 + n {
        
        return Ok(Vec::new());
    }
    if r >= WAIT_OBJECT_0 && r < WAIT_OBJECT_0 + n {
        return Ok(vec![fds[(r - WAIT_OBJECT_0) as usize]]);
    }
    Err(format!("MsgWaitForMultipleObjects: {}", std::io::Error::last_os_error()))
}

#[cfg(all(test, unix))]
mod waker_tests {
    use super::*;
    use std::time::Duration;

    /// The wake has to actually arrive: a waker that never fires would hang the
    /// window with no error anywhere, which is worse than the link failure the
    /// pipe replaced.
    #[test]
    fn a_wake_turns_the_fd_readable_until_it_is_drained() {
        let w = Waker::new().expect("a waker");
        let quiet = wait(&[w.fd()], Some(Duration::from_millis(20))).expect("poll");
        assert!(quiet.is_empty(), "nothing has woken it yet");

        w.wake();
        let woke = wait(&[w.fd()], Some(Duration::from_millis(500))).expect("poll");
        assert_eq!(woke, vec![w.fd()], "a wake makes the fd readable");

        w.drain();
        let quiet = wait(&[w.fd()], Some(Duration::from_millis(20))).expect("poll");
        assert!(quiet.is_empty(), "draining clears it, so the loop sleeps again");

        // Several wakes before one drain still read as one wake and then clear.
        w.wake();
        w.wake();
        let woke = wait(&[w.fd()], Some(Duration::from_millis(500))).expect("poll");
        assert_eq!(woke, vec![w.fd()]);
        w.drain();
        let quiet = wait(&[w.fd()], Some(Duration::from_millis(20))).expect("poll");
        assert!(quiet.is_empty());
    }
}
