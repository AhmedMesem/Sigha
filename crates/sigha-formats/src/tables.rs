//! A table built from cells that state how many columns and rows they cover.
//!
//! HTML states a merged cell as `colspan` and `rowspan` on the cell that starts
//! it, and says nothing at all about the cells it covers: they are simply not
//! there. Read as a list of cells, a row is then one column short per merge, and
//! every value after a merged cell sits under the heading of the one before it -
//! a table that reads as data missing rather than as a merge.
//!
//! So the grid is built here instead, once, for both readers that walk HTML: the
//! rectangle rides on the anchor cell the model already has (`Cell::merge`), the
//! row keeps one cell per column it covers, and a row below a rowspan keeps the
//! columns it does not own empty. `merged_ranges_clause` in the program then says
//! a flattened target flattened them, because that is a fact about the target and
//! not about this reader.

use sigha_base::model::{Cell, Merge};
use std::collections::BTreeMap;

/// The widest a `colspan` or `rowspan` is taken at. HTML says a `colspan` past
/// 1000 is an error and a `rowspan` past 65534 is one; a cell that states one
/// covers no more columns than a table a person could read, so the cell keeps
/// the columns it names up to this and the rest of the row is laid out normally
/// rather than the table growing to whatever number the file happens to carry.
pub const MAX_SPAN: u32 = 1000;

/// How many columns or rows a cell states it covers.
///
/// no-claim: it reads a count a tag states and treats a count it cannot read as
/// one, which is the same cell a plain table has.
pub fn span_of(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, MAX_SPAN)
}

/// The rows of a table, built one cell at a time.
#[derive(Default)]
pub struct Grid {
    rows: Vec<Vec<Cell>>,
    cells: Vec<Cell>,
    /// For each column, the last row a rectangle started above still covers, so
    /// this row keeps that column empty instead of moving a value into it.
    covered: BTreeMap<u32, u32>,
    row: u32,
    col: u32,
}

impl Grid {
    /// no-claim: it is an empty grid; there is nothing in it to be true about.
    pub fn new() -> Grid {
        Grid::default()
    }

    /// Starts a row.
    ///
    /// no-claim: it sets the cursor a row is built at from the rows already in
    /// the grid, and reads nothing else.
    pub fn begin(&mut self) {
        self.cells.clear();
        self.row = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
        self.col = 0;
    }

    /// Puts a cell at the next free column, with the columns and rows it covers.
    ///
    /// no-claim: it places a cell the caller already read, at a column the cells
    /// before it leave free. The span is a number the file states, clamped to
    /// `MAX_SPAN`, and nothing here decides what the cell says.
    pub fn cell(&mut self, text: String, span: u32, down: u32) {
        let span = span.clamp(1, MAX_SPAN);
        let down = down.clamp(1, MAX_SPAN);
        // Columns a row above still covers are kept empty, so this cell lands in
        // the column it is in rather than the one its position in the row says.
        while self.covered.get(&self.col).is_some_and(|last| *last >= self.row) {
            self.cells.push(Cell::default());
            self.col += 1;
        }
        let mut cell = Cell::text(text);
        if span > 1 || down > 1 {
            cell.merge = Some(Merge {
                first_row: self.row,
                first_col: self.col,
                last_row: self.row + down - 1,
                last_col: self.col + span - 1,
            });
        }
        self.cells.push(cell);
        // One cell per column the merge covers, so the row keeps the width of
        // the table and every value after a merge stays under its own heading
        // once the rectangle is flattened.
        for _ in 1..span {
            self.cells.push(Cell::default());
        }
        if down > 1 {
            for col in self.col..self.col + span {
                self.covered.insert(col, self.row + down - 1);
            }
        }
        self.col += span;
    }

    /// Closes the row: the columns a row above still covers at the end of it stay
    /// in it, and what no longer reaches below this row is forgotten.
    ///
    /// no-claim: it ends a row the cells before it filled, and the only number it
    /// reads is the last row each rectangle covers.
    pub fn end(&mut self) {
        while self.covered.get(&self.col).is_some_and(|last| *last >= self.row) {
            self.cells.push(Cell::default());
            self.col += 1;
        }
        self.covered.retain(|_, last| *last > self.row);
        // A row with no cell at all is a `<tr>` a table keeps for spacing; it is
        // not a row of the table.
        if !self.cells.is_empty() {
            let cells = std::mem::take(&mut self.cells);
            self.rows.push(cells);
        }
    }

    /// Takes the row just closed, for a reader that found it to be the heading.
    ///
    /// no-claim: it hands back a row this grid built; the decision that it is a
    /// heading was the caller's.
    pub fn last_row(&mut self) -> Option<Vec<Cell>> {
        self.rows.pop()
    }

    /// Whether no row has been closed yet.
    ///
    /// no-claim: it answers about the rows this grid built and reads nothing.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The rows, in the order the file stated them.
    ///
    /// no-claim: it hands back the rows this grid built.
    pub fn finish(self) -> Vec<Vec<Cell>> {
        self.rows
    }
}
