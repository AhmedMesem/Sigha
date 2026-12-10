use std::ffi::{c_char, c_int, c_void, CStr, CString};

pub type Proxy = c_void;

pub type Display = c_void;

#[repr(C)]
pub struct Interface {
    pub name: *const c_char,
    pub version: c_int,
    pub method_count: c_int,
    pub methods: *const Message,
    pub event_count: c_int,
    pub events: *const Message,
}

#[repr(C)]
pub struct Message {
    pub name: *const c_char,
    pub signature: *const c_char,
    pub types: *const *const Interface,
}

unsafe impl Sync for Interface {}
unsafe impl Sync for Message {}

#[repr(C)]
pub struct Array {
    pub size: usize,
    pub alloc: usize,
    pub data: *mut c_void,
}

pub type RegistryGlobal =
    unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *const c_char, u32);

pub type RegistryGlobalRemove = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

#[repr(C)]
pub struct RegistryListener {
    pub global: Option<RegistryGlobal>,
    pub global_remove: Option<RegistryGlobalRemove>,
}

pub type SeatCapabilities = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

pub type SeatName = unsafe extern "C" fn(*mut c_void, *mut Proxy, *const c_char);

#[repr(C)]
pub struct SeatListener {
    pub capabilities: Option<SeatCapabilities>,
    pub name: Option<SeatName>,
}

pub struct OutputListener {
    pub geometry: Option<OutputGeometry>,
    pub mode: Option<OutputMode>,
    pub done: Option<OutputDone>,
    pub scale: Option<OutputScale>,
}

pub type OutputGeometry = unsafe extern "C" fn(
    *mut c_void,
    *mut Proxy,
    i32,
    i32,
    i32,
    i32,
    i32,
    *const c_char,
    *const c_char,
    i32,
);

pub type OutputMode = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, i32, i32, i32);
pub type OutputDone = unsafe extern "C" fn(*mut c_void, *mut Proxy);

pub type OutputScale = unsafe extern "C" fn(*mut c_void, *mut Proxy, i32);

pub type KeyboardKeymap = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, c_int, u32);
pub type KeyboardEnter = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *mut Proxy, *mut Array);
pub type KeyboardLeave = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *mut Proxy);
pub type KeyboardKey = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, u32, u32);
pub type KeyboardModifiers =
    unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, u32, u32, u32);
pub type KeyboardRepeatInfo = unsafe extern "C" fn(*mut c_void, *mut Proxy, i32, i32);

#[repr(C)]
pub struct KeyboardListener {
    pub keymap: Option<KeyboardKeymap>,
    pub enter: Option<KeyboardEnter>,
    pub leave: Option<KeyboardLeave>,
    pub key: Option<KeyboardKey>,
    pub modifiers: Option<KeyboardModifiers>,
    pub repeat_info: Option<KeyboardRepeatInfo>,
}

pub type PointerEnter = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *mut Proxy, i32, i32);
pub type PointerLeave = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *mut Proxy);
pub type PointerMotion = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, i32, i32);
pub type PointerButton = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, u32, u32);
pub type PointerAxis = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, i32);
pub type PointerFrame = unsafe extern "C" fn(*mut c_void, *mut Proxy);
pub type PointerAxisSource = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);
pub type PointerAxisStop = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32);
pub type PointerAxisDiscrete = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, i32);

#[repr(C)]
pub struct PointerListener {
    pub enter: Option<PointerEnter>,
    pub leave: Option<PointerLeave>,
    pub motion: Option<PointerMotion>,
    pub button: Option<PointerButton>,
    pub axis: Option<PointerAxis>,
    pub frame: Option<PointerFrame>,
    pub axis_source: Option<PointerAxisSource>,
    pub axis_stop: Option<PointerAxisStop>,
    pub axis_discrete: Option<PointerAxisDiscrete>,
}

pub type TouchDown =
    unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, *mut Proxy, i32, i32, i32);

pub type TouchUp = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, u32, i32);

pub type TouchMotion = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, i32, i32, i32);

pub type TouchFrame = unsafe extern "C" fn(*mut c_void, *mut Proxy);

pub type TouchCancel = unsafe extern "C" fn(*mut c_void, *mut Proxy);

pub type TouchShape = unsafe extern "C" fn(*mut c_void, *mut Proxy, i32, i32, i32);
pub type TouchOrientation = unsafe extern "C" fn(*mut c_void, *mut Proxy, i32, i32);

#[repr(C)]
pub struct TouchListener {
    pub down: Option<TouchDown>,
    pub up: Option<TouchUp>,
    pub motion: Option<TouchMotion>,
    pub frame: Option<TouchFrame>,
    pub cancel: Option<TouchCancel>,
    pub shape: Option<TouchShape>,
    pub orientation: Option<TouchOrientation>,
}

pub type SurfaceEnter = unsafe extern "C" fn(*mut c_void, *mut Proxy, *mut Proxy);
pub type SurfaceLeave = unsafe extern "C" fn(*mut c_void, *mut Proxy, *mut Proxy);
pub type SurfacePreferredScale = unsafe extern "C" fn(*mut c_void, *mut Proxy, i32);
pub type SurfacePreferredTransform = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

/// wl_surface's listener. The last two slots belong to the interface's sixth
/// version and are filled with no-ops: the dispatcher reads a slot whether or
/// not this client acts on the event.
#[repr(C)]
pub struct SurfaceListener {
    pub enter: Option<SurfaceEnter>,
    pub leave: Option<SurfaceLeave>,
    pub preferred_buffer_scale: Option<SurfacePreferredScale>,
    pub preferred_buffer_transform: Option<SurfacePreferredTransform>,
}

pub type DecorationConfigure = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

/// xdg_toplevel_decoration_v1 has one event: the mode the compositor settled on.
#[repr(C)]
pub struct ToplevelDecorationListener {
    pub configure: Option<DecorationConfigure>,
}

pub type WmBasePing = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

#[repr(C)]
pub struct WmBaseListener {
    pub ping: Option<WmBasePing>,
}

pub type SurfaceConfigure = unsafe extern "C" fn(*mut c_void, *mut Proxy, u32);

#[repr(C)]
pub struct XdgSurfaceListener {
    pub configure: Option<SurfaceConfigure>,
}

pub type ToplevelConfigure =
    unsafe extern "C" fn(*mut c_void, *mut Proxy, i32, i32, *mut Array);
pub type ToplevelClose = unsafe extern "C" fn(*mut c_void, *mut Proxy);
pub type ToplevelConfigureBounds =
    unsafe extern "C" fn(*mut c_void, *mut Proxy, i32, i32);
pub type ToplevelWmCapabilities = unsafe extern "C" fn(*mut c_void, *mut Proxy, *mut Array);

#[repr(C)]
pub struct ToplevelListener {
    pub configure: Option<ToplevelConfigure>,
    pub close: Option<ToplevelClose>,
    pub configure_bounds: Option<ToplevelConfigureBounds>,
    pub wm_capabilities: Option<ToplevelWmCapabilities>,
}

type DisplayConnect = unsafe extern "C" fn(*const c_char) -> *mut Display;
type DisplayConnectToFd = unsafe extern "C" fn(c_int) -> *mut Display;
type DisplayDisconnect = unsafe extern "C" fn(*mut Display);
type DisplayGetFd = unsafe extern "C" fn(*mut Display) -> c_int;
type DisplayDispatch = unsafe extern "C" fn(*mut Display) -> c_int;
type DisplayDispatchPending = unsafe extern "C" fn(*mut Display) -> c_int;
type DisplayFlush = unsafe extern "C" fn(*mut Display) -> c_int;
type DisplayRoundtrip = unsafe extern "C" fn(*mut Display) -> c_int;
type ProxyAddListener = unsafe extern "C" fn(*mut Proxy, *const *const c_void, *mut c_void) -> c_int;
type ProxyGetVersion = unsafe extern "C" fn(*const Proxy) -> u32;
type ProxyDestroy = unsafe extern "C" fn(*mut Proxy);
type ProxySetUserData = unsafe extern "C" fn(*mut Proxy, *mut c_void);
type ProxyGetUserData = unsafe extern "C" fn(*const Proxy) -> *mut c_void;
type ProxyMarshalFlags = unsafe extern "C" fn(
    *mut Proxy,
    u32,
    *const Interface,
    u32,
    u32,
    ...
) -> *mut Proxy;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn dlclose(handle: *mut c_void) -> c_int;
}

pub struct Lib {
    handle: *mut c_void,
    pub display_connect: DisplayConnect,
    pub display_connect_to_fd: DisplayConnectToFd,
    pub display_disconnect: DisplayDisconnect,
    pub display_get_fd: DisplayGetFd,
    pub display_dispatch: DisplayDispatch,
    pub display_dispatch_pending: DisplayDispatchPending,
    pub display_flush: DisplayFlush,
    pub display_roundtrip: DisplayRoundtrip,
    pub proxy_add_listener: ProxyAddListener,
    pub proxy_get_version: ProxyGetVersion,
    pub proxy_destroy: ProxyDestroy,
    pub proxy_set_user_data: ProxySetUserData,
    pub proxy_get_user_data: ProxyGetUserData,
    pub proxy_marshal_flags: ProxyMarshalFlags,
    
    pub wl_compositor_interface: *const Interface,
    pub wl_surface_interface: *const Interface,
    pub wl_shm_interface: *const Interface,
    pub wl_shm_pool_interface: *const Interface,
    pub wl_buffer_interface: *const Interface,
    pub wl_seat_interface: *const Interface,
    pub wl_output_interface: *const Interface,
    pub wl_keyboard_interface: *const Interface,
    pub wl_pointer_interface: *const Interface,
    pub wl_touch_interface: *const Interface,
    pub wl_registry_interface: *const Interface,
}

unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

impl Lib {
    
    fn load() -> Result<Lib, String> {
        let name = c"libwayland-client.so.0";
        let handle = unsafe { dlopen(name.as_ptr(), 2) };
        if handle.is_null() {
            return Err(format!("cannot load libwayland-client.so.0: {}", last_error()));
        }
        let lib = unsafe {
            Lib {
                handle,
                display_connect: fetch(handle, c"wl_display_connect")?,
                display_connect_to_fd: fetch(handle, c"wl_display_connect_to_fd")?,
                display_disconnect: fetch(handle, c"wl_display_disconnect")?,
                display_get_fd: fetch(handle, c"wl_display_get_fd")?,
                display_dispatch: fetch(handle, c"wl_display_dispatch")?,
                display_dispatch_pending: fetch(handle, c"wl_display_dispatch_pending")?,
                display_flush: fetch(handle, c"wl_display_flush")?,
                display_roundtrip: fetch(handle, c"wl_display_roundtrip")?,
                proxy_add_listener: fetch(handle, c"wl_proxy_add_listener")?,
                proxy_get_version: fetch(handle, c"wl_proxy_get_version")?,
                proxy_destroy: fetch(handle, c"wl_proxy_destroy")?,
                proxy_set_user_data: fetch(handle, c"wl_proxy_set_user_data")?,
                proxy_get_user_data: fetch(handle, c"wl_proxy_get_user_data")?,
                proxy_marshal_flags: fetch(handle, c"wl_proxy_marshal_flags")?,
                wl_compositor_interface: data(handle, c"wl_compositor_interface")?,
                wl_surface_interface: data(handle, c"wl_surface_interface")?,
                wl_shm_interface: data(handle, c"wl_shm_interface")?,
                wl_shm_pool_interface: data(handle, c"wl_shm_pool_interface")?,
                wl_buffer_interface: data(handle, c"wl_buffer_interface")?,
                wl_seat_interface: data(handle, c"wl_seat_interface")?,
                wl_output_interface: data(handle, c"wl_output_interface")?,
                wl_keyboard_interface: data(handle, c"wl_keyboard_interface")?,
                wl_pointer_interface: data(handle, c"wl_pointer_interface")?,
                wl_touch_interface: data(handle, c"wl_touch_interface")?,
                wl_registry_interface: data(handle, c"wl_registry_interface")?,
            }
        };
        Ok(lib)
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.handle);
        }
    }
}

// The compiler cannot check the cast below. T is chosen by the caller and
// transmute_copy reinterprets the bytes with no type relation to check, so a
// signature that does not match the symbol is accepted silently. The size
// assertion is the only check that exists; it stays, and nothing here should
// grow past it.
unsafe fn fetch<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> { unsafe {
    assert_eq!(
        std::mem::size_of::<T>(),
        std::mem::size_of::<*mut c_void>(),
        "a function pointer is the size of a data pointer on every target we build for"
    );
    let p = dlsym(handle, name.as_ptr());
    if p.is_null() {
        return Err(format!(
            "libwayland-client.so.0 has no {}: {}",
            name.to_string_lossy(),
            last_error()
        ));
    }
    Ok(std::mem::transmute_copy(&p))
}}

unsafe fn data(handle: *mut c_void, name: &CStr) -> Result<*const Interface, String> { unsafe {
    let p = dlsym(handle, name.as_ptr());
    if p.is_null() {
        return Err(format!(
            "libwayland-client.so.0 has no {}: {}",
            name.to_string_lossy(),
            last_error()
        ));
    }
    Ok(p as *const Interface)
}}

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

pub fn lib() -> Result<&'static Lib, String> {
    static ONCE: std::sync::OnceLock<Result<Lib, String>> = std::sync::OnceLock::new();
    match ONCE.get_or_init(Lib::load) {
        Ok(l) => Ok(l),
        Err(e) => Err(e.clone()),
    }
}

pub fn cstring(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("{s:?} has a NUL"))
}
