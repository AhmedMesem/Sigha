// What a selection is, and what text it produces.
//
// A selection is what a person dragged over, so its corners are columns on the
// screen. The grid is logical: it holds the characters in the order the program
// wrote them, and the paint is the only place that reorders a right-to-left run.
// So the text a selection produces is worked out per row, through the same map
// the paint draws with, and the cells come out in the order the program wrote
// them rather than the order they are drawn.
//
// Storing the corners as logical columns instead looks simpler and is wrong for
// a span that crosses the end of a right-to-left run: the two ends of a drag can
// name columns 9 and 13 while the drag covered columns 9 down to 0 and 10 to 13,
// and a range between the two numbers keeps the wrong side of the word.

use fileconv::vt::{Grid, WIDE_TAIL};

/// Two corners of a selection: a kept row counted from the oldest the terminal
/// still has, and the column the pointer was over on the screen.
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

    /// Whether the cell drawn in a column is inside the selection. Rows in the
    /// middle take every column; the first and the last take the range the
    /// corners name. This is the screen's own geometry, so the paint asks it
    /// with the column it is about to draw.
    pub fn has(&self, row: usize, vis: usize) -> bool {
        let ((r0, c0), (r1, c1)) = self.corners();
        if row < r0 || row > r1 {
            return false;
        }
        if r0 == r1 {
            return vis >= c0 && vis <= c1;
        }
        if row == r0 {
            return vis >= c0;
        }
        if row == r1 {
            return vis <= c1;
        }
        true
    }

    /// The text the selection covers, in the order the program wrote it. A
    /// selected row loses the padding at the end of the line, which is what a
    /// person selecting a line means by it; the line break between rows is kept.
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
            let last = cells.len() - 1;
            let from = if row == r0 { c0 } else { 0 };
            let to = if row == r1 { c1.min(last) } else { last };
            // The columns the drag covered, as the program numbered them. A
            // right-to-left run draws its cells in the other order, so the span
            // is not a range of logical columns until it goes through the map.
            let row_text: String = cells.iter().map(|c| c.ch).collect();
            let order = fileconv::shape::visual_columns(&row_text);
            let mut logical: Vec<usize> = (from..=to)
                .map(|vis| fileconv::shape::logical_of(&order, vis))
                .collect();
            logical.sort_unstable();
            logical.dedup();
            let mut line = String::new();
            for col in logical {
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
