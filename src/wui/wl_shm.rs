


















use std::ffi::c_void;

use super::wl_ffi::{self, Proxy};

unsafe extern "C" {
    fn syscall(num: i64, ...) -> i64;
    fn ftruncate(fd: i32, len: i64) -> i32;
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn close(fd: i32) -> i32;
}

const SYS_MEMFD_CREATE: i64 = 319;
const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;
const WL_SHM_FORMAT_ARGB8888: u32 = 0;
const NBUF: usize = 2;


#[repr(C)]
struct BufferListener {
    release: Option<unsafe extern "C" fn(*mut c_void, *mut Proxy)>,
}

unsafe extern "C" fn buffer_release(data: *mut c_void, _buffer: *mut Proxy) {
    let i = data as usize;
    RELEASED.with(|r| {
        let mut v = r.get();
        if i < NBUF {
            v[i] = true;
        }
        r.set(v);
    });
}

thread_local! {
    
    
    static RELEASED: std::cell::Cell<[bool; NBUF]> = const { std::cell::Cell::new([true; NBUF]) };
}

static BUFFER_LISTENER: BufferListener = BufferListener { release: Some(buffer_release) };


pub struct WlShm {
    display: *mut c_void,
    surface: *mut Proxy,
    shm: *mut Proxy,
    pool: *mut Proxy,
    fd: i32,
    len: usize,
    maps: [*mut u8; NBUF],
    buffers: [*mut Proxy; NBUF],
    w: u32,
    h: u32,
    cur: usize,
}

impl WlShm {
    
    
    pub fn connect(display: *mut c_void, surface: *mut Proxy, shm: *mut Proxy) -> WlShm {
        WlShm {
            display,
            surface,
            shm,
            pool: std::ptr::null_mut(),
            fd: -1,
            len: 0,
            maps: [std::ptr::null_mut(); NBUF],
            buffers: [std::ptr::null_mut(); NBUF],
            w: 0,
            h: 0,
            cur: 0,
        }
    }

    
    pub fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String> {
        if w == 0 || h == 0 {
            return Err("wl_shm: a zero-sized surface has no buffer".to_string());
        }
        if (w, h) != (self.w, self.h) || self.buffers[0].is_null() {
            self.make(w, h)?;
        }
        
        
        
        let mut idx = self.cur;
        RELEASED.with(|r| {
            if !r.get()[self.cur] {
                idx = 1 - self.cur;
            }
        });
        self.cur = idx;
        Ok(self.maps[idx])
    }

    
    pub fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), String> {
        let rows = y1.saturating_sub(y0);
        if rows == 0 || self.buffers[self.cur].is_null() {
            return Ok(());
        }
        let lib = wl_ffi::lib()?;
        let buf = self.buffers[self.cur];
        unsafe {
            let v = (lib.proxy_get_version)(self.surface);
            
            (lib.proxy_marshal_flags)(self.surface, 1, std::ptr::null(), v, 0, buf, 0i32, 0i32);
            (lib.proxy_marshal_flags)(
                self.surface,
                2,
                std::ptr::null(),
                v,
                0,
                0i32,
                y0 as i32,
                self.w as i32,
                rows as i32,
            );
            (lib.proxy_marshal_flags)(self.surface, 6, std::ptr::null(), v, 0);
            (lib.display_flush)(self.display);
        }
        RELEASED.with(|r| {
            let mut v = r.get();
            v[self.cur] = false;
            r.set(v);
        });
        Ok(())
    }

    fn make(&mut self, w: u32, h: u32) -> Result<(), String> {
        let lib = wl_ffi::lib()?;
        self.release_all(lib);
        let len = (w as usize) * (h as usize) * 4;
        let name = c"wl_shm";
        let fd = unsafe { syscall(SYS_MEMFD_CREATE, name.as_ptr(), 0i32) } as i32;
        if fd < 0 {
            return Err("wl_shm: memfd_create failed".to_string());
        }
        if unsafe { ftruncate(fd, len as i64) } != 0 {
            unsafe { close(fd) };
            return Err("wl_shm: the pool file could not be sized".to_string());
        }
        let map = unsafe {
            mmap(std::ptr::null_mut(), len, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0)
        };
        if map as isize == -1 {
            unsafe { close(fd) };
            return Err("wl_shm: the pool could not be mapped".to_string());
        }
        let pool = unsafe {
            let v = (lib.proxy_get_version)(self.shm);
            (lib.proxy_marshal_flags)(
                self.shm,
                0,
                lib.wl_shm_pool_interface,
                v,
                0,
                std::ptr::null_mut::<c_void>(),
                fd,
                len as i32,
            )
        };
        if pool.is_null() {
            unsafe {
                munmap(map as *mut c_void, len);
                close(fd);
            }
            return Err("wl_shm: the compositor refused a pool".to_string());
        }
        self.pool = pool;
        self.fd = fd;
        self.len = len;
        self.w = w;
        self.h = h;
        for i in 0..NBUF {
            self.maps[i] = map as *mut u8;
            let buf = unsafe {
                let v = (lib.proxy_get_version)(pool);
                (lib.proxy_marshal_flags)(
                    pool,
                    0,
                    lib.wl_buffer_interface,
                    v,
                    0,
                    std::ptr::null_mut::<c_void>(),
                    0i32,
                    w as i32,
                    h as i32,
                    (w as i32) * 4,
                    WL_SHM_FORMAT_ARGB8888,
                )
            };
            if buf.is_null() {
                return Err("wl_shm: the compositor refused a buffer".to_string());
            }
            unsafe {
                (lib.proxy_add_listener)(
                    buf,
                    &BUFFER_LISTENER as *const _ as *const *const c_void,
                    i as *mut c_void,
                );
            }
            self.buffers[i] = buf;
        }
        RELEASED.with(|r| r.set([true; NBUF]));
        Ok(())
    }

    fn release_all(&mut self, lib: &'static wl_ffi::Lib) {
        for i in 0..NBUF {
            if !self.buffers[i].is_null() {
                unsafe { (lib.proxy_destroy)(self.buffers[i]) };
                self.buffers[i] = std::ptr::null_mut();
            }
            self.maps[i] = std::ptr::null_mut();
        }
        if !self.pool.is_null() {
            unsafe { (lib.proxy_destroy)(self.pool) };
            self.pool = std::ptr::null_mut();
        }
        if self.fd >= 0 {
            unsafe { close(self.fd) };
            self.fd = -1;
        }
        self.len = 0;
        self.w = 0;
        self.h = 0;
    }
}

impl Drop for WlShm {
    fn drop(&mut self) {
        if let Ok(lib) = wl_ffi::lib() {
            self.release_all(lib);
        }
    }
}
