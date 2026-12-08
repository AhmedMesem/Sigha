






















use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

const OP_GET_INPUT_FOCUS: u8 = 43;
const OP_CREATE_GC: u8 = 55;
const OP_FREE_GC: u8 = 60;
const OP_QUERY_EXTENSION: u8 = 98;

unsafe extern "C" {
    fn shmget(key: i32, size: usize, flags: i32) -> i32;
    fn shmat(id: i32, addr: *const u8, flags: i32) -> *mut u8;
    fn shmdt(addr: *const u8) -> i32;
    fn shmctl(id: i32, cmd: i32, buf: *mut u8) -> i32;
}
const IPC_PRIVATE: i32 = 0;
const IPC_CREAT: i32 = 0o1000;
const IPC_RMID: i32 = 0;

#[derive(Debug)]
pub enum ShmError {
    NoDisplay,
    Io(std::io::Error),
    Protocol(String),
    Auth,
    NoShm,
    
    BadVisual(String),
}

impl std::fmt::Display for ShmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShmError::NoDisplay => write!(f, "no DISPLAY"),
            ShmError::Io(e) => write!(f, "io: {e}"),
            ShmError::Protocol(s) => write!(f, "protocol: {s}"),
            ShmError::Auth => write!(f, "authorisation refused"),
            ShmError::NoShm => write!(f, "server has no MIT-SHM"),
            ShmError::BadVisual(s) => write!(f, "unsupported root visual: {s}"),
        }
    }
}

impl From<std::io::Error> for ShmError {
    fn from(e: std::io::Error) -> Self {
        ShmError::Io(e)
    }
}

fn pad(n: usize) -> usize {
    (4 - (n % 4)) % 4
}



fn cookie_for(path: &str, display: u16) -> Option<(Vec<u8>, Vec<u8>)> {
    let data = std::fs::read(path).ok()?;
    let mut i = 0usize;
    let mut best: Option<(Vec<u8>, Vec<u8>)> = None;
    while i + 2 <= data.len() {
        let family = u16::from_be_bytes([data[i], data[i + 1]]);
        i += 2;
        let mut fields: Vec<&[u8]> = Vec::new();
        let mut ok = true;
        for _ in 0..4 {
            if i + 2 > data.len() {
                ok = false;
                break;
            }
            let n = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
            i += 2;
            if i + n > data.len() {
                ok = false;
                break;
            }
            fields.push(&data[i..i + n]);
            i += n;
        }
        if !ok {
            break;
        }
        let number = String::from_utf8_lossy(fields[2]).to_string();
        let n_ok = number.is_empty() || number.parse::<u16>().ok() == Some(display);
        if family == 0xffff || n_ok {
            best = Some((fields[2].to_vec(), fields[3].to_vec()));
            if n_ok {
                break;
            }
        }
    }
    best
}


struct Segment {
    shmseg: u32,
    ptr: *mut u8,
    len: usize,
}

pub struct X11Shm {
    sock: UnixStream,
    id_base: u32,
    id_mask: u32,
    next_id: u32,
    seq: u16,
    window: u32,
    gc: u32,
    shm_major: u8,
    seg: Option<Segment>,
    w: u32,
    h: u32,
}

impl X11Shm {
    
    
    
    pub fn connect(window: u32) -> Result<X11Shm, ShmError> {
        let display = std::env::var("DISPLAY").map_err(|_| ShmError::NoDisplay)?;
        let (host, num) = display
            .rsplit_once(':')
            .map(|(h, n)| (h, n.split('.').next().unwrap_or("0")))
            .ok_or(ShmError::NoDisplay)?;
        let num: u16 = num.parse().map_err(|_| ShmError::NoDisplay)?;
        if !host.is_empty() && host != "unix" {
            return Err(ShmError::NoDisplay);
        }
        let abstract_name = format!("\0/tmp/.X11-unix/X{num}");
        let mut sock = UnixStream::connect(&abstract_name)
            .or_else(|_| UnixStream::connect(format!("/tmp/.X11-unix/X{num}")))?;
        sock.set_read_timeout(Some(std::time::Duration::from_millis(2000))).ok();

        let auth_path = std::env::var("XAUTHORITY").ok().or_else(|| {
            let home = std::env::var("HOME").unwrap_or_default();
            if home.is_empty() {
                None
            } else {
                Some(format!("{home}/.Xauthority"))
            }
        });
        let (auth_name, auth_data) = match auth_path {
            Some(p) => cookie_for(&p, num).unwrap_or_default(),
            None => (Vec::new(), Vec::new()),
        };
        let mut req = Vec::new();
        req.push(0x6c); 
        req.push(0);
        req.extend_from_slice(&11u16.to_le_bytes());
        req.extend_from_slice(&0u16.to_le_bytes());
        req.extend_from_slice(&(auth_name.len() as u16).to_le_bytes());
        req.extend_from_slice(&(auth_data.len() as u16).to_le_bytes());
        req.push(0);
        req.push(0);
        req.extend_from_slice(&auth_name);
        req.resize(req.len() + pad(auth_name.len()), 0);
        req.extend_from_slice(&auth_data);
        req.resize(req.len() + pad(auth_data.len()), 0);
        sock.write_all(&req)?;

        let mut head = [0u8; 8];
        sock.read_exact(&mut head)?;
        let status = head[0];
        let extra = u16::from_le_bytes([head[6], head[7]]) as usize * 4;
        let mut body = vec![0u8; extra];
        sock.read_exact(&mut body)?;
        if status != 1 {
            return Err(if status == 0 {
                ShmError::Auth
            } else {
                ShmError::Protocol("setup failed".into())
            });
        }
        let id_base = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
        let id_mask = u32::from_le_bytes([body[8], body[9], body[10], body[11]]);
        let vendor_len = u16::from_le_bytes([body[16], body[17]]) as usize;
        let n_formats = body[21] as usize;
        let n_screens = body[20] as usize;
        let off = 32 + vendor_len + pad(vendor_len) + n_formats * 8;
        if off + 40 > body.len() || n_screens == 0 {
            return Err(ShmError::Protocol("truncated setup".into()));
        }
        
        
        let root_visual = u32::from_le_bytes([body[off + 32], body[off + 33], body[off + 34], body[off + 35]]);
        let root_depth = body[off + 38];
        let n_depths = body[off + 39] as usize;
        let mut voff = off + 40;
        let mut visual_ok = false;
        let mut visual_desc = format!("depth {root_depth}, visual {root_visual:#x} (not in list)");
        'depths: for _ in 0..n_depths {
            if voff + 8 > body.len() {
                return Err(ShmError::Protocol("truncated depth list".into()));
            }
            let depth = body[voff];
            let n_visuals = u16::from_le_bytes([body[voff + 2], body[voff + 3]]) as usize;
            voff += 8;
            for _ in 0..n_visuals {
                if voff + 24 > body.len() {
                    return Err(ShmError::Protocol("truncated visual list".into()));
                }
                let vid = u32::from_le_bytes([body[voff], body[voff + 1], body[voff + 2], body[voff + 3]]);
                let class = body[voff + 4];
                let red = u32::from_le_bytes([body[voff + 8], body[voff + 9], body[voff + 10], body[voff + 11]]);
                let green = u32::from_le_bytes([body[voff + 12], body[voff + 13], body[voff + 14], body[voff + 15]]);
                let blue = u32::from_le_bytes([body[voff + 16], body[voff + 17], body[voff + 18], body[voff + 19]]);
                if depth == root_depth && vid == root_visual {
                    visual_desc =
                        format!("depth {depth}, class {class}, masks {red:#x}/{green:#x}/{blue:#x}");
                    
                    
                    visual_ok =
                        depth == 24 && class == 4 && red == 0xff0000 && green == 0xff00 && blue == 0xff;
                    break 'depths;
                }
                voff += 24;
            }
        }
        if !visual_ok {
            return Err(ShmError::BadVisual(visual_desc));
        }

        let mut x = X11Shm { sock, id_base, id_mask, next_id: 1, seq: 0, window, gc: 0, shm_major: 0, seg: None, w: 0, h: 0 };
        x.shm_major = x.query_shm()?;
        x.gc = x.create_gc()?;
        Ok(x)
    }

    fn next_id(&mut self) -> u32 {
        let id = self.id_base | (self.next_id << self.id_mask.trailing_zeros());
        self.next_id += 1;
        id
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), ShmError> {
        self.sock.write_all(bytes)?;
        self.seq = self.seq.wrapping_add(1);
        Ok(())
    }

    
    fn read_reply(&mut self) -> Result<[u8; 32], ShmError> {
        loop {
            let mut p = [0u8; 32];
            self.sock.read_exact(&mut p)?;
            if p[0] == 1 {
                return Ok(p);
            }
            if p[0] == 0 {
                return Err(ShmError::Protocol(format!(
                    "x11 error {} on major opcode {} (seq {})",
                    p[1],
                    p[10],
                    u16::from_le_bytes([p[2], p[3]])
                )));
            }
            
        }
    }

    
    fn sync(&mut self) -> Result<(), ShmError> {
        let req = [OP_GET_INPUT_FOCUS, 0, 1, 0];
        self.send(&req)?;
        self.read_reply()?;
        Ok(())
    }

    
    
    fn query_shm(&mut self) -> Result<u8, ShmError> {
        let name = b"MIT-SHM";
        let mut req = vec![OP_QUERY_EXTENSION, 0];
        req.extend_from_slice(&((2 + (name.len() + pad(name.len())) / 4) as u16).to_le_bytes());
        req.extend_from_slice(&(name.len() as u16).to_le_bytes());
        req.extend_from_slice(&[0, 0]);
        req.extend_from_slice(name);
        req.resize(req.len() + pad(name.len()), 0);
        self.send(&req)?;
        let reply = self.read_reply()?;
        if reply[8] == 0 {
            return Err(ShmError::NoShm);
        }
        let major = reply[9];
        
        
        let req = [major, 0, 1, 0];
        self.send(&req)?;
        self.read_reply()?;
        Ok(major)
    }

    fn create_gc(&mut self) -> Result<u32, ShmError> {
        let gc = self.next_id();
        let mut req = vec![OP_CREATE_GC, 0];
        req.extend_from_slice(&4u16.to_le_bytes());
        req.extend_from_slice(&gc.to_le_bytes());
        req.extend_from_slice(&self.window.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes()); 
        self.send(&req)?;
        self.sync()?;
        Ok(gc)
    }

    
    
    
    
    pub fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, ShmError> {
        let len = (w as usize) * (h as usize) * 4;
        if let Some(seg) = &self.seg {
            if seg.len >= len && self.w == w && self.h == h {
                return Ok(seg.ptr);
            }
        }
        self.detach();
        let shmid = unsafe { shmget(IPC_PRIVATE, len, IPC_CREAT | 0o600) };
        if shmid < 0 {
            return Err(ShmError::Protocol(format!(
                "shmget {len} bytes: {}",
                std::io::Error::last_os_error()
            )));
        }
        let ptr = unsafe { shmat(shmid, std::ptr::null(), 0) };
        if ptr as isize == -1 {
            unsafe { shmctl(shmid, IPC_RMID, std::ptr::null_mut()) };
            return Err(ShmError::Protocol(format!(
                "shmat: {}",
                std::io::Error::last_os_error()
            )));
        }
        let shmseg = self.next_id();
        
        let mut req = vec![self.shm_major, 1];
        req.extend_from_slice(&4u16.to_le_bytes());
        req.extend_from_slice(&shmseg.to_le_bytes());
        req.extend_from_slice(&(shmid as u32).to_le_bytes());
        req.extend_from_slice(&[0, 0, 0, 0]);
        self.send(&req)?;
        
        
        unsafe { shmctl(shmid, IPC_RMID, std::ptr::null_mut()) };
        self.sync()?; 
        self.seg = Some(Segment { shmseg, ptr, len });
        self.w = w;
        self.h = h;
        Ok(ptr)
    }

    
    pub fn put(&mut self) -> Result<(), ShmError> {
        let Some(seg) = &self.seg else {
            return Err(ShmError::Protocol("put with no segment".into()));
        };
        let (shmseg, w, h) = (seg.shmseg, self.w, self.h);
        
        
        
        
        let mut req = vec![self.shm_major, 3];
        req.extend_from_slice(&10u16.to_le_bytes());
        req.extend_from_slice(&self.window.to_le_bytes());
        req.extend_from_slice(&self.gc.to_le_bytes());
        req.extend_from_slice(&(w as u16).to_le_bytes()); 
        req.extend_from_slice(&(h as u16).to_le_bytes()); 
        req.extend_from_slice(&0u16.to_le_bytes()); 
        req.extend_from_slice(&0u16.to_le_bytes()); 
        req.extend_from_slice(&(w as u16).to_le_bytes()); 
        req.extend_from_slice(&(h as u16).to_le_bytes()); 
        req.extend_from_slice(&0i16.to_le_bytes()); 
        req.extend_from_slice(&0i16.to_le_bytes()); 
        req.push(24); 
        req.push(2); 
        req.push(0); 
        req.push(0); 
        req.extend_from_slice(&shmseg.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes()); 
        self.send(&req)?;
        self.sync()
    }

    
    
    
    pub fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), ShmError> {
        let Some(seg) = &self.seg else {
            return Err(ShmError::Protocol("put with no segment".into()));
        };
        let (shmseg, w, h) = (seg.shmseg, self.w, self.h);
        let y0 = y0.min(h);
        let y1 = y1.min(h);
        if y1 <= y0 {
            return Ok(());
        }
        let mut req = vec![self.shm_major, 3];
        req.extend_from_slice(&10u16.to_le_bytes());
        req.extend_from_slice(&self.window.to_le_bytes());
        req.extend_from_slice(&self.gc.to_le_bytes());
        req.extend_from_slice(&(w as u16).to_le_bytes()); 
        req.extend_from_slice(&(h as u16).to_le_bytes()); 
        req.extend_from_slice(&0u16.to_le_bytes()); 
        req.extend_from_slice(&(y0 as u16).to_le_bytes()); 
        req.extend_from_slice(&(w as u16).to_le_bytes()); 
        req.extend_from_slice(&((y1 - y0) as u16).to_le_bytes()); 
        req.extend_from_slice(&0i16.to_le_bytes()); 
        req.extend_from_slice(&(y0 as i16).to_le_bytes()); 
        req.push(24); 
        req.push(2); 
        req.push(0); 
        req.push(0); 
        req.extend_from_slice(&shmseg.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes()); 
        self.send(&req)?;
        self.sync()
    }

    fn detach(&mut self) {
        if let Some(seg) = self.seg.take() {
            
            let mut req = vec![self.shm_major, 2];
            req.extend_from_slice(&2u16.to_le_bytes());
            req.extend_from_slice(&seg.shmseg.to_le_bytes());
            if self.send(&req).is_ok() {
                let _ = self.sync();
            }
            unsafe { shmdt(seg.ptr) };
        }
    }

    
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
}

impl Drop for X11Shm {
    fn drop(&mut self) {
        self.detach();
        if self.gc != 0 {
            let mut req = vec![OP_FREE_GC, 0];
            req.extend_from_slice(&2u16.to_le_bytes());
            req.extend_from_slice(&self.gc.to_le_bytes());
            let _ = self.send(&req);
        }
    }
}
