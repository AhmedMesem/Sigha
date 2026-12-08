use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

const OP_CREATE_WINDOW: u8 = 1;
const OP_MAP_WINDOW: u8 = 8;
const OP_INTERN_ATOM: u8 = 16;
const OP_CHANGE_PROPERTY: u8 = 18;
const OP_GET_PROPERTY: u8 = 20;
const OP_SET_SELECTION_OWNER: u8 = 22;
const OP_CONVERT_SELECTION: u8 = 24;
const OP_SEND_EVENT: u8 = 25;

const OP_CHANGE_WINDOW_ATTRIBUTES: u8 = 2;
const OP_CONFIGURE_WINDOW: u8 = 12;

const EV_KEY_PRESS: u8 = 2;
const EV_KEY_RELEASE: u8 = 3;
const EV_BUTTON_PRESS: u8 = 4;
const EV_BUTTON_RELEASE: u8 = 5;
const EV_MOTION: u8 = 6;
const EV_ENTER: u8 = 7;
const EV_LEAVE: u8 = 8;
const EV_FOCUS_IN: u8 = 9;
const EV_FOCUS_OUT: u8 = 10;
const EV_EXPOSE: u8 = 12;
const EV_DESTROY: u8 = 17;
const EV_CONFIGURE: u8 = 22;
const EV_CLIENT_MESSAGE: u8 = 33;
const EV_PROPERTY_NOTIFY: u8 = 28;

const EV_SELECTION_CLEAR: u8 = 29;
const EV_SELECTION_REQUEST: u8 = 30;
const EV_SELECTION_NOTIFY: u8 = 31;

const EV_GENERIC: u8 = 35;

const OP_QUERY_EXTENSION: u8 = 98;

const XI_QUERY_VERSION: u8 = 47;
const XI_SELECT_EVENTS: u8 = 46;

const XI_ALL_DEVICES: u16 = 0;

const XI_TOUCH_BEGIN: u16 = 18;
const XI_TOUCH_UPDATE: u16 = 19;
const XI_TOUCH_END: u16 = 20;

const XI_MAJOR: u16 = 2;
const XI_MINOR: u16 = 2;

const CW_EVENT_MASK: u32 = 0x0000_0800;

const CW_SIZE: u32 = 0x0000_0004 | 0x0000_0008;

const MASK_KEY_PRESS: u32 = 0x0000_0001;
const MASK_KEY_RELEASE: u32 = 0x0000_0002;
const MASK_BUTTON_PRESS: u32 = 0x0000_0004;
const MASK_BUTTON_RELEASE: u32 = 0x0000_0008;
const MASK_ENTER: u32 = 0x0000_0010;
const MASK_LEAVE: u32 = 0x0000_0020;
const MASK_POINTER_MOTION: u32 = 0x0000_0040;
const MASK_EXPOSURE: u32 = 0x0000_8000;
const MASK_STRUCTURE: u32 = 0x0002_0000;
const MASK_FOCUS: u32 = 0x0020_0000;

const MASK_PROPERTY_CHANGE: u32 = 0x0040_0000;

pub const WINDOW_EVENT_MASK: u32 = MASK_KEY_PRESS
    | MASK_KEY_RELEASE
    | MASK_BUTTON_PRESS
    | MASK_BUTTON_RELEASE
    | MASK_ENTER
    | MASK_LEAVE
    | MASK_POINTER_MOTION
    | MASK_EXPOSURE
    | MASK_STRUCTURE
    | MASK_FOCUS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    
    Expose,
    Configure { width: u16, height: u16 },
    
    Scale(f32),
    Key { code: u8, state: u16, press: bool },
    Button { button: u8, x: i16, y: i16, state: u16, press: bool },
    Motion { x: i16, y: i16, state: u16 },
    Enter { x: i16, y: i16 },
    Leave,
    Focus(bool),
    
    Touch { id: u32, x: i16, y: i16, phase: TouchPhase },
    
    Close,
    Destroyed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Begin,
    Update,
    End,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Atoms {
    pub clipboard: u32,
    pub targets: u32,
    pub utf8_string: u32,
    pub property: u32,
    pub atom: u32,
    pub integer: u32,
    
    pub string: u32,
    pub cardinal: u32,
    pub wm_class: u32,
    pub wm_name: u32,
    pub net_wm_name: u32,
    pub wm_normal_hints: u32,
    pub wm_size_hints: u32,
    pub wm_protocols: u32,
    pub wm_delete_window: u32,
    pub wm_client_machine: u32,
    pub net_wm_pid: u32,
}

#[derive(Debug)]
pub enum X11Error {
    NoDisplay,
    Io(std::io::Error),
    Protocol(&'static str),
    Auth,
}

impl std::fmt::Display for X11Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            X11Error::NoDisplay => write!(f, "no DISPLAY"),
            X11Error::Io(e) => write!(f, "io: {e}"),
            X11Error::Protocol(s) => write!(f, "protocol: {s}"),
            X11Error::Auth => write!(f, "authorisation refused"),
        }
    }
}

impl From<std::io::Error> for X11Error {
    fn from(e: std::io::Error) -> Self {
        X11Error::Io(e)
    }
}

pub struct X11 {
    sock: UnixStream,
    
    rx: Vec<u8>,
    pub root: u32,
    id_base: u32,
    id_mask: u32,
    next_id: u32,
    seq: u16,
    pub atoms: Atoms,
    
    resource_manager: u32,
    
    scale: Option<f32>,
    
    screen_px: (u16, u16),
    
    xi_opcode: Option<u8>,
    
    xi_minor: u16,

    /// What the window is offering as the clipboard while it owns the selection:
    /// the window that owns it and the text. The answer to a request for it comes
    /// from the pump, which is already reading events; a second loop over the same
    /// socket would take every key press that arrived while it ran and throw it
    /// away, which is what this used to do.
    clip: Option<(u32, String)>,
}

fn pad(n: usize) -> usize {
    (4 - (n % 4)) % 4
}

/// What to answer a request for the clipboard: the list of types on offer, the
/// text itself, or nothing at all for a type this program does not serve. Kept
/// apart from the connection so the answer can be checked without a server, and
/// so the one place that decides what a copy hands out is a function rather than
/// a branch inside an event handler.
/// The property a SelectionNotify names. A requestor reads its answer out of
/// the property it asked for, so that is the name when the answer was written
/// there; when there was nothing to write, or the write failed, the name is
/// none, which is the protocol's way of saying there is nothing to read. The
/// choice is its own function because it is the whole of what a failed write
/// changes, and it can be checked without a server.
pub(crate) fn notify_property(wrote: bool, property: u32) -> u32 {
    if wrote {
        property
    } else {
        0
    }
}

pub(crate) fn selection_reply(
    targets: u32,
    utf8: u32,
    atom: u32,
    target: u32,
    text: &str,
) -> (u32, Vec<u8>) {
    if target == targets {
        let mut d = Vec::with_capacity(8);
        for a in [targets, utf8] {
            d.extend_from_slice(&a.to_le_bytes());
        }
        (atom, d)
    } else if target == utf8 {
        (utf8, text.as_bytes().to_vec())
    } else {
        (0, Vec::new())
    }
}

fn cookie_for(display: u16) -> Option<(Vec<u8>, Vec<u8>)> {
    let path = std::env::var("XAUTHORITY").ok()?;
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
            best = Some((fields[3].to_vec(), fields[3].to_vec()));
            if n_ok {
                break;
            }
        }
    }
    best
}

impl X11 {
    
    pub fn connect() -> Result<X11, X11Error> {
        Self::connect_display(std::env::var("DISPLAY").ok().as_deref())
    }

    pub fn connect_display(display: Option<&str>) -> Result<X11, X11Error> {
        
        let mut last = X11Error::NoDisplay;
        for attempt in 0..3u64 {
            match Self::connect_once(display) {
                Ok(x) => return Ok(x),
                Err(e @ (X11Error::NoDisplay | X11Error::Auth | X11Error::Protocol(_))) => return Err(e),
                Err(e) => {
                    last = e;
                    std::thread::sleep(std::time::Duration::from_millis(20 * (attempt + 1)));
                }
            }
        }
        Err(last)
    }

    fn connect_once(display: Option<&str>) -> Result<X11, X11Error> {
        let display = display.ok_or(X11Error::NoDisplay)?;
        let (host, num) = display
            .rsplit_once(':')
            .map(|(h, n)| (h, n.split('.').next().unwrap_or("0")))
            .ok_or(X11Error::NoDisplay)?;
        let num: u16 = num.parse().map_err(|_| X11Error::NoDisplay)?;
        if !host.is_empty() && host != "unix" {
            
            return Err(X11Error::NoDisplay);
        }
        let abstract_name = format!("\0/tmp/.X11-unix/X{num}");
        let mut sock = std::os::unix::net::UnixStream::connect(&abstract_name)
            .or_else(|_| UnixStream::connect(format!("/tmp/.X11-unix/X{num}")))?;
        sock.set_read_timeout(Some(std::time::Duration::from_millis(500))).ok();

        let (auth_name, auth_data) = match std::env::var("XAUTHORITY") {
            Ok(_) => cookie_for(num).unwrap_or_default(),
            Err(_) => {
                
                let home = std::env::var("HOME").unwrap_or_default();
                if !home.is_empty() {
                    
                    unsafe { std::env::set_var("XAUTHORITY", format!("{home}/.Xauthority")); }
                    let c = cookie_for(num).unwrap_or_default();
                    
                    unsafe { std::env::remove_var("XAUTHORITY"); }
                    c
                } else {
                    (Vec::new(), Vec::new())
                }
            }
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
            return Err(if status == 0 { X11Error::Auth } else { X11Error::Protocol("setup failed") });
        }
        let setup = parse_setup(&body)?;
        let id_base = setup.id_base;
        let id_mask = setup.id_mask;
        let root = setup.root;
        let screen_px = setup.screen_px;

        let mut x = X11 {
            sock,
            rx: Vec::new(),
            root,
            id_base,
            id_mask,
            next_id: 1,
            seq: 0,
            atoms: Atoms::default(),
            clip: None,
            resource_manager: 0,
            scale: None,
            screen_px,
            xi_opcode: None,
            xi_minor: 0,
        };
        x.atoms.clipboard = x.intern("CLIPBOARD")?;
        x.atoms.targets = x.intern("TARGETS")?;
        x.atoms.utf8_string = x.intern("UTF8_STRING")?;
        x.atoms.property = x.intern("SIGHA_SELECTION")?;
        x.atoms.atom = x.intern("ATOM")?;
        x.atoms.integer = x.intern("INTEGER")?;
        x.atoms.string = x.intern("STRING")?;
        x.atoms.cardinal = x.intern("CARDINAL")?;
        x.atoms.wm_class = x.intern("WM_CLASS")?;
        x.atoms.wm_name = x.intern("WM_NAME")?;
        x.atoms.net_wm_name = x.intern("_NET_WM_NAME")?;
        x.atoms.wm_normal_hints = x.intern("WM_NORMAL_HINTS")?;
        x.atoms.wm_size_hints = x.intern("WM_SIZE_HINTS")?;
        x.atoms.wm_protocols = x.intern("WM_PROTOCOLS")?;
        x.atoms.wm_delete_window = x.intern("WM_DELETE_WINDOW")?;
        x.atoms.wm_client_machine = x.intern("WM_CLIENT_MACHINE")?;
        x.atoms.net_wm_pid = x.intern("_NET_WM_PID")?;
        
        x.resource_manager = x.intern("RESOURCE_MANAGER")?;
        x.select_input(root, MASK_PROPERTY_CHANGE)?;
        x.scale = x.read_xft_scale()?;
        
        x.xi_opcode = x.query_xinput();
        Ok(x)
    }

    fn query_xinput(&mut self) -> Option<u8> {
        let opcode = self.query_extension("XInputExtension").ok()??;
        let mut req = vec![opcode, XI_QUERY_VERSION, 2, 0];
        req.extend_from_slice(&XI_MAJOR.to_le_bytes());
        req.extend_from_slice(&XI_MINOR.to_le_bytes());
        self.send(&req).ok()?;
        let reply = self.read_reply().ok()?;
        
        let minor = u16::from_le_bytes([reply[10], reply[11]]);
        if minor < 2 {
            return None;
        }
        self.xi_minor = minor;
        Some(opcode)
    }

    fn query_extension(&mut self, name: &str) -> Result<Option<u8>, X11Error> {
        let mut req = vec![OP_QUERY_EXTENSION, 0];
        req.extend_from_slice(&((2 + (name.len() + pad(name.len())) / 4) as u16).to_le_bytes());
        req.extend_from_slice(&(name.len() as u16).to_le_bytes());
        req.extend_from_slice(&[0, 0]);
        req.extend_from_slice(name.as_bytes());
        req.resize(req.len() + pad(name.len()), 0);
        self.send(&req)?;
        let reply = self.read_reply()?;
        Ok(if reply[8] == 0 { None } else { Some(reply[9]) })
    }

    pub fn select_touch(&mut self, win: u32) -> Result<(), X11Error> {
        let Some(op) = self.xi_opcode else {
            return Ok(());
        };
        let req = xi_select_touch_request(op, win);
        self.send(&req)?;
        Ok(())
    }

    fn next_id(&mut self) -> u32 {
        let id = self.id_base | (self.next_id << self.id_mask.trailing_zeros());
        self.next_id += 1;
        id
    }

    fn send(&mut self, bytes: &[u8]) -> Result<u16, X11Error> {
        self.sock.write_all(bytes)?;
        self.seq = self.seq.wrapping_add(1);
        Ok(self.seq)
    }

    pub fn create_input_output_window(&mut self, w: u16, h: u16) -> Result<u32, X11Error> {
        let wid = self.next_id();
        let mut req = vec![OP_CREATE_WINDOW, 0]; 
        req.extend_from_slice(&8u16.to_le_bytes()); 
        req.extend_from_slice(&wid.to_le_bytes());
        req.extend_from_slice(&self.root.to_le_bytes());
        req.extend_from_slice(&0i16.to_le_bytes()); 
        req.extend_from_slice(&0i16.to_le_bytes()); 
        req.extend_from_slice(&w.to_le_bytes());
        req.extend_from_slice(&h.to_le_bytes());
        req.extend_from_slice(&0u16.to_le_bytes()); 
        req.extend_from_slice(&1u16.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        self.send(&req)?;
        Ok(wid)
    }

    pub fn map_window(&mut self, win: u32) -> Result<(), X11Error> {
        let mut req = vec![OP_MAP_WINDOW, 0];
        req.extend_from_slice(&2u16.to_le_bytes());
        req.extend_from_slice(&win.to_le_bytes());
        self.send(&req)?;
        Ok(())
    }

    pub fn select_input(&mut self, win: u32, mask: u32) -> Result<(), X11Error> {
        let mut req = vec![OP_CHANGE_WINDOW_ATTRIBUTES, 0];
        req.extend_from_slice(&4u16.to_le_bytes()); 
        req.extend_from_slice(&win.to_le_bytes());
        req.extend_from_slice(&CW_EVENT_MASK.to_le_bytes());
        req.extend_from_slice(&mask.to_le_bytes());
        self.send(&req)?;
        Ok(())
    }

    pub fn resize_window(&mut self, win: u32, w: u16, h: u16) -> Result<(), X11Error> {
        let mut req = vec![OP_CONFIGURE_WINDOW, 0];
        req.extend_from_slice(&5u16.to_le_bytes()); 
        req.extend_from_slice(&win.to_le_bytes());
        req.extend_from_slice(&CW_SIZE.to_le_bytes());
        req.extend_from_slice(&(w as u32).to_le_bytes());
        req.extend_from_slice(&(h as u32).to_le_bytes());
        self.send(&req)?;
        Ok(())
    }

    pub fn send_client_message(
        &mut self,
        win: u32,
        message_type: u32,
        arg: u32,
    ) -> Result<(), X11Error> {
        let mut note = [0u8; 32];
        note[0] = EV_CLIENT_MESSAGE;
        note[1] = 32; 
        note[4..8].copy_from_slice(&win.to_le_bytes());
        note[8..12].copy_from_slice(&message_type.to_le_bytes());
        note[16..20].copy_from_slice(&arg.to_le_bytes());
        let mut req = vec![OP_SEND_EVENT, 0];
        req.extend_from_slice(&11u16.to_le_bytes()); 
        req.extend_from_slice(&win.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        req.extend_from_slice(&note);
        self.send(&req)?;
        Ok(())
    }

    pub fn fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.sock.as_raw_fd()
    }

    pub fn set_window_properties(
        &mut self,
        win: u32,
        title: &str,
        min: (u32, u32),
    ) -> Result<(), X11Error> {
        
        self.change_property(win, self.atoms.wm_class, self.atoms.string, b"sigha\0sigha\0", 8)?;
        self.change_property(win, self.atoms.wm_name, self.atoms.string, title.as_bytes(), 8)?;
        self.change_property(
            win,
            self.atoms.net_wm_name,
            self.atoms.utf8_string,
            title.as_bytes(),
            8,
        )?;
        
        let mut hints = [0u32; 18];
        hints[0] = 16 | 256;
        hints[5] = min.0;
        hints[6] = min.1;
        hints[15] = min.0;
        hints[16] = min.1;
        let mut bytes = Vec::with_capacity(hints.len() * 4);
        for v in hints {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.change_property(win, self.atoms.wm_normal_hints, self.atoms.wm_size_hints, &bytes, 32)?;
        let del = self.atoms.wm_delete_window.to_le_bytes();
        self.change_property(win, self.atoms.wm_protocols, self.atoms.atom, &del, 32)?;
        
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let host = host.trim_end_matches('\n');
        if !host.is_empty() {
            self.change_property(
                win,
                self.atoms.wm_client_machine,
                self.atoms.string,
                host.as_bytes(),
                8,
            )?;
        }
        let pid = std::process::id().to_le_bytes();
        self.change_property(win, self.atoms.net_wm_pid, self.atoms.cardinal, &pid, 32)?;
        Ok(())
    }

    fn intern(&mut self, name: &str) -> Result<u32, X11Error> {
        let mut req = vec![OP_INTERN_ATOM, 0];
        req.extend_from_slice(&((2 + (name.len() + pad(name.len())) / 4) as u16).to_le_bytes());
        req.extend_from_slice(&(name.len() as u16).to_le_bytes());
        req.extend_from_slice(&[0, 0]);
        req.extend_from_slice(name.as_bytes());
        req.resize(req.len() + pad(name.len()), 0);
        self.send(&req)?;
        let reply = self.read_reply()?;
        Ok(u32::from_le_bytes([reply[8], reply[9], reply[10], reply[11]]))
    }

    fn read_reply(&mut self) -> Result<[u8; 32], X11Error> {
        loop {
            let p = self.next_packet()?;
            if p[0] == 1 {
                return Ok(p);
            }
            if p[0] == 0 {
                return Err(X11Error::Protocol("x11 error reply"));
            }
        }
    }

    fn read_event(&mut self) -> Result<[u8; 32], X11Error> {
        self.next_packet()
    }

    fn fill(&mut self, blocking: bool) -> Result<usize, X11Error> {
        let mut tmp = [0u8; 4096];
        let mut total = 0usize;
        self.sock.set_nonblocking(!blocking)?;
        let result = loop {
            match self.sock.read(&mut tmp) {
                Ok(0) => break Ok(total),
                Ok(n) => {
                    self.rx.extend_from_slice(&tmp[..n]);
                    total += n;
                    if blocking && self.rx.len() >= 32 {
                        break Ok(total);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break Ok(total),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => break Err(X11Error::Io(e)),
            }
        };
        
        self.sock.set_nonblocking(false)?;
        result
    }

    fn next_packet(&mut self) -> Result<[u8; 32], X11Error> {
        while self.rx.len() < 32 {
            if self.fill(true)? == 0 {
                return Err(X11Error::Protocol("the server said nothing"));
            }
        }
        let mut p = [0u8; 32];
        p.copy_from_slice(&self.rx[..32]);
        self.rx.drain(..32);
        Ok(p)
    }

    fn read_exact_buffered(&mut self, out: &mut [u8]) -> Result<(), X11Error> {
        while self.rx.len() < out.len() {
            if self.fill(true)? == 0 {
                return Err(X11Error::Protocol("short read from the server"));
            }
        }
        out.copy_from_slice(&self.rx[..out.len()]);
        self.rx.drain(..out.len());
        Ok(())
    }

    pub fn pump(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        if self.fill(false).is_err() {
            return out;
        }
        while self.rx.len() >= 32 {
            
            let extra = if self.rx[0] & 0x7f == EV_GENERIC && Some(self.rx[1]) == self.xi_opcode {
                4 * u32::from_le_bytes([self.rx[4], self.rx[5], self.rx[6], self.rx[7]]) as usize
            } else {
                0
            };
            if self.rx.len() < 32 + extra {
                break;
            }
            let mut whole = vec![0u8; 32 + extra];
            whole.copy_from_slice(&self.rx[..32 + extra]);
            self.rx.drain(..32 + extra);
            let mut p = [0u8; 32];
            p.copy_from_slice(&whole[..32]);
            
            if p[0] == 0 || p[0] == 1 {
                continue;
            }
            // The clipboard is answered here, in the one loop that reads the
            // socket. A request belongs to the requestor's own protocol and
            // produces no window event; a clear is another program taking the
            // selection, which is the one signal that says the text can go.
            if p[0] & 0x7f == EV_SELECTION_REQUEST {
                self.answer_selection(&p);
                continue;
            }
            if p[0] & 0x7f == EV_SELECTION_CLEAR {
                let owner = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
                if matches!(self.clip.as_ref(), Some((w, _)) if *w == owner) {
                    self.clip = None;
                }
                continue;
            }
            if p[0] & 0x7f == EV_GENERIC {
                if let Some(e) = decode_generic(&whole, self.xi_opcode) {
                    out.push(e);
                }
                continue;
            }
            if p[0] & 0x7f == EV_PROPERTY_NOTIFY {
                
                let window = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
                let atom = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
                if window == self.root && atom == self.resource_manager {
                    if let Ok(scale) = self.read_xft_scale() {
                        if scale != self.scale {
                            self.scale = scale;
                            if let Some(s) = scale {
                                out.push(Event::Scale(s));
                            }
                        }
                    }
                }
                continue;
            }
            if let Some(e) = decode(&p, self.atoms.wm_protocols, self.atoms.wm_delete_window) {
                out.push(e);
            }
        }
        out
    }

    pub fn scale(&self) -> Option<f64> {
        self.scale.map(|s| s as f64)
    }

    pub fn screen_px(&self) -> Option<(u32, u32)> {
        let (w, h) = self.screen_px;
        if w == 0 || h == 0 {
            None
        } else {
            Some((w as u32, h as u32))
        }
    }

    pub fn read_xft_scale(&mut self) -> Result<Option<f32>, X11Error> {
        let (_, bytes) = self.get_property(self.root, self.resource_manager)?;
        if bytes.is_empty() {
            return Ok(None);
        }
        let text: String = bytes.iter().map(|b| *b as char).collect();
        Ok(dpi_from_resources(&text).map(|dpi| (dpi / 96.0) as f32))
    }

    fn create_window(&mut self) -> Result<u32, X11Error> {
        let wid = self.next_id();
        let mut req = vec![OP_CREATE_WINDOW, 0];
        req.extend_from_slice(&8u16.to_le_bytes());
        req.extend_from_slice(&wid.to_le_bytes());
        req.extend_from_slice(&self.root.to_le_bytes());
        req.extend_from_slice(&0i16.to_le_bytes());
        req.extend_from_slice(&0i16.to_le_bytes());
        req.extend_from_slice(&1u16.to_le_bytes());
        req.extend_from_slice(&1u16.to_le_bytes());
        req.extend_from_slice(&0u16.to_le_bytes());
        req.extend_from_slice(&2u16.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        self.send(&req)?;
        Ok(wid)
    }

    fn get_property(&mut self, window: u32, property: u32) -> Result<(u32, Vec<u8>), X11Error> {
        let mut req = vec![OP_GET_PROPERTY, 0];
        req.extend_from_slice(&6u16.to_le_bytes());
        req.extend_from_slice(&window.to_le_bytes());
        req.extend_from_slice(&property.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes()); 
        req.extend_from_slice(&0u32.to_le_bytes()); 
        req.extend_from_slice(&(1u32 << 20).to_le_bytes()); 
        self.send(&req)?;
        let reply = self.read_reply()?;
        let format = reply[1];
        let ty = u32::from_le_bytes([reply[8], reply[9], reply[10], reply[11]]);
        let n = u32::from_le_bytes([reply[16], reply[17], reply[18], reply[19]]) as usize;
        let bytes = n * (format as usize / 8).max(1);
        let mut data = vec![0u8; bytes + pad(bytes)];
        if !data.is_empty() {
            self.read_exact_buffered(&mut data)?;
        }
        data.truncate(bytes);
        Ok((ty, data))
    }

    fn convert(&mut self, window: u32, target: u32) -> Result<(u32, Vec<u8>), X11Error> {
        let mut req = vec![OP_CONVERT_SELECTION, 0];
        req.extend_from_slice(&6u16.to_le_bytes());
        req.extend_from_slice(&window.to_le_bytes());
        req.extend_from_slice(&self.atoms.clipboard.to_le_bytes());
        req.extend_from_slice(&target.to_le_bytes());
        req.extend_from_slice(&self.atoms.property.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes()); 
        let seq = self.send(&req)?;
        
        loop {
            let ev = self.read_event()?;
            
            if ev[0] & 0x7f == EV_SELECTION_NOTIFY {
                let answer = u16::from_le_bytes([ev[2], ev[3]]);
                if answer != seq {
                    continue;
                }
                
                let prop = u32::from_le_bytes([ev[20], ev[21], ev[22], ev[23]]);
                if prop == 0 {
                    return Err(X11Error::Protocol("no owner for CLIPBOARD"));
                }
                return self.get_property(window, prop);
            }
        }
    }

    pub fn read_text(&mut self) -> Option<String> {
        let win = self.create_window().ok()?;
        let (ty, targets) = self.convert(win, self.atoms.targets).ok()?;
        if ty != self.atoms.atom {
            return None;
        }
        let has_utf8 = targets
            .as_chunks::<4>().0.iter()
            .any(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) == self.atoms.utf8_string);
        if !has_utf8 {
            return None;
        }
        let (ty, data) = self.convert(win, self.atoms.utf8_string).ok()?;
        if ty != self.atoms.utf8_string {
            return None;
        }
        String::from_utf8(data).ok()
    }

    pub fn own_text(&mut self, text: &str) -> Result<u32, X11Error> {
        let win = self.create_window()?;
        let mut req = vec![OP_SET_SELECTION_OWNER, 0];
        req.extend_from_slice(&4u16.to_le_bytes());
        req.extend_from_slice(&win.to_le_bytes());
        req.extend_from_slice(&self.atoms.clipboard.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes());
        self.send(&req)?;
        self.clip = Some((win, text.to_string()));
        Ok(win)
    }

    pub fn set_window_icon(&mut self, win: u32, rgba: &[u8], size: u32) -> Result<(), X11Error> {
        let property = self.intern("_NET_WM_ICON")?;
        let ty = self.intern("CARDINAL")?;
        let mut data = Vec::with_capacity(8 + rgba.len());
        data.extend_from_slice(&size.to_le_bytes());
        data.extend_from_slice(&size.to_le_bytes());
        for px in rgba.as_chunks::<4>().0 {
            let (r, g, b, a) = (px[0] as u32, px[1] as u32, px[2] as u32, px[3] as u32);
            data.extend_from_slice(&((a << 24) | (r << 16) | (g << 8) | b).to_le_bytes());
        }
        self.change_property(win, property, ty, &data, 32)
    }

    fn change_property(&mut self, window: u32, property: u32, ty: u32, data: &[u8], format: u8) -> Result<(), X11Error> {
        let units = data.len().div_ceil(4);
        let mut req = vec![OP_CHANGE_PROPERTY, 0];
        req.extend_from_slice(&((6 + units) as u16).to_le_bytes());
        req.extend_from_slice(&window.to_le_bytes());
        req.extend_from_slice(&property.to_le_bytes());
        req.extend_from_slice(&ty.to_le_bytes());
        req.push(format);
        req.extend_from_slice(&[0, 0, 0]);
        
        let elements = if format == 32 {
            (data.len() / 4) as u32
        } else {
            data.len() as u32
        };
        req.extend_from_slice(&elements.to_le_bytes());
        req.extend_from_slice(data);
        req.resize(req.len() + pad(data.len()), 0);
        self.send(&req)?;
        Ok(())
    }

    /// Answer one SelectionRequest from the text the window is offering. The
    /// requestor names a property on a window of its own; the answer is written
    /// there and a SelectionNotify says it is ready. Nothing is read from the
    /// socket here, because this runs inside the pump, which is the one reader.
    fn answer_selection(&mut self, ev: &[u8]) {
        let Some((owner, text)) = self.clip.clone() else { return };
        if u32::from_le_bytes([ev[8], ev[9], ev[10], ev[11]]) != owner {
            return;
        }
        let requestor = u32::from_le_bytes([ev[12], ev[13], ev[14], ev[15]]);
        let target = u32::from_le_bytes([ev[20], ev[21], ev[22], ev[23]]);
        let property = u32::from_le_bytes([ev[24], ev[25], ev[26], ev[27]]);
        let (ty, data) = selection_reply(
            self.atoms.targets,
            self.atoms.utf8_string,
            self.atoms.atom,
            target,
            &text,
        );
        // A write that fails is answered rather than abandoned. The notify
        // below then names no property, which is the protocol's way of saying
        // there is nothing to read; returning without it would leave the
        // requestor waiting for a reply that never comes. The failure travels
        // in the answer, which is where the program that asked will see it.
        let mut wrote = ty != 0;
        if ty != 0 {
            let format = if ty == self.atoms.atom { 32 } else { 8 };
            wrote = self.change_property(requestor, property, ty, &data, format).is_ok();
        }
        let mut note = [0u8; 32];
        note[0] = EV_SELECTION_NOTIFY;
        note[4..8].copy_from_slice(&0u32.to_le_bytes());
        note[8..12].copy_from_slice(&requestor.to_le_bytes());
        note[12..16].copy_from_slice(&self.atoms.clipboard.to_le_bytes());
        note[16..20].copy_from_slice(&target.to_le_bytes());
        let prop = notify_property(wrote, property);
        note[20..24].copy_from_slice(&prop.to_le_bytes());
        let mut req = vec![OP_SEND_EVENT, 0];
        req.extend_from_slice(&11u16.to_le_bytes());
        req.extend_from_slice(&requestor.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes());
        req.extend_from_slice(&note);
        let _ = self.send(&req);
    }
}

fn xi_select_touch_request(op: u8, win: u32) -> Vec<u8> {
    
    let mut mask = [0u8; 4];
    for t in [XI_TOUCH_BEGIN, XI_TOUCH_UPDATE, XI_TOUCH_END] {
        mask[t as usize / 8] |= 1 << (t % 8);
    }
    let mut req = vec![op, XI_SELECT_EVENTS, 0, 0];
    req.extend_from_slice(&win.to_le_bytes());
    req.extend_from_slice(&1u16.to_le_bytes()); 
    req.extend_from_slice(&0u16.to_le_bytes()); 
    req.extend_from_slice(&XI_ALL_DEVICES.to_le_bytes());
    req.extend_from_slice(&(mask.len() as u16 / 4).to_le_bytes());
    req.extend_from_slice(&mask);
    
    let len = (req.len() / 4) as u16;
    req[2..4].copy_from_slice(&len.to_le_bytes());
    req
}

fn fp1616(b: &[u8]) -> i16 {
    let v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    (v as f64 / 65536.0).round() as i16
}

fn decode_generic(p: &[u8], xi_opcode: Option<u8>) -> Option<Event> {
    let op = xi_opcode?;
    if p.len() < 48 || p[0] & 0x7f != EV_GENERIC || p[1] != op {
        return None;
    }
    let evtype = u16::from_le_bytes([p[8], p[9]]);
    let phase = match evtype {
        XI_TOUCH_BEGIN => TouchPhase::Begin,
        XI_TOUCH_UPDATE => TouchPhase::Update,
        XI_TOUCH_END => TouchPhase::End,
        _ => return None,
    };
    
    let id = u32::from_le_bytes([p[16], p[17], p[18], p[19]]);
    Some(Event::Touch { id, x: fp1616(&p[40..44]), y: fp1616(&p[44..48]), phase })
}

/// The server's timestamp for the most recently decoded event, in the server's
/// own milliseconds. Zero until the first event arrives.
static LAST_SERVER_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The server's timestamp for the most recently decoded event.
pub fn last_server_ms() -> u32 {
    LAST_SERVER_MS.load(std::sync::atomic::Ordering::Relaxed)
}

fn decode(p: &[u8; 32], wm_protocols: u32, wm_delete: u32) -> Option<Event> {
    let u16_at = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
    // The server stamps every input event with its own clock. Keeping it
    // beside the loop's arrival time is what separates "the event was late"
    // from "we were slow to look at it": without it a coalesced group reports
    // one span for several events and the number cannot be read.
    LAST_SERVER_MS.store(u32_at(4), std::sync::atomic::Ordering::Relaxed);
    let i16_at = |i: usize| i16::from_le_bytes([p[i], p[i + 1]]);
    Some(match p[0] & 0x7f {
        EV_KEY_PRESS => Event::Key { code: p[1], state: u16_at(28), press: true },
        EV_KEY_RELEASE => Event::Key { code: p[1], state: u16_at(28), press: false },
        EV_BUTTON_PRESS => Event::Button {
            button: p[1],
            x: i16_at(24),
            y: i16_at(26),
            state: u16_at(28),
            press: true,
        },
        EV_BUTTON_RELEASE => Event::Button {
            button: p[1],
            x: i16_at(24),
            y: i16_at(26),
            state: u16_at(28),
            press: false,
        },
        EV_MOTION => Event::Motion { x: i16_at(24), y: i16_at(26), state: u16_at(28) },
        EV_ENTER => Event::Enter { x: i16_at(24), y: i16_at(26) },
        EV_LEAVE => Event::Leave,
        EV_FOCUS_IN => Event::Focus(true),
        EV_FOCUS_OUT => Event::Focus(false),
        EV_EXPOSE => Event::Expose,
        EV_DESTROY => Event::Destroyed,
        
        EV_CONFIGURE => Event::Configure { width: u16_at(20), height: u16_at(22) },
        
        EV_CLIENT_MESSAGE => {
            if u32_at(8) == wm_protocols && u32_at(16) == wm_delete {
                Event::Close
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

struct Setup {
    root: u32,
    id_base: u32,
    id_mask: u32,
    screen_px: (u16, u16),
}

fn parse_setup(body: &[u8]) -> Result<Setup, X11Error> {
    if body.len() < 32 {
        return Err(X11Error::Protocol("truncated setup"));
    }
    let id_base = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
    let id_mask = u32::from_le_bytes([body[8], body[9], body[10], body[11]]);
    let vendor_len = u16::from_le_bytes([body[16], body[17]]) as usize;
    let n_formats = body[21] as usize;
    let off = 32 + vendor_len + pad(vendor_len) + n_formats * 8;
    if off + 4 > body.len() {
        return Err(X11Error::Protocol("truncated setup"));
    }
    let root = u32::from_le_bytes([body[off], body[off + 1], body[off + 2], body[off + 3]]);
    
    let screen_px = if off + 24 <= body.len() {
        (
            u16::from_le_bytes([body[off + 20], body[off + 21]]),
            u16::from_le_bytes([body[off + 22], body[off + 23]]),
        )
    } else {
        (0, 0)
    };
    Ok(Setup { root, id_base, id_mask, screen_px })
}

fn dpi_from_resources(text: &str) -> Option<f64> {
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix('*').unwrap_or(line);
        let Some(rest) = line.strip_prefix("Xft.dpi:") else { continue };
        let value = rest.trim();
        if let Ok(dpi) = value.parse::<f64>() {
            if dpi > 0.0 {
                return Some(dpi);
            }
        }
    }
    None
}
