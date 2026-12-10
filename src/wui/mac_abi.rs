#![allow(non_snake_case, non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_void, CStr};

pub type Id = *mut c_void;
pub type Sel = *mut c_void;
pub type Class = *mut c_void;

#[link(name = "objc")]
unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Class;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    pub fn objc_msgSend_stret();
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    
    pub fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    pub fn CGColorSpaceRelease(cs: *mut c_void);
    
    pub fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release: Option<unsafe extern "C" fn(*mut c_void, *const c_void, usize)>,
    ) -> *mut c_void;
    pub fn CGDataProviderRelease(p: *mut c_void);
    
    pub fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
        provider: *mut c_void,
        decode: *const f64,
        should_interpolate: bool,
        intent: i32,
    ) -> *mut c_void;
    pub fn CGImageRelease(i: *mut c_void);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

pub const STYLE_TITLED: usize = 1 << 0;
pub const STYLE_CLOSABLE: usize = 1 << 1;
pub const STYLE_MINIATURIZABLE: usize = 1 << 2;
pub const STYLE_RESIZABLE: usize = 1 << 3;

pub const BACKING_BUFFERED: usize = 2;

pub const ACTIVATION_REGULAR: isize = 0;

pub const EVENT_MASK_ANY: usize = usize::MAX;

pub const EV_LEFT_DOWN: usize = 1;
pub const EV_LEFT_UP: usize = 2;
pub const EV_RIGHT_DOWN: usize = 3;
pub const EV_RIGHT_UP: usize = 4;
pub const EV_MOUSE_MOVED: usize = 5;
pub const EV_LEFT_DRAGGED: usize = 6;
pub const EV_RIGHT_DRAGGED: usize = 7;
pub const EV_KEY_DOWN: usize = 10;
pub const EV_KEY_UP: usize = 11;
pub const EV_FLAGS_CHANGED: usize = 12;
pub const EV_SCROLL: usize = 22;
pub const EV_OTHER_DOWN: usize = 25;
pub const EV_OTHER_UP: usize = 26;
pub const EV_OTHER_DRAGGED: usize = 27;

pub const MOD_SHIFT: usize = 1 << 17;
pub const MOD_CONTROL: usize = 1 << 18;
pub const MOD_OPTION: usize = 1 << 19;
pub const MOD_COMMAND: usize = 1 << 20;

pub const BITMAP_BGRX: u32 = 0x2000 | 6;

pub const INTENT_DEFAULT: i32 = 0;

pub const RUNLOOP_DEFAULT_MODE: &CStr = c"kCFRunLoopDefaultMode";

pub const PASTEBOARD_TYPE_STRING: &CStr = c"public.utf8-plain-text";

pub const KVK_TO_EVDEV: &[(u16, u16)] = &[
    (0, 30),  
    (1, 31),  
    (2, 32),  
    (3, 33),  
    (4, 35),  
    (5, 34),  
    (6, 44),  
    (7, 45),  
    (8, 46),  
    (9, 47),  
    (11, 48), 
    (12, 16), 
    (13, 17), 
    (14, 18), 
    (15, 19), 
    (16, 21), 
    (17, 20), 
    (31, 24), 
    (32, 22), 
    (34, 23), 
    (35, 25), 
    (37, 38), 
    (38, 36), 
    (40, 37), 
    (45, 49), 
    (46, 50), 
    (36, 28), 
    (48, 15), 
    (49, 57), 
    (51, 14), 
    (53, 1),  
    (117, 111), 
    (115, 102), 
    (119, 107), 
    (123, 105), 
    (124, 106), 
    (125, 108), 
    (126, 103), 
];

pub fn class(name: &CStr) -> Class {
    unsafe { objc_getClass(name.as_ptr()) }
}
pub fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

pub mod cls {
    use super::*;
    pub fn NSApplication() -> Class { class(c"NSApplication") }   
    pub fn NSWindow() -> Class { class(c"NSWindow") }             
    pub fn NSString() -> Class { class(c"NSString") }             
    pub fn NSDate() -> Class { class(c"NSDate") }                 
    pub fn NSPasteboard() -> Class { class(c"NSPasteboard") }     
    pub fn NSAutoreleasePool() -> Class { class(c"NSAutoreleasePool") } 
    pub fn NSCursor() -> Class { class(c"NSCursor") }             
}

pub mod sels {
    use super::*;
    
    pub fn alloc() -> Sel { sel(c"alloc") }
    pub fn init() -> Sel { sel(c"init") }
    pub fn drain() -> Sel { sel(c"drain") }                       
    
    pub fn sharedApplication() -> Sel { sel(c"sharedApplication") }
    pub fn setActivationPolicy() -> Sel { sel(c"setActivationPolicy:") }
    pub fn activateIgnoringOtherApps() -> Sel { sel(c"activateIgnoringOtherApps:") }
    pub fn finishLaunching() -> Sel { sel(c"finishLaunching") }
    pub fn nextEvent() -> Sel { sel(c"nextEventMatchingMask:untilDate:inMode:dequeue:") }
    pub fn sendEvent() -> Sel { sel(c"sendEvent:") }
    
    pub fn distantPast() -> Sel { sel(c"distantPast") }
    
    pub fn initWindow() -> Sel { sel(c"initWithContentRect:styleMask:backing:defer:") }
    pub fn setTitle() -> Sel { sel(c"setTitle:") }
    pub fn setContentMinSize() -> Sel { sel(c"setContentMinSize:") }
    pub fn makeKeyAndOrderFront() -> Sel { sel(c"makeKeyAndOrderFront:") }
    pub fn contentView() -> Sel { sel(c"contentView") }
    pub fn setContentSize() -> Sel { sel(c"setContentSize:") }
    pub fn isVisible() -> Sel { sel(c"isVisible") }
    pub fn backingScaleFactor() -> Sel { sel(c"backingScaleFactor") } 
    pub fn setReleasedWhenClosed() -> Sel { sel(c"setReleasedWhenClosed:") }
    pub fn close() -> Sel { sel(c"close") }
    pub fn setAcceptsMouseMovedEvents() -> Sel { sel(c"setAcceptsMouseMovedEvents:") }
    
    pub fn bounds() -> Sel { sel(c"bounds") }
    pub fn setWantsLayer() -> Sel { sel(c"setWantsLayer:") }
    pub fn layer() -> Sel { sel(c"layer") }
    
    pub fn setContents() -> Sel { sel(c"setContents:") }
    
    pub fn type_() -> Sel { sel(c"type") }
    pub fn locationInWindow() -> Sel { sel(c"locationInWindow") }
    pub fn modifierFlags() -> Sel { sel(c"modifierFlags") }
    pub fn keyCode() -> Sel { sel(c"keyCode") }
    pub fn characters() -> Sel { sel(c"characters") }
    pub fn scrollingDeltaX() -> Sel { sel(c"scrollingDeltaX") }
    pub fn scrollingDeltaY() -> Sel { sel(c"scrollingDeltaY") }
    pub fn hasPreciseScrollingDeltas() -> Sel { sel(c"hasPreciseScrollingDeltas") }
    pub fn buttonNumber() -> Sel { sel(c"buttonNumber") }
    pub fn window() -> Sel { sel(c"window") }
    
    pub fn arrowCursor() -> Sel { sel(c"arrowCursor") }
    pub fn IBeamCursor() -> Sel { sel(c"IBeamCursor") }
    pub fn resizeUpDownCursor() -> Sel { sel(c"resizeUpDownCursor") }
    pub fn resizeLeftRightCursor() -> Sel { sel(c"resizeLeftRightCursor") }
    pub fn pointingHandCursor() -> Sel { sel(c"pointingHandCursor") }
    pub fn set() -> Sel { sel(c"set") }
    
    pub fn stringWithUTF8String() -> Sel { sel(c"stringWithUTF8String:") }
    pub fn UTF8String() -> Sel { sel(c"UTF8String") }
    
    pub fn generalPasteboard() -> Sel { sel(c"generalPasteboard") }
    pub fn stringForType() -> Sel { sel(c"stringForType:") }
    pub fn clearContents() -> Sel { sel(c"clearContents") }
    pub fn setStringForType() -> Sel { sel(c"setString:forType:") }
}

// Warning for every call site of this macro: the cast inside it reinterprets a
// symbol as whatever signature the caller writes. Nothing checks that the
// caller's signature is the real one; a wrong argument list or return type is
// accepted and misbehaves at run time. The message-send path is the one place
// in the drawing code where the compiler is not guarding us, so keep call
// sites to the signatures already proven to work.
#[macro_export]
macro_rules! msg {
    ($ret:ty; $obj:expr, $sel:expr $(, $t:ty = $a:expr)* $(,)?) => {{
        let f: unsafe extern "C" fn($crate::wui::mac_abi::Id, $crate::wui::mac_abi::Sel $(, $t)*) -> $ret =
            std::mem::transmute($crate::wui::mac_abi::objc_msgSend as *const ());
        f($obj, $sel $(, $a)*)
    }};
}

pub unsafe fn msg_rect(obj: Id, s: Sel) -> NSRect {
    #[cfg(target_arch = "x86_64")]
    {
        unsafe {
            let f: unsafe extern "C" fn(*mut NSRect, Id, Sel) = std::mem::transmute(objc_msgSend_stret as *const ());
            let mut out = NSRect::default();
            f(&mut out, obj, s);
            out
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        unsafe {
            let f: unsafe extern "C" fn(Id, Sel) -> NSRect = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s)
        }
    }
}

pub unsafe fn nsstring(s: &CStr) -> Id {
    unsafe { msg!(Id; cls::NSString(), sels::stringWithUTF8String(), *const c_char = s.as_ptr()) }
}
