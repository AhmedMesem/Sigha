












use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::input::{self, CursorKind, Event as InputEvent, MouseButton};

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hicon = *mut c_void;
type Hcursor = *mut c_void;
type Hbrush = *mut c_void;
type Hmenu = *mut c_void;
type Hmodule = *mut c_void;
type Lparam = isize;
type Wparam = usize;
type Lresult = isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Hinstance,
    icon: Hicon,
    cursor: Hcursor,
    background: Hbrush,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: Wparam,
    lparam: Lparam,
    time: u32,
    x: i32,
    y: i32,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PaintStruct {
    hdc: *mut c_void,
    f_erase: i32,
    rc_paint: Rect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MsgPoint {
    pt: Point,
    lprivate: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hmodule;
    fn GetLastError() -> u32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(lib: *mut c_void, name: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> Lresult;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: i32) -> i32;
    fn BeginPaint(hwnd: Hwnd, ps: *mut PaintStruct) -> *mut c_void;
    fn EndPaint(hwnd: Hwnd, ps: *const PaintStruct) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn LoadCursorW(instance: Hinstance, name: usize) -> Hcursor;
    fn SetCursor(cursor: Hcursor) -> Hcursor;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn ScreenToClient(hwnd: Hwnd, p: *mut Point) -> i32;
    fn SetCapture(hwnd: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    
    
    
    fn SetProcessDPIAware() -> i32;
    
    
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    
    fn DragAcceptFiles(hwnd: Hwnd, accept: i32);
    
    
    fn DragQueryFileW(hdrop: *mut c_void, index: u32, buf: *mut u16, cch: u32) -> u32;
    fn DragQueryPoint(hdrop: *mut c_void, pt: *mut Point) -> i32;
    fn DragFinish(hdrop: *mut c_void);
}


const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const SW_SHOW: i32 = 5;
const PM_REMOVE: u32 = 0x0001;


const WM_DPICHANGED: u32 = 0x02E0;
const WM_SETCURSOR: u32 = 0x0020;
const WM_DROPFILES: u32 = 0x0233;


const HTCLIENT: isize = 1;


const IDC_ARROW: usize = 32512;
const IDC_IBEAM: usize = 32513;
const IDC_SIZEWE: usize = 32644;
const IDC_SIZENS: usize = 32645;
const IDC_HAND: usize = 32649;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;


const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_MOUSEWHEEL: u32 = 0x020A;

const GWLP_USERDATA: i32 = -21;


struct Shared {
    events: Vec<InputEvent>,
    size: (u32, u32),
    
    
    
    
    redraw: Arc<AtomicBool>,
    closed: bool,
    
    
    high_surrogate: Option<u16>,
    pos: (f32, f32),
    
    cursor: CursorKind,
}


pub struct Win32Win {
    hwnd: Hwnd,
    size: (u32, u32),
    redraw: Arc<AtomicBool>,
    shared: Rc<RefCell<Shared>>,
}

impl Win32Win {
    
    
    pub fn open(title: &str, w: u32, h: u32, min: (u32, u32)) -> Result<Win32Win, String> {
        
        declare_dpi_awareness();
        let redraw = Arc::new(AtomicBool::new(true));
        let shared = Rc::new(RefCell::new(Shared {
            events: Vec::new(),
            size: (w, h),
            redraw: Arc::clone(&redraw),
            closed: false,
            high_surrogate: None,
            pos: (0.0, 0.0),
            cursor: CursorKind::Arrow,
        }));
        let wide_title = wide(title);
        let class = wide("sigha");
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            if instance.is_null() {
                return Err(format!("GetModuleHandleW: error {}", GetLastError()));
            }
            let class = WndClassW {
                style: 0,
                wnd_proc: Some(wnd_proc),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: std::ptr::null_mut(),
                cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
            };
            
            
            RegisterClassW(&class);
            
            
            
            let (want_w, want_h) = (w.max(min.0), h.max(min.1));
            let (win_w, win_h) = window_size_for_client(want_w, want_h)
                .unwrap_or((want_w as i32, want_h as i32));
            let hwnd = CreateWindowExW(
                0,
                class.class_name,
                wide_title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                win_w,
                win_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return Err(format!("CreateWindowExW: error {}", GetLastError()));
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&shared) as isize);
            DragAcceptFiles(hwnd, 1);
            ShowWindow(hwnd, SW_SHOW);
            Ok(Win32Win {
                hwnd,
                size: (w, h),
                redraw,
                shared,
            })
        }
    }

    
    pub fn raw_handles(
        &self,
    ) -> Option<(crate::raw_handle::RawDisplayHandle, crate::raw_handle::RawWindowHandle)> {
        use crate::raw_handle::{
            RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
        };
        let hwnd = std::num::NonZeroIsize::new(self.hwnd as isize)?;
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let hinstance = std::num::NonZeroIsize::new(hinstance as isize);
        Some((
            RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
            RawWindowHandle::Win32({
                let mut h = Win32WindowHandle::new(hwnd);
                h.hinstance = hinstance;
                h
            }),
        ))
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    
    
    pub fn scale(&self) -> Option<f64> {
        unsafe { window_dpi(self.hwnd).map(|dpi| dpi as f64 / 96.0) }
    }

    
    
    
    pub fn set_cursor(&mut self, kind: CursorKind) {
        self.shared.borrow_mut().cursor = kind;
    }

    pub fn is_closed(&self) -> bool {
        self.shared.borrow().closed
    }

    pub fn request_redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
        self.redraw.store(true, Ordering::Relaxed);
    }

    pub fn take_redraw(&self) -> bool {
        self.redraw.swap(false, Ordering::Relaxed)
    }

    pub fn redraw_flag(&self) -> Arc<AtomicBool> {
        self.redraw.clone()
    }

    
    
    pub fn resize(&mut self, w: u32, h: u32) {
        let Some((win_w, win_h)) = window_size_for_client(w, h) else {
            self.request_redraw();
            return;
        };
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                0,
                0,
                win_w,
                win_h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    
    
    
    
    pub fn pump(&mut self) -> Pump {
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            x: 0,
            y: 0,
        };
        
        
        
        
        
        
        let mut drained = 0;
        loop {
            let more = unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) };
            if more == 0 {
                break;
            }
            drained += 1;
            if drained >= 64 {
                break;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let mut shared = self.shared.borrow_mut();
        let events = std::mem::take(&mut shared.events);
        let destroyed = shared.closed;
        drop(shared);
        Pump { events, destroyed }
    }
}

impl Drop for Win32Win {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

fn cursor_id(kind: CursorKind) -> usize {
    match kind {
        CursorKind::Arrow => IDC_ARROW,
        CursorKind::IBeam => IDC_IBEAM,
        CursorKind::ResizeNS => IDC_SIZENS,
        CursorKind::ResizeEW => IDC_SIZEWE,
        CursorKind::Hand => IDC_HAND,
    }
}



unsafe fn dropped_paths(hdrop: *mut c_void) -> Vec<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let n = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
    let mut out = Vec::new();
    for i in 0..n {
        let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
        out.push(std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..got.min(len)])));
    }
    out
}


pub struct Pump {
    pub events: Vec<InputEvent>,
    pub destroyed: bool,
}



fn window_size_for_client(w: u32, h: u32) -> Option<(i32, i32)> {
    let mut r = Rect {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    let ok = unsafe { AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0) };
    if ok == 0 {
        return None;
    }
    Some((r.right - r.left, r.bottom - r.top))
}


fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}







unsafe fn proc_of(dll: &str, name: &[u8]) -> Option<*mut c_void> {
    let lib = LoadLibraryW(wide(dll).as_ptr());
    if lib.is_null() {
        return None;
    }
    let f = GetProcAddress(lib, name.as_ptr());
    if f.is_null() {
        None
    } else {
        Some(f)
    }
}










pub fn declare_dpi_awareness() {
    unsafe {
        if let Some(p) = proc_of("user32.dll", b"SetProcessDpiAwarenessContext\0") {
            let f: unsafe extern "system" fn(isize) -> i32 = std::mem::transmute(p);
            
            if f(-4) != 0 {
                eprintln!("wui: dpi awareness per-monitor v2");
                return;
            }
            eprintln!(
                "wui: SetProcessDpiAwarenessContext refused (error {}), trying the older calls",
                GetLastError()
            );
        }
        if let Some(p) = proc_of("shcore.dll", b"SetProcessDpiAwareness\0") {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(p);
            
            if f(2) == 0 {
                eprintln!("wui: dpi awareness per-monitor (8.1)");
                return;
            }
        }
        if SetProcessDPIAware() != 0 {
            eprintln!("wui: dpi awareness system");
            return;
        }
        eprintln!("wui: no dpi awareness: Windows will bitmap-scale this window above 100%");
    }
}



unsafe fn window_dpi(hwnd: Hwnd) -> Option<u32> {
    if let Some(p) = proc_of("user32.dll", b"GetDpiForWindow\0") {
        let f: unsafe extern "system" fn(Hwnd) -> u32 = std::mem::transmute(p);
        let dpi = f(hwnd);
        if dpi > 0 {
            return Some(dpi);
        }
    }
    if let Some(p) = proc_of("user32.dll", b"GetDpiForSystem\0") {
        let f: unsafe extern "system" fn() -> u32 = std::mem::transmute(p);
        let dpi = f();
        if dpi > 0 {
            return Some(dpi);
        }
    }
    None
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Shared>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let shared = &*ptr;
    match msg {
        WM_CLOSE => {
            shared.borrow_mut().closed = true;
            return 0;
        }
        WM_DESTROY => {
            shared.borrow_mut().closed = true;
            return 0;
        }
        WM_SIZE => {
            let w = (lparam & 0xffff) as u32;
            let h = ((lparam >> 16) & 0xffff) as u32;
            let mut s = shared.borrow_mut();
            if w > 0 && h > 0 {
                s.size = (w, h);
                s.events.push(InputEvent::Resize { w: w as f32, h: h as f32 });
            }
            return 0;
        }
        WM_PAINT => {
            
            
            
            
            
            let mut ps = PaintStruct {
                hdc: std::ptr::null_mut(),
                f_erase: 0,
                rc_paint: Rect { left: 0, top: 0, right: 0, bottom: 0 },
                f_restore: 0,
                f_inc_update: 0,
                rgb_reserved: [0; 32],
            };
            unsafe {
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
            }
            shared.borrow().redraw.store(true, Ordering::Relaxed);
            return 0;
        }
        WM_SETCURSOR => {
            
            
            if (lparam & 0xffff) == HTCLIENT {
                let kind = shared.borrow().cursor;
                SetCursor(LoadCursorW(std::ptr::null_mut(), cursor_id(kind)));
                return 1;
            }
        }
        WM_DROPFILES => {
            let hdrop = wparam as *mut c_void;
            let mut pt = Point { x: 0, y: 0 };
            DragQueryPoint(hdrop, &mut pt);
            let mut s = shared.borrow_mut();
            for path in dropped_paths(hdrop) {
                s.events.push(InputEvent::FileDrop { path, x: pt.x as f32, y: pt.y as f32 });
            }
            DragFinish(hdrop);
            return 0;
        }
        WM_DPICHANGED => {
            let dpi = (wparam & 0xffff) as u32;
            
            
            
            
            let rect = lparam as *const Rect;
            if !rect.is_null() {
                let r = &*rect;
                unsafe {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER,
                    );
                }
            }
            if dpi > 0 {
                shared
                    .borrow_mut()
                    .events
                    .push(InputEvent::Scale(dpi as f32 / 96.0));
            }
            return 0;
        }
        WM_KEYDOWN | WM_KEYUP => {
            
            
            let code = ((lparam >> 16) & 0xff) as u16;
            let pressed = msg == WM_KEYDOWN;
            let mut s = shared.borrow_mut();
            if let Some(named) = input::named_key(code) {
                s.events.push(InputEvent::Key { key: named, pressed });
            }
            s.events.push(InputEvent::KeyCode { code, pressed });
            return 0;
        }
        WM_CHAR => {
            let unit = wparam as u16;
            let mut s = shared.borrow_mut();
            let c = match (s.high_surrogate.take(), unit) {
                
                (_, 0xD800..=0xDBFF) => {
                    s.high_surrogate = Some(unit);
                    None
                }
                (Some(high), 0xDC00..=0xDFFF) => {
                    let hi = (high as u32 - 0xD800) << 10;
                    let lo = unit as u32 - 0xDC00;
                    char::from_u32(0x1_0000 + hi + lo)
                }
                (_, u) => char::from_u32(u as u32),
            };
            if let Some(c) = c {
                if !c.is_control() {
                    s.events.push(InputEvent::Text(c));
                }
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            let mut s = shared.borrow_mut();
            s.pos = (x, y);
            s.events.push(InputEvent::PointerMove { x, y });
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
        | WM_MBUTTONUP => {
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            let button = match msg {
                WM_LBUTTONDOWN | WM_LBUTTONUP => MouseButton::Left,
                WM_RBUTTONDOWN | WM_RBUTTONUP => MouseButton::Right,
                _ => MouseButton::Middle,
            };
            let pressed = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
            let mut s = shared.borrow_mut();
            s.pos = (x, y);
            s.events.push(if pressed {
                InputEvent::PointerDown { x, y, button }
            } else {
                InputEvent::PointerUp { x, y, button }
            });
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xffff) as i16 as f32 / 120.0;
            let mut p = MsgPoint { pt: Point { x: 0, y: 0 }, lprivate: 0 };
            let _ = p;
            let mut s = shared.borrow_mut();
            s.events.push(InputEvent::Scroll { dx: 0.0, dy: -delta });
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(all(windows, test))]
