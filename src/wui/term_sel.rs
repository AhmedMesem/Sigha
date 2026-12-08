// What a selection is, and what text it produces.
//
// The grid is logical: it holds the characters in the order the program wrote
// them, and the paint is the only place that reorders a right-to-left run for
// the screen. A selection therefore names logical cells, and the one conversion
// that has to happen, the screen column the pointer is over to the logical
// column holding the same character, happens once, where the pointer is read.
// Everything after that reads the grid the way the program wrote it, so a line
// drawn right to left copies in the order it was written rather than the order
// it is drawn. Built from screen columns instead, the text would be the right
// length in the wrong order and look correct while it was wrong.

use crate::vt::{Grid, WIDE_TAIL};

/// Two corners of a selection, in the grid's own coordinates: a kept row
/// counted from the oldest the terminal still has, and a logical column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel {
    pub anchor: (usize, usize),
    pub head: (usize, usize),
}

impl Sel {
    pub fn new(anchor: (usize, usize), head: (usize, usize)) -> Sel {
        Sel { anchor, head }
    }

    /// The two corners in reading order: the earlier row first, and on the row
    /// they share, the earlier column first. A selection dragged backwards is
    /// the same selection as one dragged forwards.
    pub fn corners(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Nothing is selected when both corners are the same cell: a click that
    /// did not move leaves no selection rather than a one-cell one.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Whether a cell is inside the selection. Rows in the middle take every
    /// column; the first and the last take the range the corners name.
    pub fn has(&self, row: usize, col: usize) -> bool {
        let ((r0, c0), (r1, c1)) = self.corners();
        if row < r0 || row > r1 {
            return false;
        }
        if r0 == r1 {
            return col >= c0 && col <= c1;
        }
        if row == r0 {
            return col >= c0;
        }
        if row == r1 {
            return col <= c1;
        }
        true
    }

    /// The text the selection covers, in the order the program wrote it. A
    /// selected row loses the padding on its right, which is what a person
    /// selecting a line means by it; the line break between rows is kept.
    pub fn text(&self, grid: &Grid) -> String {
        let ((r0, c0), (r1, c1)) = self.corners();
        let mut out = String::new();
        let mut first = true;
        for row in r0..=r1 {
            let Some(cells) = grid.kept_line(row) else { continue };
            if cells.is_empty() {
                continue;
            }
            if !first {
                out.push('\n');
            }
            first = false;
            let from = if row == r0 { c0 } else { 0 };
            let last = cells.len() - 1;
            let to = if row == r1 { c1.min(last) } else { last };
            let mut line = String::new();
            for col in from..=to {
                let Some(cell) = cells.get(col) else { continue };
                // The second half of a wide character is a column the grid keeps
                // so the paint lines up; it is not a character of its own.
                if cell.ch == WIDE_TAIL {
                    continue;
                }
                line.push(cell.ch);
                if let Some(mark) = cell.mark {
                    line.push(mark);
                }
            }
            out.push_str(line.trim_end());
        }
        out
    }
}

/// The kept row a screen row names. The paint starts at the same place, so the
/// highlight and the text a copy produces agree on which row they mean without
/// either of them keeping a second copy of the layout.
pub fn kept_row(kept: usize, visible: usize, scroll: usize, screen_row: usize) -> usize {
    kept.saturating_sub(visible + scroll) + screen_row
}

/// The logical column a screen column names. The paint lays a right-to-left run
/// out right to left, so a screen column is not the column the grid holds. This
/// is the one place that conversion is made, for the pointer and for anything
/// else that starts from a place on the screen.
pub fn logical_col(text: &str, vis: usize) -> usize {
    crate::shape::logical_of(&crate::shape::visual_columns(text), vis)
}
