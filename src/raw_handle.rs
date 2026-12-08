



















use std::ffi::c_void;
use std::num::{NonZeroIsize, NonZeroU32};
use std::ptr::NonNull;


#[derive(Clone, Copy, Debug)]
pub enum RawDisplayHandle {
    
    Xcb(XcbDisplayHandle),
    
    Xlib(XlibDisplayHandle),
    
    Wayland(WaylandDisplayHandle),
    
    Windows(WindowsDisplayHandle),
    
    AppKit(AppKitDisplayHandle),
}


#[derive(Clone, Copy, Debug)]
pub enum RawWindowHandle {
    
    Xcb(XcbWindowHandle),
    
    Xlib(XlibWindowHandle),
    
    Wayland(WaylandWindowHandle),
    
    Win32(Win32WindowHandle),
    
    AppKit(AppKitWindowHandle),
}



#[derive(Clone, Copy, Debug)]
pub struct XcbDisplayHandle {
    
    pub connection: Option<NonNull<c_void>>,
    
    pub screen: u32,
}

impl XcbDisplayHandle {
    
    pub fn new(connection: Option<NonNull<c_void>>, screen: u32) -> Self {
        Self { connection, screen }
    }
}



#[derive(Clone, Copy, Debug)]
pub struct XcbWindowHandle {
    
    pub window: NonZeroU32,
    
    pub visual_id: Option<NonZeroU32>,
}

impl XcbWindowHandle {
    
    pub fn new(window: NonZeroU32) -> Self {
        Self { window, visual_id: None }
    }
}



#[derive(Clone, Copy, Debug)]
pub struct XlibDisplayHandle {
    
    pub display: Option<NonNull<c_void>>,
    
    pub screen: i32,
}

impl XlibDisplayHandle {
    
    pub fn new(display: Option<NonNull<c_void>>, screen: i32) -> Self {
        Self { display, screen }
    }
}



#[derive(Clone, Copy, Debug)]
pub struct XlibWindowHandle {
    
    pub window: std::ffi::c_ulong,
    
    pub visual_id: std::ffi::c_ulong,
}

impl XlibWindowHandle {
    
    pub fn new(window: std::ffi::c_ulong) -> Self {
        Self { window, visual_id: 0 }
    }
}


#[derive(Clone, Copy, Debug)]
pub struct WaylandDisplayHandle {
    
    pub display: NonNull<c_void>,
}

impl WaylandDisplayHandle {
    
    pub fn new(display: NonNull<c_void>) -> Self {
        Self { display }
    }
}


#[derive(Clone, Copy, Debug)]
pub struct WaylandWindowHandle {
    
    pub surface: NonNull<c_void>,
}

impl WaylandWindowHandle {
    
    pub fn new(surface: NonNull<c_void>) -> Self {
        Self { surface }
    }
}


#[derive(Clone, Copy, Debug)]
pub struct WindowsDisplayHandle;

impl WindowsDisplayHandle {
    
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsDisplayHandle {
    fn default() -> Self {
        Self::new()
    }
}


#[derive(Clone, Copy, Debug)]
pub struct Win32WindowHandle {
    
    pub window: NonZeroIsize,
    
    pub hinstance: Option<NonZeroIsize>,
}

impl Win32WindowHandle {
    
    pub fn new(window: NonZeroIsize) -> Self {
        Self { window, hinstance: None }
    }
}


#[derive(Clone, Copy, Debug)]
pub struct AppKitDisplayHandle;

impl AppKitDisplayHandle {
    
    pub fn new() -> Self {
        Self
    }
}

impl Default for AppKitDisplayHandle {
    fn default() -> Self {
        Self::new()
    }
}



#[derive(Clone, Copy, Debug)]
pub struct AppKitWindowHandle {
    
    pub ns_view: NonNull<c_void>,
}

impl AppKitWindowHandle {
    
    pub fn new(ns_view: NonNull<c_void>) -> Self {
        Self { ns_view }
    }
}
