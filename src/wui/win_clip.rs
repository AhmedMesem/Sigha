










use std::ffi::c_void;

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalSize(mem: *mut c_void) -> usize;
}


struct Open;

impl Open {
    
    
    
    fn acquire() -> Option<Open> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}


pub fn read_text() -> Option<String> {
    let _open = Open::acquire()?;
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT);
        if h.is_null() {
            return None;
        }
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return None;
        }
        
        
        
        let max = GlobalSize(h) / 2;
        let mut n = 0;
        while n < max && *p.add(n) != 0 {
            n += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        GlobalUnlock(h);
        Some(text)
    }
}



struct Calls {
    set: unsafe extern "system" fn(u32, *mut c_void) -> *mut c_void,
    free: unsafe extern "system" fn(*mut c_void) -> *mut c_void,
}

const REAL: Calls = Calls { set: SetClipboardData, free: GlobalFree };


pub fn write_text(text: &str) -> bool {
    write_with(text, &REAL)
}

fn write_with(text: &str, calls: &Calls) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let _open = match Open::acquire() {
        Some(o) => o,
        None => return false,
    };
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            (calls.free)(h);
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
        GlobalUnlock(h);
        if EmptyClipboard() == 0 {
            (calls.free)(h);
            return false;
        }
        
        if (calls.set)(CF_UNICODETEXT, h).is_null() {
            (calls.free)(h);
            return false;
        }
        true
    }
}

#[cfg(all(windows, test))]
