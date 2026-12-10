//! What a Windows message means, as a function of the message alone.
//!
//! This translation used to live inside `wnd_proc`, welded to the window: it
//! read the handle, painted, set the cursor and moved the window, so the only
//! way to exercise any of it was to have a real Win32 window, which this suite
//! never has. The messages that need nothing but their own numbers are here, in
//! a module with no `extern` block, no `#[link]` and no `cfg`, so the ordinary
//! `cargo test` on Linux runs them. The four that cannot run without a window -
//! paint, cursor, dropped files and DPI - stay in `wnd_proc`, and [`translate`]
//! answers `None` for them, so the split is visible from both sides.
//!
//! This is a move, not a change. Every arm body below is the text that was in
//! `wnd_proc`, and the only edit inside one is `return 0` becoming
//! `return Some(0)`.

use std::cell::RefCell;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::input::{self, CursorKind, Event as InputEvent, MouseButton};

// The message numbers live here rather than in `win32.rs` because the table
// that reads them is here. They are `pub` so the Windows module can name the
// four it still answers itself, and so a build without Windows does not report
// the ones only a test names as dead.

pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_DROPFILES: u32 = 0x0233;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;

/// A point, as the messages and the cursor calls carry it.
///
/// It moved here because the wheel arm names it, and it is still used by the
/// `GetCursorPos`, `ScreenToClient` and `DragQueryPoint` declarations in
/// `win32.rs`, which imports it back.
#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// The point and private word a wheel message can be asked for, which the arm
/// below asks for and then does nothing with.
///
/// Both fields go unread, exactly as they did in `win32.rs`, and the arm is
/// kept line for line rather than tidied here: a move that also deletes is a
/// move nobody can review.
#[repr(C)]
#[allow(dead_code)]
struct MsgPoint {
    pt: Point,
    lprivate: u32,
}

/// What a window keeps between one message and the next.
///
/// It was `Shared` in `win32.rs`. Nothing in it is a Windows type: the event
/// queue the pump drains, the size the window last reported, the redraw flag,
/// the closed flag, the high half of a UTF-16 pair waiting for its low half,
/// the last pointer position, and the cursor the window should be showing.
pub struct WinState {
    pub events: Vec<InputEvent>,
    pub size: (u32, u32),

    pub redraw: Arc<AtomicBool>,
    pub closed: bool,

    pub high_surrogate: Option<u16>,
    pub pos: (f32, f32),

    pub cursor: CursorKind,
}

/// Turn one message into the events it means, or answer `None` for a message
/// that needs the window itself.
///
/// `Some(result)` is what the window procedure returns for that message.
///
/// The parameter is the cell rather than `&mut WinState` on purpose: the arms
/// below open their own `borrow_mut` exactly as they did inside `wnd_proc`,
/// which is what makes this patch a move. `&mut WinState` is the cleaner
/// signature and would rewrite six arms to get there, so it belongs in a patch
/// that is already changing those arms.
pub fn translate(
    shared: &RefCell<WinState>,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    match msg {
        WM_CLOSE => {
            shared.borrow_mut().closed = true;
            return Some(0);
        }
        WM_DESTROY => {
            shared.borrow_mut().closed = true;
            return Some(0);
        }
        WM_SIZE => {
            let w = (lparam & 0xffff) as u32;
            let h = ((lparam >> 16) & 0xffff) as u32;
            let mut s = shared.borrow_mut();
            if w > 0 && h > 0 {
                s.size = (w, h);
                s.events.push(InputEvent::Resize { w: w as f32, h: h as f32 });
            }
            return Some(0);
        }
        WM_KEYDOWN | WM_KEYUP => {
            let code = ((lparam >> 16) & 0xff) as u16;
            // Bit 24 is the E0 prefix. The navigation cluster and the numeric
            // keypad share every scan code between them and only this bit tells
            // them apart, so it goes into the lookup rather than being dropped
            // with the top of lParam.
            let extended = ((lparam >> 24) & 1) == 1;
            let pressed = msg == WM_KEYDOWN;
            let mut s = shared.borrow_mut();
            match input::named_key_windows(code, extended) {
                Some(named) => s.events.push(InputEvent::Key { key: named, pressed }),
                None => s.events.push(InputEvent::KeyCode { code, pressed }),
            }
            return Some(0);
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
            if let Some(c) = c && !c.is_control() {
                s.events.push(InputEvent::Text(c));
            }
            return Some(0);
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xffff) as i16 as f32;
            let y = ((lparam >> 16) & 0xffff) as i16 as f32;
            let mut s = shared.borrow_mut();
            s.pos = (x, y);
            s.events.push(InputEvent::PointerMove { x, y });
            return Some(0);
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
            return Some(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xffff) as i16 as f32 / 120.0;
            let p = MsgPoint { pt: Point { x: 0, y: 0 }, lprivate: 0 };
            let _ = p;
            let mut s = shared.borrow_mut();
            s.events.push(InputEvent::Scroll { dx: 0.0, dy: -delta });
            return Some(0);
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wui::input::{Event, Key};

    fn state() -> RefCell<WinState> {
        RefCell::new(WinState {
            events: Vec::new(),
            size: (800, 600),
            redraw: Arc::new(AtomicBool::new(true)),
            closed: false,
            high_surrogate: None,
            pos: (0.0, 0.0),
            cursor: CursorKind::Arrow,
        })
    }

    /// A size or a mouse message carries its two halves in lParam, the first
    /// one in the low half.
    fn packed(x: i32, y: i32) -> isize {
        ((y as isize) << 16) | (x as isize & 0xffff)
    }

    #[test]
    fn a_size_message_carries_the_width_and_the_height() {
        let s = state();
        assert_eq!(translate(&s, WM_SIZE, 0, packed(900, 600)), Some(0));
        assert_eq!(s.borrow().size, (900, 600));
        assert_eq!(s.borrow().events, vec![Event::Resize { w: 900.0, h: 600.0 }]);
    }

    #[test]
    fn a_size_message_with_a_zero_side_is_dropped() {
        let s = state();
        assert_eq!(translate(&s, WM_SIZE, 0, packed(900, 0)), Some(0));
        assert_eq!(s.borrow().size, (800, 600), "the window keeps the size it had");
        assert!(s.borrow().events.is_empty(), "nothing is delivered for a zero side");
    }

    #[test]
    fn a_click_carries_its_point_and_its_button() {
        let s = state();
        assert_eq!(translate(&s, WM_LBUTTONDOWN, 0, packed(100, 200)), Some(0));
        assert_eq!(translate(&s, WM_RBUTTONUP, 0, packed(101, 201)), Some(0));
        assert_eq!(
            s.borrow().events,
            vec![
                Event::PointerDown { x: 100.0, y: 200.0, button: MouseButton::Left },
                Event::PointerUp { x: 101.0, y: 201.0, button: MouseButton::Right },
            ]
        );
        assert_eq!(s.borrow().pos, (101.0, 201.0), "the last point is kept for the next message");
    }

    #[test]
    fn a_wheel_notch_is_one_step_and_a_notch_away_is_negative() {
        let s = state();
        // The delta is the high half of wparam, 120 to a notch, and this stream
        // counts a notch towards the user as positive.
        assert_eq!(translate(&s, WM_MOUSEWHEEL, 120usize << 16, 0), Some(0));
        assert_eq!(translate(&s, WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16, 0), Some(0));
        assert_eq!(
            s.borrow().events,
            vec![Event::Scroll { dx: 0.0, dy: -1.0 }, Event::Scroll { dx: 0.0, dy: 1.0 }]
        );
    }

    #[test]
    fn a_character_beyond_the_basic_plane_arrives_whole() {
        let s = state();
        // A UTF-16 pair arrives as two messages, and half a character is not
        // delivered: the high half waits for the low one.
        assert_eq!(translate(&s, WM_CHAR, 0xD83D, 0), Some(0));
        assert!(s.borrow().events.is_empty(), "half a character is not delivered");
        assert_eq!(s.borrow().high_surrogate, Some(0xD83D));
        assert_eq!(translate(&s, WM_CHAR, 0xDE00, 0), Some(0));
        assert_eq!(s.borrow().events, vec![Event::Text('\u{1F600}')]);
        assert_eq!(s.borrow().high_surrogate, None);
    }

    #[test]
    fn a_control_character_is_not_typed_text() {
        let s = state();
        assert_eq!(translate(&s, WM_CHAR, 0x000D, 0), Some(0));
        assert!(s.borrow().events.is_empty(), "a carriage return types nothing");
    }

    #[test]
    fn a_key_the_named_table_knows_arrives_named() {
        let s = state();
        // Bits 16 to 24 of lParam are the scan code, and the table it is looked
        // up in is the shared `named_key`. Which scan code Windows sends for
        // which key is not this test's question.
        assert_eq!(translate(&s, WM_KEYDOWN, 0, 14 << 16), Some(0));
        assert_eq!(translate(&s, WM_KEYUP, 0, 14 << 16), Some(0));
        assert_eq!(
            s.borrow().events,
            vec![
                Event::Key { key: Key::Backspace, pressed: true },
                Event::Key { key: Key::Backspace, pressed: false },
            ]
        );
    }

    #[test]
    fn the_arrow_keys_arrive_named_on_windows() {
        let s = state();
        // The up arrow as Windows sends it: scan code 0x48 with the E0 prefix,
        // which is lParam bit 24. Before this it arrived as
        // `KeyCode { code: 72 }`, because the table it was looked up in is the
        // evdev one, where 0x48 names nothing and Up is 103.
        let up = (0x48 << 16) | (1 << 24);
        assert_eq!(translate(&s, WM_KEYDOWN, 0, up), Some(0));
        assert_eq!(translate(&s, WM_KEYUP, 0, up), Some(0));
        assert_eq!(
            s.borrow().events,
            vec![
                Event::Key { key: Key::Up, pressed: true },
                Event::Key { key: Key::Up, pressed: false },
            ]
        );
    }

    #[test]
    fn the_keypads_scan_codes_are_not_the_navigation_keys() {
        let s = state();
        // The same code without the prefix is the numeric keypad's, where the
        // character comes through WM_CHAR: it must not move the caret.
        assert_eq!(translate(&s, WM_KEYDOWN, 0, 0x48 << 16), Some(0));
        assert_eq!(
            s.borrow().events,
            vec![Event::KeyCode { code: 0x48, pressed: true }]
        );
    }

    #[test]
    fn a_close_message_closes_the_window() {
        let s = state();
        assert_eq!(translate(&s, WM_CLOSE, 0, 0), Some(0));
        assert!(s.borrow().closed);
    }

    #[test]
    fn a_message_that_needs_a_window_is_left_to_the_default_proc() {
        let s = state();
        for msg in [WM_PAINT, WM_SETCURSOR, WM_DROPFILES, WM_DPICHANGED] {
            assert_eq!(translate(&s, msg, 0, 0), None, "{msg:#06x} is not ours to translate");
            assert!(s.borrow().events.is_empty(), "{msg:#06x} delivered an event");
        }
    }
}
