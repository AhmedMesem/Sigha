// The mouse modes a program asks for, and the bytes it expects back.
//
// Nothing here reads a device or draws: the widget turns a pointer event into a
// MouseAction and a cell, and this module turns that into the bytes the program
// asked for. Keeping the encoding pure is what makes three modes testable
// without a window.

/// What the program in the terminal asked for with DECSET 1000, 1002 or 1003.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MouseMode {
    /// Nobody asked: the terminal keeps the pointer to itself, which is what a
    /// shell wants and what leaves the pointer free for selecting text later.
    #[default]
    Off,
    /// 1000: presses and releases, no motion.
    Normal,
    /// 1002: presses and releases, and motion while a button is held.
    ButtonEvent,
    /// 1003: every motion, whether a button is held or not.
    AnyEvent,
}

/// One thing the pointer did, in the terms the protocol uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseAction {
    Press,
    Release,
    Drag,
    WheelUp,
    WheelDown,
}

/// What the protocol calls a release when the encoding has no room for a button.
const BUTTON_RELEASE: u8 = 3;
/// Set on a motion event, so a program can tell a drag from a press.
const DRAG_BIT: u8 = 32;
const WHEEL_UP: u8 = 64;
const WHEEL_DOWN: u8 = 65;
/// The older encoding packs cells into one byte above this space.
const CLASSIC_LIMIT: u16 = 223;
const CLASSIC_OFFSET: u8 = 32;

/// The bytes for one pointer event, or `None` when the program asked for nothing
/// or asked for less than this event is.
///
/// `button` uses the protocol's numbering: 0 left, 1 middle, 2 right. `col` and
/// `row` are cells counted from one, because that is how the protocol counts
/// them, and counting from zero is a click that lands on the next cell.
pub fn encode_mouse(
    mode: MouseMode,
    sgr: bool,
    action: MouseAction,
    button: u8,
    col: u16,
    row: u16,
) -> Option<Vec<u8>> {
    if mode == MouseMode::Off {
        return None;
    }
    if action == MouseAction::Drag && mode == MouseMode::Normal {
        return None;
    }
    let (code, bit) = match action {
        MouseAction::Press => (button, 0),
        MouseAction::Release => (BUTTON_RELEASE, 0),
        MouseAction::Drag => (button, DRAG_BIT),
        MouseAction::WheelUp => (WHEEL_UP, 0),
        MouseAction::WheelDown => (WHEEL_DOWN, 0),
    };
    let code = code.saturating_add(bit);
    let (col, row) = (col.max(1), row.max(1));
    if sgr {
        // SGR carries the button on a release too, and writes the cell in
        // decimal, so a wide terminal is not a problem.
        let end = if action == MouseAction::Release { 'm' } else { 'M' };
        return Some(format!("\u{1b}[<{code};{col};{row}{end}").into_bytes());
    }
    // The older form packs each number into one byte above 32 and cannot name a
    // cell past 223, which is where a terminal clamps rather than wraps.
    let x = (col.min(CLASSIC_LIMIT) as u8) + CLASSIC_OFFSET;
    let y = (row.min(CLASSIC_LIMIT) as u8) + CLASSIC_OFFSET;
    Some(vec![0x1b, b'[', b'M', CLASSIC_OFFSET + code, x, y])
}

#[cfg(test)]
mod tests {
    use super::{encode_mouse, MouseAction, MouseMode};

    #[test]
    fn a_program_that_asked_for_nothing_gets_nothing() {
        assert_eq!(
            encode_mouse(MouseMode::Off, true, MouseAction::Press, 0, 5, 3),
            None
        );
        assert_eq!(
            encode_mouse(MouseMode::Off, false, MouseAction::WheelUp, 0, 5, 3),
            None
        );
    }

    #[test]
    fn sgr_writes_the_cell_in_decimal_and_carries_the_button_on_release() {
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::Press, 0, 5, 3).unwrap(),
            b"\x1b[<0;5;3M".to_vec()
        );
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::Release, 0, 5, 3).unwrap(),
            b"\x1b[<3;5;3m".to_vec()
        );
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::WheelUp, 0, 5, 3).unwrap(),
            b"\x1b[<64;5;3M".to_vec()
        );
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::WheelDown, 0, 1, 1).unwrap(),
            b"\x1b[<65;1;1M".to_vec()
        );
    }

    #[test]
    fn the_older_form_offsets_by_thirty_two_and_clamps_where_it_cannot_reach() {
        assert_eq!(
            encode_mouse(MouseMode::Normal, false, MouseAction::Press, 0, 5, 3).unwrap(),
            vec![0x1b, b'[', b'M', 32, 32 + 5, 32 + 3]
        );
        assert_eq!(
            encode_mouse(MouseMode::Normal, false, MouseAction::Press, 0, 400, 400).unwrap(),
            vec![0x1b, b'[', b'M', 32, 223 + 32, 223 + 32]
        );
    }

    #[test]
    fn a_drag_only_reaches_a_program_that_asked_for_motion() {
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::Drag, 0, 2, 2),
            None
        );
        assert_eq!(
            encode_mouse(MouseMode::ButtonEvent, true, MouseAction::Drag, 0, 2, 2).unwrap(),
            b"\x1b[<32;2;2M".to_vec()
        );
        assert_eq!(
            encode_mouse(MouseMode::AnyEvent, true, MouseAction::Drag, 0, 2, 2).unwrap(),
            b"\x1b[<32;2;2M".to_vec()
        );
    }

    #[test]
    fn a_cell_is_counted_from_one() {
        assert_eq!(
            encode_mouse(MouseMode::Normal, true, MouseAction::Press, 0, 0, 0).unwrap(),
            b"\x1b[<0;1;1M".to_vec(),
            "the first cell is 1, not 0"
        );
    }
}
