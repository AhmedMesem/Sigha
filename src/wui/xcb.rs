



















use std::ffi::{c_char, c_int, c_void, CStr, CString};

type XcbConnect = unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_void;
type XcbDisconnect = unsafe extern "C" fn(*mut c_void);
type XcbHasError = unsafe extern "C" fn(*mut c_void) -> c_int;
type XcbGenerateId = unsafe extern "C" fn(*mut c_void) -> u32;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

const RTLD_NOW: c_int = 2;


pub struct Xcb {
    lib: *mut c_void,
    conn: *mut c_void,
    disconnect: XcbDisconnect,
    generate_id: XcbGenerateId,
}



unsafe impl Send for Xcb {}

impl Xcb {
    
    
    
    pub fn open(display: Option<&str>) -> Result<Xcb, String> {
        let display = display
            .map(|d| d.to_string())
            .or_else(|| std::env::var("DISPLAY").ok())
            .ok_or_else(|| "no DISPLAY".to_string())?;
        let name = CString::new(display.as_str()).map_err(|_| "DISPLAY has a NUL".to_string())?;
        unsafe {
            let lib = dlopen(
                c"libxcb.so.1".as_ptr(),
                RTLD_NOW,
            );
            if lib.is_null() {
                return Err(format!("libxcb.so.1: {}", last_error()));
            }
            let sym = |name: &CStr| -> *mut c_void { dlsym(lib, name.as_ptr()) };
            
            
            
            let p_connect = sym(c"xcb_connect");
            let p_disconnect = sym(c"xcb_disconnect");
            let p_has_error = sym(c"xcb_connection_has_error");
            let p_generate_id = sym(c"xcb_generate_id");
            if p_connect.is_null()
                || p_disconnect.is_null()
                || p_has_error.is_null()
                || p_generate_id.is_null()
            {
                dlclose(lib);
                return Err("libxcb.so.1 is missing an entry point this needs".to_string());
            }
            let connect: XcbConnect = std::mem::transmute(p_connect);
            let disconnect: XcbDisconnect = std::mem::transmute(p_disconnect);
            let has_error: XcbHasError = std::mem::transmute(p_has_error);
            let generate_id: XcbGenerateId = std::mem::transmute(p_generate_id);
            let mut screen: c_int = 0;
            let conn = connect(name.as_ptr(), &mut screen);
            if conn.is_null() {
                dlclose(lib);
                return Err(format!("xcb_connect({display}) failed"));
            }
            let bad = has_error(conn);
            if bad != 0 {
                disconnect(conn);
                dlclose(lib);
                return Err(format!("xcb_connect({display}): connection error {bad}"));
            }
            Ok(Xcb { lib, conn, disconnect, generate_id })
        }
    }

    
    pub fn ptr(&self) -> *mut c_void {
        self.conn
    }

    
    
    
    pub fn next_id(&self) -> u32 {
        unsafe { (self.generate_id)(self.conn) }
    }
}

impl Drop for Xcb {
    fn drop(&mut self) {
        unsafe {
            (self.disconnect)(self.conn);
            if !self.lib.is_null() {
                dlclose(self.lib);
            }
        }
    }
}

fn last_error() -> String {
    unsafe {
        let e = dlerror();
        if e.is_null() {
            "unknown error".to_string()
        } else {
            CStr::from_ptr(e).to_string_lossy().into_owned()
        }
    }
}

