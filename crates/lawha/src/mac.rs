use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::input::{CursorKind, Event as InputEvent, Key, MouseButton};
use super::mac_abi::*;
use crate::msg;

pub struct Pump {
    pub events: Vec<InputEvent>,
    pub destroyed: bool,
}

pub struct MacWin {
    app: Id,
    window: Id,
    view: Id,
    size: (u32, u32), 
    scale: f64,
    redraw: Arc<AtomicBool>,
    mods: usize,
    closed: bool,
    cursor: CursorKind,
}

impl MacWin {
    pub fn open(title: &str, w: u32, h: u32, min: (u32, u32)) -> Result<MacWin, String> {
        unsafe {
            
            let pool = msg!(Id; msg!(Id; cls::NSAutoreleasePool(), sels::alloc()), sels::init());
            let app = msg!(Id; cls::NSApplication(), sels::sharedApplication());
            if app.is_null() {
                return Err("NSApplication.sharedApplication returned nil".into());
            }
            msg!((); app, sels::setActivationPolicy(), isize = ACTIVATION_REGULAR);
            
            let rect = NSRect { origin: NSPoint { x: 100.0, y: 100.0 }, size: NSSize { width: w as f64, height: h as f64 } };
            let style = STYLE_TITLED | STYLE_CLOSABLE | STYLE_MINIATURIZABLE | STYLE_RESIZABLE;
            let win = msg!(Id; cls::NSWindow(), sels::alloc());
            let win = msg!(Id; win, sels::initWindow(),
                NSRect = rect, usize = style, usize = BACKING_BUFFERED, i8 = 0);
            if win.is_null() {
                return Err("NSWindow initWithContentRect returned nil".into());
            }
            
            msg!((); win, sels::setReleasedWhenClosed(), i8 = 0);
            let t = std::ffi::CString::new(title).unwrap_or_default();
            msg!((); win, sels::setTitle(), Id = nsstring(&t));
            msg!((); win, sels::setContentMinSize(),
                NSSize = NSSize { width: min.0 as f64, height: min.1 as f64 });
            msg!((); win, sels::setAcceptsMouseMovedEvents(), i8 = 1);
            let view = msg!(Id; win, sels::contentView());
            
            msg!((); view, sels::setWantsLayer(), i8 = 1);
            msg!((); app, sels::finishLaunching());
            msg!((); win, sels::makeKeyAndOrderFront(), Id = std::ptr::null_mut());
            msg!((); app, sels::activateIgnoringOtherApps(), i8 = 1);
            msg!((); pool, sels::drain());
            let mut me = MacWin {
                app,
                window: win,
                view,
                size: (w, h),
                scale: 1.0,
                redraw: Arc::new(AtomicBool::new(true)),
                mods: 0,
                closed: false,
                cursor: CursorKind::Arrow,
            };
            me.scale = me.read_scale();
            me.size = me.read_size();
            Ok(me)
        }
    }

    unsafe fn read_scale(&self) -> f64 {
        let s = unsafe { msg!(f64; self.window, sels::backingScaleFactor()) };
        if s >= 1.0 { s } else { 1.0 }
    }

    unsafe fn read_size(&self) -> (u32, u32) {
        let r = unsafe { msg_rect(self.view, sels::bounds()) };
        let w = (r.size.width * self.scale).round().max(1.0) as u32;
        let h = (r.size.height * self.scale).round().max(1.0) as u32;
        (w, h)
    }

    pub fn raw_handles(&self) -> Option<(fileconv::raw_handle::RawDisplayHandle, fileconv::raw_handle::RawWindowHandle)> {
        use fileconv::raw_handle::{AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle, RawWindowHandle};
        let view = std::ptr::NonNull::new(self.view)?;
        Some((
            RawDisplayHandle::AppKit(AppKitDisplayHandle::new()),
            RawWindowHandle::AppKit(AppKitWindowHandle::new(view)),
        ))
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    pub fn scale(&self) -> Option<f64> {
        Some(self.scale)
    }
    
    pub fn set_cursor(&mut self, kind: CursorKind) {
        self.cursor = kind;
        self.apply_cursor();
    }

    fn apply_cursor(&self) {
        unsafe {
            let which = match self.cursor {
                CursorKind::Arrow => sels::arrowCursor(),
                CursorKind::IBeam => sels::IBeamCursor(),
                CursorKind::ResizeNS => sels::resizeUpDownCursor(),
                CursorKind::ResizeEW => sels::resizeLeftRightCursor(),
                CursorKind::Hand => sels::pointingHandCursor(),
            };
            let c = msg!(Id; cls::NSCursor(), which);
            if !c.is_null() {
                msg!((); c, sels::set());
            }
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn request_redraw(&self) {
        self.redraw.store(true, Ordering::SeqCst);
    }
    pub fn take_redraw(&self) -> bool {
        self.redraw.swap(false, Ordering::SeqCst)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        unsafe {
            let s = NSSize { width: w as f64 / self.scale, height: h as f64 / self.scale };
            msg!((); self.window, sels::setContentSize(), NSSize = s);
        }
        self.request_redraw();
    }

    pub fn pump(&mut self) -> Pump {
        let mut events: Vec<InputEvent> = Vec::new();
        unsafe {
            let pool = msg!(Id; msg!(Id; cls::NSAutoreleasePool(), sels::alloc()), sels::init());
            let past = msg!(Id; cls::NSDate(), sels::distantPast());
            let mode = nsstring(RUNLOOP_DEFAULT_MODE);
            
            for _ in 0..64 {
                let ev = msg!(Id; self.app, sels::nextEvent(),
                    usize = EVENT_MASK_ANY, Id = past, Id = mode, i8 = 1);
                if ev.is_null() {
                    break;
                }
                self.decode(ev, &mut events);
                msg!((); self.app, sels::sendEvent(), Id = ev);
            }
            
            if !self.closed && msg!(i8; self.window, sels::isVisible()) == 0 {
                self.closed = true;
            }
            let scale = self.read_scale();
            if (scale - self.scale).abs() > f64::EPSILON {
                self.scale = scale;
                events.push(InputEvent::Scale(scale as f32));
            }
            let size = self.read_size();
            if size != self.size {
                self.size = size;
                events.push(InputEvent::Resize { w: size.0 as f32, h: size.1 as f32 });
            }
            msg!((); pool, sels::drain());
        }
        Pump { events, destroyed: self.closed }
    }

    unsafe fn point(&self, ev: Id) -> (f32, f32) {
        let p = unsafe { msg!(NSPoint; ev, sels::locationInWindow()) };
        let r = unsafe { msg_rect(self.view, sels::bounds()) };
        let x = p.x * self.scale;
        let y = (r.size.height - p.y) * self.scale;
        (x as f32, y as f32)
    }

    unsafe fn decode(&mut self, ev: Id, out: &mut Vec<InputEvent>) {
        
        let w = unsafe { msg!(Id; ev, sels::window()) };
        let ty = unsafe { msg!(usize; ev, sels::type_()) };
        if !w.is_null() && w != self.window && ty != EV_FLAGS_CHANGED {
            return;
        }
        match ty {
            EV_MOUSE_MOVED | EV_LEFT_DRAGGED | EV_RIGHT_DRAGGED | EV_OTHER_DRAGGED => {
                let (x, y) = unsafe { self.point(ev) };
                out.push(InputEvent::PointerMove { x, y });
                self.apply_cursor();
            }
            EV_LEFT_DOWN | EV_LEFT_UP | EV_RIGHT_DOWN | EV_RIGHT_UP | EV_OTHER_DOWN | EV_OTHER_UP => {
                let (x, y) = unsafe { self.point(ev) };
                let button = match ty {
                    EV_LEFT_DOWN | EV_LEFT_UP => MouseButton::Left,
                    EV_RIGHT_DOWN | EV_RIGHT_UP => MouseButton::Right,
                    _ => match unsafe { msg!(isize; ev, sels::buttonNumber()) } {
                        2 => MouseButton::Middle,
                        n => MouseButton::Other(n.clamp(0, u16::MAX as isize) as u16),
                    },
                };
                if matches!(ty, EV_LEFT_DOWN | EV_RIGHT_DOWN | EV_OTHER_DOWN) {
                    out.push(InputEvent::PointerDown { x, y, button });
                } else {
                    out.push(InputEvent::PointerUp { x, y, button });
                }
            }
            EV_SCROLL => {
                let dx = unsafe { msg!(f64; ev, sels::scrollingDeltaX()) };
                let dy = unsafe { msg!(f64; ev, sels::scrollingDeltaY()) };
                
                let precise = unsafe { msg!(i8; ev, sels::hasPreciseScrollingDeltas()) } != 0;
                let k = if precise { self.scale } else { 10.0 * self.scale };
                
                out.push(InputEvent::Scroll { dx: (dx * k) as f32, dy: (-dy * k) as f32 });
            }
            EV_FLAGS_CHANGED => {
                let f = unsafe { msg!(usize; ev, sels::modifierFlags()) };
                if f & (MOD_SHIFT | MOD_CONTROL | MOD_OPTION | MOD_COMMAND)
                    != self.mods & (MOD_SHIFT | MOD_CONTROL | MOD_OPTION | MOD_COMMAND)
                {
                    self.mods = f;
                    out.push(InputEvent::Modifiers {
                        ctrl: f & MOD_CONTROL != 0,
                        shift: f & MOD_SHIFT != 0,
                        alt: f & MOD_OPTION != 0,
                        logo: f & MOD_COMMAND != 0,
                    });
                }
            }
            EV_KEY_DOWN | EV_KEY_UP => {
                let pressed = ty == EV_KEY_DOWN;
                let vk = unsafe { msg!(u16; ev, sels::keyCode()) };
                let flags = unsafe { msg!(usize; ev, sels::modifierFlags()) };
                if let Some(code) = evdev_of(vk) {
                    match super::input::named_key(code) {
                        Some(k) => out.push(InputEvent::Key { key: k, pressed }),
                        None => out.push(InputEvent::KeyCode { code, pressed }),
                    }
                    
                    if pressed && code == 47 && flags & MOD_COMMAND != 0 {
                        out.push(InputEvent::PasteRequested);
                        return;
                    }
                } else {
                    out.push(InputEvent::Key { key: Key::Other, pressed });
                }
                
                if pressed && flags & (MOD_COMMAND | MOD_CONTROL) == 0 {
                    let s = unsafe { msg!(Id; ev, sels::characters()) };
                    if !s.is_null() {
                        let p = unsafe { msg!(*const c_char; s, sels::UTF8String()) };
                        if !p.is_null() {
                            let text = unsafe { CStr::from_ptr(p) }.to_string_lossy();
                            for c in text.chars() {
                                let u = c as u32;
                                if u >= 0x20 && u != 0x7f && !(0xF700..=0xF8FF).contains(&u) {
                                    sigha_guardmax::law!(limits, unclassified);
                                    out.push(InputEvent::Text(c));
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn evdev_of(vk: u16) -> Option<u16> {
    KVK_TO_EVDEV.iter().find(|(k, _)| *k == vk).map(|(_, e)| *e)
}

impl Drop for MacWin {
    fn drop(&mut self) {
        unsafe {
            msg!((); self.window, sels::close());
        }
    }
}

pub fn clip_read_text() -> Option<String> {
    unsafe {
        let pool = msg!(Id; msg!(Id; cls::NSAutoreleasePool(), sels::alloc()), sels::init());
        let pb = msg!(Id; cls::NSPasteboard(), sels::generalPasteboard());
        let mut out = None;
        if !pb.is_null() {
            let s = msg!(Id; pb, sels::stringForType(), Id = nsstring(PASTEBOARD_TYPE_STRING));
            if !s.is_null() {
                let p = msg!(*const c_char; s, sels::UTF8String());
                if !p.is_null() {
                    out = Some(CStr::from_ptr(p).to_string_lossy().into_owned());
                }
            }
        }
        msg!((); pool, sels::drain());
        out
    }
}

pub fn clip_write_text(text: &str) -> bool {
    
    let Ok(c) = std::ffi::CString::new(text) else { return false };
    unsafe {
        let pool = msg!(Id; msg!(Id; cls::NSAutoreleasePool(), sels::alloc()), sels::init());
        let pb = msg!(Id; cls::NSPasteboard(), sels::generalPasteboard());
        let mut ok = false;
        if !pb.is_null() {
            msg!(isize; pb, sels::clearContents());
            ok = msg!(i8; pb, sels::setStringForType(),
                Id = nsstring(&c), Id = nsstring(PASTEBOARD_TYPE_STRING)) != 0;
        }
        msg!((); pool, sels::drain());
        ok
    }
}

pub struct LayerPresent {
    pub view: Id,
    pub fb: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

unsafe extern "C" fn release_frame(info: *mut c_void, _data: *const c_void, _size: usize) {
    
    drop(unsafe { Box::from_raw(info as *mut Vec<u8>) });
}

impl LayerPresent {
    pub fn new(view: Id, w: u32, h: u32) -> LayerPresent {
        LayerPresent { view, fb: vec![0u8; (w as usize) * (h as usize) * 4], w, h }
    }

    pub fn ensure(&mut self, w: u32, h: u32) -> *mut u8 {
        if (w, h) != (self.w, self.h) {
            self.w = w;
            self.h = h;
            self.fb = vec![0u8; (w as usize) * (h as usize) * 4];
        }
        self.fb.as_mut_ptr()
    }

    pub fn present(&mut self) -> Result<(), String> {
        unsafe {
            let copy: Box<Vec<u8>> = Box::new(self.fb.clone());
            let data = copy.as_ptr() as *const c_void;
            let size = copy.len();
            let info = Box::into_raw(copy) as *mut c_void;
            let provider = CGDataProviderCreateWithData(info, data, size, Some(release_frame));
            if provider.is_null() {
                drop(Box::from_raw(info as *mut Vec<u8>));
                return Err("CGDataProviderCreateWithData returned null".into());
            }
            let space = CGColorSpaceCreateDeviceRGB();
            let image = CGImageCreate(
                self.w as usize,
                self.h as usize,
                8,
                32,
                self.w as usize * 4,
                space,
                BITMAP_BGRX,
                provider,
                std::ptr::null(),
                false,
                INTENT_DEFAULT,
            );
            CGColorSpaceRelease(space);
            CGDataProviderRelease(provider);
            if image.is_null() {
                return Err("CGImageCreate returned null".into());
            }
            let layer = msg!(Id; self.view, sels::layer());
            if layer.is_null() {
                CGImageRelease(image);
                return Err("the content view has no layer".into());
            }
            msg!((); layer, sels::setContents(), Id = image);
            CGImageRelease(image);
            Ok(())
        }
    }
}
