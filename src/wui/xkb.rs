use std::ffi::{c_char, c_int, c_void, CStr, CString};

type ContextNew = unsafe extern "C" fn(u32) -> *mut c_void;
type ContextUnref = unsafe extern "C" fn(*mut c_void);
type KeymapNewFromNames = unsafe extern "C" fn(*mut c_void, *const RuleNames, u32) -> *mut c_void;
type KeymapNewFromString = unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32) -> *mut c_void;
type KeymapUnref = unsafe extern "C" fn(*mut c_void);
type KeymapModIndex = unsafe extern "C" fn(*mut c_void, *const c_char) -> u32;
type StateNew = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type StateUnref = unsafe extern "C" fn(*mut c_void);
type StateUpdateMask = unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32, u32, u32) -> u32;
type StateKeyGetUtf8 = unsafe extern "C" fn(*mut c_void, u32, *mut c_char, usize) -> c_int;

#[repr(C)]
struct RuleNames {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

const RTLD_NOW: c_int = 2;

const KEYMAP_FORMAT_TEXT: u32 = 1;

struct Lib {
    handle: *mut c_void,
    context_new: ContextNew,
    context_unref: ContextUnref,
    keymap_new_from_names: KeymapNewFromNames,
    keymap_new_from_string: KeymapNewFromString,
    keymap_unref: KeymapUnref,
    keymap_mod_index: KeymapModIndex,
    state_new: StateNew,
    state_unref: StateUnref,
    state_update_mask: StateUpdateMask,
    state_key_get_utf8: StateKeyGetUtf8,
}

unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

impl Lib {
    fn load() -> Result<Lib, String> {
        unsafe {
            let handle = dlopen(c"libxkbcommon.so.0".as_ptr(), RTLD_NOW);
            if handle.is_null() {
                return Err(format!("libxkbcommon.so.0: {}", last_error()));
            }
            let sym = |name: &CStr| dlsym(handle, name.as_ptr());
            let need = [
                c"xkb_context_new".as_ptr(),
                c"xkb_context_unref".as_ptr(),
                c"xkb_keymap_new_from_names".as_ptr(),
                c"xkb_keymap_new_from_string".as_ptr(),
                c"xkb_keymap_unref".as_ptr(),
                c"xkb_keymap_mod_get_index".as_ptr(),
                c"xkb_state_new".as_ptr(),
                c"xkb_state_unref".as_ptr(),
                c"xkb_state_update_mask".as_ptr(),
                c"xkb_state_key_get_utf8".as_ptr(),
            ];
            let mut ptrs = Vec::with_capacity(need.len());
            for n in need {
                let p = sym(CStr::from_ptr(n));
                if p.is_null() {
                    dlclose(handle);
                    return Err(format!(
                        "libxkbcommon.so.0 is missing {}",
                        CStr::from_ptr(n).to_string_lossy()
                    ));
                }
                ptrs.push(p);
            }
            Ok(Lib {
                handle,
                context_new: std::mem::transmute::<*mut c_void, ContextNew>(ptrs[0]),
                context_unref: std::mem::transmute::<*mut c_void, ContextUnref>(ptrs[1]),
                keymap_new_from_names: std::mem::transmute::<*mut c_void, KeymapNewFromNames>(ptrs[2]),
                keymap_new_from_string: std::mem::transmute::<*mut c_void, KeymapNewFromString>(ptrs[3]),
                keymap_unref: std::mem::transmute::<*mut c_void, KeymapUnref>(ptrs[4]),
                keymap_mod_index: std::mem::transmute::<*mut c_void, KeymapModIndex>(ptrs[5]),
                state_new: std::mem::transmute::<*mut c_void, StateNew>(ptrs[6]),
                state_unref: std::mem::transmute::<*mut c_void, StateUnref>(ptrs[7]),
                state_update_mask: std::mem::transmute::<*mut c_void, StateUpdateMask>(ptrs[8]),
                state_key_get_utf8: std::mem::transmute::<*mut c_void, StateKeyGetUtf8>(ptrs[9]),
            })
        }
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.handle);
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

pub struct Keymap {
    lib: &'static Lib,
    context: *mut c_void,
    map: *mut c_void,
    state: *mut c_void,
    
    shift: u32,
    lock: u32,
    control: u32,
    mod1: u32,
    mod4: u32,
    
    depressed: u32,
    locked: u32,
}

impl Keymap {
    
    pub fn from_environment() -> Result<Keymap, String> {
        let env = |k: &str| std::env::var(k).ok();
        Keymap::from_names(
            env("XKB_DEFAULT_RULES").as_deref(),
            env("XKB_DEFAULT_MODEL").as_deref(),
            env("XKB_DEFAULT_LAYOUT").as_deref(),
            env("XKB_DEFAULT_VARIANT").as_deref(),
            env("XKB_DEFAULT_OPTIONS").as_deref(),
        )
    }

    pub fn from_names(
        rules: Option<&str>,
        model: Option<&str>,
        layout: Option<&str>,
        variant: Option<&str>,
        options: Option<&str>,
    ) -> Result<Keymap, String> {
        let lib = lib()?;
        let owned: Vec<CString> = [rules, model, layout, variant, options]
            .iter()
            .map(|s| CString::new(s.unwrap_or("")).map_err(|_| "a name has a NUL".to_string()))
            .collect::<Result<_, _>>()?;
        let names = RuleNames {
            rules: owned[0].as_ptr(),
            model: owned[1].as_ptr(),
            layout: owned[2].as_ptr(),
            variant: owned[3].as_ptr(),
            options: owned[4].as_ptr(),
        };
        unsafe {
            let context = (lib.context_new)(0);
            if context.is_null() {
                return Err("xkb_context_new failed".to_string());
            }
            let map = (lib.keymap_new_from_names)(context, &names, 0);
            if map.is_null() {
                (lib.context_unref)(context);
                return Err(
                    "no keymap from the names given: is /usr/share/X11/xkb installed?".to_string(),
                );
            }
            Keymap::from_parts(lib, context, map)
        }
    }

    pub fn from_string(text: &str) -> Result<Keymap, String> {
        let lib = lib()?;
        let c = CString::new(text).map_err(|_| "the keymap text has a NUL".to_string())?;
        unsafe {
            let context = (lib.context_new)(0);
            if context.is_null() {
                return Err("xkb_context_new failed".to_string());
            }
            let map = (lib.keymap_new_from_string)(context, c.as_ptr(), KEYMAP_FORMAT_TEXT, 0);
            if map.is_null() {
                (lib.context_unref)(context);
                return Err("the keymap text did not compile".to_string());
            }
            Keymap::from_parts(lib, context, map)
        }
    }

    unsafe fn from_parts(
        lib: &'static Lib,
        context: *mut c_void,
        map: *mut c_void,
    ) -> Result<Keymap, String> { unsafe {
        let state = (lib.state_new)(map);
        if state.is_null() {
            (lib.keymap_unref)(map);
            (lib.context_unref)(context);
            return Err("xkb_state_new failed".to_string());
        }
        let index = |name: &CStr| (lib.keymap_mod_index)(map, name.as_ptr());
        Ok(Keymap {
            lib,
            context,
            map,
            state,
            shift: index(c"Shift"),
            lock: index(c"Lock"),
            control: index(c"Control"),
            mod1: index(c"Mod1"),
            mod4: index(c"Mod4"),
            depressed: 0,
            locked: 0,
        })
    }}

    pub fn set_modifiers(
        &mut self,
        ctrl: bool,
        shift: bool,
        alt: bool,
        logo: bool,
        caps: bool,
        group: u32,
    ) {
        let mut depressed = 0u32;
        if shift {
            depressed |= bit(self.shift);
        }
        if ctrl {
            depressed |= bit(self.control);
        }
        if alt {
            depressed |= bit(self.mod1);
        }
        if logo {
            depressed |= bit(self.mod4);
        }
        
        let locked = if caps { bit(self.lock) } else { 0 };
        self.set_state_mask(depressed, locked, group);
    }

    pub fn set_state_mask(&mut self, depressed: u32, locked: u32, group: u32) {
        self.depressed = depressed;
        self.locked = locked;
        unsafe {
            (self.lib.state_update_mask)(self.state, depressed, 0, locked, 0, 0, group);
        }
    }

    pub fn held(&self) -> (bool, bool, bool, bool) {
        let on = |i: u32| i != u32::MAX && self.depressed & (1 << i) != 0;
        (on(self.control), on(self.shift), on(self.mod1), on(self.mod4))
    }

    pub fn text(&self, evdev: u16) -> Option<char> {
        let mut buf = [0i8; 8];
        let n = unsafe {
            (self.lib.state_key_get_utf8)(
                self.state,
                evdev as u32 + 8,
                buf.as_mut_ptr() as *mut c_char,
                buf.len(),
            )
        };
        if n <= 0 {
            return None;
        }
        let bytes: Vec<u8> = buf[..n as usize].iter().map(|b| *b as u8).collect();
        let s = String::from_utf8(bytes).ok()?;
        let mut chars = s.chars();
        let c = chars.next()?;
        
        if chars.next().is_some() || c.is_control() {
            return None;
        }
        Some(c)
    }

    pub fn caps_on(&self) -> bool {
        self.lock != 0
    }
}

fn bit(index: u32) -> u32 {
    if index == u32::MAX {
        0
    } else {
        1 << index
    }
}

impl Drop for Keymap {
    fn drop(&mut self) {
        unsafe {
            (self.lib.state_unref)(self.state);
            (self.lib.keymap_unref)(self.map);
            (self.lib.context_unref)(self.context);
        }
    }
}

fn lib() -> Result<&'static Lib, String> {
    static ONCE: std::sync::OnceLock<Result<Lib, String>> = std::sync::OnceLock::new();
    match ONCE.get_or_init(Lib::load) {
        Ok(l) => Ok(l),
        Err(e) => Err(e.clone()),
    }
}
