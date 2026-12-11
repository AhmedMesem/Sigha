use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::os::fd::FromRawFd;
use std::rc::Rc;

use super::input::{self, Event, MouseButton};
use super::wl_ffi::{self, Array, Display, Interface, Lib, Message, Proxy};
use super::xkb::Keymap;

static XDG_WM_BASE: Interface = Interface {
    name: c"xdg_wm_base".as_ptr(),
    version: 6,
    method_count: 4,
    methods: XDG_WM_BASE_REQUESTS.as_ptr(),
    event_count: 1,
    events: XDG_WM_BASE_EVENTS.as_ptr(),
};
static XDG_SURFACE: Interface = Interface {
    name: c"xdg_surface".as_ptr(),
    version: 6,
    method_count: 5,
    methods: XDG_SURFACE_REQUESTS.as_ptr(),
    event_count: 1,
    events: XDG_SURFACE_EVENTS.as_ptr(),
};
static XDG_TOPLEVEL: Interface = Interface {
    name: c"xdg_toplevel".as_ptr(),
    version: 6,
    method_count: 14,
    methods: XDG_TOPLEVEL_REQUESTS.as_ptr(),
    event_count: 4,
    events: XDG_TOPLEVEL_EVENTS.as_ptr(),
};

static XDG_DECORATION_MANAGER: Interface = Interface {
    name: c"xdg_decoration_manager_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: XDG_DECORATION_MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: std::ptr::null(),
};
static XDG_TOPLEVEL_DECORATION: Interface = Interface {
    name: c"xdg_toplevel_decoration_v1".as_ptr(),
    version: 1,
    method_count: 3,
    methods: XDG_TOPLEVEL_DECORATION_REQUESTS.as_ptr(),
    event_count: 1,
    events: XDG_TOPLEVEL_DECORATION_EVENTS.as_ptr(),
};
const fn msg(name: &'static CStr, signature: &'static CStr) -> Message {
    Message { name: name.as_ptr(), signature: signature.as_ptr(), types: std::ptr::null() }
}

const fn msg_t(
    name: &'static CStr,
    signature: &'static CStr,
    types: *const *const Interface,
) -> Message {
    Message { name: name.as_ptr(), signature: signature.as_ptr(), types }
}

#[repr(transparent)]
struct Types<const N: usize>([*const Interface; N]);

unsafe impl<const N: usize> Sync for Types<N> {}

static XDG_GET_SURFACE_TYPES: Types<2> = Types([&XDG_SURFACE, std::ptr::null()]);
static XDG_GET_TOPLEVEL_TYPES: Types<2> = Types([&XDG_TOPLEVEL, std::ptr::null()]);

static XDG_DECORATION_MANAGER_REQUESTS: [Message; 2] = [
    msg(c"destroy", c""),
    msg_t(c"get_toplevel_decoration", c"no", XDG_GET_DECORATION_TYPES.0.as_ptr()),
];
static XDG_GET_DECORATION_TYPES: Types<2> = Types([&XDG_TOPLEVEL_DECORATION, std::ptr::null()]);
static XDG_TOPLEVEL_DECORATION_REQUESTS: [Message; 3] = [
    msg(c"destroy", c""),
    msg(c"set_mode", c"u"),
    msg(c"unset_mode", c""),
];
static XDG_TOPLEVEL_DECORATION_EVENTS: [Message; 1] = [msg(c"configure", c"u")];
static XDG_WM_BASE_REQUESTS: [Message; 4] = [
    msg(c"destroy", c""),
    msg(c"create_positioner", c"n"),
    msg_t(c"get_xdg_surface", c"no", XDG_GET_SURFACE_TYPES.0.as_ptr()),
    msg(c"pong", c"u"),
];
static XDG_WM_BASE_EVENTS: [Message; 1] = [msg(c"ping", c"u")];
static XDG_SURFACE_REQUESTS: [Message; 5] = [
    msg(c"destroy", c""),
    msg_t(c"get_toplevel", c"n", XDG_GET_TOPLEVEL_TYPES.0.as_ptr()),
    msg(c"get_popup", c"n?oo"),
    msg(c"set_window_geometry", c"iiii"),
    msg(c"ack_configure", c"u"),
];
static XDG_SURFACE_EVENTS: [Message; 1] = [msg(c"configure", c"u")];
static XDG_TOPLEVEL_REQUESTS: [Message; 14] = [
    msg(c"destroy", c""),
    msg(c"set_parent", c"?o"),
    msg(c"set_title", c"s"),
    msg(c"set_app_id", c"s"),
    msg(c"show_window_menu", c"ouii"),
    msg(c"move", c"?ou"),
    msg(c"resize", c"?ouu"),
    msg(c"set_max_size", c"ii"),
    msg(c"set_min_size", c"ii"),
    msg(c"set_maximized", c""),
    msg(c"unset_maximized", c""),
    msg(c"set_fullscreen", c"?o"),
    msg(c"unset_fullscreen", c""),
    msg(c"set_minimized", c""),
];
static XDG_TOPLEVEL_EVENTS: [Message; 4] = [
    msg(c"configure", c"iia"),
    msg(c"close", c""),
    msg(c"configure_bounds", c"ii"),
    msg(c"wm_capabilities", c"a"),
];

struct Shared {
    globals: Vec<(u32, String, u32)>,
    
    seat_name: Option<String>,
    size: (u32, u32),
    
    logical: (u32, u32),
    
    default_logical: (u32, u32),
    
    output_mode: (u32, u32),
    
    toplevel: *mut Proxy,
    
    maximized: bool,
    
    pointer: (f32, f32),
    
    axis_notches: f32,
    axis_value: f32,
    
    output_scale: i32,

    /// The decoration object, and the mode the compositor settled on: 0 while
    /// nothing has been asked for, 1 client_side, 2 server_side. The window
    /// draws its own bar only when this reads 1.
    decoration: *mut Proxy,
    decorations: i32,

    /// The serial of the last button event, which a move or a popup grab needs.
    last_button_serial: u32,

    /// The outputs the surface has been told it is on, and every output's last
    /// reported scale. A surface takes the scale of the screen it is actually
    /// showing on, not of whichever output happened to speak last.
    surface_outputs: Vec<*mut Proxy>,
    output_scales: Vec<(*mut Proxy, i32)>,
    
    scale_known: bool,
    
    surface: *mut Proxy,
    
    focused: Option<*mut Proxy>,
    configured: bool,
    closed: bool,
    
    redraw: bool,
    
    events: Vec<Event>,
    
    touch: super::touch::Touch,
    
    keys: Option<Keymap>,
    
    keymap_text: Option<String>,
    mods: (bool, bool, bool, bool),
}

impl Shared {
    fn new() -> Shared {
        Shared {
            globals: Vec::new(),
            seat_name: None,
            size: (0, 0),
            logical: (0, 0),
            default_logical: (0, 0),
            output_mode: (0, 0),
            toplevel: std::ptr::null_mut(),
            maximized: false,
            pointer: (0.0, 0.0),
            axis_notches: 0.0,
            axis_value: 0.0,
            output_scale: 1,
            decoration: std::ptr::null_mut(),
            decorations: 0,
            last_button_serial: 0,
            surface_outputs: Vec::new(),
            output_scales: Vec::new(),
            scale_known: false,
            surface: std::ptr::null_mut(),
            focused: None,
            configured: false,
            closed: false,
            redraw: true,
            events: Vec::new(),
            touch: super::touch::Touch::new(),
            keys: None,
            keymap_text: None,
            mods: (false, false, false, false),
        }
    }
}

pub struct Window {
    lib: &'static Lib,
    display: *mut Display,
    shm: *mut Proxy,
    surface: *mut Proxy,
    xdg_surface: *mut Proxy,
    toplevel: *mut Proxy,
    shared: Rc<RefCell<Shared>>,
    
    #[allow(dead_code)] 
    keyboard_listener: Box<wl_ffi::KeyboardListener>,
    #[allow(dead_code)] 
    pointer_listener: Box<wl_ffi::PointerListener>,
}

impl Window {
    
    pub fn open(
        title: &str,
        app_id: &str,
        size: (u32, u32),
        min: (u32, u32),
    ) -> Result<Window, String> {
        let lib = wl_ffi::lib()?;
        let display = unsafe { (lib.display_connect)(std::ptr::null()) };
        if display.is_null() {
            return Err(format!(
                "wl_display_connect: no compositor at {:?}",
                std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".to_string())
            ));
        }
        // The display just came back from `wl_display_connect` and was checked
        // for null above; nothing else in this process holds it, and the window
        // takes it for the rest of its life.
        unsafe { Window::from_display(lib, display, title, app_id, size, min) }
    }

    /// Build a window on a display the caller already connected.
    ///
    /// # Safety
    ///
    /// `display` must be a live `wl_display` returned by `wl_display_connect`,
    /// and must not be disconnected while the window is alive: the window keeps
    /// the pointer and every request on it goes through it. The function reads
    /// and dereferences it from the first line, which is why it is `unsafe`
    /// rather than a function that merely takes a pointer.
    pub unsafe fn from_display(
        lib: &'static Lib,
        display: *mut Display,
        title: &str,
        app_id: &str,
        size: (u32, u32),
        min: (u32, u32),
    ) -> Result<Window, String> {
        let shared = Rc::new(RefCell::new(Shared::new()));
        let data = Rc::as_ptr(&shared) as *mut c_void;
        unsafe {
            
            let registry = (lib.proxy_marshal_flags)(
                display as *mut Proxy,
                1,
                lib.wl_registry_interface,
                1,
                0,
                std::ptr::null_mut::<c_void>(),
            );
            if registry.is_null() {
                (lib.display_disconnect)(display);
                return Err("wl_display_get_registry failed".to_string());
            }
            let listeners = window_listeners();
            if (lib.proxy_add_listener)(
                registry,
                std::ptr::addr_of!((*listeners).registry) as *const *const c_void,
                data,
            ) != 0
            {
                return Err("wl_registry listener refused".to_string());
            }
            
            if (lib.display_roundtrip)(display) < 0 {
                (lib.display_disconnect)(display);
                return Err("wl_display_roundtrip failed".to_string());
            }
            let globals = shared.borrow().globals.clone();
            let want = |iface: &str| {
                globals
                    .iter()
                    .find(|(_, name, _)| name == iface)
                    .map(|(id, _, v)| (*id, *v))
                    .ok_or_else(|| format!("the compositor offers no {iface}"))
            };
            let (comp_name, comp_ver) = want("wl_compositor")?;
            let (shm_name, shm_ver) = want("wl_shm")?;
            let (base_name, base_ver) = want("xdg_wm_base")?;
            let seat = want("wl_seat").ok();
            let output = want("wl_output").ok();
            let decoration_mgr = want("xdg_decoration_manager_v1").ok();

            let compositor = bind(lib, registry, comp_name, lib.wl_compositor_interface, c"wl_compositor", comp_ver.min(WANT_WL_COMPOSITOR))?;
            let shm = bind(lib, registry, shm_name, lib.wl_shm_interface, c"wl_shm", shm_ver.min(WANT_WL_SHM))?;
            let wm_base = bind(lib, registry, base_name, &XDG_WM_BASE, c"xdg_wm_base", base_ver.min(WANT_XDG_WM_BASE))?;
            
            let output_proxy = match output {
                Some((name, ver)) => {
                    bind(lib, registry, name, lib.wl_output_interface, c"wl_output", ver.min(WANT_WL_OUTPUT))?
                }
                None => std::ptr::null_mut(),
            };
            if !output_proxy.is_null()
                && (lib.proxy_add_listener)(
                    output_proxy,
                    std::ptr::addr_of!((*listeners).output) as *const *const c_void,
                    data,
                ) != 0
            {
                eprintln!("wui: wl_output listener refused");
            }
            if (lib.proxy_add_listener)(
                wm_base,
                std::ptr::addr_of!((*listeners).wm_base) as *const *const c_void,
                data,
            ) != 0 {
                return Err("xdg_wm_base listener refused".to_string());
            }
            
            let keyboard_listener: Box<wl_ffi::KeyboardListener> = Box::new(wl_ffi::KeyboardListener {
                keymap: Some(keyboard_keymap),
                enter: Some(keyboard_enter),
                leave: Some(keyboard_leave),
                key: Some(keyboard_key),
                modifiers: Some(keyboard_modifiers),
                repeat_info: Some(noop_repeat),
            });
            let pointer_listener: Box<wl_ffi::PointerListener> = Box::new(pointer_listener());
            let touch_listener: Box<wl_ffi::TouchListener> = Box::new(touch_listener());
            DEVICE_LISTENERS.with(|l| {
                l.set(Some((&*keyboard_listener, &*pointer_listener, &*touch_listener)))
            });
            if let Some((seat_name, seat_ver)) = seat {
                let seat_proxy = bind(lib, registry, seat_name, lib.wl_seat_interface, c"wl_seat", seat_ver.min(WANT_WL_SEAT))?;
                if (lib.proxy_add_listener)(
                    seat_proxy,
                    std::ptr::addr_of!((*listeners).seat) as *const *const c_void,
                    data,
                ) != 0
                {
                    return Err("wl_seat listener refused".to_string());
                }
            }

            let surface = new_id(lib, compositor, 0, lib.wl_surface_interface)?;
            if (lib.proxy_add_listener)(
                surface,
                std::ptr::addr_of!((*listeners).surface) as *const *const c_void,
                data,
            ) != 0
            {
                eprintln!("wui: wl_surface listener refused");
            }
            let xdg_surface = new_id_with(lib, wm_base, 2, &XDG_SURFACE, surface)?;
            eprintln!("wui: startup: xdg_surface made");
            if (lib.proxy_add_listener)(
                xdg_surface,
                std::ptr::addr_of!((*listeners).xdg_surface) as *const *const c_void,
                data,
            ) != 0
            {
                return Err("xdg_surface listener refused".to_string());
            }
            let toplevel = new_id(lib, xdg_surface, 1, &XDG_TOPLEVEL)?;
            eprintln!("wui: startup: toplevel made");
            if (lib.proxy_add_listener)(
                toplevel,
                std::ptr::addr_of!((*listeners).toplevel) as *const *const c_void,
                data,
            ) != 0 {
                return Err("xdg_toplevel listener refused".to_string());
            }
            // The bar is ours only if the compositor agrees to it, and asking for
            // it is a change the window shows: a compositor that grants the
            // request stops drawing its own frame. So this only binds and listens.
            // The request itself is sent by the code that draws the bar, because
            // asking before there is a bar to replace the frame with would leave a
            // window with no frame at all.
            if let Some((dec_name, dec_ver)) = decoration_mgr {
                let manager = bind(
                    lib,
                    registry,
                    dec_name,
                    &XDG_DECORATION_MANAGER,
                    c"xdg_decoration_manager_v1",
                    dec_ver.min(WANT_DECORATION),
                )?;
                let decoration = new_id_with(lib, manager, 1, &XDG_TOPLEVEL_DECORATION, toplevel)?;
                if (lib.proxy_add_listener)(
                    decoration,
                    std::ptr::addr_of!((*listeners).decoration) as *const *const c_void,
                    data,
                ) != 0
                {
                    eprintln!("wui: decorations: listener refused, the compositor keeps its frame");
                } else {
                    let mut s = shared.borrow_mut();
                    s.decoration = decoration;
                    eprintln!("wui: decorations: manager bound, mode not requested, the compositor draws the frame");
                }
            } else {
                eprintln!("wui: decorations: no xdg_decoration_manager_v1, the compositor keeps its frame");
            }
            let t = wl_ffi::cstring(title)?;
            let a = wl_ffi::cstring(app_id)?;
            let version = (lib.proxy_get_version)(toplevel);
            (lib.proxy_marshal_flags)(toplevel, 2, std::ptr::null(), version, 0, t.as_ptr());
            (lib.proxy_marshal_flags)(toplevel, 3, std::ptr::null(), version, 0, a.as_ptr());
            (lib.proxy_marshal_flags)(
                toplevel,
                8,
                std::ptr::null(),
                version,
                0,
                min.0 as i32,
                min.1 as i32,
            );
            
            (lib.proxy_marshal_flags)(surface, 6, std::ptr::null(), 0, 0);
            let _ = (lib.display_flush)(display);
            eprintln!("wui: startup: committed and flushed");

            let mut win = Window {
                lib,
                display,
                shm,
                surface,
                xdg_surface,
                toplevel,
                shared,
                keyboard_listener,
                pointer_listener,
            };
            
            {
                let mut s = win.shared.borrow_mut();
                s.surface = surface;
                s.toplevel = toplevel;
                
                s.default_logical = (size.0.max(1), size.1.max(1));
            }
            eprintln!("wui: startup: waiting for configure");
            win.wait_configured()?;
            
            {
                let (known, factor, logical) = {
                    let s = win.shared.borrow();
                    (s.scale_known, s.output_scale.max(1), s.logical)
                };
                if known {
                    let version = (lib.proxy_get_version)(surface);
                    (lib.proxy_marshal_flags)(surface, 8, std::ptr::null(), version, 0, factor);
                    if logical.0 > 0 && logical.1 > 0 {
                        let want = (logical.0 * factor as u32, logical.1 * factor as u32);
                        let mut s = win.shared.borrow_mut();
                        if s.size != want {
                            s.size = want;
                            s.events.push(Event::Resize { w: want.0 as f32, h: want.1 as f32 });
                        }
                    }
                }
            }
            
            win.set_maximized(START_MAXIMIZED);
            win.request_redraw();
            SHM_HANDLES.with(|c| c.set(Some((win.display, win.surface, win.shm))));
            Ok(win)
        }
    }

    pub fn fd(&self) -> c_int {
        unsafe { (self.lib.display_get_fd)(self.display) }
    }

    pub fn raw_handles(
        &self,
    ) -> Option<(fileconv::raw_handle::RawDisplayHandle, fileconv::raw_handle::RawWindowHandle)> {
        use fileconv::raw_handle::{
            RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
        };
        let display = std::ptr::NonNull::new(self.display)?;
        let surface = std::ptr::NonNull::new(self.surface)?;
        Some((
            RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
            RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
        ))
    }

    pub fn size(&self) -> (u32, u32) {
        self.shared.borrow().size
    }

    pub fn output_px(&self) -> Option<(u32, u32)> {
        let s = self.shared.borrow();
        if s.output_mode.0 > 0 && s.output_mode.1 > 0 {
            Some(s.output_mode)
        } else {
            None
        }
    }

    pub fn set_maximized(&self, on: bool) {
        let (toplevel, version) = {
            let s = self.shared.borrow();
            if s.toplevel.is_null() {
                return;
            }
            (s.toplevel, unsafe { (self.lib.proxy_get_version)(s.toplevel) })
        };
        unsafe {
            if on {
                
                (self.lib.proxy_marshal_flags)(toplevel, 9, std::ptr::null(), version, 0);
            } else {
                
                (self.lib.proxy_marshal_flags)(toplevel, 10, std::ptr::null(), version, 0);
            }
            let _ = (self.lib.display_flush)(self.display);
        }
        self.shared.borrow_mut().maximized = on;
    }

    pub fn set_minimized(&self) {
        let (toplevel, version) = {
            let s = self.shared.borrow();
            if s.toplevel.is_null() {
                return;
            }
            (s.toplevel, unsafe { (self.lib.proxy_get_version)(s.toplevel) })
        };
        unsafe {
            (self.lib.proxy_marshal_flags)(toplevel, 13, std::ptr::null(), version, 0);
            let _ = (self.lib.display_flush)(self.display);
        }
    }

    pub fn focused(&self) -> bool {
        let s = self.shared.borrow();
        !s.surface.is_null() && s.focused == Some(s.surface)
    }

    pub fn is_maximized(&self) -> bool {
        self.shared.borrow().maximized
    }

    pub fn scale_int(&self) -> u32 {
        self.shared.borrow().output_scale.max(1) as u32
    }

    pub fn scale(&self) -> Option<f64> {
        let s = self.shared.borrow();
        if s.scale_known {
            Some(s.output_scale.max(1) as f64)
        } else {
            None
        }
    }

    pub fn is_configured(&self) -> bool {
        self.shared.borrow().configured
    }

    pub fn is_closed(&self) -> bool {
        self.shared.borrow().closed
    }

    pub fn request_redraw(&self) {
        self.shared.borrow_mut().redraw = true;
    }

    pub fn take_redraw(&self) -> bool {
        std::mem::take(&mut self.shared.borrow_mut().redraw)
    }

    pub fn keymap_text(&self) -> Option<String> {
        self.shared.borrow().keymap_text.clone()
    }

    pub fn pump(&mut self) -> Result<Vec<Event>, String> {
        unsafe {
            let pending = (self.lib.display_dispatch_pending)(self.display);
            if pending < 0 {
                return Err("wl_display_dispatch_pending failed".to_string());
            }
            if (self.lib.display_dispatch)(self.display) < 0 {
                return Err("the compositor connection ended".to_string());
            }
        }
        let mut out = std::mem::take(&mut self.shared.borrow_mut().events);
        if self.shared.borrow().closed {
            out.push(Event::Close);
        }
        Ok(out)
    }

    fn wait_configured(&mut self) -> Result<(u32, u32), String> {
        while !self.shared.borrow().configured {
            unsafe {
                if (self.lib.display_dispatch)(self.display) < 0 {
                    return Err("the compositor closed the connection before configuring us".to_string());
                }
            }
        }
        Ok(self.size())
    }

}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if !self.toplevel.is_null() {
                let v = (self.lib.proxy_get_version)(self.toplevel);
                (self.lib.proxy_marshal_flags)(self.toplevel, 0, std::ptr::null(), v, 1);
            }
            if !self.xdg_surface.is_null() {
                let v = (self.lib.proxy_get_version)(self.xdg_surface);
                (self.lib.proxy_marshal_flags)(self.xdg_surface, 0, std::ptr::null(), v, 1);
            }
            if !self.surface.is_null() {
                let v = (self.lib.proxy_get_version)(self.surface);
                (self.lib.proxy_marshal_flags)(self.surface, 0, std::ptr::null(), v, 1);
            }
            (self.lib.display_flush)(self.display);
            (self.lib.display_disconnect)(self.display);
        }
    }
}

fn new_id(lib: &Lib, proxy: *mut Proxy, opcode: u32, iface: *const Interface) -> Result<*mut Proxy, String> {
    unsafe {
        let version = (lib.proxy_get_version)(proxy);
        let p = (lib.proxy_marshal_flags)(
            proxy,
            opcode,
            iface,
            version,
            0,
            std::ptr::null_mut::<c_void>(),
        );
        if p.is_null() {
            return Err("the compositor refused a new object".to_string());
        }
        Ok(p)
    }
}

fn new_id_with(
    lib: &Lib,
    proxy: *mut Proxy,
    opcode: u32,
    iface: *const Interface,
    arg: *mut Proxy,
) -> Result<*mut Proxy, String> {
    unsafe {
        let version = (lib.proxy_get_version)(proxy);
        let p = (lib.proxy_marshal_flags)(
            proxy,
            opcode,
            iface,
            version,
            0,
            std::ptr::null_mut::<c_void>(),
            arg,
        );
        if p.is_null() {
            return Err("the compositor refused a new object".to_string());
        }
        Ok(p)
    }
}

fn bind(
    lib: &Lib,
    registry: *mut Proxy,
    name: u32,
    iface: *const Interface,
    iface_name: &CStr,
    version: u32,
) -> Result<*mut Proxy, String> {
    unsafe {
        let p = (lib.proxy_marshal_flags)(
            registry,
            0,
            iface,
            version,
            0,
            name,
            iface_name.as_ptr(),
            version,
            std::ptr::null_mut::<c_void>(),
        );
        if p.is_null() {
            return Err(format!("binding {} failed", iface_name.to_string_lossy()));
        }
        Ok(p)
    }
}

unsafe fn shared<'a>(data: *mut c_void) -> &'a RefCell<Shared> { unsafe {
    &*(data as *const RefCell<Shared>)
}}

unsafe extern "C" fn registry_global(
    data: *mut c_void,
    _registry: *mut Proxy,
    name: u32,
    interface: *const c_char,
    version: u32,
) { unsafe {
    let s = shared(data);
    let iface = CStr::from_ptr(interface).to_string_lossy().into_owned();
    s.borrow_mut().globals.push((name, iface, version));
}}

unsafe extern "C" fn registry_global_remove(data: *mut c_void, _registry: *mut Proxy, name: u32) { unsafe {
    let s = shared(data);
    s.borrow_mut().globals.retain(|(id, _, _)| *id != name);
}}

unsafe extern "C" fn wm_base_ping(data: *mut c_void, wm_base: *mut Proxy, serial: u32) { unsafe {
    let s = shared(data);
    let lib = wl_ffi::lib().expect("libwayland was loaded to get here");
    let version = (lib.proxy_get_version)(wm_base);
    
    (lib.proxy_marshal_flags)(wm_base, 3, std::ptr::null(), version, 0, serial);
    let _ = s;
}}

unsafe extern "C" fn xdg_surface_configure(data: *mut c_void, xdg_surface: *mut Proxy, serial: u32) { unsafe {
    let s = shared(data);
    let lib = wl_ffi::lib().expect("libwayland was loaded to get here");
    let version = (lib.proxy_get_version)(xdg_surface);
    (lib.proxy_marshal_flags)(xdg_surface, 4, std::ptr::null(), version, 0, serial);
    let mut s = s.borrow_mut();
    s.configured = true;
    s.redraw = true;
}}

unsafe extern "C" fn toplevel_configure(
    data: *mut c_void,
    _toplevel: *mut Proxy,
    width: i32,
    height: i32,
    _states: *mut Array,
) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    
    let (logical_w, logical_h) = if width > 0 && height > 0 {
        (width as u32, height as u32)
    } else {
        if s.default_logical.0 == 0 || s.default_logical.1 == 0 {
            return;
        }
        let mode = if s.output_mode.0 > 0 && s.output_mode.1 > 0 {
            Some(s.output_mode)
        } else {
            None
        };
        
        crate::window::fallback_logical(s.default_logical, mode, s.output_scale.max(1) as u32)
    };
    
    s.logical = (logical_w, logical_h);
    let scale = s.output_scale.max(1) as u32;
    let want = (logical_w * scale, logical_h * scale);
    if s.size != want {
        s.size = want;
        let (w, h) = (want.0 as f32, want.1 as f32);
        s.events.push(Event::Resize { w, h });
    }
    s.redraw = true;
}}

unsafe extern "C" fn noop_output_geometry(
    _d: *mut c_void,
    _o: *mut Proxy,
    _x: i32,
    _y: i32,
    _pw: i32,
    _ph: i32,
    _sub: i32,
    _make: *const c_char,
    _model: *const c_char,
    _t: i32,
) {
}

unsafe extern "C" fn noop_output_mode(
    data: *mut c_void,
    _o: *mut Proxy,
    _flags: u32,
    w: i32,
    h: i32,
    _refresh: i32,
) { unsafe {
    if w > 0 && h > 0 {
        shared(data).borrow_mut().output_mode = (w as u32, h as u32);
    }
}}

unsafe extern "C" fn noop_output_done(_d: *mut c_void, _o: *mut Proxy) {}

/// The scale a surface takes from the outputs it is on: the largest of them,
/// because a window spanning two screens is only crisp at the finer one.
fn pick_scale(scales: &[i32]) -> Option<i32> {
    scales.iter().copied().filter(|v| *v > 0).max()
}

/// The scales of the outputs the surface is on, in the order they were entered.
fn surface_scales(s: &Shared) -> Vec<i32> {
    s.surface_outputs
        .iter()
        .filter_map(|p| {
            s.output_scales
                .iter()
                .find(|(q, _)| q == p)
                .map(|(_, v)| *v)
        })
        .collect()
}

fn apply_scale(s: &mut Shared, factor: i32) {
    let lib = wl_ffi::lib().expect("libwayland was loaded to get here");
    let factor = if factor > 0 { factor } else { 1 };
    s.scale_known = true;
    if s.output_scale == factor {
        return;
    }
    s.output_scale = factor;
    let surface = s.surface;
    if !surface.is_null() {
        unsafe {
            let version = (lib.proxy_get_version)(surface);
            (lib.proxy_marshal_flags)(surface, 8, std::ptr::null(), version, 0, factor);
        }
    }
    let logical = s.logical;
    if logical.0 > 0 && logical.1 > 0 {
        let want = (logical.0 * factor as u32, logical.1 * factor as u32);
        if s.size != want {
            s.size = want;
            let (w, h) = (want.0 as f32, want.1 as f32);
            s.events.push(Event::Resize { w, h });
        }
    }
    s.events.push(Event::Scale(factor as f32));
    s.redraw = true;
}

unsafe extern "C" fn output_scale_event(data: *mut c_void, output: *mut Proxy, factor: i32) { unsafe {
    let s = shared(data);
    let factor = if factor > 0 { factor } else { 1 };
    let effective = {
        let mut s = s.borrow_mut();
        match s.output_scales.iter_mut().find(|(p, _)| *p == output) {
            Some(slot) => slot.1 = factor,
            None => s.output_scales.push((output, factor)),
        }
        // An output sets the surface's scale only while the surface is on it.
        // Before the first enter there is nothing to compare, and the last
        // output to speak is the best answer available.
        let on = surface_scales(&s);
        pick_scale(&on).unwrap_or(factor)
    };
    let mut s = s.borrow_mut();
    apply_scale(&mut s, effective);
}}

unsafe extern "C" fn surface_enter(data: *mut c_void, _surface: *mut Proxy, output: *mut Proxy) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    if !s.surface_outputs.contains(&output) {
        s.surface_outputs.push(output);
    }
    let on = surface_scales(&s);
    if let Some(factor) = pick_scale(&on) {
        apply_scale(&mut s, factor);
    }
}}

unsafe extern "C" fn surface_leave(data: *mut c_void, _surface: *mut Proxy, output: *mut Proxy) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    s.surface_outputs.retain(|p| *p != output);
    let on = surface_scales(&s);
    if let Some(factor) = pick_scale(&on) {
        apply_scale(&mut s, factor);
    }
}}

/// The sixth version's per-surface preferences. This client still takes its
/// scale from the outputs the surface is on, so both are no-ops; they exist
/// because the dispatcher reads the slot whether or not the event is acted on.
unsafe extern "C" fn noop_preferred_scale(_d: *mut c_void, _s: *mut Proxy, _factor: i32) {}
unsafe extern "C" fn noop_preferred_transform(_d: *mut c_void, _s: *mut Proxy, _t: u32) {}

unsafe extern "C" fn decoration_configure(data: *mut c_void, _decoration: *mut Proxy, mode: u32) { unsafe {
    let s = shared(data);
    s.borrow_mut().decorations = mode as i32;
    if mode == 1 {
        eprintln!("wui: decorations: client_side");
    } else {
        eprintln!("wui: decorations: server_side (the compositor draws the frame)");
    }
}}

unsafe extern "C" fn toplevel_close(data: *mut c_void, _toplevel: *mut Proxy) { unsafe {
    let s = shared(data);
    s.borrow_mut().closed = true;
}}

unsafe extern "C" fn seat_name_event(data: *mut c_void, _seat: *mut Proxy, name: *const c_char) { unsafe {
    if name.is_null() {
        return;
    }
    let text = std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned();
    shared(data).borrow_mut().seat_name = Some(text);
}}

unsafe extern "C" fn seat_capabilities(data: *mut c_void, seat: *mut Proxy, caps: u32) { unsafe {
    let lib = wl_ffi::lib().expect("libwayland was loaded to get here");
    let Some((keyboard_listener, pointer_listener, touch_listener)) =
        DEVICE_LISTENERS.with(|l| l.get())
    else {
        return;
    };
    
    if caps & 1 != 0 {
        match new_id(lib, seat, 0, lib.wl_pointer_interface) {
            Ok(p) => {
                if (lib.proxy_add_listener)(p, pointer_listener as *const *const c_void, data) != 0 {
                    eprintln!("wui: wl_pointer listener refused");
                }
            }
            Err(e) => eprintln!("wui: no pointer: {e}"),
        }
    }
    if caps & 2 != 0 {
        match new_id(lib, seat, 1, lib.wl_keyboard_interface) {
            Ok(p) => {
                if (lib.proxy_add_listener)(p, keyboard_listener as *const *const c_void, data) != 0 {
                    eprintln!("wui: wl_keyboard listener refused");
                }
            }
            Err(e) => eprintln!("wui: no keyboard: {e}"),
        }
    }
    
    if caps & 4 != 0 {
        match new_id(lib, seat, 2, lib.wl_touch_interface) {
            Ok(p) => {
                if (lib.proxy_add_listener)(p, touch_listener as *const *const c_void, data) != 0 {
                    eprintln!("wui: wl_touch listener refused");
                }
            }
            Err(e) => eprintln!("wui: no touch: {e}"),
        }
    }
}}

thread_local! {
    
    static SHM_HANDLES: std::cell::Cell<Option<(*mut c_void, *mut Proxy, *mut Proxy)>> =
        const { std::cell::Cell::new(None) };
}

pub fn shm_handles() -> Option<(*mut c_void, *mut Proxy, *mut Proxy)> {
    SHM_HANDLES.with(|c| c.get())
}

thread_local! {
    
    static DEVICE_LISTENERS: std::cell::Cell<
        Option<(
            *const wl_ffi::KeyboardListener,
            *const wl_ffi::PointerListener,
            *const wl_ffi::TouchListener,
        )>,
    > = const { std::cell::Cell::new(None) };
}

pub const WANT_WL_COMPOSITOR: u32 = 4;
pub const WANT_WL_SHM: u32 = 1;
pub const WANT_WL_OUTPUT: u32 = 2;
pub const WANT_WL_SEAT: u32 = 5;
pub const WANT_DECORATION: u32 = 1;

pub const WANT_XDG_WM_BASE: u32 = 6;

struct WindowListeners {
    registry: wl_ffi::RegistryListener,
    wm_base: wl_ffi::WmBaseListener,
    seat: wl_ffi::SeatListener,
    output: wl_ffi::OutputListener,
    surface: wl_ffi::SurfaceListener,
    decoration: wl_ffi::ToplevelDecorationListener,
    xdg_surface: wl_ffi::XdgSurfaceListener,
    toplevel: wl_ffi::ToplevelListener,
}

thread_local! {
    static WINDOW_LISTENERS: std::cell::RefCell<Option<Box<WindowListeners>>> =
        const { std::cell::RefCell::new(None) };
}

fn pointer_listener() -> wl_ffi::PointerListener {
    wl_ffi::PointerListener {
        enter: Some(pointer_enter),
        leave: Some(noop_leave),
        motion: Some(pointer_motion),
        button: Some(pointer_button),
        axis: Some(pointer_axis),
        frame: Some(pointer_frame),
        axis_source: Some(noop_axis_source),
        axis_stop: Some(noop_axis_stop),
        axis_discrete: Some(pointer_axis_discrete),
    }
}

fn build_listeners() -> WindowListeners {
    WindowListeners {
        registry: wl_ffi::RegistryListener {
            global: Some(registry_global),
            global_remove: Some(registry_global_remove),
        },
        wm_base: wl_ffi::WmBaseListener { ping: Some(wm_base_ping) },
        seat: wl_ffi::SeatListener {
            capabilities: Some(seat_capabilities),
            name: Some(seat_name_event),
        },
        output: wl_ffi::OutputListener {
            geometry: Some(noop_output_geometry),
            mode: Some(noop_output_mode),
            done: Some(noop_output_done),
            scale: Some(output_scale_event),
        },
        surface: wl_ffi::SurfaceListener {
            enter: Some(surface_enter),
            leave: Some(surface_leave),
            preferred_buffer_scale: Some(noop_preferred_scale),
            preferred_buffer_transform: Some(noop_preferred_transform),
        },
        decoration: wl_ffi::ToplevelDecorationListener { configure: Some(decoration_configure) },
        xdg_surface: wl_ffi::XdgSurfaceListener { configure: Some(xdg_surface_configure) },
        
        toplevel: wl_ffi::ToplevelListener {
            configure: Some(toplevel_configure),
            close: Some(toplevel_close),
            configure_bounds: Some(noop_configure_bounds),
            wm_capabilities: Some(noop_wm_capabilities),
        },
    }
}

fn window_listeners() -> *const WindowListeners {
    WINDOW_LISTENERS.with(|l| {
        let mut slot = l.borrow_mut();
        if slot.is_none() {
            *slot = Some(Box::new(build_listeners()));
        }
        slot.as_ref().map(|b| &**b as *const WindowListeners).unwrap_or(std::ptr::null())
    })
}

unsafe extern "C" fn noop_leave(_d: *mut c_void, _p: *mut Proxy, _s: u32, _q: *mut Proxy) {}

unsafe extern "C" fn pointer_axis(data: *mut c_void, _p: *mut Proxy, _t: u32, axis: u32, value: i32) { unsafe {
    if axis != 0 {
        return;
    }
    let s = shared(data);
    let mut s = s.borrow_mut();
    s.axis_value = fixed(value) / AXIS_UNITS_PER_STEP;
}}

unsafe extern "C" fn pointer_axis_discrete(data: *mut c_void, _p: *mut Proxy, axis: u32, discrete: i32) { unsafe {
    if axis != 0 {
        return;
    }
    let s = shared(data);
    let mut s = s.borrow_mut();
    s.axis_notches += discrete as f32;
}}

unsafe extern "C" fn pointer_frame(data: *mut c_void, _p: *mut Proxy) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    let steps = if s.axis_notches != 0.0 { s.axis_notches } else { s.axis_value };
    s.axis_notches = 0.0;
    s.axis_value = 0.0;
    if steps != 0.0 {
        
        s.events.push(Event::Scroll { dx: 0.0, dy: -steps });
    }
}}
unsafe extern "C" fn noop_axis_source(_d: *mut c_void, _p: *mut Proxy, _a: u32) {}
unsafe extern "C" fn noop_axis_stop(_d: *mut c_void, _p: *mut Proxy, _t: u32, _a: u32) {}
unsafe extern "C" fn noop_repeat(_d: *mut c_void, _p: *mut Proxy, _a: i32, _b: i32) {}

unsafe extern "C" fn noop_configure_bounds(_d: *mut c_void, _t: *mut Proxy, _w: i32, _h: i32) {}

unsafe extern "C" fn noop_wm_capabilities(_d: *mut c_void, _t: *mut Proxy, _c: *mut Array) {}

unsafe extern "C" fn keyboard_enter(
    data: *mut c_void,
    _keyboard: *mut Proxy,
    _serial: u32,
    surface: *mut Proxy,
    _keys: *mut Array,
) { unsafe {
    if std::env::var_os("SIGHA_TRACE_INPUT").is_some() {
        eprintln!("wui: trace keyboard enter");
    }
    let s = shared(data);
    s.borrow_mut().focused = Some(surface);
}}

unsafe extern "C" fn keyboard_leave(
    data: *mut c_void,
    _keyboard: *mut Proxy,
    _serial: u32,
    _surface: *mut Proxy,
) { unsafe {
    if std::env::var_os("SIGHA_TRACE_INPUT").is_some() {
        eprintln!("wui: trace keyboard leave");
    }
    let s = shared(data);
    s.borrow_mut().focused = None;
}}

unsafe extern "C" fn keyboard_keymap(
    data: *mut c_void,
    _keyboard: *mut Proxy,
    format: u32,
    fd: c_int,
    size: u32,
) { unsafe {
    let s = shared(data);
    
    let file = std::fs::File::from_raw_fd(fd);
    if format != 1 {
        eprintln!("wui: keymap format {format} is not xkb v1, keys will type nothing");
        return;
    }
    let mut buf = vec![0u8; size as usize];
    {
        use std::io::Read as _;
        let mut file = file;
        if let Err(e) = file.read_exact(&mut buf) {
            eprintln!("wui: reading the compositor's keymap failed: {e}");
            return;
        }
    }
    while buf.last() == Some(&0) {
        buf.pop();
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    match Keymap::from_string(&text) {
        Ok(k) => {
            let mut s = s.borrow_mut();
            s.keys = Some(k);
            s.keymap_text = Some(text);
        }
        Err(e) => eprintln!("wui: the compositor's keymap did not compile: {e}"),
    }
}}

unsafe extern "C" fn keyboard_key(
    data: *mut c_void,
    _keyboard: *mut Proxy,
    _serial: u32,
    _time: u32,
    key: u32,
    state: u32,
) { unsafe {
    let pressed = state != 0;
    
    let evdev = key.min(u16::MAX as u32) as u16;
    let s = shared(data);
    let text = s.borrow().keys.as_ref().and_then(|k| k.text(evdev));
    let mut s = s.borrow_mut();
    match input::named_key(evdev) {
        Some(named) => s.events.push(Event::Key { key: named, pressed }),
        None => s.events.push(Event::KeyCode { code: evdev, pressed }),
    }
    if pressed
        && let Some(c) = text {
            s.events.push(Event::Text(c));
        }
}}

pub const START_MAXIMIZED: bool = true;

unsafe extern "C" fn keyboard_modifiers(
    data: *mut c_void,
    _keyboard: *mut Proxy,
    _serial: u32,
    depressed: u32,
    _latched: u32,
    locked: u32,
    group: u32,
) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    let Some(k) = s.keys.as_mut() else { return };
    k.set_state_mask(depressed, locked, group);
    let held = k.held();
    if held != s.mods {
        s.mods = held;
        let (ctrl, shift, alt, logo) = held;
        s.events.push(Event::Modifiers { ctrl, shift, alt, logo });
    }
}}

fn fixed(v: i32) -> f32 {
    v as f32 / 256.0
}

const AXIS_UNITS_PER_STEP: f32 = 10.0;

unsafe extern "C" fn pointer_enter(
    data: *mut c_void,
    _pointer: *mut Proxy,
    _serial: u32,
    _surface: *mut Proxy,
    x: i32,
    y: i32,
) { unsafe {
    let (x, y) = (fixed(x), fixed(y));
    let s = shared(data);
    let mut s = s.borrow_mut();
    s.pointer = (x, y);
    s.events.push(Event::PointerMove { x, y });
}}

unsafe extern "C" fn touch_down(
    data: *mut c_void,
    _touch: *mut Proxy,
    _serial: u32,
    _time: u32,
    surface: *mut Proxy,
    id: i32,
    x: i32,
    y: i32,
) { unsafe {
    let s = shared(data);
    let ours = { s.borrow().surface };
    if ours.is_null() || surface != ours {
        return;
    }
    let (x, y) = (fixed(x), fixed(y));
    let mut s = s.borrow_mut();
    let evs = s.touch.down(id, x, y);
    s.pointer = (x, y);
    s.events.extend(evs);
}}

unsafe extern "C" fn touch_up(data: *mut c_void, _touch: *mut Proxy, _serial: u32, _time: u32, id: i32) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    let evs = s.touch.up(id);
    s.events.extend(evs);
}}

unsafe extern "C" fn touch_motion(data: *mut c_void, _touch: *mut Proxy, _time: u32, id: i32, x: i32, y: i32) { unsafe {
    let (x, y) = (fixed(x), fixed(y));
    let s = shared(data);
    let mut s = s.borrow_mut();
    let evs = s.touch.motion(id, x, y);
    s.pointer = (x, y);
    s.events.extend(evs);
}}

unsafe extern "C" fn touch_cancel(data: *mut c_void, _touch: *mut Proxy) { unsafe {
    let s = shared(data);
    let mut s = s.borrow_mut();
    let evs = s.touch.cancel();
    s.events.extend(evs);
}}

fn touch_listener() -> wl_ffi::TouchListener {
    wl_ffi::TouchListener {
        down: Some(touch_down),
        up: Some(touch_up),
        motion: Some(touch_motion),
        frame: Some(noop_touch_frame),
        cancel: Some(touch_cancel),
        shape: Some(noop_touch_shape),
        orientation: Some(noop_touch_orientation),
    }
}

unsafe extern "C" fn noop_touch_frame(_d: *mut c_void, _t: *mut Proxy) {}
unsafe extern "C" fn noop_touch_shape(_d: *mut c_void, _t: *mut Proxy, _id: i32, _x: i32, _y: i32) {}
unsafe extern "C" fn noop_touch_orientation(_d: *mut c_void, _t: *mut Proxy, _id: i32, _o: i32) {}

unsafe extern "C" fn pointer_motion(data: *mut c_void, _pointer: *mut Proxy, _time: u32, x: i32, y: i32) { unsafe {
    let (x, y) = (fixed(x), fixed(y));
    let s = shared(data);
    let mut s = s.borrow_mut();
    s.pointer = (x, y);
    s.events.push(Event::PointerMove { x, y });
}}

unsafe extern "C" fn pointer_button(
    data: *mut c_void,
    _pointer: *mut Proxy,
    serial: u32,
    _time: u32,
    button: u32,
    state: u32,
) { unsafe {
    let s = shared(data);
    // A move or a popup grab needs the serial of the press that started it, so
    // every button records it, not only the one that begins a drag.
    s.borrow_mut().last_button_serial = serial;
    let b = match button {
        0x110 => MouseButton::Left,
        0x111 => MouseButton::Right,
        0x112 => MouseButton::Middle,
        other => MouseButton::Other(other as u16),
    };
    let (x, y) = s.borrow().pointer;
    let pressed = state != 0;
    s.borrow_mut().events.push(if pressed {
        Event::PointerDown { x, y, button: b }
    } else {
        Event::PointerUp { x, y, button: b }
    });
}}

impl Shared {
}

#[cfg(test)]
mod message_tables {
    use super::*;

    /// Every message that creates an object has to say which interface it
    /// creates, and the list has to end at a null. The library reads that list
    /// to build the proxy, so a null one is not a cosmetic defect: it is the
    /// crash this file exists to stay away from, and it would only show up on a
    /// machine with a compositor on it.
    ///
    /// Two messages are exceptions, named here rather than skipped quietly:
    /// `create_positioner` and `get_popup`. This file defines neither the
    /// positioner nor the popup interface, the window creates neither, and a
    /// message that is never sent cannot be got wrong at run time. Anything
    /// else that turns up unwired fails this.
    #[test]
    fn every_object_creating_message_names_the_interface_it_creates() {
        let tables: [(&str, &[Message]); 3] = [
            ("xdg_wm_base", &XDG_WM_BASE_REQUESTS),
            ("xdg_surface", &XDG_SURFACE_REQUESTS),
            ("xdg_toplevel", &XDG_TOPLEVEL_REQUESTS),
        ];
        let mut wired = 0usize;
        let mut unwired: Vec<String> = Vec::new();
        for (iface, msgs) in tables {
            for m in msgs {
                let sig = unsafe { std::ffi::CStr::from_ptr(m.signature) }
                    .to_str()
                    .expect("a signature");
                let made = sig.chars().filter(|c| *c == 'n').count();
                if made == 0 {
                    assert!(
                        m.types.is_null(),
                        "{iface}: {sig} creates nothing, so it carries no type list"
                    );
                    continue;
                }
                if m.types.is_null() {
                    unwired.push(format!("{iface}:{sig}"));
                    continue;
                }
                let mut named = 0usize;
                loop {
                    let t = unsafe { *m.types.add(named) };
                    if t.is_null() {
                        break;
                    }
                    named += 1;
                    assert!(
                        named <= made,
                        "{iface}: {sig} names more interfaces than objects it creates"
                    );
                }
                assert_eq!(
                    named, made,
                    "{iface}: {sig} names {named} of the {made} objects it creates"
                );
                wired += 1;
            }
        }
        assert_eq!(
            wired, 2,
            "the walk has to reach get_xdg_surface and get_toplevel; it reached {wired}"
        );
        assert_eq!(
            unwired,
            vec!["xdg_wm_base:n".to_string(), "xdg_surface:n?oo".to_string()],
            "the positioner and the popup are the only object-creating messages this file leaves unwired"
        );
    }
}

#[cfg(test)]
mod scale_tests {
    use super::pick_scale;

    #[test]
    fn the_finest_screen_wins() {
        assert_eq!(pick_scale(&[1, 2]), Some(2));
        assert_eq!(pick_scale(&[2, 1]), Some(2));
        assert_eq!(pick_scale(&[2, 2]), Some(2));
    }

    #[test]
    fn no_output_known_is_no_answer() {
        assert_eq!(pick_scale(&[]), None);
        assert_eq!(pick_scale(&[0, -1]), None);
    }
}
