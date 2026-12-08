pub mod ffi;
pub mod frame;
pub mod mem;

use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};

use ffi::*;
use frame::{Buffer, PipelineData, PipelineSpec, Ring, Texture};
use crate::raw_handle::{RawDisplayHandle, RawWindowHandle};

const TRIANGLE_SPV: &[u8] = include_bytes!("triangle.spv");
pub const FRAMES_IN_FLIGHT: usize = 2;

#[derive(Clone, Copy, Default, Debug)]
pub struct FrameStats {
    
    pub fence_ms: f32,
    
    pub acquire_ms: f32,
    
    pub encode_ms: f32,
    pub submit_ms: f32,
    pub present_ms: f32,
}

#[derive(Debug)]
pub enum VkError {
    
    Skip,
    Fail(String),
}
impl std::fmt::Display for VkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VkError::Skip => write!(f, "frame skipped"),
            VkError::Fail(s) => write!(f, "{s}"),
        }
    }
}

fn check(r: VkResult, what: &str) -> Result<(), String> {
    if r == SUCCESS {
        Ok(())
    } else {
        Err(format!("{what}: VkResult {r}"))
    }
}

#[derive(Clone, Debug)]
pub struct AdapterInfo {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: &'static str,
    pub api_version: String,
    pub driver_name: String,
    pub driver_info: String,
}

// One adapter as the loader reported it, with the two queue facts that decide
// whether it can draw and, when a surface was given, whether it can present.
// The facts are kept apart from the verdict so that a refusal can quote both.
#[derive(Clone, Debug)]
pub struct AdapterReport {
    pub adapter: AdapterInfo,
    pub graphics: bool,
    pub present: Option<bool>,
}

impl AdapterReport {
    pub fn usable(&self) -> bool {
        self.graphics && self.present != Some(false)
    }

    // A refusal that says only "no device" leaves a person with nothing to act
    // on. The adapter's own name, its API version and its driver say what the
    // machine is missing; the reason at the end says why this one was passed
    // over.
    pub fn line(&self) -> String {
        let a = &self.adapter;
        let driver = if a.driver_info.is_empty() {
            a.driver_name.clone()
        } else {
            format!("{} ({})", a.driver_name, a.driver_info)
        };
        let mut s = format!(
            "  {} - {}, vendor 0x{:04x}, device 0x{:04x}, API {}, driver {}",
            a.name, a.device_type, a.vendor_id, a.device_id, a.api_version, driver
        );
        if !self.graphics {
            s.push_str(" - no graphics queue family");
        } else if self.present == Some(false) {
            s.push_str(" - graphics queue cannot present to this window");
        }
        s
    }
}

pub fn adapter_lines(reports: &[AdapterReport]) -> String {
    if reports.is_empty() {
        return "  (none: the loader loaded and enumerated zero devices)".to_string();
    }
    reports.iter().map(|r| r.line()).collect::<Vec<_>>().join("\n")
}

// One message for every way the adapter can be missing, so the windowed path,
// the headless path and the doctor all say the same thing with the same names
// in it.
pub fn no_adapter_message(why: &str, reports: &[AdapterReport], want: Option<&str>) -> String {
    match want {
        Some(w) => format!(
            "no adapter: {why}; SIGHA_VK_ADAPTER={w} matched none of the {} this loader enumerated:\n{}",
            reports.len(),
            adapter_lines(reports)
        ),
        None => format!(
            "no adapter: {why}; this loader enumerated {} device(s):\n{}",
            reports.len(),
            adapter_lines(reports)
        ),
    }
}

// SIGHA_VK_ADAPTER pins one adapter by a piece of its name, or the word `none`
// to make the Vulkan path behave as it does on a machine that has no adapter at
// all. The second value is the only honest proof of the no-adapter branch on a
// machine that has one, because a software adapter is still an adapter and the
// build machine has one.
pub fn choice_from(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else { return Ok(None) };
    let want = raw.trim();
    if want.is_empty() {
        return Ok(None);
    }
    if want.eq_ignore_ascii_case("none") {
        return Err("SIGHA_VK_ADAPTER=none asked the Vulkan path to run as if this machine had no adapter".to_string());
    }
    Ok(Some(want.to_ascii_lowercase()))
}

pub fn adapter_choice() -> Result<Option<String>, String> {
    choice_from(std::env::var("SIGHA_VK_ADAPTER").ok().as_deref())
}

// Every adapter the loader has, with its handle, so the caller can create a
// device on the one it picked. The instance is passed in rather than made here:
// the windowed path asks about its own surface, the headless path about none.
unsafe fn report_from(
    gipa: GetInstanceProcAddr,
    instance: Ptr,
    surface: Option<Handle>,
) -> Result<Vec<(Ptr, AdapterReport)>, String> { unsafe {
    let enumerate: unsafe extern "system" fn(Ptr, *mut u32, *mut Ptr) -> VkResult = {
        let p = gipa(instance, c"vkEnumeratePhysicalDevices".as_ptr());
        if p.is_null() {
            return Err("missing vkEnumeratePhysicalDevices".into());
        }
        std::mem::transmute(p)
    };
    let props_of: unsafe extern "system" fn(Ptr, *mut PhysicalDeviceProperties2) = {
        let p = gipa(instance, c"vkGetPhysicalDeviceProperties2".as_ptr());
        if p.is_null() {
            return Err("missing vkGetPhysicalDeviceProperties2".into());
        }
        std::mem::transmute(p)
    };
    let queues_of: unsafe extern "system" fn(Ptr, *mut u32, *mut QueueFamilyProperties) = {
        let p = gipa(instance, c"vkGetPhysicalDeviceQueueFamilyProperties".as_ptr());
        if p.is_null() {
            return Err("missing vkGetPhysicalDeviceQueueFamilyProperties".into());
        }
        std::mem::transmute(p)
    };
    let support: Option<unsafe extern "system" fn(Ptr, u32, Handle, *mut u32) -> VkResult> = surface.and_then(|_| {
        let p = gipa(instance, c"vkGetPhysicalDeviceSurfaceSupportKHR".as_ptr());
        if p.is_null() {
            None
        } else {
            Some(std::mem::transmute(p))
        }
    });
    let mut n = 0u32;
    check(enumerate(instance, &mut n, null_mut()), "enumerate devices")?;
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut devs: Vec<Ptr> = vec![null_mut(); n as usize];
    check(enumerate(instance, &mut n, devs.as_mut_ptr()), "enumerate devices")?;
    let mut out: Vec<(Ptr, AdapterReport)> = Vec::with_capacity(n as usize);
    for &d in &devs {
        let mut props2 = PhysicalDeviceProperties2 {
            sType: 1000059001,
            pNext: null_mut(),
            properties: PhysicalDeviceProperties::zeroed(),
        };
        let mut drv = PhysicalDeviceDriverProperties {
            sType: 1000196000,
            pNext: null_mut(),
            driverID: 0,
            driverName: [0; 256],
            driverInfo: [0; 256],
            conformanceVersion: [0; 4],
        };
        props2.pNext = &mut drv as *mut _ as *mut c_void;
        props_of(d, &mut props2);
        let p = &props2.properties;
        let av = p.api_version();
        let mut nq = 0u32;
        queues_of(d, &mut nq, null_mut());
        let mut qf: Vec<QueueFamilyProperties> = Vec::with_capacity(nq as usize);
        queues_of(d, &mut nq, qf.as_mut_ptr());
        qf.set_len(nq as usize);
        let mut graphics = false;
        let mut present = surface.map(|_| false);
        for (i, q) in qf.iter().enumerate() {
            if q.queueFlags & 1 == 0 {
                continue;
            }
            graphics = true;
            if let (Some(s), Some(sup)) = (surface, support) {
                let mut ok = 0u32;
                sup(d, i as u32, s, &mut ok);
                if ok != 0 {
                    present = Some(true);
                }
            }
        }
        out.push((
            d,
            AdapterReport {
                adapter: AdapterInfo {
                    name: p.device_name(),
                    vendor_id: p.vendor_id(),
                    device_id: p.device_id(),
                    device_type: device_type_name(p.device_type()),
                    api_version: format!("{}.{}.{}", av >> 22, (av >> 12) & 0x3ff, av & 0xfff),
                    driver_name: cstr_field(&drv.driverName),
                    driver_info: cstr_field(&drv.driverInfo),
                },
                graphics,
                present,
            },
        ));
    }
    Ok(out)
}}

fn device_type_name(t: u32) -> &'static str {
    match t {
        1 => "integrated GPU",
        2 => "discrete GPU",
        3 => "virtual GPU",
        4 => "CPU (software)",
        _ => "other",
    }
}

// Every adapter this machine has, without creating a device on any of them.
pub fn enumerate_report() -> Result<Vec<AdapterReport>, String> {
    unsafe {
        let gipa = open_loader()?;
        let g = Global::load(gipa)?;
        let app = ApplicationInfo {
            sType: 0,
            pNext: null(),
            pApplicationName: c"sigha".as_ptr(),
            applicationVersion: 1,
            pEngineName: c"sigha-vk".as_ptr(),
            engineVersion: 1,
            apiVersion: (1 << 22) | (2 << 12),
        };
        let ici = InstanceCreateInfo {
            sType: 1,
            pNext: null(),
            flags: 0,
            pApplicationInfo: &app,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: 0,
            ppEnabledExtensionNames: null(),
        };
        let mut instance: Ptr = null_mut();
        check((g.vkCreateInstance)(&ici, null(), &mut instance), "vkCreateInstance")?;
        let out = report_from(gipa, instance, None);
        destroy_instance(gipa, instance);
        Ok(out?.into_iter().map(|(_, r)| r).collect())
    }
}

unsafe fn destroy_instance(gipa: GetInstanceProcAddr, instance: Ptr) { unsafe {
    let p = gipa(instance, c"vkDestroyInstance".as_ptr());
    if !p.is_null() {
        let destroy: unsafe extern "system" fn(Ptr, *const c_void) = std::mem::transmute(p);
        destroy(instance, null());
    }
}}

struct Frame {
    acquire_sem: Handle,
    fence: Handle,
    cmd: Ptr,
}

struct SwapImage {
    image: Handle,
    
    initialized: bool,
    view: Handle,
    framebuffer: Handle,
    render_done: Handle,
}

pub struct Vk {
    _gipa: GetInstanceProcAddr,
    // The debug messenger, when it was asked for. Dropped before the instance
    // it belongs to.
    debug: Option<(ffi::DebugFns, Handle)>,
    f: Fns,
    instance: Ptr,
    surface: Handle,
    phys: Ptr,
    device: Ptr,
    queue: Ptr,
    queue_family: u32,
    pub adapter: AdapterInfo,
    format: u32,
    present_mode: u32,
    pub present_modes: Vec<u32>,
    min_images: u32,
    swapchain: Handle,
    extent: Extent2D,
    images: Vec<SwapImage>,
    
    front: Handle,
    front_ready: bool,
    
    pending_scroll: Option<((u32, u32, u32, u32), i32)>,
    render_pass: Handle,
    
    render_pass_load: Handle,
    pool: Handle,
    alloc: mem::Allocator,
    pipelines: Vec<PipelineData>,
    rings: Vec<Ring>,
    set_layouts: Vec<Handle>,
    desc_pools: Vec<Handle>,
    samplers: Vec<Handle>,
    textures: Vec<Texture>,
    buffers: Vec<Buffer>,
    def: frame::Deferred,
    frames: Vec<Frame>,
    frame_no: usize,
    want_size: (u32, u32),
    dirty: bool,
}

fn choose_present(have: &[u32], wayland: bool) -> u32 {
    let want = match std::env::var("SIGHA_PRESENT").ok().as_deref() {
        Some("mailbox") => PRESENT_MAILBOX,
        Some("immediate") => PRESENT_IMMEDIATE,
        Some("fifo") => PRESENT_FIFO,
        Some(other) => {
            eprintln!("vk: SIGHA_PRESENT={other} is not a mode; using the default");
            if wayland { PRESENT_MAILBOX } else { PRESENT_FIFO }
        }
        None => if wayland { PRESENT_MAILBOX } else { PRESENT_FIFO },
    };
    if have.contains(&want) {
        want
    } else {
        let names: Vec<&str> = have.iter().map(|&m| present_mode_name(m)).collect();
        eprintln!(
            "vk: present mode {} not offered (have {:?}); using FIFO",
            present_mode_name(want),
            names
        );
        PRESENT_FIFO 
    }
}

pub fn probe() -> Result<AdapterInfo, String> {
    unsafe {
        let gipa = open_loader()?;
        let g = Global::load(gipa)?;
        let app = ApplicationInfo {
            sType: 0,
            pNext: null(),
            pApplicationName: c"sigha".as_ptr(),
            applicationVersion: 1,
            pEngineName: c"sigha-vk".as_ptr(),
            engineVersion: 1,
            apiVersion: (1 << 22) | (2 << 12),
        };
        let ici = InstanceCreateInfo {
            sType: 1,
            pNext: null(),
            flags: 0,
            pApplicationInfo: &app,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: 0,
            ppEnabledExtensionNames: null(),
        };
        let mut instance: Ptr = null_mut();
        check((g.vkCreateInstance)(&ici, null(), &mut instance), "vkCreateInstance")?;
        let destroy_p = gipa(instance, c"vkDestroyInstance".as_ptr());
        let destroy = |inst: Ptr| {
            if !destroy_p.is_null() {
                let f: unsafe extern "system" fn(Ptr, *const c_void) = std::mem::transmute(destroy_p);
                f(inst, null());
            }
        };

        let enumerate: unsafe extern "system" fn(Ptr, *mut u32, *mut Ptr) -> VkResult = {
            let p = gipa(instance, c"vkEnumeratePhysicalDevices".as_ptr());
            if p.is_null() {
                destroy(instance);
                return Err("missing vkEnumeratePhysicalDevices".into());
            }
            std::mem::transmute(p)
        };
        let props_of: unsafe extern "system" fn(Ptr, *mut PhysicalDeviceProperties2) = {
            let p = gipa(instance, c"vkGetPhysicalDeviceProperties2".as_ptr());
            if p.is_null() {
                destroy(instance);
                return Err("missing vkGetPhysicalDeviceProperties2".into());
            }
            std::mem::transmute(p)
        };

        let mut n = 0u32;
        if let Err(e) = check(enumerate(instance, &mut n, null_mut()), "enumerate devices") {
            destroy(instance);
            return Err(e);
        }
        if n == 0 {
            destroy(instance);
            return Err("no Vulkan physical device".into());
        }
        let mut devs: Vec<Ptr> = vec![null_mut(); n as usize];
        if let Err(e) = check(enumerate(instance, &mut n, devs.as_mut_ptr()), "enumerate devices") {
            destroy(instance);
            return Err(e);
        }

        let mut best: Option<(u32, AdapterInfo)> = None;
        for &d in &devs {
            let mut props2 = PhysicalDeviceProperties2 {
                sType: 1000059001,
                pNext: null_mut(),
                properties: PhysicalDeviceProperties::zeroed(),
            };
            let mut drv = PhysicalDeviceDriverProperties {
                sType: 1000196000,
                pNext: null_mut(),
                driverID: 0,
                driverName: [0; 256],
                driverInfo: [0; 256],
                conformanceVersion: [0; 4],
            };
            props2.pNext = &mut drv as *mut _ as *mut c_void;
            props_of(d, &mut props2);
            let p = &props2.properties;
            let av = p.api_version();
            let rank = match p.device_type() { 1 => 0, 2 => 1, 3 => 2, _ => 3 };
            let info = AdapterInfo {
                name: p.device_name(),
                vendor_id: p.vendor_id(),
                device_id: p.device_id(),
                device_type: match p.device_type() {
                    1 => "integrated GPU",
                    2 => "discrete GPU",
                    3 => "virtual GPU",
                    4 => "CPU (software)",
                    _ => "other",
                },
                api_version: format!("{}.{}.{}", av >> 22, (av >> 12) & 0x3ff, av & 0xfff),
                driver_name: cstr_field(&drv.driverName),
                driver_info: cstr_field(&drv.driverInfo),
            };
            if best.as_ref().map_or(true, |b| rank < b.0) {
                best = Some((rank, info));
            }
        }
        destroy(instance);
        best.map(|b| b.1).ok_or_else(|| "no Vulkan physical device".to_string())
    }
}

/// Whether the debug messenger was asked for. It is off unless SIGHA_VK_DEBUG
/// is set, so the default run carries no callback and no layer traffic.
fn debug_wanted() -> bool {
    std::env::var_os("SIGHA_VK_DEBUG").is_some()
}

/// The driver's words. A validation message names the rule, the object and the
/// line of the module; without a messenger the same fault comes back as
/// VkResult -13, which says nothing at all.
///
/// What has been observed here and what has not: this box is glibc 2.35 and the
/// only validation-layer package obtainable for it needs 2.38, so no validation
/// layer loads and no validation message has ever arrived through this
/// callback. The callback itself is known to fire: with SIGHA_VK_DEBUG=1 the
/// loader's own messages come through it ("Unloading layer library ..." at
/// teardown). The layer that would speak about a shader is not on this machine,
/// which is why the SPIR-V validator carried the module work and why this
/// callback exists for the machine that has one.
unsafe extern "system" fn debug_callback(
    severity: u32,
    types: u32,
    data: *const ffi::DebugUtilsMessengerCallbackDataEXT,
    _user: *mut std::ffi::c_void,
) -> u32 { unsafe {
    if data.is_null() {
        return 0;
    }
    let d = &*data;
    let level = match severity {
        0x1000 => "error",
        0x100 => "warning",
        0x10 => "info",
        _ => "verbose",
    };
    let id = if d.pMessageIdName.is_null() {
        String::from("-")
    } else {
        CStr::from_ptr(d.pMessageIdName).to_string_lossy().into_owned()
    };
    let text = if d.pMessage.is_null() {
        String::from("-")
    } else {
        CStr::from_ptr(d.pMessage).to_string_lossy().into_owned()
    };
    eprintln!("vk debug {level} type {types} [{id} {}] {text}", d.messageIdNumber);
    // VK_FALSE: report and carry on. Aborting here would turn a warning into a
    // crash in a window the user is looking at.
    0
}}

unsafe fn open_debug(gipa: GetInstanceProcAddr, instance: Ptr) -> Option<(ffi::DebugFns, Handle)> { unsafe {
    let f = ffi::DebugFns::load(gipa, instance)?;
    let ci = ffi::DebugUtilsMessengerCreateInfoEXT {
        sType: 1_000_128_004,
        pNext: null(),
        flags: 0,
        // verbose, info, warning and error
        messageSeverity: 0x1111,
        // general, validation and performance
        messageType: 0x7,
        pfnUserCallback: Some(debug_callback),
        pUserData: null_mut(),
    };
    let mut messenger: Handle = 0;
    let r = (f.vkCreateDebugUtilsMessengerEXT)(instance, &ci, null(), &mut messenger);
    if r != 0 {
        eprintln!("vk debug: vkCreateDebugUtilsMessengerEXT returned {r}; continuing without it");
        return None;
    }
    Some((f, messenger))
}}

impl Vk {
    pub fn new(display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<Vk, String> {
        unsafe { Self::new_inner(display, window, w, h) }
    }

    unsafe fn new_inner(display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<Vk, String> { unsafe {
        let gipa = open_loader()?;
        let g = Global::load(gipa)?;

        let mut n = 0u32;
        check((g.vkEnumerateInstanceExtensionProperties)(null(), &mut n, null_mut()), "instance extensions")?;
        let mut exts: Vec<ExtensionProperties> = Vec::with_capacity(n as usize);
        check(
            (g.vkEnumerateInstanceExtensionProperties)(null(), &mut n, exts.as_mut_ptr()),
            "instance extensions",
        )?;
        exts.set_len(n as usize);
        let has = |name: &CStr| exts.iter().any(|e| CStr::from_ptr(e.extensionName.as_ptr()) == name);

        let platform_ext: &CStr = match (display, window) {
            (RawDisplayHandle::Xlib(_), RawWindowHandle::Xlib(_)) => c"VK_KHR_xlib_surface",
            (RawDisplayHandle::Xcb(_), RawWindowHandle::Xcb(_)) => c"VK_KHR_xcb_surface",
            (RawDisplayHandle::Wayland(_), RawWindowHandle::Wayland(_)) => c"VK_KHR_wayland_surface",
            (RawDisplayHandle::Windows(_), RawWindowHandle::Win32(_)) => c"VK_KHR_win32_surface",
            _ => return Err("window system not supported by the Vulkan layer".into()),
        };
        if !has(c"VK_KHR_surface") || !has(platform_ext) {
            return Err(format!("driver lacks VK_KHR_surface or {}", platform_ext.to_string_lossy()));
        }
        let mut inst_exts: Vec<*const c_char> = vec![c"VK_KHR_surface".as_ptr(), platform_ext.as_ptr()];
        if debug_wanted() && has(ffi::DEBUG_UTILS_EXTENSION) {
            inst_exts.push(ffi::DEBUG_UTILS_EXTENSION.as_ptr());
        }

        let app = ApplicationInfo {
            sType: 0,
            pNext: null(),
            pApplicationName: c"sigha".as_ptr(),
            applicationVersion: 1,
            pEngineName: c"sigha-vk".as_ptr(),
            engineVersion: 1,
            apiVersion: (1 << 22) | (2 << 12), 
        };
        let ici = InstanceCreateInfo {
            sType: 1,
            pNext: null(),
            flags: 0,
            pApplicationInfo: &app,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: inst_exts.len() as u32,
            ppEnabledExtensionNames: inst_exts.as_ptr(),
        };
        let mut instance: Ptr = null_mut();
        check((g.vkCreateInstance)(&ici, null(), &mut instance), "vkCreateInstance")?;
        let f = Fns::load(gipa, instance)?;

        let mut surface: Handle = 0;
        match (display, window) {
            (RawDisplayHandle::Xlib(d), RawWindowHandle::Xlib(wh)) => {
                let ci = XlibSurfaceCreateInfo {
                    sType: 1000004000,
                    pNext: null(),
                    flags: 0,
                    dpy: d.display.map_or(null_mut(), |p| p.as_ptr()),
                    window: wh.window as u64,
                };
                let p = gipa(instance, c"vkCreateXlibSurfaceKHR".as_ptr());
                if p.is_null() { return Err("missing vkCreateXlibSurfaceKHR".into()); }
                let create: unsafe extern "system" fn(Ptr, *const XlibSurfaceCreateInfo, *const c_void, *mut Handle) -> VkResult =
                    std::mem::transmute(p);
                check(create(instance, &ci, null(), &mut surface), "xlib surface")?;
            }
            (RawDisplayHandle::Xcb(d), RawWindowHandle::Xcb(wh)) => {
                let ci = XcbSurfaceCreateInfo {
                    sType: 1000005000,
                    pNext: null(),
                    flags: 0,
                    connection: d.connection.map_or(null_mut(), |p| p.as_ptr()),
                    window: wh.window.get(),
                };
                let p = gipa(instance, c"vkCreateXcbSurfaceKHR".as_ptr());
                if p.is_null() { return Err("missing vkCreateXcbSurfaceKHR".into()); }
                let create: unsafe extern "system" fn(Ptr, *const XcbSurfaceCreateInfo, *const c_void, *mut Handle) -> VkResult =
                    std::mem::transmute(p);
                check(create(instance, &ci, null(), &mut surface), "xcb surface")?;
            }
            (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(wh)) => {
                let ci = WaylandSurfaceCreateInfo {
                    sType: 1000006000,
                    pNext: null(),
                    flags: 0,
                    display: d.display.as_ptr(),
                    surface: wh.surface.as_ptr(),
                };
                let p = gipa(instance, c"vkCreateWaylandSurfaceKHR".as_ptr());
                if p.is_null() { return Err("missing vkCreateWaylandSurfaceKHR".into()); }
                let create: unsafe extern "system" fn(Ptr, *const WaylandSurfaceCreateInfo, *const c_void, *mut Handle) -> VkResult =
                    std::mem::transmute(p);
                check(create(instance, &ci, null(), &mut surface), "wayland surface")?;
            }
            (RawDisplayHandle::Windows(_), RawWindowHandle::Win32(wh)) => {
                let ci = Win32SurfaceCreateInfo {
                    sType: 1000009000,
                    pNext: null(),
                    flags: 0,
                    hinstance: wh.hinstance.map_or(null_mut(), |h| h.get() as *mut c_void),
                    hwnd: wh.window.get() as *mut c_void,
                };
                let p = gipa(instance, c"vkCreateWin32SurfaceKHR".as_ptr());
                if p.is_null() { return Err("missing vkCreateWin32SurfaceKHR".into()); }
                let create: unsafe extern "system" fn(Ptr, *const Win32SurfaceCreateInfo, *const c_void, *mut Handle) -> VkResult =
                    std::mem::transmute(p);
                check(create(instance, &ci, null(), &mut surface), "win32 surface")?;
            }
            _ => unreachable!(),
        }
        let wayland = matches!(window, RawWindowHandle::Wayland(_));

        let mut n = 0u32;
        check((f.vkEnumeratePhysicalDevices)(instance, &mut n, null_mut()), "enumerate devices")?;
        if n == 0 {
            return Err("no Vulkan physical device".into());
        }
        let mut devs: Vec<Ptr> = vec![null_mut(); n as usize];
        check((f.vkEnumeratePhysicalDevices)(instance, &mut n, devs.as_mut_ptr()), "enumerate devices")?;
        let mut pick: Option<(Ptr, u32, u32)> = None; 
        for &d in &devs {
            let mut props = PhysicalDeviceProperties::zeroed();
            (f.vkGetPhysicalDeviceProperties)(d, &mut props);
            let mut nq = 0u32;
            (f.vkGetPhysicalDeviceQueueFamilyProperties)(d, &mut nq, null_mut());
            let mut qf: Vec<QueueFamilyProperties> = Vec::with_capacity(nq as usize);
            (f.vkGetPhysicalDeviceQueueFamilyProperties)(d, &mut nq, qf.as_mut_ptr());
            qf.set_len(nq as usize);
            for (i, q) in qf.iter().enumerate() {
                let mut sup = 0u32;
                (f.vkGetPhysicalDeviceSurfaceSupportKHR)(d, i as u32, surface, &mut sup);
                if q.queueFlags & 1 != 0 && sup != 0 {
                    
                    let rank = match props.device_type() { 1 => 0, 2 => 1, 3 => 2, _ => 3 };
                    if pick.map_or(true, |p| rank < p.2) {
                        pick = Some((d, i as u32, rank));
                    }
                    break;
                }
            }
        }
        // The refusal names the adapters rather than the absence: "no device" on
        // its own leaves a person with nothing to act on.
        if let Err(why) = adapter_choice() {
            let rows = report_from(gipa, instance, Some(surface)).unwrap_or_default();
            let reports: Vec<AdapterReport> = rows.into_iter().map(|(_, r)| r).collect();
            return Err(format!("{why}; the adapters this loader enumerated:\n{}", adapter_lines(&reports)));
        }
        let want = adapter_choice().ok().flatten();
        let (phys, queue_family, _) = match pick {
            Some(p) => p,
            None => {
                let rows = report_from(gipa, instance, Some(surface)).unwrap_or_default();
                let reports: Vec<AdapterReport> = rows.into_iter().map(|(_, r)| r).collect();
                return Err(no_adapter_message(
                    "nothing has a graphics queue that can present to this window",
                    &reports,
                    want.as_deref(),
                ));
            }
        };
        if let Some(w) = &want {
            let mut chosen = PhysicalDeviceProperties::zeroed();
            (f.vkGetPhysicalDeviceProperties)(phys, &mut chosen);
            if !chosen.device_name().to_ascii_lowercase().contains(w) {
                let rows = report_from(gipa, instance, Some(surface)).unwrap_or_default();
                let reports: Vec<AdapterReport> = rows.into_iter().map(|(_, r)| r).collect();
                return Err(no_adapter_message(
                    "the adapter this window can use is not the one SIGHA_VK_ADAPTER names",
                    &reports,
                    Some(w),
                ));
            }
        }

        let mut props2 = PhysicalDeviceProperties2 {
            sType: 1000059001,
            pNext: null_mut(),
            properties: PhysicalDeviceProperties::zeroed(),
        };
        let mut drv = PhysicalDeviceDriverProperties {
            sType: 1000196000,
            pNext: null_mut(),
            driverID: 0,
            driverName: [0; 256],
            driverInfo: [0; 256],
            conformanceVersion: [0; 4],
        };
        props2.pNext = &mut drv as *mut _ as *mut c_void;
        (f.vkGetPhysicalDeviceProperties2)(phys, &mut props2);
        let p = &props2.properties;
        let av = p.api_version();
        let adapter = AdapterInfo {
            name: p.device_name(),
            vendor_id: p.vendor_id(),
            device_id: p.device_id(),
            device_type: match p.device_type() {
                1 => "integrated GPU",
                2 => "discrete GPU",
                3 => "virtual GPU",
                4 => "CPU (software)",
                _ => "other",
            },
            api_version: format!("{}.{}.{}", av >> 22, (av >> 12) & 0x3ff, av & 0xfff),
            driver_name: cstr_field(&drv.driverName),
            driver_info: cstr_field(&drv.driverInfo),
        };

        let prio = 1.0f32;
        let qci = DeviceQueueCreateInfo {
            sType: 2,
            pNext: null(),
            flags: 0,
            queueFamilyIndex: queue_family,
            queueCount: 1,
            pQueuePriorities: &prio,
        };
        let dev_exts = [c"VK_KHR_swapchain".as_ptr()];
        let dci = DeviceCreateInfo {
            sType: 3,
            pNext: null(),
            flags: 0,
            queueCreateInfoCount: 1,
            pQueueCreateInfos: &qci,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: 1,
            ppEnabledExtensionNames: dev_exts.as_ptr() as *const *const c_char,
            pEnabledFeatures: null(),
        };
        let mut device: Ptr = null_mut();
        check((f.vkCreateDevice)(phys, &dci, null(), &mut device), "vkCreateDevice")?;
        let mut queue: Ptr = null_mut();
        (f.vkGetDeviceQueue)(device, queue_family, 0, &mut queue);

        let mut n = 0u32;
        (f.vkGetPhysicalDeviceSurfaceFormatsKHR)(phys, surface, &mut n, null_mut());
        let mut fmts = vec![SurfaceFormat::default(); n as usize];
        (f.vkGetPhysicalDeviceSurfaceFormatsKHR)(phys, surface, &mut n, fmts.as_mut_ptr());
        
        let prefer: [u32; 2] = if std::env::var_os("SIGHA_VK_FMT_RGBA").is_some() { [37, 44] } else { [44, 37] };
        let format = fmts
            .iter()
            .find(|s| s.format == prefer[0] || s.format == prefer[1]) 
            .or(fmts.first())
            .ok_or("surface offers no formats")?
            .format;
        let mut n = 0u32;
        (f.vkGetPhysicalDeviceSurfacePresentModesKHR)(phys, surface, &mut n, null_mut());
        let mut modes = vec![0u32; n as usize];
        (f.vkGetPhysicalDeviceSurfacePresentModesKHR)(phys, surface, &mut n, modes.as_mut_ptr());
        let present_mode = choose_present(&modes, wayland);
        eprintln!(
            "vk: present mode {}, session {}",
            present_mode_name(present_mode),
            if wayland { "wayland" } else { "not wayland" }
        );

        let mut memprops: PhysicalDeviceMemoryProperties = std::mem::zeroed();
        (f.vkGetPhysicalDeviceMemoryProperties)(phys, &mut memprops);

        let debug = if debug_wanted() { open_debug(gipa, instance) } else { None };
        let mut vk = Vk {
            _gipa: gipa,
            debug,
            f,
            instance,
            surface,
            phys,
            device,
            queue,
            queue_family,
            adapter,
            format,
            present_mode,
            present_modes: modes,
            min_images: 0,
            swapchain: 0,
            extent: Extent2D::default(),
            images: Vec::new(),
            front: 0,
            front_ready: false,
            pending_scroll: None,
            render_pass: 0,
            render_pass_load: 0,
            pool: 0,
            alloc: mem::Allocator::new(memprops),
            pipelines: Vec::new(),
            rings: Vec::new(),
            set_layouts: Vec::new(),
            desc_pools: Vec::new(),
            samplers: Vec::new(),
            textures: Vec::new(),
            buffers: Vec::new(),
            def: Default::default(),
            frames: Vec::new(),
            frame_no: 0,
            want_size: (w, h),
            dirty: false,
        };
        vk.build_static()?;
        vk.build_swapchain()?;
        Ok(vk)
    }}

    pub fn new_headless(w: u32, h: u32) -> Result<Vk, String> {
        unsafe { Self::new_headless_inner(w, h) }
    }

    unsafe fn new_headless_inner(w: u32, h: u32) -> Result<Vk, String> { unsafe {
        let gipa = open_loader()?;
        let g = Global::load(gipa)?;
        // VK_KHR_surface is enabled even though no surface is made: one function
        // table serves both paths, and a table with a hole in it would turn the
        // headless run into a different code path from the windowed one.
        let mut n = 0u32;
        check((g.vkEnumerateInstanceExtensionProperties)(null(), &mut n, null_mut()), "instance extensions")?;
        let mut exts: Vec<ExtensionProperties> = Vec::with_capacity(n as usize);
        check((g.vkEnumerateInstanceExtensionProperties)(null(), &mut n, exts.as_mut_ptr()), "instance extensions")?;
        exts.set_len(n as usize);
        let has_surface = exts.iter().any(|e| CStr::from_ptr(e.extensionName.as_ptr()) == c"VK_KHR_surface");
        let mut inst_exts: Vec<*const c_char> = vec![c"VK_KHR_surface".as_ptr()];
        if has_surface && debug_wanted() && exts.iter().any(|e| CStr::from_ptr(e.extensionName.as_ptr()) == ffi::DEBUG_UTILS_EXTENSION) {
            inst_exts.push(ffi::DEBUG_UTILS_EXTENSION.as_ptr());
        }
        let (ext_count, ext_ptr) = if has_surface { (inst_exts.len() as u32, inst_exts.as_ptr()) } else { (0u32, null()) };
        let app = ApplicationInfo {
            sType: 0,
            pNext: null(),
            pApplicationName: c"sigha".as_ptr(),
            applicationVersion: 1,
            pEngineName: c"sigha-vk".as_ptr(),
            engineVersion: 1,
            apiVersion: (1 << 22) | (2 << 12),
        };
        let ici = InstanceCreateInfo {
            sType: 1,
            pNext: null(),
            flags: 0,
            pApplicationInfo: &app,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: ext_count,
            ppEnabledExtensionNames: ext_ptr,
        };
        let mut instance: Ptr = null_mut();
        check((g.vkCreateInstance)(&ici, null(), &mut instance), "vkCreateInstance")?;
        let f = match Fns::load(gipa, instance) {
            Ok(f) => f,
            Err(e) => {
                destroy_instance(gipa, instance);
                return Err(e);
            }
        };
        if let Err(why) = adapter_choice() {
            let rows = report_from(gipa, instance, None).unwrap_or_default();
            let reports: Vec<AdapterReport> = rows.into_iter().map(|(_, r)| r).collect();
            destroy_instance(gipa, instance);
            return Err(format!("{why}; the adapters this loader enumerated:\n{}", adapter_lines(&reports)));
        }
        let want = adapter_choice().ok().flatten();
        let rows = match report_from(gipa, instance, None) {
            Ok(r) => r,
            Err(e) => {
                destroy_instance(gipa, instance);
                return Err(e);
            }
        };
        let mut pick: Option<(Ptr, u32, u32)> = None;
        for (d, rep) in &rows {
            if !rep.usable() {
                continue;
            }
            if let Some(w) = &want {
                if !rep.adapter.name.to_ascii_lowercase().contains(w) {
                    continue;
                }
            }
            let mut nq = 0u32;
            (f.vkGetPhysicalDeviceQueueFamilyProperties)(*d, &mut nq, null_mut());
            let mut qf: Vec<QueueFamilyProperties> = Vec::with_capacity(nq as usize);
            (f.vkGetPhysicalDeviceQueueFamilyProperties)(*d, &mut nq, qf.as_mut_ptr());
            qf.set_len(nq as usize);
            let Some(i) = qf.iter().position(|q| q.queueFlags & 1 != 0) else { continue };
            let rank = match rep.adapter.device_type {
                "integrated GPU" => 0,
                "discrete GPU" => 1,
                "virtual GPU" => 2,
                _ => 3,
            };
            if pick.map_or(true, |p| rank < p.2) {
                pick = Some((*d, i as u32, rank));
            }
        }
        let Some((phys, queue_family, _)) = pick else {
            let reports: Vec<AdapterReport> = rows.into_iter().map(|(_, r)| r).collect();
            destroy_instance(gipa, instance);
            return Err(no_adapter_message("nothing has a graphics queue", &reports, want.as_deref()));
        };
        let Some(adapter) = rows.iter().find(|(d, _)| *d == phys).map(|(_, r)| r.adapter.clone()) else {
            destroy_instance(gipa, instance);
            return Err("the adapter disappeared between enumeration and device creation".to_string());
        };
        let prio = 1.0f32;
        let qci = DeviceQueueCreateInfo {
            sType: 2,
            pNext: null(),
            flags: 0,
            queueFamilyIndex: queue_family,
            queueCount: 1,
            pQueuePriorities: &prio,
        };
        let dci = DeviceCreateInfo {
            sType: 3,
            pNext: null(),
            flags: 0,
            queueCreateInfoCount: 1,
            pQueueCreateInfos: &qci,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: 0,
            ppEnabledExtensionNames: null(),
            pEnabledFeatures: null(),
        };
        let mut device: Ptr = null_mut();
        if let Err(e) = check((f.vkCreateDevice)(phys, &dci, null(), &mut device), "vkCreateDevice") {
            destroy_instance(gipa, instance);
            return Err(e);
        }
        let mut queue: Ptr = null_mut();
        (f.vkGetDeviceQueue)(device, queue_family, 0, &mut queue);
        let mut memprops: PhysicalDeviceMemoryProperties = std::mem::zeroed();
        (f.vkGetPhysicalDeviceMemoryProperties)(phys, &mut memprops);
        let (w, h) = (w.max(1), h.max(1));
        let debug = if debug_wanted() { open_debug(gipa, instance) } else { None };
        let mut vk = Vk {
            _gipa: gipa,
            debug,
            f,
            instance,
            surface: 0,
            phys,
            device,
            queue,
            queue_family,
            adapter,
            format: frame::FORMAT_RGBA8,
            present_mode: PRESENT_FIFO,
            present_modes: Vec::new(),
            min_images: 0,
            swapchain: 0,
            extent: Extent2D { width: w, height: h },
            images: Vec::new(),
            front: 0,
            front_ready: false,
            pending_scroll: None,
            render_pass: 0,
            render_pass_load: 0,
            pool: 0,
            alloc: mem::Allocator::new(memprops),
            pipelines: Vec::new(),
            rings: Vec::new(),
            set_layouts: Vec::new(),
            desc_pools: Vec::new(),
            samplers: Vec::new(),
            textures: Vec::new(),
            buffers: Vec::new(),
            def: Default::default(),
            frames: Vec::new(),
            frame_no: 0,
            want_size: (w, h),
            dirty: false,
        };
        vk.build_static()?;
        Ok(vk)
    }}

    unsafe fn build_static(&mut self) -> Result<(), String> { unsafe {
        let f = &*(&self.f as *const Fns); 
        let d = self.device;

        let att = AttachmentDescription {
            flags: 0,
            format: self.format,
            samples: 1,
            loadOp: 1,  
            storeOp: 0, 
            stencilLoadOp: 2,
            stencilStoreOp: 1,
            initialLayout: 0,
            finalLayout: 1000001002, 
        };
        let aref = AttachmentReference { attachment: 0, layout: 2 };
        let sub = SubpassDescription {
            flags: 0,
            pipelineBindPoint: 0,
            inputAttachmentCount: 0,
            pInputAttachments: null(),
            colorAttachmentCount: 1,
            pColorAttachments: &aref,
            pResolveAttachments: null(),
            pDepthStencilAttachment: null(),
            preserveAttachmentCount: 0,
            pPreserveAttachments: null(),
        };
        let dep = SubpassDependency {
            srcSubpass: !0,
            dstSubpass: 0,
            srcStageMask: 0x400,
            dstStageMask: 0x400,
            srcAccessMask: 0,
            dstAccessMask: 0x100,
            dependencyFlags: 0,
        };
        let rpci = RenderPassCreateInfo {
            sType: 38,
            pNext: null(),
            flags: 0,
            attachmentCount: 1,
            pAttachments: &att,
            subpassCount: 1,
            pSubpasses: &sub,
            dependencyCount: 1,
            pDependencies: &dep,
        };
        check((f.vkCreateRenderPass)(d, &rpci, null(), &mut self.render_pass), "render pass")?;

        let att_load = AttachmentDescription {
            flags: 0,
            format: self.format,
            samples: 1,
            loadOp: 0,  
            storeOp: 0, 
            stencilLoadOp: 2,
            stencilStoreOp: 1,
            initialLayout: 7, 
            finalLayout: 1000001002, 
        };
        let rpci_load = RenderPassCreateInfo {
            sType: 38,
            pNext: null(),
            flags: 0,
            attachmentCount: 1,
            pAttachments: &att_load,
            subpassCount: 1,
            pSubpasses: &sub,
            dependencyCount: 1,
            pDependencies: &dep,
        };
        check((f.vkCreateRenderPass)(d, &rpci_load, null(), &mut self.render_pass_load), "render pass load")?;

        self.create_pipeline(&PipelineSpec {
            spv: TRIANGLE_SPV,
            vs: c"vs",
            fs: c"fs",
            stride: 0,
            attrs: &[],
            set_layouts: &[],
        })?;

        let cpci = CommandPoolCreateInfo { sType: 39, pNext: null(), flags: 2, queueFamilyIndex: self.queue_family };
        check((f.vkCreateCommandPool)(d, &cpci, null(), &mut self.pool), "command pool")?;
        for _ in 0..FRAMES_IN_FLIGHT {
            let cai = CommandBufferAllocateInfo { sType: 40, pNext: null(), commandPool: self.pool, level: 0, commandBufferCount: 1 };
            let mut cmd: Ptr = null_mut();
            check((f.vkAllocateCommandBuffers)(d, &cai, &mut cmd), "command buffer")?;
            let sci = SemaphoreCreateInfo { sType: 9, pNext: null(), flags: 0 };
            let mut sem = 0;
            check((f.vkCreateSemaphore)(d, &sci, null(), &mut sem), "semaphore")?;
            let fci = FenceCreateInfo { sType: 8, pNext: null(), flags: 1 };
            let mut fence = 0;
            check((f.vkCreateFence)(d, &fci, null(), &mut fence), "fence")?;
            self.frames.push(Frame { acquire_sem: sem, fence, cmd });
            let ring = Ring::new(self, 256 << 10)?;
            self.rings.push(ring);
        }
        Ok(())
    }}

    unsafe fn destroy_swapchain_objects(&mut self) { unsafe {
        let f = &self.f;
        for im in self.images.drain(..) {
            (f.vkDestroyFramebuffer)(self.device, im.framebuffer, null());
            (f.vkDestroyImageView)(self.device, im.view, null());
            (f.vkDestroySemaphore)(self.device, im.render_done, null());
        }
        if self.front != 0 {
            (f.vkDestroyImage)(self.device, self.front, null());
            self.front = 0;
            self.front_ready = false;
        }
    }}

    unsafe fn build_swapchain(&mut self) -> Result<(), String> { unsafe {
        let f = &*(&self.f as *const Fns); 
        let d = self.device;
        (f.vkDeviceWaitIdle)(d);
        let mut caps = SurfaceCapabilities::default();
        check((f.vkGetPhysicalDeviceSurfaceCapabilitiesKHR)(self.phys, self.surface, &mut caps), "surface caps")?;
        let extent = if caps.currentExtent.width != u32::MAX {
            caps.currentExtent
        } else {
            Extent2D {
                width: self.want_size.0.clamp(caps.minImageExtent.width, caps.maxImageExtent.width.max(1)),
                height: self.want_size.1.clamp(caps.minImageExtent.height, caps.maxImageExtent.height.max(1)),
            }
        };
        if extent.width == 0 || extent.height == 0 {
            self.dirty = true;
            return Ok(()); 
        }
        let mut count = caps.minImageCount + 1;
        if caps.maxImageCount != 0 {
            count = count.min(caps.maxImageCount);
        }
        self.min_images = count;
        let composite = if caps.supportedCompositeAlpha & 1 != 0 {
            1
        } else {
            caps.supportedCompositeAlpha & caps.supportedCompositeAlpha.wrapping_neg()
        };
        let old = self.swapchain;
        let sci = SwapchainCreateInfo {
            sType: 1000001000,
            pNext: null(),
            flags: 0,
            surface: self.surface,
            minImageCount: count,
            imageFormat: self.format,
            imageColorSpace: 0,
            imageExtent: extent,
            imageArrayLayers: 1,
            imageUsage: 0x10,
            imageSharingMode: 0,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
            preTransform: caps.currentTransform,
            compositeAlpha: composite,
            presentMode: self.present_mode,
            clipped: 1,
            oldSwapchain: old,
        };
        let mut sc: Handle = 0;
        let r = (f.vkCreateSwapchainKHR)(d, &sci, null(), &mut sc);
        self.destroy_swapchain_objects();
        if old != 0 {
            (f.vkDestroySwapchainKHR)(d, old, null());
            self.swapchain = 0;
        }
        check(r, "vkCreateSwapchainKHR")?;
        self.swapchain = sc;
        self.extent = extent;

        let mut n = 0u32;
        (f.vkGetSwapchainImagesKHR)(d, sc, &mut n, null_mut());
        let mut imgs = vec![0u64; n as usize];
        (f.vkGetSwapchainImagesKHR)(d, sc, &mut n, imgs.as_mut_ptr());
        for &img in &imgs {
            let ivci = ImageViewCreateInfo {
                sType: 15, pNext: null(), flags: 0, image: img, viewType: 1, format: self.format,
                components: [0; 4],
                subresourceRange: ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 },
            };
            let mut view = 0;
            check((f.vkCreateImageView)(d, &ivci, null(), &mut view), "image view")?;
            let fbci = FramebufferCreateInfo {
                sType: 37, pNext: null(), flags: 0, renderPass: self.render_pass,
                attachmentCount: 1, pAttachments: &view, width: extent.width, height: extent.height, layers: 1,
            };
            let mut fb = 0;
            check((f.vkCreateFramebuffer)(d, &fbci, null(), &mut fb), "framebuffer")?;
            let sem_ci = SemaphoreCreateInfo { sType: 9, pNext: null(), flags: 0 };
            let mut done = 0;
            check((f.vkCreateSemaphore)(d, &sem_ci, null(), &mut done), "semaphore")?;
            self.images.push(SwapImage { image: img, initialized: false, view, framebuffer: fb, render_done: done });
        }
        
        self.pending_scroll = None;
        if std::env::var_os("SIGHA_VK_FRONTCOPY").is_some() && self.front == 0 {
            let fici = ImageCreateInfo {
                sType: 14, pNext: null(), flags: 0, imageType: 1, format: self.format,
                extent: [extent.width, extent.height, 1], mipLevels: 1, arrayLayers: 1, samples: 1,
                tiling: 0, usage: 6 | 7, sharingMode: 0, queueFamilyIndexCount: 0,
                pQueueFamilyIndices: null(), initialLayout: 0,
            };
            let mut front: Handle = 0;
            check((f.vkCreateImage)(d, &fici, null(), &mut front), "front image")?;
            let mut req = MemoryRequirements::default();
            (f.vkGetImageMemoryRequirements)(d, front, &mut req);
            let alloc = self.alloc.alloc(f, d, crate::vk::mem::Kind::DeviceLocal, true, req)?;
            check((f.vkBindImageMemory)(d, front, alloc.memory, alloc.offset), "front bind")?;
            self.front = front;
            self.front_ready = false;
        }
        self.dirty = false;
        Ok(())
    }}

    pub fn resize(&mut self, w: u32, h: u32) {
        self.want_size = (w, h);
        // A headless device has no swapchain to rebuild, so the extent is the
        // whole of a resize there.
        if self.surface == 0 {
            self.extent = Extent2D { width: w.max(1), height: h.max(1) };
            return;
        }
        self.dirty = true;
    }

    pub fn keeps_frame(&self) -> bool {
        self.front != 0 && self.front_ready
    }

    pub fn scroll_blit(&mut self, rect: (u32, u32, u32, u32), dy: i32) -> bool {
        if !self.keeps_frame() {
            return false;
        }
        let (x0, y0, x1, y1) = rect;
        let (w, h) = (self.extent.width, self.extent.height);
        if x0 >= x1 || y0 >= y1 || x1 > w || y1 > h {
            return false;
        }
        let d = dy.unsigned_abs();
        if d == 0 || d >= (y1 - y0) {
            return false;
        }
        self.pending_scroll = Some((rect, dy));
        true
    }

    pub fn extent(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    pub fn present_mode_name(&self) -> &'static str {
        present_mode_name(self.present_mode)
    }

}

impl Drop for Vk {
    fn drop(&mut self) {
        unsafe {
            (self.f.vkDeviceWaitIdle)(self.device);
            self.destroy_swapchain_objects();
            self.teardown_resources();
            let f = &self.f;
            let d = self.device;
            for fr in self.frames.drain(..) {
                (f.vkDestroyFence)(d, fr.fence, null());
                (f.vkDestroySemaphore)(d, fr.acquire_sem, null());
            }
            (f.vkDestroyCommandPool)(d, self.pool, null());
            (f.vkDestroyRenderPass)(d, self.render_pass, null());
            if self.render_pass_load != 0 {
                (f.vkDestroyRenderPass)(d, self.render_pass_load, null());
            }
            if self.swapchain != 0 {
                (f.vkDestroySwapchainKHR)(d, self.swapchain, null());
            }
            self.alloc.destroy(f, d);
            (f.vkDestroyDevice)(d, null());
            if self.surface != 0 {
                if self.surface != 0 {
                (f.vkDestroySurfaceKHR)(self.instance, self.surface, null());
            }
            if let Some((d, messenger)) = self.debug.take() {
                (d.vkDestroyDebugUtilsMessengerEXT)(self.instance, messenger, null());
            }
            }
            (f.vkDestroyInstance)(self.instance, null());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, graphics: bool, present: Option<bool>) -> AdapterReport {
        AdapterReport {
            adapter: AdapterInfo {
                name: name.to_string(),
                vendor_id: 0x10005,
                device_id: 0,
                device_type: "CPU (software)",
                api_version: "1.3.255".to_string(),
                driver_name: "llvmpipe".to_string(),
                driver_info: "Mesa 23.2.1".to_string(),
            },
            graphics,
            present,
        }
    }

    #[test]
    fn the_override_has_three_answers() {
        assert_eq!(choice_from(None), Ok(None));
        assert_eq!(choice_from(Some("   ")), Ok(None));
        assert_eq!(choice_from(Some(" Lavapipe ")), Ok(Some("lavapipe".to_string())));
        assert!(choice_from(Some("none")).is_err());
        assert!(choice_from(Some("NONE")).is_err());
    }

    #[test]
    fn a_refusal_with_no_adapter_says_so_in_words() {
        let m = no_adapter_message("nothing has a graphics queue", &[], None);
        assert!(m.contains("enumerated 0 device"), "{m}");
        assert!(m.contains("none"), "{m}");
    }

    #[test]
    fn a_refusal_names_every_adapter_it_saw_with_its_driver() {
        let rows = vec![
            adapter("llvmpipe (LLVM 15.0.7, 256 bits)", true, None),
            adapter("Intel(R) HD Graphics 530", false, None),
        ];
        let m = no_adapter_message("nothing has a graphics queue", &rows, None);
        assert!(m.contains("llvmpipe (LLVM 15.0.7, 256 bits)"), "{m}");
        assert!(m.contains("Intel(R) HD Graphics 530"), "{m}");
        assert!(m.contains("Mesa 23.2.1"), "{m}");
        assert!(m.contains("no graphics queue family"), "{m}");
    }

    #[test]
    fn a_pinned_adapter_that_is_not_there_is_named_in_the_refusal() {
        let rows = vec![adapter("llvmpipe", true, None)];
        let m = no_adapter_message("nothing matched", &rows, Some("radeon"));
        assert!(m.contains("SIGHA_VK_ADAPTER=radeon"), "{m}");
        assert!(m.contains("llvmpipe"), "{m}");
    }

    #[test]
    fn an_adapter_that_cannot_present_is_not_usable() {
        assert!(adapter("a", true, Some(true)).usable());
        assert!(!adapter("a", true, Some(false)).usable());
        assert!(!adapter("a", false, None).usable());
        assert!(adapter("a", true, None).usable());
    }
}
