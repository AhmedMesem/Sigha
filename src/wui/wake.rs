

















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
const EFD_NONBLOCK: i32 = 0x0000_0800;
#[cfg(unix)]
const EFD_CLOEXEC: i32 = 0x0008_0000;

#[cfg(unix)]
unsafe extern "C" {
    fn eventfd(initval: u32, flags: i32) -> i32;
    fn poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
}


#[cfg(unix)]
pub struct Waker {
    fd: Fd,
}

#[cfg(unix)]
impl Waker {
    pub fn new() -> Result<Waker, String> {
        
        
        let fd = unsafe { eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC) };
        if fd < 0 {
            return Err(format!(
                "eventfd: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Waker { fd })
    }

    pub fn fd(&self) -> Fd {
        self.fd
    }

    
    
    
    pub fn wake(&self) {
        let one: u64 = 1;
        unsafe {
            write(self.fd, &one as *const u64 as *const c_void, 8);
        }
    }

    
    
    
    pub fn drain(&self) {
        loop {
            let mut buf: u64 = 0;
            let n = unsafe { read(self.fd, &mut buf as *mut u64 as *mut c_void, 8) };
            if n != 8 {
                return; 
            }
        }
    }
}

#[cfg(unix)]
impl Drop for Waker {
    fn drop(&mut self) {
        unsafe {
            close(self.fd);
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
extern "system" {
    fn CreateEventW(attrs: *const c_void, manual_reset: i32, initial: i32, name: *const u16) -> Fd;
    fn SetEvent(handle: Fd) -> i32;
    fn ResetEvent(handle: Fd) -> i32;
    fn CloseHandle(handle: Fd) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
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
