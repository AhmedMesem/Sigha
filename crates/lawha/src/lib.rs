pub mod agent;
pub mod browser;
pub mod cad;

#[cfg(test)]
mod audit;
#[cfg(test)]
mod i18n_tests;
pub mod recents;
pub mod demo;
pub mod docx_view;
pub mod fileicon;
pub mod fileicon_data;
pub mod fs_tree;
pub mod icon;
pub mod input;
#[cfg(unix)]
pub mod pty;
pub mod work;
pub mod lang;

pub mod session;
pub mod settings;
pub mod strings;
pub mod term;
pub mod term_probe;
pub mod term_sel;
pub mod term_view;
pub mod text;
pub mod touch;

#[cfg(target_os = "linux")]
pub mod xcb;
pub mod win;
pub mod win_msg;
pub mod wake;
#[cfg(windows)]
pub mod win32;
#[cfg(windows)]
pub mod win_clip;
#[cfg(target_os = "macos")]
pub mod mac_abi;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "linux")]
pub mod xkb;
pub mod theme;
pub mod tree;
pub mod uiicon;
#[cfg(target_os = "linux")]
pub mod wl_ffi;
#[cfg(target_os = "linux")]
pub mod wl_shm;
#[cfg(target_os = "linux")]
pub mod wl_win;
pub mod window;
#[cfg(target_os = "linux")]
pub mod wl_clip;
#[cfg(target_os = "linux")]
pub mod x11;

pub use window::{run, DemoOpts};

// The drawing side of the interface: the two renderers that consume the
// command stream, the mesh preview's paint list, and the exporters that turn
// a drawing back into a file.
pub mod gfx_backend;
pub mod gfx_cpu;
pub mod gfx_vk;
pub mod draw_expand;
pub mod draw_export;

#[cfg(test)]
mod draw_tests;
#[cfg(all(test, target_os = "linux"))]
mod clip_tests;
#[cfg(test)]
mod term_sel_tests;
#[cfg(test)]
mod route_tests;
#[cfg(test)]
mod warning_fields_tests;
