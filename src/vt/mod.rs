// The terminal's state: a grid of cells and the bytes that move a cursor over
// it. This is the whole emulator's model; the escape sequences are parsed here
// too, and this first slice understands the control characters and UTF-8 only,
// which is what a shell needs to print a line.
//
// Nothing here knows about drawing. The widget in wui/term_view.rs reads a Grid
// and paints it, and the dump functions below are what the proof compares.

use std::collections::VecDeque;

mod mouse;
mod parse;
pub use mouse::{encode_mouse, MouseAction, MouseMode};
use parse::Parser;
pub use parse::{is_rgb, State};

/// How many lines stay above the screen. A flood cannot grow past this.
pub const SCROLLBACK: usize = 10_000;

pub const FLAG_BOLD: u8 = 1 << 0;
pub const FLAG_DIM: u8 = 1 << 1;
pub const FLAG_ITALIC: u8 = 1 << 2;
pub const FLAG_UNDERLINE: u8 = 1 << 3;
pub const FLAG_BLINK: u8 = 1 << 4;
pub const FLAG_REVERSE: u8 = 1 << 5;
pub const FLAG_HIDDEN: u8 = 1 << 6;
pub const FLAG_STRIKE: u8 = 1 << 7;

/// A second cell of a wide character. The character itself lives in the cell
/// before it, and this one draws nothing.
pub const WIDE_TAIL: char = '\u{0}';

/// Colours are indexes into the terminal's palette, with two sentinels: the
/// default foreground and background, which the widget takes from the theme.
pub const DEFAULT_FG: u32 = u32::MAX;
pub const DEFAULT_BG: u32 = u32::MAX - 1;

/// A direct colour carries this bit, so one number says either "index into the
/// palette" or "these are the red, green and blue bytes". The two sentinels
/// above are outside the range a direct colour can use.
pub const RGB_TAG: u32 = 0x0100_0000;

pub fn rgb(r: u8, g: u8, b: u8) -> u32 {
    RGB_TAG | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attrs {
    pub fg: u32,
    pub bg: u32,
    pub flags: u8,
}

impl Default for Attrs {
    fn default() -> Attrs {
        Attrs { fg: DEFAULT_FG, bg: DEFAULT_BG, flags: 0 }
    }
}

impl Attrs {
    pub fn is_default(&self) -> bool {
        *self == Attrs::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    /// One combining mark drawn over the base character. A cell holds one; a
    /// second mark on the same cell is counted and dropped, because the model
    /// has nowhere to put it yet.
    pub mark: Option<char>,
    pub attrs: Attrs,
}

impl Default for Cell {
    fn default() -> Cell {
        Cell { ch: ' ', mark: None, attrs: Attrs::default() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub cells: Vec<Cell>,
}

impl Row {
    fn blank(cols: usize) -> Row {
        Row { cells: vec![Cell::default(); cols] }
    }
}

/// What the parser is holding between feeds: an incomplete UTF-8 sequence, and
/// (later) an incomplete escape sequence. Keeping it here means a read boundary
/// in the middle of a character changes nothing.
#[derive(Default)]
struct Pending {
    utf8: Vec<u8>,
}

pub struct Grid {
    rows: usize,
    cols: usize,
    lines: Vec<Row>,
    scrollback: VecDeque<Row>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    /// A character was written in the last column, so the next one wraps before
    /// it is drawn. Deferring the wrap is what makes a line of exactly `cols`
    /// characters not scroll the screen.
    wrap_pending: bool,
    attrs: Attrs,
    pending: Pending,
    /// Bytes that arrived and were consumed, for the timing line.
    pub bytes_in: u64,
    /// Characters replaced because they were not valid UTF-8.
    pub bad_utf8: u64,
    /// Control characters and sequences with no meaning in this slice.
    pub ignored_controls: u64,
    /// The controls a program sent that this grid does not act on, by name, in
    /// the order they were first seen. The count says something was refused;
    /// the names say what to build next, and they are what a measurement run
    /// prints so that "no program asked for it" can be checked rather than
    /// argued.
    pub ignored_seen: Vec<String>,
    /// The escape parser's own state: which sequence is open, and its
    /// parameters so far.
    parser: Parser,
    /// Bytes the grid owes the child: answers to a status report or a device
    /// attributes request. A program that asks and is never answered waits.
    reply: Vec<u8>,
    /// The scrolling region, in rows, inclusive. Full screen unless a program
    /// set it, which is how a full-screen editor keeps its status line put.
    scroll_top: usize,
    scroll_bottom: usize,
    /// What ESC 7 and CSI s remember.
    saved: Option<(usize, usize, Attrs)>,
    pub cursor_visible: bool,
    pub wrap_enabled: bool,
    pub insert_mode: bool,
    /// The cursor key mode a full-screen program asks for.
    pub app_cursor: bool,
    /// Mode 2004: the program asked for pasted text to arrive wrapped in
    /// ESC[200~ and ESC[201~, so it can tell a paste from typing. A shell uses
    /// it to stop auto-indent from mangling what was pasted.
    pub bracketed_paste: bool,
    /// Which pointer events the program asked for with DECSET 1000, 1002 or
    /// 1003, and whether it asked for the decimal encoding of 1006.
    pub mouse_mode: MouseMode,
    pub mouse_sgr: bool,
    /// The title the program in the terminal set with OSC 0 or OSC 2.
    pub osc_title: String,
    /// The screen that was up before the alternate one.
    alt: Option<Vec<Row>>,
}

impl Grid {
    pub fn new(rows: usize, cols: usize) -> Grid {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Grid {
            rows,
            cols,
            lines: (0..rows).map(|_| Row::blank(cols)).collect(),
            scrollback: VecDeque::new(),
            cursor_row: 0,
            cursor_col: 0,
            wrap_pending: false,
            attrs: Attrs::default(),
            pending: Pending::default(),
            bytes_in: 0,
            bad_utf8: 0,
            ignored_controls: 0,
            ignored_seen: Vec::new(),
            parser: Parser::default(),
            reply: Vec::new(),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            saved: None,
            cursor_visible: true,
            wrap_enabled: true,
            insert_mode: false,
            app_cursor: false,
            bracketed_paste: false,
            mouse_mode: MouseMode::Off,
            mouse_sgr: false,
            osc_title: String::new(),
            alt: None,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn line(&self, row: usize) -> Option<&[Cell]> {
        self.lines.get(row).map(|r| r.cells.as_slice())
    }

    pub fn scrollback_lines(&self) -> usize {
        self.scrollback.len()
    }

    /// Every row the terminal has kept: the scrollback and the live screen.
    pub fn kept_rows(&self) -> usize {
        self.scrollback.len() + self.rows
    }

    /// A kept row counted from the oldest, so a view can start above the live
    /// screen. `line` is the live screen; this is everything behind it that the
    /// terminal has not thrown away.
    pub fn kept_line(&self, i: usize) -> Option<&[Cell]> {
        let sb = self.scrollback.len();
        if i < sb {
            self.scrollback.get(i).map(|r| r.cells.as_slice())
        } else {
            self.line(i - sb)
        }
    }

    pub fn attrs(&self) -> Attrs {
        self.attrs
    }

    /// Change the size. The cursor keeps its cell when it still fits, and text
    /// is not reflowed: a line keeps the break it was written with. Reflowing
    /// soft-wrapped lines is a later item and is named as refused in the map.
    pub fn resize(&mut self, rows: usize, cols: usize) {
        let rows = rows.max(1);
        let cols = cols.max(1);
        for line in self.lines.iter_mut() {
            line.cells.resize(cols, Cell::default());
        }
        if rows > self.lines.len() {
            for _ in self.lines.len()..rows {
                self.lines.push(Row::blank(cols));
            }
        } else if rows < self.lines.len() {
            // Losing rows off the bottom pushes them into scrollback, the way a
            // terminal shrinking from the bottom would lose them.
            while self.lines.len() > rows {
                if let Some(last) = self.lines.pop() {
                    self.push_scrollback(last);
                }
            }
        }
        self.rows = rows;
        self.cols = cols;
        self.cursor_row = self.cursor_row.min(rows - 1);
        self.cursor_col = self.cursor_col.min(cols - 1);
        self.wrap_pending = false;
        // A region from a larger screen no longer means anything.
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
    }

    /// Answers the grid owes the child, handed over once so a reply cannot be
    /// sent twice.
    pub fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.reply)
    }

    /// Feed bytes from the pty. Anything incomplete is kept for the next call.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.bytes_in += bytes.len() as u64;
        self.pending.utf8.extend_from_slice(bytes);
        let mut i = 0;
        while i < self.pending.utf8.len() {
            let b = self.pending.utf8[i];
            if b < 0x80 {
                i += 1;
                self.step(b as char);
                continue;
            }
            let need = match b {
                0xC2..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF4 => 4,
                _ => {
                    // Not a lead byte: replace and move on by one.
                    i += 1;
                    self.bad_utf8 += 1;
                    self.step('\u{FFFD}');
                    continue;
                }
            };
            if i + need > self.pending.utf8.len() {
                break; // incomplete, wait for more
            }
            match std::str::from_utf8(&self.pending.utf8[i..i + need]) {
                Ok(s) => {
                    let c = s.chars().next().unwrap_or('\u{FFFD}');
                    i += need;
                    self.step(c);
                }
                Err(_) => {
                    i += 1;
                    self.bad_utf8 += 1;
                    self.step('\u{FFFD}');
                }
            }
        }
        self.pending.utf8.drain(..i);
        // A pending sequence that can never complete must not grow without end.
        if self.pending.utf8.len() > 4 {
            self.pending.utf8.clear();
            self.bad_utf8 += 1;
        }
    }

    /// The C0 controls. Everything else that reaches here is text.
    pub(super) fn control(&mut self, c: char) {
        match c {
            '\u{0}' => {}
            '\u{7}' => {} // BEL: no bell yet, counted as ignored below
            '\u{8}' => {
                self.wrap_pending = false;
                if self.cursor_col > 0 {
                    self.cursor_col -= 1;
                }
            }
            '\t' => {
                self.wrap_pending = false;
                let next = (self.cursor_col / 8 + 1) * 8;
                self.cursor_col = next.min(self.cols - 1);
            }
            '\n' | '\u{b}' | '\u{c}' => {
                self.wrap_pending = false;
                self.line_feed();
            }
            '\r' => {
                self.wrap_pending = false;
                self.cursor_col = 0;
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                self.ignore(&format!("CTL {:02x}", c as u32));
            }
            c => self.print(c),
        }
    }

    /// Count a control this grid does not act on, and remember its name once.
    pub(super) fn ignore(&mut self, key: &str) {
        self.ignored_controls += 1;
        if self.ignored_seen.len() < 32 && !self.ignored_seen.iter().any(|k| k == key) {
            self.ignored_seen.push(key.to_string());
        }
    }

    fn print(&mut self, c: char) {
        if is_combining(c) {
            // Attach to the cell before the cursor, the way a combining mark is
            // written over the character it follows.
            let (r, col) = if self.cursor_col > 0 {
                (self.cursor_row, self.cursor_col - 1)
            } else if self.cursor_row > 0 {
                (self.cursor_row - 1, self.cols - 1)
            } else {
                return;
            };
            let cell = &mut self.lines[r].cells[col];
            if cell.ch == WIDE_TAIL {
                return;
            }
            if cell.mark.is_none() {
                cell.mark = Some(c);
            } else {
                self.ignore("COMBINING second mark");
            }
            return;
        }
        let width = char_width(c);
        if width == 0 {
            return;
        }
        if self.wrap_pending {
            self.cursor_col = 0;
            self.line_feed();
            self.wrap_pending = false;
        }
        if width == 2 && self.cursor_col + 1 >= self.cols {
            // A wide character that does not fit moves to the next line.
            self.cursor_col = 0;
            self.line_feed();
        }
        let row = self.cursor_row;
        let col = self.cursor_col;
        let attrs = self.attrs;
        if self.insert_mode && width == 1 {
            // Insert mode shifts the rest of the line right, one cell per
            // character, the way a terminal in insert mode does.
            self.lines[row].cells.insert(col, Cell::default());
            self.lines[row].cells.truncate(self.cols);
        }
        self.lines[row].cells[col] = Cell { ch: c, mark: None, attrs };
        if width == 2 && col + 1 < self.cols {
            self.lines[row].cells[col + 1] = Cell { ch: WIDE_TAIL, mark: None, attrs };
        }
        let last = self.cols.saturating_sub(1);
        if col + width > last {
            self.cursor_col = last;
            // With wrapping off the cursor stays on the last column and the
            // next character overwrites it, which is what a pager's sideways
            // scroll expects.
            self.wrap_pending = self.wrap_enabled;
        } else {
            self.cursor_col = col + width;
        }
    }

    pub(super) fn line_feed(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_region_up();
            return;
        }
        if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
            return;
        }
        self.scroll_region_up();
    }

    fn push_scrollback(&mut self, row: Row) {
        self.scrollback.push_back(row);
        while self.scrollback.len() > SCROLLBACK {
            self.scrollback.pop_front();
        }
    }

    /// The screen as text, one line per row, trailing blanks trimmed. This is
    /// the form the proof compares, so it must not carry wrap markers or
    /// padding.
    pub fn text_dump(&self) -> String {
        let mut out = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let mut end = line.cells.len();
            while end > 0 {
                let c = line.cells[end - 1].ch;
                if c == ' ' || c == WIDE_TAIL || c == '\u{0}' {
                    end -= 1;
                } else {
                    break;
                }
            }
            for cell in &line.cells[..end] {
                // The second cell of a wide character is geometry, not text:
                // printing it as a space would make "日本" read as "日 本".
                if cell.ch == WIDE_TAIL {
                    continue;
                }
                out.push(cell.ch);
                if let Some(m) = cell.mark {
                    out.push(m);
                }
            }
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }

    /// The attributes as runs, so the comparison covers colour and weight and
    /// not only letters: `row start-end fg bg flags`, one run per line, with
    /// default runs included so a shifted cell cannot hide.
    pub fn attrs_dump(&self) -> String {
        let mut out = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            let mut start = 0usize;
            let mut cur = line.cells.first().map(|c| c.attrs).unwrap_or_default();
            for col in 1..=line.cells.len() {
                let next = line.cells.get(col).map(|c| c.attrs);
                if next != Some(cur) {
                    out.push_str(&format!(
                        "row {} {}-{} fg={} bg={} f={}\n",
                        i, start, col - 1, colr(cur.fg), colr(cur.bg), cur.flags
                    ));
                    start = col;
                    if let Some(n) = next {
                        cur = n;
                    }
                }
            }
        }
        out
    }

    /// Lines that need joining to read correctly, which this slice cannot draw:
    /// Arabic, Syriac, N'Ko and the other cursive scripts. The dump marks them
    /// so unjoined text is visible as unjoined rather than looking like garbage.
    pub fn unjoined_rows(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if line.cells.iter().any(|c| needs_joining(c.ch)) {
                out.push(i);
            }
        }
        out
    }
}

fn colr(v: u32) -> String {
    // The sentinels are checked first: they are large numbers and one of them
    // has the direct-colour bit set, so asking "is this a direct colour" first
    // would print the default as #fffffe.
    if v == DEFAULT_FG || v == DEFAULT_BG {
        return "default".to_string();
    }
    if v & RGB_TAG != 0 {
        return format!("#{:02x}{:02x}{:02x}", (v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff);
    }
    {
        format!("{v}")
    }
}

/// Columns a character takes. Two for the wide scripts, zero for marks, one for
/// everything else.
pub fn char_width(c: char) -> usize {
    let u = c as u32;
    if is_combining(c) {
        return 0;
    }
    if u < 0x20 || u == 0x7f {
        return 0;
    }
    if crate::linebreak::is_east_asian(c) {
        return 2;
    }
    if (0x1F300..=0x1FAFF).contains(&u) || (0x1F000..=0x1F0FF).contains(&u) {
        return 2;
    }
    if (0xFE00..=0xFE0F).contains(&u) {
        return 0;
    }
    if (0x200B..=0x200F).contains(&u) || (0x2060..=0x2064).contains(&u) {
        return 0;
    }
    1
}

const COMBINING: &[(u32, u32)] = &[
    (0x0300, 0x036F),
    (0x0483, 0x0489),
    (0x0591, 0x05BD),
    (0x05BF, 0x05BF),
    (0x05C1, 0x05C2),
    (0x05C4, 0x05C5),
    (0x05C7, 0x05C7),
    (0x0610, 0x061A),
    (0x064B, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06DF, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06EA, 0x06ED),
    (0x0711, 0x0711),
    (0x0730, 0x074A),
    (0x07A6, 0x07B0),
    (0x07EB, 0x07F3),
    (0x0816, 0x0819),
    (0x081B, 0x0823),
    (0x0825, 0x0827),
    (0x0829, 0x082D),
    (0x0859, 0x085B),
    (0x08D3, 0x08E1),
    (0x08E3, 0x0902),
    (0x093A, 0x093A),
    (0x093C, 0x093C),
    (0x0941, 0x0948),
    (0x094D, 0x094D),
    (0x0951, 0x0957),
    (0x0962, 0x0963),
    (0x0E31, 0x0E31),
    (0x0E34, 0x0E3A),
    (0x0E47, 0x0E4E),
    (0x1AB0, 0x1AFF),
    (0x1DC0, 0x1DFF),
    (0x20D0, 0x20FF),
    (0xFE20, 0xFE2F),
    (0xE0100, 0xE01EF),
];

pub fn is_combining(c: char) -> bool {
    let u = c as u32;
    if u < 0x0300 {
        return false;
    }
    let i = COMBINING.partition_point(|(first, _)| *first <= u);
    i > 0 && u <= COMBINING[i - 1].1
}

/// Scripts whose letters join, and which therefore need shaping to read. This
/// slice draws them as they arrive, one glyph per cell, and says so.
pub fn needs_joining(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x0600..=0x06FF   // Arabic
        | 0x0700..=0x074F // Syriac
        | 0x0750..=0x077F // Arabic Supplement
        | 0x07C0..=0x07FF // N'Ko
        | 0x08A0..=0x08FF // Arabic Extended-A
        | 0xFB50..=0xFDFF // Arabic Presentation Forms-A
        | 0xFE70..=0xFEFF // Arabic Presentation Forms-B
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump(grid: &Grid) -> Vec<String> {
        grid.text_dump().lines().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_line_of_text_lands_at_the_top_left() {
        let mut g = Grid::new(3, 10);
        g.feed(b"hi");
        assert_eq!(dump(&g), vec!["hi", "", ""]);
        assert_eq!((g.cursor_row, g.cursor_col), (0, 2));
    }

    #[test]
    fn a_newline_moves_down_and_carriage_return_moves_to_the_margin() {
        let mut g = Grid::new(3, 10);
        g.feed(b"ab\r\ncd");
        assert_eq!(dump(&g), vec!["ab", "cd", ""]);
    }

    #[test]
    fn a_line_exactly_as_wide_as_the_grid_does_not_scroll() {
        let mut g = Grid::new(2, 4);
        g.feed(b"abcd");
        assert_eq!(dump(&g), vec!["abcd", ""]);
        assert_eq!((g.cursor_row, g.cursor_col), (0, 3));
        g.feed(b"e");
        assert_eq!(dump(&g), vec!["abcd", "e"]);
    }

    #[test]
    fn scrolling_keeps_the_line_it_pushed_off() {
        let mut g = Grid::new(2, 4);
        g.feed(b"a\r\nb\r\nc");
        assert_eq!(dump(&g), vec!["b", "c"]);
        assert_eq!(g.scrollback_lines(), 1);
    }

    #[test]
    fn a_tab_moves_to_the_next_stop() {
        let mut g = Grid::new(2, 20);
        g.feed(b"a\tb");
        assert_eq!(dump(&g), vec!["a       b", ""]);
    }

    #[test]
    fn a_utf8_sequence_split_across_two_reads_is_one_character() {
        let mut g = Grid::new(2, 6);
        let bytes = "\u{644}".as_bytes(); // a two-byte Arabic letter
        g.feed(&bytes[..1]);
        assert_eq!(g.text_dump(), "\n\n");
        g.feed(&bytes[1..]);
        assert_eq!(dump(&g)[0], "\u{644}");
    }

    #[test]
    fn a_wide_character_takes_two_cells() {
        let mut g = Grid::new(2, 6);
        g.feed("\u{4E2D}x".as_bytes());
        assert_eq!(g.line(0).unwrap()[0].ch, '\u{4E2D}');
        assert_eq!(g.line(0).unwrap()[1].ch, WIDE_TAIL);
        assert_eq!(g.line(0).unwrap()[2].ch, 'x');
        assert_eq!(g.cursor_col, 3);
    }

    #[test]
    fn a_combining_mark_joins_the_cell_before_it() {
        let mut g = Grid::new(2, 6);
        g.feed("e\u{301}".as_bytes());
        let cell = g.line(0).unwrap()[0];
        assert_eq!(cell.ch, 'e');
        assert_eq!(cell.mark, Some('\u{301}'));
        assert_eq!(g.cursor_col, 1);
        assert_eq!(g.text_dump(), "e\u{301}\n\n");
    }

    #[test]
    fn invalid_utf8_becomes_a_replacement_and_is_counted() {
        let mut g = Grid::new(2, 6);
        g.feed(&[0xff, b'a']);
        assert_eq!(g.line(0).unwrap()[0].ch, '\u{FFFD}');
        assert_eq!(g.bad_utf8, 1);
    }

    #[test]
    fn resize_keeps_the_cursor_inside_the_grid() {
        let mut g = Grid::new(4, 10);
        g.feed(b"abcdefghij");
        g.resize(2, 4);
        assert_eq!((g.cursor_row, g.cursor_col), (0, 3));
        assert_eq!(g.rows(), 2);
        assert_eq!(g.cols(), 4);
    }

    #[test]
    fn a_program_asks_for_the_pointer_and_the_grid_records_how_much() {
        let mut g = Grid::new(4, 20);
        assert_eq!(g.mouse_mode, MouseMode::Off, "a fresh grid keeps the pointer");
        g.feed(b"\x1b[?1000h");
        assert_eq!(g.mouse_mode, MouseMode::Normal);
        g.feed(b"\x1b[?1002h");
        assert_eq!(g.mouse_mode, MouseMode::ButtonEvent, "the last mode a program sets wins");
        g.feed(b"\x1b[?1006h");
        assert!(g.mouse_sgr, "1006 only changes how the numbers are written");
        g.feed(b"\x1b[?1002l");
        assert_eq!(g.mouse_mode, MouseMode::Off, "turning the mode off returns the pointer");
        assert!(g.mouse_sgr, "and leaves the encoding alone");
    }

    #[test]
    fn the_dump_trims_trailing_blanks_and_marks_joining_scripts() {
        let mut g = Grid::new(2, 8);
        g.feed("ab   ".as_bytes());
        assert_eq!(dump(&g)[0], "ab");
        assert!(g.unjoined_rows().is_empty());
        g.feed("\r\n\u{645}\u{631}\u{62D}\u{628}\u{627}".as_bytes());
        assert_eq!(g.unjoined_rows(), vec![1]);
    }

    #[test]
    fn attributes_are_dumped_as_runs() {
        let mut g = Grid::new(1, 4);
        g.attrs = Attrs { fg: 1, bg: DEFAULT_BG, flags: FLAG_BOLD };
        g.feed(b"ab");
        let dump = g.attrs_dump();
        assert!(dump.contains("row 0 0-1 fg=1 bg=default f=1"), "{dump}");
        assert!(dump.contains("row 0 2-3 fg=default bg=default f=0"), "{dump}");
    }
}
