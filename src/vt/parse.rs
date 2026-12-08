// The escape surface: the bytes after ESC, and what they do to the grid.
//
// A sequence is read in two steps. The parser in this file only knows how to
// tell one sequence from the next and where it ends, including across a read
// boundary, which is the part that goes wrong when a pty hands over half a
// sequence. What a finished sequence means is a match on its final byte, and
// the state it changes lives on the Grid beside the cells it moves.
//
// Nothing here guesses: a sequence this slice does not implement is counted and
// dropped whole, so its parameters never reach the screen as text. A query that
// has an answer gets one, because a program that asks and is never answered
// waits, and the wait looks like the terminal is broken.

use super::MouseMode;
use super::{
    Attrs, Grid, Row, DEFAULT_BG, DEFAULT_FG, FLAG_BLINK, FLAG_BOLD, FLAG_DIM, FLAG_HIDDEN,
    FLAG_ITALIC, FLAG_REVERSE, FLAG_STRIKE, FLAG_UNDERLINE, RGB_TAG,
};

/// Parameters one sequence may carry. Past this the extra ones are dropped,
/// which is what a terminal does with nonsense rather than growing a buffer for
/// it.
const MAX_PARAMS: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Ground,
    /// After ESC.
    Esc,
    /// After ESC and an intermediate byte, waiting for the final byte.
    EscInter,
    /// Inside CSI: collecting parameters.
    Csi,
    /// Inside CSI after an intermediate byte.
    CsiInter,
    /// Inside OSC, which ends at BEL or at ESC \.
    Osc,
    /// Inside OSC and just read an ESC, so a following \ ends it.
    OscEsc,
    /// Inside DCS, which this slice skips whole.
    Dcs,
    DcsEsc,
    /// After ESC ( or one of its siblings: one designator byte follows.
    Charset,
}

#[derive(Default)]
pub struct Parser {
    pub state: State,
    params: [u16; MAX_PARAMS],
    /// True where the parameter at this index was joined to the one before it
    /// with ':', which is how an extended colour carries its own arguments.
    joined: [bool; MAX_PARAMS],
    n: usize,
    cur: u32,
    has_cur: bool,
    /// '?', '>', '<', '=' when the sequence carries one.
    private: u8,
    /// An intermediate byte, 0x20..=0x2f.
    inter: u8,
    /// The text of an OSC, kept only long enough to read a title out of it.
    text: Vec<u8>,
}

impl Parser {
    /// Forget the sequence in hand. Called on every finished sequence and on
    /// the ones that are abandoned, so no state survives its own sequence.
    fn reset(&mut self) {
        self.state = State::Ground;
        self.n = 0;
        self.cur = 0;
        self.has_cur = false;
        self.private = 0;
        self.inter = 0;
        self.text.clear();
    }

    fn p(&self, i: usize) -> u16 {
        if i < self.n {
            self.params[i]
        } else {
            0
        }
    }

    /// A parameter with its default applied: most sequences mean 1 when the
    /// parameter is missing or zero.
    fn p1(&self, i: usize) -> usize {
        let v = self.p(i);
        if v == 0 {
            1
        } else {
            v as usize
        }
    }

    fn joined_at(&self, i: usize) -> bool {
        i < self.n && self.joined[i]
    }

    fn end_param(&mut self) {
        if self.n < MAX_PARAMS {
            self.params[self.n] = self.cur.min(u16::MAX as u32) as u16;
            self.n += 1;
        }
        self.cur = 0;
        self.has_cur = false;
    }

    /// How many parameters the sequence really carries: a trailing ';' with
    /// nothing after it is a parameter of zero, and `CSI m` carries none.
    fn count(&mut self) {
        if self.has_cur || self.n == 0 {
            self.end_param();
        }
    }
}

impl Grid {
    /// One character from the byte stream, once it is known to be a whole one.
    pub(super) fn step(&mut self, c: char) {
        match self.parser.state {
            State::Ground => self.ground(c),
            State::Esc => self.esc(c),
            State::EscInter => {
                // ESC # 8 and friends: one intermediate, one final byte.
                if ('\u{20}'..='\u{2f}').contains(&c) {
                    return;
                }
                self.parser.reset();
            }
            State::Csi => self.csi_byte(c),
            State::CsiInter => {
                if ('\u{20}'..='\u{2f}').contains(&c) {
                    self.parser.inter = c as u8;
                    return;
                }
                self.csi_finish(c);
            }
            State::Osc => {
                if c == '\u{7}' {
                    self.osc_finish();
                } else if c == '\u{1b}' {
                    self.parser.state = State::OscEsc;
                } else if self.parser.text.len() < 4096 {
                    let mut buf = [0u8; 4];
                    self.parser.text.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                }
            }
            State::OscEsc => {
                if c == '\\' {
                    self.osc_finish();
                } else {
                    // A bare ESC inside an OSC: the sequence is abandoned.
                    self.parser.reset();
                }
            }
            State::Dcs => {
                if c == '\u{1b}' {
                    self.parser.state = State::DcsEsc;
                }
            }
            State::DcsEsc => {
                if c == '\\' {
                    self.parser.reset();
                } else {
                    self.parser.reset();
                }
            }
            State::Charset => {
                self.parser.reset();
            }
        }
    }

    fn csi_byte(&mut self, c: char) {
        match c {
            '0'..='9' => {
                self.parser.cur = self
                    .parser
                    .cur
                    .saturating_mul(10)
                    .saturating_add(c as u32 - '0' as u32);
                self.parser.has_cur = true;
            }
            ';' => self.parser.end_param(),
            ':' => {
                self.parser.end_param();
                if self.parser.n < MAX_PARAMS {
                    self.parser.joined[self.parser.n] = true;
                }
            }
            '<' | '=' | '>' | '?' if self.parser.n == 0 && !self.parser.has_cur => {
                self.parser.private = c as u8;
            }
            '\u{20}'..='\u{2f}' => {
                self.parser.inter = c as u8;
                self.parser.state = State::CsiInter;
            }
            '\u{40}'..='\u{7e}' => self.csi_finish(c),
            '\u{18}' | '\u{1a}' => self.parser.reset(),
            _ => {
                // Anything else inside a sequence cancels it.
                self.parser.reset();
            }
        }
    }

    fn csi_finish(&mut self, final_byte: char) {
        self.parser.count();
        let private = self.parser.private;
        let inter = self.parser.inter;
        let n = self.parser.n;
        // Read what is needed before any of it is changed: the sequence is
        // finished, so the parser can be cleared first and the dispatch works
        // from plain values.
        let mut params = [0u16; MAX_PARAMS];
        params[..n].copy_from_slice(&self.parser.params[..n]);
        let mut joined = [false; MAX_PARAMS];
        joined[..n].copy_from_slice(&self.parser.joined[..n]);
        self.parser.reset();

        let p = |i: usize| -> u16 {
            if i < n {
                params[i]
            } else {
                0
            }
        };
        let p1 = |i: usize| -> usize {
            let v = p(i);
            if v == 0 {
                1
            } else {
                v as usize
            }
        };

        // The numbers a refused sequence carried, so the name it is counted
        // under says what the program asked for and not only which letter it
        // ended with.
        let numbers = {
            let mut out = String::new();
            for i in 0..n {
                if i > 0 {
                    out.push(';');
                }
                out.push_str(&params[i].to_string());
            }
            out
        };

        if inter != 0 {
            // Intermediate bytes carry the DEC private forms this slice does
            // not implement, such as the cursor style.
            let privch = if private == 0 { ' ' } else { private as char };
            let key = format!("CSI {privch}{numbers}{}{}", inter as char, final_byte);
            self.ignore(&key);
            return;
        }

        match (private, final_byte) {
            (b'?', 'h') | (b'?', 'l') => {
                let on = final_byte == 'h';
                for i in 0..n.max(1) {
                    self.private_mode(p(i), on);
                }
            }
            (0, 'h') | (0, 'l') => {
                let on = final_byte == 'h';
                for i in 0..n.max(1) {
                    self.ansi_mode(p(i), on);
                }
            }
            (0, 'A') => self.move_up(p1(0)),
            (0, 'B') => self.move_down(p1(0)),
            (0, 'C') => self.move_right(p1(0)),
            (0, 'D') => self.move_left(p1(0)),
            (0, 'E') => {
                self.move_down(p1(0));
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            (0, 'F') => {
                self.move_up(p1(0));
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            (0, 'G') | (0, '`') => {
                self.cursor_col = (p1(0) - 1).min(self.cols - 1);
                self.wrap_pending = false;
            }
            (0, 'd') => {
                self.cursor_row = (p1(0) - 1).min(self.rows - 1);
                self.wrap_pending = false;
            }
            (0, 'H') | (0, 'f') => {
                self.cursor_row = (p1(0) - 1).min(self.rows - 1);
                self.cursor_col = (p1(1) - 1).min(self.cols - 1);
                self.wrap_pending = false;
            }
            (0, 'J') => self.erase_display(p(0)),
            (0, 'K') => self.erase_line(p(0)),
            (0, 'L') => self.insert_lines(p1(0)),
            (0, 'M') => self.delete_lines(p1(0)),
            (0, 'S') => {
                for _ in 0..p1(0) {
                    self.scroll_region_up();
                }
            }
            (0, 'T') => {
                for _ in 0..p1(0) {
                    self.scroll_region_down();
                }
            }
            (0, '@') => self.insert_cells(p1(0)),
            (0, 'P') => self.delete_cells(p1(0)),
            (0, 'X') => self.erase_cells(p1(0)),
            (0, 'm') => self.sgr(&params[..n], &joined[..n]),
            (0, 'r') => {
                let top = p1(0).saturating_sub(1);
                let bottom = if p(1) == 0 {
                    self.rows - 1
                } else {
                    (p(1) as usize).min(self.rows) - 1
                };
                if top < bottom {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                    self.cursor_row = top;
                    self.cursor_col = 0;
                    self.wrap_pending = false;
                }
            }
            (0, 's') => self.save_cursor(),
            (0, 'u') => self.restore_cursor(),
            (0, 'n') => match p(0) {
                5 => self.reply("\u{1b}[0n"),
                6 => {
                    let r = self.cursor_row + 1;
                    let c = self.cursor_col + 1;
                    self.reply(&format!("\u{1b}[{r};{c}R"));
                }
                _ => self.ignore(&format!("CSI {}n", p(0))),
            },
            // A primary device attributes request. Answered as a VT102, which
            // is what this emulator honestly is: colour, cursor addressing and
            // an alternate screen, with none of the later additions claimed.
            (0, 'c') => self.reply("\u{1b}[?6c"),
            (b'>', 'c') => self.reply("\u{1b}[>0;1;0c"),
            _ => {
                let privch = if private == 0 { ' ' } else { private as char };
                self.ignore(&format!("CSI {privch}{numbers}{final_byte}"));
            }
        }
    }

    fn esc(&mut self, c: char) {
        match c {
            '[' => {
                self.parser.state = State::Csi;
            }
            ']' => {
                self.parser.state = State::Osc;
                self.parser.text.clear();
            }
            'P' => self.parser.state = State::Dcs,
            '(' | ')' | '*' | '+' | '-' | '.' | '/' => self.parser.state = State::Charset,
            '#' => self.parser.state = State::EscInter,
            '7' => {
                self.save_cursor();
                self.parser.reset();
            }
            '8' => {
                self.restore_cursor();
                self.parser.reset();
            }
            'D' => {
                self.parser.reset();
                self.line_feed();
                self.wrap_pending = false;
            }
            'E' => {
                self.parser.reset();
                self.cursor_col = 0;
                self.line_feed();
                self.wrap_pending = false;
            }
            'M' => {
                self.parser.reset();
                self.reverse_line_feed();
            }
            'c' => {
                self.parser.reset();
                self.reset_all();
            }
            // Tab set, keypad modes, and the string terminator on its own: all
            // consumed and none of them moves the grid.
            'H' | '=' | '>' | '\\' | 'N' | 'O' => self.parser.reset(),
            _ => {
                self.parser.reset();
                self.ignore(&format!("ESC {c}"));
            }
        }
    }

    fn ground(&mut self, c: char) {
        match c {
            '\u{1b}' => {
                self.parser.state = State::Esc;
            }
            // The C1 forms of the two sequences that matter, which arrive as
            // characters when a program sends 8-bit controls.
            '\u{9b}' => self.parser.state = State::Csi,
            '\u{9d}' => {
                self.parser.state = State::Osc;
                self.parser.text.clear();
            }
            c if (c as u32) < 0x20 || c == '\u{7f}' => self.control(c),
            c => self.print(c),
        }
    }

    fn osc_finish(&mut self) {
        let text = std::mem::take(&mut self.parser.text);
        let s = String::from_utf8_lossy(&text).into_owned();
        let mut parts = s.splitn(2, ';');
        let which = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        match which {
            // The window title, kept where the shell set it. The app's own tab
            // title is from the string table; this is what the program in the
            // terminal called itself.
            "0" | "2" => self.osc_title = rest.to_string(),
            // A hyperlink or a colour report: consumed, so it cannot print.
            _ => self.ignore(&format!("OSC {which}")),
        }
        self.parser.reset();
    }

    fn reply(&mut self, bytes: &str) {
        self.reply.extend_from_slice(bytes.as_bytes());
    }

    // ---- cursor ----------------------------------------------------------

    fn move_up(&mut self, n: usize) {
        let top = if self.cursor_row >= self.scroll_top { self.scroll_top } else { 0 };
        self.cursor_row = self.cursor_row.saturating_sub(n).max(top);
        self.wrap_pending = false;
    }

    fn move_down(&mut self, n: usize) {
        self.cursor_row = (self.cursor_row + n).min(self.rows - 1);
        self.wrap_pending = false;
    }

    fn move_left(&mut self, n: usize) {
        self.cursor_col = self.cursor_col.saturating_sub(n);
        self.wrap_pending = false;
    }

    fn move_right(&mut self, n: usize) {
        self.cursor_col = (self.cursor_col + n).min(self.cols - 1);
        self.wrap_pending = false;
    }

    fn save_cursor(&mut self) {
        self.saved = Some((self.cursor_row, self.cursor_col, self.attrs));
    }

    fn restore_cursor(&mut self) {
        if let Some((r, c, a)) = self.saved {
            self.cursor_row = r.min(self.rows - 1);
            self.cursor_col = c.min(self.cols - 1);
            self.attrs = a;
            self.wrap_pending = false;
        }
    }

    // ---- erasing and editing ---------------------------------------------

    fn blank_cell(&self) -> super::Cell {
        // An erase paints the current background, the way a terminal does: a
        // program that clears a coloured area expects the colour to stay.
        super::Cell {
            ch: ' ',
            mark: None,
            attrs: Attrs { fg: DEFAULT_FG, bg: self.attrs.bg, flags: 0 },
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let cell = self.blank_cell();
        match mode {
            0 => {
                self.erase_line(0);
                for r in self.cursor_row + 1..self.rows {
                    for c in self.lines[r].cells.iter_mut() {
                        *c = cell;
                    }
                }
            }
            1 => {
                self.erase_line(1);
                for r in 0..self.cursor_row {
                    for c in self.lines[r].cells.iter_mut() {
                        *c = cell;
                    }
                }
            }
            2 => {
                for r in 0..self.rows {
                    for c in self.lines[r].cells.iter_mut() {
                        *c = cell;
                    }
                }
            }
            // 3 is "and the saved lines", which a scrollback is.
            _ => {
                for r in 0..self.rows {
                    for c in self.lines[r].cells.iter_mut() {
                        *c = cell;
                    }
                }
                self.scrollback.clear();
            }
        }
        self.wrap_pending = false;
    }

    fn erase_line(&mut self, mode: u16) {
        let cell = self.blank_cell();
        let row = self.cursor_row;
        let cols = self.cols;
        let from = match mode {
            0 => self.cursor_col,
            1 => 0,
            _ => 0,
        };
        let to = match mode {
            0 | 2 => cols,
            _ => (self.cursor_col + 1).min(cols),
        };
        for c in from..to {
            self.lines[row].cells[c] = cell;
        }
        self.wrap_pending = false;
    }

    fn insert_cells(&mut self, n: usize) {
        let row = self.cursor_row;
        let col = self.cursor_col;
        let cols = self.cols;
        let cell = self.blank_cell();
        let n = n.min(cols - col);
        if n == 0 {
            return;
        }
        self.lines[row].cells.splice(col..col, std::iter::repeat_n(cell, n));
        self.lines[row].cells.truncate(cols);
    }

    fn delete_cells(&mut self, n: usize) {
        let row = self.cursor_row;
        let col = self.cursor_col;
        let cols = self.cols;
        let n = n.min(cols - col);
        if n == 0 {
            return;
        }
        self.lines[row].cells.drain(col..col + n);
        let cell = self.blank_cell();
        self.lines[row].cells.extend(std::iter::repeat_n(cell, n));
    }

    fn erase_cells(&mut self, n: usize) {
        let row = self.cursor_row;
        let col = self.cursor_col;
        let cell = self.blank_cell();
        let end = (col + n).min(self.cols);
        for c in col..end {
            self.lines[row].cells[c] = cell;
        }
    }

    fn insert_lines(&mut self, n: usize) {
        if self.cursor_row < self.scroll_top || self.cursor_row > self.scroll_bottom {
            return;
        }
        let n = n.min(self.scroll_bottom - self.cursor_row + 1);
        for _ in 0..n {
            self.lines.remove(self.scroll_bottom);
            self.lines
                .insert(self.cursor_row, Row::blank(self.cols));
        }
        self.cursor_col = 0;
        self.wrap_pending = false;
    }

    fn delete_lines(&mut self, n: usize) {
        if self.cursor_row < self.scroll_top || self.cursor_row > self.scroll_bottom {
            return;
        }
        let n = n.min(self.scroll_bottom - self.cursor_row + 1);
        for _ in 0..n {
            self.lines.remove(self.cursor_row);
            self.lines
                .insert(self.scroll_bottom, Row::blank(self.cols));
        }
        self.cursor_col = 0;
        self.wrap_pending = false;
    }

    // ---- scrolling -------------------------------------------------------

    /// One line up inside the scrolling region. Only the region moves, so a
    /// status line below it stays put, which is what a full-screen program
    /// draws.
    pub(super) fn scroll_region_up(&mut self) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if bottom <= top {
            return;
        }
        let line = self.lines.remove(top);
        if top == 0 {
            self.push_scrollback(line);
        }
        self.lines.insert(bottom, Row::blank(self.cols));
    }

    fn scroll_region_down(&mut self) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if bottom <= top {
            return;
        }
        self.lines.remove(bottom);
        self.lines.insert(top, Row::blank(self.cols));
    }

    pub(super) fn reverse_line_feed(&mut self) {
        if self.cursor_row == self.scroll_top {
            self.scroll_region_down();
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
        self.wrap_pending = false;
    }

    // ---- modes -----------------------------------------------------------

    fn private_mode(&mut self, mode: u16, on: bool) {
        match mode {
            1 => self.app_cursor = on,
            2004 => self.bracketed_paste = on,
            // 1000, 1002 and 1003 ask for different amounts of pointer traffic.
            // A terminal keeps one mode, so the last one a program sets wins and
            // turning any of them off returns the pointer to the terminal.
            1000 => {
                self.mouse_mode = if on { MouseMode::Normal } else { MouseMode::Off };
            }
            1002 => {
                self.mouse_mode = if on { MouseMode::ButtonEvent } else { MouseMode::Off };
            }
            1003 => {
                self.mouse_mode = if on { MouseMode::AnyEvent } else { MouseMode::Off };
            }
            // 1006 only changes how the numbers are written, never which events
            // arrive, so it is recorded on its own.
            1006 => self.mouse_sgr = on,
            7 => self.wrap_enabled = on,
            25 => self.cursor_visible = on,
            47 | 1047 => self.alt_screen(on),
            1049 => {
                if on {
                    self.save_cursor();
                }
                self.alt_screen(on);
                if !on {
                    self.restore_cursor();
                }
            }
            _ => self.ignore(&format!("CSI ?{}{}", mode, if on { 'h' } else { 'l' })),
        }
    }

    fn ansi_mode(&mut self, mode: u16, on: bool) {
        match mode {
            4 => self.insert_mode = on,
            _ => self.ignore(&format!("CSI {}{}", mode, if on { 'h' } else { 'l' })),
        }
    }

    /// The alternate screen: the program gets a blank grid and the shell's
    /// scrollback is untouched while it is up. Nothing is reflowed either way.
    fn alt_screen(&mut self, on: bool) {
        match (on, self.alt.is_some()) {
            (true, false) => {
                let blank = (0..self.rows).map(|_| Row::blank(self.cols)).collect();
                let main = std::mem::replace(&mut self.lines, blank);
                self.alt = Some(main);
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            (false, true) => {
                if let Some(main) = self.alt.take() {
                    self.lines = main;
                }
                self.cursor_row = self.cursor_row.min(self.rows - 1);
                self.cursor_col = self.cursor_col.min(self.cols - 1);
                self.wrap_pending = false;
            }
            _ => {}
        }
    }

    fn reset_all(&mut self) {
        let cell = super::Cell::default();
        for r in 0..self.rows {
            for c in self.lines[r].cells.iter_mut() {
                *c = cell;
            }
        }
        self.scrollback.clear();
        self.alt = None;
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.wrap_pending = false;
        self.attrs = Attrs::default();
        self.saved = None;
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.cursor_visible = true;
        self.wrap_enabled = true;
        self.insert_mode = false;
        self.app_cursor = false;
        self.osc_title.clear();
    }

    // ---- attributes ------------------------------------------------------

    fn sgr(&mut self, params: &[u16], joined: &[bool]) {
        if params.is_empty() {
            self.attrs = Attrs::default();
            return;
        }
        let mut i = 0usize;
        while i < params.len() {
            let v = params[i];
            match v {
                0 => self.attrs = Attrs::default(),
                1 => self.attrs.flags |= FLAG_BOLD,
                2 => self.attrs.flags |= FLAG_DIM,
                3 => self.attrs.flags |= FLAG_ITALIC,
                4 => self.attrs.flags |= FLAG_UNDERLINE,
                5 | 6 => self.attrs.flags |= FLAG_BLINK,
                7 => self.attrs.flags |= FLAG_REVERSE,
                8 => self.attrs.flags |= FLAG_HIDDEN,
                9 => self.attrs.flags |= FLAG_STRIKE,
                21 | 22 => self.attrs.flags &= !(FLAG_BOLD | FLAG_DIM),
                23 => self.attrs.flags &= !FLAG_ITALIC,
                24 => self.attrs.flags &= !FLAG_UNDERLINE,
                25 => self.attrs.flags &= !FLAG_BLINK,
                27 => self.attrs.flags &= !FLAG_REVERSE,
                28 => self.attrs.flags &= !FLAG_HIDDEN,
                29 => self.attrs.flags &= !FLAG_STRIKE,
                30..=37 => self.attrs.fg = (v - 30) as u32,
                38 => {
                    let (colour, used) = ext_colour(params, joined, i);
                    if let Some(c) = colour {
                        self.attrs.fg = c;
                    }
                    i += used;
                }
                39 => self.attrs.fg = DEFAULT_FG,
                40..=47 => self.attrs.bg = (v - 40) as u32,
                48 => {
                    let (colour, used) = ext_colour(params, joined, i);
                    if let Some(c) = colour {
                        self.attrs.bg = c;
                    }
                    i += used;
                }
                49 => self.attrs.bg = DEFAULT_BG,
                90..=97 => self.attrs.fg = 8 + (v - 90) as u32,
                100..=107 => self.attrs.bg = 8 + (v - 100) as u32,
                // 58 and 59 are the underline colour, which this grid does not
                // carry; consuming them keeps them out of the next cell.
                58 => {
                    let (_, used) = ext_colour(params, joined, i);
                    i += used;
                }
                59 => {}
                _ => self.ignore(&format!("SGR {v}")),
            }
            i += 1;
        }
    }
}

/// An extended colour: 5;n for a palette index, 2;r;g;b for direct colour, in
/// either the semicolon or the colon form. Returns the colour and how many
/// parameters it consumed beyond the 38 or 48 itself.
fn ext_colour(params: &[u16], joined: &[bool], i: usize) -> (Option<u32>, usize) {
    let at = |k: usize| -> Option<u16> { params.get(k).copied() };
    let is_joined = |k: usize| -> bool { joined.get(k).copied().unwrap_or(false) };
    let Some(mode) = at(i + 1) else {
        return (None, 0);
    };
    if is_joined(i + 1) {
        // Colon form: 38:5:n, 38:2:r:g:b, or 38:2::r:g:b with the colour space
        // left empty.
        let mut run: Vec<u16> = Vec::new();
        let mut k = i + 2;
        while k < params.len() && is_joined(k) {
            run.push(params[k]);
            k += 1;
        }
        let used = k - i - 1;
        match mode {
            5 => (run.first().map(|v| (*v as u32) & 0xff), used),
            2 => {
                let rgb = if run.len() >= 4 { &run[run.len() - 3..] } else { &run[..] };
                if rgb.len() == 3 {
                    (
                        Some(super::rgb(rgb[0] as u8, rgb[1] as u8, rgb[2] as u8)),
                        used,
                    )
                } else {
                    (None, used)
                }
            }
            _ => (None, used),
        }
    } else {
        match mode {
            5 => match at(i + 2) {
                Some(v) => (Some((v as u32) & 0xff), 2),
                None => (None, 1),
            },
            2 => match (at(i + 2), at(i + 3), at(i + 4)) {
                (Some(r), Some(g), Some(b)) => {
                    (Some(super::rgb(r as u8, g as u8, b as u8)), 4)
                }
                _ => (None, params.len() - i - 1),
            },
            _ => (None, 1),
        }
    }
}

/// True when a colour is a direct one rather than a palette index. The two
/// defaults are never direct colours, whatever their bits say.
pub fn is_rgb(v: u32) -> bool {
    v != DEFAULT_FG && v != DEFAULT_BG && v & RGB_TAG != 0
}

#[cfg(test)]
mod tests {
    use super::super::*;

    fn grid() -> Grid {
        Grid::new(6, 20)
    }

    #[test]
    fn a_cursor_move_lands_where_the_sequence_says() {
        let mut g = grid();
        g.feed(b"\x1b[5;10H");
        assert_eq!((g.cursor_row, g.cursor_col), (4, 9));
        g.feed(b"\x1b[99;99H");
        assert_eq!((g.cursor_row, g.cursor_col), (5, 19));
    }

    #[test]
    fn a_sequence_split_across_two_reads_is_one_sequence() {
        let mut g = grid();
        g.feed(b"\x1b[3");
        g.feed(b"1mX");
        let cell = g.line(0).unwrap()[0];
        assert_eq!(cell.ch, 'X');
        assert_eq!(cell.attrs.fg, 1);
        assert_eq!(cell.attrs.flags, 0);
    }

    #[test]
    fn a_colour_lands_on_the_cell_and_in_the_dump() {
        let mut g = grid();
        g.feed(b"\x1b[1;31mR\x1b[0mP");
        let cells = g.line(0).unwrap();
        assert_eq!(cells[0].ch, 'R');
        assert_eq!(cells[0].attrs.fg, 1);
        assert_eq!(cells[0].attrs.flags & FLAG_BOLD, FLAG_BOLD);
        assert_eq!(cells[1].attrs, Attrs::default());
        let dump = g.attrs_dump();
        assert!(dump.contains("row 0 0-0 fg=1 bg=default f=1"), "{dump}");
        assert!(dump.contains("row 0 1-19 fg=default bg=default f=0"), "{dump}");
    }

    #[test]
    fn a_direct_colour_is_its_own_bytes() {
        let mut g = grid();
        g.feed(b"\x1b[38;2;10;20;30mX");
        assert_eq!(g.line(0).unwrap()[0].attrs.fg, rgb(10, 20, 30));
        assert!(g.attrs_dump().contains("fg=#0a141e"));
        g.feed(b"\x1b[38:2::1:2:3mY");
        assert_eq!(g.line(0).unwrap()[1].attrs.fg, rgb(1, 2, 3));
        g.feed(b"\x1b[38;5;123mZ");
        assert_eq!(g.line(0).unwrap()[2].attrs.fg, 123);
    }

    #[test]
    fn erasing_takes_the_rest_of_the_line() {
        let mut g = grid();
        g.feed(b"abcdef\x1b[1;3H\x1b[K");
        assert_eq!(g.text_dump().lines().next().unwrap(), "ab");
    }

    #[test]
    fn deleting_characters_pulls_the_rest_of_the_line_left() {
        let mut g = grid();
        g.feed(b"abcdef\x1b[1;2H\x1b[2P");
        assert_eq!(g.text_dump().lines().next().unwrap(), "adef");
        g.feed(b"\x1b[1;2H\x1b[2@");
        assert_eq!(g.text_dump().lines().next().unwrap(), "a  def");
    }

    #[test]
    fn a_scroll_region_holds_a_line_feed_inside_it() {
        let mut g = grid();
        g.feed(b"one\r\ntwo\r\nthree\r\nfour");
        g.feed(b"\x1b[2;3r\x1b[3;1H\n");
        let dump = g.text_dump();
        let lines: Vec<&str> = dump.lines().collect();
        assert_eq!(lines[0], "one");
        assert_eq!(lines[1], "three");
        assert_eq!(lines[2], "");
        assert_eq!(lines[3], "four");
    }

    #[test]
    fn a_status_report_is_answered_with_the_cursor() {
        let mut g = grid();
        g.feed(b"\x1b[3;5H\x1b[6n");
        assert_eq!(g.take_reply(), b"\x1b[3;5R".to_vec());
        assert!(g.take_reply().is_empty());
        g.feed(b"\x1b[c");
        assert_eq!(g.take_reply(), b"\x1b[?6c".to_vec());
    }

    #[test]
    fn a_sequence_this_slice_does_not_know_is_swallowed_whole() {
        let mut g = grid();
        g.feed(b"a\x1b[5;9zb");
        assert_eq!(g.text_dump().lines().next().unwrap(), "ab");
        assert_eq!(g.ignored_controls, 1);
    }

    #[test]
    fn the_alternate_screen_comes_and_goes_without_touching_the_shell_s_screen() {
        let mut g = grid();
        g.feed(b"shell text");
        g.feed(b"\x1b[?1049h");
        assert_eq!(g.text_dump().lines().next().unwrap(), "");
        g.feed(b"\x1b[2;3Heditor");
        assert_eq!(g.line(1).unwrap()[2].ch, 'e');
        g.feed(b"\x1b[?1049l");
        assert_eq!(g.text_dump().lines().next().unwrap(), "shell text");
    }

    #[test]
    fn bracketed_paste_is_off_until_the_program_asks_and_off_again_when_it_stops() {
        let mut g = grid();
        assert!(!g.bracketed_paste, "a fresh grid must not wrap pastes");
        g.feed(b"\x1b[?2004h");
        assert!(g.bracketed_paste, "DECSET 2004 turns it on");
        g.feed(b"\x1b[?2004l");
        assert!(!g.bracketed_paste, "the program turned it off and the grid follows");
    }

    #[test]
    fn an_operating_system_command_never_reaches_the_screen() {
        let mut g = grid();
        g.feed(b"\x1b]0;my title\x07x");
        assert_eq!(g.osc_title, "my title");
        assert_eq!(g.text_dump().lines().next().unwrap(), "x");
        g.feed(b"\x1b]8;;https://example.invalid\x1b\\y");
        assert_eq!(g.text_dump().lines().next().unwrap(), "xy");
    }

    #[test]
    fn a_reset_puts_everything_back() {
        let mut g = grid();
        g.feed(b"\x1b[1;31m\x1b[3;4Hhello\x1b[2;3r\x1bc");
        assert_eq!(g.attrs(), Attrs::default());
        assert_eq!((g.cursor_row, g.cursor_col), (0, 0));
        assert_eq!(g.text_dump().lines().next().unwrap(), "");
        assert_eq!(g.scroll_top, 0);
        assert_eq!(g.scroll_bottom, g.rows() - 1);
    }
}
