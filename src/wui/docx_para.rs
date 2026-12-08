




















use super::draw::Cmd;
use super::input::{Event, Key};
use super::strings::Lang;
use super::text::TextEngine;
use super::theme;
use super::tree::{Button, Column, Constraints, Container, Ctx, Hit, Row, Sized, Text, TextField, TextSink, Widget};


pub const ID_INDEX: u64 = 1970;
pub const ID_TEXT: u64 = 1971;
pub const ID_APPLY: u64 = 1972;
pub const ID_CLOSE: u64 = 1973;
pub const ID_CANCEL: u64 = 1974;

const CARD_W: f32 = 520.0;
const CARD_H: f32 = 300.0;
const PAD: f32 = 16.0;
const LABEL_W: f32 = 96.0;

fn rgb(c: theme::Rgba) -> [u8; 3] {
    [c[0], c[1], c[2]]
}

fn solid(c: theme::Rgba) -> [f32; 4] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
}

fn boxed(w: impl Widget + 'static) -> Box<dyn Widget> {
    Box::new(w)
}


struct Words {
    title: &'static str,
    paragraph: &'static str,
    new_text: &'static str,
    apply: &'static str,
    cancel: &'static str,
    now_says: &'static str,
    count: &'static str,
    bad_index: &'static str,
    done: &'static str,
}

fn words(lang: Lang) -> Words {
    match lang {
        Lang::Ar => Words {
            title: "تعديل فقرة",
            paragraph: "رقم الفقرة",
            new_text: "النص الجديد",
            apply: "طبّق",
            cancel: "إلغاء",
            now_says: "الفقرة {n} تقول الآن: {text}",
            count: "الملف فيه {n} فقرة",
            bad_index: "رقم الفقرة لا بد أن يكون رقما، من 0 إلى آخر فقرة في الملف",
            done: "تم تعديل الفقرة {n}",
        },
        _ => Words {
            title: "Edit paragraph",
            paragraph: "Paragraph",
            new_text: "New text",
            apply: "Apply",
            cancel: "Cancel",
            now_says: "paragraph {n} now says: {text}",
            count: "the file has {n} paragraphs",
            bad_index: "the paragraph number has to be a number, from 0 to the last paragraph in the file",
            done: "paragraph {n} rewritten",
        },
    }
}


pub fn title(lang: Lang) -> &'static str {
    words(lang).title
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Index,
    Text,
}


pub struct Editor {
    path: String,
    lang: Lang,
    rtl: bool,
    index: TextField,
    text: TextField,
    focus: Focus,
    
    hint: String,
    hint_index: Option<usize>,
    
    count: Option<usize>,
    
    notice: String,
    notice_error: bool,
    
    dirty: bool,
    
    closed: bool,
}

impl Editor {
    
    
    pub fn open(path: &str, lang: Lang, rtl: bool) -> Editor {
        let mut index = TextField::new(ID_INDEX, 72.0, 30.0);
        index.value = "0".to_string();
        index.caret = 1;
        index.dir = crate::core::bidi::Dir::Ltr;
        index.bg = rgb(theme::BG_SUNKEN);
        index.border = rgb(theme::BORDER_SUBTLE);
        index.fg = rgb(theme::TEXT_PRIMARY);
        index.dim = rgb(theme::TEXT_SECONDARY);
        index.ring = rgb(theme::ACCENT_PRIMARY);

        let mut text = TextField::new(ID_TEXT, 300.0, 30.0);
        text.dir = if rtl { crate::core::bidi::Dir::Rtl } else { crate::core::bidi::Dir::Auto };
        text.bg = rgb(theme::BG_SUNKEN);
        text.border = rgb(theme::BORDER_SUBTLE);
        text.fg = rgb(theme::TEXT_PRIMARY);
        text.dim = rgb(theme::TEXT_SECONDARY);
        text.ring = rgb(theme::ACCENT_PRIMARY);

        let mut ed = Editor {
            path: path.to_string(),
            lang,
            rtl,
            index,
            text,
            focus: Focus::Text,
            hint: String::new(),
            hint_index: None,
            count: None,
            notice: String::new(),
            notice_error: false,
            dirty: false,
            closed: false,
        };
        ed.text.focused = true;
        ed.refresh_hint();
        ed
    }

    
    
    fn refresh_hint(&mut self) {
        let parsed: Option<usize> = self.index.value.trim().parse().ok();
        match parsed {
            Some(n) => {
                match crate::docx_edit::paragraph_text(&self.path, n) {
                    Ok(t) => {
                        self.hint = t;
                        self.hint_index = Some(n);
                        self.notice.clear();
                        self.notice_error = false;
                    }
                    Err(why) => {
                        self.hint.clear();
                        self.hint_index = None;
                        self.notice = why;
                        self.notice_error = true;
                    }
                }
                if self.count.is_none() {
                    self.count = crate::docx_edit::paragraph_count(&self.path).ok();
                }
            }
            None => {
                self.hint.clear();
                self.hint_index = None;
            }
        }
    }

    
    
    
    pub fn apply(&mut self) {
        let w = words(self.lang);
        let raw = self.index.value.trim().to_string();
        let index: usize = match raw.parse() {
            Ok(n) => n,
            Err(_) => {
                self.notice = w.bad_index.to_string();
                self.notice_error = true;
                return;
            }
        };
        let now = match crate::docx_edit::paragraph_text(&self.path, index) {
            Ok(t) => t,
            Err(why) => {
                self.notice = why;
                self.notice_error = true;
                return;
            }
        };
        match crate::docx_edit::set_paragraph_text(&self.path, index, &self.text.value, Some(&now)) {
            Ok(_note) => {
                
                
                
                self.notice = words(self.lang).done.replace("{n}", &index.to_string());
                self.notice_error = false;
                self.hint = self.text.value.clone();
                self.hint_index = Some(index);
                
                self.dirty = true;
            }
            Err(why) => {
                self.notice = why;
                self.notice_error = true;
            }
        }
    }

    
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn wants_close(&self) -> bool {
        self.closed
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    
    pub fn path(&self) -> &str {
        &self.path
    }

    
    
    pub fn handle(&mut self, event: &Event) -> bool {
        match event {
            Event::Text(c) => {
                self.type_char(*c);
                true
            }
            Event::Key { key: Key::Backspace, pressed: true } => {
                self.backspace();
                true
            }
            Event::Key { key: Key::Left, pressed: true } => {
                self.move_caret(-1);
                true
            }
            Event::Key { key: Key::Right, pressed: true } => {
                self.move_caret(1);
                true
            }
            Event::Key { key: Key::Tab, pressed: true } => {
                self.set_focus(if self.focus == Focus::Index { Focus::Text } else { Focus::Index });
                true
            }
            Event::Key { key: Key::Enter, pressed: true } => {
                self.apply();
                true
            }
            Event::Key { key: Key::Escape, pressed: true } => {
                self.closed = true;
                true
            }
            _ => false,
        }
    }

    fn set_focus(&mut self, focus: Focus) {
        self.focus = focus;
        self.index.focused = focus == Focus::Index;
        self.text.focused = focus == Focus::Text;
    }

    fn field(&mut self) -> &mut TextField {
        match self.focus {
            Focus::Index => &mut self.index,
            Focus::Text => &mut self.text,
        }
    }

    fn type_char(&mut self, c: char) {
        
        
        if self.focus == Focus::Index && !c.is_ascii_digit() {
            return;
        }
        let field = self.field();
        let mut v: Vec<char> = field.value.chars().collect();
        let at = field.caret.min(v.len());
        v.insert(at, c);
        field.value = v.into_iter().collect();
        field.caret = at + 1;
        if self.focus == Focus::Index {
            self.refresh_hint();
        }
    }

    fn backspace(&mut self) {
        let field = self.field();
        let mut v: Vec<char> = field.value.chars().collect();
        if field.caret > 0 && field.caret <= v.len() {
            v.remove(field.caret - 1);
            field.value = v.into_iter().collect();
            field.caret -= 1;
        }
        if self.focus == Focus::Index {
            self.refresh_hint();
        }
    }

    fn move_caret(&mut self, by: i32) {
        let field = self.field();
        let n = field.value.chars().count() as i32;
        field.caret = (field.caret as i32 + by).clamp(0, n) as usize;
    }

    
    pub fn click(&mut self, id: u64) -> bool {
        match id {
            ID_INDEX => {
                self.set_focus(Focus::Index);
                true
            }
            ID_TEXT => {
                self.set_focus(Focus::Text);
                true
            }
            ID_APPLY => {
                self.apply();
                true
            }
            ID_CLOSE | ID_CANCEL => {
                self.closed = true;
                true
            }
            _ => false,
        }
    }

    
    fn window(&self, w: f32, h: f32) -> Box<dyn Widget> {
        let words = words(self.lang);
        let inner = (w - 2.0 * PAD).max(80.0);
        let field_w = (inner - LABEL_W - 8.0).max(60.0);
        let mut index = TextField::new(ID_INDEX, 72.0, 30.0);
        index.value = self.index.value.clone();
        index.caret = self.index.caret;
        index.focused = self.focus == Focus::Index;
        index.dir = crate::core::bidi::Dir::Ltr;
        index.bg = self.index.bg;
        index.border = self.index.border;
        index.fg = self.index.fg;
        index.dim = self.index.dim;
        index.ring = self.index.ring;
        let mut text = TextField::new(ID_TEXT, field_w, 30.0);
        text.value = self.text.value.clone();
        text.caret = self.text.caret;
        text.focused = self.focus == Focus::Text;
        text.dir = self.text.dir;
        text.bg = self.text.bg;
        text.border = self.text.border;
        text.fg = self.text.fg;
        text.dim = self.text.dim;
        text.ring = self.text.ring;

        let hint = if self.hint.is_empty() {
            String::new()
        } else {
            words.now_says.replace("{n}", &self.index.value).replace("{text}", &self.hint)
        };
        let count = self
            .count
            .map(|n| words.count.replace("{n}", &n.to_string()))
            .unwrap_or_default();

        let label = |s: &str| {
            boxed(Sized {
                w: LABEL_W,
                h: 30.0,
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: self.rtl,
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Text::new(s, 13.0, rgb(theme::TEXT_SECONDARY)))],
                }),
            })
        };

        let mut apply = Button::new(ID_APPLY, words.apply);
        apply.bg = rgb(theme::ACCENT_PRIMARY);
        apply.fg = [255, 255, 255];
        apply.dir = if self.rtl { crate::core::bidi::Dir::Rtl } else { crate::core::bidi::Dir::Ltr };
        let mut cancel = Button::new(ID_CANCEL, words.cancel);
        cancel.bg = rgb(theme::BG_SUNKEN);
        cancel.fg = rgb(theme::TEXT_PRIMARY);
        cancel.dir = apply.dir;

        let notice_rgb = if self.notice_error {
            rgb(theme::STATE_ERROR_ON_SELECTED)
        } else {
            rgb(theme::TEXT_SECONDARY)
        };

        boxed(Sized {
            w: w.min(CARD_W),
            h: h.min(CARD_H),
            child: boxed(Hit {
                id: ID_INDEX + 100,
                child: boxed(Container {
                    ring: Some(rgb(theme::BORDER_SUBTLE)),
                    ring_alpha: 1.0,
                    color: solid(theme::BG_RAISED),
                    padding: PAD,
                    fill_h: true,
                    radius: 12.0,
                    child: boxed(Column {
                        spacing: 10.0,
                        fill_w: true,
                        children: vec![
                            boxed(Row {
                                spacing: 8.0,
                                rtl: self.rtl,
                                fill_w: true,
                                center: true,
                                children: vec![
                                    boxed(Sized {
                                        w: (inner - 24.0).max(40.0),
                                        h: 24.0,
                                        child: boxed(Row {
                                            spacing: 0.0,
                                            rtl: self.rtl,
                                            fill_w: true,
                                            center: false,
                                            children: vec![boxed(Text::new(words.title, 16.0, rgb(theme::TEXT_PRIMARY)))],
                                        }),
                                    }),
                                    boxed(Hit {
                                        id: ID_CLOSE,
                                        child: boxed(Text::ltr("\u{d7}", 16.0, rgb(theme::TEXT_SECONDARY))),
                                    }),
                                ],
                            }),
                            boxed(Text::new(&count, 12.0, rgb(theme::TEXT_SECONDARY))),
                            boxed(Row {
                                spacing: 8.0,
                                rtl: self.rtl,
                                fill_w: true,
                                center: true,
                                children: vec![label(words.paragraph), boxed(index)],
                            }),
                            boxed(Row {
                                spacing: 8.0,
                                rtl: self.rtl,
                                fill_w: true,
                                center: true,
                                children: vec![label(words.new_text), boxed(text)],
                            }),
                            boxed(Text::new(&hint, 12.0, rgb(theme::TEXT_SECONDARY))),
                            boxed(Text::new(&self.notice, 12.0, notice_rgb)),
                            boxed(Row {
                                spacing: 8.0,
                                rtl: self.rtl,
                                fill_w: true,
                                center: true,
                                children: vec![boxed(apply), boxed(cancel)],
                            }),
                        ],
                    }),
                }),
            }),
        })
    }

    
    
    
    pub fn render(
        &self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        scale: f32,
        size: (f32, f32),
    ) -> (Vec<Cmd>, Vec<(u64, (f32, f32, f32, f32))>, u32) {
        let w = CARD_W.min(size.0 - 32.0).max(200.0);
        let h = CARD_H.min(size.1 - 32.0).max(160.0);
        let card = self.window(w, h);
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut cmds = Vec::new();
        super::tree::render(
            card.as_ref(),
            &mut ctx,
            Constraints {
                max_w: w,
                max_h: h,
            },
            &mut cmds,
        );
        let fx = (size.0 - w) / 2.0;
        let fy = (size.1 - h) / 2.0;
        let mut out = Vec::with_capacity(cmds.len() + 1);
        out.push(Cmd::Rect {
            x: 0.0,
            y: 0.0,
            w: size.0,
            h: size.1,
            color: [0.0, 0.0, 0.0, 0.65],
        });
        for c in cmds {
            out.push(c.shifted(fx, fy));
        }
        let hits = ctx.hits.iter().map(|(id, (x, y, w2, h2))| (*id, (*x + fx, *y + fy, *w2, *h2))).collect();
        (out, hits, ctx.uploads)
    }
}

