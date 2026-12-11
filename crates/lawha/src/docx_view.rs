//! The docx edit surface: the document itself is the editor.
//!
//! The owner's rule for edit mode is that there is no window over the file.
//! The keyboard lands in the document, the caret sits between the characters it
//! is between, and the format's own tools are in the toolbar at the top of the
//! window. This module is that surface for a docx: it draws the paragraphs of
//! `fileconv::docx_edit`'s model, draws the caret and the selection over them, and
//! turns keys and clicks into that model's own insert, delete, style and undo.
//! The model is the part that knows how to change one run of a
//! WordprocessingML document without rewriting the rest of it; nothing here
//! touches the XML.
//!
//! Three things are worth knowing before reading the drawing code.
//!
//! The caret is a position in the model, `Pos { para, char_off }`, and its x is
//! measured, not assumed: a line records the advance of every cluster boundary
//! in it, so a caret between two Arabic letters lands where the shaper put the
//! gap and not at a guess. The table is cached by line text, so a frame after
//! the first costs one measure.
//!
//! A click is answered from the same table: the nearest boundary to the pointer
//! is the position it asked for. That is why the table is kept after painting
//! rather than thrown away with the frame.
//!
//! Everything mutable is behind `Cell`/`RefCell` because the surface is drawn as
//! a widget and the window's input path holds the same handle: one object,
//! borrowed immutably to paint and through its own cells to edit.

use sigha_raster::draw::Cmd;
use super::input::{Event, Key};
use super::strings::Lang;
use super::theme;
use super::tree::{paint_run, wrap_ranges, Constraints, Ctx, Node, Size, Widget};
use fileconv::text::bidi::Dir;
use fileconv::docx_edit::{self, DocModel, Pos, Selection, Style};

/// The toolbar's own hit ids. They live here rather than in `demo` because the
/// toolbar is the docx surface's: the format that owns the tools names them.
pub const ID_SAVE: u64 = 1980;
pub const ID_UNDO: u64 = 1981;
pub const ID_BOLD: u64 = 1982;
pub const ID_ITALIC: u64 = 1983;
pub const ID_UNDERLINE: u64 = 1984;
pub const ID_LEAVE: u64 = 1985;
pub const ID_AREA: u64 = 1986;

/// The size the document is drawn at. One size for the whole body, because the
/// lines of a paragraph share a pitch and a body that changed size as the caret
/// moved would move under the reader.
const BODY_PX: f32 = 16.0;

/// The space between two paragraphs, and the room the text keeps from the edge
/// of the page it is drawn on.
const PARA_GAP: f32 = 10.0;
const PAGE_PAD: f32 = 28.0;

/// One drawn line of one paragraph: where it is, what part of the paragraph it
/// holds, and the advance of every cluster boundary in it.
struct Line {
    para: usize,
    /// Byte range of the paragraph this line draws.
    start: usize,
    end: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// The paragraph runs right to left, so the line starts at its right edge.
    rtl: bool,
    /// `(byte offset in the paragraph, advance from the line's start)` for each
    /// cluster boundary, in the order the text runs.
    edges: Vec<(usize, f32)>,
}

struct State {
    path: String,
    lang: Lang,
    /// The window's reading order, used for a paragraph with no letters in it:
    /// an empty paragraph still has a side the caret stands on.
    rtl: bool,
    model: std::cell::RefCell<DocModel>,
    caret: std::cell::Cell<Pos>,
    /// Where the selection started, when there is one. An anchor equal to the
    /// caret is no selection at all.
    anchor: std::cell::Cell<Option<Pos>>,
    scroll: std::cell::Cell<f32>,
    /// How tall the text came out last frame, so the wheel knows where the
    /// bottom is.
    content_h: std::cell::Cell<f32>,
    /// The lines of the last frame, in the order they were drawn.
    lines: std::cell::RefCell<Vec<Line>>,
    /// The rectangle the surface was drawn in, so a pointer can be told whether
    /// it is over the document or over something else.
    rect: std::cell::Cell<(f32, f32, f32, f32)>,
    /// The advance of every cluster boundary of a line, by line text, so a
    /// frame that draws the same lines again does not shape them again.
    widths: std::cell::RefCell<std::collections::HashMap<(u32, String), std::rc::Rc<Vec<f32>>>>,
    notice: std::cell::RefCell<String>,
    notice_bad: std::cell::Cell<bool>,
    dirty: std::cell::Cell<bool>,
    closed: std::cell::Cell<bool>,
    save_asked: std::cell::Cell<bool>,
}

/// Which way a document runs: the first paragraph that holds a strong
/// character decides, by the same rule each paragraph is laid out by. A
/// document with no text at all has no answer of its own, and only then is the
/// window's direction used - the window's language is not the document's.
pub fn document_rtl<'a>(texts: impl Iterator<Item = &'a str>, fallback: bool) -> bool {
    for text in texts {
        match fileconv::text::bidi::strong_dir(text) {
            Some(Dir::Rtl) => return true,
            Some(_) => return false,
            None => {}
        }
    }
    fallback
}

/// A handle to one document's edit surface. Cheap to clone: the clone is the
/// same surface, which is what lets the paint path and the input path hold it
/// at once.
#[derive(Clone)]
pub struct DocxView {
    inner: std::rc::Rc<State>,
}

impl DocxView {
    /// Open a document for editing. The failure is the model's own sentence,
    /// which names the file and what about it could not be read.
    ///
    /// `fallback_rtl` is the window's direction, and it is used only for a
    /// document that says nothing itself: one with no paragraph holding a
    /// strong character. A document with text of its own is laid out the way
    /// its own text runs, whatever language the window is in.
    pub fn open(path: &str, lang: Lang, fallback_rtl: bool) -> Result<DocxView, String> {
        let model = docx_edit::open_model(path)?;
        let rtl = document_rtl(model.paragraphs.iter().map(|p| p.text.as_str()), fallback_rtl);
        Ok(DocxView {
            inner: std::rc::Rc::new(State {
                path: path.to_string(),
                lang,
                rtl,
                model: std::cell::RefCell::new(model),
                caret: std::cell::Cell::new(Pos { para: 0, char_off: 0 }),
                anchor: std::cell::Cell::new(None),
                scroll: std::cell::Cell::new(0.0),
                content_h: std::cell::Cell::new(0.0),
                lines: std::cell::RefCell::new(Vec::new()),
                rect: std::cell::Cell::new((0.0, 0.0, 0.0, 0.0)),
                widths: std::cell::RefCell::new(std::collections::HashMap::new()),
                notice: std::cell::RefCell::new(String::new()),
                notice_bad: std::cell::Cell::new(false),
                dirty: std::cell::Cell::new(false),
                closed: std::cell::Cell::new(false),
                save_asked: std::cell::Cell::new(false),
            }),
        })
    }

    pub fn path(&self) -> &str {
        &self.inner.path
    }

    pub fn dirty(&self) -> bool {
        self.inner.dirty.get()
    }

    pub fn notice(&self) -> String {
        self.inner.notice.borrow().clone()
    }

    pub fn notice_is_error(&self) -> bool {
        self.inner.notice_bad.get()
    }

    pub fn wants_close(&self) -> bool {
        self.inner.closed.get()
    }

    pub fn close(&self) {
        self.inner.closed.set(true);
    }

    /// Stay open: the window asked to leave the document, and the surface keeps
    /// what has not been written yet so that coming back to it comes back to
    /// the same text.
    pub fn stay(&self) {
        self.inner.closed.set(false);
    }

    pub fn caret(&self) -> Pos {
        self.inner.caret.get()
    }

    pub fn paragraph_count(&self) -> usize {
        self.inner.model.borrow().paragraphs.len()
    }

    /// What the document says now, one line per paragraph. The window shows the
    /// model, and a test asks the same question of the same place.
    pub fn text(&self) -> String {
        let model = self.inner.model.borrow();
        let mut out = String::new();
        for (i, p) in model.paragraphs.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&p.text);
        }
        out
    }

    /// The style at the caret, which is what the toolbar's three toggles show.
    pub fn caret_style(&self) -> Style {
        let model = self.inner.model.borrow();
        docx_edit::char_style_at(&model, self.inner.caret.get()).unwrap_or_default()
    }

    /// Whether the surface was asked to save since the window last asked.
    /// Ctrl+S inside the document sets it; the window owns the file, so the
    /// window is what writes.
    pub fn take_save_request(&self) -> bool {
        self.inner.save_asked.replace(false)
    }

    fn say(&self, words: String, bad: bool) {
        *self.inner.notice.borrow_mut() = words;
        self.inner.notice_bad.set(bad);
    }

    /// Report a refusal in the window's language. The model's sentences end in
    /// the code it refused with, and the code is what gets translated: the
    /// sentence around it is English and the window's language may not be.
    fn failed(&self, why: String) {
        for code in [
            "edit_refusal_cross_run",
            "edit_refusal_mid_cluster",
            "edit_refusal_empty_selection",
            "edit_refusal_no_run",
            "edit_refusal_no_run_properties",
            "edit_refusal_run_content",
            "edit_refusal_position_missing",
        ] {
            if why.contains(code) {
                let t = super::strings::s(self.inner.lang);
                let words = match code {
                    "edit_refusal_empty_selection" => t.edit_select_first,
                    "edit_refusal_position_missing" => t.edit_refused_position,
                    _ => t.edit_refused,
                };
                self.say(words.to_string(), true);
                return;
            }
        }
        self.say(why, true);
    }

    /// Write the document. The model checks the archive before it writes: every
    /// other part has to come out byte for byte as it went in, and the file has
    /// to keep the number of paragraphs it had. A save that fails changes
    /// nothing on disk and says why.
    pub fn save(&self) -> Result<String, String> {
        let note = {
            let model = self.inner.model.borrow();
            docx_edit::save(&model)
        };
        match note {
            Ok(note) => {
                self.inner.dirty.set(false);
                let t = super::strings::s(self.inner.lang);
                self.say(t.edit_saved.to_string(), false);
                Ok(note)
            }
            Err(why) => {
                self.failed(why.clone());
                Err(why)
            }
        }
    }

    pub fn undo(&self) {
        let undone = {
            let mut model = self.inner.model.borrow_mut();
            let done = model.undo();
            if done {
                self.clamp_caret(&model);
            }
            done
        };
        if undone {
            self.inner.dirty.set(true);
            self.say(String::new(), false);
        } else {
            let t = super::strings::s(self.inner.lang);
            self.say(t.edit_nothing_to_undo.to_string(), false);
        }
    }

    fn clamp_caret(&self, model: &DocModel) {
        let at = self.inner.caret.get();
        let para = at.para.min(model.paragraphs.len().saturating_sub(1));
        let len = model.paragraphs.get(para).map(|p| p.text.chars().count()).unwrap_or(0);
        self.inner.caret.set(Pos { para, char_off: at.char_off.min(len) });
        if let Some(anchor) = self.inner.anchor.get() {
            let a_para = anchor.para.min(model.paragraphs.len().saturating_sub(1));
            let a_len = model.paragraphs.get(a_para).map(|p| p.text.chars().count()).unwrap_or(0);
            self.inner.anchor.set(Some(Pos { para: a_para, char_off: anchor.char_off.min(a_len) }));
        }
    }

    /// The selection, when the anchor and the caret name different places.
    fn selection(&self) -> Option<Selection> {
        let anchor = self.inner.anchor.get()?;
        let head = self.inner.caret.get();
        if anchor == head {
            return None;
        }
        Some(Selection { anchor, head })
    }

    fn move_to(&self, at: Pos, extend: bool) {
        if extend {
            if self.inner.anchor.get().is_none() {
                self.inner.anchor.set(Some(self.inner.caret.get()));
            }
        } else {
            self.inner.anchor.set(None);
        }
        self.inner.caret.set(at);
        self.follow_caret();
    }

    /// The characters of a paragraph, because every caret step is a step over
    /// characters and not over bytes.
    fn chars_of(&self, para: usize) -> Vec<char> {
        let model = self.inner.model.borrow();
        model.paragraphs.get(para).map(|p| p.text.chars().collect()).unwrap_or_default()
    }

    fn step_left(&self, at: Pos) -> Pos {
        if at.char_off > 0 {
            let text: String = self.chars_of(at.para).into_iter().collect();
            let mut i = at.char_off - 1;
            while i > 0 && !docx_edit::is_cluster_start(&text, i) {
                i -= 1;
            }
            return Pos { para: at.para, char_off: i };
        }
        if at.para > 0 {
            let prev = at.para - 1;
            let len = self.chars_of(prev).len();
            return Pos { para: prev, char_off: len };
        }
        at
    }

    fn step_right(&self, at: Pos) -> Pos {
        let chars = self.chars_of(at.para);
        if at.char_off < chars.len() {
            let text: String = chars.iter().collect();
            let mut i = at.char_off + 1;
            while i < chars.len() && !docx_edit::is_cluster_start(&text, i) {
                i += 1;
            }
            return Pos { para: at.para, char_off: i };
        }
        if at.para + 1 < self.paragraph_count() {
            return Pos { para: at.para + 1, char_off: 0 };
        }
        at
    }

    /// Type at the caret. A selection is replaced, which is what a selection is
    /// for; a keystroke with nothing selected inserts and the caret moves one
    /// character for each character that went in.
    fn type_char(&self, c: char) {
        self.replace_selection();
        let at = self.inner.caret.get();
        let mut buf = [0u8; 4];
        let s = c.encode_utf8(&mut buf);
        let result = {
            let mut model = self.inner.model.borrow_mut();
            docx_edit::insert_text(&mut model, at, s)
        };
        match result {
            Ok(()) => {
                self.inner.caret.set(Pos { para: at.para, char_off: at.char_off + 1 });
                self.inner.anchor.set(None);
                self.inner.dirty.set(true);
                self.say(String::new(), false);
                self.follow_caret();
            }
            Err(why) => self.failed(why),
        }
    }

    fn backspace(&self) {
        if self.replace_selection() {
            return;
        }
        let at = self.inner.caret.get();
        if at.char_off == 0 {
            let t = super::strings::s(self.inner.lang);
            self.say(t.edit_no_paragraph_join.to_string(), true);
            return;
        }
        let to = self.step_left(at);
        self.delete_between(to, at);
    }

    fn delete_forward(&self) {
        if self.replace_selection() {
            return;
        }
        let at = self.inner.caret.get();
        let chars = self.chars_of(at.para);
        if at.char_off >= chars.len() {
            let t = super::strings::s(self.inner.lang);
            self.say(t.edit_no_paragraph_join.to_string(), true);
            return;
        }
        let to = self.step_right(at);
        self.delete_between(at, to);
    }

    /// Delete the selection if there is one, and say whether there was.
    fn replace_selection(&self) -> bool {
        let Some(sel) = self.selection() else { return false };
        let (lo, hi) = order(sel.anchor, sel.head);
        self.delete_between(lo, hi);
        true
    }

    fn delete_between(&self, lo: Pos, hi: Pos) {
        let result = {
            let mut model = self.inner.model.borrow_mut();
            docx_edit::delete_range(&mut model, lo, hi)
        };
        match result {
            Ok(()) => {
                self.inner.caret.set(lo);
                self.inner.anchor.set(None);
                self.inner.dirty.set(true);
                self.say(String::new(), false);
                self.follow_caret();
            }
            Err(why) => self.failed(why),
        }
    }

    fn style(&self, which: char, on: bool) {
        let Some(sel) = self.selection() else {
            let t = super::strings::s(self.inner.lang);
            self.say(t.edit_select_first.to_string(), true);
            return;
        };
        let mut style = Style::default();
        match which {
            'b' => style.bold = true,
            'i' => style.italic = true,
            'u' => style.underline = true,
            _ => return,
        }
        let result = {
            let mut model = self.inner.model.borrow_mut();
            docx_edit::set_style(&mut model, sel, style, on)
        };
        match result {
            Ok(()) => {
                self.inner.dirty.set(true);
                self.say(String::new(), false);
            }
            Err(why) => self.failed(why),
        }
    }

    /// The toolbar's press, by the id the button carries.
    pub fn press_button(&self, id: u64) -> bool {
        let style = self.caret_style();
        match id {
            ID_SAVE => {
                self.inner.save_asked.set(true);
                true
            }
            ID_UNDO => {
                self.undo();
                true
            }
            ID_BOLD => {
                self.style('b', !style.bold);
                true
            }
            ID_ITALIC => {
                self.style('i', !style.italic);
                true
            }
            ID_UNDERLINE => {
                self.style('u', !style.underline);
                true
            }
            ID_LEAVE => {
                self.close();
                true
            }
            _ => false,
        }
    }

    /// The window's keyboard, routed here first while a document is being
    /// edited. Returns whether the surface took the event.
    pub fn handle(&self, event: &Event, ctrl: bool, shift: bool) -> bool {
        let at = self.inner.caret.get();
        match event {
            Event::Text(c) => {
                if ctrl {
                    match c.to_ascii_lowercase() {
                        's' => {
                            self.inner.save_asked.set(true);
                            return true;
                        }
                        'z' => {
                            self.undo();
                            return true;
                        }
                        'b' => {
                            self.style('b', !self.caret_style().bold);
                            return true;
                        }
                        'i' => {
                            self.style('i', !self.caret_style().italic);
                            return true;
                        }
                        'u' => {
                            self.style('u', !self.caret_style().underline);
                            return true;
                        }
                        _ => return false,
                    }
                }
                self.type_char(*c);
                true
            }
            Event::Key { key: Key::Backspace, pressed: true } => {
                self.backspace();
                true
            }
            Event::Key { key: Key::Delete, pressed: true } => {
                self.delete_forward();
                true
            }
            Event::Key { key: Key::Left, pressed: true } => {
                self.move_to(self.step_left(at), shift);
                true
            }
            Event::Key { key: Key::Right, pressed: true } => {
                self.move_to(self.step_right(at), shift);
                true
            }
            Event::Key { key: Key::Up, pressed: true } => {
                let to = if at.para > 0 {
                    let prev = at.para - 1;
                    let len = self.chars_of(prev).len();
                    Pos { para: prev, char_off: at.char_off.min(len) }
                } else {
                    Pos { para: at.para, char_off: 0 }
                };
                self.move_to(to, shift);
                true
            }
            Event::Key { key: Key::Down, pressed: true } => {
                let to = if at.para + 1 < self.paragraph_count() {
                    let next = at.para + 1;
                    let len = self.chars_of(next).len();
                    Pos { para: next, char_off: at.char_off.min(len) }
                } else {
                    let len = self.chars_of(at.para).len();
                    Pos { para: at.para, char_off: len }
                };
                self.move_to(to, shift);
                true
            }
            Event::Key { key: Key::Home, pressed: true } => {
                self.move_to(Pos { para: at.para, char_off: 0 }, shift);
                true
            }
            Event::Key { key: Key::End, pressed: true } => {
                let len = self.chars_of(at.para).len();
                self.move_to(Pos { para: at.para, char_off: len }, shift);
                true
            }
            Event::Key { key: Key::Enter, pressed: true } => {
                let t = super::strings::s(self.inner.lang);
                self.say(t.edit_no_paragraph_join.to_string(), true);
                true
            }
            Event::Key { key: Key::Escape, pressed: true } => {
                self.close();
                true
            }
            _ => false,
        }
    }

    /// The rectangle the surface was drawn in last frame.
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        self.inner.rect.get()
    }

    pub fn over(&self, x: f32, y: f32) -> bool {
        let (rx, ry, rw, rh) = self.inner.rect.get();
        rw > 0.0 && x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
    }

    /// A press inside the document: the nearest cluster boundary to the pointer
    /// is the position it asked for. Shift extends the selection from wherever
    /// it already started.
    pub fn press(&self, x: f32, y: f32, shift: bool) -> bool {
        let target = {
            let lines = self.inner.lines.borrow();
            let Some(line) = lines.iter().find(|l| y >= l.y && y <= l.y + l.h) else { return false };
            let want = if line.rtl { line.x + line.w - x } else { x - line.x };
            let mut chosen: Option<(usize, f32)> = None;
            for (byte, adv) in &line.edges {
                let d = (adv - want).abs();
                if chosen.map(|(_, best)| d < best).unwrap_or(true) {
                    chosen = Some((*byte, d));
                }
            }
            let byte = chosen.map(|(b, _)| b).unwrap_or(line.end);
            let chars = self.chars_of(line.para);
            Some(Pos { para: line.para, char_off: chars_before(&chars, byte) })
        };
        let Some(at) = target else { return false };
        self.move_to(at, shift);
        true
    }

    pub fn wheel(&self, dy: f32) -> bool {
        let (_, _, _, rh) = self.inner.rect.get();
        let max = (self.inner.content_h.get() - rh).max(0.0);
        let next = (self.inner.scroll.get() - dy * 48.0).clamp(0.0, max);
        self.inner.scroll.set(next);
        true
    }

    /// Scroll so the caret is on the page. Called after every move: a caret
    /// walked off the bottom of the window is a caret the person cannot see.
    fn follow_caret(&self) {
        let (_, ry, _, rh) = self.inner.rect.get();
        if rh <= 0.0 {
            return;
        }
        let at = self.inner.caret.get();
        let band = {
            let lines = self.inner.lines.borrow();
            lines
                .iter()
                .filter(|l| l.para == at.para)
                .fold(None::<(f32, f32)>, |acc, l| match acc {
                    None => Some((l.y, l.y + l.h)),
                    Some((top, bottom)) => Some((top.min(l.y), bottom.max(l.y + l.h))),
                })
        };
        let Some((top, bottom)) = band else { return };
        let scroll = self.inner.scroll.get();
        let page_top = ry - scroll;
        let page_bottom = page_top + rh;
        if top < page_top + PAGE_PAD {
            self.inner.scroll.set((scroll - (page_top + PAGE_PAD - top)).max(0.0));
        } else if bottom > page_bottom - PARA_GAP {
            self.inner.scroll.set(scroll + (bottom - page_bottom + PARA_GAP));
        }
    }
}

/// The pitch every line of one paragraph stands on. The paragraph is the unit
/// because the lines of a paragraph share a pitch: a height taken from each
/// line on its own sets an Arabic line and the Latin line under it on two
/// pitches, and at 16px those are 27.248 and 18.398.
fn paragraph_pitch(engine: &crate::text::TextEngine, text: &str, px: f32) -> f32 {
    engine.line_height(text, px)
}

impl Widget for DocxView {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size { w: c.max_w, h: c.max_h },
            children: Vec::new(),
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (w, h) = (node.size.w, node.size.h);
        self.inner.rect.set((origin.0, origin.1, w, h));
        out.push(Cmd::Rect {
            x: origin.0,
            y: origin.1,
            w,
            h,
            color: solid(theme::BG_RAISED),
        });
        let prev = ctx.clip_to((origin.0, origin.1, w, h));

        let px = BODY_PX;
        let max_w = (w - 2.0 * PAGE_PAD).max(40.0);
        let scroll = self.inner.scroll.get();
        let model = self.inner.model.borrow();
        let mut lines: Vec<Line> = Vec::new();
        let mut y = origin.1 + PAGE_PAD - scroll;

        for (pi, para) in model.paragraphs.iter().enumerate() {
            let text = &para.text;
            // The paragraph's direction is P2's answer, which is what the
            // letters below are ordered by. An empty paragraph has no strong
            // character to decide with, so it takes the document's own.
            let rtl = if text.trim().is_empty() {
                self.inner.rtl
            } else {
                matches!(fileconv::text::bidi::paragraph_dir(text), Dir::Rtl)
            };
            let dir = if rtl { Dir::Rtl } else { Dir::Ltr };
            let ranges: Vec<(usize, usize)> = if text.is_empty() {
                vec![(0, 0)]
            } else {
                wrap_ranges(ctx, text, px, Dir::Auto, max_w)
            };
            // One pitch for the whole paragraph. A height taken from each line
            // on its own sets the lines of one paragraph on two pitches: at
            // 16px an Arabic line stands 27.248 tall and a Latin line 18.398,
            // so a paragraph that opens in Arabic and runs on in Latin goes
            // 27.248 then 18.398 down the page.
            let pitch = paragraph_pitch(ctx.engine, text, px);
            for (s, e) in ranges {
                let line_text = &text[s..e];
                let (lw, _) = ctx.engine.measure(line_text, Dir::Auto, px, ctx.scale);
                let lh = pitch;
                let lx = if rtl { origin.0 + w - PAGE_PAD - lw } else { origin.0 + PAGE_PAD };
                if y + lh >= origin.1 - PAGE_PAD && y <= origin.1 + h + PAGE_PAD {
                    let ascent = ctx.engine.ascent(line_text, px);
                    paint_run(ctx, line_text, Dir::Auto, px, ascent, rgb(theme::TEXT_PRIMARY), (lx, y), out);
                    let edges = self.edges(ctx, line_text, px, s, dir);
                    lines.push(Line { para: pi, start: s, end: e, x: lx, y, w: lw, h: lh, rtl, edges });
                }
                y += lh;
            }
            y += PARA_GAP;
        }
        self.inner.content_h.set((y + scroll - origin.1).max(0.0));

        self.paint_selection(&lines, out);
        self.paint_caret(&lines, out);
        self.inner.lines.replace(lines);
        ctx.clip = prev;
    }
}

impl DocxView {
    /// The advance of every cluster boundary of one line, cached by the line's
    /// own text: a frame that draws the same line again asks for the same
    /// numbers, and shaping a line once is what makes a caret cheap.
    fn edges(&self, ctx: &mut Ctx, line: &str, px: f32, base: usize, dir: Dir) -> Vec<(usize, f32)> {
        let key = ((px * 4.0) as u32, format!("{}{}", dir_key(dir), line));
        let starts = crate::tree::cluster_starts(line);
        let widths = {
            let mut cache = self.inner.widths.borrow_mut();
            cache
                .entry(key)
                .or_insert_with(|| {
                    let mut out: Vec<f32> = Vec::with_capacity(starts.len() + 1);
                    for b in &starts {
                        out.push(ctx.engine.measure(&line[..*b], dir, px, ctx.scale).0);
                    }
                    out.push(ctx.engine.measure(line, dir, px, ctx.scale).0);
                    std::rc::Rc::new(out)
                })
                .clone()
        };
        let mut edges: Vec<(usize, f32)> = Vec::with_capacity(starts.len() + 1);
        for (i, b) in starts.iter().enumerate() {
            edges.push((base + *b, widths.get(i).copied().unwrap_or(0.0)));
        }
        edges.push((base + line.len(), widths.last().copied().unwrap_or(0.0)));
        edges
    }

    fn paint_selection(&self, lines: &[Line], out: &mut Vec<Cmd>) {
        let Some(sel) = self.selection() else { return };
        let (lo, hi) = order(sel.anchor, sel.head);
        let model = self.inner.model.borrow();
        for line in lines {
            let Some(para) = model.paragraphs.get(line.para) else { continue };
            if line.para < lo.para || line.para > hi.para {
                continue;
            }
            let lo_byte = if line.para == lo.para { byte_at(&para.text, lo.char_off) } else { 0 };
            let hi_byte = if line.para == hi.para {
                byte_at(&para.text, hi.char_off)
            } else {
                para.text.len()
            };
            let from = lo_byte.max(line.start);
            let to = hi_byte.min(line.end);
            if from >= to {
                continue;
            }
            let (x0, x1) = (edge_x(line, from), edge_x(line, to));
            let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
            out.push(Cmd::Rect {
                x: a,
                y: line.y,
                w: (b - a).max(1.0),
                h: line.h,
                color: wash(theme::ACCENT_WASH),
            });
        }
    }

    fn paint_caret(&self, lines: &[Line], out: &mut Vec<Cmd>) {
        let at = self.inner.caret.get();
        let model = self.inner.model.borrow();
        let Some(para) = model.paragraphs.get(at.para) else { return };
        let byte = byte_at(&para.text, at.char_off);
        let Some(line) = caret_line(lines, at.para, byte) else { return };
        let (_, ry, _, rh) = self.inner.rect.get();
        if line.y + line.h < ry || line.y > ry + rh {
            return;
        }
        let x = edge_x(line, byte);
        out.push(Cmd::Rect {
            x: x - 0.75,
            y: line.y,
            w: 1.5,
            h: line.h,
            color: solid(theme::ACCENT_PRIMARY),
        });
    }
}

/// The undo arrow, drawn rather than typed. A glyph for it is a glyph the face
/// may not have, and a toolbar button that draws nothing is a button a person
/// presses and hears nothing back from; three bars are three bars in every face.
pub struct UndoIcon {
    pub rgb: [u8; 3],
}

impl Widget for UndoIcon {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size { w: 16.0f32.min(c.max_w), h: 16.0f32.min(c.max_h) },
            children: Vec::new(),
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        let color = solid_ink(self.rgb);
        let t = 1.75;
        let mid = y + h * 0.5;
        // The arrow's shaft, its head, and the two bars that make the head.
        out.push(Cmd::Rect { x: x + w * 0.12, y: mid - t * 0.5, w: w * 0.76, h: t, color });
        out.push(Cmd::Rect { x: x + w * 0.12, y: mid - h * 0.28, w: t, h: h * 0.56, color });
        out.push(Cmd::Rect { x: x + w * 0.12, y: mid - h * 0.28, w: w * 0.30, h: t, color });
        out.push(Cmd::Rect { x: x + w * 0.12, y: mid + h * 0.28 - t, w: w * 0.30, h: t, color });
    }
}

fn solid_ink(rgb: [u8; 3]) -> [f32; 4] {
    [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, 1.0]
}

fn order(a: Pos, b: Pos) -> (Pos, Pos) {
    if (a.para, a.char_off) <= (b.para, b.char_off) {
        (a, b)
    } else {
        (b, a)
    }
}

fn dir_key(dir: Dir) -> u8 {
    match dir {
        Dir::Ltr => 0,
        Dir::Rtl => 1,
        Dir::Auto => 2,
    }
}

/// The line of a paragraph the caret stands on: the first line that ends after
/// the caret, so a caret at the end of a wrapped line stays on that line, and
/// the last line when the caret is at the end of the paragraph.
fn caret_line(lines: &[Line], para: usize, byte: usize) -> Option<&Line> {
    let mut last: Option<&Line> = None;
    for line in lines.iter().filter(|l| l.para == para) {
        if byte < line.end {
            return Some(line);
        }
        last = Some(line);
    }
    last
}

/// Where a byte offset inside a line falls on the x axis. The line records the
/// advance of each of its boundaries, so this is a lookup and not a measure.
fn edge_x(line: &Line, byte: usize) -> f32 {
    let mut chosen = line.edges.first().map(|(_, a)| *a).unwrap_or(0.0);
    for (b, adv) in &line.edges {
        if *b <= byte {
            chosen = *adv;
        } else {
            break;
        }
    }
    if line.rtl {
        line.x + line.w - chosen
    } else {
        line.x + chosen
    }
}

/// How many characters of a paragraph come before a byte offset.
fn chars_before(chars: &[char], byte: usize) -> usize {
    let mut n = 0usize;
    let mut at = 0usize;
    for c in chars {
        if at >= byte {
            break;
        }
        at += c.len_utf8();
        n += 1;
    }
    n
}

fn byte_at(text: &str, char_off: usize) -> usize {
    text.char_indices().nth(char_off).map(|(i, _)| i).unwrap_or(text.len())
}

fn rgb(c: theme::Rgba) -> [u8; 3] {
    [c[0], c[1], c[2]]
}

fn solid(c: theme::Rgba) -> [f32; 4] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
}

/// A wash is the same colour at the alpha the theme gives it, lifted enough to
/// see on the page and still leave the text under it readable.
fn wash(c: theme::Rgba) -> [f32; 4] {
    let a = (c[3] as f32 / 255.0) * 3.0;
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, a.min(1.0)]
}

#[cfg(test)]
mod direction_tests {
    use super::*;

    // The window's language is not the document's direction. An Arabic window
    // holds a Latin document and an English window holds an Arabic one; neither
    // window moves the page.
    #[test]
    fn a_document_is_laid_out_the_way_its_own_text_runs() {
        let latin = ["Quarterly report", "Second paragraph"];
        let arabic = ["تقرير ربع سنوي", "فقرة ثانية"];
        assert!(
            !document_rtl(latin.iter().copied(), true),
            "an Arabic window turned a Latin page around"
        );
        assert!(
            document_rtl(arabic.iter().copied(), false),
            "an English window turned an Arabic page around"
        );
    }

    // A document that says nothing has no direction of its own, and only then
    // does the window's answer stand in.
    #[test]
    fn a_document_with_no_text_takes_the_windows_answer() {
        let empty = ["", "   "];
        assert!(document_rtl(empty.iter().copied(), true));
        assert!(!document_rtl(empty.iter().copied(), false));
    }

    // A page number before the text is not a direction: the first paragraph
    // that holds a strong character decides, which is how the paragraphs
    // themselves are laid out.
    #[test]
    fn a_page_number_before_the_text_does_not_decide_the_document() {
        let doc = ["12", "2026", "تقرير ربع سنوي"];
        assert!(document_rtl(doc.iter().copied(), false));
    }
}

#[cfg(test)]
mod pitch_tests {
    use super::*;
    use crate::text::{Font, Fonts, TextEngine};

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    // The lines of a paragraph share one pitch, and the pitch is the taller of
    // the faces the paragraph is drawn with. Taking it from each line on its
    // own sets an Arabic line and the Latin line under it on two pitches: at
    // 16px, 27.248 against 18.398.
    #[test]
    fn a_paragraph_stands_on_one_pitch_whatever_its_lines_hold() {
        let e = engine();
        let latin = paragraph_pitch(&e, "report report", BODY_PX);
        let arabic = paragraph_pitch(&e, "\u{62a}\u{642}\u{631}\u{64a}\u{631} report report", BODY_PX);

        assert!((latin - 18.398).abs() < 0.01, "a Latin paragraph is {latin} tall at 16px");
        assert!((arabic - 27.248).abs() < 0.01, "a paragraph holding Arabic is {arabic} tall at 16px");
        assert!(
            arabic > latin,
            "the paragraph with Arabic in it is not the taller one: {arabic} against {latin}"
        );
    }
}

