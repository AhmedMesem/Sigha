#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::Arc;

#[cfg(target_os = "linux")]
use super::input;
use super::input::Event as InputEvent;
#[cfg(target_os = "linux")]
use super::input::MouseButton;
#[cfg(target_os = "linux")]
use super::x11::{self, Event as X11Event, X11};
#[cfg(target_os = "linux")]
use super::wl_win::Window as WlWin;
#[cfg(target_os = "linux")]
use super::xcb::Xcb;
#[cfg(target_os = "linux")]
use super::xkb::Keymap;

pub struct Pump {
    pub events: Vec<InputEvent>,
    
    pub destroyed: bool,
}

impl Pump {
    #[cfg(target_os = "linux")]
    fn empty() -> Pump {
        Pump { events: Vec::new(), destroyed: false }
    }
}

pub enum Win {
    #[cfg(target_os = "linux")]
    X11(X11Win),
    #[cfg(target_os = "linux")]
    Wayland(WlWin),
    #[cfg(windows)]
    Win32(super::win32::Win32Win),
    #[cfg(target_os = "macos")]
    Mac(super::mac::MacWin),
}

impl Win {
    
    pub fn request_redraw(&self) {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.request_redraw(),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.request_redraw(),
            #[cfg(windows)]
            Win::Win32(w) => w.request_redraw(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => w.request_redraw(),
        }
    }

    pub fn output_px(&self) -> Option<(u32, u32)> {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.output_px(),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.output_px(),
            #[cfg(windows)]
            Win::Win32(_) => { sigha_guardmax::law!(catchall); None },
            #[cfg(target_os = "macos")]
            Win::Mac(_) => { sigha_guardmax::law!(catchall); None },
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub fn set_maximized(&self, on: bool) {
        match self {
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.set_maximized(on),
            #[cfg(target_os = "linux")]
            Win::X11(_) => {}
            #[cfg(windows)]
            Win::Win32(_) => {}
            #[cfg(target_os = "macos")]
            Win::Mac(_) => {}
        }
    }

    pub fn set_minimized(&self) {
        match self {
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.set_minimized(),
            _ => {}
        }
    }

    pub fn is_maximized(&self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.is_maximized(),
            #[cfg(target_os = "linux")]
            Win::X11(_) => false,
            #[cfg(windows)]
            Win::Win32(_) => false,
            #[cfg(target_os = "macos")]
            Win::Mac(_) => false,
        }
    }

    pub fn scale_int(&self) -> u32 {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.scale_int(),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.scale_int(),
            #[cfg(windows)]
            Win::Win32(_) => 1,
            #[cfg(target_os = "macos")]
            Win::Mac(_) => 1,
        }
    }

    pub fn take_redraw(&self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.take_redraw(),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.take_redraw(),
            #[cfg(windows)]
            Win::Win32(w) => w.take_redraw(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => w.take_redraw(),
        }
    }

    /// Hand the window the text the clipboard should serve. The request for
    /// that text arrives on the connection whose socket this window's events
    /// come down, so the window that owns the selection has to be a window of
    /// that same connection. A connection of its own would take the selection
    /// and never hear a request for it.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub fn own_text(&mut self, text: &str) -> Option<u32> {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.own_text(text),
            #[cfg(target_os = "linux")]
            Win::Wayland(_) => { sigha_guardmax::law!(catchall); None },
            #[cfg(windows)]
            Win::Win32(_) => { sigha_guardmax::law!(catchall); None },
            #[cfg(target_os = "macos")]
            Win::Mac(_) => { sigha_guardmax::law!(catchall); None },
        }
    }

    pub fn is_visible(&self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(_) => true,
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => !w.is_closed(),
            #[cfg(windows)]
            Win::Win32(w) => !w.is_closed(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => !w.is_closed(),
        }
    }

    pub fn inner_size(&self) -> (u32, u32) {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.size,
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.size(),
            #[cfg(windows)]
            Win::Win32(w) => w.size(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => w.size(),
        }
    }

    pub fn scale(&self) -> Option<f64> {
        match self {
            
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.scale(),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.scale(),
            #[cfg(windows)]
            Win::Win32(w) => w.scale(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => w.scale(),
        }
    }

    pub fn request_inner_size(&mut self, w: u32, h: u32) {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(win) => win.resize(w, h),
            
            #[cfg(target_os = "linux")]
            Win::Wayland(_) => {
                let _ = (w, h);
            }
            #[cfg(windows)]
            Win::Win32(win) => win.resize(w, h),
            #[cfg(target_os = "macos")]
            Win::Mac(win) => win.resize(w, h),
        }
    }

    pub fn raw_handles(
        &self,
    ) -> Option<(fileconv::raw_handle::RawDisplayHandle, fileconv::raw_handle::RawWindowHandle)> {
        #[cfg(target_os = "linux")]
        use fileconv::raw_handle::{RawDisplayHandle, RawWindowHandle};
        #[cfg(target_os = "linux")]
        use fileconv::raw_handle::{XcbDisplayHandle, XcbWindowHandle};
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => {
                let display = RawDisplayHandle::Xcb(XcbDisplayHandle::new(
                    std::ptr::NonNull::new(w.xcb.ptr()),
                    0,
                ));
                let window = RawWindowHandle::Xcb(XcbWindowHandle::new(
                    std::num::NonZeroU32::new(w.id)?,
                ));
                Some((display, window))
            }
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => w.raw_handles(),
            #[cfg(windows)]
            Win::Win32(w) => w.raw_handles(),
            #[cfg(target_os = "macos")]
            Win::Mac(w) => w.raw_handles(),
        }
    }

    pub fn backend_name(&self) -> &'static str {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(_) => "x11",
            #[cfg(target_os = "linux")]
            Win::Wayland(_) => "wayland",
            #[cfg(windows)]
            Win::Win32(_) => "win32",
            #[cfg(target_os = "macos")]
            Win::Mac(_) => "macos",
        }
    }

    pub fn pump(&mut self) -> Pump {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => w.pump(),
            #[cfg(windows)]
            Win::Win32(w) => {
                let p = w.pump();
                Pump { events: p.events, destroyed: p.destroyed }
            }
            #[cfg(target_os = "macos")]
            Win::Mac(w) => {
                let p = w.pump();
                Pump { events: p.events, destroyed: p.destroyed }
            }
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => match w.pump() {
                Ok(events) => Pump { events, destroyed: w.is_closed() },
                Err(e) => {
                    
                    eprintln!("wui: wayland: {e}");
                    Pump { events: Vec::new(), destroyed: true }
                }
            },
        }
    }

    pub fn polls(&self) -> bool {
        match self {
            #[cfg(target_os = "macos")]
            Win::Mac(_) => true,
            #[allow(unreachable_patterns)]
            _ => false,
        }
    }

    pub fn fd(&self) -> Option<super::wake::Fd> {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => Some(w.x.fd()),
            #[cfg(target_os = "linux")]
            Win::Wayland(w) => Some(w.fd()),
            
            #[cfg(windows)]
            Win::Win32(_) => { sigha_guardmax::law!(catchall); None },
            
            #[cfg(target_os = "macos")]
            Win::Mac(_) => { sigha_guardmax::law!(catchall); None },
        }
    }

    #[cfg(target_os = "linux")]
    pub fn surface(&self) -> Option<(&Xcb, u32)> {
        match self {
            #[cfg(target_os = "linux")]
            Win::X11(w) => Some(w.surface()),
            
            #[cfg(target_os = "linux")]
            Win::Wayland(_) => { sigha_guardmax::law!(catchall); None },
            #[cfg(windows)]
            Win::Win32(_) => { sigha_guardmax::law!(catchall); None },
        }
    }
}

#[cfg(target_os = "linux")]
pub struct X11Win {
    x: X11,
    id: u32,
    
    xcb: Xcb,
    size: (u32, u32),
    
    scale: Option<f32>,
    redraw: Arc<AtomicBool>,
    
    last_state: u16,
    
    #[cfg(target_os = "linux")]
    keymap: Option<Keymap>,
    
    touch: super::touch::Touch,
}

#[cfg(target_os = "linux")]
impl X11Win {
    
    /// Take the selection for a window on this connection and keep the text
    /// beside it. The answer to a request is written from the pump in
    /// `X11::pump`, which reads this same socket.
    pub fn own_text(&mut self, text: &str) -> Option<u32> {
        self.x.own_text(text).ok()
    }

    pub fn output_px(&self) -> Option<(u32, u32)> {
        self.x.screen_px()
    }

    pub fn scale_int(&self) -> u32 {
        self.scale.map(|s| s.round().max(1.0) as u32).unwrap_or(1)
    }

    pub fn open(title: &str, w: u32, h: u32, min: (u32, u32)) -> Result<X11Win, String> {
        
        let display = std::env::var("DISPLAY").ok();
        X11Win::open_on(display.as_deref(), title, w, h, min)
    }

    pub fn open_on(
        display: Option<&str>,
        title: &str,
        w: u32,
        h: u32,
        min: (u32, u32),
    ) -> Result<X11Win, String> {
        let mut x = X11::connect_display(display).map_err(|e| format!("x11: {e}"))?;
        let id = x
            .create_input_output_window(w as u16, h as u16)
            .map_err(|e| format!("x11 create window: {e}"))?;
        
        x.select_input(id, x11::WINDOW_EVENT_MASK)
            .map_err(|e| format!("x11 select input: {e}"))?;
        
        if let Err(e) = x.select_touch(id) {
            eprintln!("wui: no touch on this server: {e}");
        }
        x.set_window_properties(id, title, min)
            .map_err(|e| format!("x11 window properties: {e}"))?;
        
        let mark = super::icon::mark_rgba(64, super::icon::MARK_INK);
        x.set_window_icon(id, &mark, 64)
            .map_err(|e| format!("x11 window icon: {e}"))?;
        x.map_window(id).map_err(|e| format!("x11 map: {e}"))?;
        let xcb = Xcb::open(display).map_err(|e| format!("xcb: {e}"))?;
        #[cfg(target_os = "linux")]
        let keymap = match Keymap::from_environment() {
            Ok(k) => Some(k),
            Err(e) => {
                eprintln!("wui: no keymap, keys will type nothing: {e}");
                None
            }
        };
        
        let scale = x.scale().map(|s| s as f32);
        Ok(X11Win {
            x,
            id,
            xcb,
            size: (w, h),
            scale,
            redraw: Arc::new(AtomicBool::new(true)),
            last_state: 0,
            #[cfg(target_os = "linux")]
            keymap,
            touch: super::touch::Touch::new(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn scale(&self) -> Option<f64> {
        self.scale.map(|s| s as f64)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let _ = self.x.resize_window(self.id, w as u16, h as u16);
    }

    pub fn surface(&self) -> (&Xcb, u32) {
        (&self.xcb, self.id)
    }

    pub fn request_redraw(&self) {
        self.redraw.store(true, Ordering::Relaxed);
    }

    pub fn take_redraw(&self) -> bool {
        self.redraw.swap(false, Ordering::Relaxed)
    }

    pub fn redraw_flag(&self) -> Arc<AtomicBool> {
        self.redraw.clone()
    }

    pub fn pump(&mut self) -> Pump {
        let mut out = Pump::empty();
        for ev in self.x.pump() {
            match ev {
                
                X11Event::Expose => {
                    self.redraw.store(true, Ordering::Relaxed);
                    out.events.push(InputEvent::Expose);
                }
                X11Event::Configure { width, height } => {
                    self.size = (width as u32, height as u32);
                    self.redraw.store(true, Ordering::Relaxed);
                    out.events.push(InputEvent::Resize {
                        w: width as f32,
                        h: height as f32,
                    });
                }
                
                X11Event::Scale(s) => {
                    self.scale = Some(s);
                    self.redraw.store(true, Ordering::Relaxed);
                    out.events.push(InputEvent::Scale(s));
                }
                X11Event::Key { code, state, press } => {
                    self.modifiers(state, &mut out.events);
                    let evdev = evdev_code(code);
                    match input::named_key(evdev) {
                        Some(key) => out.events.push(InputEvent::Key { key, pressed: press }),
                        None => out.events.push(InputEvent::KeyCode { code: evdev, pressed: press }),
                    }
                    
                    if press
                        && let Some(c) = self.text(evdev, state) {
                            out.events.push(InputEvent::Text(c));
                        }
                }
                X11Event::Button { button, x, y, state, press } => {
                    self.modifiers(state, &mut out.events);
                    let (x, y) = (x as f32, y as f32);
                    match (button, press) {
                        
                        (4, true) => out.events.push(InputEvent::Scroll { dx: 0.0, dy: 1.0 }),
                        (5, true) => out.events.push(InputEvent::Scroll { dx: 0.0, dy: -1.0 }),
                        (6, true) => out.events.push(InputEvent::Scroll { dx: -1.0, dy: 0.0 }),
                        (7, true) => out.events.push(InputEvent::Scroll { dx: 1.0, dy: 0.0 }),
                        (4..=7, false) => {}
                        (b, pressed) => {
                            let button = mouse_button(b);
                            out.events.push(if pressed {
                                InputEvent::PointerDown { x, y, button }
                            } else {
                                InputEvent::PointerUp { x, y, button }
                            });
                        }
                    }
                }
                X11Event::Motion { x, y, .. } => out.events.push(InputEvent::PointerMove {
                    x: x as f32,
                    y: y as f32,
                }),
                
                X11Event::Enter { x, y } => out.events.push(InputEvent::PointerMove {
                    x: x as f32,
                    y: y as f32,
                }),
                
                X11Event::Touch { id, x, y, phase } => {
                    let (x, y) = (x as f32, y as f32);
                    let evs = match phase {
                        x11::TouchPhase::Begin => self.touch.down(id as i32, x, y),
                        x11::TouchPhase::Update => self.touch.motion(id as i32, x, y),
                        x11::TouchPhase::End => self.touch.up(id as i32),
                    };
                    out.events.extend(evs);
                }
                X11Event::Leave => {}
                X11Event::Focus(_) => {}
                X11Event::Close => out.events.push(InputEvent::Close),
                X11Event::Destroyed => out.destroyed = true,
            }
        }
        out
    }

    #[cfg(target_os = "linux")]
    fn text(&mut self, evdev: u16, state: u16) -> Option<char> {
        let km = self.keymap.as_mut()?;
        km.set_modifiers(
            state & MOD_CONTROL != 0,
            state & MOD_SHIFT != 0,
            state & MOD_ALT != 0,
            state & MOD_LOGO != 0,
            state & MOD_CAPS != 0,
            group_of(state),
        );
        km.text(evdev)
    }

    fn modifiers(&mut self, state: u16, out: &mut Vec<InputEvent>) {
        if state == self.last_state {
            return;
        }
        self.last_state = state;
        out.push(InputEvent::Modifiers {
            shift: state & MOD_SHIFT != 0,
            ctrl: state & MOD_CONTROL != 0,
            alt: state & MOD_ALT != 0,
            logo: state & MOD_LOGO != 0,
        });
    }
}

#[cfg(target_os = "linux")]
const MOD_SHIFT: u16 = 1 << 0;
#[cfg(target_os = "linux")]
const MOD_CONTROL: u16 = 1 << 2;
#[cfg(target_os = "linux")]
const MOD_CAPS: u16 = 1 << 1; 
#[cfg(target_os = "linux")]
const MOD_ALT: u16 = 1 << 3; 
#[cfg(target_os = "linux")]
const MOD_LOGO: u16 = 1 << 6; 

#[cfg(target_os = "linux")]
fn group_of(state: u16) -> u32 {
    ((state >> 13) & 0x3) as u32
}

#[cfg(target_os = "linux")]
fn evdev_code(keycode: u8) -> u16 {
    (keycode as u16).saturating_sub(8)
}

#[cfg(target_os = "linux")]
fn mouse_button(button: u8) -> MouseButton {
    match button {
        1 => MouseButton::Left,
        2 => MouseButton::Middle,
        3 => MouseButton::Right,
        other => MouseButton::Other(other as u16),
    }
}
