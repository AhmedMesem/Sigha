#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Other(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CursorKind {
    #[default]
    Arrow,
    IBeam,
    ResizeNS,
    ResizeEW,
    Hand,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    
    Other,
}

/// How a named key's Windows scan code arrives: on its own, with the E0
/// prefix, or both ways.
///
/// Windows sends the navigation cluster with the prefix and the numeric keypad
/// without it, and the two share every scan code between them. `Either` is the
/// pair where both forms are the same key: Enter on the main block and Enter on
/// the keypad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinPrefix {
    Bare,
    E0,
    Either,
}

/// One row per named key: the code each of the two spaces we receive uses for
/// it. The evdev column is what X11 sends and what the mac backend maps into;
/// the Windows column is the PC scan set 1 make code and the prefix it comes
/// with.
///
/// One table rather than two, because a key named in one space and forgotten in
/// the other is the defect this replaced: the Windows path read the evdev
/// table, whose navigation codes are 102 to 111, while Windows sends 0x47 to
/// 0x53, so every arrow, Home, End, Delete and page key arrived as a bare
/// `KeyCode` and the document view's arrow handling never ran on Windows.
///
/// Scan codes from Microsoft's USB HID to PS/2 Scan Code Translation Table
/// (download.microsoft.com, revised 4/2/2004), PS/2 Set 1 Make column: Escape
/// 01, Backspace 0E, Tab 0F, Enter 1C, Insert E0 52, Home E0 47, Page Up E0 49,
/// Delete E0 53, End E0 4F, Page Down E0 51, Right Arrow E0 4D, Left Arrow E0
/// 4B, Down Arrow E0 50, Up Arrow E0 48. The keypad's share of that is in the
/// same table: Keypad 7 Home 47, Keypad 0 Insert 52, Keypad . Delete 53, which
/// is where the codes without a prefix come from.
///
/// The prefix is lParam bit 24, which WM_KEYDOWN documents as set for "the INS,
/// DEL, HOME, END, PAGE UP, PAGE DOWN, and arrow keys in the clusters to the
/// left of the numeric keypad". The same page warns that the scan code "depends
/// on the OEM", which is why the keypad forms are left unnamed here rather than
/// guessed at: a keypad key that is not a navigation key falls through to
/// `KeyCode` and its character comes through WM_CHAR.
/// One row of the table: the key, the code this space uses for it, and the
/// Windows scan code and prefix that name it when Windows names it. A type
/// alias rather than the tuple written out, so the table's type is readable and
/// clippy does not count it as a complexity site of its own.
pub(crate) type NamedKey = (Key, u16, Option<(u16, WinPrefix)>);

pub(crate) const NAMED: [NamedKey; 13] = [
    (Key::Escape, 1, Some((0x01, WinPrefix::Bare))),
    (Key::Backspace, 14, Some((0x0e, WinPrefix::Bare))),
    (Key::Tab, 15, Some((0x0f, WinPrefix::Bare))),
    (Key::Enter, 28, Some((0x1c, WinPrefix::Either))),
    (Key::Up, 103, Some((0x48, WinPrefix::E0))),
    (Key::Left, 105, Some((0x4b, WinPrefix::E0))),
    (Key::Right, 106, Some((0x4d, WinPrefix::E0))),
    (Key::Down, 108, Some((0x50, WinPrefix::E0))),
    (Key::Home, 102, Some((0x47, WinPrefix::E0))),
    (Key::End, 107, Some((0x4f, WinPrefix::E0))),
    (Key::Delete, 111, Some((0x53, WinPrefix::E0))),
    (Key::PageUp, 104, Some((0x49, WinPrefix::E0))),
    (Key::PageDown, 109, Some((0x51, WinPrefix::E0))),
];

/// The key an evdev code names: the space X11 sends and the mac backend maps
/// into.
pub fn named_key(code: u16) -> Option<Key> {
    NAMED.iter().find(|row| row.1 == code).map(|row| row.0)
}

/// The key a Windows scan code names. `extended` is lParam bit 24, the E0
/// prefix.
pub fn named_key_windows(code: u16, extended: bool) -> Option<Key> {
    NAMED
        .iter()
        .find(|row| match row.2 {
            Some((scan, form)) => {
                scan == code
                    && match form {
                        WinPrefix::Bare => !extended,
                        WinPrefix::E0 => extended,
                        WinPrefix::Either => true,
                    }
            }
            None => false,
        })
        .map(|row| row.0)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    PointerMove { x: f32, y: f32 },
    PointerDown { x: f32, y: f32, button: MouseButton },
    PointerUp { x: f32, y: f32, button: MouseButton },
    Scroll { dx: f32, dy: f32 },
    Key { key: Key, pressed: bool },
    
    /// A key that has no name in [`named_key`], carried by its physical code.
    ///
    /// The stream carries each keystroke once: a named key arrives only as
    /// [`Event::Key`], a printable key arrives as `KeyCode` plus
    /// [`Event::Text`], and `KeyCode` never carries a key that `Key` already
    /// carried. A handler that matches both variants therefore acts once per
    /// keystroke, without having to deduplicate.
    KeyCode { code: u16, pressed: bool },
    
    Text(char),
    
    PasteRequested,
    
    FileDrop { path: std::path::PathBuf, x: f32, y: f32 },
    
    FileHover { path: Option<std::path::PathBuf>, x: f32, y: f32 },
    
    Modifiers { ctrl: bool, shift: bool, alt: bool, logo: bool },
    
    Resize { w: f32, h: f32 },
    
    Expose,
    
    Scale(f32),
    Close,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table is the whole mapping, so it is what the test walks: every row
    /// has to answer to both spaces, and a row whose key is the navigation
    /// cluster has to refuse the keypad's reading of its own code.
    #[test]
    fn each_named_key_answers_to_both_spaces() {
        for &(key, evdev, windows) in NAMED.iter() {
            assert_eq!(named_key(evdev), Some(key), "{key:?} from evdev {evdev}");
            let (scan, form) = windows.expect("every named key has a Windows code");
            match form {
                WinPrefix::Bare => {
                    assert_eq!(
                        named_key_windows(scan, false),
                        Some(key),
                        "{key:?} from scan {scan:#04x}"
                    );
                    assert_eq!(
                        named_key_windows(scan, true),
                        None,
                        "{key:?} has no E0 form, so the prefixed code is not it"
                    );
                }
                WinPrefix::E0 => {
                    assert_eq!(
                        named_key_windows(scan, true),
                        Some(key),
                        "{key:?} from E0 {scan:#04x}"
                    );
                    assert_eq!(
                        named_key_windows(scan, false),
                        None,
                        "{key:?} is the cluster; the same code without the prefix is the keypad's"
                    );
                }
                WinPrefix::Either => {
                    assert_eq!(
                        named_key_windows(scan, true),
                        Some(key),
                        "{key:?} from E0 {scan:#04x}"
                    );
                    assert_eq!(
                        named_key_windows(scan, false),
                        Some(key),
                        "{key:?} from scan {scan:#04x}"
                    );
                }
            }
        }
    }
}
