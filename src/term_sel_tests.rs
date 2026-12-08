//! What a selection hands out, checked where the window's source walk does not
//! look.
//!
//! These cases build a grid, and a grid is not a sentence. The walk in
//! `wui/audit.rs` treats every literal in the window's sources as text a person
//! could end up reading, which is the right rule for those files, so the
//! fixtures live here beside the other test modules instead of inside
//! `term_sel.rs`.

use crate::vt::Grid;
use crate::wui::term_sel::{kept_row, Sel};

fn grid(rows: usize, cols: usize, feed: &[u8]) -> Grid {
    let mut g = Grid::new(rows, cols);
    g.feed(feed);
    g
}

/// The test the whole design is for. A drag goes left to right across a line the
/// paint drew right to left, so the span of screen columns it covers is not a
/// range of logical columns; the text that comes out is the word as it was
/// written, not the letters in the order they were drawn.
#[test]
fn a_drag_across_a_right_to_left_line_copies_it_as_written() {
    let g = grid(2, 12, "\u{633}\u{644}\u{627}\u{645}".as_bytes());
    let cells = g.line(0).expect("a row");
    let written: String = cells.iter().take(4).map(|c| c.ch).collect();
    assert_eq!(written.chars().count(), 4);

    // The four leftmost columns on the screen, dragged left to right.
    let sel = Sel::new((0, 0), (0, 3));
    let copied = sel.text(&g);

    // The control: the same four cells in the order they are drawn. If the two
    // agree, this line is not reordered on screen and the test proves nothing
    // about which order the selection used.
    let drawn: String = cells.iter().take(4).map(|c| c.ch).collect::<String>();
    let drawn: String = drawn.chars().rev().collect();
    assert_ne!(copied, drawn, "the drawn order must differ, or nothing is measured");
    assert_eq!(copied, written, "a copy is the order the program wrote");
}

/// A drag that starts inside a right-to-left run and ends past its end covers
/// the run and the cells after it. Taking the two ends as a range of logical
/// columns keeps the wrong side of the word: this is the case that a range
/// between the corners gets wrong.
#[test]
fn a_drag_that_crosses_the_end_of_a_right_to_left_run_keeps_the_whole_run() {
    let mut g = Grid::new(2, 12);
    g.feed("\u{633}\u{644}\u{627}\u{645}".as_bytes());
    let word: String = g.line(0).expect("a row").iter().take(4).map(|c| c.ch).collect();

    // Screen columns 0 to 6: the four columns of the word and three after it.
    let sel = Sel::new((0, 0), (0, 6));
    assert_eq!(sel.text(&g), word);
}

#[test]
fn a_selection_over_several_rows_keeps_the_line_breaks_and_drops_the_padding() {
    let g = grid(3, 10, b"ab\r\ncd\r\n");
    let sel = Sel::new((0, 0), (1, 9));
    assert_eq!(sel.text(&g), "ab\ncd");
}

#[test]
fn a_selection_dragged_backwards_is_the_same_selection() {
    let g = grid(3, 10, b"abc\r\ndef\r\n");
    let forward = Sel::new((0, 1), (1, 1));
    let backward = Sel::new((1, 1), (0, 1));
    assert_eq!(forward.corners(), backward.corners());
    assert_eq!(forward.text(&g), backward.text(&g));
    assert_eq!(forward.text(&g), "bc\nde");
}

#[test]
fn a_row_inside_the_selection_takes_every_column() {
    let sel = Sel::new((1, 5), (3, 2));
    assert!(sel.has(2, 0) && sel.has(2, 40));
    assert!(!sel.has(1, 4) && sel.has(1, 5));
    assert!(!sel.has(3, 3) && sel.has(3, 2));
    assert!(!sel.has(0, 6) && !sel.has(4, 0));
}

#[test]
fn a_click_that_did_not_move_selects_nothing() {
    assert!(Sel::new((4, 7), (4, 7)).is_empty());
}

#[test]
fn a_screen_row_names_the_kept_row_the_paint_started_from() {
    // Twelve rows kept, six on screen, no scroll: the screen shows the last six,
    // so its first row is kept row six.
    assert_eq!(kept_row(12, 6, 0, 0), 6);
    assert_eq!(kept_row(12, 6, 0, 5), 11);
}
