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

pub fn named_key(code: u16) -> Option<Key> {
    Some(match code {
        1 => Key::Escape,
        14 => Key::Backspace,
        15 => Key::Tab,
        28 => Key::Enter,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        102 => Key::Home,
        107 => Key::End,
        111 => Key::Delete,
        104 => Key::PageUp,
        109 => Key::PageDown,
        _ => return None,
    })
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
