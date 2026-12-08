




















use std::io::{Read, Write};
use std::os::unix::io::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};


const WL_DISPLAY: u32 = 1;


const DISPLAY_SYNC: u16 = 0;
const DISPLAY_GET_REGISTRY: u16 = 1;

const EV_DISPLAY_ERROR: u16 = 0;


const REGISTRY_BIND: u16 = 0;
const EV_REGISTRY_GLOBAL: u16 = 0;


const EV_CALLBACK_DONE: u16 = 0;


const DDM_GET_DATA_DEVICE: u16 = 1;


const EV_DATA_DEVICE_DATA_OFFER: u16 = 0;
const EV_DATA_DEVICE_SELECTION: u16 = 5;


const OFFER_RECEIVE: u16 = 1;
const EV_DATA_OFFER_OFFER: u16 = 0;




const MIMES: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
];



const SETUP_TIMEOUT: Duration = Duration::from_millis(800);
const DATA_TIMEOUT_MS: i32 = 400;

#[derive(Debug)]
pub enum WlError {
    NoDisplay,
    Io(std::io::Error),
    Protocol(&'static str),
}

impl std::fmt::Display for WlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WlError::NoDisplay => write!(f, "no WAYLAND_DISPLAY"),
            WlError::Io(e) => write!(f, "io: {e}"),
            WlError::Protocol(s) => write!(f, "protocol: {s}"),
        }
    }
}

impl From<std::io::Error> for WlError {
    fn from(e: std::io::Error) -> Self {
        WlError::Io(e)
    }
}




unsafe extern "C" {
    fn pipe(fds: *mut i32) -> i32;
    fn close(fd: i32) -> i32;
    
    
    #[link_name = "read"]
    fn sys_read(fd: i32, buf: *mut core::ffi::c_void, n: usize) -> isize;
    fn poll(fds: *mut PollFd, n: u64, timeout: i32) -> i32;
    pub(super) fn sendmsg(fd: i32, msg: *const MsgHdr, flags: i32) -> isize;
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[repr(C)]
pub(super) struct IoVec {
    pub(super) base: *const u8,
    pub(super) len: usize,
}

#[repr(C)]
pub(super) struct MsgHdr {
    pub(super) name: *const u8,
    pub(super) namelen: u32,
    pub(super) iov: *const IoVec,
    pub(super) iovlen: usize,
    pub(super) control: *const u8,
    pub(super) controllen: usize,
    pub(super) flags: i32,
}

const SOL_SOCKET: i32 = 1;
const SCM_RIGHTS: i32 = 1;
const POLLIN: i16 = 1;



fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}



fn put_str(v: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    put_u32(v, (b.len() + 1) as u32);
    v.extend_from_slice(b);
    v.push(0);
    while v.len() % 4 != 0 {
        v.push(0);
    }
}


fn message(obj: u32, op: u16, body: &[u8]) -> Vec<u8> {
    let size = (8 + body.len()) as u32;
    let mut v = Vec::with_capacity(size as usize);
    put_u32(&mut v, obj);
    put_u32(&mut v, (size << 16) | u32::from(op));
    v.extend_from_slice(body);
    v
}


struct Args<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Args<'a> {
    fn new(b: &'a [u8]) -> Args<'a> {
        Args { b, i: 0 }
    }

    fn u32(&mut self) -> Option<u32> {
        let s = self.b.get(self.i..self.i + 4)?;
        self.i += 4;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        if len == 0 {
            return Some(String::new());
        }
        let s = self.b.get(self.i..self.i + len)?;
        self.i += len;
        while self.i % 4 != 0 {
            self.i += 1;
        }
        
        let text = &s[..len.saturating_sub(1)];
        String::from_utf8(text.to_vec()).ok()
    }
}



pub struct Wl {
    sock: UnixStream,
    next: u32,
}

impl Wl {
    
    
    pub fn connect() -> Result<Wl, WlError> {
        Wl::connect_display(
            std::env::var("WAYLAND_DISPLAY").ok(),
            std::env::var("XDG_RUNTIME_DIR").ok(),
        )
    }

    pub fn connect_display(
        display: Option<String>,
        runtime: Option<String>,
    ) -> Result<Wl, WlError> {
        let name = display.unwrap_or_else(|| "wayland-0".to_string());
        if name.trim().is_empty() {
            return Err(WlError::NoDisplay);
        }
        let path = if name.starts_with('/') {
            std::path::PathBuf::from(&name)
        } else {
            let dir = runtime.ok_or(WlError::NoDisplay)?;
            if dir.trim().is_empty() {
                return Err(WlError::NoDisplay);
            }
            std::path::Path::new(&dir).join(&name)
        };
        let sock = UnixStream::connect(&path).map_err(|_| WlError::NoDisplay)?;
        sock.set_read_timeout(Some(SETUP_TIMEOUT)).ok();
        Ok(Wl { sock, next: 2 })
    }

    fn alloc(&mut self) -> u32 {
        let id = self.next;
        self.next += 1;
        id
    }

    fn send(&mut self, m: &[u8]) -> Result<(), WlError> {
        self.sock.write_all(m)?;
        self.sock.flush()?;
        Ok(())
    }

    
    fn recv(&mut self) -> Option<(u32, u16, Vec<u8>)> {
        let mut h = [0u8; 8];
        self.sock.read_exact(&mut h).ok()?;
        let obj = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
        let word = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        let size = (word >> 16) as usize;
        let op = (word & 0xffff) as u16;
        if size < 8 || size % 4 != 0 || size > 4096 {
            return None;
        }
        let mut body = vec![0u8; size - 8];
        if !body.is_empty() {
            self.sock.read_exact(&mut body).ok()?;
        }
        if obj == WL_DISPLAY && op == EV_DISPLAY_ERROR {
            return None;
        }
        Some((obj, op, body))
    }

    
    
    pub fn read_selection(&mut self) -> Option<String> {
        let registry = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, registry);
        self.send(&message(WL_DISPLAY, DISPLAY_GET_REGISTRY, &b)).ok()?;

        let done1 = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, done1);
        self.send(&message(WL_DISPLAY, DISPLAY_SYNC, &b)).ok()?;

        
        let mut seat: Option<(u32, u32)> = None;
        let mut ddm: Option<(u32, u32)> = None;
        loop {
            let (obj, op, body) = self.recv()?;
            if obj == done1 && op == EV_CALLBACK_DONE {
                break;
            }
            if obj == registry && op == EV_REGISTRY_GLOBAL {
                let mut a = Args::new(&body);
                let name = a.u32()?;
                let iface = a.string()?;
                let version = a.u32()?;
                match iface.as_str() {
                    "wl_seat" => seat = Some((name, version)),
                    "wl_data_device_manager" => ddm = Some((name, version)),
                    _ => {}
                }
            }
        }
        let (seat_name, seat_ver) = seat?;
        let (ddm_name, ddm_ver) = ddm?;

        
        
        let seat_id = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, seat_name);
        put_str(&mut b, "wl_seat");
        put_u32(&mut b, seat_ver.min(5));
        put_u32(&mut b, seat_id);
        self.send(&message(registry, REGISTRY_BIND, &b)).ok()?;

        let ddm_id = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, ddm_name);
        put_str(&mut b, "wl_data_device_manager");
        put_u32(&mut b, ddm_ver.min(3));
        put_u32(&mut b, ddm_id);
        self.send(&message(registry, REGISTRY_BIND, &b)).ok()?;

        let dev = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, dev);
        put_u32(&mut b, seat_id);
        self.send(&message(ddm_id, DDM_GET_DATA_DEVICE, &b)).ok()?;

        let done2 = self.alloc();
        let mut b = Vec::new();
        put_u32(&mut b, done2);
        self.send(&message(WL_DISPLAY, DISPLAY_SYNC, &b)).ok()?;

        
        
        
        let deadline = Instant::now() + SETUP_TIMEOUT;
        let mut offers: Vec<(u32, Vec<String>)> = Vec::new();
        let mut chosen: Option<u32> = None;
        while Instant::now() < deadline {
            let (obj, op, body) = match self.recv() {
                Some(x) => x,
                None => break,
            };
            if obj == dev && op == EV_DATA_DEVICE_DATA_OFFER {
                let mut a = Args::new(&body);
                let id = a.u32()?;
                offers.push((id, Vec::new()));
                continue;
            }
            if obj == dev && op == EV_DATA_DEVICE_SELECTION {
                let mut a = Args::new(&body);
                let id = a.u32()?;
                if id != 0 {
                    chosen = Some(id);
                }
                continue;
            }
            if let Some(o) = offers.iter_mut().find(|(id, _)| *id == obj) {
                if op == EV_DATA_OFFER_OFFER {
                    let mut a = Args::new(&body);
                    if let Some(m) = a.string() {
                        o.1.push(m);
                    }
                }
            }
            if let Some(id) = chosen {
                if offers.iter().any(|(i, m)| *i == id && !m.is_empty()) {
                    break;
                }
            }
        }

        let id = chosen?;
        let mimes = offers.iter().find(|(i, _)| *i == id)?.1.clone();
        let mime = MIMES.iter().find(|m| mimes.iter().any(|x| x == *m))?;
        self.receive(id, mime)
    }

    
    fn receive(&mut self, offer: u32, mime: &str) -> Option<String> {
        let (rfd, wfd) = make_pipe()?;
        let mut b = Vec::new();
        put_str(&mut b, mime);
        let m = message(offer, OFFER_RECEIVE, &b);
        
        let sent = send_with_fd(self.sock.as_raw_fd(), &m, wfd);
        unsafe { close(wfd) };
        if sent.is_none() {
            unsafe { close(rfd) };
            return None;
        }
        let text = read_all(rfd, DATA_TIMEOUT_MS);
        unsafe { close(rfd) };
        String::from_utf8(text?).ok()
    }
}



pub fn read_text() -> Option<String> {
    let mut w = Wl::connect().ok()?;
    w.read_selection()
}



fn make_pipe() -> Option<(RawFd, RawFd)> {
    let mut fds = [0i32; 2];
    let r = unsafe { pipe(fds.as_mut_ptr()) };
    if r != 0 {
        return None;
    }
    Some((fds[0], fds[1]))
}


fn send_with_fd(sock: RawFd, msg: &[u8], fd: RawFd) -> Option<()> {
    let iov = IoVec {
        base: msg.as_ptr(),
        len: msg.len(),
    };
    
    let mut control = [0u8; 24];
    let len = (16 + 4) as usize;
    control[0..8].copy_from_slice(&(len as u64).to_ne_bytes());
    control[8..12].copy_from_slice(&SOL_SOCKET.to_ne_bytes());
    control[12..16].copy_from_slice(&SCM_RIGHTS.to_ne_bytes());
    control[16..20].copy_from_slice(&fd.to_ne_bytes());
    let hdr = MsgHdr {
        name: std::ptr::null(),
        namelen: 0,
        iov: &iov,
        iovlen: 1,
        control: control.as_ptr(),
        controllen: control.len(),
        flags: 0,
    };
    let n = unsafe { sendmsg(sock, &hdr, 0) };
    if n < 0 {
        None
    } else {
        Some(())
    }
}


fn read_all(fd: RawFd, timeout_ms: i32) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let mut p = PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        };
        let ready = unsafe { poll(&mut p, 1, timeout_ms) };
        if ready <= 0 {
            return if out.is_empty() { None } else { Some(out) };
        }
        let n = unsafe { sys_read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > 1 << 20 {
            break;
        }
    }
    Some(out)
}

