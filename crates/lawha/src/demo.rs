use sigha_raster::draw::{rgba, Cmd};
use super::fs_tree::{Disclosure, Tree as FsTree};
use super::input::{Event, Key, MouseButton};
use super::text::TextEngine;
use super::session::Session;
use super::theme;
use super::tree::{
    Button, Column, EllipsisSide, Mark, Constraints, Container, Ctx, FileIcon, Fill,
    Gap, Hit, Inset, MinBox, Row, ScrollColumn, Shadow, Sized, Text, TextField, TextSink,
    Widget, Wrap,
};
use super::tree::{Dropdown, OptionRow};

const fn rgb_of(c: theme::Rgba) -> [u8; 3] {
    [c[0], c[1], c[2]]
}

const fn solid(c: theme::Rgba) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

const SIDEBAR_TITLE_H: f32 = 36.0;
const SIDEBAR_MAX: f32 = 320.0;
const SIDEBAR_MIN: f32 = 220.0;

const TOPBAR_H: f32 = 30.0;

/// The bar across the top of the window: the mark and the name on the left, the
/// open file's name in the middle, and the window's own controls on the right.
/// The window draws it for itself, so it lives in window coordinates while the
/// content is laid out in what is left below it.
const BAR_H: f32 = TOPBAR_H;

/// The bar's height at rest in compact mode: the bar does not leave the window,
/// it collapses to a strip that the pointer brings back. The number is ours -
/// the reference gives the bar its own background, outline and shadow at rest,
/// which is a bar that floats, but the separation it collapses to is a token of
/// its own that is not in the files this was built from, so this is our pick and
/// it is the one thing here to argue about.
const COMPACT_STRIP_H: f32 = 5.0;
const ID_BAR: u64 = 70000;
const ID_BAR_SETTINGS: u64 = 70001;
const ID_BAR_MIN: u64 = 70003;
const ID_BAR_MAX: u64 = 70004;
const ID_BAR_CLOSE: u64 = 70005;

/// What a press on the bar asked the window to do. The bar cannot do any of it
/// itself: the handle to the window lives in the run loop, so the press is
/// recorded here and the loop takes it after the event has been handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinAction {
    Close,
    Minimize,
    Maximize,
}

const ACTIVITY_W: f32 = 48.0;

const TAB_ROW_H: f32 = 40.0;
const TAB_ROW_H_SMALL: f32 = 32.0;

const EDGE_REVEAL: f32 = 8.0;
const ROW_H: f32 = 40.0;

const ROW_RADIUS: f32 = 12.0;

const ROW_EDGE_INSET: f32 = 12.0;
const ROW_EDGE_H: f32 = 16.0;

const FOOTER_H: f32 = 41.0;

const TOOLBAR_H: f32 = 40.0;

const STATUS_LINE_H: f32 = 24.0;
const ROW_STEP: f32 = 48.0;

const PREVIEW_STEP: f32 = 40.0;

const ROW_WORD_W: f32 = 76.0;

const ID_ACTION: u64 = 1;
const ID_OCR: u64 = 2;
const ID_TREE: u64 = 5;
const ID_HOME: u64 = 6;
const ID_BROWSE: u64 = 7;
const ID_BROWSE_TAB: u64 = 8;
const ID_PATH: u64 = 9;
const ID_BROWSE_ADD: u64 = 11;
const ID_BROWSE_UP: u64 = 12;

const ID_SEC_TABS: u64 = 14;
const ID_SEC_FILES: u64 = 15;

const FILE_ROW_CAP: u64 = 1000;
const REMOVE_CAP: u64 = 1000;
const TAB_CAP: u64 = 200;
const TABCLOSE_CAP: u64 = 200;
const BROWSE_ROW_CAP: u64 = 2000;
const LANG_ROW_CAP: u64 = 200;
const MENU_ITEM_CAP: u64 = 64;

const ID_BROWSE_ROW0: u64 = 20000;
const ID_BROWSE_LIST: u64 = 950;

const ID_FILE_ROW0: u64 = 4000;
fn hit_in(hits: &[(u64, (f32, f32, f32, f32))], x: f32, y: f32) -> Option<u64> {
    for (id, (hx, hy, hw, hh)) in hits.iter().rev() {
        if x >= *hx && x < hx + hw && y >= *hy && y < hy + hh {
            return Some(*id);
        }
    }
    None
}

/// The hit table for an overlay drawn over the window: the window's own hits,
/// then the scrim that catches every press the overlay does not claim, then the
/// overlay's own nodes.
///
/// The order matters and it is not obvious: hit_in walks the table backwards and
/// takes the first match, so the last push wins. A scrim pushed after the
/// overlay covers the whole window and takes every press the overlay should
/// have had, and the overlay then looks unclickable.
fn overlay_hits(
    base: Vec<(u64, (f32, f32, f32, f32))>,
    rows: Vec<(u64, (f32, f32, f32, f32))>,
    size: (f32, f32),
) -> Vec<(u64, (f32, f32, f32, f32))> {
    let mut h = base;
    h.push((ID_BACK, (0.0, 0.0, size.0, size.1)));
    h.extend(rows);
    h
}

/// The hit table for the floating menu: the window's own hits, then the scrim,
/// then the menu's own nodes. Named rather than inlined so the test resolves a
/// point against the same table the menu builds.
fn float_hits(
    base: Vec<(u64, (f32, f32, f32, f32))>,
    rows: Vec<(u64, (f32, f32, f32, f32))>,
    size: (f32, f32),
) -> Vec<(u64, (f32, f32, f32, f32))> {
    overlay_hits(base, rows, size)
}

const ID_BACK: u64 = 10;
const ID_REMOVE0: u64 = 6000;
const ID_TAB0: u64 = 10000;
const ID_TABCLOSE0: u64 = 10400;

const ID_DOC_VIEW: u64 = 1300;

const BATCH_WORKERS: usize = 4;

fn id_name(id: u64) -> &'static str {
    match id {
        ID_ACTION => "actions",
        ID_OCR => "ocr-chip",
        ID_TREE => "file-list",
        ID_HOME => "home-tab",
        ID_BROWSE => "browse",
        ID_SEC_TABS => "section-tabs",
        ID_SEC_FILES => "section-files",
        ID_BROWSE_TAB => "browser-tab",
        ID_PATH => "path-field",
        ID_BROWSE_ADD => "browse-add",
        ID_BROWSE_UP => "browse-up",
        ID_BROWSE_LIST => "browse-list",
        ID_PICK_CLOSE => "picker-close",
        ID_PICK_NEW => "picker-new",
        ID_NEWFILE => "newfile",
        ID_NEWFILE_NAME => "newfile-name",
        ID_NEWFILE_CREATE => "newfile-create",
        ID_NEWFILE_CANCEL => "newfile-cancel",
        ID_NEWFILE_CLOSE => "newfile-close",
        ID_BACK => "back",
        ID_DOC_VIEW => "doc-view",
        ID_LANG_AUTO => "lang-auto",
        ID_LANG_LIST => "lang-list",
        ID_ENGINE_QARI => "engine-qari",
        ID_DD_ENGINE => "dropdown-engine",
        ID_DD_LANG => "dropdown-language",
        ID_DD_SCRIM => "dropdown-scrim",
        ID_DD_UI_LANG => "dropdown-ui-language",
        ID_ADD_TAB => "add-tab",
        ID_SIDEBAR_TOGGLE => "sidebar-toggle",
        ID_ACT_FILES => "activity-files",
        ID_ACT_SETTINGS => "activity-settings",
        ID_ACT_SEARCH => "activity-search",
        ID_ACT_CONV => "activity-conv",
        ID_OUTPUT => "output-file",
        ID_FLOAT => "float-window",
        ID_FLOAT_CLOSE => "float-close",
        id if (ID_FLOAT_ROW0..ID_FLOAT_ROW0 + FLOAT_ROW_CAP).contains(&id) => "float-row",
        ID_SPLIT => "split-toggle",
        ID_TERM => "terminal",
        ID_TREE_CLOSE => "tree-close",
        ID_BROWSE_MODE_FILES => "browse-mode-files",
        ID_BROWSE_MODE_FOLDERS => "browse-mode-folders",
        ID_LANG_ROW_SETTING => "settings-language",
        ID_PANE_DIVIDER => "pane-divider",
        ID_PANE_A => "pane-a",
        ID_PANE_B => "pane-b",
        _ if (ID_FILEREMOVE0..ID_FILEREMOVE0 + FILEREMOVE_CAP).contains(&id) => "file-remove",
        _ if (ID_START0..ID_START0 + START_ACTIONS as u64).contains(&id) => match id - ID_START0 {
            0 => "start-open",
            1 => "start-folder",
            2 => "start-convert",
            _ => "start-edit",
        },
        _ if (ID_START0 + START_ACTIONS as u64..ID_START0 + START_ACTIONS as u64 + START_RECENTS as u64)
            .contains(&id) =>
        {
            "start-recent"
        }
        _ if (ID_FILE_ROW0..ID_FILE_ROW0 + FILE_ROW_CAP).contains(&id) => "file-row",
        _ if (ID_REMOVE0..ID_REMOVE0 + REMOVE_CAP).contains(&id) => "remove",
        _ if (ID_TAB0..ID_TAB0 + TAB_CAP).contains(&id) => "tab",
        _ if (ID_TABCLOSE0..ID_TABCLOSE0 + 40).contains(&id) => "tab-close",
        _ if (ID_LANG_ROW0..ID_LANG_ROW0 + LANG_ROW_CAP).contains(&id) => "lang-row",
        _ if (ID_UI_LANG_ROW0..ID_UI_LANG_ROW0 + UI_LANG_ROW_CAP).contains(&id) => "ui-lang-row",
        _ if (ID_MENU_ITEM0..ID_MENU_ITEM0 + MENU_ITEM_CAP).contains(&id) => "menu-item",
        _ if (ID_CTX_ITEM0..ID_CTX_ITEM0 + CTX_ITEM_CAP).contains(&id) => "ctx-item",
        _ if (ID_BROWSE_ROW0..ID_BROWSE_ROW0 + BROWSE_ROW_CAP).contains(&id) => "browse-row",
        _ if (ID_TREE_ROW0..ID_TREE_ROW0 + TREE_ROW_CAP).contains(&id) => "tree-row",
        _ => "other",
    }
}

const ID_LANG_AUTO: u64 = 1600;
const ID_LANG_ROW0: u64 = 30000;
const ID_LANG_LIST: u64 = 1700;

const ID_ENGINE_QARI: u64 = 1611;

const ID_DD_ENGINE: u64 = 1620;
const ID_DD_LANG: u64 = 1621;
const ID_DD_SCRIM: u64 = 1622;

const ID_DD_UI_LANG: u64 = 1623;
const ID_UI_LANG_ROW0: u64 = 32000;
const UI_LANG_ROW_CAP: u64 = 40;

const ID_MENU_ITEM0: u64 = 40000;

const ID_CTX_ITEM0: u64 = 44000;
const CTX_ITEM_CAP: u64 = 16;
const ID_ADD_TAB: u64 = 1860;
const ID_SIDEBAR_TOGGLE: u64 = 1900;

const START_TAB: &str = "\u{0}start";

/// The terminal's tab. Like START_TAB it is not a path: it names a live child,
/// not a file, and it is never written to the session.
const TERM_TAB: &str = "\u{0}term";
const ID_ACT_FILES: u64 = 1901;
const ID_ACT_SETTINGS: u64 = 1902;

const ID_ACT_SEARCH: u64 = 1914;
const ID_ACT_CONV: u64 = 1917;

/// The name of the file a finished conversion wrote, in the status line.
/// It is the one thing on that line that can be clicked.
const ID_OUTPUT: u64 = 2100;

const ID_FLOAT: u64 = 1915;
const ID_FLOAT_CLOSE: u64 = 1916;

const ID_FLOAT_ROW0: u64 = 1930;

fn picker_list_h(hh: f32) -> f32 {
    (hh - 2.0 * PICK_PAD - PICK_HEAD - PICK_FOOT).max(PICK_ROW_H)
}

const PICK_W: f32 = 560.0;
const PICK_H: f32 = 400.0;
// Two rows: a title with the mode switch and the close, and the location under
// it, with a hairline under both. The box is the height of what it draws, 24 +
// 6 + 28 + 6 + 1, because a box that reserves more than it draws leaves a hole
// between the hairline and the first row, and that hole was 11 px.
const PICK_HEAD: f32 = 65.0;

const PANEL_GAP: f32 = 8.0;
const PICK_FOOT: f32 = 48.0;
const PICK_ROW_H: f32 = 36.0;
const PICK_PAD: f32 = 12.0;

/// The New file dialog: one name field, the line under it that says why a name
/// was not taken, and two buttons. It is small on purpose, because the picker
/// is where a file is chosen and this is the one thing a person cannot pick.
const NEW_FILE_W: f32 = 420.0;
/// The height of what it draws: the panel's padding, the title row, the name
/// row, the line under it and the buttons, which is 12 + 24 + 30 + 10 + 18 + 34
/// + 12.
const NEW_FILE_H: f32 = 140.0;
const NEW_FILE_LABEL_W: f32 = 88.0;
const NEW_FILE_BTN_W: f32 = 120.0;
/// The name the dialog offers. It is a file name rather than a sentence, so it
/// is not in the string table: the person types over it, and what they type is
/// theirs and not the interface's.
const NEW_FILE_NAME: &str = "untitled-1";

const PICK_PRIMARY_W: f32 = 128.0;
const PICK_CANCEL_W: f32 = 104.0;
const PICK_NEW_W: f32 = 96.0;
/// One row and the gap under it. The list's content height counts the gaps, so
/// the last row can be scrolled to.
const PICK_ROW_STEP: f32 = PICK_ROW_H + 8.0;
/// The frame every floating panel shares: one shadow, one radius, one padding.
const FLOAT_RADIUS: f32 = 12.0;
const FLOAT_SHADOW_ALPHA: f32 = 0.85;
const FLOAT_PANEL_PAD: f32 = 12.0;
/// The gap between a floating panel's title row and its body.
const FLOAT_TITLE_GAP: f32 = 10.0;
const PICK_SEG_W: f32 = 52.0;

// The float rows take ID_FLOAT_ROW0 + 1 ..= ID_FLOAT_ROW0 + FLOAT_ROW_CAP, so
// the picker's ids sit above that range: 1961 and 1962 are the last two rows a
// full convert panel draws, and the picker is drawn over that panel.
const ID_PICKER: u64 = 1970;
const ID_PICK_FOOT: u64 = 1971;
const ID_PICK_CLOSE: u64 = 1972;
const ID_PICK_NEW: u64 = 1973;
const ID_PICK_CANCEL: u64 = 1974;
const ID_NEWFILE: u64 = 1975;
const ID_NEWFILE_NAME: u64 = 1976;
const ID_NEWFILE_CREATE: u64 = 1977;
const ID_NEWFILE_CANCEL: u64 = 1978;
const ID_NEWFILE_CLOSE: u64 = 1979;
const ID_THEME: u64 = 1980;
const ID_THEME_AUTO: u64 = 1981;
const ID_THEME_LIGHT: u64 = 1982;
const ID_THEME_DARK: u64 = 1983;
const ID_THEME_SWATCH0: u64 = 1990;
const ID_THEME_WASH0: u64 = 2000;
const THEME_SWATCHES: [u32; 8] = [
    0xE9E4F0, 0xE38FB8, 0xD96BC0, 0x9A6BD8, 0xE08A5A, 0xE6C35A, 0x6FCB84, 0x5AB8E0,
];
const THEME_W: f32 = 300.0;
const THEME_H: f32 = 158.0;
const FLOAT_ROW_CAP: u64 = 32;
const FLOAT_ROW_H: f32 = 32.0;
const FLOAT_ROW_STEP: f32 = 36.0;

const FLOAT_W: f32 = 480.0;
const FLOAT_H: f32 = 320.0;

const FLOAT_TITLE_H: f32 = 28.0;
const FLOAT_PAD: f32 = 16.0;



const VIEW_TREE: u8 = 0;
const VIEW_SETTINGS: u8 = 1;
const VIEW_SEARCH: u8 = 2;
const VIEW_CONV: u8 = 3;
const ID_SPLIT: u64 = 1903;
const ID_TERM: u64 = 1920;

/// The protocol's own numbering for the buttons: left 0, middle 1, right 2. A
/// motion is a drag only while a button is held, and the wheel is the wheel.
fn mouse_action(ev: &Event, held: Option<u8>) -> Option<(fileconv::vt::MouseAction, u8)> {
    use fileconv::vt::MouseAction;
    let button = |b: &MouseButton| match b {
        MouseButton::Left => Some(0u8),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => { sigha_base::law!(catchall); None },
    };
    match ev {
        Event::PointerDown { button: b, .. } => Some((MouseAction::Press, button(b)?)),
        Event::PointerUp { button: b, .. } => Some((MouseAction::Release, button(b)?)),
        Event::PointerMove { .. } => Some((MouseAction::Drag, held?)),
        Event::Scroll { dy, .. } => Some(if *dy > 0.0 {
            (MouseAction::WheelDown, 0)
        } else {
            (MouseAction::WheelUp, 0)
        }),
        _ => { sigha_base::law!(catchall); None },
    }
}

const ID_PREVIEW: u64 = 1912;

const ID_PREVIEW_B: u64 = 1913;

const PAGE_PX: u32 = 1344;

#[derive(Clone)]
struct Page {
    rgba: std::sync::Arc<Vec<u8>>,
    w: u32,
    h: u32,
}

#[derive(Clone)]
enum Preview {
    Pages {
        pages: Vec<Page>,
        
        unread: usize,
        // the document says how many pages it has before any of them is
        // drawn, and the drawn pages stop at a limit: the count and the
        // drawn pages are two different numbers and both are kept
        total: usize,
    },
    Text(Vec<String>),
    /// A drawing, kept as a drawing: the pane draws its geometry, not a picture
    /// of it.
    Cad {
        drawing: std::sync::Arc<fileconv::draw::Drawing>,
        /// What the last paint of the pane could not do exactly, for the status
        /// line. The pane paints with `&self`, so the note comes back through this
        /// handle rather than through the pane's own state.
        note: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    },
    
    Error(Fail, String),
    Empty,
    /// A kind this program can open but cannot draw a preview of, carrying the
    /// kind's own name so the card can say which one. An empty card says nothing
    /// and reads like a failure; "no preview for audio" says what it is.
    Unrenderable(String),
    
    Loading,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fail {
    Missing,
    Unreadable,
    
    Locked,
}

struct PreviewStore {
    tx: std::sync::mpsc::Sender<(PreviewKey, String, String)>,
    rx: std::sync::mpsc::Receiver<(PreviewKey, Preview)>,
    cache: std::collections::HashMap<PreviewKey, (Preview, u64, Stamp)>,
    pending: std::collections::HashMap<PreviewKey, std::time::Instant>,
    tick: u64,
    // how many previews have come back from the worker, ever. The loop
    // compares it with the count it has drawn, so a result that lands
    // between two frames still buys one more frame instead of waiting for
    // the next unrelated event to put it on the screen.
    arrived: u64,
    
    requests: u32,
}

type PreviewKey = (String, String);

// What the file looked like when its preview was made: its length and the
// time it was last written. A preview is an answer about one file at one
// moment, and the file can be written again under the window: a conversion
// that finished, an editor saving, a download completing. The stamp is what
// lets the store notice that the answer it holds is about a file that is no
// longer there.
type Stamp = Option<(u64, Option<std::time::SystemTime>)>;

fn stamp_of(path: &str) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()))
}

// What the stamp does not catch, so that nobody has to guess: a file written
// again inside the same timestamp tick with the same length. The pair is what
// a metadata call can tell us once per frame without opening the file, and the
// hole is a file rewritten within that tick, which a person saving by hand
// cannot do and a download finishing can. A preview that is one tick stale is
// the cost of not hashing the file on every frame.
const PREVIEW_CACHE_CAP: usize = 4;

impl PreviewStore {
    fn new() -> Self {
        let (req_tx, req_rx) = std::sync::mpsc::channel::<(PreviewKey, String, String)>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<(PreviewKey, Preview)>();
        
        let _ = std::thread::Builder::new()
            .name("sigha-preview".to_string())
            .spawn(move || {
                while let Ok((key, path, kind)) = req_rx.recv() {
                    let t0 = std::time::Instant::now();
                    let p = load_preview(&path, &kind);
                    if std::env::var("SIGHA_TRACE_PREVIEW").ok().as_deref() == Some("1") {
                        let what = match &p {
                            Preview::Pages { pages: pg, .. } => format!("pages={}", pg.len()),
                            Preview::Text(l) => format!("lines={}", l.len()),
                            Preview::Cad { drawing, .. } => format!("drawing={}", drawing.drawn_count()),
                            Preview::Error(f, _) => format!("error={f:?}"),
                            Preview::Empty => "empty".to_string(),
                            Preview::Unrenderable(k) => format!("no_preview={k}"),
                            Preview::Loading => "loading".to_string(),
                        };
                        eprintln!("wui: preview load path={} {what} ms={}", key.0, t0.elapsed().as_millis());
                    }
                    if res_tx.send((key, p)).is_err() {
                        break;
                    }
                }
            });
        Self {
            tx: req_tx,
            rx: res_rx,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashMap::new(),
            tick: 0,
            arrived: 0,
            requests: 0,
        }
    }

    fn drain(&mut self) {
        while let Ok((key, p)) = self.rx.try_recv() {
            self.pending.remove(&key);
            self.tick += 1;
            self.arrived += 1;
            self.cache.insert(key.clone(), (p, self.tick, stamp_of(&key.0)));
            self.trim();
        }
    }

    fn trim(&mut self) {
        while self.cache.len() > PREVIEW_CACHE_CAP {
            sigha_base::law!(limits, unclassified);
            let Some(old) = self
                .cache
                .iter()
                .min_by_key(|(_, (_, seen, _))| *seen)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.cache.remove(&old);
        }
    }

    fn forget(&mut self, path: &str) {
        self.cache.retain(|(p, _), _| p != path);
        self.pending.retain(|(p, _), _| p != path);
    }

    fn get(&mut self, path: String, kind: String) -> Preview {
        self.drain();
        self.tick += 1;
        let key: PreviewKey = (path.clone(), kind.clone());
        // an answer about the file as it was when the preview was made is not
        // an answer about the file as it is now: a file written again since
        // then is asked for again, and the old answer is dropped rather than
        // handed back
        let stale = match self.cache.get(&key) {
            Some((_, _, stamp)) => *stamp != stamp_of(&path),
            None => false,
        };
        if stale {
            self.cache.remove(&key);
            self.pending.remove(&key);
        }
        if let Some((p, seen, _)) = self.cache.get_mut(&key) {
            *seen = self.tick;
            return p.clone();
        }
        if self.pending.insert(key.clone(), std::time::Instant::now()).is_none() {
            self.requests += 1;
            let _ = self.tx.send((key, path, kind));
        }
        Preview::Loading
    }

    /// The preview already held for a path, without asking for one.
    ///
    /// The status line asks this every frame, so it must not be what starts a
    /// read: a line of text that opens files is a line of text that opens a file
    /// per frame.
    fn peek(&self, path: &str, kind: &str) -> Option<Preview> {
        self.cache.get(&(path.to_string(), kind.to_string())).map(|(p, _, _)| p.clone())
    }

    fn fail_for(&mut self, path: &str) -> Option<Fail> {
        self.drain();
        self.cache.iter().find_map(|((p, _), (v, _, _))| match v {
            Preview::Error(f, _) if p == path => Some(*f),
            _ => { sigha_base::law!(catchall); None },
        })
    }

    // A request in flight keeps the loop awake, and so does a result the
    // last frame did not draw. Draining here must not be the thing that
    // makes the answer disappear: the loop asks this before it sleeps, so a
    // result swallowed by the question would wait for the next click.
    fn busy(&mut self, drawn: u64) -> bool {
        self.drain();
        !self.pending.is_empty() || self.arrived != drawn
    }
}

fn load_preview(path: &str, kind: &str) -> Preview {
    let p = load_preview_inner(path, kind);
    if let Preview::Error(f, why) = &p
        
        && std::env::var("SIGHA_TRACE_INPUT").ok().as_deref() == Some("1") {
            eprintln!("wui: preview failed path={path} kind={kind} class={f:?} cause={why}");
        }
    p
}

// The document is opened once by the caller and handed in. Opening it here would
// re-read and re-parse the whole file on every page the preview draws, which is
// the cost this function used to pay.
fn preview_page(
    doc: Option<&fileconv::pdf_raster::Doc>,
    page: usize,
    dpi: u32,
    fallback: &dyn Fn(usize, u32) -> Option<fileconv::pix::Rgba8>,
    needs_fallback: &mut std::collections::HashSet<usize>,
    partial: &mut std::collections::HashSet<usize>,
) -> Option<fileconv::pix::Rgba8> {
    if !needs_fallback.contains(&page) {
        let drawn = doc.and_then(|d| d.render(page, dpi, None).ok());
        if let Some((r, st)) = drawn {
            if st.first_risk().is_none() && r.w > 0 && r.h > 0 {
                let mut rgba = Vec::with_capacity((r.w as usize) * (r.h as usize) * 4);
                for px in r.rgb.as_chunks::<3>().0 {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                if let Some(img) = fileconv::pix::Rgba8::from_raw(r.w, r.h, rgba) {
                    return Some(img);
                }
            }
            if st.first_risk().is_some() {
                needs_fallback.insert(page);
            }
        }
    }
    match fallback(page, dpi) {
        Some(img) => {
            partial.remove(&page);
            Some(img)
        }
        None => {
            if needs_fallback.contains(&page) {
                partial.insert(page);
            }
            None
        }
    }
}

/// How long the open path may spend asking the video reader before it gives up
/// and says it has no opinion.
///
/// Time, not size: it is the decode that costs, and a four-second 4K clip is a
/// small file while a two-hour 1080p one is a large one, so a size cap would be
/// wrong in both directions. The bytes read are bounded as well, but for memory
/// rather than for time: the head is all a first picture can come from.
const PROBE_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
const PROBE_HEAD: usize = 4 << 20;

/// Ask the tree's own video reader to read the first picture of a file.
///
/// This runs on the preview thread, so a decode never blocks a frame. A file
/// the reader refuses comes back as the reader's own sentence, which is what
/// the pane draws under the category. A file it reads comes back as no
/// preview rather than as a picture: keeping the frame would mean a second
/// drawing path for a bonus, and the refusal is the job.
///
/// A container (mp4, mkv) is not a stream: its first picture lives behind a
/// track and a sample table this probe does not walk, so those files are not
/// claimed one way or the other and the pane says what it said before.
fn probe_video(path: &str) -> Preview {
    use std::io::Read;
    let mut head = Vec::new();
    match std::fs::File::open(path) {
        Ok(f) => {
            if let Err(e) = f.take(PROBE_HEAD as u64).read_to_end(&mut head) {
                return Preview::Error(Fail::Unreadable, format!("{path}: {e}"));
            }
        }
        Err(e) => return Preview::Error(Fail::Unreadable, format!("{path}: {e}")),
    }
    if !(head.starts_with(&[0, 0, 1]) || head.starts_with(&[0, 0, 0, 1])) {
        return Preview::Empty;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("sigha-probe".to_string())
        .spawn(move || {
            let said = match fileconv::codecs::media::video::h264::decode::decode_idr(&head) {
                Ok(_) => None,
                Err(e) => Some(e.to_string()),
            };
            let _ = tx.send(said);
        });
    if spawned.is_err() {
        return Preview::Empty;
    }
    match rx.recv_timeout(PROBE_BUDGET) {
        Ok(Some(said)) => Preview::Error(Fail::Unreadable, said),
        // Read, or out of time: either way this probe has no opinion, and a
        // pane that says so is telling the truth. A probe that runs past the
        // budget is left to finish and its answer dropped; it holds no lock and
        // writes nothing.
        Ok(None) | Err(_) => Preview::Empty,
    }
}

fn load_preview_inner(path: &str, kind: &str) -> Preview {
    if !std::path::Path::new(path).exists() {
        return Preview::Error(Fail::Missing, format!("{path}: no such file"));
    }
    match kind {
        "pdf" => {
            
            let facts = match pdf_facts(path) {
                Ok(f) => f,
                Err(e) => return Preview::Error(Fail::Unreadable, e),
            };
            if facts.locked {
                return Preview::Error(Fail::Locked, format!("{path}: needs a password"));
            }
            let n = facts.pages;
            
            let scratch = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                path.hash(&mut h);
                std::env::temp_dir()
                    .join(format!("sigha-preview-{}-{:x}", std::process::id(), h.finish()))
                    .to_string_lossy()
                    .into_owned()
            };
            
            // read and opened once for the whole preview: the loop below asks for
            // up to twelve pages and re-asks for any page that comes back narrower
            // than PAGE_PX, and every one of those used to re-read and re-parse the
            // document.
            let bytes = std::fs::read(path).ok();
            let doc = bytes
                .as_deref()
                .and_then(|b| fileconv::pdf_raster::Doc::open(path, b).ok());
            let fallback = |page: usize, dpi: u32| -> Option<fileconv::pix::Rgba8> {
                let doc = doc.as_ref()?;
                fileconv::pdf_read::page_to_image(doc, page, dpi, &scratch)
                    .ok()
                    .and_then(|f| fileconv::imgconv::read_picture(&f).ok())
                    .map(|p| {
                        let r = p.to_rgba8();
                        fileconv::pix::Rgba8::from_raw(r.width(), r.height(), r.into_raw()).expect("a full buffer")
                    })
            };
            let mut needs_fallback: std::collections::HashSet<usize> = std::collections::HashSet::new();
            let mut partial: std::collections::HashSet<usize> = std::collections::HashSet::new();
            let mut pages = Vec::new();
            for i in 1..=n.min(12) {
                
                let dpi0 = if i == 1 { 48 } else { 96 };
                let Some(first) = preview_page(doc.as_ref(), i, dpi0, &fallback, &mut needs_fallback, &mut partial) else { continue };
                
                let rgba = if first.width() < PAGE_PX {
                    
                    let dpi = (dpi0 as f32 * PAGE_PX as f32 / first.width() as f32).ceil() as u32;
                    preview_page(doc.as_ref(), i, dpi.max(dpi0), &fallback, &mut needs_fallback, &mut partial).unwrap_or(first)
                } else {
                    first
                };
                pages.push(Page {
                    w: rgba.width(),
                    h: rgba.height(),
                    rgba: std::sync::Arc::new(rgba.into_raw()),
                });
            }
            if pages.is_empty() {
                
                Preview::Error(Fail::Unreadable, format!("{path}: no page could be drawn"))
            } else {
                
                Preview::Pages { pages, unread: facts.unread + partial.len(), total: n }
            }
        }
        "image" => match open_picture(path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                Preview::Pages {
                    pages: vec![Page {
                        w: rgba.width(),
                        h: rgba.height(),
                        rgba: std::sync::Arc::new(rgba.into_raw()),
                    }],
                    unread: 0,
                    total: 1,
                }
            }
            Err(e) => Preview::Error(Fail::Unreadable, e.to_string()),
        },
        "txt" | "md" | "html" => match std::fs::read(path)
            .map_err(|e| format!("{path}: {e}"))
            .and_then(|b| {
                fileconv::repair::text_of_bytes(&b)
                    .ok_or_else(|| format!("{path}: not readable as text"))
            })
        {
            Ok(text) => {
                let lines: Vec<String> = text
                    .lines()
                    .map(|l| l.trim_end().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if lines.is_empty() {
                    Preview::Empty
                } else {
                    Preview::Text(lines)
                }
            }
            Err(e) => Preview::Error(Fail::Unreadable, e.to_string()),
        },
        
        // The office kinds all go through the reader the converter uses, which
        // hands back a document rather than a picture: the pane draws its text the
        // same way it draws a .txt, so what the preview shows is what a conversion
        // would read. A file that will not open keeps the reader's own reason.
        "docx" | "odt" | "epub" | "rtf" | "pptx" | "xlsx" => match std::fs::read(path) {
            Err(e) => Preview::Error(Fail::Unreadable, format!("{path}: {e}")),
            Ok(bytes) => match fileconv::formats::read_doc(&bytes) {
                Ok(parsed) => preview_of_lines(doc_lines(&parsed.doc)),
                Err(e) => Preview::Error(Fail::Unreadable, format!("{path}: {e}")),
            },
        },
        "csv" | "tsv" => match std::fs::read(path) {
            Err(e) => Preview::Error(Fail::Unreadable, format!("{path}: {e}")),
            Ok(bytes) => preview_of_lines(doc_lines(&fileconv::csv_read::read(
                &bytes,
                fileconv::csv_read::delimiter_for(kind),
            ))),
        },
        "drawing" => match fileconv::draw::read_path(std::path::Path::new(path)) {
            Ok((drawing, _)) => Preview::Cad {
                drawing: std::sync::Arc::new(drawing),
                note: std::sync::Arc::new(std::sync::Mutex::new(None)),
            },
            // A DWG arrives here too, and what comes back is the refusal that
            // names its version rather than an attempt to read it.
            Err(e) => Preview::Error(Fail::Unreadable, format!("{e}")),
        },
        // A video file: the tree has a reader for a raw H.264 stream and no
        // preview for one, and the pane used to answer "No preview for this
        // file" without asking the reader anything, so a file the decoder
        // refuses was reported as a file with nothing to show. The reader is
        // asked here, on the preview thread, and its refusal becomes the
        // sentence the pane draws under the category. A file the probe finds
        // nothing to draw for comes back as the kind's own name, so the card
        // says which kind rather than showing an empty one.
        "video" => match probe_video(path) {
            Preview::Empty => Preview::Unrenderable(kind.to_string()),
            drawn => drawn,
        },
        // Kinds this program opens and has nothing to draw for. Named, so the card
        // can say which one instead of showing an empty card that reads like a
        // failure: audio has no still to show, mesh needs a 3D view this window
        // does not have, and the legacy office formats have no reader.
        "audio" | "mesh" | "office" => Preview::Unrenderable(kind.to_string()),
        // A kind added to matrix.rs without a decision lands here and says its own
        // name, so the next person sees which kind was forgotten rather than an
        // empty card with nothing to explain it.
        other => Preview::Unrenderable(other.to_string()),
    }
}

fn doc_lines(doc: &fileconv::model::Doc) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in &doc.blocks {
        match b {
            fileconv::model::Block::Heading(_, i) | fileconv::model::Block::Para(i) => {
                out.push(fileconv::model::text_of(i));
            }
            fileconv::model::Block::List { items, .. } => {
                for (_, i) in items {
                    out.push(fileconv::model::text_of(i));
                }
            }
            fileconv::model::Block::Code(c) => out.extend(c.lines().map(str::to_string)),
            fileconv::model::Block::Quote(i) => out.push(fileconv::model::text_of(i)),
            fileconv::model::Block::Table { header, rows, .. } => {
                for row in header.iter().chain(rows.iter()) {
                    let cells: Vec<&str> = row.iter().map(|c| c.text.trim()).collect();
                    if cells.iter().any(|c| !c.is_empty()) {
                        out.push(cells.join("  |  "));
                    }
                }
            }
            fileconv::model::Block::Image { alt, .. } if !alt.trim().is_empty() => {
                out.push(alt.trim().to_string());
            }
            fileconv::model::Block::Rule | fileconv::model::Block::Image { .. } => {}
        }
    }
    out.into_iter()
        .map(|l| l.trim_end().to_string())
        .filter(|l| !l.trim().is_empty())
        .collect()
}

/// The preview a list of lines comes to: nothing to draw is Empty, anything else is
/// Text.
fn preview_of_lines(lines: Vec<String>) -> Preview {
    if lines.is_empty() {
        Preview::Empty
    } else {
        Preview::Text(lines)
    }
}

fn pdf_bytes(objects: &[Vec<u8>], encrypt: bool) -> Vec<u8> {
    
    let mut all: Vec<Vec<u8>> = objects.to_vec();
    if encrypt {
        let zeros = "00".repeat(32);
        all.push(format!("<< /Filter /Standard /V 2 /R 3 /Length 128 /P -4 /O <{zeros}> /U <{zeros}> >>").into_bytes());
    }
    let encrypt_object = all.len();
    let objects: &[Vec<u8>] = &all;
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R", objects.len() + 1).as_bytes());
    if encrypt {
        out.extend_from_slice(format!(" /Encrypt {encrypt_object} 0 R").as_bytes());
    }
    out.extend_from_slice(b" >>\n");
    out.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    out
}

fn pdf_with_one_unread_page() -> Vec<u8> {
    let box_page = b"0 0 1 rg 40 40 220 120 re f\n".to_vec();
    let bad: Vec<u8> = vec![0x00, 0x01, 0x02, 0x03];
    let stream = |body: &[u8], flate: bool| {
        let filter = if flate { " /Filter /FlateDecode" } else { "" };
        let mut o = format!("<< /Length {}{} >>\nstream\n", body.len(), filter).into_bytes();
        o.extend_from_slice(body);
        o.extend_from_slice(b"\nendstream");
        o
    };
    pdf_bytes(
        &[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>".to_vec(),
            stream(&box_page, false),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 6 0 R >>".to_vec(),
            stream(&bad, true),
        ],
        false,
    )
}

struct PdfFacts {
    pages: usize,
    unread: usize,
    locked: bool,
}

fn pdf_facts(path: &str) -> Result<PdfFacts, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let pdf = match fileconv::formats::pdf::Pdf::open(&bytes) {
        Ok(p) => p,
        Err(fileconv::formats::Error::Encrypted) => {
            return Ok(PdfFacts { pages: 0, unread: 0, locked: true });
        }
        Err(e) => return Err(format!("{path}: {e}")),
    };
    if pdf.catalog().map_err(|e| format!("{path}: {e}"))?.is_none() {
        return Err(format!("{path}: no document catalog"));
    }
    let pages = pdf.pages().map_err(|e| format!("{path}: {e}"))?.len();
    Ok(PdfFacts { pages, unread: pdf.contents_unread.get(), locked: false })
}

fn unread_note(t: &crate::strings::S, n: usize, num: impl Fn(usize) -> String) -> String {
    match n {
        1 => t.unread_page_one.to_string(),
        2 => t.unread_pages_two.to_string(),
        n => t.unread_pages_many.replace("{}", &num(n)),
    }
}

fn open_picture(path: &str) -> Result<fileconv::pix::Pix, String> {
    fileconv::imgconv::read_picture(path)
}

fn pic_key(path: &str, i: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    i.hash(&mut h);
    h.finish()
}
const ID_LANG_ROW_SETTING: u64 = 1904;

const ID_ENGINE_ROW_SETTING: u64 = 1913;
// 1914 is the rail's search item. A hit id names one widget: the settings rows
// live in the panel, beside the rail, so they take numbers the rail does not
// use. With 1914 here, clicking the row that chooses a language was also a
// click on the rail's search button and opened the search view.
const ID_PICKER_ROW_SETTING: u64 = 1918;

fn line_label_language(s: &crate::strings::S) -> &'static str {
    s.interface_language
}
fn line_label_engine(s: &crate::strings::S) -> &'static str {
    s.engine_header
}
fn line_label_picker(s: &crate::strings::S) -> &'static str {
    s.picker_header
}

struct SettingLine {
    
    id: u64,
    
    control: fn(&Demo) -> Dropdown,
    label: fn(&crate::strings::S) -> &'static str,
}

const SETTINGS_LINES: &[SettingLine] = &[
    SettingLine {
        id: ID_LANG_ROW_SETTING,
        control: Demo::ui_lang_dropdown,
        label: line_label_language,
    },
    SettingLine {
        id: ID_ENGINE_ROW_SETTING,
        control: Demo::engine_dropdown,
        label: line_label_engine,
    },
    SettingLine {
        id: ID_PICKER_ROW_SETTING,
        control: Demo::lang_dropdown,
        label: line_label_picker,
    },
];

const ID_TREE_CLOSE: u64 = 1908;
const ID_BROWSE_MODE_FILES: u64 = 1909;
const ID_BROWSE_MODE_FOLDERS: u64 = 1910;

const ID_TREE_ROW0: u64 = 62000;
const TREE_ROW_CAP: u64 = 1200;

const ID_PANE_DIVIDER: u64 = 1905;
const ID_PANE_A: u64 = 1906;
const ID_PANE_B: u64 = 1907;
const ID_FILEREMOVE0: u64 = 61000;
const FILEREMOVE_CAP: u64 = 200;

const ID_START0: u64 = 50000;
/// The four actions the start screen shows, in the order it draws them.
const START_ACTIONS: usize = 4;
/// How many of the last opened files the start screen shows, newest first.
const START_RECENTS: usize = 3;
/// The start screen's recent rows: one width for all of them, tall enough for
/// the 13 px label inside the button's own padding.
const RECENT_ROW_W: f32 = 360.0;
const RECENT_ROW_H: f32 = 34.0;

/// What the start screen asked the picker for. There is one picker, not four:
/// the intent rides along until a file is chosen and the same add path then
/// does what that action means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PickIntent {
    View,
    Convert,
    Edit,
}
const MENU_W: f32 = 216.0;

const MENU_PAD: f32 = 8.0;
const MENU_ROW_H: f32 = 36.0;

/// How many entries the menu has. The words themselves are in the interface
/// table, which is the only place a sentence the window shows may live.
const MENU_ITEMS: usize = 8;
/// The two states of the recognition switch, off and on. Its words are in the
/// table too, under `ocr_off` and `ocr_on`.
const OCR_STATES: usize = 2;


fn card_line(line: &str, blocks_fmt: &dyn Fn(usize) -> String) -> String {
    let Some((_, rest)) = line.split_once(" -> ") else {
        return line.to_string();
    };
    
    let (out, size) = match rest.split_once(" [") {
        Some((o, z)) => (o, z.split(']').next().unwrap_or("")),
        None => (rest, ""),
    };
    
    let size = size.split(';').next().unwrap_or("").trim();
    let size = match size.split_once(" blocks") {
        Some((n, "")) if n.parse::<usize>().is_ok() => blocks_fmt(n.parse().unwrap_or(0)),
        _ => size.to_string(),
    };
    let size = size.as_str();
    let name = out.trim().rsplit(['/', '\\']).next().unwrap_or(out).trim();
    if size.is_empty() {
        name.to_string()
    } else {
        format!("{name} \u{b7} {size}")
    }
}

fn wrap_words(s: &str, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        let need = if cur.is_empty() { w.chars().count() } else { cur.chars().count() + 1 + w.chars().count() };
        if need > max && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The direction a piece of the user's own text is drawn in: its own, never the
/// window's. A file called `report.pdf` keeps its full stop on the left in an
/// Arabic window, and a file called `تقرير.pdf` keeps it on the right in an
/// English one, because a name is content and the window around it is furniture.
fn content_dir() -> fileconv::text::bidi::Dir {
    fileconv::text::bidi::Dir::Auto
}

// what the preview draws for one line: the marker, if the line has one, the
// side it stands on, the line without it, and the direction the line's words
// resolve to. The marker comes off the line before the direction is decided,
// so the marker's own characters cannot answer a question about the words, and
// the side is the answer to that one question and nothing else.
fn preview_line_plan(line: &str) -> (Option<String>, bool, String, bool) {
    let (marker, body) = match fileconv::text::list::at_start(line) {
        Some((m, rest)) => (Some(m.text), rest.to_string()),
        None => (None, line.to_string()),
    };
    // P2 decides the line's direction, not a count of characters: the marker
    // side and the line's own order are one question, and the bidi algorithm is
    // what orders the letters below it.
    let rtl = matches!(
        fileconv::text::bidi::paragraph_dir(&body),
        fileconv::text::bidi::Dir::Rtl
    );
    let right = fileconv::text::list::side(rtl) == fileconv::text::list::Side::Right;
    (marker, right, body, rtl)
}

fn text_h(lh: (f32, f32), text: &str, px: f32) -> f32 {
    sigha_base::law!(limits, unclassified);
    debug_assert!(lh.0 > 0.0 && lh.1 > 0.0, "scene sets the line box before build");
    let factor = if crate::text::TextEngine::uses_arabic(text) {
        lh.0
    } else {
        lh.1
    };
    factor * crate::tree::text_px(text, px)
}

// The sentence says what kind of failure it was; the reason names the file and
// what went wrong with it, which is what a reader can act on. It is shown under
// the sentence rather than dropped.
fn fail_reason_note(preview: &Preview) -> Option<String> {
    match preview {
        Preview::Error(_, why) => Some(why.clone()),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn fail_note(preview: &Preview) -> Vec<(String, [u8; 3], EllipsisSide)> {
    let mut out = Vec::new();
    if let Some(line) = fail_reason_note(preview) {
        for l in note_lines(&line) {
            out.push((l, rgb_of(theme::TEXT_SECONDARY), EllipsisSide::End));
        }
    }
    out
}

fn note_lines(s: &str) -> Vec<String> {
    let budget = (46.0 * 12.0 / crate::tree::text_px(s, 12.0)).floor() as usize;
    wrap_words(s, budget)
}

struct Launch {
    plain: bool,
    remembered: Option<std::path::PathBuf>,
    persist: bool,
}

pub struct Demo {
    pub frames_rendered: u64,
    
    persist: bool,
    last_secs: u32,
    pointer: (f32, f32),
    pressed: Option<u64>,
    hits: Vec<(u64, (f32, f32, f32, f32))>,
    
    pub scroll_hint: Option<((f32, f32, f32, f32), f32)>,
    files: Vec<FileEntry>,
    hover_file: Option<String>,
    
    demo_hot: Option<u64>,
    
    in_drop_batch: bool,
    
    tabs: Vec<String>,
    active: Option<String>,
    /// What the last frame drew without its script, so the status line can say
    /// which one. Taken from the text engine once a frame.
    text_lost: Vec<String>,
    /// Which document `text_lost` belongs to. The engine drains its losses once a
    /// frame, so a set replaced by the drain said the script name for a single
    /// frame and then forgot it - a notice nobody can read. The set is kept while
    /// the same document is open and cleared only when the document changes.
    lost_for: Option<String>,
    
    preview: Option<String>,
    
    tab_scroll: Vec<(String, f32)>,
    
    last_target: Option<String>,
    ocr_idx: usize,
    
    focus: Option<u64>,
    /// The theme panel: whether it is open, the mode it shows, the swatch the
    /// user picked and how far that accent bleeds into the chrome, in steps.
    theme_open: bool,
    theme_mode: u8,
    accent_i: usize,
    accent_steps: u8,
    
    /// The terminal, when one is open. Its tab is TERM_TAB, and its child is a
    /// real shell on a pty.
    term: Option<crate::term::Term>,
    /// Where the terminal pane was laid out last frame, in logical pixels, so
    /// the next frame can tell the child how many rows and columns that is.
    term_px: std::cell::Cell<(f32, f32)>,
    /// Where the terminal pane was drawn and how big a cell is, written by the
    /// view's paint and read by the pointer path.
    term_rect: std::rc::Rc<std::cell::Cell<(f32, f32, f32, f32, f32, f32)>>,
    /// The terminal's selection, shared with the view the way the rectangle is:
    /// the pointer path fills it in and the paint marks the cells it covers.
    term_sel: std::rc::Rc<std::cell::RefCell<Option<crate::term_sel::Sel>>>,
    /// A drag that is making a selection, rather than one the program asked for.
    term_drag: bool,
    /// How many rows the terminal had kept when the selection was made. A line
    /// kept moves every row behind it, so a change in the count means the cells
    /// the selection names are not the cells under it any more.
    term_sel_kept: usize,
    /// The button a drag belongs to, or None when no button is held: a motion
    /// with nothing held is not a drag and must not be reported as one.
    term_held: Option<u8>,
    /// Latched the first time a line that needs joining reaches the grid, and
    /// cleared when the tab closes. A strip that came and went with the text
    /// would resize a full-screen program every time Arabic scrolled past.
    /// Rows scrolled back in the terminal tab. Reset when the user types, so
    /// the next key always lands where they can see the cursor.
    term_scroll: std::cell::Cell<usize>,
    /// Shift is held. The terminal sends every key to the child, so the only
    /// way to give it scrollback keys is to ask for a modifier.
    shift: bool,
    /// Whether ctrl is down, as the last modifier event said. The dispatch below
    /// reads it; nothing else should.
    ctrl: bool,

    browser: crate::browser::Browser,
    browser_open: bool,
    pending_win: Option<WinAction>,

    /// The bar button held down, so a press that ends on the button it began on
    /// is a click and one that drifts off it is not.
    bar_down: Option<u64>,
    browser_active: bool,
    /// What the picker is picking for, put back to View as soon as a pick lands.
    pick_intent: PickIntent,
    /// The last opened files, newest first. Read once when the window is built
    /// and refreshed when a file opens, so the start screen never reads the
    /// disk on a frame.
    recents: Vec<crate::recents::Recent>,
    /// The chrome hit boxes from the last scene, kept because the panel is an
    /// overlay drawn after the content and it still needs them.
    base_hits_last: Vec<(u64, (f32, f32, f32, f32))>,
    
    compact: bool,
    /// Whether the bar is up in compact mode. At rest the bar is a strip and the
    /// window buttons are drawn with it or not at all, so this decides the whole
    /// top of the window and not only the bar's own ink.
    bar_up: bool,
    
    focus_mode: bool,
    
    view: u8,
    
    split: bool,
    
    pane_b: Option<String>,
    
    focus_pane: u8,
    
    split_ratio: f32,
    divider_drag: bool,
    
    content_rect: std::cell::Cell<(f32, f32, f32, f32)>,
    
    before_browser: Option<String>,
    tree_scroll: f32,
    
    tree_viewport: std::cell::Cell<f32>,
    
    tree_content: std::cell::Cell<f32>,
    
    lh_factor: std::cell::Cell<(f32, f32)>,
    
    dd_open: Option<u8>,
    
    dd_scroll: f32,
    dd_highlight: usize,
    
    notice: Option<std::borrow::Cow<'static, str>>,
    
    trace_input: bool,
    /// The `--frames` flag. A timing that prints on every Ctrl+T in a release
    /// build is a trace that ships, so it prints only when someone asked for it.
    stats_on: bool,
    
    pending_scroll: Option<f32>,
    
    scroll_seq: Vec<f32>,
    scroll_step: usize,
    
    frames_seen: u32,
    
    selected: Vec<usize>,
    
    ctx: Option<CtxMenu>,
    
    float_open: Option<u8>,
    /// The New file dialog, when it is open: the name being typed and where the
    /// file will land.
    new_file: Option<NewFile>,
    
    /// The docx edit surface, when a document is open for editing: the
    /// document itself, with the caret in it and the format's tools in the
    /// toolbar. One surface at a time, because there is one keyboard.
    docx_view: Option<crate::docx_view::DocxView>,
    /// Why the last Edit press could not open a document, with the path it
    /// was pressed on. The status line says it; a row that says "no editor"
    /// for a format that has one would be the window lying about itself.
    edit_error: Option<(String, String)>,
    
    float_scroll: f32,
    
    float_fh: std::cell::Cell<f32>,
    pick_scroll: std::cell::Cell<f32>,
    pick_view: std::cell::Cell<f32>,
    
    
    tabs_collapsed: bool,
    files_collapsed: bool,
    
    sidebar_hidden: bool,
    
    sidebar_w_override: Option<f32>,
    
    grip_drag: Option<(f32, f32)>,
    
    session_on: bool,
    
    session_saved: Session,
    
    sb_w_now: std::cell::Cell<f32>,
    
    ui_lang: crate::strings::Lang,
    
    ui_lang_cover: Vec<bool>,
    
    settings_path: Option<std::path::PathBuf>,
    
    menu_open: bool,
    menu_idx: Option<usize>,
    menu_anchor: (f32, f32, f32, f32),
    
    lang: crate::lang::Picker,
    
    previews: std::cell::RefCell<PreviewStore>,
    
    preview_seen: std::cell::Cell<u64>,
    
    preview_scroll: f32,
    preview_scroll_b: f32,
    
    preview_viewport: std::cell::Cell<f32>,
    preview_content: std::rc::Rc<std::cell::Cell<f32>>,
    
    folder: Option<FsTree>,
    
    glyphs: bool,
    /// The icon specimen sheet: every icon the window draws, at the three sizes
    /// it is asked for, so one capture can be judged as a set.
    ui_icon_sheet: bool,
    
    icon_sheet: bool,
    
    fams: bool,
    pair: bool,
    
    identities:
        std::cell::RefCell<std::collections::HashMap<String, Option<fileconv::sniff::Identified>>>,
    
    queue: std::sync::Arc<crate::work::Queue>,
    job_rx: Vec<std::sync::mpsc::Receiver<crate::work::Event>>,
    job_files: std::collections::HashMap<u64, std::path::PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
struct FileEntry {
    path: std::path::PathBuf,
    name: String,
    
    busy: bool,
    
    report: Option<fileconv::Outcome>,
    
    refusal: Option<fileconv::Refusal>,
    
    editing: bool,
    /// Edit was asked for this file and no editor exists for its format, so the
    /// pane says so in the list's own words instead of opening an editor that
    /// could not edit it.
    no_editor: bool,
    
    /// The job that last wrote a file for this entry. It outlives the job,
    /// because the queue is the only place that knows which name the output
    /// actually got, and the row has to be able to ask about it afterwards.
    job: Option<u64>,
}

/// The name a row and a tab are found by. Two files whose names match would
/// share one tab and one set of lookups, so a name that is already taken is
/// qualified with the folder it came from, and one still taken after that gets
/// a number. Every path that enters the list comes through here.
fn unique_name(abs: &std::path::Path, taken: &[String]) -> String {
    let base = abs
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| abs.to_string_lossy().into_owned());
    if !taken.contains(&base) {
        return base;
    }
    let folder = abs
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let qualified = if folder.is_empty() {
        base.clone()
    } else {
        format!("{folder}/{base}")
    };
    let mut cand = qualified.clone();
    let mut n = 2usize;
    while taken.contains(&cand) {
        cand = format!("{qualified} ({n})");
        n += 1;
    }
    cand
}

impl FileEntry {
    fn new(p: &std::path::Path, taken: &[String]) -> FileEntry {
        
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|d| d.join(p))
                .unwrap_or_else(|_| p.to_path_buf())
        };
        let name = unique_name(&abs, taken);
        FileEntry {
            path: abs,
            name,
            busy: false,
            report: None,
            refusal: None,
            editing: false,
            no_editor: false,
            job: None,
        }
    }
}

/// A recent file's label: the name first, then the folder it is in as the
/// context that tells two files of the same name apart. The name leads so the
/// row reads as a file rather than as a path, and the dot is the same separator
/// the status line already uses between facts.
fn recent_label(p: &std::path::Path) -> String {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned());
    match p.parent().and_then(|d| d.file_name()) {
        Some(dir) => format!("{}  \u{00b7}  {}", name, dir.to_string_lossy()),
        None => name,
    }
}

fn boxed(w: impl Widget + 'static) -> Box<dyn Widget> {
    Box::new(w)
}

/// A gap that takes horizontal room in a Row. `Gap` only carries height, so a
/// gap between leading and trailing children in a row needs a box of its own.
fn hspace(w: f32) -> Box<dyn Widget> {
    boxed(Sized {
        w,
        h: 0.0,
        child: boxed(Gap(0.0)),
    })
}

fn size_word(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 {
        sigha_base::law!(limits, not-a-limit, "a layout threshold in the window, not a limit on what the tool accepts");
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        sigha_base::law!(limits, not-a-limit, "a layout threshold in the window, not a limit on what the tool accepts");
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn page_indicator_text(lang: crate::strings::Lang, cur: String, total: String) -> String {
    fill2(crate::strings::s(lang).page_of, &cur, &total)
}

// The drawn pages stop at a limit, but the document knows how many pages it
// has. The indicator counts the document, so a reader is never told the
// preview is the whole of a longer file.
fn page_indicator_for(
    lang: crate::strings::Lang,
    preview: &Preview,
    top: usize,
    num: impl Fn(usize) -> String,
) -> Option<String> {
    match preview {
        Preview::Pages { total, .. } if *total > 1 => {
            Some(page_indicator_text(lang, num(top), num(*total)))
        }
        _ => { sigha_base::law!(catchall); None },
    }
}

// When the preview holds fewer pages than the document has, it says how many
// it is showing and out of how many.
fn pages_shown_note(
    lang: crate::strings::Lang,
    preview: &Preview,
    num: impl Fn(usize) -> String,
) -> Option<String> {
    match preview {
        Preview::Pages { pages, total, .. } if pages.len() < *total => Some(fill2(
            crate::strings::s(lang).pages_shown_of,
            &num(pages.len()),
            &num(*total),
        )),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn word_says_something(t: &crate::strings::S, word: &str) -> bool {
    word != t.ready_add
}

fn name_column(text_w: f32, word_shown: bool) -> f32 {
    if word_shown {
        (text_w - ROW_WORD_W - 8.0).max(40.0)
    } else {
        text_w.max(40.0)
    }
}

fn row_word(t: &crate::strings::S, dir: bool, accepted: bool) -> &'static str {
    if dir {
        t.folder
    } else if accepted {
        t.ready_add
    } else {
        t.unsupported
    }
}

fn fill2(t: &str, a: &str, b: &str) -> String {
    match t.split_once("{}") {
        Some((head, tail)) => format!("{head}{a}{}", tail.replacen("{}", b, 1)),
        None => t.to_string(),
    }
}

const PAGE_GAP: f32 = 16.0;

fn page_blocks(pages: &[Page], w: f32, h: f32) -> Vec<(f32, f32)> {
    pages
        .iter()
        .map(|pg| {
            
            let k = (w / pg.w as f32).min(h / pg.h as f32).min(1.0);
            (pg.w as f32 * k, pg.h as f32 * k)
        })
        .collect()
}

const DEMO_NAMES: [&str; 6] = [
    "تقرير-السنة.docx",
    "الفاتورة 2026.pdf",
    "scan-محرر-الأخبار.png",
    "ملاحظات.txt",
    "مقال-قصير.html",
    "بيانات.csv",
];

const DEMO_MD: &str =
    "# الفاتورة رقم ٤٥٨\n\nتقرير السنة المالية ٢٠٢٦، الدفعة الأولى.\n\n- البند الأول\n- البند الثاني\n- PDF 2026 — البند المختلط\n";
const DEMO_TXT: &str =
    "ملاحظات الاجتماع\nالبند الأول\nالبند الثاني\n";
const DEMO_HTML: &str = "<html dir=\"rtl\"><body><h1>مقال قصير</h1><p>فقرة أولى بالعربية.</p></body></html>";
const DEMO_CSV: &str =
    "الاسم,المبلغ\nأحمد,٢٧\nسارة,٣١\n";

const DEMO_PNG: (u32, u32) = (240, 160);

fn demo_dir() -> std::path::PathBuf {
    // One directory, not one per call, and two tests can reach it at the same time: the one
    // that assembles a demo writes the seeds here, and the one that opens a tab compares a
    // path against this directory and reads nothing out of it. Only one of them writes, so
    // they do not race over a file. A second writer would make this the shared scratch path
    // that made the audio matrix flake, and it would need a directory per call.
    std::env::temp_dir().join("sigha-demo")
}

fn demo_doc() -> Option<std::path::PathBuf> {
    doc_from(std::env::var("SIGHA_DEMO_DOC").ok().as_deref())
}

fn doc_from(raw: Option<&str>) -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(raw?.trim());
    if p.is_file() { Some(p) } else { None }
}

const SEED_STAMP: &str = ".seed";

static SEED_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn fixture_version() -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for n in DEMO_NAMES {
        eat(n.as_bytes());
        eat(b"\0");
    }
    eat(DEMO_MD.as_bytes());
    eat(DEMO_TXT.as_bytes());
    eat(DEMO_HTML.as_bytes());
    eat(DEMO_CSV.as_bytes());
    eat(&DEMO_PNG.0.to_le_bytes());
    eat(&DEMO_PNG.1.to_le_bytes());
    h
}

fn read_seed_stamp(text: &str, version: u64) -> Option<Vec<(String, u64)>> {
    let mut lines = text.lines();
    if lines.next()?.trim().parse::<u64>().ok()? != version {
        return None;
    }
    let mut out = Vec::new();
    for line in lines {
        let (len, name) = line.split_once('\t')?;
        out.push((name.to_string(), len.trim().parse().ok()?));
    }
    Some(out)
}

fn seed_demo_files(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    let version = fixture_version();
    let stamp_path = dir.join(SEED_STAMP);
    let known = std::fs::read_to_string(&stamp_path)
        .ok()
        .and_then(|t| read_seed_stamp(&t, version));
    
    let ours = |name: &str| -> bool {
        known
            .as_ref()
            .and_then(|k| k.iter().find(|(n, _)| n == name))
            .map(|(_, len)| {
                std::fs::metadata(dir.join(name))
                    .map(|m| m.len() == *len)
                    .unwrap_or(false)
            })
            .unwrap_or(false)
    };
    
    let tag = format!(
        "{}-{}",
        std::process::id(),
        SEED_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let put = |name: &str, bytes: &[u8]| {
        let tmp = dir.join(format!(".seed-{tag}.{}", seed_ext(name)));
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(name));
        }
    };
    
    for name in [DEMO_NAMES[0], DEMO_NAMES[1]] {
        if ours(name) {
            continue;
        }
        let tmp_md = dir.join(format!(".seed-{tag}.md"));
        let tmp_out = dir.join(format!(".seed-{tag}.{}", seed_ext(name)));
        if std::fs::write(&tmp_md, DEMO_MD).is_ok() {
            let mut a = fileconv::Args::default();
            a.input = tmp_md.to_string_lossy().into_owned();
            a.target = tmp_out.to_string_lossy().into_owned();
            let _ = fileconv::convert(&a);
            let _ = std::fs::remove_file(&tmp_md);
            if std::fs::metadata(&tmp_out).map(|m| m.len() > 0).unwrap_or(false) {
                let _ = std::fs::rename(&tmp_out, dir.join(name));
            }
        }
    }
    if !ours(DEMO_NAMES[2]) {
        let img = fileconv::pix::Rgb8::from_fn(DEMO_PNG.0, DEMO_PNG.1, |x, y| {
            [
                (x * 255 / DEMO_PNG.0) as u8,
                (y * 255 / DEMO_PNG.1) as u8,
                150,
            ]
        });
        let tmp = dir.join(format!(".seed-{tag}.png"));
        let _ = fileconv::png_write::save(&fileconv::pix::Pix::Rgb8(img), &tmp.to_string_lossy());
        let _ = std::fs::rename(&tmp, dir.join(DEMO_NAMES[2]));
    }
    for (name, bytes) in [
        (DEMO_NAMES[3], DEMO_TXT.as_bytes()),
        (DEMO_NAMES[4], DEMO_HTML.as_bytes()),
        (DEMO_NAMES[5], DEMO_CSV.as_bytes()),
    ] {
        if !ours(name) {
            put(name, bytes);
        }
    }
    
    let mut stamp = format!("{version}\n");
    for name in DEMO_NAMES {
        let len = std::fs::metadata(dir.join(name))
            .map(|m| m.len())
            .unwrap_or(0);
        stamp.push_str(&format!("{len}\t{name}\n"));
    }
    let tmp = dir.join(format!(".seed-{tag}.stamp"));
    if std::fs::write(&tmp, stamp.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &stamp_path);
    }
}

fn seed_ext(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or("bin")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CtxItem {
    Convert,
    Edit,
    Info,
    View,
    Save,
    
    /// Make a file in the folder new files land in. It is a folder's item
    /// rather than a file's: a folder is where a new file belongs, and the
    /// menu on a file is about the file it is on.
    NewFile,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CtxTarget {
    File,
    Folder,
}

const CTX_LISTS: &[(CtxTarget, bool, &[CtxItem])] = &[
    (
        CtxTarget::File,
        false,
        &[CtxItem::Convert, CtxItem::Edit, CtxItem::Info],
    ),
    (
        CtxTarget::File,
        true,
        &[CtxItem::Convert, CtxItem::Info, CtxItem::View, CtxItem::Save],
    ),
    
    (CtxTarget::Folder, false, &[CtxItem::NewFile, CtxItem::Info]),
];

struct CtxMenu {
    target: CtxTarget,
    idx: usize,
    at: (f32, f32),
}

/// Why the New file dialog is still open. A refusal is a line under the field,
/// not a closed dialog: a name that is taken is a reason to type another name,
/// not a reason to lose the one that was typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NewFileErr {
    /// Something is already at that name in the folder the file would land in.
    Taken,
    /// The write did not happen, for a reason the dialog does not name.
    Failed,
}

/// The name being typed in the New file dialog, and the part of it the next
/// keystroke replaces.
struct NewFile {
    field: String,
    caret: usize,
    /// The characters a keystroke replaces, when the dialog opened with part of
    /// the name selected. The stem is selected so that typing a name does not
    /// begin with a delete.
    sel: Option<(usize, usize)>,
    /// Where the file lands, decided when the dialog opens: a folder read again
    /// at the moment of writing could be a different folder from the one the
    /// person was looking at.
    dir: std::path::PathBuf,
    why: Option<NewFileErr>,
}

impl NewFile {
    /// The dialog as it opens over `dir`: `untitled-1`, with its stem selected.
    /// The whole name is the stem, because the name it offers has no extension.
    fn new(dir: std::path::PathBuf) -> NewFile {
        let field = NEW_FILE_NAME.to_string();
        let n = field.chars().count();
        NewFile {
            field,
            caret: n,
            sel: Some((0, n)),
            dir,
            why: None,
        }
    }

    fn chars(&self) -> Vec<char> {
        self.field.chars().collect()
    }

    /// Take out the selected characters, if there are any, and say where the
    /// caret sits afterwards.
    fn cut(&mut self) -> usize {
        match self.sel.take() {
            Some((a, b)) => {
                let mut v = self.chars();
                let lo = a.min(b).min(v.len());
                let hi = a.max(b).min(v.len());
                v.drain(lo..hi);
                self.field = v.into_iter().collect();
                self.caret = lo;
                lo
            }
            None => self.caret.min(self.chars().len()),
        }
    }

    fn type_char(&mut self, c: char) {
        let at = self.cut();
        let mut v = self.chars();
        v.insert(at.min(v.len()), c);
        self.field = v.into_iter().collect();
        self.caret = at + 1;
        self.why = None;
    }

    fn backspace(&mut self) {
        if self.sel.is_some() {
            self.cut();
        } else {
            let mut v = self.chars();
            if self.caret > 0 && self.caret <= v.len() {
                v.remove(self.caret - 1);
                self.field = v.into_iter().collect();
                self.caret -= 1;
            }
        }
        self.why = None;
    }

    fn move_caret(&mut self, by: i32) {
        let n = self.chars().len() as i32;
        self.caret = (self.caret as i32 + by).clamp(0, n) as usize;
        self.sel = None;
    }

    /// The name the file gets: what was typed, with `.txt` after it when the
    /// name has no extension of its own.
    fn file_name(&self) -> String {
        let typed = self.field.trim().to_string();
        let named = std::path::Path::new(&typed)
            .extension()
            .is_some_and(|e| !e.is_empty());
        if named {
            typed
        } else {
            format!("{typed}.txt")
        }
    }
}

/// The folder a new file lands in: `~/sigha`. The folder is made at the moment
/// the file is written, not here, so opening the dialog and closing it again
/// leaves the home folder as it was.
fn new_file_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    Some(home.join("sigha"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IconState {
    Disabled,
    Off,
    Hot,
    On,
    OnHot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct IconFace {
    pub glyph: theme::Rgba,
    
    pub fill: Option<theme::Rgba>,
}

pub(crate) fn icon_face(state: IconState) -> IconFace {
    match state {
        IconState::Disabled => IconFace {
            glyph: theme::TEXT_DISABLED,
            fill: Some(theme::BG_SUNKEN),
        },
        IconState::Off => IconFace {
            glyph: theme::TEXT_SECONDARY,
            fill: None,
        },
        IconState::Hot => IconFace {
            glyph: theme::TEXT_PRIMARY,
            fill: Some(theme::BG_HOVER),
        },
        IconState::On => IconFace {
            glyph: theme::TEXT_PRIMARY,
            fill: Some(theme::BG_SELECTED),
        },
        
        IconState::OnHot => IconFace {
            glyph: theme::TEXT_PRIMARY,
            fill: Some(theme::BG_SELECTED),
        },
    }
}

pub(crate) fn icon_state(enabled: bool, on: bool, hot: bool) -> IconState {
    match (enabled, on, hot) {
        (false, _, _) => IconState::Disabled,
        (true, true, true) => IconState::OnHot,
        (true, true, false) => IconState::On,
        (true, false, true) => IconState::Hot,
        (true, false, false) => IconState::Off,
    }
}

impl Demo {
    pub fn new() -> Demo {
        Demo::assemble(std::env::var("SIGHA_DEMO").ok(), false)
    }

    fn assemble(raw: Option<String>, seed_files: bool) -> Demo {
        let plain = raw.as_deref().map(str::is_empty).unwrap_or(true) && !seed_files;
        
        let persist = plain && !cfg!(test);
        let remembered = if persist {
            crate::fs_tree::load_folder()
        } else {
            None
        };
        Demo::assemble_with(raw, seed_files, Launch { plain, remembered, persist })
    }

    fn assemble_with(raw: Option<String>, seed_files: bool, launch: Launch) -> Demo {
        let raw_seeds = raw.unwrap_or_default();
        let seeds: Vec<&str> = raw_seeds.split('+').collect();
        
        let files: Vec<FileEntry> = if !seed_files && raw_seeds.is_empty() {
            Vec::new()
        } else {
            
            let demo_dir = demo_dir();
            seed_demo_files(&demo_dir);
            let mut taken: Vec<String> = Vec::new();
            let mut out = Vec::new();
            for n in DEMO_NAMES.iter() {
                let e = FileEntry::new(&demo_dir.join(n), &taken);
                taken.push(e.name.clone());
                out.push(e);
            }
            out
        };
        let mut d = Demo {
            frames_rendered: 0,
            text_lost: Vec::new(),
            lost_for: None,
            last_secs: 0,
            pointer: (0.0, 0.0),
            pressed: None,
            hits: Vec::new(),
            scroll_hint: None,
            files,
            hover_file: None,
            demo_hot: None,
            in_drop_batch: false,
            tabs: Vec::new(),
            preview: None,
            active: None,
            tab_scroll: Vec::new(),
            last_target: None,
            ocr_idx: 0,
            focus: None,
            theme_open: false,
            theme_mode: 0,
            accent_i: 3,
            accent_steps: 2,
            term: None,
            term_px: std::cell::Cell::new((0.0, 0.0)),
            term_rect: std::rc::Rc::new(std::cell::Cell::new((0.0, 0.0, 0.0, 0.0, 0.0, 0.0))),
            term_held: None,
            term_sel: std::rc::Rc::new(std::cell::RefCell::new(None)),
            term_drag: false,
            term_sel_kept: 0,
            term_scroll: std::cell::Cell::new(0),
            shift: false,
            ctrl: false,
            browser: crate::browser::Browser::new(),
            browser_open: false,
            pending_win: None,
            bar_down: None,
            browser_active: false,
            pick_intent: PickIntent::View,
            recents: crate::recents::load(),
            base_hits_last: Vec::new(),
            compact: false,
            bar_up: false,
            focus_mode: false,
            split: false,
            pane_b: None,
            focus_pane: 0,
            split_ratio: 0.5,
            divider_drag: false,
            content_rect: std::cell::Cell::new((0.0, 0.0, 0.0, 0.0)),
            view: 0,
            before_browser: None,
            tree_scroll: 0.0,
            tree_viewport: std::cell::Cell::new(0.0),
            tree_content: std::cell::Cell::new(0.0),
            lh_factor: std::cell::Cell::new((0.0, 0.0)),
            dd_open: None,
            dd_scroll: 0.0,
            dd_highlight: 0,
            notice: None,
            trace_input: std::env::var("SIGHA_TRACE_INPUT").ok().as_deref() == Some("1"),
            stats_on: false,
            
            pending_scroll: std::env::var("SIGHA_SCROLL_ROWS")
                .ok()
                .and_then(|v| v.split(',').next().and_then(|x| x.trim().parse::<f32>().ok()))
                .filter(|v| *v != 0.0),
            scroll_seq: std::env::var("SIGHA_SCROLL_ROWS")
                .ok()
                .map(|v| v.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).filter(|x| *x != 0.0).collect())
                .unwrap_or_default(),
            scroll_step: 0,
            frames_seen: 0,
            selected: Vec::new(),
            ctx: None,
            float_open: None,
            new_file: None,
            docx_view: None,
            edit_error: None,
            float_scroll: 0.0,
            float_fh: std::cell::Cell::new(FLOAT_H),
            pick_scroll: std::cell::Cell::new(0.0),
            pick_view: std::cell::Cell::new(0.0),
            tabs_collapsed: false,
            files_collapsed: false,
            // A list with nothing in it starts put away; the chevron opens it.
            sidebar_hidden: true,
            sidebar_w_override: None,
            session_on: false,
            session_saved: Session::default(),
            grip_drag: None,
            sb_w_now: std::cell::Cell::new(280.0),
            lang: crate::lang::Picker::new(),
            
            ui_lang: if launch.persist {
                crate::settings::ui_lang()
            } else {
                crate::strings::Lang::from_env()
            },
            settings_path: None,
            ui_lang_cover: crate::text::fonts_cover_all(
                &crate::strings::SETTINGS
                    .iter()
                    .map(|r| r.sample)
                    .collect::<Vec<_>>(),
            ),
            menu_open: false,
            menu_idx: None,
            menu_anchor: (0.0, 0.0, 0.0, 0.0),
            previews: std::cell::RefCell::new(PreviewStore::new()),
            preview_seen: std::cell::Cell::new(0),
            identities: std::cell::RefCell::new(std::collections::HashMap::new()),
            queue: crate::work::Queue::new(),
            job_rx: Vec::new(),
            job_files: std::collections::HashMap::new(),
            preview_scroll: 0.0,
            preview_scroll_b: 0.0,
            preview_viewport: std::cell::Cell::new(0.0),
            preview_content: std::rc::Rc::new(std::cell::Cell::new(0.0)),
            folder: None,
            glyphs: seeds.contains(&"glyphs"),
            ui_icon_sheet: seeds.contains(&"uicons"),
            icon_sheet: seeds.contains(&"icons"),
            fams: seeds.contains(&"fams"),
            pair: seeds.contains(&"pair"),
            persist: launch.persist,
        };
        
        if launch.plain {
            d.folder = launch.remembered.map(FsTree::open);
            d.new_tab();
        }
        
        if d.files.len() >= 2 {
            d.open_tab(&d.files[0].name.clone());
            d.open_tab(&d.files[1].name.clone());
        }
        
        if seeds.contains(&"ctx") {
            if d.files.len() >= 3 {
                d.selected = vec![0, 2];
            }
            d.open_ctx_at(300.0, 300.0, CtxTarget::File, None);
        }
        
        for seed in seeds {
            match seed {
                
                "blank" => {
                    d.files.clear();
                    d.tabs.clear();
                    d.active = None;
                    d.pane_b = None;
                    d.split = false;
                }
                "hover_btn" => d.pointer = (880.0, 35.0),
                "press_btn" => {
                    d.pointer = (880.0, 35.0);
                    d.pressed = Some(ID_ACTION);
                }
                "hover_row" => d.pointer = (880.0, 320.0),
                "focus_row" => d.focus = Some(ID_TREE + 100),
                
                "newfile" => d.open_new_file(),
                "newfile_taken" => {
                    d.open_new_file();
                    if let Some(nf) = d.new_file.as_mut() {
                        nf.why = Some(NewFileErr::Taken);
                    }
                }
                "browse" => d.open_browser(),
                
                "browse_folders" => {
                    d.open_browser();
                    d.browser.mode = crate::browser::Mode::Folders;
                    d.browser.reload();
                }
                "browse_err" => {
                    d.open_browser();
                    d.browser
                        .open(std::path::Path::new("/definitely/not/here"));
                }
                
                "tree" => {
                    let p = std::env::var("SIGHA_DEMO_FOLDER")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|_| {
                            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("/"))
                        });
                    let mut t = FsTree::open(p);
                    
                    if let Some(first) = t.rows.iter().find(|r| r.dir).map(|r| r.path.clone()) {
                        t.toggle(&first);
                    }
                    d.folder = Some(t);
                }
                "home" => {
                    d.tabs.clear();
                    d.tab_scroll.clear();
                    d.active = None;
                }
                
                "wide" => {
                    d.sidebar_w_override = Some(220.0);
                }
                "folded" => {
                    d.files_collapsed = true;
                }
                "compact" => d.compact = true,
                "focus" => {
                    d.compact = true;
                    d.focus_mode = true;
                }
                "reveal" => {
                    d.compact = true;
                    d.pointer = (if d.chrome_rtl() { 899.0 } else { 1.0 }, 300.0);
                }
                "settings" => {
                    d.view = VIEW_SETTINGS;
                    d.compact = false;
                }
                
                "shot_lang_closed" => {
                    d.view = VIEW_SETTINGS;
                    d.compact = false;
                    if let Some(code) = fileconv::lang::LANGUAGES
                        .iter()
                        .max_by_key(|l| l.native.chars().count())
                        .map(|l| l.code)
                    {
                        d.lang.choose(Some(code.to_string()));
                    }
                }
                
                "shot_select_all" => {
                    d.selected = (0..d.files.len()).collect();
                }
                
                "shot_active_hover" => {
                    if let Some(f) = d.files.get(1) {
                        d.active = Some(f.name.clone());
                    }
                    d.demo_hot = Some(ID_FILE_ROW0 + 1);
                }
                
                "shot_row_hover" => {
                    d.demo_hot = Some(ID_FILE_ROW0 + 2);
                }
                
                "shot_page" => d.seed_page(),
                
                "shot_page_select" => {
                    d.seed_page();
                    if d.files.len() > 2 {
                        d.selected = vec![2];
                    }
                }
                
                "shot_hover_pair" => {
                    d.seed_page();
                    if d.files.len() > 3 {
                        d.selected = vec![3];
                        d.demo_hot = Some(ID_FILE_ROW0 + 2);
                    }
                }
                "shot_lang_open" => {
                    d.view = VIEW_SETTINGS;
                    d.compact = false;
                    d.dd_open = Some(1);
                }
                
                "shot_lang_bottom" => {
                    d.view = VIEW_SETTINGS;
                    d.compact = false;
                    d.click(ID_LANG_ROW_SETTING);
                    for _ in 0..8 {
                        d.handle(&Event::Scroll { dx: 0.0, dy: -1.0 });
                    }
                }
                
                "settings_qari" => {
                    d.view = VIEW_SETTINGS;
                    d.compact = false;
                    
                    d.lang = crate::lang::Picker::with_state(&[], Ok(()));
                    d.lang.choose_engine(fileconv::ocr::OcrEngine::Qari);
                }
                
                "tabview" => {
                    d.view = VIEW_TREE;
                    d.compact = false;
                }
                
                "ctxat" => {
                    
                    let i = d.show_seeded_pdf();
                    d.open_ctx_at(900.0, 430.0, CtxTarget::File, Some(i));
                }
                
                "hidden" => {
                    d.open_browser();
                    d.browser.show_hidden = true;
                    d.browser.reload();
                }
                "convertwin" => {
                    
                    let i = d.show_seeded_pdf();
                    d.open_ctx_at(900.0, 430.0, CtxTarget::File, Some(i));
                    d.ctx_action(CtxItem::Convert);
                }
                
                "editlist" => {
                    let file = if d.files.is_empty() { None } else { Some(0) };
                    d.open_ctx_at(900.0, 430.0, CtxTarget::File, file);
                    d.ctx_action(CtxItem::Edit);
                    d.open_ctx_at(900.0, 430.0, CtxTarget::File, file);
                }
                
                // The document itself as the editor, with the caret in it and
                // the docx tools in the toolbar: the frame a person sees when
                // they press Edit.
                "edit" => {
                    let demo_dir = demo_dir();
                    let _ = std::fs::create_dir_all(&demo_dir);
                    seed_demo_files(&demo_dir);
                    // A document named on the command line is the one to edit,
                    // which is what a frame of a real file needs.
                    let path = demo_doc().unwrap_or_else(|| demo_dir.join(DEMO_NAMES[0]));
                    if !d.files.iter().any(|f| f.path == path) {
                        d.files.push(d.entry(&path));
                    }
                    d.selected = vec![d.files.len() - 1];
                    d.begin_edit(&path);
                }
                
                // The same editor after a person has typed in it: a frame of a
                // caret sitting still proves the document is on screen, not that
                // a keystroke reaches it. The word in the middle is bold because
                // it was typed with the bold button on, which is the toolbar
                // acting on the run under the caret.
                "edit_typed" => {
                    let demo_dir = demo_dir();
                    let _ = std::fs::create_dir_all(&demo_dir);
                    seed_demo_files(&demo_dir);
                    let path = demo_doc().unwrap_or_else(|| demo_dir.join(DEMO_NAMES[0]));
                    if !d.files.iter().any(|f| f.path == path) {
                        d.files.push(d.entry(&path));
                    }
                    d.selected = vec![d.files.len() - 1];
                    d.begin_edit(&path);
                    if let Some(view) = d.edit_view() {
                        for ch in "Q4 numbers ".chars() {
                            view.handle(&Event::Text(ch), false, false);
                        }
                        // Bold is a property of a run, so the word is selected
                        // first and the toolbar's B is what changes it: the
                        // frame then shows a typed word, a bold word and the
                        // button lit because the caret is inside it.
                        for _ in 0..7 {
                            view.handle(&Event::Key { key: Key::Left, pressed: true }, false, true);
                        }
                        view.handle(&Event::Text('b'), true, false);
                        view.handle(&Event::Key { key: Key::Right, pressed: true }, false, false);
                    }
                }
                
                "folderlist" => {
                    d.open_ctx_at(900.0, 430.0, CtxTarget::Folder, None);
                }
                "drag" => {
                    d.compact = false;
                    d.hover_file = Some(d.files[0].name.clone());
                }
                
                "one" => {
                    d.compact = false;
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                "four" => {
                    d.compact = false;
                    for i in 0..4.min(d.files.len()) {
                        let n = d.files[i].name.clone();
                        d.open_tab(&n);
                    }
                    d.files[0].busy = true;
                }
                
                "splitdocs" => {
                    d.compact = false;
                    let a = d.files[1].name.clone();
                    d.open_tab(&a);
                    let b = d.files[3].name.clone();
                    d.open_tab(&b);
                    d.active = Some(a);
                    d.pane_b = Some(b);
                    d.split = true;
                    d.focus_pane = 1;
                    d.preview_scroll = 180.0;
                    d.preview_scroll_b = 24.0;
                }
                
                "targets" => {
                    d.compact = false;
                    if let Some(p) = demo_doc() {
                        d.files.insert(0, d.entry(&p));
                        let n = d.files[0].name.clone();
                        d.open_tab(&n);
                        d.selected = vec![0];
                    } else if let Some(f) = d.files.first() {
                        let n = f.name.clone();
                        d.open_tab(&n);
                        d.selected = vec![0];
                    }
                    d.float_open = Some(0);
                    d.float_scroll = 0.0;
                }
                "pages" => {
                    d.compact = false;
                    match demo_doc() {
                        Some(p) => {
                            d.files.insert(0, d.entry(&p));
                            let n = d.files[0].name.clone();
                            d.open_tab(&n);
                        }
                        None => {
                            let n = d.files[1].name.clone();
                            d.open_tab(&n);
                        }
                    }
                }
                "pages2" => {
                    d.compact = false;
                    match demo_doc() {
                        Some(p) => {
                            d.files.insert(0, d.entry(&p));
                            let n = d.files[0].name.clone();
                            d.open_tab(&n);
                        }
                        None => {
                            let n = d.files[1].name.clone();
                            d.open_tab(&n);
                        }
                    }
                    d.preview_scroll = 1000.0;
                }
                
                "lies" => {
                    d.compact = false;
                    let dir = demo_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let src = dir.join("scan-محرر-الأخبار.png");
                    let lie = dir.join("صورة-الفاتورة.pdf");
                    if let Ok(bytes) = std::fs::read(&src) {
                        let _ = std::fs::write(&lie, bytes);
                    }
                    d.files.insert(0, d.entry(&lie));
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                
                "damaged" => {
                    d.compact = false;
                    let dir = demo_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let bad = dir.join("تقرير-متضرر.txt");
                    let mut bytes = "تقرير الربع الرابع\n".as_bytes().to_vec();
                    bytes.push(0xE9);
                    bytes.extend_from_slice(b"\n");
                    let _ = std::fs::write(&bad, &bytes);
                    for n in ["تقرير-متضرر.md", "تقرير-متضرر-2.md", "تقرير-متضرر.pdf.bak"] {
                        let _ = std::fs::remove_file(dir.join(n));
                    }
                    d.files.insert(0, d.entry(&bad));
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                
                "repaired" => {
                    d.compact = false;
                    let dir = demo_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let bad = dir.join("تقرير-متضرر.txt");
                    
                    let mut bytes = "تقرير الربع الرابع\n".as_bytes().to_vec();
                    bytes.push(0xE9);
                    bytes.extend_from_slice(b"\n");
                    let _ = std::fs::write(&bad, &bytes);
                    let out = dir.join("تقرير-متضرر-out.txt");
                    let _ = std::fs::remove_file(&out);
                    let mut args = fileconv::Args::default();
                    args.input = bad.to_string_lossy().into_owned();
                    args.target = out.to_string_lossy().into_owned();
                    let report = fileconv::convert_detailed(&args).ok();
                    let mut e = d.entry(&bad);
                    e.report = report;
                    d.files.insert(0, e);
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                
                "unread" => {
                    d.compact = false;
                    let dir = demo_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let p = dir.join("تقرير-صفحتان.pdf");
                    let _ = std::fs::write(&p, pdf_with_one_unread_page());
                    d.files.insert(0, d.entry(&p));
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                "broken" => {
                    let p = demo_dir().join("تقرير-الربع.pdf");
                    d.files.insert(0, d.entry(&p));
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                "split" => {
                    d.compact = false;
                    for i in 0..2.min(d.files.len()) {
                        let n = d.files[i].name.clone();
                        d.open_tab(&n);
                    }
                    d.pane_b = d
                        .tabs
                        .iter()
                        .find(|t| Some(t.as_str()) != d.active.as_deref())
                        .cloned();
                    d.split = true;
                    d.focus_pane = 1;
                    d.files[0].busy = true;
                }
                "splitdrag" => {
                    d.compact = false;
                    for i in 0..2.min(d.files.len()) {
                        let n = d.files[i].name.clone();
                        d.open_tab(&n);
                    }
                    d.pane_b = d
                        .tabs
                        .iter()
                        .find(|t| Some(t.as_str()) != d.active.as_deref())
                        .cloned();
                    d.split = true;
                    d.focus_pane = 1;
                    d.divider_drag = true;
                }
                "tabs" => {
                    d.compact = false;
                    let n1 = d.files[0].name.clone();
                    d.open_tab(&n1);
                    let n2 = d.files[1].name.clone();
                    d.open_tab(&n2);
                    d.files[0].busy = true;
                }
                
                "newtab" => {
                    let n = d.files[0].name.clone();
                    d.open_tab(&n);
                }
                
                "txt" => {
                    let n = d.files[3].name.clone();
                    d.open_tab(&n);
                }
                "img" => {
                    let n = d.files[2].name.clone();
                    d.open_tab(&n);
                }
                
                "scrolled" => {
                    d.preview_scroll = 240.0;
                }
                "preview" => {
                    d.tabs.clear();
                    d.tab_scroll.clear();
                    d.active = None;
                    d.preview = Some(d.files[0].name.clone());
                }
                
                "latin" => {
                    let dir = demo_dir();
                    d.files.insert(0, d.entry(&dir.join("report.pdf")));
                }
                "menu" => {
                    d.menu_open = true;
                    d.menu_idx = Some(0);
                }
                "lang" => d.lang.set_text(
                    "تقرير السنة المالية ٢٠٢٦ — الفاتورة رقم ٤٥٨، الدفعة الأولى",
                    crate::strings::Lang::Ar,
                ),
                _ => {}
            }
        }
        d
    }

    fn t(&self) -> &'static crate::strings::S {
        crate::strings::s(self.ui_lang)
    }

    /// The direction of the window itself: its panels, its menus, its own
    /// labels. It is the interface language's, and it is not the answer to
    /// which way a document runs - that is the document's own, asked of the
    /// text (`content_dir`, and `bidi::paragraph_dir` under it).
    fn chrome_rtl(&self) -> bool {
        self.ui_lang.rtl()
    }

    /// Which side the files panel takes. It is on the right, and the mirror
    /// case is the reading order flipping rather than a second layout: in a
    /// right-to-left window the panel is the mirror of this one, which is the
    /// same window read the other way.
    fn panel_left(&self) -> bool {
        !self.chrome_rtl()
    }

    fn repair_words(&self, what: &fileconv::repair::RepairKind) -> String {
        use fileconv::repair::RepairKind as K;
        use crate::strings::{counted, Noun};
        let l = self.ui_lang;
        let t = self.t();
        match *what {
            K::Xref { objects } => t.rep_xref.replace("{}", &counted(l, Noun::Object, objects)),
            K::ZipDirectory { entries } => t.rep_zip.replace("{}", &counted(l, Noun::Entry, entries)),
            K::JpegTail => t.rep_jpeg.to_string(),
            K::Utf8 { replaced } => t.rep_utf8.replace("{}", &self.num(replaced)),
            K::Cp1256 { chars } => t.rep_cp1256.replace("{}", &self.num(chars)),
            K::Utf16 { chars } => t.rep_utf16.replace("{}", &self.num(chars)),
            K::PngCrc { fixed, dropped } => {
                let mut s = t.rep_png.replace("{}", &counted(l, Noun::Chunk, fixed));
                if dropped > 0 {
                    s.push_str(&t.rep_png_dropped.replace("{}", &counted(l, Noun::BadChunk, dropped)));
                }
                s
            }
        }
    }

    fn num(&self, n: usize) -> String {
        crate::strings::num(self.ui_lang, n)
    }

    pub fn hit_name_at(&self, x: f32, y: f32) -> Option<&'static str> {
        self.hit_at(x, y).map(id_name)
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<u64> {
        hit_in(&self.hits, x, y)
    }

    fn hit_rect(&self, id: u64) -> Option<(f32, f32, f32, f32)> {
        self.hits
            .iter()
            .rev()
            .find(|(hid, _)| *hid == id)
            .map(|(_, r)| *r)
    }

    pub fn take_scroll_hint(&mut self) -> Option<((f32, f32, f32, f32), f32)> {
        self.scroll_hint.take()
    }

    fn hot(&self, id: u64) -> bool {
        if self.demo_hot == Some(id) {
            return true;
        }
        self.hit_at(self.pointer.0, self.pointer.1) == Some(id)
    }

    pub fn paste(&mut self, s: String) {
        // The terminal takes text, not paths. Without this branch a paste with
        // the terminal in front is read as a list of file paths and nothing
        // reaches the child at all.
        if self.active.as_deref() == Some(TERM_TAB)
            && let Some(term) = self.term.as_mut() {
                term.paste(&s);
                return;
            }
        
        if self.browser_active && self.browser.editing {
            for c in s.trim().trim_matches('"').chars() {
                self.browser.type_char(c);
            }
            return;
        }
        
        let before = self.files.len();
        let mut saw_any = false;
        let mut skipped = 0usize;
        let mut opened_folder = false;
        for line in s.lines() {
            let line = line.trim().trim_matches('"').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            saw_any = true;
            let path = line.strip_prefix("file://").unwrap_or(line);
            
            let pb = std::path::Path::new(path);
            if pb.is_dir() {
                self.open_folder(pb.to_path_buf());
                opened_folder = true;
            } else if pb.is_file() {
                self.add_path(path);
            } else {
                skipped += 1;
            }
        }
        if self.files.len() == before && !opened_folder {
            self.notice = Some(std::borrow::Cow::Borrowed(if saw_any {
                self.t().paste_no_path
            } else {
                self.t().paste_empty
            }));
        } else if skipped > 0 {
            
            self.notice = Some(std::borrow::Cow::Owned(
                crate::strings::skipped_line(self.ui_lang, skipped),
            ));
        } else {
            self.notice = None;
        }
    }

    fn entry(&self, p: &std::path::Path) -> FileEntry {
        let taken: Vec<String> = self.files.iter().map(|f| f.name.clone()).collect();
        FileEntry::new(p, &taken)
    }

    fn add_paths(&mut self, paths: &[std::path::PathBuf]) {
        if paths.is_empty() {
            return;
        }
        let before = self.files.len();
        for p in paths {
            self.files.insert(0, self.entry(p));
        }
        let added = self.files.len() - before;
        for i in 0..added {
            let name = self.files[i].name.clone();
            self.open_tab(&name);
        }
        self.hover_file = None;
        self.selected = (0..added).collect();
        // Selecting a file shows the file. Convert is on the context menu, so
        // nothing opens over the window because a file arrived.
        self.browser_active = false;
        let intent = std::mem::replace(&mut self.pick_intent, PickIntent::View);
        if added == 0 {
            return;
        }
        let first = self.files[0].path.clone();
        match intent {
            PickIntent::View => {}
            PickIntent::Convert => self.choose_view(VIEW_CONV),
            PickIntent::Edit => self.begin_edit(&first),
        }
    }

    /// Edit is only real where an editor exists, which today is a docx. It opens
    /// in place: the document itself is the editor, the caret is in it, and the
    /// format's tools are in the toolbar. Any other format opens in view mode
    /// and carries the list's own "not available" line, so the action never
    /// claims an editor it does not have.
    fn begin_edit(&mut self, path: &std::path::Path) {
        let docx = fileconv::util::ext_of(&path.to_string_lossy()).eq_ignore_ascii_case("docx");
        let Some(i) = self.files.iter().position(|f| f.path == path) else {
            return;
        };
        if !docx {
            self.files[i].no_editor = true;
            return;
        }
        let p = path.to_string_lossy().into_owned();
        // A document already open keeps the surface it has, unsaved edits and
        // all: leaving the editor and coming back to it is not a reason to
        // throw away what was typed.
        let reopen = self.docx_view.as_ref().map(|v| v.path() != p).unwrap_or(true);
        if reopen {
            match crate::docx_view::DocxView::open(&p, self.ui_lang, self.chrome_rtl()) {
                Ok(view) => {
                    self.docx_view = Some(view);
                    self.edit_error = None;
                }
                Err(why) => {
                    self.files[i].editing = false;
                    self.files[i].no_editor = false;
                    self.edit_error = Some((p.clone(), why));
                    return;
                }
            }
        }
        self.files[i].editing = true;
        self.files[i].no_editor = false;
        self.open_tab(&p);
    }

    /// Whether this path is the document being edited.
    fn is_editing(&self, path: &str) -> bool {
        self.files
            .iter()
            .any(|f| f.editing && f.path.to_string_lossy() == path)
    }

    /// The surface that has the keyboard: the one whose document is the one on
    /// screen. A document left for the list keeps its edits and gives up the
    /// keys.
    fn edit_view(&self) -> Option<crate::docx_view::DocxView> {
        let view = self.docx_view.clone()?;
        if Some(view.path()) == self.shown_document().as_deref() && self.is_editing(view.path()) {
            Some(view)
        } else {
            None
        }
    }

    /// Write the document being edited, and forget what the window knew about
    /// the file so the next look at it is a look at what was just written.
    fn save_docx(&mut self, view: &crate::docx_view::DocxView) {
        if view.save().is_ok() {
            let path = view.path().to_string();
            self.previews.borrow_mut().forget(&path);
        }
    }

    /// Leave the document without writing it. The surface keeps the edits it
    /// has and the status line keeps saying they are unsaved: nothing is lost
    /// by looking at the list, and nothing is written behind the person's back.
    fn leave_edit(&mut self) {
        if let Some(view) = self.docx_view.as_ref() {
            view.stay();
            let path = view.path().to_string();
            for f in self.files.iter_mut() {
                if f.path.to_string_lossy() == path {
                    f.editing = false;
                }
            }
        }
    }

    fn open_folder(&mut self, path: std::path::PathBuf) {
        if self.persist {
            crate::fs_tree::save_folder(&path);
        }
        self.folder = Some(FsTree::open(path));
        self.tree_scroll = 0.0;
        self.browser_active = false;
        self.view = 0;
    }

    fn open_from_tree(&mut self, path: &std::path::PathBuf) {
        let name = match self.files.iter().find(|f| f.path == *path) {
            Some(f) => f.name.clone(),
            None => {
                let entry = self.entry(path);
                let name = entry.name.clone();
                self.files.insert(0, entry);
                name
            }
        };
        self.open_tab(&name);
    }

    pub fn open_files(&mut self) {
        
        if self.menu_open {
            self.close_menu();
        }
        self.open_browser();
    }

    fn start_job(&mut self, file: usize, target_ext: &str) -> Option<u64> {
        let entry = self.files.get_mut(file)?;
        if entry.busy {
            return None;
        }
        let input = entry.path.clone();
        let stem = input.file_stem()?.to_string_lossy().into_owned();
        let want = input.with_file_name(format!("{stem}.{target_ext}"));
        
        let mut args = fileconv::Args::default();
        args.lang = self.lang.tessdata();
        args.engine = self.lang.engine();
        
        let id = self.queue.add_with(&input, want, args)?;
        entry.busy = true;
        entry.report = None;
        entry.refusal = None;
        entry.job = Some(id);
        self.job_files.insert(id, input);
        Some(id)
    }

    fn start_batch(&mut self, idx: &[usize], target_ext: &str) {
        let mut started = 0usize;
        for &i in idx {
            if self.start_job(i, target_ext).is_some() {
                started += 1;
            }
        }
        if started == 0 {
            return;
        }
        let workers = started.min(BATCH_WORKERS).max(1);
        self.job_rx.push(self.queue.spawn(workers));
    }

    pub fn set_waker(&mut self, w: std::sync::Arc<crate::wake::Waker>) {
        self.queue.set_waker(w);
    }

    pub fn jobs_running(&self) -> bool {
        if !self.job_files.is_empty() {
            return true;
        }
        let drawn = self.preview_seen.get();
        self.previews.borrow_mut().busy(drawn)
    }

    // Called as a frame starts: that frame takes responsibility for every
    // preview that has come back so far, and anything that lands while it is
    // being built still buys the next one.
    pub fn preview_drawn(&self) {
        let seen = self.previews.borrow().arrived;
        self.preview_seen.set(seen);
    }

    fn drain_jobs(&mut self) {
        use crate::work::State;
        let done = drain_receivers(&mut self.job_rx);
        for (id, st) in done {
            let Some(path) = self.job_files.remove(&id) else { continue };
            let repaired = self.queue.repair(id);
            if let Some(e) = self.files.iter_mut().find(|f| f.path == path) {
                e.busy = false;
                match st {
                    State::Done(line) => {
                        let warnings = self.queue.warnings(id);
                        e.report = Some(fileconv::Outcome { line, typed: None, repaired, warnings });
                    }
                    State::Failed(why) => e.refusal = Some(why),
                    _ => {}
                }
            }
        }
    }

    fn subject_file(&self) -> Option<usize> {
        if let Some(i) = self.selected.iter().copied().min() {
            return Some(i);
        }
        let n = self.subject_tab()?;
        self.files.iter().position(|f| f.name == n)
    }

    /// The document an action applies to when nothing is selected: the second
    /// pane's document when the split is on and that pane has the focus, and
    /// the active tab's otherwise. Without this the focused pane is decoration
    /// and every action quietly acts on the first pane.
    fn subject_tab(&self) -> Option<&str> {
        if self.split && self.focus_pane == 1
            && let Some(b) = self.pane_b.as_deref() {
                return Some(b);
            }
        self.active.as_deref()
    }

    fn subject_kind(&self) -> Option<String> {
        let i = self.subject_file()?;
        let path = self.files[i].path.to_string_lossy().to_string();
        Some(self.kind_of_file(&path))
    }

    fn targets(&self) -> Vec<&'static str> {
        let Some(i) = self.subject_file() else {
            return Vec::new();
        };
        let path = self.files[i].path.to_string_lossy().to_string();
        let kind = self.kind_of_file(&path);
        fileconv::targets_for(&kind, &fileconv::util::ext_of(&path))
    }

    fn row_label(&self, target: &str) -> String {
        let format = target.to_uppercase();
        let Some(kind) = self.subject_kind() else {
            return format;
        };
        let mut labels: Vec<&'static str> = Vec::new();
        for r in fileconv::routes(&kind, target) {
            if !labels.contains(&r.label) {
                labels.push(r.label);
            }
        }
        if labels.is_empty() {
            format
        } else {
            format!("{format} · {}", labels.join(" / "))
        }
    }

    fn show_seeded_pdf(&mut self) -> usize {
        let i = self
            .files
            .iter()
            .position(|f| f.name.ends_with(".pdf"))
            .or_else(|| self.files.iter().position(|f| f.name.ends_with(".txt")))
            .unwrap_or(0);
        if let Some(f) = self.files.get(i) {
            let n = f.name.clone();
            self.open_tab(&n);
            self.active = Some(n);
        }
        i
    }

    /// What the chosen target costs, in the phrases the loss table holds. The
    /// picker shows this under the chosen row, so the price is read before the
    /// button is pressed rather than discovered in the report afterwards.
    fn loss_line(&self, target: &str) -> Option<String> {
        let kind = self.subject_kind()?;
        let mut parts: Vec<&'static str> = Vec::new();
        for r in fileconv::routes(&kind, target) {
            for k in r.losses {
                let p = crate::strings::loss_phrase(self.ui_lang, *k);
                if !parts.contains(&p) {
                    parts.push(p);
                }
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" \u{b7} "))
        }
    }

    fn float_targets(&self) -> Vec<&'static str> {
        let all = self.targets();
        let Some(first) = self.default_target() else {
            return all;
        };
        let mut out = Vec::with_capacity(all.len());
        out.push(first);
        out.extend(all.into_iter().filter(|t| *t != first));
        out
    }

    fn default_target(&self) -> Option<&'static str> {
        let t = self.targets();
        self.last_target
            .as_deref()
            .and_then(|l| t.iter().copied().find(|x| *x == l))
            .or_else(|| t.first().copied())
    }

    fn commit(&mut self, target: Option<&str>) {
        let Some(ext) = target
            .map(|t| t.to_string())
            .or_else(|| self.default_target().map(|t| t.to_string()))
        else {
            self.close_ctx();
            return;
        };
        if target.is_some() {
            self.last_target = Some(ext.clone());
        }
        let mut idx: Vec<usize> = if self.selected.is_empty() {
            self.active
                .as_deref()
                .and_then(|n| self.files.iter().position(|f| f.name == n))
                .into_iter()
                .collect()
        } else {
            self.selected.clone()
        };
        idx.sort_unstable();
        idx.dedup();
        self.start_batch(&idx, &ext);
        self.close_ctx();
    }

    fn remove_files(&mut self, mut idx: Vec<usize>) {
        idx.sort_unstable();
        idx.dedup();
        idx.reverse();
        for i in idx {
            if i < self.files.len() {
                let gone = self.files.remove(i);
                if let Some(t) = self.tabs.iter().position(|p| p == &gone.name) {
                    self.close_tab(t);
                }
            }
        }
        self.selected.clear();
    }

    fn close_menu(&mut self) {
        self.menu_open = false;
        self.menu_idx = None;
        self.focus = Some(ID_ACTION);
    }

    fn menu_action(&mut self, i: usize) {
        self.menu_open = false;
        self.menu_idx = None;
        self.focus = Some(ID_ACTION);
        match i {
            0 => {
                if !self.files.is_empty() {
                    self.float_open = Some(0);
                    self.float_scroll = 0.0;
                }
            }
            1 => self.open_browser(),
            2 => self.selected = (0..self.files.len()).collect(),
            3 => self.selected.clear(),
            4 => {
                let idx = self.selected.clone();
                self.remove_files(idx);
            }
            5 => {
                
                let all: Vec<usize> = (0..self.files.len()).collect();
                self.remove_files(all);
            }
            6 => {
                self.active = None;
                self.close_ctx();
            }
            _ => {
                if let Some(active) = self.active.clone()
                    && let Some(pos) = self.tabs.iter().position(|p| *p == active) {
                        self.close_tab(pos);
                    }
            }
        }
    }

    fn open_browser(&mut self) {
        self.browser_open = true;
        self.browser_active = true;
        
        let start = if self.persist {
            crate::fs_tree::load_picker_dir()
        } else {
            None
        }
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
        if let Some(dir) = start {
            self.browser.open(&dir);
        }
        self.before_browser = self.active.clone();
        self.browser.reload();
    }

    pub fn toggle_hidden(&mut self) {
        if !self.browser_active {
            return;
        }
        self.browser.show_hidden = !self.browser.show_hidden;
        self.browser.reload();
    }

    pub fn select_all(&mut self) {
        if !self.browser_active || self.browser.mode == crate::browser::Mode::Folders {
            return;
        }
        self.browser.selected = self
            .browser
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.dir && e.accepted)
            .map(|(i, _)| i)
            .collect();
    }

    fn close_browser(&mut self) {
        self.browser_active = false;
        self.active = self.before_browser.clone();
        self.browser.editing = false;
    }

    fn add_path(&mut self, p: &str) {
        let p = p.trim();
        if p.is_empty() {
            return;
        }
        
        if let Some(i) = self.files.iter().position(|f| f.path.to_string_lossy() == p) {
            self.hover_file = None;
            self.selected = vec![i];
            return;
        }
        self.files
            .insert(0, self.entry(std::path::Path::new(p)));
        self.hover_file = None;
        self.notice = None;
        
        let name = self.files[0].name.clone();
        self.open_tab(&name);
        self.selected = vec![0];
    }

    fn seed_page(&mut self) {
        self.compact = false;
        let n = match self.files.get(1) {
            Some(f) => f.name.clone(),
            None => return,
        };
        self.open_tab(&n);
        
        self.active = Some(n.clone());
        
        let read = self.read_path(self.path_of(&n)).to_string();
        let kind = self.kind_of_file(&read);
        let w = PAGE_PX;
        let h = (PAGE_PX as f32 * 1.414) as u32;
        let mut rgba = vec![0xFFu8; (w * h * 4) as usize];
        let mut band = |y0: u32, x0: u32, x1: u32, ink: u8| {
            for y in y0..(y0 + 6).min(h) {
                for x in x0..x1.min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i] = ink;
                    rgba[i + 1] = ink;
                    rgba[i + 2] = ink;
                }
            }
        };
        let margin = 120u32;
        let mut i = 0usize;
        let mut y = 200u32;
        while y < h - 200 {
            sigha_base::law!(limits, not-a-limit, "a layout threshold in the window, not a limit on what the tool accepts");
            let short = if i % 4 == 3 { 320 } else { 0 };
            band(y, margin, w - margin - short, 0x33);
            i += 1;
            y += 56;
        }
        let page = Page {
            rgba: std::sync::Arc::new(rgba),
            w,
            h,
        };
        let mut store = self.previews.borrow_mut();
        store.pending.remove(&(read.clone(), kind.clone()));
        let stamp = stamp_of(&read);
        store.cache.insert(
            (read, kind),
            (
                Preview::Pages {
                    pages: vec![page],
                    unread: 0,
                    total: 1,
                },
                1,
                stamp,
            ),
        );
    }

    pub(crate) fn open_tab(&mut self, path: &str) {
        self.open_tab_inner(path, true);
        self.save_session();
    }

    fn restore_tab(&mut self, path: &str) {
        self.open_tab_inner(path, false);
    }

    fn open_tab_inner(&mut self, path: &str, note_recent: bool) {
        
        let seed_dir = demo_dir();
        let p = std::path::Path::new(path);
        if note_recent && self.persist && !p.starts_with(&seed_dir) && p.is_file() {
            self.recents = crate::recents::add(p);
        }
        if !self.tabs.iter().any(|t| t == path) {
            self.tabs.push(path.to_string());
            self.tab_scroll.push((path.to_string(), 0.0));
        }
        self.active = Some(path.to_string());
        self.close_ctx();
    }

    pub(crate) fn session(&self) -> Session {
        let mut s = Session {
            panel_width: self.sidebar_w_override.map(|w| w.clamp(SIDEBAR_MIN, SIDEBAR_MAX)),
            files: Vec::new(),
        };
        for t in &self.tabs {
            if t == START_TAB {
                continue;
            }
            let p = std::path::Path::new(t);
            if p.is_file() {
                s.files.push(p.to_path_buf());
            }
        }
        s
    }

    pub(crate) fn restore_session(&mut self) {
        self.session_on = true;
        let s = Session::load(SIDEBAR_MIN, SIDEBAR_MAX);
        self.restore(&s);
    }

    pub(crate) fn restore(&mut self, s: &Session) {
        if let Some(w) = s.panel_width {
            self.sidebar_w_override = Some(w.clamp(SIDEBAR_MIN, SIDEBAR_MAX));
        }
        for p in &s.files {
            if p.is_file()
                && let Some(t) = p.to_str() {
                    self.restore_tab(t);
                }
        }
        self.sidebar_hidden = self.files.is_empty();
        self.session_saved = self.session();
    }

    pub(crate) fn save_session(&mut self) {
        if !self.session_on {
            return;
        }
        let now = self.session();
        if now != self.session_saved {
            now.save();
            self.session_saved = now;
        }
    }

    /// Open the New file dialog on the folder new files land in.
    fn open_new_file(&mut self) {
        if let Some(dir) = new_file_dir() {
            self.open_new_file_in(dir);
        }
    }

    /// The same dialog over a folder the caller names. The folder is read once,
    /// here, so what the dialog promises and where the file lands cannot come
    /// apart while it is open.
    fn open_new_file_in(&mut self, dir: std::path::PathBuf) {
        self.menu_open = false;
        self.menu_idx = None;
        self.float_open = None;
        self.close_ctx();
        self.browser_active = false;
        self.theme_open = false;
        self.hover_file = None;
        self.new_file = Some(NewFile::new(dir));
        self.focus = Some(ID_NEWFILE_NAME);
    }

    /// Make the file the dialog names, and open it. A name that is already
    /// there is refused on the line under the field, and the dialog stays open
    /// with the name still in it.
    fn new_file_commit(&mut self) {
        let (typed, name, dir) = match self.new_file.as_ref() {
            Some(nf) => (nf.field.trim().to_string(), nf.file_name(), nf.dir.clone()),
            None => return,
        };
        // Nothing to make: a name with nothing in it, or one that would be a
        // path rather than a name in the folder the file lands in. The dialog
        // stays as it is, because a file made somewhere else is not the file
        // that was asked for.
        if typed.is_empty()
            || typed == "."
            || typed == ".."
            || typed.contains('/')
            || typed.contains('\\')
        {
            return;
        }
        if !dir.is_dir() && std::fs::create_dir_all(&dir).is_err() {
            self.new_file_refused(NewFileErr::Failed);
            return;
        }
        let path = dir.join(&name);
        // The claim on the name is exclusive, so a name taken in the moment
        // between reading it and writing it is refused rather than written
        // over: the file at that name is somebody's work.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                self.new_file_refused(NewFileErr::Taken);
                return;
            }
            Err(_) => {
                self.new_file_refused(NewFileErr::Failed);
                return;
            }
        }
        // The list and the tab both find a file by its name, so a name that is
        // already open is qualified by the folder it came from rather than
        // shared with the file that has it.
        let entry = self.entry(&path);
        let tab = entry.name.clone();
        self.files.insert(0, entry);
        self.selected = vec![0];
        self.sidebar_hidden = false;
        self.new_file = None;
        self.open_tab(&tab);
        // Edit mode is the request the Edit action makes, and the tree answers
        // it per format: a format with no editor carries the line that says so
        // instead of a mode with nothing to type in.
        self.begin_edit(&path);
    }

    fn new_file_refused(&mut self, why: NewFileErr) {
        if let Some(nf) = self.new_file.as_mut() {
            nf.why = Some(why);
        }
    }

    fn new_tab(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t == START_TAB) {
            self.active = self.tabs.get(i).cloned();
        } else {
            self.tabs.push(START_TAB.to_string());
            self.active = Some(START_TAB.to_string());
        }
        self.close_ctx();
        self.save_session();
    }

    fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let path = self.tabs.remove(idx);
        if path == TERM_TAB {
            // The child goes with the tab: hang it up and reap it.
            if let Some(mut t) = self.term.take() {
                t.hang_up();
            }
        }
        self.tab_scroll.retain(|(p, _)| p != &path);
        // A closed document leaves the list as well as the row of tabs: the panel
        // lists the open files, and a row left behind for a document that is no
        // longer open is a row - and a count - that lies about the window.
        if !self.tabs.iter().any(|t| t == &path) {
            let gone = std::path::PathBuf::from(&path);
            self.files.retain(|f| f.path != gone && !f.path.ends_with(&gone));
        }
        if self.active.as_deref() == Some(path.as_str()) {
            self.active = self.tabs.get(idx).or_else(|| self.tabs.last()).cloned();
        }
        
        if self.pane_b.as_deref() == Some(path.as_str()) {
            self.pane_b = None;
            self.split = false;
            self.focus_pane = 0;
        }
        if self.active.is_none() {
            self.split = false;
            self.pane_b = None;
        }
        self.save_session();
    }

    pub(crate) fn shown_document(&self) -> Option<String> {
        
        match self.active.as_deref() {
            Some(START_TAB) | None => None,
            Some(p) => Some(p.to_string()),
        }
    }

    fn promote_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            self.open_tab(&p);
        }
    }

    pub fn handle(&mut self, event: &Event) {
        if let Event::Modifiers { ctrl, shift, .. } = event {
            self.shift = *shift;
            self.ctrl = *ctrl;
        }
        // Ctrl+comma opens and closes the theme panel. The binding follows the
        // character, not the physical key: a menu that shows a comma has to be
        // opened by the key that types one, so a layout where comma sits
        // elsewhere still works and the key that is comma on ANSI does nothing
        // there.
        if self.ctrl
            && let Event::Text(',') = event {
                self.theme_open = !self.theme_open;
                if self.theme_open {
                    self.browser_active = false;
                    self.focus = None;
                }
                return;
            }
        // The panel takes the keyboard while it is open, the way the picker
        // does: Escape closes it and nothing behind it sees the key.
        if self.theme_open
            && let Event::Key { key: Key::Escape, pressed: true } = event {
                self.theme_open = false;
                return;
            }
        // The bar is the window's own frame. A press that lands on it belongs to
        // the window and stops here: it never becomes a press on whatever the
        // content happens to have under it, which is the defect a bar laid over
        // the content would otherwise inherit.
        if let Some((x, y)) = match event {
            Event::PointerMove { x, y } => Some((*x, *y)),
            Event::PointerDown { x, y, .. } => Some((*x, *y)),
            Event::PointerUp { x, y, .. } => Some((*x, *y)),
            _ => { sigha_base::law!(catchall); None },
        }
            && y < BAR_H {
                self.pointer = (x, y);
                match event {
                    Event::PointerDown {
                        button: MouseButton::Left,
                        ..
                    } => self.bar_down = self.hit_at(x, y),
                    Event::PointerUp {
                        button: MouseButton::Left,
                        ..
                    } => {
                        let up = self.hit_at(x, y);
                        if let (Some(d), Some(u)) = (self.bar_down, up)
                            && d == u {
                                self.click(u);
                            }
                        self.bar_down = None;
                    }
                    _ => {}
                }
                return;
            }
        if self.dd_open.is_some() && matches!(event, Event::Key { key: Key::Escape, pressed: true }) {
            self.dd_open = None;
            return;
        }
        
        // The New file dialog owns the keyboard while it is open, the way the
        // picker does: Escape closes it, Enter makes the file, and nothing
        // behind it sees the key.
        if self.new_file.is_some() {
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                } => {
                    self.new_file = None;
                    return;
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                } => {
                    self.new_file_commit();
                    return;
                }
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                } => {
                    if let Some(nf) = self.new_file.as_mut() {
                        nf.backspace();
                    }
                    return;
                }
                Event::Key {
                    key: Key::Left,
                    pressed: true,
                } => {
                    if let Some(nf) = self.new_file.as_mut() {
                        nf.move_caret(-1);
                    }
                    return;
                }
                Event::Key {
                    key: Key::Right,
                    pressed: true,
                } => {
                    if let Some(nf) = self.new_file.as_mut() {
                        nf.move_caret(1);
                    }
                    return;
                }
                Event::Text(c) => {
                    if !c.is_control()
                        && let Some(nf) = self.new_file.as_mut() {
                            nf.type_char(*c);
                        }
                    return;
                }
                _ => {}
            }
        }
        if let Event::Key { key, pressed: true } = event
            && self.dd_key(*key) {
                return;
            }
        // A focused terminal takes the keyboard first: every printable key and
        // every non-printable one belongs to the child, not to the file browser
        // behind it. Ctrl+T never reaches here, because the window layer takes
        // its own bindings before the app sees the event.
        // The picker owns the keyboard while it is open. A terminal underneath
        // it took Enter, Esc and the arrows first, so a picker over a running
        // shell never saw the keys it prints.
        if self.active.as_deref() == Some(TERM_TAB) && !self.browser_active {
            // Shift+PageUp and Shift+PageDown walk the scrollback the way the
            // wheel does, for a keyboard with no wheel in reach. The child never
            // sees these two: every other key is its own.
            if self.shift {
                let page_key = match event {
                    Event::Key { key: Key::PageUp, pressed: true } => Some(true),
                    Event::Key { key: Key::PageDown, pressed: true } => Some(false),
                    _ => { sigha_base::law!(catchall); None },
                };
                if let Some(up) = page_key {
                    let page = self
                        .term
                        .as_ref()
                        .map(|t| t.rows().saturating_sub(1).max(1))
                        .unwrap_or(20);
                    let kept = self
                        .term
                        .as_ref()
                        .map(|t| t.grid.borrow().scrollback_lines())
                        .unwrap_or(0);
                    if up {
                        let want = self.term_scroll.get() + page;
                        self.term_scroll.set(want.min(kept));
                    } else {
                        let now = self.term_scroll.get();
                        self.term_scroll.set(now.saturating_sub(page));
                    }
                    return;
                }
            }
            // A key means the user is working at the prompt again, so the view
            // goes back to the bottom where the cursor is.
            if let Some(t) = self.term.as_mut()
                && t.key(event) {
                    // The child took the key, so the user is typing at the
                    // prompt and the view belongs at the bottom where the
                    // cursor is. Anything the terminal did not take - a scroll
                    // key, a modifier, a release - leaves the offset alone.
                    self.term_scroll.set(0);
                    return;
                }
        }
        let same_drop = self.in_drop_batch;
        self.in_drop_batch = matches!(event, Event::FileDrop { .. });
        
        // A document being edited takes the keyboard before the list does: the
        // caret is in the document, so every printable key and every editing
        // key belongs to it. The surface answers whether it took the event, so
        // a key it does not know still reaches the window.
        if let Some(view) = self.edit_view() {
            let used = view.handle(event, self.ctrl, self.shift);
            if view.take_save_request() {
                self.save_docx(&view);
            }
            if view.wants_close() {
                self.leave_edit();
            }
            if used {
                return;
            }
        }
        
        if self.ctx_key(event) {
            return;
        }
        
        if self.browser_active {
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                } => {
                    self.close_browser();
                    return;
                }
                Event::Key {
                    key: Key::Up,
                    pressed: true,
                } => {
                    self.browser.move_cursor(-1);
                    self.follow_picker_cursor();
                    return;
                }
                Event::Key {
                    key: Key::Down,
                    pressed: true,
                } => {
                    self.browser.move_cursor(1);
                    self.follow_picker_cursor();
                    return;
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                } => {
                    if self.browser.editing {
                        self.browser.submit_path();
                        self.browser.editing = false;
                    } else if self.browser.mode == crate::browser::Mode::Folders {
                        self.open_folder(self.browser.path.clone());
                    } else if let Some(paths) = self.browser.enter() {
                        
                        if self.persist {
                            crate::fs_tree::save_picker_dir(&self.browser.path.clone());
                        }
                        self.add_paths(&paths);
                    }
                    return;
                }
                Event::Key {
                    key: Key::Left,
                    pressed: true,
                } if self.browser.editing => {
                    self.browser.left();
                    return;
                }
                Event::Key {
                    key: Key::Right,
                    pressed: true,
                } if self.browser.editing => {
                    self.browser.right();
                    return;
                }
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                } if self.browser.editing => {
                    self.browser.backspace();
                    return;
                }
                
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                } => {
                    self.browser.up();
                    self.pick_scroll.set(0.0);
                    return;
                }
                
                Event::Text(' ') => {
                    if !self.browser.editing {
                        let i = self.browser.cursor;
                        if self
                            .browser
                            .entries
                            .get(i)
                            .map(|e| !e.dir)
                            .unwrap_or(false)
                        {
                            self.browser.toggle(i);
                        }
                        return;
                    }
                }
                
                Event::Key {
                    key: Key::Tab,
                    pressed: true,
                } => {
                    let order = [ID_BROWSE_UP, ID_BROWSE_LIST, ID_PICK_FOOT];
                    let at = self
                        .focus
                        .and_then(|f| order.iter().position(|o| *o == f));
                    self.focus = Some(order[match at {
                        Some(i) => (i + 1) % order.len(),
                        None => 0,
                    }]);
                    return;
                }
                Event::Text(c) if self.browser.editing => {
                    self.browser.type_char(*c);
                    return;
                }
                _ => {}
            }
        }
        
        if self.menu_open {
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                } => {
                    self.close_menu();
                    return;
                }
                Event::Key {
                    key: Key::Down,
                    pressed: true,
                } => {
                    let n = MENU_ITEMS;
                    self.menu_idx = Some((self.menu_idx.unwrap_or(0) + 1) % n);
                    return;
                }
                Event::Key {
                    key: Key::Up,
                    pressed: true,
                } => {
                    let n = MENU_ITEMS;
                    self.menu_idx = Some((self.menu_idx.unwrap_or(0) + n - 1) % n);
                    return;
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                } => {
                    let i = self.menu_idx.unwrap_or(0);
                    self.menu_action(i);
                    return;
                }
                _ => {}
            }
        }
        // A program that asked for the mouse gets the pointer before the window
        // uses it: the pane still takes focus below, but the click is the
        // program's to act on. A selection comes first only when the drag is
        // the window's, which term_select decides.
        self.term_select(event);
        self.term_mouse(event);
        match event {
            Event::PointerMove { x, y } => {
                self.pointer = (*x, *y);
                
                if let Some((sx, sw)) = self.grip_drag {
                    
                    let d = if self.panel_left() { *x - sx } else { sx - *x };
                    self.sidebar_w_override = Some(sw + d);
                }
                if self.divider_drag {
                    let (cx, _, cw, _) = self.content_rect.get();
                    if cw > 16.0 {
                        let local = if self.chrome_rtl() {
                            cx + cw - *x
                        } else {
                            *x - cx
                        };
                        self.split_ratio = (local / (cw - 8.0)).clamp(0.0, 1.0);
                    }
                }
            }
            
            Event::PointerDown {
                x,
                y,
                button: MouseButton::Right,
            } => {
                
                if self.ctx.is_some() {
                    self.close_ctx();
                    return;
                }
                if self.float_open.is_some() {
                    return;
                }
                let hit = self.hit_at(*x, *y).and_then(|id| self.ctx_hit(id));
                match hit {
                    
                    Some(None) => self.open_ctx_at(*x, *y, CtxTarget::Folder, None),
                    Some(Some(i)) => self.open_ctx_at(*x, *y, CtxTarget::File, Some(i)),
                    None => {}
                }
            }
            Event::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                
                let (cx, cy, cw, ch) = self.content_rect.get();
                let edge = if self.panel_left() { cx } else { cx + cw };
                if !self.compact && (*x - edge).abs() <= 4.0 && *y >= cy && *y <= cy + ch {
                    self.grip_drag = Some((*x, self.sb_w_now.get()));
                    return;
                }
                // A press in the document being edited puts the caret where the
                // pointer is. It is a press on the document and not on the
                // window, so it does not promote the preview or move the focus.
                if let Some(view) = self.edit_view()
                    && view.over(*x, *y) && view.press(*x, *y, self.shift) {
                        return;
                    }
                let id = self.hit_at(*x, *y);
                if id == Some(ID_PANE_DIVIDER) {
                    self.divider_drag = true;
                }
                
                if self.menu_open
                    && id != Some(ID_ACTION)
                    && !matches!(id, Some(i) if (ID_MENU_ITEM0..ID_MENU_ITEM0 + MENU_ITEM_CAP).contains(&i))
                {
                    self.close_menu();
                    return;
                }
                
                if self.ctx.is_some()
                    && !matches!(id, Some(i) if (ID_CTX_ITEM0..ID_CTX_ITEM0 + CTX_ITEM_CAP).contains(&i))
                {
                    self.close_ctx();
                    return;
                }
                self.pressed = id;
                self.focus = id;
            }
            Event::PointerUp {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.divider_drag = false;
                
                if self.grip_drag.is_some() {
                    self.grip_drag = None;
                    self.save_session();
                } else {
                    self.grip_drag = None;
                }
                if let (Some(p), Some(u)) = (self.pressed, self.hit_at(*x, *y))
                    && p == u {
                        self.click(p);
                    }
                self.pressed = None;
            }
            Event::Scroll { dy, .. } => {
                // Over the terminal pane the wheel walks back through what the
                // terminal kept. Without this the scrollback is stored and
                // unreachable, which is the one gap that makes it not a
                // terminal: output that scrolled off the top is still there and
                // nobody can get to it.
                if self.active.as_deref() == Some(TERM_TAB) && self.hit_rect(ID_TERM).is_some() {
                    let kept = self
                        .term
                        .as_ref()
                        .map(|t| t.grid.borrow().scrollback_lines())
                        .unwrap_or(0);
                    let want = self.term_scroll.get() as f32 + dy * 3.0;
                    self.term_scroll.set(want.max(0.0).min(kept as f32) as usize);
                    return;
                }
                
                if self.dd_wheel(*dy) {
                    return;
                }
                
                if self.float_open.is_some() {
                    let rows = self.float_targets().len() as f32;
                    let view = self.float_viewport(self.float_fh.get(), FLOAT_PANEL_PAD);
                    let max = (rows * FLOAT_ROW_STEP - view).max(0.0);
                    let before = self.float_scroll;
                    
                    self.float_scroll = (self.float_scroll - dy * FLOAT_ROW_STEP).clamp(0.0, max);
                    let moved = self.float_scroll - before;
                    self.scroll_hint = self.hit_rect(ID_FLOAT_ROW0).map(|r| (r, moved));
                    return;
                }
                let hit = self.hit_at(self.pointer.0, self.pointer.1);
                
                if self.picker_list_at(self.pointer) {
                    self.scroll_picker(*dy * PICK_ROW_STEP);
                    return;
                }
                if let Some(view) = self.edit_view()
                    && view.over(self.pointer.0, self.pointer.1) && view.wheel(*dy) {
                        return;
                    }
                if hit == Some(ID_PREVIEW) || hit == Some(ID_PREVIEW_B) {
                    
                    let pane = if hit == Some(ID_PREVIEW) { 0 } else { 1 };
                    self.scroll_preview(pane, -dy * PREVIEW_STEP);
                    return;
                }
                if self.wheel_over_list(hit) {
                    
                    self.scroll_list(*dy * ROW_STEP);
                }
            }
            
            Event::Key {
                key: k @ (Key::Up | Key::Down | Key::Home | Key::End),
                pressed: true,
            } if self.float_open.is_some() => {
                let rows = self.float_targets().len() as f32;
                let view = self.float_viewport(self.float_fh.get(), FLOAT_PANEL_PAD);
                let max = (rows * FLOAT_ROW_STEP - view).max(0.0);
                let before = self.float_scroll;
                self.float_scroll = match k {
                    Key::Up => (before - FLOAT_ROW_STEP).max(0.0),
                    Key::Down => (before + FLOAT_ROW_STEP).min(max),
                    Key::Home => 0.0,
                    Key::End => max,
                    _ => before,
                };
                let moved = self.float_scroll - before;
                self.scroll_hint = self.hit_rect(ID_FLOAT_ROW0).map(|r| (r, moved));
            }
            
            Event::Key {
                key: k @ (Key::Up | Key::Down | Key::Home | Key::End),
                pressed: true,
            } if self.ctx.is_none()
                && matches!(
                    self.hit_at(self.pointer.0, self.pointer.1),
                    Some(ID_PREVIEW) | Some(ID_PREVIEW_B)
                ) =>
            {
                let pane = if self.hit_at(self.pointer.0, self.pointer.1) == Some(ID_PREVIEW) {
                    0
                } else {
                    1
                };
                let page = self.preview_viewport.get().max(40.0);
                match k {
                    Key::Up => self.scroll_preview(pane, -40.0),
                    Key::Down => self.scroll_preview(pane, 40.0),
                    Key::Home => self.set_pane_scroll(pane, 0.0),
                    Key::End => self.scroll_preview(pane, page * 1000.0),
                    _ => {}
                }
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => {
                
                if self.float_open.is_some() {
                    self.float_open = None;
                } else {
                    self.close_ctx();
                }
            }
            Event::FileDrop { path, x, y } => {
                let p = path.to_string_lossy().into_owned();
                
                let target = self.hit_at(*x, *y);
                let on_main = target == Some(ID_DOC_VIEW) || target.is_none();
                let rows_before = self.files.len();
                let earlier = self.selected.clone();
                self.add_path(&p);
                if same_drop {
                    
                    let shift = self.files.len() - rows_before;
                    let mut all: Vec<usize> = earlier.iter().map(|i| i + shift).collect();
                    for i in std::mem::take(&mut self.selected) {
                        if !all.contains(&i) {
                            all.push(i);
                        }
                    }
                    all.sort_unstable();
                    self.selected = all;
                }
                if on_main {
                    
                    self.open_tab(&p);
                    self.close_ctx();
                }
            }
            Event::FileHover { path, .. } => {
                self.hover_file = path.as_ref().map(|p| p.to_string_lossy().into_owned());
            }
            _ => {}
        }
    }

    fn pane_scroll(&self, pane: usize) -> f32 {
        if pane == 0 {
            self.preview_scroll
        } else {
            self.preview_scroll_b
        }
    }

    fn set_pane_scroll(&mut self, pane: usize, v: f32) {
        if pane == 0 {
            self.preview_scroll = v;
        } else {
            self.preview_scroll_b = v;
        }
    }

    pub fn bench_scroll(&mut self, delta: f32) {
        self.scroll_preview(0, delta);
    }

    pub fn bench_scroll_state(&self) -> (f32, f32, f32, f32) {
        (
            self.preview_scroll,
            self.preview_scroll_max(),
            self.preview_content.get(),
            self.preview_viewport.get(),
        )
    }

    fn preview_scroll_max(&self) -> f32 {
        (self.preview_content.get() - self.preview_viewport.get()).max(0.0)
    }

    fn scroll_preview(&mut self, pane: usize, delta: f32) {
        let max = self.preview_scroll_max();
        let before = self.pane_scroll(pane);
        let v = (before + delta).clamp(0.0, max);
        self.set_pane_scroll(pane, v);
        let id = if pane == 0 { ID_PREVIEW } else { ID_PREVIEW_B };
        self.scroll_hint = self.hit_rect(id).map(|r| (r, v - before));
    }

    fn remember_ui_lang(&self, lang: crate::strings::Lang) {
        if !self.persist {
            return;
        }
        let s = crate::settings::Settings { lang: Some(lang) };
        let _ = match &self.settings_path {
            Some(p) => s.save_at(p),
            None => s.save(),
        };
    }

    fn open_dd(&mut self, which: u8) {
        self.dd_scroll = 0.0;
        self.dd_highlight = 0;
        self.dd_open = Some(which);
        let mut dd = self.open_dropdown();
        dd.open();
        self.dd_scroll = dd.scroll;
        self.dd_highlight = dd.highlight;
    }

    fn open_dropdown(&self) -> Dropdown {
        match self.dd_open {
            Some(0) => self.engine_dropdown(),
            Some(1) => self.lang_dropdown(),
            _ => self.ui_lang_dropdown(),
        }
    }

    fn dd_key(&mut self, key: Key) -> bool {
        if self.dd_open.is_none() {
            return false;
        }
        let mut dd = self.open_dropdown();
        match key {
            Key::Down => dd.move_highlight(1),
            Key::Up => dd.move_highlight(-1),
            Key::Home => dd.highlight_end(false),
            Key::End => dd.highlight_end(true),
            Key::Enter => {
                if let Some(id) = dd.choose_highlight() {
                    self.dd_open = None;
                    self.click(id);
                }
                return true;
            }
            _ => return false,
        }
        self.dd_highlight = dd.highlight;
        self.dd_scroll = dd.scroll;
        true
    }

    fn dd_wheel(&mut self, dy: f32) -> bool {
        if self.dd_open.is_none() {
            return false;
        }
        let dd = self.open_dropdown();
        let row_h = dd.row_h;
        let max = (dd.content_h() - dd.viewport_h()).max(0.0);
        self.dd_scroll = (self.dd_scroll - dy * row_h).clamp(0.0, max);
        
        let top = (self.dd_scroll / row_h).floor() as usize;
        let bottom = (top + dd.rows_visible()).min(dd.rows.len()).saturating_sub(1);
        if self.dd_highlight < top || self.dd_highlight > bottom {
            self.dd_highlight = (top..=bottom)
                .find(|i| dd.rows[*i].enabled)
                .unwrap_or(top);
        }
        true
    }

    fn click(&mut self, id: u64) {
        let was_open = self.dd_open.take();
        
        // The docx toolbar is the format's own, so its buttons are answered by
        // the surface before the window's match below sees the id.
        if let Some(view) = self.docx_view.clone() {
            if id == crate::docx_view::ID_LEAVE {
                self.leave_edit();
                return;
            }
            if view.press_button(id) {
                if view.take_save_request() {
                    self.save_docx(&view);
                }
                return;
            }
        }
        match id {
            ID_DD_SCRIM => {}
            ID_DD_ENGINE => {
                if was_open == Some(0) {
                    self.dd_open = None;
                } else {
                    self.open_dd(0);
                }
            }
            ID_DD_LANG => {
                if self.lang.languages_enabled() {
                    if was_open == Some(1) {
                        self.dd_open = None;
                    } else {
                        self.open_dd(1);
                    }
                }
            }
            ID_DD_UI_LANG => {
                if was_open == Some(2) {
                    self.dd_open = None;
                } else {
                    self.open_dd(2);
                }
            }
            
            id if (ID_CTX_ITEM0..ID_CTX_ITEM0 + CTX_ITEM_CAP).contains(&id) => {
                let i = (id - ID_CTX_ITEM0) as usize;
                if let Some(item) = self.ctx_items().get(i).copied() {
                    self.ctx_action(item);
                }
            }
            ID_ACTION => {
                self.menu_open = !self.menu_open;
                self.menu_idx = if self.menu_open { Some(0) } else { None };
            }
            
            ID_BAR_CLOSE => self.pending_win = Some(WinAction::Close),
            ID_BAR_MIN => self.pending_win = Some(WinAction::Minimize),
            ID_BAR_MAX => self.pending_win = Some(WinAction::Maximize),
            ID_BAR_SETTINGS => self.choose_view(VIEW_SETTINGS),
            ID_ADD_TAB => self.open_files(),
            
            ID_PANE_A => self.focus_pane = 0,
            ID_PANE_B => self.focus_pane = 1,
            ID_ACT_FILES => self.choose_view(0),
            ID_ACT_SETTINGS => self.choose_view(1),
            ID_ACT_SEARCH => self.choose_view(VIEW_SEARCH),
            ID_ACT_CONV => self.choose_view(VIEW_CONV),
            
            ID_SPLIT => {
                if self.split {
                    self.split = false;
                    self.pane_b = None;
                    self.focus_pane = 0;
                } else if self.split_enabled() {
                    let other = self
                        .tabs
                        .iter()
                        .rev()
                        .find(|t| t.as_str() != START_TAB && Some(t.as_str()) != self.active.as_deref())
                        .cloned();
                    self.pane_b = other;
                    self.split = true;
                    self.focus_pane = 1;
                }
            }
            
            id if SETTINGS_LINES.iter().any(|l| l.id == id) => {
                if let Some(line) = SETTINGS_LINES.iter().find(|l| l.id == id) {
                    self.click((line.control)(self).id);
                }
            }
            id if (ID_START0..ID_START0 + 8).contains(&id) => self.start_action((id - ID_START0) as usize),
            ID_DOC_VIEW => self.promote_preview(),
            id if (ID_MENU_ITEM0..ID_MENU_ITEM0 + MENU_ITEM_CAP).contains(&id) => {
                self.menu_action((id - ID_MENU_ITEM0) as usize);
            }
            
            ID_BACK => {
                if self.new_file.is_some() {
                    self.new_file = None;
                } else if self.browser_active {
                    self.close_browser();
                } else if self.float_open.is_some() {
                    self.float_open = None;
                } else {
                    self.close_ctx();
                }
            }
            
            id if (ID_FLOAT_ROW0..ID_FLOAT_ROW0 + FLOAT_ROW_CAP).contains(&id) => {
                let i = (id - ID_FLOAT_ROW0 - 1) as usize;
                if let Some(t) = self.float_targets().get(i).copied() {
                    self.last_target = Some(t.to_string());
                    self.float_open = None;
                    self.commit(Some(t));
                }
            }
            ID_FLOAT_CLOSE => self.float_open = None,
            ID_TREE_CLOSE => {
                self.folder = None;
                self.tree_scroll = 0.0;
            }
            ID_BROWSE_MODE_FILES => {
                self.browser.mode = crate::browser::Mode::Files;
                self.browser.reload();
                self.pick_scroll.set(0.0);
            }
            ID_BROWSE_MODE_FOLDERS => {
                self.browser.mode = crate::browser::Mode::Folders;
                self.browser.reload();
                self.pick_scroll.set(0.0);
            }
            id if (ID_TREE_ROW0..ID_TREE_ROW0 + TREE_ROW_CAP).contains(&id) => {
                let i = (id - ID_TREE_ROW0) as usize;
                let row = self.folder.as_ref().and_then(|t| t.rows.get(i)).cloned();
                if let Some(row) = row {
                    if row.dir {
                        if let Some(t) = self.folder.as_mut() {
                            t.toggle(&row.path);
                        }
                        self.tree_scroll = 0.0;
                    } else if row.accepted {
                        self.open_from_tree(&row.path);
                    }
                }
            }
            ID_BROWSE => self.open_browser(),
            ID_SIDEBAR_TOGGLE => self.sidebar_hidden = !self.sidebar_hidden,
            ID_SEC_TABS => self.tabs_collapsed = !self.tabs_collapsed,
            ID_SEC_FILES => self.files_collapsed = !self.files_collapsed,
            ID_BROWSE_TAB => self.browser_active = true,
            ID_PATH => {
                self.browser.editing = true;
                self.browser.caret = self.browser.field.chars().count();
            }
            ID_BROWSE_UP => {
                self.browser.up();
                self.pick_scroll.set(0.0);
            }
            ID_PICK_CLOSE => self.close_browser(),
            ID_PICK_CANCEL => self.close_browser(),
            ID_NEWFILE_NAME => self.focus = Some(ID_NEWFILE_NAME),
            ID_NEWFILE_CREATE => self.new_file_commit(),
            ID_NEWFILE_CANCEL | ID_NEWFILE_CLOSE => self.new_file = None,
            ID_THEME_AUTO => self.theme_mode = 0,
            ID_THEME_LIGHT => self.theme_mode = 1,
            ID_THEME_DARK => self.theme_mode = 2,
            id if (ID_THEME_SWATCH0..ID_THEME_SWATCH0 + 8).contains(&id) => {
                self.accent_i = (id - ID_THEME_SWATCH0) as usize;
            }
            id if (ID_THEME_WASH0..ID_THEME_WASH0 + 5).contains(&id) => {
                self.accent_steps = (id - ID_THEME_WASH0) as u8 + 1;
            }
            ID_PICK_NEW => self.new_folder_in_picker(),
            ID_BROWSE_ADD => {
                
                if self.browser.mode == crate::browser::Mode::Folders {
                    self.open_folder(self.browser.path.clone());
                } else if let Some(paths) = self.browser.enter() {
                    self.add_paths(&paths);
                }
            }
            id if (ID_BROWSE_ROW0..ID_BROWSE_ROW0 + BROWSE_ROW_CAP).contains(&id) => {
                let i = (id - ID_BROWSE_ROW0) as usize;
                let dir = self.browser.entries.get(i).map(|e| e.dir).unwrap_or(false);
                if dir {
                    if let Some(p) = self.browser.entries.get(i).map(|e| e.path.clone()) {
                        self.browser.open(&p);
                        self.pick_scroll.set(0.0);
                    }
                } else {
                    self.browser.cursor = i;
                    if !self.browser.selected.contains(&i) {
                        self.browser.toggle(i);
                    }
                    // A click on a file is the whole gesture: it opens the file
                    // and the panel closes behind it. There is no Add to press
                    // again, and with it no way to select a file without opening
                    // it; a selection model, if one comes back, comes back as a
                    // modifier click.
                    if let Some(paths) = self.browser.enter() {
                        self.add_paths(&paths);
                        if self.browser_active {
                            self.close_browser();
                        }
                    }
                }
            }
            ID_OCR => self.ocr_idx = (self.ocr_idx + 1) % OCR_STATES,
            ID_LANG_AUTO => {
                
                if self.lang.languages_enabled() {
                    self.lang.choose(None);
                }
            }
            ID_ENGINE_QARI => self.lang.choose_engine(fileconv::ocr::OcrEngine::Qari),
            id if (ID_LANG_ROW0..ID_LANG_ROW0 + LANG_ROW_CAP).contains(&id) => {
                let i = (id - ID_LANG_ROW0) as usize;
                
                if let Some(code) = self.lang.rows.get(i).filter(|r| r.available && self.lang.languages_enabled()).map(|r| r.code.clone()) {
                    self.lang.choose(Some(code));
                }
            }
            id if (ID_UI_LANG_ROW0..ID_UI_LANG_ROW0 + UI_LANG_ROW_CAP).contains(&id) => {
                let i = (id - ID_UI_LANG_ROW0) as usize;
                
                if let Some(r) = crate::strings::SETTINGS.get(i)
                    && let Ok(lang) = r.state(self.ui_lang_cover.get(i).copied().unwrap_or(false)) {
                        self.ui_lang = lang;
                        self.dd_open = None;
                        self.remember_ui_lang(lang);
                    }
            }
            id if (ID_FILEREMOVE0..ID_FILEREMOVE0 + FILEREMOVE_CAP).contains(&id) => {
                
                let i = (id - ID_FILEREMOVE0) as usize;
                if let Some(gone) = self.files.get(i).map(|f| f.name.clone()) {
                    if let Some(t) = self.tabs.iter().position(|p| p == &gone) {
                        self.close_tab(t);
                    }
                    self.files.retain(|f| f.name != gone);
                    self.selected.retain(|&s| s != i);
                }
            }
            id if (ID_REMOVE0..ID_REMOVE0 + REMOVE_CAP).contains(&id) => {
                
                let i = (id - ID_REMOVE0) as usize;
                if i < self.tabs.len() {
                    let gone = self.tabs.remove(i);
                    self.files.retain(|f| f.name != gone);
                    if self.active.as_deref() == Some(gone.as_str()) {
                        self.active = self.tabs.get(i).or_else(|| self.tabs.last()).cloned();
                    }
                }
            }
            id if (ID_TABCLOSE0..ID_TABCLOSE0 + TABCLOSE_CAP).contains(&id) => {
                self.close_tab((id - ID_TABCLOSE0) as usize);
            }
            id if (ID_TAB0..ID_TAB0 + TAB_CAP).contains(&id) => {
                let i = (id - ID_TAB0) as usize;
                if let Some(path) = self.tabs.get(i).cloned() {
                    self.activate_tab(&path);
                }
            }
            id if (ID_FILE_ROW0..ID_FILE_ROW0 + FILE_ROW_CAP).contains(&id) => {
                
                let i = (id - ID_FILE_ROW0) as usize;
                if let Some(name) = self.files.get(i).map(|f| f.name.clone()) {
                    self.activate_tab(&name);
                }
            }
            ID_OUTPUT => {
                // the file the last conversion wrote, opened the same way a
                // file picked from the folder is opened: it becomes a row and
                // a tab of its own, so it can be looked at
                if let Some((out, _)) = self.active.clone().and_then(|t| self.output_of(&t)) {
                    self.open_from_tree(&out);
                }
            }
            _ => {}
        }
    }

    fn tree_row(&self, i: usize, r: &crate::fs_tree::Row, width: f32) -> Box<dyn Widget> {
        let id = ID_TREE_ROW0 + i as u64;
        let hovered = self.hot(id);
        let mut fill = rgb_of(theme::BG_RAISED);
        if hovered {
            fill = rgb_of(theme::BG_HOVER_RAISED);
        }
        let indent = r.depth as f32 * 12.0;
        let mark_w = 16.0;
        let body_w = (width - 32.0 - indent - mark_w - 8.0).max(60.0);
        let mark: Box<dyn Widget> = if r.dir {
            boxed(Disclosure {
                open: r.open,
                rtl: self.chrome_rtl(),
                size: mark_w,
                rgb: rgb_of(theme::TEXT_SECONDARY),
            })
        } else {
            boxed(Gap(mark_w))
        };
        let body: Box<dyn Widget> = if r.dir {
            let (fid, fpolys) = crate::fileicon::unified(&r.name, true);
            boxed(MinBox {
                w: body_w,
                h: 20.0,
                child: boxed(Row {
                    spacing: 8.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: vec![boxed(Sized {
                        w: 16.0,
                        h: 20.0,
                        child: boxed(FileIcon {
                            fam: crate::fileicon::Fam::Folder,
                            rgb: rgb_of(theme::TEXT_SECONDARY),
                            size: 16.0,
                            nudge: 3.0,
                            polys: Some(fpolys),
                            id: fid,
                        }),
                    }), boxed(Text::ltr(
                        &r.name,
                        14.0,
                        rgb_of(theme::TEXT_PRIMARY),
                    ))],
                }),
            })
        } else {
            
            let name_rgb = if r.accepted {
                rgb_of(theme::TEXT_PRIMARY)
            } else {
                rgb_of(theme::TEXT_SECONDARY)
            };
            boxed(Row {
                spacing: 12.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    self.row_icon(self.path_of(&r.name), &r.name, false, r.accepted),
                    boxed(MinBox {
                        w: (body_w - 28.0).max(40.0),
                        h: 20.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![boxed({
                                
                                let mut t = Text::new(&r.name, 14.0, name_rgb);
                                t.dir = content_dir();
                                t
                            })],
                        }),
                    }),
                ],
            })
        };
        boxed(Hit {
            id,
            child: boxed(Sized {
                w: width,
                h: ROW_H,
                child: boxed(Container {
                    ring_alpha: 1.0,
                    ring: if self.focus == Some(id) {
                        Some(rgb_of(theme::FOCUS_RING))
                    } else {
                        None
                    },
                    color: rgba(fill[0], fill[1], fill[2], 255),
                    
                    padding: 4.0,
                    fill_h: true,
                    radius: 12.0,
                    child: boxed(Row {
                        spacing: 8.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![boxed(Gap(indent)), mark, body],
                    }),
                }),
            }),
        })
    }

    fn file_row(&self, i: usize, name: &str, width: f32) -> Box<dyn Widget> {
        let selected = self.selected.contains(&i);
        let _open = self.tabs.iter().any(|t| t == name);
        let hovered = self.hot(ID_FILE_ROW0 + i as u64);
        let down = hovered && self.pressed == Some(ID_FILE_ROW0 + i as u64);
        let mut fill = rgb_of(theme::BG_RAISED);
        if hovered {
            fill = rgb_of(theme::BG_HOVER_RAISED);
        }
        if down || selected {
            fill = rgb_of(theme::BG_SELECTED_RAISED);
        }
        
        let x_rgb = if hovered {
            rgb_of(theme::STATE_ERROR)
        } else {
            rgb_of(theme::TEXT_DISABLED)
        };
        
        let is_active = self.active.as_deref() == Some(name);
        
        let edge: Box<dyn Widget> = if is_active {
            boxed(Column {
                spacing: 0.0,
                fill_w: false,
                children: vec![
                    boxed(Gap(ROW_EDGE_INSET)),
                    boxed(Fill {
                        w: 2.0,
                        h: ROW_EDGE_H,
                        rgb: rgb_of(theme::ACCENT),
                        alpha: 1.0,
                        radius: 1.0,
                    }),
                ],
            })
        } else {
            
            boxed(Sized {
                w: 2.0,
                h: ROW_EDGE_H,
                child: boxed(Gap(0.0)),
            })
        };
        
        let hairline = if hovered {
            Some(rgb_of(theme::hover_hairline([
                fill[0],
                fill[1],
                fill[2],
                0xFF,
            ])))
        } else {
            None
        };
        let text_w = (width - 2.0 - 10.0 - 16.0 - 12.0 - 24.0 - 10.0).max(40.0);
        
        let word = row_word(self.t(), false, crate::fs_tree::accepted(name));
        let word_says_something = word_says_something(self.t(), word);
        let name_w = name_column(text_w, word_says_something);
        
        let inner = boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: [0.0, 0.0, 0.0, 0.0],
            padding: 4.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Row {
                spacing: 12.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    self.row_icon(self.path_of(name), name, false, selected),
                    boxed(MinBox {
                        w: name_w,
                        h: 24.0,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: vec![boxed(Gap(4.0)), boxed(Row {
                                spacing: 8.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: false,
                                children: vec![boxed({
                                    
                                    // On the accent the light text is 2.66:1;
                                    // the accent's own ink is 4.88:1, so a
                                    // selected row's word flips with the fill.
                                    let mut t = Text::new(
                                        name,
                                        14.0,
                                        if selected {
                                            rgb_of(theme::ACCENT_INK)
                                        } else {
                                            rgb_of(theme::TEXT_PRIMARY)
                                        },
                                    );
                                    t.dir = content_dir();
                                    t
                                })],
                            })],
                        }),
                    }),
                    
                    boxed(Column {
                        spacing: 0.0,
                        fill_w: false,
                        children: if word_says_something {
                            vec![boxed(Gap(4.0)), boxed(Sized {
                                w: ROW_WORD_W,
                                h: 24.0,
                                child: boxed(Row {
                                    spacing: 0.0,
                                    rtl: self.chrome_rtl(),
                                    fill_w: true,
                                    center: false,
                                    children: vec![boxed(Text::new(
                                        word,
                                        crate::tree::TEXT_MIN_PX,
                                        rgb_of(theme::TEXT_SECONDARY),
                                    ))],
                                }),
                            })]
                        } else {
                            Vec::new()
                        },
                    }),
                    boxed(Column { spacing: 0.0, fill_w: false, children: vec![boxed(Gap(4.0)), boxed(MinBox {
                        w: 24.0,
                        h: 24.0,
                        child: boxed(Hit {
                            id: ID_FILEREMOVE0 + i as u64,
                            child: boxed(Row {
                                spacing: 0.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: true,
                                children: vec![boxed(Text::ltr(
                                    "×",
                                    16.0,
                                    x_rgb,
                                ))],
                            }),
                        }),
                    })] }),
                ],
            }),
        });
        let (first, second) = if self.chrome_rtl() {
            (edge, inner)
        } else {
            (inner, edge)
        };
        boxed(Hit {
            id: ID_FILE_ROW0 + i as u64,
            child: boxed(Sized {
                w: width,
                h: ROW_H,
                child: boxed(Container {
                ring_alpha: 1.0,
                    ring: if self.focus == Some(ID_FILE_ROW0 + i as u64) {
                        Some(rgb_of(theme::ACCENT_PRIMARY))
                    } else {
                        hairline
                    },
                    color: rgba(fill[0], fill[1], fill[2], 255),
                    padding: 0.0,
                    fill_h: true,
                    radius: ROW_RADIUS,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![first, second],
                    }),
                }),
            }),
        })
    }
    
    /// One frame for every panel that floats over the window: one shadow, one
    /// fill, one border, one radius, one padding. The picker was the first to
    /// get this right and the convert panel is the second caller, so the frame
    /// lives here rather than in each panel's own body.
    fn float_panel(
        id: u64,
        w: f32,
        h: f32,
        title: Option<Box<dyn Widget>>,
        header: Option<Box<dyn Widget>>,
        body: Box<dyn Widget>,
        footer: Option<Box<dyn Widget>>,
    ) -> Box<dyn Widget> {
        let mut kids: Vec<Box<dyn Widget>> = Vec::new();
        if let Some(t) = title {
            kids.push(t);
        }
        if let Some(hd) = header {
            kids.push(hd);
        }
        kids.push(body);
        if let Some(f) = footer {
            kids.push(f);
        }
        // w by h is the panel including its shadow: the shadow is part of the
        // box the panel declares, and the content is inset by the room it needs.
        // A panel that paints outside its own box gets clipped by whoever sized
        // it, which reads as a weak shadow rather than as a cut-off one.
        let cw = (w - crate::tree::SHADOW_MARGIN_X).max(40.0);
        let ch = (h - crate::tree::SHADOW_MARGIN_Y).max(40.0);
        boxed(Shadow {
            r: FLOAT_RADIUS,
            alpha: FLOAT_SHADOW_ALPHA,
            child: boxed(Sized {
                w: cw,
                h: ch,
                child: boxed(Hit {
                    id,
                    child: boxed(Container {
                        ring: Some(rgb_of(theme::BORDER_STRONG)),
                        ring_alpha: 1.0,
                        // A floating surface sits on the overlay step, not on
                        // the row step: the row step is what the list rows
                        // inside it are made of, and a panel filled with it
                        // reads as one more raised row rather than a thing on
                        // top of the window.
                        color: solid(theme::BG_OVERLAY),
                        padding: FLOAT_PANEL_PAD,
                        fill_h: true,
                        radius: FLOAT_RADIUS,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: kids,
                        }),
                    }),
                }),
            }),
        })
    }

    /// What the panel is picking for. One window serves an open, a convert and
    /// an edit, and a title that says "Open files" for all three never tells a
    /// person what the pick is going to do.
    fn picker_title(&self) -> &'static str {
        let t = self.t();
        if self.browser.mode == crate::browser::Mode::Folders {
            return t.open_folder;
        }
        match self.pick_intent {
            PickIntent::Convert => t.convert_word,
            PickIntent::Edit => t.edit_word,
            PickIntent::View => t.open_files,
        }
    }

    /// The word on the panel's one button, which is the act the Enter key does.
    fn picker_primary_word(&self) -> &'static str {
        let t = self.t();
        if self.browser.mode == crate::browser::Mode::Folders {
            t.open_folder
        } else {
            t.add_word
        }
    }

    /// The two buttons in the footer, each with the id it answers on: the way
    /// out on the left, the action on the right. The keys still do both, and
    /// they are no longer what the footer shows.
    fn picker_buttons(&self) -> [(&'static str, u64); 2] {
        [
            (self.t().cancel_word, ID_PICK_CANCEL),
            (self.picker_primary_word(), ID_BROWSE_ADD),
        ]
    }

    /// Files open on the click that picks them, so the footer has nothing left
    /// to confirm and is the way out alone. A folder is entered by clicking it,
    /// and choosing the folder you are standing in still needs a control.
    fn picker_primary_shown(&self) -> bool {
        self.browser.mode == crate::browser::Mode::Folders
    }

    /// The rows the panel draws, in the order it draws them: the folders, then
    /// the files it accepts, each sorted by name. The rows, the scroll range and
    /// the cursor all read this one list, so they cannot disagree about where a
    /// row is.
    fn picker_order(&self) -> Vec<usize> {
        let folders = self.browser.mode == crate::browser::Mode::Folders;
        let mut dirs: Vec<usize> = Vec::new();
        let mut files: Vec<usize> = Vec::new();
        for (i, e) in self.browser.entries.iter().enumerate() {
            if e.dir {
                dirs.push(i);
            } else if e.accepted {
                files.push(i);
            }
        }
        dirs.sort_by_key(|i| self.browser.entries[*i].name.to_lowercase());
        files.sort_by_key(|i| self.browser.entries[*i].name.to_lowercase());
        let mut idx = dirs;
        if !folders {
            idx.extend(files);
        }
        idx
    }

    /// The height the list's content really is: a row and a gap each, with no
    /// gap after the last row. Counting rows alone left the scroll range short
    /// by the gaps, so the last rows could never be reached.
    fn picker_content_h(&self) -> f32 {
        (PICK_ROW_STEP * self.picker_order().len() as f32 - (PICK_ROW_STEP - PICK_ROW_H)).max(0.0)
    }

    fn picker_max_scroll(&self) -> f32 {
        (self.picker_content_h() - self.pick_view.get()).max(0.0)
    }

    /// Whether a point is inside the picker's list. The rows cover the list, so
    /// a wheel over it finds a row id rather than the list's own, and the test
    /// for the wheel is the rectangle, not the id.
    fn picker_list_at(&self, at: (f32, f32)) -> bool {
        if !self.browser_active {
            return false;
        }
        self.hit_rect(ID_BROWSE_LIST).is_some_and(|(x, y, w, h)| {
            at.0 >= x && at.0 < x + w && at.1 >= y && at.1 < y + h
        })
    }

    fn scroll_picker(&mut self, dy: f32) {
        let max = self.picker_max_scroll();
        let before = self.pick_scroll.get();
        self.pick_scroll.set((before - dy).clamp(0.0, max));
        let moved = self.pick_scroll.get() - before;
        self.scroll_hint = self.hit_rect(ID_BROWSE_LIST).map(|r| (r, moved));
    }

    /// Keep the row the keyboard is on inside the view. Without this the cursor
    /// walks off the bottom of the list and nothing follows it.
    fn follow_picker_cursor(&mut self) {
        let order = self.picker_order();
        let Some(pos) = order.iter().position(|i| *i == self.browser.cursor) else {
            return;
        };
        let top = pos as f32 * PICK_ROW_STEP;
        let bottom = top + PICK_ROW_H;
        let view = self.pick_view.get();
        let mut want = self.pick_scroll.get();
        if top < want {
            want = top;
        } else if bottom > want + view {
            want = bottom - view;
        }
        let max = self.picker_max_scroll();
        self.pick_scroll.set(want.clamp(0.0, max));
    }

    /// Make a folder beside the ones the panel is showing. The name is the
    /// table's word, numbered when that name is taken, so the action never asks
    /// for a name and never overwrites one.
    fn new_folder_in_picker(&mut self) {
        if !self.browser_active || self.browser.mode != crate::browser::Mode::Folders {
            return;
        }
        let base = self.t().new_folder_word;
        let mut name = base.to_string();
        let mut n = 2;
        while self.browser.path.join(&name).exists() {
            name = format!("{base} {n}");
            n += 1;
        }
        if std::fs::create_dir(self.browser.path.join(&name)).is_ok() {
            self.browser.reload();
            if let Some(i) = self.browser.entries.iter().position(|e| e.name == name) {
                self.browser.cursor = i;
            }
            self.pick_scroll.set(0.0);
        }
    }

    fn picker_window(&self, w: f32, h: f32) -> Box<dyn Widget> {
        let t = self.t();
        // The box the panel is given includes its shadow, so the content is
        // what is left after the room the shadow needs.
        let ww = PICK_W.min(w - crate::tree::SHADOW_MARGIN_X);
        let hh = PICK_H.min(h - crate::tree::SHADOW_MARGIN_Y);
        let inner = ww - PICK_PAD * 2.0;
        let folders = self.browser.mode == crate::browser::Mode::Folders;

        let mut up = Button::new(ID_BROWSE_UP, t.up);
        up.bg = rgb_of(theme::BG_RAISED);
        up.fg = rgb_of(theme::TEXT_PRIMARY);
        up.px = 12.0;
        up.pad_x = 4.0;
        up.pad_y = 2.0;
        up.ring = rgb_of(theme::FOCUS_RING);
        up.focus = self.focus == Some(ID_BROWSE_UP);
        up.hot = self.hot(ID_BROWSE_UP);
        up.down = self.pressed == Some(ID_BROWSE_UP);

        let path = self.browser.path.to_string_lossy().to_string();

        let seg = |id: u64, label: &str, on: bool| -> Box<dyn Widget> {
            boxed(Hit {
                id,
                child: boxed(Sized {
                    w: PICK_SEG_W,
                    h: 28.0,
                    child: boxed(Container {
                        ring: if on {
                            Some(rgb_of(theme::BORDER_SUBTLE))
                        } else {
                            None
                        },
                        ring_alpha: 1.0,
                        color: solid(theme::BG_RAISED),
                        padding: 0.0,
                        fill_h: true,
                        radius: 8.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![boxed(Text::new(
                                label,
                                12.0,
                                rgb_of(if on {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                            ))],
                        }),
                    }),
                }),
            })
        };

        // The close is the same act the Esc key and a press on the scrim do, so
        // it sits where a panel's close belongs, in the header, and it is a
        // target rather than a drawing.
        let close = boxed(MinBox {
            w: 24.0,
            h: 24.0,
            child: boxed(Hit {
                id: ID_PICK_CLOSE,
                child: boxed(Text::ltr(
                    "\u{d7}",
                    16.0,
                    rgb_of(theme::TEXT_SECONDARY),
                )),
            }),
        });
        let title = boxed(Sized {
            w: inner,
            h: 24.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(MinBox {
                        w: (inner - PICK_SEG_W * 2.0 - 8.0 - 24.0 - 8.0).max(80.0),
                        h: 24.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![boxed(Text::new(
                                self.picker_title(),
                                15.0,
                                rgb_of(theme::TEXT_PRIMARY),
                            ))],
                        }),
                    }),
                    boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: false,
                        center: false,
                        children: vec![
                            seg(ID_BROWSE_MODE_FILES, t.files_mode, !folders),
                            seg(ID_BROWSE_MODE_FOLDERS, t.folders_mode, folders),
                        ],
                    }),
                    close,
                ],
            }),
        });
        let mut loc_kids: Vec<Box<dyn Widget>> = vec![
            boxed(MinBox {
                w: 24.0,
                h: 24.0,
                child: boxed(up),
            }),
            boxed(Sized {
                w: (inner - 24.0 - 8.0 - if folders { 8.0 + PICK_NEW_W } else { 0.0 }).max(80.0),
                h: 20.0,
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: vec![boxed({
                        let mut t = Text::ltr(&path, 13.0, rgb_of(theme::TEXT_SECONDARY));
                        t.ellipsis = EllipsisSide::Start;
                        t
                    })],
                }),
            }),
        ];
        // Making a folder belongs where the folder is being chosen, and only
        // there: the file mode has no folder to make.
        if folders {
            let mut mk = Button::new(ID_PICK_NEW, t.new_folder_word);
            mk.bg = rgb_of(theme::BG_FIELD);
            mk.hover_bg = Some(rgb_of(theme::BG_HOVER));
            mk.fg = rgb_of(theme::TEXT_PRIMARY);
            mk.px = crate::tree::TEXT_MIN_PX;
            mk.pad_x = 8.0;
            mk.pad_y = 1.0;
            mk.full_w = true;
            mk.ring = rgb_of(theme::FOCUS_RING);
            mk.focus = self.focus == Some(ID_PICK_NEW);
            mk.hot = self.hot(ID_PICK_NEW);
            mk.down = self.pressed == Some(ID_PICK_NEW);
            loc_kids.push(boxed(MinBox {
                w: PICK_NEW_W,
                h: 20.0,
                child: boxed(mk),
            }));
        }
        let location = boxed(Sized {
            w: inner,
            h: 28.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: loc_kids,
            }),
        });
        let header = boxed(Sized {
            w: inner,
            h: PICK_HEAD,
            child: boxed(Column {
                spacing: 6.0,
                fill_w: true,
                children: vec![
                    title,
                    location,
                    boxed(Fill {
                        w: inner,
                        h: 1.0,
                        rgb: rgb_of(theme::BORDER_SUBTLE),
                        alpha: 1.0,
                        radius: 0.0,
                    }),
                ],
            }),
        });

        let mut hidden_count = 0usize;
        if !folders {
            for e in self.browser.entries.iter() {
                if !e.dir && !e.accepted {
                    hidden_count += 1;
                }
            }
        }
        let idx = self.picker_order();
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        for &i in &idx {
            let e = &self.browser.entries[i];
            let picked = self.browser.selected.contains(&i);
            let cursor = self.browser.cursor == i;
            let hovered = self.hot(ID_BROWSE_ROW0 + i as u64);
            // A row is a line in a list, not a button. It carries no fill of
            // its own until the pointer, the cursor or the selection gives it
            // one, so seven files read as seven lines rather than seven
            // controls, and the panel's own surface stays the thing behind them.
            let mut fill = rgb_of(theme::BG_RAISED);
            let mut bare = true;
            if picked {
                fill = rgb_of(theme::BG_SELECTED_RAISED);
                bare = false;
            }
            if hovered {
                fill = rgb_of(theme::BG_HOVER_RAISED);
                bare = false;
            }
            // The row you are about to act on is the one thing in the list that
            // has to be unmistakable, and a hover fill is not it: the cursor
            // carries the accent, at a tint rather than a fill, so the row still
            // reads as a line and the accent says which line.
            let tint = if cursor {
                fill = rgb_of(theme::ACCENT);
                bare = false;
                46u8
            } else {
                255u8
            };
            rows.push(boxed(Hit {
                id: ID_BROWSE_ROW0 + i as u64,
                child: boxed(Sized {
                    w: inner,
                    h: PICK_ROW_H,
                    child: boxed(Container {
                        ring_alpha: 1.0,
                        ring: None,
                        color: if bare {
                            [0.0, 0.0, 0.0, 0.0]
                        } else {
                            rgba(fill[0], fill[1], fill[2], tint)
                        },
                        padding: 8.0,
                        fill_h: true,
                        radius: 12.0,
                        child: boxed(Row {
                            spacing: 8.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![
                                self.row_icon(&e.path.to_string_lossy(), &e.name, e.dir, false),
                                boxed(MinBox {
                                    w: (inner - 16.0 - 8.0 - 16.0).max(60.0),
                                    h: 20.0,
                                    child: boxed(Row {
                                        spacing: 0.0,
                                        rtl: self.chrome_rtl(),
                                        fill_w: true,
                                        center: false,
                                        children: vec![boxed({
                                            
                                            let mut t = Text::new(
                                                &e.name,
                                                14.0,
                                                rgb_of(theme::TEXT_PRIMARY),
                                            );
                                            t.dir = content_dir();
                                            t
                                        })],
                                    }),
                                }),
                            ],
                        }),
                    }),
                }),
            }));
        }

        // The reason is a reason; the sentence is the table's, in the language
        // the window is drawing in.
        let err_line = match self.browser.error {
            Some(crate::browser::PathErr::Missing) => self.t().err_path_missing,
            Some(crate::browser::PathErr::Unreadable) => self.t().err_path_unreadable,
            None => "",
        };
        let view_h = picker_list_h(hh);
        self.pick_view.set(view_h);
        let content_h = self.picker_content_h();
        let max = (content_h - view_h).max(0.0);
        if self.pick_scroll.get() > max {
            self.pick_scroll.set(max);
        }
        let list: Box<dyn Widget> = match self.browser.error {
            Some(_) => boxed(MinBox {
                w: inner,
                h: 20.0,
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: vec![boxed(Text::new(err_line, 14.0, rgb_of(theme::TEXT_SECONDARY)))],
                }),
            }),
            None => boxed(ScrollColumn {
                id: ID_BROWSE_LIST,
                spacing: PICK_ROW_STEP - PICK_ROW_H,
                offset: self.pick_scroll.get(),
                viewport_h: view_h,
                width: inner,
                content_h,
                fade_rgb: Some(rgb_of(theme::BG_OVERLAY)),
                bar_w: 4.0,
                bar_inset: 0.0,
                bar_rgb: [62, 67, 80],
                bar_alpha: 0.4,
                bar_rtl: self.chrome_rtl(),
                lane: 0.0,
                measured: None,
                children: rows,
            }),
        };

        let list = boxed(Sized {
            w: inner,
            h: view_h,
            child: list,
        });

        let hidden = hidden_count + self.browser.dotfiles_hidden;
        let hidden_txt = if hidden > 0 {
            let line = crate::strings::hidden_line(self.ui_lang, hidden);
            if self.browser.show_hidden {
                format!("{} \u{b7} {}", t.hidden_shown, line)
            } else {
                line
            }
        } else {
            String::new()
        };
        
        // Two buttons, not two caps: the action on the right in the accent, the
        // way out on its left quieter but still a control, both 32 px tall so
        // the target is a target. At 1x a cap and a word read as a label and the
        // thing a person clicks read as a word, which is what the footer used to
        // do the wrong way round.
        let buttons = self.picker_buttons();
        let mut cancel = Button::new(buttons[0].1, buttons[0].0);
        cancel.bg = rgb_of(theme::BG_FIELD);
        cancel.hover_bg = Some(rgb_of(theme::BG_HOVER));
        cancel.fg = rgb_of(theme::TEXT_PRIMARY);
        cancel.px = 14.0;
        cancel.pad_x = 18.0;
        cancel.pad_y = 8.0;
        cancel.full_w = true;
        cancel.radius = 8.0;
        cancel.ring = rgb_of(theme::FOCUS_RING);
        cancel.focus = self.focus == Some(ID_PICK_CANCEL);
        cancel.hot = self.hot(ID_PICK_CANCEL);
        cancel.down = self.pressed == Some(ID_PICK_CANCEL);

        let shown = self.picker_primary_shown();
        let prim_w = if shown { PICK_PRIMARY_W } else { 0.0 };
        let mut primary = Button::new(buttons[1].1, if shown { buttons[1].0 } else { "" });
        primary.bg = rgb_of(theme::ACCENT_PRIMARY);
        primary.hover_bg = Some(rgb_of(theme::ACCENT_PRIMARY_HOVER));
        primary.fg = rgb_of(theme::ACCENT_ON);
        primary.px = 14.0;
        primary.pad_x = 18.0;
        primary.pad_y = 8.0;
        primary.full_w = true;
        primary.radius = 8.0;
        primary.ring = rgb_of(theme::FOCUS_RING);
        primary.focus = self.focus == Some(ID_BROWSE_ADD);
        primary.hot = self.hot(ID_BROWSE_ADD);
        primary.down = self.pressed == Some(ID_BROWSE_ADD);

        let footer = boxed(Sized {
            w: inner,
            h: PICK_FOOT,
            child: boxed(Hit {
                id: ID_PICK_FOOT,
                child: boxed(Container {
                ring: if self.focus == Some(ID_PICK_FOOT) {
                    Some(rgb_of(theme::BORDER_STRONG))
                } else {
                    None
                },
                ring_alpha: 1.0,
                color: solid(theme::BG_OVERLAY),
                padding: 8.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Row {
                    spacing: 12.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: vec![
                        boxed(MinBox {
                            w: (inner - 16.0 - 12.0 - PICK_CANCEL_W - 12.0 - prim_w).max(40.0),
                            h: 32.0,
                            child: boxed(Row {
                                spacing: 0.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: false,
                                children: vec![boxed(Text::new(
                                    &hidden_txt,
                                    crate::tree::TEXT_MIN_PX,
                                    rgb_of(theme::TEXT_SECONDARY),
                                ))],
                            }),
                        }),
                        boxed(Sized {
                            w: PICK_CANCEL_W,
                            h: 32.0,
                            child: boxed(cancel),
                        }),
                        boxed(Sized {
                            w: prim_w,
                            h: 32.0,
                            child: boxed(primary),
                        }),
                    ],
                }),
                }),
            }),
        });

        Self::float_panel(
            ID_PICKER,
            ww + crate::tree::SHADOW_MARGIN_X,
            hh + crate::tree::SHADOW_MARGIN_Y,
            None,
            Some(header),
            list,
            Some(footer),
        )
    }

    /// The New file dialog. One field, one line under it and two buttons, on
    /// the same floating surface the picker uses: one shadow, one radius, one
    /// padding, and every colour from the theme.
    fn new_file_window(&self, nf: &NewFile, w: f32, h: f32) -> Box<dyn Widget> {
        let t = self.t();
        let ww = NEW_FILE_W.min(w - crate::tree::SHADOW_MARGIN_X);
        let hh = NEW_FILE_H.min(h - crate::tree::SHADOW_MARGIN_Y);
        let inner = (ww - FLOAT_PANEL_PAD * 2.0).max(80.0);

        let close = boxed(MinBox {
            w: 24.0,
            h: 24.0,
            child: boxed(Hit {
                id: ID_NEWFILE_CLOSE,
                child: boxed(Text::ltr("\u{d7}", 16.0, rgb_of(theme::TEXT_SECONDARY))),
            }),
        });
        let title = boxed(Sized {
            w: inner,
            h: 24.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(MinBox {
                        w: (inner - 24.0 - 8.0).max(60.0),
                        h: 24.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![boxed(Text::new(
                                t.new_file_word,
                                16.0,
                                rgb_of(theme::TEXT_PRIMARY),
                            ))],
                        }),
                    }),
                    close,
                ],
            }),
        });

        let mut field = TextField::new(
            ID_NEWFILE_NAME,
            (inner - NEW_FILE_LABEL_W - 8.0).max(80.0),
            30.0,
        );
        field.value = nf.field.clone();
        field.caret = nf.caret;
        field.sel = nf.sel;
        field.focused = true;
        field.px = 14.0;
        field.dir = content_dir();
        field.bg = rgb_of(theme::BG_SUNKEN);
        field.border = rgb_of(theme::BORDER_SUBTLE);
        field.fg = rgb_of(theme::TEXT_PRIMARY);
        field.dim = rgb_of(theme::TEXT_SECONDARY);
        field.ring = rgb_of(theme::FOCUS_RING);

        let name_row = boxed(Sized {
            w: inner,
            h: 30.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: true,
                children: vec![
                    boxed(Sized {
                        w: NEW_FILE_LABEL_W,
                        h: 30.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![boxed(Text::new(
                                t.name_word,
                                13.0,
                                rgb_of(theme::TEXT_SECONDARY),
                            ))],
                        }),
                    }),
                    boxed(field),
                ],
            }),
        });

        // The line under the field is the dialog's answer to a name it did not
        // take. It is empty until there is something to say, and its room is
        // held either way so the panel does not jump when it speaks.
        let (line, line_rgb) = match nf.why {
            Some(NewFileErr::Taken) => {
                (t.name_taken_word, rgb_of(theme::STATE_ERROR_ON_SELECTED))
            }
            Some(NewFileErr::Failed) => (t.failed, rgb_of(theme::STATE_ERROR_ON_SELECTED)),
            None => ("", rgb_of(theme::TEXT_SECONDARY)),
        };
        let why = boxed(Sized {
            w: inner,
            h: 18.0,
            child: boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    // The line belongs to the field it is about, so it starts
                    // where the field starts rather than at the panel's edge.
                    boxed(MinBox {
                        w: NEW_FILE_LABEL_W + 8.0,
                        h: 18.0,
                        child: boxed(Text::new("", 13.0, rgb_of(theme::TEXT_SECONDARY))),
                    }),
                    boxed(Text::new(line, 13.0, line_rgb)),
                ],
            }),
        });

        let mut cancel = Button::new(ID_NEWFILE_CANCEL, t.cancel_word);
        cancel.bg = rgb_of(theme::BG_FIELD);
        cancel.hover_bg = Some(rgb_of(theme::BG_HOVER));
        cancel.fg = rgb_of(theme::TEXT_PRIMARY);
        cancel.px = 14.0;
        cancel.pad_x = 18.0;
        cancel.pad_y = 8.0;
        cancel.full_w = true;
        cancel.radius = 8.0;
        cancel.ring = rgb_of(theme::FOCUS_RING);
        cancel.dir = if self.chrome_rtl() {
            fileconv::text::bidi::Dir::Rtl
        } else {
            fileconv::text::bidi::Dir::Ltr
        };
        cancel.focus = self.focus == Some(ID_NEWFILE_CANCEL);
        cancel.hot = self.hot(ID_NEWFILE_CANCEL);
        cancel.down = self.pressed == Some(ID_NEWFILE_CANCEL);

        // The action is the accent and the way out is the quiet field colour,
        // the way the picker's footer is: one thing to do, and one way back.
        let mut create = Button::new(ID_NEWFILE_CREATE, t.create_word);
        create.bg = rgb_of(theme::ACCENT_PRIMARY);
        create.hover_bg = Some(rgb_of(theme::ACCENT_PRIMARY_HOVER));
        create.fg = rgb_of(theme::ACCENT_ON);
        create.px = 14.0;
        create.pad_x = 18.0;
        create.pad_y = 8.0;
        create.full_w = true;
        create.radius = 8.0;
        create.ring = rgb_of(theme::FOCUS_RING);
        create.dir = cancel.dir;
        create.focus = self.focus == Some(ID_NEWFILE_CREATE);
        create.hot = self.hot(ID_NEWFILE_CREATE);
        create.down = self.pressed == Some(ID_NEWFILE_CREATE);

        // The buttons sit where a dialog's buttons sit, at the end of the row:
        // the way out first, the act second, in the order the picker uses.
        let footer = boxed(Sized {
            w: inner,
            h: 34.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(MinBox {
                        w: (inner - 2.0 * NEW_FILE_BTN_W - 16.0).max(0.0),
                        h: 34.0,
                        child: boxed(Text::new("", 13.0, rgb_of(theme::TEXT_SECONDARY))),
                    }),
                    boxed(Sized {
                        w: NEW_FILE_BTN_W,
                        h: 34.0,
                        child: boxed(cancel),
                    }),
                    boxed(Sized {
                        w: NEW_FILE_BTN_W,
                        h: 34.0,
                        child: boxed(create),
                    }),
                ],
            }),
        });

        let body = boxed(Column {
            spacing: 10.0,
            fill_w: true,
            children: vec![name_row, why],
        });

        Self::float_panel(
            ID_NEWFILE,
            ww + crate::tree::SHADOW_MARGIN_X,
            hh + crate::tree::SHADOW_MARGIN_Y,
            None,
            Some(title),
            body,
            Some(footer),
        )
    }

    fn choose_view(&mut self, v: u8) {
        if self.view == v {
            
            self.cycle_chrome();
        } else {
            if self.view != v {
                self.tree_scroll = 0.0;
            }
            self.view = v;
            self.compact = false;
            self.focus_mode = false;
        }
    }
    
    fn cycle_chrome(&mut self) {
        if self.focus_mode {
            
            self.focus_mode = false;
            self.compact = false;
        } else if self.compact {
            
            self.focus_mode = true;
        } else {
            
            self.compact = true;
        }
    }

    fn split_enabled(&self) -> bool {
        let (_, _, cw, _) = self.content_rect.get();
        sigha_base::law!(limits, not-a-limit, "a layout threshold in the window, not a limit on what the tool accepts");
        self.doc_count() >= 2 && cw >= 648.0
    }

    fn activate_tab(&mut self, path: &str) {
        if self.split && self.focus_pane == 1 {
            // A pane keeps the document it has. Putting the first pane's
            // document into the second would show one file twice, which is not
            // a split.
            if self.active.as_deref() == Some(path) {
                return;
            }
            self.pane_b = Some(path.to_string());
        } else if self.split && self.pane_b.as_deref() == Some(path) {
            return;
        }
        self.open_tab(path);
    }

            /// Ask for the terminal timings to print. Only `--frames` sets this.
    pub fn set_stats(&mut self, on: bool) {
        self.stats_on = on;
    }

    pub fn toggle_compact(&mut self) {
        self.cycle_chrome();
    }

    /// Ctrl+T: open a terminal tab, or close the one that is open. The tab is a
    /// sentinel like START_TAB, so it inherits the tab row, the split and the
    /// close button, and it is never written to the session: it names a live
    /// child, not a file.
    pub fn toggle_terminal(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t == TERM_TAB) {
            self.close_tab(i);
            return;
        }
        let t_open = std::time::Instant::now();
        match crate::term::Term::open(24, 80) {
            Ok(t) => {
                let open_ms = t_open.elapsed().as_secs_f64() * 1000.0;
                let t_rest = std::time::Instant::now();
                self.term = Some(t);
                self.tabs.push(TERM_TAB.to_string());
                self.active = Some(TERM_TAB.to_string());
                self.view = VIEW_TREE;
                self.close_ctx();
                self.save_session();
                if self.stats_on {
                    println!(
                    "term: ctrl+t spent {open_ms:.2} ms opening the child, {:.2} ms on the tab and session",
                    t_rest.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }
            Err(why) => {
                // No pty, or no shell: say so where the app already says things,
                // and leave no half-open tab behind.
                eprintln!("wui: terminal: {why}");
                self.notice = Some(std::borrow::Cow::Owned(why));
            }
        }
    }

    /// What the child has cost so far: bytes read, passes over them, and the
    /// parse time. The window records a delta per frame, which is how a flood
    /// gets attributed to reading instead of guessing.
    pub fn term_cost(&self) -> (u64, u64, f64, f64) {
        match self.term.as_ref() {
            Some(t) => (t.bytes, t.passes, t.parse_ms, t.max_pass_ms),
            None => (0, 0, 0.0, 0.0),
        }
    }

    /// The pty's master, for the event loop's poll set.
    pub fn term_fd(&self) -> Option<crate::wake::Fd> {
        self.term.as_ref().map(|t| t.fd())
    }

    /// The session itself, for the proof instruments, which drive a real
    /// command through the same terminal the window shows.
    pub fn term_mut(&mut self) -> Option<&mut crate::term::Term> {
        self.term.as_mut()
    }

    /// Read what the child wrote. Called when its fd is readable and again at
    /// the top of a frame, so nothing waits for the next key to be drawn.
    pub fn drain_term(&mut self) -> bool {
        match self.term.as_mut() {
            Some(t) => t.drain(),
            None => false,
        }
    }

    /// Give the child the pane's rows and columns. The size comes from the last
    /// frame's layout, so a resize reaches the child one frame after the pane
    /// changed, which during a drag is invisible.
    fn fit_term(&mut self, engine: &mut crate::text::TextEngine) {
        let (w, h) = self.term_px.get();
        if w < 1.0 || h < 1.0 {
            return;
        }
        let Some((cols, rows)) = crate::term_view::TermView::fit(engine, w, h) else {
            return;
        };
        if let Some(t) = self.term.as_mut()
            && let Err(why) = t.fit(rows, cols) {
                eprintln!("wui: terminal resize: {why}");
            }
    }

    /// Tell the child the size the frame just laid out.
    ///
    /// `scene` fits the terminal at its top, from the geometry of the last
    /// frame, which keeps the drawing right. That leaves the geometry this
    /// frame decided unsent until another frame happens, and a shell waiting
    /// at its prompt never forces one, so the resize is simply lost. The
    /// window calls this right after a frame, while the geometry it just
    /// computed is still the current one.
    pub fn fit_term_now(&mut self, engine: &mut crate::text::TextEngine) {
        self.fit_term(engine);
    }

    /// A selection in the terminal pane, dragged with shift held.
    ///
    /// Shift because a program that asked for the mouse owns the plain drag, and
    /// because every terminal that has both uses shift to say "this drag is the
    /// window's". When the program asked for no mouse at all there is nothing to
    /// take the plain drag away from, so a plain drag selects.
    ///
    /// The selection is stored as the cells the pointer went over, in the
    /// screen's own columns, and the text it produces is worked out through the
    /// column map when a copy reads it.
    fn term_select(&mut self, ev: &Event) {
        if let Event::PointerUp { .. } = ev {
            self.term_drag = false;
            return;
        }
        let down = matches!(ev, Event::PointerDown { .. });
        if !down && !self.term_drag {
            return;
        }
        let (ox, oy, w, h, adv, line) = self.term_rect.get();
        if adv <= 0.0 || line <= 0.0 {
            return;
        }
        let (x, y) = match ev {
            Event::PointerDown { x, y, .. } => (*x, *y),
            // The event's own position, not the one the demo latched last frame:
            // this runs before that is updated, and reading the old one puts the
            // end of a drag one motion behind the pointer.
            Event::PointerMove { x, y } => (*x, *y),
            _ => return,
        };
        if x < ox || y < oy || x >= ox + w || y >= oy + h {
            return;
        }
        if self.term_scroll.get() != 0 {
            return;
        }
        // What the grid says about the cell under the pointer. Read in a block
        // of its own so the borrow ends before the selection is written.
        let at = {
            let Some(t) = self.term.as_ref() else { return };
            let g = t.grid.borrow();
            if down && g.mouse_mode != fileconv::vt::MouseMode::Off && !self.shift {
                return;
            }
            let screen_row = (((y - oy) / line).floor().max(0.0)) as usize;
            let Some(cells) = g.line(screen_row) else { return };
            if cells.is_empty() {
                return;
            }
            // The column the pointer is over, on the screen. The text a copy
            // produces goes through the column map when it is read, because the
            // span a drag covers is not a range of logical columns on a line
            // drawn right to left.
            let vis_col = (((x - ox) / adv).floor().max(0.0)) as usize;
            let visible = (h / line).floor().max(0.0) as usize;
            let kept = g.kept_rows();
            let row = crate::term_sel::kept_row(kept, visible, 0, screen_row);
            (row, vis_col.min(cells.len() - 1), kept)
        };
        let (row, col, kept) = at;
        if down {
            self.term_drag = true;
            self.term_sel_kept = kept;
            *self.term_sel.borrow_mut() =
                Some(crate::term_sel::Sel::new((row, col), (row, col)));
        } else if let Some(s) = self.term_sel.borrow_mut().as_mut() {
            s.head = (row, col);
        }
    }

    /// A pointer event over the terminal pane, turned into the bytes the program
    /// asked for with DECSET 1000, 1002 or 1003. Nothing is sent when the program
    /// asked for no mouse, when the view is scrolled back (the rows on screen are
    /// then not the live grid and a click has no cell to name yet), or when the
    /// pointer is outside the pane.
    fn term_mouse(&mut self, ev: &Event) {
        // Shift says the drag is the window's, the way it does in every terminal
        // that has both: the program keeps the plain drag it asked for, and a
        // selection is still one modifier away.
        if self.shift {
            return;
        }
        let (ox, oy, w, h, adv, line) = self.term_rect.get();
        if adv <= 0.0 || line <= 0.0 {
            return;
        }
        let (x, y) = match ev {
            Event::PointerDown { x, y, .. } | Event::PointerUp { x, y, .. } => (*x, *y),
            // The event's own position: the pointer field is one motion behind
            // here, which would report the drag at the cell before this one.
            Event::PointerMove { x, y } => (*x, *y),
            Event::Scroll { .. } => self.pointer,
            _ => return,
        };
        if x < ox || y < oy || x >= ox + w || y >= oy + h {
            return;
        }
        if self.term_scroll.get() != 0 {
            return;
        }
        let Some((action, button)) = mouse_action(ev, self.term_held) else { return };
        if let Event::PointerDown { .. } = ev {
            self.term_held = Some(button);
        }
        if let Event::PointerUp { .. } = ev {
            self.term_held = None;
        }
        let Some(t) = self.term.as_ref() else { return };
        let (mode, sgr) = {
            let g = t.grid.borrow();
            (g.mouse_mode, g.mouse_sgr)
        };
        if mode == fileconv::vt::MouseMode::Off {
            return;
        }
        let vis_col = (((x - ox) / adv).floor().max(0.0)) as usize;
        let row = (((y - oy) / line).floor().max(0.0)) as usize;
        // The click names a visual cell and the program wrote a logical one, so
        // the column goes through the same map the paint draws with.
        let logical = {
            let g = t.grid.borrow();
            let Some(cells) = g.line(row) else { return };
            if vis_col >= cells.len() {
                return;
            }
            let text: String = cells.iter().map(|c| c.ch).collect();
            fileconv::shape::logical_of(&fileconv::shape::visual_columns(&text), vis_col)
        };
        let Some(bytes) = fileconv::vt::encode_mouse(
            mode,
            sgr,
            action,
            button,
            (logical as u16).saturating_add(1),
            (row as u16).saturating_add(1),
        ) else {
            return;
        };
        if let Some(t) = self.term.as_mut() {
            t.send_bytes(&bytes);
        }
    }

    /// Whether shift is held, as the last modifier event said. The window's
    /// keys are chosen by it: in the terminal the shifted form is the window's
    /// and the plain one is the child's.
    pub fn shift_held(&self) -> bool {
        self.shift
    }

    /// The text the terminal's selection covers, in the order the program wrote
    /// it, or nothing when there is no selection to copy.
    pub fn term_selection_text(&self) -> Option<String> {
        let sel = (*self.term_sel.borrow())?;
        if sel.is_empty() {
            return None;
        }
        let t = self.term.as_ref()?;
        let g = t.grid.borrow();
        let out = sel.text(&g);
        Some(out)
    }

    /// What programs in the terminal asked for and this build refused, and how
    /// many times in all, for the summary a measurement run prints.
    pub fn term_ignored(&self) -> Option<(u64, Vec<String>)> {
        let t = self.term.as_ref()?;
        let g = t.grid.borrow();
        Some((g.ignored_controls, g.ignored_seen.clone()))
    }

    /// Whether the terminal is the tab on screen. The keys the window takes are
    /// decided by this: in the terminal a ctrl and a letter is the child's.
    pub fn terminal_has_focus(&self) -> bool {
        self.active.as_deref() == Some(TERM_TAB)
    }

    fn terminal_view(&self, w: f32, h: f32) -> Box<dyn Widget> {
        let Some(t) = self.term.as_ref() else {
            return self.watermark(w, h);
        };
        // A line kept moves every row behind it, and the selection names rows.
        // Dropping it is the honest thing: a highlight over text it no longer
        // matches is worse than no highlight.
        if t.grid.borrow().kept_rows() != self.term_sel_kept {
            *self.term_sel.borrow_mut() = None;
        }
        self.term_px.set((w, h));
        boxed(Sized {
            w,
            h,
            child: boxed(crate::term_view::TermView {
                grid: std::rc::Rc::clone(&t.grid),
                scroll: self.term_scroll.get(),
                id: ID_TERM,
                focused: self.active.as_deref() == Some(TERM_TAB),
                cursor_on: t.exit.is_none(),
                rect: std::rc::Rc::clone(&self.term_rect),
                sel: std::rc::Rc::clone(&self.term_sel),
            }),
        })
    }

    fn doc_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.as_str() != START_TAB).count()
    }

    fn tab_title(&self, path: &str) -> String {
        if path == TERM_TAB {
            self.t().terminal.to_string()
        } else if path == START_TAB {
            self.t().new_tab.to_string()
        } else {
            path.to_string()
        }
    }

    
    // The heading says tabs and the rows under it are the open documents: one row
    // per document, which is what a tab is here. Do not rename either side to match
    // the other; the word in the heading is the one the interface uses for them.
    fn tabs_header_label(&self) -> String {
        format!("{} ({})", self.t().tabs, self.num(self.tabs.len()))
    }

    /// How much of the top of the window the bar takes right now. Everything
    /// that lays out against the bar asks this, so the content moves up by
    /// exactly what the bar gives back and the two cannot disagree.
    fn bar_h(&self) -> f32 {
        if self.compact && !self.focus_mode && !self.bar_up {
            COMPACT_STRIP_H
        } else {
            BAR_H
        }
    }

    /// Bring the bar up or let it down. The reveal itself is the pointer
    /// reaching the top edge of the window; that zone is a strip the height of
    /// the collapsed bar plus the same edge band the sidebar reveals from, and
    /// it is the only reveal zone here. The reference also keeps a hovered bar
    /// open while the pointer has left the window entirely; that needs the
    /// platform to report the pointer outside the window, which it refuses to do
    /// on Linux, so it is not part of this and is not promised.
    pub fn set_bar_up(&mut self, up: bool) {
        self.bar_up = up;
    }

    fn panel_revealed(&self, size: (f32, f32)) -> bool {
        if !self.compact || self.focus_mode {
            return false;
        }
        let sidebar_w = self.sidebar_width(size.0);
        self.sb_w_now.set(sidebar_w);
        let edge = if self.panel_left() {
            self.pointer.0
        } else {
            size.0 - self.pointer.0
        };
        let inside = if self.panel_left() {
            self.pointer.0 <= sidebar_w + ACTIVITY_W
        } else {
            self.pointer.0 >= size.0 - sidebar_w - ACTIVITY_W
        };
        let r = edge <= EDGE_REVEAL || inside;
        if std::env::var("SIGHA_TRACE_REVEAL").is_ok() {
            eprintln!(
                "wui: reveal compact={} pointer=({:.0},{:.0}) edge={:.0} inside={} -> {}",
                self.compact, self.pointer.0, self.pointer.1, edge, inside, r
            );
        }
        r
    }

    fn activity_item(&self, id: u64, selected: bool, icon: Box<dyn Widget>) -> Box<dyn Widget> {
        let face = icon_face(icon_state(true, selected, self.hot(id)));
        let fill = match face.fill {
            Some(c) => solid(c),
            None => [0.0, 0.0, 0.0, 0.0],
        };
        boxed(Hit {
            id,
            child: boxed(Sized {
                w: 32.0,
                h: 32.0,
                child: boxed(Container {
                    ring_alpha: 1.0,
                    ring: if self.focus == Some(id) {
                        Some(rgb_of(theme::FOCUS_RING))
                    } else {
                        None
                    },
                    color: fill,
                    padding: 7.0,
                    fill_h: true,
                    radius: 10.0,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: true,
                        children: vec![icon],
                    }),
                }),
            }),
        })
    }

    fn activity_bar(&self, w: f32, h: f32) -> Box<dyn Widget> {
        
        let ink = |on: bool| rgb_of(icon_face(icon_state(true, on, false)).glyph);
        let files_icon = boxed(crate::tree::PathIcon {
            which: 0,
            size: 18.0,
            rgb: ink(self.view == VIEW_TREE),
        });
        let search_icon = boxed(crate::tree::PathIcon {
            which: 1,
            size: 18.0,
            rgb: ink(self.view == VIEW_SEARCH),
        });
        let tabs_icon = boxed(crate::tree::PathIcon {
            which: 2,
            size: 18.0,
            rgb: ink(self.view == VIEW_CONV),
        });
        let gear = boxed(crate::tree::PathIcon {
            which: 3,
            size: 18.0,
            rgb: ink(self.view == VIEW_SETTINGS),
        });
        boxed(Sized {
            w,
            h,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                
                color: solid(theme::BG_BASE),
                padding: 8.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column {
                    spacing: 6.0,
                    fill_w: true,
                    children: vec![
                        boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![self.activity_item(ID_ACT_FILES, self.view == VIEW_TREE, files_icon)],
                        }),
                        boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![self.activity_item(ID_ACT_SEARCH, self.view == VIEW_SEARCH, search_icon)],
                        }),
                        boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![self.activity_item(ID_ACT_CONV, self.view == VIEW_CONV, tabs_icon)],
                        }),
                        boxed(Gap((h - 168.0).max(8.0))),
                        boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![self.activity_item(ID_ACT_SETTINGS, self.view == VIEW_SETTINGS, gear)],
                        }),
                    ],
                }),
            }),
        })
    }

    fn icon_button(&self, id: u64, glyph: &str, enabled: bool, on: bool) -> Box<dyn Widget> {
        let face = icon_face(icon_state(enabled, on, self.hot(id)));
        
        let rgb = if self.focus == Some(id) {
            rgb_of(theme::TEXT_PRIMARY)
        } else {
            rgb_of(face.glyph)
        };
        
        let fill = match face.fill {
            Some(c) => solid(c),
            None => [0.0, 0.0, 0.0, 0.0],
        };
        boxed(Hit {
            id,
            child: boxed(Sized {
                w: 24.0,
                h: 24.0,
                child: boxed(Container {
                ring_alpha: 1.0,
                    ring: if enabled && self.focus == Some(id) {
                        Some(rgb_of(theme::FOCUS_RING))
                    } else {
                        None
                    },
                    color: fill,
                    padding: 0.0,
                    fill_h: true,
                    radius: 8.0,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: true,
                        children: vec![if glyph == "split" {
                            boxed(crate::tree::SplitIcon { rgb })
                        } else {
                            boxed(Text::ltr(glyph, 16.0, rgb))
                        }],
                    }),
                }),
            }),
        })
    }

    /// A toolbar button whose face is a widget rather than a letter: the same
    /// box, the same focus ring and the same hover the letter buttons get.
    fn tool_button(&self, id: u64, enabled: bool, on: bool, face: Box<dyn Widget>) -> Box<dyn Widget> {
        let face_rgb = icon_face(icon_state(enabled, on, self.hot(id)));
        let fill = match face_rgb.fill {
            Some(c) => solid(c),
            None => [0.0, 0.0, 0.0, 0.0],
        };
        boxed(Hit {
            id,
            child: boxed(Sized {
                w: 24.0,
                h: 24.0,
                child: boxed(Container {
                    ring_alpha: 1.0,
                    ring: if enabled && self.focus == Some(id) {
                        Some(rgb_of(theme::FOCUS_RING))
                    } else {
                        None
                    },
                    color: fill,
                    padding: 0.0,
                    fill_h: true,
                    radius: 8.0,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: true,
                        children: vec![face],
                    }),
                }),
            }),
        })
    }

    fn tab_section(&self, w: f32, small: bool) -> Box<dyn Widget> {
        if self.tabs.is_empty() {
            return boxed(Gap(0.0));
        }
        let row_h = if small { TAB_ROW_H_SMALL } else { TAB_ROW_H };
        
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        if self.split {
            let mut order: Vec<usize> = (0..self.tabs.len()).collect();
            let a = self.active.as_ref().and_then(|p| self.tabs.iter().position(|t| t == p));
            let b = self
                .pane_b
                .as_ref()
                .and_then(|p| self.tabs.iter().position(|t| t == p));
            if let (Some(a), Some(b)) = (a, b) {
                order.retain(|&i| i != a && i != b);
                order.insert(0, a);
                order.insert(1, b);
            }
            let mut pair: Vec<Box<dyn Widget>> = Vec::new();
            for (n, &i) in order.iter().enumerate() {
                let path = &self.tabs[i];
                if n < 2 && order.len() >= 2 {
                    pair.push(self.tab_row(i, path, w, row_h));
                } else {
                    rows.push(self.tab_row(i, path, w, row_h));
                }
            }
            if pair.len() == 2 {
                rows.insert(
                    0,
                    boxed(Container {
                        
                        ring: Some(rgb_of(theme::BORDER_SUBTLE)),
                        ring_alpha: 0.11,
                        color: solid(theme::BG_SIDEBAR),
                        
                        padding: 1.0,
                        fill_h: false,
                        radius: 12.0,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: pair,
                        }),
                    }),
                );
            }
        } else {
            for (i, path) in self.tabs.iter().enumerate() {
                rows.push(self.tab_row(i, path, w, row_h));
            }
        }
        
        if self.tabs_collapsed {
            rows.clear();
        }
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: vec![
                boxed(Column {
                    spacing: 8.0,
                    fill_w: true,
                    children: rows,
                }),
                boxed(Gap(16.0)),
            ],
        })
    }

    fn tab_row(&self, i: usize, path: &str, width: f32, h: f32) -> Box<dyn Widget> {
        let id = ID_TAB0 + i as u64;
        let active = self.active.as_deref() == Some(path);
        let hovered = self.hot(id);
        
        let base = if active {
            theme::BG_SELECTED
        } else if hovered {
            theme::BG_HOVER
        } else {
            theme::BG_SIDEBAR
        };
        
        let fill = rgb_of(base);
        
        let inner = boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: [0.0, 0.0, 0.0, 0.0],
            padding: 4.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(Gap(8.0)),
                    if path == START_TAB {
                        
                        boxed(Sized {
                            w: 16.0,
                            h: 20.0,
                            child: boxed(crate::tree::Mark::new(
                                16.0,
                                rgb_of(if active {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                            )),
                        })
                    } else {
                        self.row_icon(path, path, false, active)
                    },
                    boxed(MinBox {
                        w: (width - 32.0 - 16.0 - 8.0 - 16.0 - 8.0).max(40.0),
                        h: 24.0,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: {
                                let lines: Vec<Box<dyn Widget>> = vec![boxed(Gap(4.0)), boxed(Row {
                                    spacing: 0.0,
                                    rtl: self.chrome_rtl(),
                                    fill_w: true,
                                    center: false,
                                    
                                    children: vec![boxed(if path == START_TAB {
                                        Text::new(
                                            &self.tab_title(path),
                                            14.0,
                                            rgb_of(theme::TEXT_PRIMARY),
                                        )
                                    } else {
                                        Text::ltr(
                                            &self.tab_title(path),
                                            14.0,
                                            rgb_of(theme::TEXT_PRIMARY),
                                        )
                                    })],
                                })];
                                lines
                            },
                        }),
                    }),
                    boxed(Column {
                        spacing: 0.0,
                        fill_w: false,
                        children: vec![
                            
                            boxed(Gap(8.0)),
                            boxed(Sized {
                                w: 16.0,
                                h: 16.0,
                                child: boxed(Hit {
                                    id: ID_REMOVE0 + i as u64,
                                    child: boxed(Row {
                                        spacing: 0.0,
                                        rtl: self.chrome_rtl(),
                                        fill_w: true,
                                        center: true,
                                        children: vec![boxed(Text::ltr(
                                            "×",
                                            16.0,
                                            if hovered {
                                                rgb_of(theme::TEXT_PRIMARY)
                                            } else {
                                                rgb_of(theme::TEXT_SECONDARY)
                                            },
                                        ))],
                                    }),
                                }),
                            }),
                        ],
                    }),
                    boxed(Gap(8.0)),
                ],
            }),
        });
        
        let _ = h;
        let edge = boxed(Gap(2.0));
        let (first, second) = if self.chrome_rtl() {
            (edge, inner)
        } else {
            (inner, edge)
        };
        boxed(Hit {
            id,
            child: boxed(Sized {
                w: width,
                h,
                child: boxed(Container {
                ring_alpha: 1.0,
                    ring: if self.focus == Some(id) {
                        Some(rgb_of(theme::FOCUS_RING))
                    } else {
                        None
                    },
                    color: rgba(fill[0], fill[1], fill[2], 255),
                    padding: 0.0,
                    fill_h: true,
                    radius: 12.0,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![first, second],
                    }),
                }),
            }),
        })
    }

    fn settings_rows(&self, w: f32) -> Box<dyn Widget> {
        let mut rows: Vec<Box<dyn Widget>> = Vec::with_capacity(SETTINGS_LINES.len());
        for line in SETTINGS_LINES {
            let id = line.id;
            let hovered = self.hot(id);
            let fill = Self::settings_row_fill(hovered);
            
            let value = (line.control)(self).current_label().to_string();
            rows.push(boxed(Hit {
                id,
                child: boxed(MinBox {
                    w,
                    h: 36.0,
                    child: boxed(Container {
                        ring_alpha: 1.0,
                        ring: if self.focus == Some(id) {
                            Some(rgb_of(theme::FOCUS_RING))
                        } else {
                            None
                        },
                        color: rgba(fill[0], fill[1], fill[2], 255),
                        padding: 12.0,
                        
                        fill_h: false,
                        radius: 8.0,
                        child: boxed(Row {
                            spacing: 8.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![
                                boxed(Text::new(
                                    (line.label)(self.t()),
                                    14.0,
                                    rgb_of(theme::TEXT_PRIMARY),
                                )),
                                boxed(Text::new(&value, 12.0, rgb_of(theme::TEXT_SECONDARY))),
                            ],
                        }),
                    }),
                }),
            }));
        }
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: rows,
        })
    }

    fn settings_page(&self, _w: f32, _h: f32) -> Box<dyn Widget> {
        
        let mut lines: Vec<Box<dyn Widget>> = vec![
            boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![boxed(Text::new(
                    self.t().settings,
                    16.0,
                    rgb_of(theme::TEXT_PRIMARY),
                ))],
            }),
            boxed(Gap(20.0)),
        ];
        for (i, line) in SETTINGS_LINES.iter().enumerate() {
            if i > 0 {
                lines.push(boxed(Gap(12.0)));
            }
            lines.push(self.setting_line((line.label)(self.t()), boxed((line.control)(self))));
        }
        boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: solid(theme::BG_BASE),
            padding: 24.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Column {
                spacing: 0.0,
                fill_w: true,
                children: lines,
            }),
        })
    }

    fn sidebar_width(&self, win: f32) -> f32 {
        let auto = (win * 0.28).clamp(SIDEBAR_MIN, SIDEBAR_MAX).min(win * 0.5);
        match self.sidebar_w_override {
            Some(w) => w.clamp(SIDEBAR_MIN, SIDEBAR_MAX).min(win * 0.5),
            None => auto,
        }
    }    fn sidebar_title(&self, inner_w: f32) -> Box<dyn Widget> {
        // One label for one list. The panel holds the open files and nothing
        // else, so its bar says so, and the panel itself starts at its first
        // row: two labels for one list is one label too many.
        // One label for one list, in every view. The panel holds the open
        // files and nothing else, so it says what it holds whether the search
        // field is up or not; a second name for the same list was the thing
        // this bar was asked to stop doing.
        let label = self.t().open_files.to_string();
        let badge = self.count_badge();
        let mut group: Vec<Box<dyn Widget>> = vec![boxed(Text::new(
            &label,
            13.0,
            rgb_of(theme::TEXT_SECONDARY),
        ))];
        if let Some(b) = badge {
            group.push(b);
        }
        let button = |id: u64, child: Box<dyn Widget>| {
            boxed(MinBox {
                w: 20.0,
                h: 20.0,
                child: boxed(Hit {
                    id,
                    child: boxed(Sized {
                        w: 20.0,
                        h: 20.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![child],
                        }),
                    }),
                }),
            })
        };
        boxed(MinBox {
            w: inner_w,
            h: SIDEBAR_TITLE_H,
            child: boxed(Row {
                spacing: 8.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(MinBox {
                        w: (inner_w - 92.0).max(40.0),
                        h: 20.0,
                        child: boxed(Row {
                            spacing: 8.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: group,
                        }),
                    }),
                    button(
                        ID_SIDEBAR_TOGGLE,
                        boxed(Text::ltr(
                            if self.chrome_rtl() { "\u{bb}" } else { "\u{ab}" },
                            14.0,
                            rgb_of(theme::TEXT_SECONDARY),
                        )),
                    ),
                    button(
                        ID_ADD_TAB,
                        boxed(Text::ltr("+", 15.0, rgb_of(theme::TEXT_SECONDARY))),
                    ),
                    button(
                        ID_BAR_SETTINGS,
                        boxed(crate::tree::PathIcon {
                            which: 3,
                            size: 15.0,
                            rgb: rgb_of(theme::TEXT_SECONDARY),
                        }),
                    ),
                ],
            }),
        })
    }

    fn panel_frame(&self, inner_w: f32, children: Vec<Box<dyn Widget>>) -> Box<dyn Widget> {
        
        boxed(Inset::all(
            PANEL_GAP,
            boxed(Container {
                // The sidebar is the window: same fill, no border, no radius,
                // no shadow. The divider is the only thing that says where it
                // ends.
                ring: None,
                ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 16.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column {
                    spacing: 0.0,
                    fill_w: true,
                    children: {
                        
                        let mut all: Vec<Box<dyn Widget>> =
                            vec![self.sidebar_title(inner_w)];
                        all.extend(children);
                        all
                    },
                }),
            }),
        ))
    }

    fn file_count_label(&self) -> Option<String> {
        let n = match &self.folder {
            Some(t) => t.rows.iter().filter(|r| !r.dir).count(),
            None => self.files.len(),
        };
        if n == 0 {
            None
        } else {
            Some(crate::strings::counted(
                self.ui_lang,
                crate::strings::Noun::File,
                n,
            ))
        }
    }

    fn list_footer(&self, inner_w: f32) -> Box<dyn Widget> {
        let Some(line) = self.notice.as_deref() else {
            return boxed(Gap(FOOTER_H));
        };
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: vec![
                boxed(Gap(8.0)),
                
                boxed(Sized {
                    w: inner_w,
                    h: 1.0,
                    child: boxed(Container {
                        ring: None,
                        ring_alpha: 1.0,
                        color: solid(theme::BORDER_SUBTLE),
                        padding: 0.0,
                        fill_h: true,
                        radius: 0.0,
                        child: boxed(Gap(0.0)),
                    }),
                }),
                boxed(Gap(8.0)),
                boxed(MinBox {
                    w: inner_w,
                    h: 24.0,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![boxed(Text::new(
                            line,
                            12.0,
                            rgb_of(theme::TEXT_SECONDARY),
                        ))],
                    }),
                }),
            ],
        })
    }

    /// The rows the open-files panel shows, and the count in its header, from
    /// one list. The filter that used to shorten the rows is gone, and this is
    /// what keeps the header honest without it: there is no second count that
    /// can fall out of step with the rows.
    fn open_files_rows(&self) -> std::ops::Range<usize> {
        0..self.files.len()
    }

    /// How many documents are open. The badge and the label both read this, so
    /// the number in the bar cannot drift from the list it describes.
    fn open_count(&self) -> usize {
        self.open_files_rows().len()
    }

    /// The count of open documents, as a badge. The accent the selected row
    /// uses, not a colour of its own: one accent in the window, used twice. It
    /// is hidden at zero - an empty list has nothing to count - and its width
    /// grows with the digits so the label does not shift when the count does.
    fn count_badge(&self) -> Option<Box<dyn Widget>> {
        let count = self.open_count();
        if count == 0 {
            return None;
        }
        let digits = self.num(count);
        let w = 14.0 + 8.0 * digits.chars().count() as f32;
        let a = theme::ACCENT;
        Some(boxed(MinBox {
            w,
            h: 18.0,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                color: [
                    a[0] as f32 / 255.0,
                    a[1] as f32 / 255.0,
                    a[2] as f32 / 255.0,
                    0.2,
                ],
                padding: 4.0,
                fill_h: false,
                radius: 5.0,
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Text::new(
                        &digits,
                        13.0,
                        rgb_of(theme::TEXT_SECONDARY),
                    ))],
                }),
            }),
        }))
    }

    /// The panel put away: a fixed-width strip holding the control that brings
    /// it back and the count, so the window still says how many documents are
    /// open without giving a third of itself to a list that has nothing in it.
    /// The chevron is the way back and it never leaves with the thing it hides.
    fn sidebar_strip(&self, w: f32) -> Box<dyn Widget> {
        let mut kids: Vec<Box<dyn Widget>> = vec![
            boxed(Gap(8.0)),
            boxed(MinBox {
                w: 20.0,
                h: 20.0,
                child: boxed(Hit {
                    id: ID_SIDEBAR_TOGGLE,
                    child: boxed(Sized {
                        w: 20.0,
                        h: 20.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![boxed(Text::ltr(
                                if self.chrome_rtl() { "\u{ab}" } else { "\u{bb}" },
                                15.0,
                                rgb_of(theme::TEXT_PRIMARY),
                            ))],
                        }),
                    }),
                }),
            }),
        ];
        if let Some(badge) = self.count_badge() {
            kids.push(boxed(Gap(8.0)));
            kids.push(badge);
        }
        let _ = w;
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: kids,
        })
    }

    fn sidebar(&self, now_secs: u32, w: f32, h: f32) -> Box<dyn Widget> {
        if self.sidebar_hidden && self.view != VIEW_SETTINGS {
            return self.sidebar_strip(w);
        }
        let _ = now_secs;
        
        let h = h - 2.0 * PANEL_GAP - SIDEBAR_TITLE_H;
        let inner_w = w - 32.0 - 2.0 * PANEL_GAP;
        sigha_base::law!(limits, not-a-limit, "a layout threshold in the window, not a limit on what the tool accepts");
        let small = h < 500.0;
        
        if self.view == VIEW_SEARCH || self.view == VIEW_CONV {
            let row_h = if small { TAB_ROW_H_SMALL } else { TAB_ROW_H };
            let step = row_h + 8.0;
            let mut rows: Vec<Box<dyn Widget>> = Vec::new();
            for i in self.open_files_rows() {
                rows.push(self.file_row(i, &self.files[i].name, inner_w));
            }
            let head = {
                let busy = self.files.iter().filter(|f| f.busy).count();
                format!("{} ({})", self.t().converting, self.num(busy))
            };
            // The files panel has no heading of its own: its one label is in the
            // sidebar's bar, so the list starts at its first row instead of
            // under a second line saying the same thing.
            let mut kids: Vec<Box<dyn Widget>> = vec![boxed(Gap(8.0)), boxed(Gap(8.0))];
            let mut stack = 16.0 + 8.0 + 16.0;
            if self.view != VIEW_SEARCH {
                kids.push(boxed(MinBox {
                    w: inner_w,
                    h: 28.0,
                    child: boxed(Row {
                        spacing: 8.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![boxed(Text::new(
                            &head,
                            14.0,
                            rgb_of(theme::TEXT_SECONDARY),
                        ))],
                    }),
                }));
                kids.push(boxed(Gap(8.0)));
                stack += 28.0 + 8.0;
            }
            let avail = (h - stack).max(row_h * 2.0);
            let vn = ((avail + 8.0) / step).floor().max(2.0);
            let vh = vn * step - 8.0;
            self.tree_viewport.set(vh);
            let content_h = (rows.len() as f32 * step - 8.0).max(0.0);
            self.tree_content.set(content_h);
            kids.push(boxed(ScrollColumn {
                id: ID_TREE,
                spacing: 8.0,
                offset: self.tree_scroll,
                viewport_h: vh,
                width: inner_w,
                content_h,
                fade_rgb: Some(rgb_of(theme::BG_SIDEBAR)),
                bar_w: 4.0,
                bar_inset: 0.0,
                bar_rgb: [62, 67, 80],
                bar_alpha: 0.4,
                bar_rtl: self.chrome_rtl(),
                lane: 0.0,
                measured: None,
                children: rows,
            }));
            kids.push(boxed(Gap((avail - vh).max(0.0))));
            kids.push(self.list_footer(inner_w));
            return self.panel_frame(inner_w, kids);
        }
        let mut children: Vec<Box<dyn Widget>> = vec![
            boxed(Gap(8.0)),
            boxed(Gap(8.0)),
        ];
        match self.view {
            1 => {
                children.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: vec![boxed(Text::new(
                        self.t().settings,
                        16.0,
                        rgb_of(theme::TEXT_PRIMARY),
                    ))],
                }));
                children.push(boxed(Gap(8.0)));
                children.push(self.settings_rows(inner_w));
            }
            _ => {
                
                let header: Box<dyn Widget> = match &self.folder {
                    Some(t) => {
                        let name = t
                            .root
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| t.root.to_string_lossy().into_owned());
                        boxed(MinBox {
                            w: inner_w,
                            h: 28.0,
                            child: boxed(Row {
                                spacing: 8.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: true,
                                children: vec![
                                    boxed(Disclosure {
                                        open: !self.files_collapsed,
                                        rtl: self.chrome_rtl(),
                                        size: 16.0,
                                        rgb: rgb_of(theme::TEXT_SECONDARY),
                                    }),
                                    boxed(MinBox {
                                        w: (inner_w - 40.0).max(40.0),
                                        h: 20.0,
                                        child: boxed(Row {
                                            spacing: 8.0,
                                            rtl: self.chrome_rtl(),
                                            fill_w: true,
                                            center: false,
                                            children: {
                                                let mut kids: Vec<Box<dyn Widget>> =
                                                    vec![boxed(Text::new(
                                                        &name,
                                                        16.0,
                                                        rgb_of(theme::TEXT_PRIMARY),
                                                    ))];
                                                
                                                if let Some(count) = self.file_count_label() {
                                                    kids.push(boxed(Text::new(
                                                        &count,
                                                        12.0,
                                                        rgb_of(theme::TEXT_SECONDARY),
                                                    )));
                                                }
                                                kids
                                            },
                                        }),
                                    }),
                                    boxed(MinBox {
                                        w: 16.0,
                                        h: 16.0,
                                        child: boxed(Hit {
                                            id: ID_TREE_CLOSE,
                                            child: boxed(Text::ltr(
                                                "×",
                                                14.0,
                                                rgb_of(theme::TEXT_SECONDARY),
                                            )),
                                        }),
                                    }),
                                ],
                            }),
                        })
                    }
                    
                    None if self.files.is_empty() => boxed(MinBox {
                        w: inner_w,
                        h: 28.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![boxed(Text::new(
                                self.t().no_folder,
                                14.0,
                                rgb_of(theme::TEXT_SECONDARY),
                            ))],
                        }),
                    }),
                    
                    None => boxed(MinBox {
                        w: inner_w,
                        h: 28.0,
                        child: boxed(Row {
                            spacing: 8.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![boxed(Text::new(
                                &self.tabs_header_label(),
                                14.0,
                                rgb_of(theme::TEXT_SECONDARY),
                            ))],
                        }),
                    }),
                };
                let header_h = 28.0 + 8.0;
                children.push(boxed(Hit {
                    id: ID_SEC_FILES,
                    child: header,
                }));
                
                children.push(boxed(Gap(8.0)));
                let mut rows: Vec<Box<dyn Widget>> = Vec::with_capacity(self.files.len());
                match &self.folder {
                    Some(t) => {
                        if t.rows.is_empty() {
                            rows.push(boxed(Row {
                                spacing: 0.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: false,
                                children: vec![boxed(Text::new(
                                    self.t().empty_folder,
                                    14.0,
                                    rgb_of(theme::TEXT_SECONDARY),
                                ))],
                            }));
                        }
                        for (i, r) in t.rows.iter().enumerate() {
                            rows.push(self.tree_row(i, r, inner_w));
                        }
                    }
                    None => {
                        rows.push(self.tab_section(inner_w, small));
                    }
                }
                if self.files_collapsed {
                    rows.clear();
                }
                
                let stack = 16.0 + 8.0 + header_h + FOOTER_H + 16.0;
                let avail = (h - stack).max(ROW_H * 2.0);
                let n = ((avail + 8.0) / ROW_STEP).floor().max(2.0);
                let vh = n * ROW_STEP - 8.0;
                self.tree_viewport.set(vh);
                
                let tab_h = if self.tabs.is_empty() {
                    0.0
                } else {
                    self.tabs.len() as f32 * (if small { TAB_ROW_H_SMALL } else { TAB_ROW_H }) + 8.0
                };
                let content_h = (rows.len() as f32 * ROW_STEP - 8.0 + tab_h).max(0.0);
                self.tree_content.set(content_h);
                children.push(boxed(ScrollColumn {
                    id: ID_TREE,
                    spacing: 8.0,
                    offset: self.tree_scroll,
                    viewport_h: vh,
                    width: inner_w,
                    content_h,
                    fade_rgb: Some(rgb_of(theme::BG_SIDEBAR)),
                    bar_w: 4.0,
                    bar_inset: 0.0,
                    bar_rgb: [62, 67, 80],
                    bar_alpha: 0.4,
bar_rtl: self.chrome_rtl(),
lane: 0.0,
measured: None,
                    children: rows,
                }));
                
                children.push(boxed(Gap((avail - vh).max(0.0))));
                children.push(self.list_footer(inner_w));
            }
        }
        self.panel_frame(inner_w, children)
    }

    /// The start screen: the mark, the last three files opened, and the four
    /// actions. Nothing here draws a box to drop onto; dropping on the window
    /// still works, it is just not advertised with a target.
    fn home_screen(&self, _w: f32, h: f32) -> Box<dyn Widget> {
        let mut kids: Vec<Box<dyn Widget>> = Vec::new();
        kids.push(boxed(Row {
            spacing: 0.0,
            rtl: self.chrome_rtl(),
            fill_w: true,
            center: true,
            children: vec![boxed(Mark::new(
                56.0,
                rgb_of(crate::uiicon::mark_fill(theme::BG_BASE)),
            ))],
        }));

        let recent: Vec<&crate::recents::Recent> = self
            .recents
            .iter()
            .filter(|r| r.path.is_file())
            .take(START_RECENTS)
            .collect();
        if !recent.is_empty() {
            kids.push(boxed(Gap(26.0)));
            for (i, r) in recent.iter().enumerate() {
                kids.push(boxed(Gap(6.0)));
                // One width for every recent, so three of them read as a list
                // rather than three pills of three lengths.
                let b = self.start_button_sized(
                    ID_START0 + START_ACTIONS as u64 + i as u64,
                    &recent_label(&r.path),
                    true,
                );
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Sized {
                        w: RECENT_ROW_W,
                        h: RECENT_ROW_H,
                        child: b,
                    })],
                }));
            }
        }

        kids.push(boxed(Gap(30.0)));
        let labels = [
            self.t().open_files,
            self.t().open_folder,
            self.t().convert_word,
            self.t().edit_word,
        ];
        let mut buttons: Vec<Box<dyn Widget>> = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            if i > 0 {
                buttons.push(hspace(10.0));
            }
            buttons.push(self.start_button(ID_START0 + i as u64, label));
        }
        kids.push(boxed(Row {
            spacing: 0.0,
            rtl: self.chrome_rtl(),
            fill_w: true,
            center: true,
            children: buttons,
        }));

        let recent_h = if recent.is_empty() {
            0.0
        } else {
            26.0 + recent.len() as f32 * (RECENT_ROW_H + 6.0)
        };
        let content_h = 56.0 + recent_h + 30.0 + 38.0;
        boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: solid(theme::BG_BASE),
            padding: 24.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Column {
                spacing: 0.0,
                fill_w: true,
                children: vec![
                    boxed(Gap(((h - 48.0 - content_h) * 0.5).max(8.0))),
                    boxed(Column {
                        spacing: 0.0,
                        fill_w: true,
                        children: kids,
                    }),
                ],
            }),
        })
    }

    fn start_button(&self, id: u64, label: &str) -> Box<dyn Widget> {
        self.start_button_sized(id, label, false)
    }

    fn start_button_sized(&self, id: u64, label: &str, full_w: bool) -> Box<dyn Widget> {
        let mut b = Button::new(id, label);
        b.full_w = full_w;
        // One level of depth on this screen: the primary action is the only
        // raised thing on it. The other three sit on the surface and answer on
        // hover, so a glance finds the one button that starts something.
        // The raised step and the base are within a couple of percent of each
        // other on this near-black, so "raised" read as nothing. The primary
        // takes the hover step instead: 0x1D1B20 against the base's 0x101010,
        // thirteen levels apart, which is a step a glance can find.
        b.bg = if id == ID_START0 {
            rgb_of(theme::BG_HOVER)
        } else {
            rgb_of(theme::BG_BASE)
        };
        b.hover_bg = Some(rgb_of(theme::BG_HOVER));
        b.fg = rgb_of(theme::TEXT_PRIMARY);
        b.px = 13.0;
        b.pad_x = 16.0;
        b.pad_y = 9.0;
        b.radius = 9.0;
        b.ring = rgb_of(theme::FOCUS_RING);
        b.focus = self.focus == Some(id);
        b.hot = self.hot(id);
        b.down = self.pressed == Some(id);
        boxed(b)
    }

    fn start_action(&mut self, i: usize) {
        if i < START_ACTIONS {
            match i {
                0 => self.pick(PickIntent::View),
                1 => self.pick_folder(),
                2 => self.pick(PickIntent::Convert),
                _ => self.pick(PickIntent::Edit),
            }
            return;
        }
        let n = i - START_ACTIONS;
        if let Some(r) = self.recents.iter().filter(|r| r.path.is_file()).nth(n) {
            let p = r.path.clone();
            self.open_from_tree(&p);
        }
    }

    /// The four actions differ in what happens once a file is chosen, not in
    /// how it is chosen, so they share the one picker.
    fn pick(&mut self, intent: PickIntent) {
        self.pick_intent = intent;
        self.open_browser();
        self.browser.mode = crate::browser::Mode::Files;
    }

    fn pick_folder(&mut self) {
        self.pick_intent = PickIntent::View;
        self.open_browser();
        self.browser.mode = crate::browser::Mode::Folders;
        self.browser.reload();
    }

    fn pane(&self, doc: Option<String>, w: f32, h: f32, pane: usize) -> Box<dyn Widget> {
        match doc {
            Some(p) if p != START_TAB => self.document(&p, w, h, pane),
            _ => self.watermark(w, h),
        }
    }

    fn watermark(&self, w: f32, h: f32) -> Box<dyn Widget> {
        let card_w = (w - 48.0).min(720.0);
        let card_h = (h - 48.0).max(240.0);
        
        let mark = (w * 0.36).clamp(160.0, 260.0);
        boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: solid(theme::BG_BASE),
            padding: 24.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: true,
                children: vec![boxed(Sized {
                    w: card_w,
                    h: card_h,
                    child: boxed(Container {
                        ring: None,
                        ring_alpha: 1.0,
                        
                        color: solid(theme::BG_BASE),
                        padding: 24.0,
                        fill_h: true,
                        radius: 0.0,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: vec![
                                boxed(Gap(((card_h - 48.0 - mark) * 0.5).max(0.0))),
                                boxed(Row {
                                    spacing: 0.0,
                                    rtl: self.chrome_rtl(),
                                    fill_w: true,
                                    center: true,
                                    children: vec![boxed(
                                        Mark::new(mark, rgb_of(theme::TEXT_PRIMARY))
                                            .with_alpha(0.12),
                                    )],
                                }),
                            ],
                        }),
                    }),
                })],
            }),
        })
    }

    fn path_of<'a>(&'a self, name: &'a str) -> &'a str {
        self.files
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.path.to_str().unwrap_or(name))
            .unwrap_or(name)
    }

    fn identity_of(&self, path: &str) -> Option<fileconv::sniff::Identified> {
        let mut cache = self.identities.borrow_mut();
        cache
            .entry(path.to_string())
            .or_insert_with(|| fileconv::sniff::identify(path).ok())
            .clone()
    }

    fn kind_of_file(&self, path: &str) -> String {
        let claimed = fileconv::util::ext_of(path);
        let hint = fileconv::kind_of(&claimed);
        match self.identity_of(path) {
            Some(id) => id.kind(hint).unwrap_or(hint).to_string(),
            None => hint.to_string(),
        }
    }

    fn row_family(&self, path: &str, name: &str) -> crate::fileicon::Fam {
        let cached = self
            .identities
            .borrow()
            .get(path)
            .and_then(|i| i.as_ref().and_then(|i| i.sniff.as_ref().map(|s| s.kind.to_string())));
        match cached {
            Some(kind) => crate::fileicon::family(&kind),
            None => crate::fileicon::family_of_name(name),
        }
    }

    fn icon_ink(&self, fam: crate::fileicon::Fam, emphasis: bool) -> [u8; 3] {
        use crate::fileicon::Fam;
        let ink = match fam {
            Fam::Pdf => theme::TYPE_PDF,
            Fam::Doc => theme::TYPE_DOC,
            Fam::Text => theme::TYPE_TEXT,
            Fam::Sheet => theme::TYPE_SHEET,
            Fam::Slides => theme::TYPE_SLIDES,
            Fam::Image => theme::TYPE_IMAGE,
            Fam::Audio => theme::TYPE_AUDIO,
            Fam::Video => theme::TYPE_VIDEO,
            Fam::Model => theme::TYPE_MODEL,
            Fam::Archive => theme::TYPE_ARCHIVE,
            Fam::Folder => theme::TYPE_FOLDER,
            Fam::Generic => theme::TYPE_GENERIC,
        };
        
        let _ = emphasis;
        rgb_of(ink)
    }

    fn preview_glyph(&self, path: &str, ink: [u8; 3]) -> Box<dyn Widget> {
        let fam = self.row_family(path, path);
        let (polys, id) = match crate::fileicon::material(path) {
            Some((id, polys)) => (Some(polys), id),
            None => (None, 0),
        };
        boxed(FileIcon {
            fam,
            rgb: ink,
            size: 48.0,
            nudge: 0.0,
            polys,
            id,
        })
    }

    fn row_icon(&self, path: &str, name: &str, dir: bool, emphasis: bool) -> Box<dyn Widget> {
        let _ = path;
        let fam = self.row_family(path, name);
        
        let (id, polys) = crate::fileicon::unified(name, dir);
        let ink = if emphasis {
            rgb_of(theme::TEXT_PRIMARY)
        } else {
            rgb_of(theme::TEXT_SECONDARY)
        };
        boxed(Sized {
            w: 16.0,
            h: 20.0,
            child: boxed(FileIcon {
                fam,
                rgb: ink,
                size: 16.0,
                nudge: 7.0,
                polys: Some(polys),
                id,
            }),
        })
    }

    fn read_path(&self, path: &str) -> String {
        self.entry_for(path)
            .and_then(|f| f.report.as_ref())
            .and_then(|o| o.repaired.as_ref())
            .map(|r| r.copy.clone())
            .filter(|copy| !copy.is_empty())
            .unwrap_or_else(|| path.to_string())
    }

    fn entry_for(&self, path: &str) -> Option<&FileEntry> {
        self.files
            .iter()
            .find(|f| f.path == std::path::Path::new(path))
    }

    fn read_failed(&self, name: &str) -> Option<Fail> {
        let path = self.read_path(self.path_of(name));
        self.previews.borrow_mut().fail_for(&path)
    }

    fn fail_text(&self, f: Fail) -> &'static str {
        match f {
            Fail::Missing => self.t().not_found,
            Fail::Unreadable => self.t().unreadable,
            Fail::Locked => self.t().needs_password,
        }
    }

    /// The file a finished conversion wrote, and how big it is.
    ///
    /// The name is read from the queue, which settled it when the job was
    /// queued. It is not the name the job asked for, and it is not the input
    /// name with its extension swapped: either of those can point at a file
    /// that was never written.
    fn output_of(&self, name: &str) -> Option<(std::path::PathBuf, Option<u64>)> {
        let entry = self.files.iter().find(|f| f.name == name)?;
        entry.report.as_ref()?;
        let path = self.queue.output(entry.job?)?;
        let len = std::fs::metadata(&path).ok().map(|m| m.len());
        Some((path, len))
    }

    fn file_status(&self, name: &str, ground: bool) -> (String, [u8; 3]) {
        let busy = self
            .files
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.busy)
            .unwrap_or(false);
        if busy {
            
            let running = self.files.iter().filter(|f| f.busy).count();
            let mut line = self.t().converting.to_string();
            if running == 1
                && let Some(st) = crate::strings::stage_line(self.ui_lang, fileconv::progress::get().1) {
                    line = format!("{} · {}", line, st);
                }
            return (line, rgb_of(theme::ACCENT_PRIMARY));
        }
        if let Some(fail) = self.read_failed(name) {
            
            return (
                self.fail_text(fail).to_string(),
                rgb_of(theme::STATE_ERROR_ON_SELECTED),
            );
        }
        
        if self.files.iter().any(|f| f.name == name && f.refusal.is_some()) {
            return (self.t().failed.to_string(), rgb_of(theme::STATE_ERROR_ON_SELECTED));
        }
        let report = self
            .files
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| f.report.clone());
        if let Some(o) = report {
            return match o.repaired {
                Some(_) => (self.t().repaired.to_string(), rgb_of(theme::STATE_WARNING)),
                None => (self.t().done.to_string(), rgb_of(theme::caption(ground))),
            };
        }
        (self.t().ready.to_string(), rgb_of(theme::caption(ground)))
    }

    fn preview_of(&self, path: &str) -> Preview {
        let read = self.read_path(path);
        let kind = self.kind_of_file(&read);
        self.previews.borrow_mut().get(read, kind)
    }

    fn document(&self, tab: &str, w: f32, h: f32, pane: usize) -> Box<dyn Widget> {
        if tab == TERM_TAB {
            return self.terminal_view(w, h);
        }
        
        let path: &str = self.path_of(tab);
        // A document open for editing is drawn by its own surface, in the place
        // the document was: the text is the document, the caret is in it, and
        // the preview's card belongs to the reader, not to the editor.
        if let Some(view) = self.docx_view.as_ref()
            && view.path() == path && self.is_editing(path) {
                return boxed(Sized {
                    w,
                    h,
                    child: boxed(Hit {
                        id: crate::docx_view::ID_AREA,
                        child: boxed(view.clone()),
                    }),
                });
            }
        let card_w = (w - 48.0).min(720.0);
        
        let card_h = (h - 48.0).max(240.0);
        let inner_w = card_w - 48.0;
        
        let mut notes: Vec<(String, [u8; 3], EllipsisSide)> = Vec::new();
        
        if let Some(f) = self.entry_for(path) {
            if let Some(o) = f.report.as_ref() {
                
                // A run the external tool did carries its own clause, and the
                // card line keeps only the tail of a long sentence, so the
                // clause is split off and drawn as rows of its own: the one
                // thing that says which path ran must never be what gets cut.
                let full = o.sentence();
                let marker = format!("  [{}", fileconv::TOOL_RAN);
                let (head, tool) = match full.find(&marker) {
                    Some(i) => (full[..i].to_string(), Some(full[i + 3..full.len() - 1].to_string())),
                    None => (full.clone(), None),
                };
                notes.push((card_line(&head, &|n| crate::strings::counted(self.ui_lang, crate::strings::Noun::Block, n)), rgb_of(theme::TEXT_SECONDARY), EllipsisSide::Start));
                if let Some(t) = tool {
                    for line in note_lines(&t) {
                        notes.push((line, rgb_of(theme::STATE_WARNING), EllipsisSide::End));
                    }
                }
                
                let mut seen: Vec<std::mem::Discriminant<fileconv::formats::warn::Warning>> = Vec::new();
                for w in &o.warnings {
                    let d = std::mem::discriminant(w);
                    if seen.contains(&d) {
                        continue;
                    }
                    seen.push(d);
                    for line in note_lines(&crate::strings::warning_words(self.ui_lang, w)) {
                        notes.push((line, rgb_of(theme::STATE_WARNING), EllipsisSide::End));
                    }
                }
            } else if let Some(why) = f.refusal.as_ref() {
                
                for line in note_lines(&crate::strings::refusal_words(self.ui_lang, &why.kind)) {
                    notes.push((line, rgb_of(theme::STATE_ERROR_ON_SELECTED), EllipsisSide::End));
                }
            }
            if f.no_editor {
                notes.push((
                    self.t().not_available.to_string(),
                    rgb_of(theme::TEXT_SECONDARY),
                    EllipsisSide::End,
                ));
            }
        }
        let claimed = fileconv::util::ext_of(path);
        if let Some(id) = self.identity_of(path)
            && id.disagrees(fileconv::kind_of(&claimed), &claimed)
                && let Some(sn) = id.sniff.as_ref() {
                    notes.push((
                        fill2(self.t().content_is_not, sn.format, &claimed),
                        rgb_of(theme::STATE_WARNING),
                        EllipsisSide::End,
                    ));
                }
        if let Some(rep) = self
            .entry_for(path)
            .and_then(|f| f.report.as_ref())
            .and_then(|o| o.repaired.as_ref())
        {
            
            for line in note_lines(&self.repair_words(&rep.what)) {
                notes.push((line, rgb_of(theme::STATE_WARNING), EllipsisSide::End));
            }
        }
        
        let preview = self.preview_of(path);

        notes.extend(fail_note(&preview));
        
        if let Preview::Pages { unread, .. } = &preview
            && *unread > 0 {
                let line = unread_note(self.t(), *unread, |n| self.num(n));
                for l in note_lines(&line) {
                    notes.push((l, rgb_of(theme::STATE_WARNING), EllipsisSide::End));
                }
            }
        if let Some(line) = pages_shown_note(self.ui_lang, &preview, |n| self.num(n)) {
            for l in note_lines(&line) {
                notes.push((l, rgb_of(theme::TEXT_SECONDARY), EllipsisSide::End));
            }
        }
        
        let indicator: Option<String> = page_indicator_for(
            self.ui_lang,
            &preview,
            self.top_page(&preview, inner_w, pane),
            |n| self.num(n),
        );
        let lh = self.lh_factor.get();
        let facts_h = text_h(lh, indicator.as_deref().unwrap_or(""), 12.0)
            + notes
                .iter()
                .map(|(l, _, _)| 8.0 + text_h(lh, l, 12.0))
                .sum::<f32>();
        // A pane that failed says its sentence and the reason under it, and the
        // two have to read as one block: a heading and its detail. The pane
        // used to take every pixel the notes did not, and centre the sentence
        // in the middle of it, which put the reason a hundred and forty pixels
        // below the sentence it belongs to and left the pair looking like two
        // unrelated lines. An error pane is as tall as its own content, which is
        // the same 80 `preview_content_h` already reports for it, and the rest
        // of the card is empty below the block.
        let preview_h = if matches!(preview, Preview::Error(..)) {
            80.0
        } else {
            (card_h - 48.0 - facts_h - 24.0).max(48.0)
        };
        let _failed = matches!(preview, Preview::Error(..));
        
        // This view used to build the file's status line and then throw it away
        // (`let _ = (&status, status_rgb)`), which is why a card could show a
        // document whose text was missing and say nothing at all. The line it
        // built is gone; what a card says now comes from `card_state_notes`, the
        // same place the status bar reads.
        notes.extend(self.card_state_notes());
        let mut facts: Vec<Box<dyn Widget>> = vec![
            boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: true,
                
                children: vec![boxed(Text::ltr(
                    indicator.as_deref().unwrap_or(""),
                    12.0,
                    rgb_of(theme::TEXT_SECONDARY),
                ))],
            }),
        ];
        
        for (i, (line, rgb, side)) in notes.into_iter().enumerate() {
            facts.insert(1 + i * 2, boxed(Gap(8.0)));
            facts.insert(
                2 + i * 2,
                boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed({
                        let mut t = Text::new(&line, 12.0, rgb);
                        t.ellipsis = side;
                        t
                    })],
                }),
            );
        }
        facts.push(boxed(Gap(0.0)));
        let mut stack: Vec<Box<dyn Widget>> = vec![
            boxed(Sized {
                w: inner_w,
                h: preview_h,
                child: self.preview_area(path, &preview, inner_w, preview_h, pane),
            }),
            boxed(Gap(24.0)),
        ];
        stack.append(&mut facts);
        boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: solid(theme::BG_BASE),
            padding: 24.0,
            fill_h: true,
            radius: 0.0,
            child: boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: true,
                children: vec![boxed(Sized {
                    w: card_w,
                    h: card_h,
                    child: boxed(Container {
                        ring: None,
                        ring_alpha: 1.0,
                        
                        color: solid(theme::BG_CANVAS),
                        padding: 24.0,
                        fill_h: true,
                        radius: 12.0,
                        child: boxed(Column {
                            spacing: 0.0,
                            fill_w: true,
                            children: stack,
                        }),
                    }),
                })],
            }),
        })
    }

    fn preview_line(&self, line: &str, lh: (f32, f32)) -> Box<dyn Widget> {
        const PX: f32 = 14.0;
        const MARKER_W: f32 = 22.0;
        // one decision for the whole line: a marker belongs to the line, so it
        // is drawn on the side the line starts from and in the line's own
        // direction, rather than in the window's flow around it.
        // a line of a document stands on its own side: a right to left line
        // gets its marker on the right even in a left to right window, because
        // the marker belongs to the line and not to the window around it
        let shown = line.replace('\u{FFFD}', "?");
        let (marker, marker_right, body, line_rtl) = preview_line_plan(&shown);
        let dir = if line_rtl {
            fileconv::text::bidi::Dir::Rtl
        } else {
            fileconv::text::bidi::Dir::Ltr
        };
        // the marker stands on the side the line starts from and against the
        // first letter of the text: it is part of the line, not an element that
        // stands on its own side. A numbered item in an arabic line is the
        // ordinary case, not the odd one, and a marker left at the far end
        // draws the list broken. So it is the first cell of a row laid out in
        // the line's own direction, whatever direction the marker's own text
        // would have asked for.
        let mut cells: Vec<Box<dyn Widget>> = Vec::with_capacity(2);
        let mut marker_cell: Option<Box<dyn Widget>> = None;
        if let Some(m) = marker {
            let mut t = Text::new(&m, PX, rgb_of(theme::TEXT_SECONDARY));
            t.dir = dir;
            marker_cell = Some(boxed(Sized {
                w: MARKER_W,
                h: text_h(lh, &m, PX),
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: !marker_right,
                    fill_w: true,
                    center: false,
                    children: vec![boxed(t)],
                }),
            }));
        }
        let mut body_w = Wrap::new(&body, PX, rgb_of(theme::TEXT_PRIMARY));
        body_w.dir = dir;
        let body_cell: Box<dyn Widget> = boxed(body_w);
        if let Some(m) = marker_cell {
            cells.push(m);
        }
        cells.push(body_cell);
        boxed(Row {
            spacing: 8.0,
            rtl: line_rtl,
            fill_w: true,
            center: false,
            children: cells,
        })
    }

    fn preview_area(
        &self,
        path: &str,
        preview: &Preview,
        w: f32,
        h: f32,
        pane: usize,
    ) -> Box<dyn Widget> {
        let mut kids: Vec<Box<dyn Widget>> = Vec::new();
        match preview {
            Preview::Pages { pages, .. } => {
                let n = pages.len();
                let blocks = page_blocks(pages, w, h);
                for (i, pg) in pages.iter().enumerate() {
                    let (pw, ph) = blocks[i];
                    kids.push(boxed(Sized {
                        w,
                        h: ph,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: vec![boxed(Sized {
                                w: pw,
                                h: ph,
                                child: boxed(crate::tree::Pic {
                                    key: pic_key(path, i),
                                    w: pg.w,
                                    h: pg.h,
                                    rgba: pg.rgba.clone(),
                                }),
                            })],
                        }),
                    }));
                    if i + 1 < n {
                        kids.push(boxed(Gap(PAGE_GAP)));
                    }
                }
            }
            Preview::Text(lines) => {
                let lh = self.lh_factor.get();
                for line in lines {
                    kids.push(self.preview_line(line, lh));
                    kids.push(boxed(Gap(12.0)));
                }
            }
            Preview::Error(fail, _why) => {
                
                kids.push(boxed(Gap(((h - 48.0 - 16.0 - 16.0) * 0.5).max(0.0))));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![self.preview_glyph(path, rgb_of(theme::STATE_ERROR))],
                }));
                kids.push(boxed(Gap(16.0)));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    
                    children: vec![boxed(Text::new(
                        self.fail_text(*fail),
                        12.0,
                        rgb_of(theme::STATE_ERROR_ON_SELECTED),
                    ))],
                }));
            }
            Preview::Loading => {
                
                kids.push(boxed(Gap(((h - 48.0 - 16.0 - 16.0) * 0.5).max(0.0))));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![self.preview_glyph(path, rgb_of(theme::TEXT_DISABLED))],
                }));
                kids.push(boxed(Gap(16.0)));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Text::new(
                        self.t().preview_loading,
                        
                        12.0,
                        rgb_of(theme::TEXT_SECONDARY),
                    ))],
                }));
            }
            Preview::Cad { drawing, note, .. } => {
                // A sheet of paper: a drawing is drawn on white, and the palette
                // resolves index 7 against that.
                let pane_h = (h - 24.0).max(160.0);
                kids.push(boxed(Sized {
                    w,
                    h: pane_h,
                    child: boxed(crate::cad::CadPane::new_noting(
                        drawing.clone(),
                        w as f64,
                        pane_h as f64,
                        [1.0, 1.0, 1.0, 1.0],
                        fileconv::draw::aci::Background::Light,
                        note.clone(),
                    )),
                }));
            }
            Preview::Empty | Preview::Unrenderable(_) => {
                // The kind's name when there is one: "no preview for audio" is a
                // fact about the file, where an empty card is a shrug.
                let label = match preview {
                    Preview::Unrenderable(k) => format!("{}: {k}", self.t().no_preview),
                    _ => self.t().no_preview.to_string(),
                };
                kids.push(boxed(Gap(((h - 48.0 - 16.0 - 16.0) * 0.5).max(0.0))));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![self.preview_glyph(path, rgb_of(theme::TEXT_DISABLED))],
                }));
                kids.push(boxed(Gap(16.0)));
                kids.push(boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Text::new(
                        &label,
                        12.0,
                        rgb_of(theme::TEXT_SECONDARY),
                    ))],
                }));
            }
        }
        let content_h = self.preview_content_h(preview, w);
        
        self.preview_content.set(content_h);
        self.preview_viewport.set(h);
        
        let area: Box<dyn Widget> = boxed(crate::tree::ScrollColumn {
            id: if pane == 0 { ID_PREVIEW } else { ID_PREVIEW_B },
            spacing: 0.0,
            offset: self.pane_scroll(pane),
            viewport_h: h,
            width: w,
            content_h,
            fade_rgb: None,
            
            bar_w: 8.0,
            bar_inset: 2.0,
            bar_rgb: [
                theme::BG_HOVER_RAISED[0],
                theme::BG_HOVER_RAISED[1],
                theme::BG_HOVER_RAISED[2],
            ],
            bar_alpha: 1.0,
            bar_rtl: self.chrome_rtl(),
            
            lane: if content_h > h + 0.5 { 12.0 } else { 0.0 },
            measured: Some(self.preview_content.clone()),
            children: kids,
        });
        
        let _ = pane;
        area
    }

    fn top_page(&self, preview: &Preview, w: f32, pane: usize) -> usize {
        let Preview::Pages { pages, .. } = preview else {
            return 1;
        };
        let mut y = 0.0;
        for (i, pg) in pages.iter().enumerate() {
            let k = (w / pg.w as f32).min(1.0);
            let ph = pg.h as f32 * k;
            if self.pane_scroll(pane) < y + ph + 16.0 || i + 1 == pages.len() {
                return i + 1;
            }
            y += ph + 16.0;
        }
        1
    }

    fn preview_content_h(&self, preview: &Preview, w: f32) -> f32 {
        match preview {
            Preview::Pages { pages, .. } => {
                let mut y = 0.0;
                for (i, pg) in pages.iter().enumerate() {
                    let k = (w / pg.w as f32).min(1.0);
                    y += pg.h as f32 * k;
                    if i + 1 < pages.len() {
                        y += 16.0;
                    }
                }
                y
            }
            Preview::Text(lines) => lines.len() as f32 * (20.0 + 12.0),
            // Four by three, the shape a plan is usually drawn on.
            Preview::Cad { .. } => w * 0.75,
            Preview::Empty | Preview::Unrenderable(_) | Preview::Error(..) | Preview::Loading => 80.0,
        }
    }

    fn engine_dropdown(&self) -> Dropdown {
        let reason = match self.lang.qari_state() {
            Ok(()) => None,
            Err(fileconv::qari::Unavailable::NoModels(_)) => Some(self.t().picker_qari_no_models),
            Err(fileconv::qari::Unavailable::NoAvx2) => Some(self.t().picker_qari_no_avx2),
            Err(fileconv::qari::Unavailable::NotX86) => Some(self.t().picker_qari_not_x86),
        };
        let mut qari = OptionRow::new(ID_ENGINE_QARI, "Qari");
        if let Some(r) = reason {
            qari = qari.disabled(r);
        }
        let sel = 0;
        let mut d = Dropdown::new(
            ID_DD_ENGINE,
            vec![qari],
            sel,
        );
        d.open = self.dd_open == Some(0);
        d.scroll = self.dd_scroll;
        d.highlight = self.dd_highlight.min(d.rows.len().saturating_sub(1));
        d.rtl = self.chrome_rtl();
        d.hot = self.hot(ID_DD_ENGINE);
        d
    }

    fn lang_dropdown(&self) -> Dropdown {
        let mut rows = vec![OptionRow::new(ID_LANG_AUTO, self.t().picker_auto)];
        let mut sel = 0;
        for (i, r) in self.lang.rows.iter().enumerate() {
            let mut row = OptionRow::new(ID_LANG_ROW0 + i as u64, &r.name);
            if r.rtl {
                row = row.rtl();
            }
            if !r.available {
                row = row.disabled(self.t().picker_model_missing);
            }
            if self.lang.chosen.as_deref() == Some(r.code.as_str()) {
                sel = i + 1;
            }
            rows.push(row);
        }
        let mut d = Dropdown::new(ID_DD_LANG, rows, sel);
        d.open = self.dd_open == Some(1);
        d.scroll = self.dd_scroll;
        d.highlight = self.dd_highlight.min(d.rows.len().saturating_sub(1));
        d.rtl = self.chrome_rtl();
        d.hot = self.hot(ID_DD_LANG);
        d.enabled = self.lang.languages_enabled();
        
        d.reason = if d.enabled {
            None
        } else {
            Some(self.t().picker_qari_arabic_only.to_string())
        };
        d
    }

    fn ui_lang_dropdown(&self) -> Dropdown {
        let mut rows = Vec::new();
        let mut sel = 0;
        for (i, r) in crate::strings::SETTINGS.iter().enumerate() {
            let covered = self.ui_lang_cover.get(i).copied().unwrap_or(false);
            
            let name = if covered { r.native } else { r.label };
            let mut row = OptionRow::new(ID_UI_LANG_ROW0 + i as u64, name);
            if r.rtl {
                row = row.rtl();
            }
            match r.state(covered) {
                Ok(lang) => {
                    if lang == self.ui_lang {
                        sel = i;
                    }
                }
                Err(crate::strings::NotYet::NoGlyphs) => {
                    row = row.disabled(self.t().ui_lang_no_glyphs);
                }
                Err(crate::strings::NotYet::NoStrings) => {
                    row = row.disabled(self.t().ui_lang_no_strings);
                }
            }
            rows.push(row);
        }
        let mut d = Dropdown::new(ID_DD_UI_LANG, rows, sel);
        d.open = self.dd_open == Some(2);
        d.scroll = self.dd_scroll;
        d.highlight = self.dd_highlight.min(d.rows.len().saturating_sub(1));
        d.rtl = self.chrome_rtl();
        d.hot = self.hot(ID_DD_UI_LANG);
        d
    }

    fn settings_row_fill(hovered: bool) -> [u8; 3] {
        if hovered {
            rgb_of(theme::BG_HOVER)
        } else {
            rgb_of(theme::BG_RAISED)
        }
    }

    fn setting_line(&self, label: &str, control: Box<dyn Widget>) -> Box<dyn Widget> {
        boxed(Row {
            spacing: 12.0,
            rtl: self.chrome_rtl(),
            fill_w: true,
            center: false,
            children: vec![boxed(Text::new(label, 14.0, rgb_of(theme::TEXT_SECONDARY))), control],
        })
    }

    fn ctx_hit(&self, id: u64) -> Option<Option<usize>> {
        if (ID_TREE_ROW0..ID_TREE_ROW0 + TREE_ROW_CAP).contains(&id) {
            let i = (id - ID_TREE_ROW0) as usize;
            let row = self.folder.as_ref().and_then(|t| t.rows.get(i));
            return match row {
                Some(r) if r.dir => Some(None),
                Some(r) => self.files.iter().position(|f| f.name == r.name).map(Some),
                None => None,
            };
        }
        if (ID_FILE_ROW0..ID_FILE_ROW0 + FILE_ROW_CAP).contains(&id) {
            let i = (id - ID_FILE_ROW0) as usize;
            return if i < self.files.len() { Some(Some(i)) } else { None };
        }
        None
    }

    fn open_ctx_at(&mut self, x: f32, y: f32, target: CtxTarget, file: Option<usize>) {
        if let Some(i) = file {
            self.selected = vec![i];
        }
        
        self.menu_open = false;
        self.menu_idx = None;
        self.float_open = None;
        self.ctx = Some(CtxMenu {
            target,
            idx: 0,
            at: (x, y),
        });
    }

    fn items_for(&self, target: CtxTarget) -> Vec<CtxItem> {
        let editing = target == CtxTarget::File && self.editing_now();
        CTX_LISTS
            .iter()
            .find(|(t, mode, _)| *t == target && *mode == editing)
            .map(|(_, _, list)| list.to_vec())
            .unwrap_or_default()
    }

    fn ctx_items(&self) -> Vec<CtxItem> {
        match self.ctx.as_ref() {
            Some(menu) => self.items_for(menu.target),
            None => Vec::new(),
        }
    }

    fn ctx_key(&mut self, event: &Event) -> bool {
        let n = self.ctx_items().len();
        if n == 0 {
            return false;
        }
        match event {
            Event::Key {
                key: Key::Down,
                pressed: true,
            } => {
                if let Some(menu) = self.ctx.as_mut() {
                    menu.idx = (menu.idx + 1) % n;
                }
                true
            }
            Event::Key {
                key: Key::Up,
                pressed: true,
            } => {
                if let Some(menu) = self.ctx.as_mut() {
                    menu.idx = (menu.idx + n - 1) % n;
                }
                true
            }
            Event::Key {
                key: Key::Enter,
                pressed: true,
            } => {
                let idx = self.ctx.as_ref().map(|m| m.idx).unwrap_or(0);
                let item = self.ctx_items().get(idx).copied();
                match item {
                    Some(item) => self.ctx_action(item),
                    None => self.close_ctx(),
                }
                true
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => {
                self.close_ctx();
                true
            }
            _ => false,
        }
    }

    fn close_ctx(&mut self) {
        self.ctx = None;
    }

    fn ctx_action(&mut self, item: CtxItem) {
        match item {
            CtxItem::Convert => {
                self.close_ctx();
                self.float_open = Some(0);
                self.float_scroll = 0.0;
            }
            CtxItem::Edit => {
                self.close_ctx();
                let path = self
                    .subject_file()
                    .and_then(|i| self.files.get(i))
                    .map(|f| f.path.clone());
                if let Some(path) = path {
                    self.begin_edit(&path);
                }
            }
            CtxItem::Info => {
                self.close_ctx();
                self.float_open = Some(2);
            }
            CtxItem::View => {
                self.close_ctx();
                self.leave_edit();
            }
            
            CtxItem::Save => {
                self.close_ctx();
                if let Some(view) = self.docx_view.clone() {
                    self.save_docx(&view);
                }
            }
            
            CtxItem::NewFile => {
                self.close_ctx();
                self.open_new_file();
            }
        }
    }

    fn ctx_label(&self, item: CtxItem) -> String {
        let t = self.t();
        match item {
            CtxItem::Convert => t.convert_word.to_string(),
            CtxItem::Edit => t.edit_word.to_string(),
            CtxItem::Info => t.details_word.to_string(),
            CtxItem::View => t.view_word.to_string(),
            CtxItem::Save => t.save_word.to_string(),
            CtxItem::NewFile => t.new_file_word.to_string(),
        }
    }

    fn editing_now(&self) -> bool {
        self.subject_file()
            .is_some_and(|i| self.files.get(i).is_some_and(|f| f.editing))
    }

    fn float_viewport(&self, fh: f32, pad: f32) -> f32 {
        let avail = (fh - (pad + FLOAT_TITLE_H) - pad).max(FLOAT_ROW_H);
        let gap = FLOAT_ROW_STEP - FLOAT_ROW_H;
        let n = ((avail + gap) / FLOAT_ROW_STEP).floor().max(1.0);
        n * FLOAT_ROW_STEP - gap
    }

    fn float_window(&self, w: f32, h: f32) -> Box<dyn Widget> {
        let title = match self.float_open {
            Some(0) => self.t().convert_word.to_string(),
            _ => self.t().info_word.to_string(),
        };
        // The box includes the panel's shadow, so the content is what is left,
        // and the body gets what the inset and the title row do not take.
        let cw = FLOAT_W.min(w - crate::tree::SHADOW_MARGIN_X).max(200.0);
        let ch = FLOAT_H.min(h - crate::tree::SHADOW_MARGIN_Y).max(160.0);
        let rows = self.float_rows(cw);
        let title_row = boxed(Row {
            spacing: 8.0,
            rtl: self.chrome_rtl(),
            fill_w: true,
            center: false,
            children: vec![
                boxed(Sized {
                    w: (cw - 64.0).max(40.0),
                    // The title row keeps a gap under it, the way the picker's
                    // header does, so the first row is not crowded by it.
                    h: FLOAT_TITLE_H + FLOAT_TITLE_GAP,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![boxed(Text::new(
                            &title,
                            16.0,
                            rgb_of(theme::TEXT_PRIMARY),
                        ))],
                    }),
                }),
                boxed(Hit {
                    id: ID_FLOAT_CLOSE,
                    child: boxed(Text::ltr(
                        "\u{d7}",
                        16.0,
                        rgb_of(theme::TEXT_SECONDARY),
                    )),
                }),
            ],
        });
        let body = boxed(ScrollColumn {
            id: ID_FLOAT_ROW0,
            spacing: FLOAT_ROW_STEP - FLOAT_ROW_H,
            offset: self.float_scroll,
            viewport_h: self.float_viewport(ch - FLOAT_TITLE_GAP, FLOAT_PANEL_PAD),
            width: (cw - 2.0 * FLOAT_PANEL_PAD).max(80.0),
            content_h: rows.len() as f32 * FLOAT_ROW_STEP,
            fade_rgb: Some(rgb_of(theme::BG_RAISED)),
            bar_w: 4.0,
            bar_inset: 0.0,
            bar_rgb: [62, 67, 80],
            bar_alpha: 0.4,
            bar_rtl: self.chrome_rtl(),
            lane: 0.0,
            measured: None,
            children: rows,
        });
        Self::float_panel(
            ID_FLOAT,
            cw + crate::tree::SHADOW_MARGIN_X,
            ch + crate::tree::SHADOW_MARGIN_Y,
            Some(title_row),
            None,
            body,
            None,
        )
    }

    fn no_target_reason(&self) -> Option<String> {
        if !self.targets().is_empty() {
            return None;
        }
        let i = self.subject_file()?;
        let path = self.files.get(i)?.path.to_string_lossy().to_string();
        let ext = fileconv::util::ext_of(&path);
        let kind = self.kind_of_file(&path);
        let why = if kind == "image" || fileconv::kind_of(&ext) == "image" {
            fileconv::RefusalKind::Unreadable { kind: "image".to_string() }
        } else {
            fileconv::RefusalKind::Unidentified { name_ext: ext.clone() }
        };
        Some(crate::strings::refusal_words(self.ui_lang, &why))
    }

    fn no_target_rows(&self, w: f32) -> Vec<Box<dyn Widget>> {
        let Some(reason) = self.no_target_reason() else {
            return Vec::new();
        };
        let inner = (w - 2.0 * FLOAT_PAD).max(80.0);
        let budget = (inner / 6.6).floor().max(16.0) as usize;
        wrap_words(&reason, budget)
            .into_iter()
            .map(|line| {
                boxed(Sized {
                    w: inner,
                    h: FLOAT_ROW_H,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: false,
                        children: vec![boxed(Text::new(
                            &line,
                            13.0,
                            rgb_of(theme::TEXT_SECONDARY),
                        ))],
                    }),
                })
            })
            .collect()
    }

    fn float_rows(&self, w: f32) -> Vec<Box<dyn Widget>> {
        let targets = self.float_targets();
        if targets.is_empty() {
            return self.no_target_rows(w);
        }
        let quick = self.default_target();
        targets
            .iter()
            .take(FLOAT_ROW_CAP as usize)
            .enumerate()
            .map(|(i, t)| {
                let is_quick = Some(*t) == quick;
                let rgb = if is_quick {
                    rgb_of(theme::ACCENT_PRIMARY)
                } else {
                    rgb_of(theme::TEXT_PRIMARY)
                };
                let label = self.row_label(t);
                let loss = if is_quick { self.loss_line(t) } else { None };
                let inside: Box<dyn Widget> = match loss {
                    Some(line) => boxed(Column {
                        spacing: 0.0,
                        fill_w: true,
                        children: vec![
                            boxed(Row {
                                spacing: 0.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: false,
                                children: vec![boxed(Text::ltr(&label, 13.0, rgb))],
                            }),
                            boxed(Row {
                                spacing: 0.0,
                                rtl: self.chrome_rtl(),
                                fill_w: true,
                                center: false,
                                children: vec![boxed(Text::new(
                                    &line,
                                    crate::tree::TEXT_MIN_PX,
                                    rgb_of(theme::TEXT_SECONDARY),
                                ))],
                            }),
                        ],
                    }),
                    None => boxed(Text::ltr(&label, 13.0, rgb)),
                };
                boxed(Sized {
                    w: (w - 2.0 * FLOAT_PAD).max(80.0),
                    h: FLOAT_ROW_H,
                    child: boxed(Hit {
                        id: ID_FLOAT_ROW0 + 1 + i as u64,
                        child: boxed(Row {
                            spacing: 8.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: vec![inside],
                        }),
                    }),
                })
            })
            .collect()
    }

    fn list_panel(
        &self,
        w: f32,
        h: f32,
        labels: &[String],
        id0: u64,
        sel: Option<usize>,
    ) -> Box<dyn Widget> {
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            let id = id0 + i as u64;
            let mut b = Button::new(id, label);
            b.full_w = true;
            b.bg = rgb_of(theme::BG_RAISED);
            b.fg = rgb_of(theme::TEXT_PRIMARY);
            b.px = 13.0;
            b.pad_y = 8.0;
            b.ring = rgb_of(theme::FOCUS_RING);
            
            b.focus = sel == Some(i);
            
            b.lead = true;
            b.dir = if self.ui_lang.rtl() {
                fileconv::text::bidi::Dir::Rtl
            } else {
                fileconv::text::bidi::Dir::Ltr
            };
            b.hot = self.hot(id);
            b.down = self.pressed == Some(id);
            
            rows.push(boxed(Sized {
                w: (w - 2.0 * MENU_PAD).max(80.0),
                h: MENU_ROW_H,
                child: boxed(b),
            }));
        }
        boxed(Sized {
            w,
            h,
            child: boxed(Container {
                ring: Some(rgb_of(theme::BORDER_SUBTLE)),
                ring_alpha: 1.0,
                color: solid(theme::BG_OVERLAY),
                padding: MENU_PAD,
                fill_h: false,
                radius: 10.0,
                child: boxed(Column {
                    
                    spacing: 0.0,
                    fill_w: true,
                    children: rows,
                }),
            }),
        })
    }

    fn draw_menu(
        &self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        scale: f32,
        size: (f32, f32),
        cmds: &mut Vec<Cmd>,
        hits: &mut Vec<(u64, (f32, f32, f32, f32))>,
        uploads: &mut u32,
    ) {
        let (ax, ay, _aw, ah) = self.menu_anchor;
        let labels: Vec<String> = self.t().menu.iter().map(|s| s.to_string()).collect();
        self.draw_list(
            engine,
            sink,
            scale,
            size,
            cmds,
            hits,
            uploads,
            (ax, ay + ah + 6.0),
            &labels,
            ID_MENU_ITEM0,
            self.menu_idx,
        );
    }

    fn draw_ctx_list(
        &self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        scale: f32,
        size: (f32, f32),
        cmds: &mut Vec<Cmd>,
        hits: &mut Vec<(u64, (f32, f32, f32, f32))>,
        uploads: &mut u32,
    ) {
        let Some(menu) = self.ctx.as_ref() else {
            return;
        };
        let labels: Vec<String> = self.ctx_items().iter().map(|i| self.ctx_label(*i)).collect();
        self.draw_list(
            engine,
            sink,
            scale,
            size,
            cmds,
            hits,
            uploads,
            menu.at,
            &labels,
            ID_CTX_ITEM0,
            Some(menu.idx),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_list(
        &self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        scale: f32,
        size: (f32, f32),
        cmds: &mut Vec<Cmd>,
        hits: &mut Vec<(u64, (f32, f32, f32, f32))>,
        uploads: &mut u32,
        at: (f32, f32),
        labels: &[String],
        id0: u64,
        sel: Option<usize>,
    ) {
        let mw = MENU_W.min(size.0 - 16.0).max(120.0);
        let mh = MENU_ROW_H * labels.len() as f32 + 2.0 * MENU_PAD;
        let mx = at.0.min((size.0 - mw - 8.0).max(8.0)).max(8.0);
        let my = at.1.min((size.1 - mh - 8.0).max(8.0)).max(8.0);
        let panel = self.list_panel(mw, mh, labels, id0, sel);
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut pcmds = Vec::new();
        crate::tree::render(
            panel.as_ref(),
            &mut ctx,
            Constraints {
                max_w: mw,
                max_h: mh,
            },
            &mut pcmds,
        );
        *uploads += ctx.uploads;
        for c in pcmds {
            cmds.push(c.shifted(mx, my));
        }
        for (id, (x, y, w, h)) in ctx.hits {
            hits.push((id, (x + mx, y + my, w, h)));
        }
    }

    fn glyph_screen(&self, size: (f32, f32)) -> Box<dyn Widget> {
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        for px in [9.0f32, 12.0, 16.0, 24.0] {
            rows.push(boxed(Row {
                spacing: 12.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    
                    boxed(Text::new("التعرف: بدون", px, rgb_of(theme::TEXT_PRIMARY)).without_floor()),
                    boxed(Text::new(&format!("{px}px"), 11.0, rgb_of(theme::TEXT_SECONDARY))),
                ],
            }));
        }
        rows.push(boxed(Gap(16.0)));
        
        for (t, px) in [("التعرّف: بدون", 28.0f32), ("التعرف: بدون", 28.0)] {
            rows.push(boxed(Row {
                spacing: 12.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![
                    boxed(Text::new(t, px, rgb_of(theme::TEXT_PRIMARY))),
                    boxed(Text::new(&format!("{px}px"), 11.0, rgb_of(theme::TEXT_SECONDARY))),
                ],
            }));
        }
        rows.push(boxed(Gap(16.0)));
        for (label, t) in [
            ("LTR", Text::ltr("تقرير-السنة.docx", 16.0, rgb_of(theme::TEXT_PRIMARY))),
            ("AUTO", Text::new("تقرير-السنة.docx", 16.0, rgb_of(theme::TEXT_PRIMARY))),
            ("LTR2", Text::ltr("scan-محرر-الأخبار.png", 16.0, rgb_of(theme::TEXT_PRIMARY))),
            ("DIGITS", Text::new("الملفات (٧) ٠١٢٣٤٥٦٧٨٩ ٪", 16.0, rgb_of(theme::TEXT_PRIMARY))),
        ] {
            rows.push(boxed(Row {
                spacing: 12.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![boxed(t), boxed(Text::new(label, 11.0, rgb_of(theme::TEXT_SECONDARY)))],
            }));
        }
        boxed(Sized {
            w: size.0,
            h: size.1,
            child: boxed(Container {
            ring: None,
            ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 24.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column {
                    spacing: 10.0,
                    fill_w: true,
                    children: rows,
                }),
            }),
        })
    }

    fn pair_screen(&self, size: (f32, f32)) -> Box<dyn Widget> {
        use crate::fileicon::{converted, Fam};
        let cell = |w: Box<dyn Widget>, label: &str| -> Box<dyn Widget> {
            boxed(Column {
                spacing: 4.0,
                fill_w: false,
                children: vec![w, boxed(Text::ltr(label, 11.0, rgb_of(theme::TEXT_SECONDARY)))],
            })
        };
        let (wid, wpoly) = converted("word").unwrap();
        let (pid, ppoly) = converted("pdf").unwrap();
        boxed(Sized {
            w: size.0,
            h: size.1,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 20.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Row {
                    spacing: 28.0,
                    rtl: false,
                    fill_w: true,
                    center: false,
                    children: vec![
                        cell(boxed(FileIcon { fam: Fam::Doc, rgb: rgb_of(theme::INK_BLUE), size: 16.0, nudge: 0.0, polys: None, id: 0 }), "hand doc"),
                        cell(boxed(FileIcon { fam: Fam::Doc, rgb: rgb_of(theme::INK_BLUE), size: 16.0, nudge: 0.0, polys: Some(wpoly), id: wid }), "conv word"),
                        cell(self.row_icon("x.docx", "x.docx", false, false), "row_icon"),
                        cell(boxed(FileIcon { fam: Fam::Pdf, rgb: rgb_of(theme::INK_RED), size: 16.0, nudge: 0.0, polys: None, id: 0 }), "hand pdf"),
                        cell(boxed(FileIcon { fam: Fam::Pdf, rgb: rgb_of(theme::INK_RED), size: 16.0, nudge: 0.0, polys: Some(ppoly), id: pid }), "conv pdf"),
                    ],
                }),
            }),
        })
    }

    fn fams_screen(&self, size: (f32, f32)) -> Box<dyn Widget> {
        use crate::fileicon::Fam;
        let all: [(Fam, &str); 12] = [
            (Fam::Pdf, "pdf"),
            (Fam::Doc, "word"),
            (Fam::Text, "text"),
            (Fam::Sheet, "sheet"),
            (Fam::Slides, "slides"),
            (Fam::Image, "image"),
            (Fam::Audio, "audio"),
            (Fam::Video, "video"),
            (Fam::Model, "3d"),
            (Fam::Archive, "archive"),
            (Fam::Folder, "folder"),
            (Fam::Generic, "generic"),
        ];
        let ink = rgb_of(theme::TEXT_PRIMARY);
        let label = rgb_of(theme::TEXT_SECONDARY);
        let band = |px: f32, caption: &'static str, mono: bool| -> Box<dyn Widget> {
            let mut cells: Vec<Box<dyn Widget>> = Vec::new();
            for (fam, name) in all.iter() {
                cells.push(boxed(Column {
                    spacing: 6.0,
                    fill_w: false,
                    children: vec![
                        boxed(FileIcon {
                            fam: *fam,
                            rgb: if mono { ink } else { self.icon_ink(*fam, false) },
                            size: px,
                            nudge: 0.0,
                            polys: None,
                            id: 0,
                        }),
                        boxed(Text::ltr(name, 11.0, label)),
                    ],
                }));
            }
            boxed(Column {
                spacing: 8.0,
                fill_w: true,
                children: vec![
                    boxed(Text::ltr(caption, 11.0, label)),
                    boxed(Row {
                        spacing: 22.0,
                        rtl: false,
                        fill_w: true,
                        center: false,
                        children: cells,
                    }),
                ],
            })
        };
        let marks: Vec<Box<dyn Widget>> = [16.0f32, 24.0, 32.0, 48.0]
            .iter()
            .map(|s| {
                boxed(Column {
                    spacing: 6.0,
                    fill_w: false,
                    children: vec![
                        boxed(Mark::new(*s, rgb_of(theme::TEXT_PRIMARY))),
                        boxed(Text::ltr(&format!("{s:.0}"), 11.0, label)),
                    ],
                })
            })
            .collect();
        boxed(Sized {
            w: size.0,
            h: size.1,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 20.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column {
                    spacing: 18.0,
                    fill_w: true,
                    children: vec![
                        boxed(Text::ltr("format families", 13.0, ink)),
                        band(16.0, "16 px, the row size, in the family hue", false),
                        band(16.0, "16 px, monochrome", true),
                        band(48.0, "48 px, the no-preview glyph, monochrome", true),
                        boxed(Column {
                            spacing: 8.0,
                            fill_w: true,
                            children: vec![
                                boxed(Text::ltr("app mark", 11.0, label)),
                                boxed(Row {
                                    spacing: 22.0,
                                    rtl: false,
                                    fill_w: true,
                                    center: false,
                                    children: marks,
                                }),
                            ],
                        }),
                    ],
                }),
            }),
        })
    }

    /// Every icon the window draws, at the three sizes it asks for, in one
    /// sheet. The point is to look at them as a set: one grid, one stroke, and
    /// whether each size still reads.
    fn ui_icon_sheet_screen(&self, size: (f32, f32)) -> Box<dyn Widget> {
        // The sizes the window actually asks for: 16 in the file rows, 18 on
        // the rail, 48 for the no-preview glyph. The ladder's 12 is a text
        // step and no icon is drawn at it, so the sheet does not show one.
        let sizes = [16.0f32, 18.0, 48.0];
        let names = ["bars", "search", "tabs", "ring"];
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        for (which, name) in names.iter().enumerate() {
            let mut cells: Vec<Box<dyn Widget>> = Vec::new();
            for s in sizes {
                cells.push(boxed(Column {
                    spacing: 6.0,
                    fill_w: false,
                    children: vec![
                        boxed(crate::tree::PathIcon {
                            which: which as u8,
                            size: s,
                            rgb: rgb_of(theme::TEXT_PRIMARY),
                        }),
                        boxed(Text::ltr(&format!("{} {}", name, s as u32), 12.0, rgb_of(theme::TEXT_SECONDARY))),
                    ],
                }));
            }
            rows.push(boxed(Row { spacing: 28.0, rtl: false, fill_w: true, center: false, children: cells }));
        }
        let mut mark_cells: Vec<Box<dyn Widget>> = Vec::new();
        for s in sizes {
            mark_cells.push(boxed(Column {
                spacing: 6.0,
                fill_w: false,
                children: vec![
                    boxed(Mark::new(s, rgb_of(crate::uiicon::mark_fill(theme::BG_BASE)))),
                    boxed(Text::ltr(&format!("mark {}", s as u32), 12.0, rgb_of(theme::TEXT_SECONDARY))),
                ],
            }));
        }
        rows.push(boxed(Row { spacing: 28.0, rtl: false, fill_w: true, center: false, children: mark_cells }));
        boxed(Sized {
            w: size.0,
            h: size.1,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 24.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column { spacing: 18.0, fill_w: true, children: rows }),
            }),
        })
    }

    fn icon_sheet_screen(&self, size: (f32, f32)) -> Box<dyn Widget> {
        use crate::fileicon::{converted, family_of_name};
        
        let names: Vec<&str> = crate::fileicon_data::ICONS.iter().map(|(n, _)| *n).collect();
        let mut rows: Vec<Box<dyn Widget>> = Vec::new();
        for chunk in names.chunks(7) {
            let mut cells: Vec<Box<dyn Widget>> = Vec::new();
            for n in chunk {
                let (id, polys) = match converted(n) {
                    Some(v) => v,
                    None => (0, &[] as &'static [&'static [(f32, f32)]]),
                };
                
                let fam = family_of_name(&format!("x.{n}"));
                let ink = crate::fileicon::hue_of(n);
                cells.push(boxed(Column {
                    spacing: 4.0,
                    fill_w: false,
                    children: vec![
                        boxed(FileIcon {
                            fam,
                            rgb: rgb_of(ink),
                            size: 40.0,
                            nudge: 0.0,
                            polys: Some(polys),
                            id,
                        }),
                        boxed(Text::ltr(n, 11.0, rgb_of(theme::TEXT_SECONDARY))),
                    ],
                }));
            }
            rows.push(boxed(Row {
                spacing: 24.0,
                rtl: false,
                fill_w: true,
                center: false,
                children: cells,
            }));
        }
        boxed(Sized {
            w: size.0,
            h: size.1,
            child: boxed(Container {
                ring: None,
                ring_alpha: 1.0,
                color: solid(theme::BG_BASE),
                padding: 20.0,
                fill_h: true,
                radius: 0.0,
                child: boxed(Column {
                    spacing: 10.0,
                    fill_w: true,
                    children: rows,
                }),
            }),
        })
    }

    fn build(&self, now_secs: u32, size: (f32, f32)) -> Box<dyn Widget> {
        if self.glyphs {
            return self.glyph_screen(size);
        }
        if self.pair {
            return self.pair_screen(size);
        }
        if self.fams {
            return self.fams_screen(size);
        }
        if self.icon_sheet {
            return self.icon_sheet_screen(size);
        }
        if self.ui_icon_sheet {
            return self.ui_icon_sheet_screen(size);
        }
        
        // The panel is a strip when there is nothing to list and when the
        // chevron has put it away: a fixed width, the chevron and the count,
        // nothing else. A list with no rows does not get a third of the window.
        let collapsed = self.sidebar_hidden && self.view != VIEW_SETTINGS;
        let sidebar_w = if collapsed && !self.focus_mode {
            ACTIVITY_W
        } else {
            self.sidebar_width(size.0)
        };
        self.sb_w_now.set(sidebar_w);
        
        let body_h = size.1.max(0.0);

        let panel_in_layout = !self.compact && !self.focus_mode;
        // The strip is part of the layout in every state the panel can be in:
        // it is what the panel becomes when it is put away.
        let sidebar_shown = panel_in_layout;
        
        // The panel's slot: the width it takes beside the rail. In compact
        // mode the panel floats over the layout instead of sitting in it, and
        // the slot is reserved all the same, so the rail and the content keep
        // their places whether the panel is showing or not.
        let slot_w = if !self.focus_mode && (sidebar_shown || self.compact) {
            sidebar_w
        } else {
            0.0
        };
        let panel_w = if self.focus_mode { 0.0 } else { slot_w };
        let revealed = self.panel_revealed(size);

        // The content keeps a floor so it does not vanish, but the floor never
        // pushes it past the window: a panel wider than its window is a missing
        // clamp, and at 256 wide it put the content's right edge at 328.
        let room = (size.0 - panel_w).max(0.0);
        let content_w = room.max(200.0f32.min(room));

        if std::env::var("SIGHA_TRACE_LAYOUT").is_ok() {
            eprintln!(
                "wui: layout flow={} compact={} panel_in_layout={} sidebar_w={:.0} content_w={:.0} size={:?}",
                self.chrome_rtl(), self.compact, panel_in_layout, sidebar_w, content_w, size
            );
        }

        let split_on =
            self.split && self.view == VIEW_TREE && self.doc_count() >= 2 && content_w >= 648.0;
        let pane_min = 320.0;
        let pane_a_w = ((content_w - 8.0) * self.split_ratio)
            .clamp(pane_min, (content_w - 8.0 - pane_min).max(pane_min));
        let pane_b_w = (content_w - 8.0 - pane_a_w).max(pane_min);
        
        let content_x = if self.panel_left() { panel_w } else { 0.0 };
        self.content_rect
            .set((content_x, 0.0, content_w, body_h));
        let divider_x = if self.chrome_rtl() {
            content_x + pane_b_w
        } else {
            content_x + pane_a_w
        };
        if std::env::var("SIGHA_TRACE_LAYOUT").is_ok() {
            eprintln!(
                "wui: layout flow={} compact={} split={} content_w={:.0} pane_a={:.0} pane_b={:.0}",
                self.chrome_rtl(), self.compact, split_on, content_w, pane_a_w, pane_b_w
            );
        }

        // The bar's strip is the whole top chrome when it is down: the file
        // toolbar under it goes down with it, because a toolbar left behind
        // under a collapsed bar is the bar still taking the top of the window.
        let bar_h = if self.focus_mode || (self.compact && !self.bar_up) {
            0.0
        } else {
            TOOLBAR_H
        };
        let status_h = if self.focus_mode { 0.0 } else { STATUS_LINE_H };
        let view_h = (body_h - bar_h - status_h).max(160.0);
        let content_inner: Box<dyn Widget> = if self.view == VIEW_SETTINGS {
            self.settings_page(content_w, view_h)
        } else if let Some(path) = self.shown_document() {
            boxed(Hit {
                id: ID_DOC_VIEW,
                child: self.document(&path, content_w, view_h, 0),
            })
        } else if self.active.as_deref() == Some(START_TAB) {
            
            self.home_screen(content_w, view_h)
        } else {
            
            self.watermark(content_w, view_h)
        };

        let content = if split_on {
            
            let pane_a = boxed(Hit {
                id: ID_PANE_A,
                child: boxed(Sized {
                    w: pane_a_w,
                    h: view_h,
                    child: self.pane(self.active.clone(), pane_a_w, view_h, 0),
                }),
            });
            let pane_b = boxed(Hit {
                id: ID_PANE_B,
                child: boxed(Sized {
                    w: pane_b_w,
                    h: view_h,
                    child: self.pane(self.pane_b.clone(), pane_b_w, view_h, 1),
                }),
            });
            let divider = boxed(Hit {
                id: ID_PANE_DIVIDER,
                child: boxed(Sized {
                    w: 8.0,
                    h: view_h,
                    child: boxed(Row {
                        spacing: 0.0,
                        rtl: self.chrome_rtl(),
                        fill_w: true,
                        center: true,
                        children: vec![boxed(Fill {
                            
                            w: if self.divider_drag { 2.0 } else { 1.0 },
                            h: view_h,
                            rgb: if self.divider_drag {
                                rgb_of(theme::ACCENT_PRIMARY)
                            } else {
                                rgb_of(theme::BORDER_SUBTLE)
                            },
                            alpha: if self.divider_drag { 1.0 } else { 0.2 },
                            radius: 0.0,
                        })],
                    }),
                }),
            });
            
            boxed(Row {
                spacing: 0.0,
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: vec![pane_a, divider, pane_b],
            })
        } else {
            content_inner
        };
        let _ = divider_x;

        let content_column = boxed(Sized {
            w: content_w,
            h: body_h,
            child: boxed(Column {
                spacing: 0.0,
                fill_w: true,
                children: vec![
                    boxed(Sized {
                        w: content_w,
                        h: bar_h,
                        child: self.top_toolbar(content_w),
                    }),
                    boxed(Sized {
                        w: content_w,
                        h: view_h,
                        child: content,
                    }),
                    boxed(Sized {
                        w: content_w,
                        h: status_h,
                        child: self.status_line(content_w),
                    }),
                ],
            }),
        });
        // The rail is a column of the window, not the row's leftover: the row
        // runs in reading order - rail, the panel's slot, the content - so the
        // rail is laid down first and lands on the window's edge, and the row
        // adds up to the window exactly, the panel's slot reserved whether the
        // panel is drawn in it or floats over it and any slack the content's
        // floor leaves over absorbed before the content. Nothing outside the
        // rail decides where it sits, so it does not move when the panel is
        // shown, hidden or floating, nor when the view changes.
        // The rail is gone: its tools were search and the folder, and both are
        // removed rather than moved, so there is no column to reserve.
        let rail_w = 0.0;
        let slack = (size.0 - content_w - slot_w - rail_w).max(0.0);
        let mut row: Vec<Box<dyn Widget>> = Vec::new();
        if !self.focus_mode && rail_w > 0.0 {
            row.push(boxed(Sized {
                w: rail_w,
                h: body_h,
                child: self.activity_bar(rail_w, body_h),
            }));
        }
        if sidebar_shown {
            
            row.push(boxed(Sized {
                w: sidebar_w,
                h: body_h,
                
                child: boxed(Container {
                    ring: None,
                    ring_alpha: 1.0,
                    color: solid(theme::BG_BASE),
                    padding: 8.0,
                    fill_h: true,
                    radius: 0.0,
                    child: boxed(Container {
                        
                        ring: None,
                        ring_alpha: 1.0,
                        color: solid(theme::BG_BASE),
                        padding: 0.0,
                        fill_h: true,
                        radius: 12.0,
                        child: self.sidebar(now_secs, sidebar_w - 16.0, body_h - 16.0),
                    }),
                }),
            }));
        } else if slot_w > 0.0 {
            // Compact: the panel is not in the layout, it floats over its slot.
            // The slot is still reserved, so the rail keeps the edge and the
            // content keeps its left edge whether the panel is up or not.
            row.push(boxed(Sized {
                w: slot_w,
                h: body_h,
                child: boxed(Gap(0.0)),
            }));
        }
        if slack > 0.0 {
            row.push(boxed(Sized {
                w: slack,
                h: body_h,
                child: boxed(Gap(0.0)),
            }));
        }
        row.push(content_column);
        let _ = revealed;

        boxed(Container {
            ring: None,
            ring_alpha: 1.0,
            color: solid(theme::BG_BASE),
            padding: 0.0,
            fill_h: false,
            radius: 0.0,
            child: boxed(Row {
                spacing: 0.0,
                
                // Reading order: the rail first, on the side the panel opens
                // from, then the panel's slot, then the content.
                rtl: self.chrome_rtl(),
                fill_w: true,
                center: false,
                children: row,
            }),
        })
    }

    fn top_toolbar(&self, w: f32) -> Box<dyn Widget> {
        if self.focus_mode {
            return boxed(Gap(0.0));
        }
        // The toolbar belongs to the format that is open. A docx being edited
        // gets the docx tools; everything else keeps the window's own.
        if let Some(view) = self.edit_view() {
            return self.docx_toolbar(w, &view);
        }
        // The toolbar carries the actions and nothing else: the open file's name
        // belongs to the bar above it, which is the window's identity and the
        // one place it survives a resize.
        let mut kids: Vec<Box<dyn Widget>> = vec![hspace(12.0)];
        if self.split_enabled() {
            kids.push(self.icon_button(ID_SPLIT, "split", true, self.split));
        }
        kids.push(hspace(12.0));
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: vec![
                boxed(Sized {
                    w,
                    h: TOOLBAR_H - 1.0,
                    child: boxed(Inset {
                        left: 0.0,
                        top: 8.0,
                        right: 0.0,
                        bottom: 0.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: kids,
                        }),
                    }),
                }),
                boxed(Sized {
                    w,
                    h: 1.0,
                    child: boxed(Fill {
                        w,
                        h: 1.0,
                        rgb: rgb_of(theme::BORDER_SUBTLE),
                        alpha: 0.45,
                        radius: 0.0,
                    }),
                }),
            ],
        })
    }

    /// The docx toolbar: the tools of the format that is open, and nothing
    /// else. Bold, italic and underline are lit from the style at the caret, so
    /// the bar says what the next letter will look like rather than what the
    /// last button pressed was.
    fn docx_toolbar(&self, w: f32, view: &crate::docx_view::DocxView) -> Box<dyn Widget> {
        use crate::docx_view as dv;
        let style = view.caret_style();
        let mut kids: Vec<Box<dyn Widget>> = vec![hspace(12.0)];
        kids.push(boxed(Text::new(self.t().edit_word, 12.0, rgb_of(theme::TEXT_SECONDARY))));
        kids.push(hspace(12.0));
        kids.push(self.icon_button(dv::ID_BOLD, "B", true, style.bold));
        kids.push(hspace(4.0));
        kids.push(self.icon_button(dv::ID_ITALIC, "I", true, style.italic));
        kids.push(hspace(4.0));
        kids.push(self.icon_button(dv::ID_UNDERLINE, "U", true, style.underline));
        kids.push(hspace(12.0));
        kids.push(self.tool_button(dv::ID_UNDO, true, false, boxed(crate::docx_view::UndoIcon {
            rgb: rgb_of(theme::TEXT_SECONDARY),
        })));
        kids.push(hspace(4.0));
        let mut save = Button::new(dv::ID_SAVE, self.t().save_word);
        save.bg = rgb_of(theme::ACCENT_PRIMARY);
        save.fg = [255, 255, 255];
        save.px = 12.0;
        kids.push(boxed(save));
        kids.push(hspace(4.0));
        let mut leave = Button::new(dv::ID_LEAVE, self.t().view_word);
        leave.bg = rgb_of(theme::BG_SUNKEN);
        leave.fg = rgb_of(theme::TEXT_PRIMARY);
        leave.px = 12.0;
        kids.push(boxed(leave));
        // What the document has to say about the last thing that happened to
        // it: saved, unsaved, or why an edit was refused.
        let notice = {
            let said = view.notice();
            if said.is_empty() && view.dirty() {
                self.t().edit_unsaved.to_string()
            } else {
                said
            }
        };
        if !notice.is_empty() {
            let rgb = if view.notice_is_error() {
                rgb_of(theme::STATE_ERROR_ON_SELECTED)
            } else {
                rgb_of(theme::TEXT_SECONDARY)
            };
            kids.push(hspace(12.0));
            kids.push(boxed(Text::new(&notice, 12.0, rgb)));
        }
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: vec![
                boxed(Sized {
                    w,
                    h: TOOLBAR_H - 1.0,
                    child: boxed(Inset {
                        left: 0.0,
                        top: 8.0,
                        right: 0.0,
                        bottom: 0.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: true,
                            children: kids,
                        }),
                    }),
                }),
                boxed(Sized {
                    w,
                    h: 1.0,
                    child: boxed(Fill {
                        w,
                        h: 1.0,
                        rgb: rgb_of(theme::BORDER_SUBTLE),
                        alpha: 0.45,
                        radius: 0.0,
                    }),
                }),
            ],
        })
    }

    /// The drawing's note for the status line, if its last paint left one.
    ///
    /// Its own method so that a test can hold the wire between the pane and the
    /// status line: the pane writes the note while it paints, the store holds it,
    /// and this is the read the status line makes. A path with no drawing, or a
    /// drawing that had nothing to say, is `None`.
    fn dash_note_part(&self, path: &str) -> Option<(String, [u8; 3], bool)> {
        let Preview::Cad { note, .. } = self.previews.borrow().peek(path, "drawing")? else {
            return None;
        };
        let said = note.lock().ok().and_then(|n| n.clone())?;
        Some((said, rgb_of(theme::STATE_WARNING), false))
    }

    /// The scripts this document's text could not be drawn in, said once and in
    /// one place. Every builder that reports a file's state reads this, so a view
    /// cannot lose the notice by building its line somewhere else.
    fn text_not_drawn_notice(&self) -> Option<String> {
        if self.text_lost.is_empty() {
            return None;
        }
        Some(format!("{}: {}", self.t().text_not_drawn, self.text_lost.join(", ")))
    }

    /// (text, colour, clickable) for the status bar, in the order it says them.
    /// Split out from the drawing so a test can read what the bar would say, and so
    /// a builder cannot lose the notice by never asking for it.
    fn status_parts(&self) -> Vec<(String, [u8; 3], bool)> {
        let mut parts: Vec<(String, [u8; 3], bool)> = Vec::new();
        if let Some(tab) = self.active.as_deref() {
            let path = self.path_of(tab).to_string();
            if let Some(ext) = std::path::Path::new(&path)
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                && !ext.is_empty() {
                    parts.push((ext, rgb_of(theme::TEXT_SECONDARY), false));
                }
            match self.output_of(tab) {
                // a conversion that finished: say what it wrote, and let a
                // click open it. The size belongs to the file it wrote, not
                // to the file it read.
                Some((out, len)) => {
                    if let Some(n) = len {
                        parts.push((
                            crate::strings::size_text(self.ui_lang, n),
                            rgb_of(theme::TEXT_SECONDARY),
                            false,
                        ));
                    }
                    let shown = out
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| out.to_string_lossy().into_owned());
                    parts.push((shown, rgb_of(theme::ACCENT_PRIMARY), true));
                }
                None => {
                    if let Ok(m) = std::fs::metadata(&path) {
                        parts.push((size_word(m.len()), rgb_of(theme::TEXT_SECONDARY), false));
                    }
                }
            }
            let (word, rgb) = self.file_status(tab, true);
            parts.push((word, rgb, false));
            if let Some((bad_path, why)) = self.edit_error.as_ref()
                && bad_path == &path {
                    parts.push((why.clone(), rgb_of(theme::STATE_ERROR_ON_SELECTED), false));
                }
            // What the drawing's last paint could not do exactly. It is one frame
            // old by construction, which is what a status line is.
            if let Some(part) = self.dash_note_part(&path) {
                parts.push(part);
            }
            if let Some(view) = self.docx_view.as_ref()
                && view.path() == path {
                    let said = view.notice();
                    let line = if said.is_empty() && view.dirty() {
                        self.t().edit_unsaved.to_string()
                    } else {
                        said
                    };
                    if !line.is_empty() {
                        let rgb = if view.notice_is_error() {
                            rgb_of(theme::STATE_ERROR_ON_SELECTED)
                        } else {
                            rgb_of(theme::TEXT_SECONDARY)
                        };
                        parts.push((line, rgb, false));
                    }
                }
        }
        // A line drawn without its script is not a clean line, and the person
        // looking at the window is the one who has to know: the status bar is
        // where this window already says a file could not be read.
        if let Some(notice) = self.text_not_drawn_notice() {
            parts.push((notice, rgb_of(theme::STATE_ERROR_ON_SELECTED), false));
        }
        parts
    }

    /// What a file card says about the document beyond its preview. One entry per
    /// thing a person has to know, from the same formatter the status bar uses.
    fn card_state_notes(&self) -> Vec<(String, [u8; 3], EllipsisSide)> {
        let mut out = Vec::new();
        if let Some(notice) = self.text_not_drawn_notice() {
            out.push((notice, rgb_of(theme::STATE_ERROR_ON_SELECTED), EllipsisSide::End));
        }
        out
    }

    fn status_line(&self, w: f32) -> Box<dyn Widget> {
        if self.focus_mode {
            return boxed(Gap(0.0));
        }
        let parts = self.status_parts();
        let mut kids: Vec<Box<dyn Widget>> = vec![hspace(16.0)];
        for (n, (text, rgb, clickable)) in parts.iter().enumerate() {
            if n > 0 {
                kids.push(boxed(Text::ltr("  ·  ", 12.0, rgb_of(theme::TEXT_SECONDARY))));
            }
            let t: Box<dyn Widget> = boxed(Text::new(text, 12.0, *rgb));
            kids.push(if *clickable {
                boxed(Hit { id: ID_OUTPUT, child: t })
            } else {
                t
            });
        }
        boxed(Column {
            spacing: 0.0,
            fill_w: true,
            children: vec![
                boxed(Sized {
                    w,
                    h: 1.0,
                    child: boxed(Fill {
                        w,
                        h: 1.0,
                        rgb: rgb_of(theme::BORDER_SUBTLE),
                        alpha: 0.45,
                        radius: 0.0,
                    }),
                }),
                boxed(Sized {
                    w,
                    h: STATUS_LINE_H - 1.0,
                    child: boxed(Inset {
                        left: 0.0,
                        top: 3.0,
                        right: 0.0,
                        bottom: 0.0,
                        child: boxed(Row {
                            spacing: 0.0,
                            rtl: self.chrome_rtl(),
                            fill_w: true,
                            center: false,
                            children: kids,
                        }),
                    }),
                }),
            ],
        })
    }

    fn wheel_over_list(&self, hit: Option<u64>) -> bool {
        matches!(hit, Some(ID_TREE))
            || matches!(hit, Some(id) if (ID_FILE_ROW0..ID_FILE_ROW0 + FILE_ROW_CAP).contains(&id))
            || matches!(hit, Some(id) if (ID_TREE_ROW0..ID_TREE_ROW0 + TREE_ROW_CAP).contains(&id))
            || matches!(hit, Some(id) if (ID_REMOVE0..ID_REMOVE0 + REMOVE_CAP).contains(&id))
    }

    fn scroll_list(&mut self, dy: f32) {
        
        let content_h = self.tree_content.get();
        let viewport_h = self.tree_viewport.get();
        let max = (content_h - viewport_h).max(0.0);
        let before = self.tree_scroll;
        self.tree_scroll = (self.tree_scroll - dy).clamp(0.0, max);
        let moved = self.tree_scroll - before;
        self.scroll_hint = self.hit_rect(ID_TREE).map(|r| (r, moved));
        if self.trace_input {
            println!(
                "wui: trace scroll dy={dy:.1} tree_scroll={:.1} viewport_h={viewport_h:.1} content_h={content_h:.1}",
                self.tree_scroll
            );
        }
    }

    pub fn scene(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
        now_secs: u32,
    ) -> (Vec<Cmd>, u32) {
        if self.lost_for != self.active {
            self.lost_for = self.active.clone();
            self.text_lost.clear();
        }
        for name in engine.take_lost() {
            if !self.text_lost.contains(&name) {
                self.text_lost.push(name);
            }
        }
        let (mut cmds, uploads) = self.scene_inner(engine, sink, size, scale, now_secs);
        // The frame of the window is drawn after its content and hit-tested
        // before it, so nothing in the content sits on top of the bar.
        let (bcmds, bhits) = self.scene_bar(engine, sink, size, scale);
        cmds.extend(bcmds);
        self.hits.extend(bhits);
        // The panel is an overlay: the content is built first and the panel is
        // drawn on top of it, so the window behind it exists while it is
        // arriving and while it is leaving.
        // A dialog a person is typing in cannot be behind anything, so it is
        // drawn after the bar and before the picker.
        if self.new_file.is_some() {
            let (ncmds, nuploads) = self.scene_new_file(engine, sink, size, scale, now_secs);
            cmds.extend(ncmds);
            return (cmds, uploads + nuploads);
        }
        if self.browser_active {
            let (ocmds, ouploads) = self.scene_panel(engine, sink, size, scale, now_secs);
            cmds.extend(ocmds);
            return (cmds, uploads + ouploads);
        }
        if self.theme_open {
            let (tcmds, tuploads) = self.scene_theme(engine, sink, size, scale);
            cmds.extend(tcmds);
            return (cmds, uploads + tuploads);
        }
        (cmds, uploads)
    }

    /// The theme panel: the three modes, the swatch row and how far the accent
    /// bleeds into the chrome. Drawn on the overlay step, over the window.
    ///
    /// The three mode words come from the string table under theme.mode.auto,
    /// theme.mode.light and theme.mode.dark. They are written here until that
    /// table lands, so this branch builds without it.
    fn theme_panel(&self) -> Box<dyn Widget> {
        let mut modes: Vec<Box<dyn Widget>> = Vec::new();
        for (i, word) in ["Auto", "Light", "Dark"].iter().enumerate() {
            let id = ID_THEME_AUTO + i as u64;
            let on = self.theme_mode as usize == i;
            let mut b = Button::new(id, word);
            b.bg = rgb_of(if on { theme::ACCENT } else { theme::BG_FIELD });
            b.hover_bg = Some(rgb_of(theme::BG_HOVER));
            b.fg = rgb_of(if on { theme::ACCENT_INK } else { theme::TEXT_PRIMARY });
            b.px = 13.0;
            b.pad_x = 12.0;
            b.pad_y = 6.0;
            b.radius = 7.0;
            b.ring = rgb_of(theme::FOCUS_RING);
            b.focus = self.focus == Some(id);
            b.hot = self.hot(id);
            b.down = self.pressed == Some(id);
            modes.push(boxed(Sized {
                w: 86.0,
                h: 30.0,
                child: boxed(b),
            }));
        }
        let mut swatches: Vec<Box<dyn Widget>> = Vec::new();
        for (i, hex) in THEME_SWATCHES.iter().enumerate() {
            let id = ID_THEME_SWATCH0 + i as u64;
            let col = [
                ((hex >> 16) & 0xFF) as u8,
                ((hex >> 8) & 0xFF) as u8,
                (hex & 0xFF) as u8,
            ];
            let ring = self.accent_i == i;
            swatches.push(boxed(Hit {
                id,
                child: boxed(Sized {
                    w: 24.0,
                    h: 24.0,
                    child: boxed(Container {
                        ring: if ring { Some(rgb_of(theme::TEXT_PRIMARY)) } else { None },
                        ring_alpha: 1.0,
                        color: [0.0, 0.0, 0.0, 0.0],
                        padding: 2.0,
                        fill_h: true,
                        radius: 12.0,
                        child: boxed(Fill {
                            w: 20.0,
                            h: 20.0,
                            rgb: col,
                            alpha: 1.0,
                            radius: 10.0,
                        }),
                    }),
                }),
            }));
        }
        let mut wash: Vec<Box<dyn Widget>> = Vec::new();
        for i in 0..5u8 {
            let id = ID_THEME_WASH0 + i as u64;
            let on = self.accent_steps == i + 1;
            let col = if on {
                rgb_of(theme::ACCENT)
            } else {
                rgb_of(theme::ACCENT_WASH)
            };
            wash.push(boxed(Hit {
                id,
                child: boxed(Sized {
                    w: 34.0,
                    h: 14.0,
                    child: boxed(Fill {
                        w: 34.0,
                        h: 14.0,
                        rgb: col,
                        alpha: 1.0,
                        radius: 7.0,
                    }),
                }),
            }));
        }
        let body = boxed(Column {
            spacing: 12.0,
            fill_w: true,
            children: vec![
                boxed(Row {
                    spacing: 8.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: modes,
                }),
                boxed(Row {
                    spacing: 8.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: swatches,
                }),
                boxed(Row {
                    spacing: 6.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: false,
                    children: wash,
                }),
            ],
        });
        boxed(Hit {
            id: ID_THEME,
            child: boxed(Sized {
                w: THEME_W,
                h: THEME_H,
                child: boxed(Container {
                    ring: Some(rgb_of(theme::BORDER_SUBTLE)),
                    ring_alpha: 1.0,
                    color: solid(theme::BG_OVERLAY),
                    padding: 14.0,
                    fill_h: true,
                    radius: 12.0,
                    child: body,
                }),
            }),
        })
    }

    /// The theme panel over the window, drawn the way the picker is drawn: the
    /// content first, the panel on top of it.
    fn scene_theme(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
    ) -> (Vec<Cmd>, u32) {
        let mut cmds = Vec::new();
        let pw = (THEME_W + crate::tree::SHADOW_MARGIN_X).min(size.0 - 32.0);
        let ph = (THEME_H + crate::tree::SHADOW_MARGIN_Y).min(size.1 - 32.0);
        let win = self.theme_panel();
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut wcmds = Vec::new();
        crate::tree::render(
            win.as_ref(),
            &mut ctx,
            Constraints {
                max_w: pw,
                max_h: ph,
            },
            &mut wcmds,
        );
        let uploads = ctx.uploads;
        let fx = (size.0 - pw) / 2.0;
        let fy = (size.1 - ph) / 2.0;
        for c in wcmds {
            cmds.push(c.shifted(fx, fy));
        }
        let mut rows: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
        for (id, (x, y, w2, h2)) in ctx.hits.iter() {
            rows.push((*id, (*x + fx, *y + fy, *w2, *h2)));
        }
        self.hits = overlay_hits(self.base_hits_last.clone(), rows, size);
        (cmds, uploads)
    }

    /// The panel that floats over the content, drawn after it rather than
    /// instead of it. It used to return early from the scene, which meant the
    /// window behind it was never built: fine while the panel appeared and
    /// disappeared instantly, wrong the moment it has to be seen leaving.
    fn scene_panel(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
        now_secs: u32,
    ) -> (Vec<Cmd>, u32) {
        let mut cmds = Vec::new();
        let mut uploads = 0u32;
        cmds.push(Cmd::Rect {
            x: 0.0,
            y: 0.0,
            w: size.0,
            h: size.1,
            color: [0.0, 0.0, 0.0, 0.65],
        });
        let pw = (PICK_W + crate::tree::SHADOW_MARGIN_X).min(size.0 - 32.0);
        let ph = (PICK_H + crate::tree::SHADOW_MARGIN_Y).min(size.1 - 32.0);
        let win = self.picker_window(pw, ph);
        let mut rows: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut wcmds = Vec::new();
        crate::tree::render(
            win.as_ref(),
            &mut ctx,
            Constraints {
                max_w: pw,
                max_h: ph,
            },
            &mut wcmds,
        );
        uploads += ctx.uploads;
        let fx = (size.0 - pw) / 2.0;
        let fy = (size.1 - ph) / 2.0;
        for c in wcmds {
            cmds.push(c.shifted(fx, fy));
        }
        for (id, (x, y, w2, h2)) in ctx.hits.iter() {
            rows.push((*id, (*x + fx, *y + fy, *w2, *h2)));
        }
        
        self.hits = overlay_hits(self.base_hits_last.clone(), rows, size);
        self.frames_rendered += 1;
        self.last_secs = now_secs;
        (cmds, uploads)
    }
    /// The New file dialog over the window, drawn the way the picker is drawn:
    /// the content first, the dialog on top of it, and the window's own
    /// rectangles under the dialog's.
    fn scene_new_file(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
        now_secs: u32,
    ) -> (Vec<Cmd>, u32) {
        let mut cmds = Vec::new();
        cmds.push(Cmd::Rect {
            x: 0.0,
            y: 0.0,
            w: size.0,
            h: size.1,
            color: [0.0, 0.0, 0.0, 0.65],
        });
        let pw = (NEW_FILE_W + crate::tree::SHADOW_MARGIN_X).min(size.0 - 32.0);
        let ph = (NEW_FILE_H + crate::tree::SHADOW_MARGIN_Y).min(size.1 - 32.0);
        let win = {
            let nf = self.new_file.as_ref().expect("the caller checked");
            self.new_file_window(nf, pw, ph)
        };
        let mut rows: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut wcmds = Vec::new();
        crate::tree::render(
            win.as_ref(),
            &mut ctx,
            Constraints {
                max_w: pw,
                max_h: ph,
            },
            &mut wcmds,
        );
        let uploads = ctx.uploads;
        let fx = (size.0 - pw) / 2.0;
        let fy = (size.1 - ph) / 2.0;
        for c in wcmds {
            cmds.push(c.shifted(fx, fy));
        }
        for (id, (x, y, w2, h2)) in ctx.hits.iter() {
            rows.push((*id, (*x + fx, *y + fy, *w2, *h2)));
        }
        self.hits = overlay_hits(self.base_hits_last.clone(), rows, size);
        self.frames_rendered += 1;
        self.last_secs = now_secs;
        (cmds, uploads)
    }

    /// Take the window action a press on the bar asked for, if there was one.
    pub fn take_win_action(&mut self) -> Option<WinAction> {
        self.pending_win.take()
    }

    /// The name the bar shows in the middle: the open file's, in the same words
    /// its tab carries, so the two cannot drift apart.
    fn bar_title(&self) -> String {
        match self.active.as_deref() {
            // The start screen has one name and it is the tab's. The bar is the
            // window's identity, not a second copy of the tab strip, so it says
            // nothing while the start tab is the one in front.
            Some(START_TAB) | None => String::new(),
            Some(path) => self.tab_title(path),
        }
    }

    /// The bar along the top of the window, and the rectangles a press on it
    /// lands in.
    ///
    /// Drawn after the content and hit-tested before it: the frame of a window
    /// is not something its content sits on top of. The middle of it comes from
    /// one function, so the name in the bar is the name on the tab.
    fn scene_bar(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
    ) -> (Vec<Cmd>, Vec<(u64, (f32, f32, f32, f32))>) {
        let w = size.0;
        let h = self.bar_h().min(size.1);
        if w <= 0.0 || h <= 0.0 {
            return (Vec::new(), Vec::new());
        }
        let mut out: Vec<Cmd> = Vec::new();
        let mut hits: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
        // At rest in compact mode the bar is a strip: the window's own controls
        // go down with it, because a control drawn over content with no bar
        // behind it is a button floating in the document. The strip still takes
        // the press, so nothing under it is reached through it.
        if h < BAR_H {
            out.push(Cmd::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                color: solid(theme::BG_BASE),
            });
            out.push(Cmd::Rect {
                x: 0.0,
                y: h - 1.0,
                w,
                h: 1.0,
                color: solid(theme::BG_HOVER),
            });
            hits.push((ID_BAR, (0.0, 0.0, w, h)));
            return (out, hits);
        }
        out.push(Cmd::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            color: solid(theme::BG_BASE),
        });
        out.push(Cmd::Rect {
            x: 0.0,
            y: h - 1.0,
            w,
            h: 1.0,
            color: solid(theme::BG_HOVER),
        });
        // The strip goes in first and what sits on it after, because a press
        // resolves to the last rectangle it falls in: the buttons win over the
        // surface they are drawn on.
        hits.push((ID_BAR, (0.0, 0.0, w, h)));

        let btn = h;
        let mut ctx = Ctx {
            engine,
            sink,
            scale,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut right = w - 4.0;
        // The window's own controls, from the right edge inwards: close,
        // maximise, minimise. Each one is a square the height of the bar, and
        // each is drawn rather than set in a font, because a glyph the font does
        // not carry is a box.
        for (id, kind) in [(ID_BAR_CLOSE, 0u8), (ID_BAR_MAX, 1u8), (ID_BAR_MIN, 2u8)] {
            let x = right - btn;
            if x < 0.0 {
                break;
            }
            if self.hot(id) {
                out.push(Cmd::RoundRect {
                    x: x + 3.0,
                    y: 3.0,
                    w: btn - 6.0,
                    h: h - 6.0,
                    r: 6.0,
                    color: solid(theme::BG_HOVER),
                });
            }
            let cx = x + btn * 0.5;
            let cy = h * 0.5;
            let ink = solid(theme::TEXT_SECONDARY);
            match kind {
                // A cross, as two thin quads on the diagonals: a line is not a
                // shape this scene has, and two triangles a side would leave the
                // seam along their shared edge half covered.
                0 => {
                    for sgn in [-1.0f32, 1.0] {
                        let (dx, dy) = (3.2 * sgn, 3.2);
                        let (nx, ny) = (-0.5 * sgn, 0.5);
                        out.push(Cmd::Quad {
                            p: [
                                (cx + dx + nx, cy + dy + ny),
                                (cx + dx - nx, cy + dy - ny),
                                (cx - dx - nx, cy - dy - ny),
                                (cx - dx + nx, cy - dy + ny),
                            ],
                            color: ink,
                        });
                    }
                }
                // A frame for maximise, drawn as its four sides.
                1 => {
                    let s = 4.5;
                    let t = 1.4;
                    for (x0, y0, w0, h0) in [
                        (cx - s, cy - s, 2.0 * s, t),
                        (cx - s, cy + s - t, 2.0 * s, t),
                        (cx - s, cy - s, t, 2.0 * s),
                        (cx + s - t, cy - s, t, 2.0 * s),
                    ] {
                        out.push(Cmd::Rect {
                            x: x0,
                            y: y0,
                            w: w0,
                            h: h0,
                            color: ink,
                        });
                    }
                }
                // A rule for minimise.
                _ => {
                    out.push(Cmd::Rect {
                        x: cx - 4.5,
                        y: cy + 2.5,
                        w: 9.0,
                        h: 1.4,
                        color: ink,
                    });
                }
            }
            hits.push((id, (x, 0.0, btn, h)));
            right = x;
        }

        // The mark and the name, at the left.
        let pad = 10.0;
        let mark = Mark::new(15.0, rgb_of(theme::TEXT_PRIMARY));
        let mut mcmds = Vec::new();
        crate::tree::render(
            &mark,
            &mut ctx,
            Constraints {
                max_w: 15.0,
                max_h: h,
            },
            &mut mcmds,
        );
        for c in mcmds {
            out.push(c.shifted(pad, (h - 15.0) * 0.5));
        }
        let dir = fileconv::text::bidi::Dir::Auto;
        let (bw, bh) = ctx.engine.measure("Sigha", dir, 13.0, scale);
        let brand = Text::new("Sigha", 13.0, rgb_of(theme::TEXT_PRIMARY));
        let mut tcmds = Vec::new();
        crate::tree::render(
            &brand,
            &mut ctx,
            Constraints {
                max_w: bw.max(1.0),
                max_h: h,
            },
            &mut tcmds,
        );
        let bx = pad + 15.0 + 7.0;
        for c in tcmds {
            out.push(c.shifted(bx, (h - bh) * 0.5));
        }

        // The open file's name, in the middle of what is left between the name
        // on the left and the controls on the right.
        let left = bx + bw + 12.0;
        let room = (right - left - 16.0).max(0.0);
        let title = self.bar_title();
        if !title.is_empty() && room > 8.0 {
            let (tw, th) = ctx.engine.measure(&title, dir, 13.0, scale);
            let tw = tw.min(room);
            let label = Text::new(&title, 13.0, rgb_of(theme::TEXT_SECONDARY));
            let mut scmds = Vec::new();
            crate::tree::render(
                &label,
                &mut ctx,
                Constraints {
                    max_w: tw,
                    max_h: h,
                },
                &mut scmds,
            );
            let tx = left + (room - tw) * 0.5;
            for c in scmds {
                out.push(c.shifted(tx, (h - th) * 0.5));
            }
        }
        (out, hits)
    }

    fn scene_inner(
        &mut self,
        engine: &mut TextEngine,
        sink: &mut dyn TextSink,
        size: (f32, f32),
        scale: f32,
        now_secs: u32,
    ) -> (Vec<Cmd>, u32) {
        self.drain_jobs();
        self.drain_term();
        self.fit_term(engine);
        self.frames_seen = self.frames_seen.saturating_add(1);
        
        if let Some(rows) = self.pending_scroll {
            if self.trace_input {
                println!(
                    "wui: trace hook content={:.1} viewport={:.1} frames={}",
                    self.tree_content.get(),
                    self.tree_viewport.get(),
                    self.frames_seen
                );
            }
            
            if self.frames_seen >= 2 && self.tree_content.get() > self.tree_viewport.get() {
                
                let step = self.scroll_seq.get(self.scroll_step).copied().unwrap_or(rows);
                self.scroll_step += 1;
                if self.scroll_step >= self.scroll_seq.len() {
                    self.pending_scroll = None;
                }
                self.scroll_list(-step * ROW_STEP);
            }
        }
        self.lh_factor
            .set((engine.line_box(true, 1.0), engine.line_box(false, 1.0)));
        // The bar takes the top of the window, so the content is laid out in
        // what is left of it and drawn below. Every rectangle the app stores is
        // in that content space, which is why the pointer is translated into it
        // once, in handle(), rather than every use of a coordinate.
        let bar_h = self.bar_h();
        let body = (size.0, (size.1 - bar_h).max(0.0));
        let tree = self.build(now_secs, body);
        let mut cmds = Vec::new();
        let mut uploads = 0u32;
        let mut base_hits;
        {
            let mut ctx = Ctx {
                engine,
                sink,
                scale,
                uploads: 0,
                hits: Vec::new(),
                clip: None,
            };
            crate::tree::render(
                tree.as_ref(),
                &mut ctx,
                Constraints {
                    max_w: body.0,
                    max_h: body.1,
                },
                &mut cmds,
            );
            uploads += ctx.uploads;
            base_hits = ctx.hits;
            for c in cmds.iter_mut() {
                *c = c.shifted(0.0, bar_h);
            }
            for (_, r) in base_hits.iter_mut() {
                r.1 += bar_h;
            }
            self.base_hits_last = base_hits.clone();
        }

        if let Some((_, r)) = base_hits.iter().find(|(id, _)| *id == ID_ACTION) {
            self.menu_anchor = *r;
        }

        if self.compact && !self.focus_mode && self.panel_revealed(size) {
            // The panel floats over the content, not over the window's frame:
            // it starts under the bar, so its own header never lands under the
            // bar's hairline.
            let top_h = bar_h;
            let body_h = (size.1 - top_h).max(0.0);
            let sidebar_w = self.sidebar_width(size.0);
        self.sb_w_now.set(sidebar_w);
            
            let x0 = if self.panel_left() {
                0.0
            } else {
                size.0 - sidebar_w
            };
            let mut panel_hits: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
            {
                let mut ctx = Ctx {
                    engine,
                    sink,
                    scale,
                    uploads: 0,
                    hits: Vec::new(),
                    clip: None,
                };
                let mut scmds = Vec::new();
                
                let panel = boxed(Sized {
                    w: sidebar_w,
                    h: body_h,
                    child: self.sidebar(now_secs, sidebar_w, body_h),
                });
                crate::tree::render(
                    panel.as_ref(),
                    &mut ctx,
                    Constraints {
                        max_w: sidebar_w,
                        max_h: body_h,
                    },
                    &mut scmds,
                );
                uploads += ctx.uploads;
                for c in scmds {
                    cmds.push(c.shifted(x0, top_h));
                }
                for (id, r) in ctx.hits {
                    panel_hits.push((id, (r.0 + x0, r.1 + top_h, r.2, r.3)));
                }
            }
            if !self.menu_open && self.ctx.is_none() {
                let mut h = base_hits.clone();
                h.extend(panel_hits);
                self.hits = h;
                self.frames_rendered += 1;
                self.last_secs = now_secs;
                return (cmds, uploads);
            }
        }

        if self.hover_file.is_some() {
            let top_h = 0.0;
            let body_h = (size.1 - top_h).max(0.0);
            let base = rgb_of(theme::BG_BASE);
            cmds.push(Cmd::Rect {
                x: 0.0,
                y: top_h,
                w: size.0,
                h: body_h,
                color: [
                    base[0] as f32 / 255.0,
                    base[1] as f32 / 255.0,
                    base[2] as f32 / 255.0,
                    0.92,
                ],
            });
            
            let strong = rgb_of(theme::BORDER_STRONG);
            let col = [
                strong[0] as f32 / 255.0,
                strong[1] as f32 / 255.0,
                strong[2] as f32 / 255.0,
                1.0,
            ];
            let inset = 8.0;
            let dash: f32 = 8.0;
            let gap: f32 = 8.0;
            let mut x = inset;
            while x < size.0 - inset {
                let w = dash.min(size.0 - inset - x);
                cmds.push(Cmd::Rect { x, y: top_h + inset, w, h: 2.0, color: col });
                cmds.push(Cmd::Rect {
                    x,
                    y: size.1 - inset - 2.0,
                    w,
                    h: 2.0,
                    color: col,
                });
                x += dash + gap;
            }
            let mut y = top_h + inset;
            while y < size.1 - inset {
                let hh = dash.min(size.1 - inset - y);
                cmds.push(Cmd::Rect { x: inset, y, w: 2.0, h: hh, color: col });
                cmds.push(Cmd::Rect {
                    x: size.0 - inset - 2.0,
                    y,
                    w: 2.0,
                    h: hh,
                    color: col,
                });
                y += dash + gap;
            }
            
            let cap = boxed(MinBox {
                w: size.0,
                h: 24.0,
                child: boxed(Row {
                    spacing: 0.0,
                    rtl: self.chrome_rtl(),
                    fill_w: true,
                    center: true,
                    children: vec![boxed(Text::new(
                        self.t().drop_here,
                        14.0,
                        rgb_of(theme::TEXT_PRIMARY),
                    ))],
                }),
            });
            let mut ctx = Ctx {
                engine,
                sink,
                scale,
                uploads: 0,
                hits: Vec::new(),
                clip: None,
            };
            let mut ccmds = Vec::new();
            crate::tree::render(
                cap.as_ref(),
                &mut ctx,
                Constraints {
                    max_w: size.0,
                    max_h: 24.0,
                },
                &mut ccmds,
            );
            uploads += ctx.uploads;
            for c in ccmds {
                cmds.push(c.shifted(0.0, top_h + body_h / 2.0 - 12.0));
            }
        }

        
        if self.float_open.is_some() {
            cmds.push(Cmd::Rect {
                x: 0.0,
                y: 0.0,
                w: size.0,
                h: size.1,
                color: [0.0, 0.0, 0.0, 0.65],
            });
            let fw = (FLOAT_W + crate::tree::SHADOW_MARGIN_X).min(size.0 - 32.0);
            let fh = (FLOAT_H + crate::tree::SHADOW_MARGIN_Y).min(size.1 - 32.0);
            self.float_fh.set(fh - crate::tree::SHADOW_MARGIN_Y);
            let win = self.float_window(fw, fh);
            let mut rows: Vec<(u64, (f32, f32, f32, f32))> = Vec::new();
            let mut ctx = Ctx {
                engine,
                sink,
                scale,
                uploads: 0,
                hits: Vec::new(),
                clip: None,
            };
            let mut wcmds = Vec::new();
            crate::tree::render(
                win.as_ref(),
                &mut ctx,
                Constraints {
                    max_w: fw,
                    max_h: fh,
                },
                &mut wcmds,
            );
            uploads += ctx.uploads;
            let fx = (size.0 - fw) / 2.0;
            let fy = (size.1 - fh) / 2.0;
            for c in wcmds {
                cmds.push(c.shifted(fx, fy));
            }
            for (id, (x, y, w2, h2)) in ctx.hits.iter() {
                rows.push((*id, (*x + fx, *y + fy, *w2, *h2)));
            }
            
            self.hits = float_hits(base_hits, rows, size);
            self.frames_rendered += 1;
            self.last_secs = now_secs;
            return (cmds, uploads);
        }
        
        if self.ctx.is_some() {
            let mut h = base_hits;
            self.draw_ctx_list(engine, sink, scale, size, &mut cmds, &mut h, &mut uploads);
            self.hits = h;
            self.frames_rendered += 1;
            self.last_secs = now_secs;
            return (cmds, uploads);
        }
        
        if let Some(which) = self.dd_open {
            let (cid, dd) = match which {
                0 => (ID_DD_ENGINE, self.engine_dropdown()),
                1 => (ID_DD_LANG, self.lang_dropdown()),
                _ => (ID_DD_UI_LANG, self.ui_lang_dropdown()),
            };
            let control = base_hits.iter().rev().find(|(id, _)| *id == cid).map(|(_, r)| *r);
            match control {
                Some(control) => {
                    let bounds = (0.0, 0.0, size.0, size.1);
                    let mut wctx = Ctx {
                        engine,
                        sink,
                        scale,
                        uploads: 0,
                        hits: Vec::new(),
                        clip: None,
                    };
                    let pw = dd.popup_width(&mut wctx);
                    let rect = dd.popup_rect(control, bounds, pw);
                    let mut h = base_hits;
                    h.push((ID_DD_SCRIM, bounds));
                    let mut ctx = Ctx {
                        engine,
                        sink,
                        scale,
                        uploads: 0,
                        hits: Vec::new(),
                        clip: None,
                    };
                    dd.paint_popup(&mut ctx, rect, &mut cmds);
                    uploads += ctx.uploads;
                    h.extend(ctx.hits);
                    self.hits = h;
                    self.frames_rendered += 1;
                    self.last_secs = now_secs;
                    return (cmds, uploads);
                }
                None => self.dd_open = None,
            }
        }
        if !self.menu_open {
            self.hits = base_hits;
            self.frames_rendered += 1;
            self.last_secs = now_secs;
            return (cmds, uploads);
        }
        let mut h = base_hits;
        self.draw_menu(engine, sink, scale, size, &mut cmds, &mut h, &mut uploads);
        self.hits = h;
        self.frames_rendered += 1;
        self.last_secs = now_secs;
        (cmds, uploads)

    }
}

impl Default for Demo {
    fn default() -> Self {
        Self::new()
    }
}

fn drain_receivers(
    rxs: &mut Vec<std::sync::mpsc::Receiver<crate::work::Event>>,
) -> Vec<(u64, crate::work::State)> {
    use crate::work::Event;
    use std::sync::mpsc::TryRecvError;
    let mut done = Vec::new();
    rxs.retain(|rx| loop {
        match rx.try_recv() {
            Ok(Event::Finished(id, st)) => done.push((id, st)),
            Ok(_) => {}
            Err(TryRecvError::Empty) => break true,
            Err(TryRecvError::Disconnected) => break false,
        }
    });
    done
}

#[cfg(test)]
mod preview_kind_tests {
    use super::*;

    fn shown(p: &Preview) -> String {
        match p {
            Preview::Pages { pages, .. } => format!("{} page(s)", pages.len()),
            Preview::Text(l) => format!("{} line(s)", l.len()),
            Preview::Cad { .. } => "a drawing".to_string(),
            Preview::Error(f, why) => format!("an error ({f:?}): {why}"),
            Preview::Empty => "nothing".to_string(),
            Preview::Unrenderable(k) => format!("no preview for {k}"),
            Preview::Loading => "still loading".to_string(),
        }
    }

    /// The lines a kind's preview came to, and the reason it did not if it did not:
    /// a test that only says "not Empty" would pass on a blank page.
    fn lines_of(path: &str, kind: &str) -> Vec<String> {
        match load_preview_inner(path, kind) {
            Preview::Text(l) => l,
            other => panic!("{path} came back as {} where its text was expected", shown(&other)),
        }
    }

    // The kinds that have a reader behind them. Each asserts the first line is text
    // the fixture actually holds, read out of the fixture's own parts rather than
    // out of our reader, so a reader that returns nothing or returns the wrong
    // document fails here.
    #[test]
    fn a_docx_is_previewed_as_the_text_it_holds() {
        let lines = lines_of("../../fixtures/docx/header-and-footer.docx", "docx");
        assert!(
            lines[0].contains("Body paragraph"),
            "the first line is {:?}, and the fixture's own document.xml says \"Body paragraph. After.\"",
            lines[0]
        );
    }

    #[test]
    fn an_odt_is_previewed_as_the_text_it_holds() {
        let lines = lines_of("../../fixtures/odt/header-and-footer.odt", "odt");
        assert!(lines[0].contains("Body paragraph"), "the first line is {:?}", lines[0]);
    }

    #[test]
    fn an_xlsx_is_previewed_as_the_rows_it_holds() {
        let lines = lines_of("../../fixtures/xlsx/merged-a1c1.xlsx", "xlsx");
        assert!(
            lines.iter().any(|l| l.contains("Merged title")),
            "no row carries the fixture's own cell text: {:?}",
            &lines[..lines.len().min(3)]
        );
    }

    // A csv and a tsv go through the same reader the converter uses, so the line the
    // pane draws is the row a conversion would write.
    #[test]
    fn a_csv_and_a_tsv_are_previewed_as_their_rows() {
        let dir = std::env::temp_dir().join(format!("sigha-preview-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let csv = dir.join("rows.csv");
        let tsv = dir.join("rows.tsv");
        std::fs::write(&csv, "name,qty\nbolt,4\n").expect("the csv");
        std::fs::write(&tsv, "name\tqty\nbolt\t4\n").expect("the tsv");
        let c = lines_of(&csv.to_string_lossy(), "csv");
        assert!(c[0].contains("name") && c[0].contains("qty"), "the first row is {:?}", c[0]);
        assert!(c[1].contains("bolt") && c[1].contains('4'), "the second row is {:?}", c[1]);
        let t = lines_of(&tsv.to_string_lossy(), "tsv");
        assert!(t[0].contains("name") && t[0].contains("qty"), "the first row is {:?}", t[0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The kinds with a reader but no fixture in the tree: a file that is not what its
    // name says must come back with the reader's reason, which is only possible if the
    // kind reached the reader at all. Empty here would mean the kind was never routed.
    #[test]
    fn a_kind_with_a_reader_reaches_it_even_when_the_file_is_junk() {
        let dir = std::env::temp_dir().join(format!("sigha-preview-junk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        for kind in ["epub", "rtf", "pptx"] {
            let p = dir.join(format!("junk.{kind}"));
            std::fs::write(&p, b"not a document at all").expect("the junk file");
            match load_preview_inner(&p.to_string_lossy(), kind) {
                Preview::Error(Fail::Unreadable, why) => {
                    assert!(!why.trim().is_empty(), "{kind}: the refusal says nothing");
                }
                other => panic!("a junk .{kind} came back as {} where a refusal was expected", shown(&other)),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The kinds with nothing to draw say which one they are, and a kind nobody has
    // decided says its own name too: that arm is the one that would otherwise be a
    // silent empty card.
    #[test]
    fn a_kind_with_no_preview_names_itself() {
        let dir = std::env::temp_dir().join(format!("sigha-preview-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        for kind in ["audio", "video", "mesh", "office", "zzz"] {
            let p = dir.join(format!("file.{kind}"));
            std::fs::write(&p, b"x").expect("the file");
            let p = p.to_string_lossy().to_string();
            match load_preview_inner(&p, kind) {
                Preview::Unrenderable(named) => {
                    assert_eq!(named, kind, "the card would name the wrong kind");
                }
                other => panic!("{kind} came back as {} where no-preview was expected", shown(&other)),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod marker_tests {
    use super::*;

    #[test]
    fn a_bullet_is_taken_out_of_the_line_and_drawn_as_its_own_marker() {
        let (marker, _, body, _) = preview_line_plan("- first item");
        assert_eq!(marker.as_deref(), Some("\u{2022}"));
        assert_eq!(body, "first item");
    }

    #[test]
    fn a_numbered_item_in_arabic_keeps_its_own_digits_as_the_marker() {
        let (marker, _, body, _) =
            preview_line_plan("\u{661}. \u{627}\u{644}\u{628}\u{646}\u{062F}");
        assert_eq!(marker.as_deref(), Some("\u{661}."));
        assert_eq!(body, "\u{627}\u{644}\u{628}\u{646}\u{062F}");
    }

    #[test]
    fn the_marker_stands_on_the_side_the_words_start_from() {
        let (_, right, _, rtl) = preview_line_plan("- item");
        assert!(!right, "a latin line starts from the left");
        assert!(!rtl);
        let (_, right, _, rtl) = preview_line_plan("- \u{627}\u{644}\u{0628}\u{646}\u{062F}");
        assert!(right, "an arabic line starts from the right");
        assert!(rtl);
    }

    // The marker is taken off the line before the direction is decided, so the
    // characters in front of the words cannot answer for them: a numbered
    // arabic item is a right to left line whatever its digits look like.
    #[test]
    fn the_marker_is_not_part_of_the_question_the_direction_answers() {
        let (marker, right, body, rtl) =
            preview_line_plan("\u{661}. \u{627}\u{644}\u{0628}\u{646}\u{062F}");
        assert_eq!(marker.as_deref(), Some("\u{661}."));
        assert!(right);
        assert!(rtl);
        assert_eq!(body, "\u{627}\u{644}\u{0628}\u{646}\u{062F}");
    }

    #[test]
    fn a_right_to_left_line_puts_its_marker_on_the_right() {
        let (marker, right, body, _) =
            preview_line_plan("\u{661}. \u{627}\u{644}\u{062d}\u{0644}\u{064a}\u{0628}");
        assert_eq!(marker.as_deref(), Some("\u{661}."));
        assert!(right);
        assert!(!body.is_empty());
    }

    #[test]
    fn a_decimal_number_is_not_a_marker() {
        let (marker, _, body, _) = preview_line_plan("3.14 is pi");
        assert_eq!(marker, None);
        assert_eq!(body, "3.14 is pi");
    }

    #[test]
    fn a_dash_with_nothing_after_it_is_not_a_marker() {
        let (marker, _, body, _) = preview_line_plan("-");
        assert_eq!(marker, None);
        assert_eq!(body, "-");
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    fn wait_for_the_worker(store: &mut PreviewStore, drawn: u64) {
        let mut waited = 0;
        while store.arrived == drawn && waited < 300 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            store.drain();
            waited += 1;
        }
        assert!(store.arrived != drawn, "the preview never came back");
    }

    // A preview is an answer about one file at one moment. A file written
    // again under the window is a different file, and the answer made about
    // the old one must not be handed back for it.
    #[test]
    fn a_file_written_again_is_asked_for_again() {
        let dir = std::env::temp_dir().join(format!("sigha-hang-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch dir");
        let file = dir.join("one.txt");
        std::fs::write(&file, "first\n").expect("a file to preview");
        let path = file.to_string_lossy().into_owned();

        let mut store = PreviewStore::new();
        let drawn = store.arrived;
        assert!(matches!(
            store.get(path.clone(), "txt".to_string()),
            Preview::Loading
        ));
        wait_for_the_worker(&mut store, drawn);
        let first = store.get(path.clone(), "txt".to_string());
        assert!(
            matches!(&first, Preview::Text(l) if l.len() == 1),
            "the first answer is the file as it was"
        );

        std::fs::write(&file, "first\nsecond\n").expect("the file is written again");
        let again = store.get(path.clone(), "txt".to_string());
        assert!(
            matches!(again, Preview::Loading),
            "the answer about the old file is not handed back for the new one"
        );

        let drawn = store.arrived;
        wait_for_the_worker(&mut store, drawn);
        let after = store.get(path, "txt".to_string());
        assert!(
            matches!(&after, Preview::Text(l) if l.len() == 2),
            "the second answer is the file as it is now"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // The other direction, and the one that keeps the cache a cache: a file
    // nobody wrote to is asked about once, however many frames draw it.
    #[test]
    fn a_file_that_was_not_written_again_is_not_asked_for_twice() {
        let dir = std::env::temp_dir().join(format!("sigha-quiet-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch dir");
        let file = dir.join("still.txt");
        std::fs::write(&file, "one line\n").expect("a file to preview");
        let path = file.to_string_lossy().into_owned();

        let mut store = PreviewStore::new();
        let drawn = store.arrived;
        let _ = store.get(path.clone(), "txt".to_string());
        wait_for_the_worker(&mut store, drawn);
        let _ = store.get(path.clone(), "txt".to_string());
        let asked = store.requests;
        for _ in 0..5 {
            let _ = store.get(path.clone(), "txt".to_string());
        }
        assert_eq!(
            store.requests, asked,
            "a file nobody wrote to is not asked for again, however many frames draw it"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // A failed preview shows the sentence the table has for that kind of
    // failure, and under it the reason the loader gave: the file it is about
    // and what went wrong with it.
    #[test]
    fn a_failed_preview_names_the_file_and_keeps_the_reason() {
        let dir = std::env::temp_dir().join(format!("sigha-fail-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch dir");

        let missing = dir.join("gone.pdf");
        let path = missing.to_string_lossy().into_owned();
        let p = load_preview_inner(&path, "pdf");
        assert!(matches!(p, Preview::Error(Fail::Missing, _)));
        let note = fail_note(&p);
        assert!(!note.is_empty(), "a reason is shown under the sentence");
        let shown: String = note.iter().map(|(l, _, _)| l.as_str()).collect::<Vec<_>>().join("");
        assert!(shown.contains(&path), "the note names the file: {shown}");

        let fake = dir.join("not-a-picture.png");
        std::fs::write(&fake, b"this is text, not a picture").expect("a file");
        let fpath = fake.to_string_lossy().into_owned();
        let p = load_preview_inner(&fpath, "image");
        let note = fail_note(&p);
        assert!(!note.is_empty(), "a reason is shown under the sentence");
        let shown: String = note.iter().map(|(l, _, _)| l.as_str()).collect::<Vec<_>>().join("");
        // the reader names the file itself, so the note must not name it twice
        assert_eq!(
            shown.matches(&fpath).count(),
            1,
            "the file is named once: {shown}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn blank_page() -> Page {
        Page { rgba: std::sync::Arc::new(vec![0u8; 4]), w: 1, h: 1 }
    }

    // a document of twenty pages whose preview drew only the first twelve
    fn twelve_drawn_of_twenty() -> Preview {
        Preview::Pages {
            pages: (0..12).map(|_| blank_page()).collect(),
            unread: 0,
            total: 20,
        }
    }

    #[test]
    fn the_indicator_counts_the_document_not_the_pages_that_were_drawn() {
        let shown = page_indicator_for(
            crate::strings::Lang::En,
            &twelve_drawn_of_twenty(),
            1,
            |n| n.to_string(),
        );
        assert_eq!(
            shown.as_deref(),
            Some("1 of 20"),
            "the document has twenty pages even though twelve were drawn"
        );
    }

    #[test]
    fn a_preview_that_stops_short_says_how_many_pages_it_shows() {
        let note = pages_shown_note(
            crate::strings::Lang::En,
            &twelve_drawn_of_twenty(),
            |n| n.to_string(),
        );
        assert_eq!(note.as_deref(), Some("12 of 20 pages shown"));
    }

    #[test]
    fn the_note_speaks_the_window_language_and_shapes_its_own_digits() {
        let note = pages_shown_note(
            crate::strings::Lang::Ar,
            &twelve_drawn_of_twenty(),
            |n| crate::strings::num(crate::strings::Lang::Ar, n),
        )
        .expect("twelve of twenty pages is worth saying");
        assert!(
            note.contains("\u{645}\u{639}\u{631}\u{648}\u{636}"),
            "the sentence is the arabic one: {note}"
        );
        assert!(
            !note.chars().any(|c| c.is_ascii_digit()),
            "the numbers are shaped in the window's digits: {note}"
        );
    }

    #[test]
    fn a_document_that_fits_shows_no_note_and_one_page_shows_no_indicator() {
        let whole = Preview::Pages {
            pages: (0..12).map(|_| blank_page()).collect(),
            unread: 0,
            total: 12,
        };
        assert_eq!(
            pages_shown_note(crate::strings::Lang::En, &whole, |n| n.to_string()),
            None,
            "nothing is left out, so there is nothing to say"
        );
        let one = Preview::Pages { pages: vec![blank_page()], unread: 0, total: 1 };
        assert_eq!(
            page_indicator_for(crate::strings::Lang::En, &one, 1, |n| n.to_string()),
            None,
            "a single page needs no indicator"
        );
    }


    // The loop asks the store whether it owes a frame before it goes to
    // sleep. A preview that came back after the last frame has to be one of
    // the reasons, or the window sits on "Preparing the preview" until some
    // unrelated event arrives.
    #[test]
    fn a_preview_that_arrives_after_a_frame_asks_for_one_more() {
        let dir = std::env::temp_dir().join(format!("sigha-preview-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch dir");
        let file = dir.join("a.txt");
        std::fs::write(&file, "first line\nsecond line\n").expect("a file to preview");
        let path = file.to_string_lossy().into_owned();

        let mut store = PreviewStore::new();
        let drawn = store.arrived;
        assert!(
            matches!(store.get(path.clone(), "txt".to_string()), Preview::Loading),
            "the first read has nothing to give yet"
        );
        assert!(store.busy(drawn), "a request in flight keeps the loop awake");

        // wait for the worker without drawing, the way the loop does
        let mut waited = 0;
        while store.arrived == drawn && waited < 300 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            store.drain();
            waited += 1;
        }
        assert!(store.arrived != drawn, "the preview never came back");
        assert!(
            store.busy(drawn),
            "a preview that arrived after the frame must ask for another one"
        );

        let drawn = store.arrived;
        assert!(
            matches!(store.get(path, "txt".to_string()), Preview::Text(_)),
            "the frame that draws it gets the lines"
        );
        assert!(!store.busy(drawn), "once drawn, the store is quiet");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn a_taken_name_is_qualified_with_the_folder_it_came_from() {
        let p = |s: &str| std::path::PathBuf::from(s);
        assert_eq!(unique_name(&p("/a/notes.txt"), &[]), "notes.txt");
        let taken = vec!["notes.txt".to_string()];
        assert_eq!(unique_name(&p("/b/notes.txt"), &taken), "b/notes.txt");
        let taken = vec!["notes.txt".to_string(), "b/notes.txt".to_string()];
        assert_eq!(unique_name(&p("/c/notes.txt"), &taken), "c/notes.txt");
        // the same folder twice is still two files, so the name gets a number
        assert_eq!(unique_name(&p("/b/notes.txt"), &taken), "b/notes.txt (2)");
    }

    #[test]
    fn two_same_named_files_keep_their_own_rows_and_tabs() {
        let root = std::env::temp_dir().join(format!("sigha-name-test-{}", std::process::id()));
        let one = root.join("one");
        let two = root.join("two");
        std::fs::create_dir_all(&one).expect("a scratch dir");
        std::fs::create_dir_all(&two).expect("a scratch dir");
        let first = one.join("notes.txt");
        let second = two.join("notes.txt");
        std::fs::write(&first, "a\n").expect("a file");
        std::fs::write(&second, "bb\n").expect("a file");

        let mut d = Demo::assemble_with(
            None,
            false,
            Launch {
                plain: true,
                remembered: None,
                persist: false,
            },
        );
        let tabs_before = d.tabs.len();
        d.add_paths(&[first.clone(), second.clone()]);

        assert_eq!(d.files.len(), 2, "two files, two rows");
        assert_ne!(
            d.files[0].name, d.files[1].name,
            "two rows with one name share every lookup by name"
        );
        // each row still points at its own file, so the size it shows and the
        // preview it opens are its own
        assert!(d.files.iter().any(|f| f.path == first));
        assert!(d.files.iter().any(|f| f.path == second));
        let sizes: Vec<u64> = d
            .files
            .iter()
            .map(|f| std::fs::metadata(&f.path).expect("the file").len())
            .collect();
        assert_ne!(sizes[0], sizes[1], "the two files are not the same size");
        assert_eq!(
            d.tabs.len(),
            tabs_before + 2,
            "each file opens its own tab instead of sharing one"
        );
        for f in &d.files {
            assert!(
                d.tabs.contains(&f.name),
                "no tab named {:?}: the row and its tab disagree",
                f.name
            );
        }
    }
}

#[cfg(test)]
mod hit_id_tests {
    use super::*;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(
            &mut self,
            _key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    // The rail is on screen in every view, the settings rows are in the panel
    // beside it, and both are drawn in the settings view. Two widgets under one
    // id there means one of them answers a click meant for the other: the
    // language row carried the rail's search id, so choosing a language opened
    // the search view.
    // The convert panel's rows are numbered from ID_FLOAT_ROW0 + 1 up to
    // ID_FLOAT_ROW0 + FLOAT_ROW_CAP, and the picker is drawn over that panel.
    // A row that reaches a picker id is a row that answers the picker's click.
    #[test]
    fn the_pane_note_reaches_the_status_lines_parts() {
        // The pane writes the note while it paints, the store holds the preview, and
        // the status line reads it: three pieces and a wire, and this holds the wire.
        // A dashed drawing that spends the pass budget is the one that has something
        // to say.
        let mut s = String::from(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1018\n9\n$LTSCALE\n40\n0.01\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n1\n0\nLTYPE\n2\nDASHED\n70\n0\n3\n__ __\n72\n65\n73\n2\n40\n0.75\n49\n0.5\n49\n-0.25\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nA-DASH\n70\n0\n62\n1\n6\nDASHED\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
        );
        for _ in 0..200 {
            s += "0\nLINE\n8\nA-DASH\n10\n0\n20\n0\n11\n10\n21\n0\n";
        }
        s += "0\nENDSEC\n0\nEOF\n";
        let (drawing, _r) = fileconv::draw::dxf::read(s.as_bytes()).expect("the file reads");
        let drawing = std::sync::Arc::new(drawing);
        let note = std::sync::Arc::new(std::sync::Mutex::new(None));
        let pane = crate::cad::CadPane::new_noting(
            drawing.clone(),
            800.0,
            800.0,
            [1.0, 1.0, 1.0, 1.0],
            fileconv::draw::aci::Background::Light,
            note.clone(),
        );
        let _ = pane.commands(crate::tree::Size { w: 800.0, h: 800.0 });

        let d = Demo::new();
        let path = "probe.dxf".to_string();
        d.previews.borrow_mut().cache.insert(
            (path.clone(), "drawing".to_string()),
            (Preview::Cad { drawing, note }, 0, None),
        );
        let part = d.dash_note_part(&path).expect("the status line finds the note the pane wrote");
        assert!(part.0.contains("262144"), "{:?}", part);
        // A path with no drawing is not a note, and a drawing that said nothing is
        // not a note either: the status line stays quiet rather than inventing a line.
        assert!(d.dash_note_part("nothing.dxf").is_none());
        d.previews.borrow_mut().cache.insert(
            ("quiet.dxf".to_string(), "drawing".to_string()),
            (
                Preview::Cad {
                    drawing: std::sync::Arc::new(fileconv::draw::dxf::read(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").expect("an empty drawing reads").0),
                    note: std::sync::Arc::new(std::sync::Mutex::new(None)),
                },
                0,
                None,
            ),
        );
        assert!(d.dash_note_part("quiet.dxf").is_none());
    }

    #[test]
    fn the_convert_panels_rows_cannot_reach_the_pickers_ids() {
        let first = ID_FLOAT_ROW0 + 1;
        let last = ID_FLOAT_ROW0 + FLOAT_ROW_CAP;
        for id in [ID_PICKER, ID_PICK_FOOT] {
            assert!(
                !(first..=last).contains(&id),
                "a full convert panel numbers a row {id}, which is the picker's"
            );
        }
    }

    #[test]
    fn the_rails_search_id_is_gone_and_the_settings_row_is_in_the_content() {
        let mut d = Demo::new();
        d.view = VIEW_SETTINGS;
        let mut e = engine();
        let mut s = Sink;
        let _ = d.scene(&mut e, &mut s, (1280.0, 800.0), 1.0, 0);

        let search: Vec<(f32, f32, f32, f32)> = d
            .hits
            .iter()
            .filter(|(i, _)| *i == ID_ACT_SEARCH)
            .map(|(_, r)| *r)
            .collect();
        // The settings row and the search control are two different targets.
        // They used to sit in the same corner, so one drawing them on top of the
        // other would make the row unreachable without changing either id.
        for r in &search {
            assert_ne!(
                *r,
                d.hits
                    .iter()
                    .find(|(i, _)| *i == ID_PICKER_ROW_SETTING)
                    .map(|(_, r)| *r)
                    .unwrap_or((f32::NAN, 0.0, 0.0, 0.0)),
                "the settings row and the search control are the same target"
            );
        }

        let row: Vec<(f32, f32, f32, f32)> = d
            .hits
            .iter()
            .filter(|(i, _)| *i == ID_PICKER_ROW_SETTING)
            .map(|(_, r)| *r)
            .collect();
        assert_eq!(row.len(), 1, "the picker row is one hit: {row:?}");
        assert!(
            row[0].2 > 0.0 && row[0].3 > 0.0,
            "the picker row is at {row:?}, which is not a target at all"
        );
    }
}

#[cfg(test)]
mod rail_tests {
    use super::*;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    // A sink that hands back one texture for everything: the frame is built to
    // be measured, not drawn.
    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(
            &mut self,
            _key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    // Every state the window can be in with the rail on screen. The rail is a
    // column of the window, not a thing the rest of the layout arranges, so
    // none of these may change where it is.
    //
    // The list holds the thing that builds each state rather than built states,
    // so it is built once and every layout still gets a window of its own. A
    // window asked at a second size would be a window that had already drawn
    // once, and this test is about the layout, not about a frame after a frame.
    //
    // The name is here because the type is what the list is, not a shape to read
    // off the signature: a state's name and the thing that builds it.
    type StateList = Vec<(&'static str, fn() -> Demo)>;

    fn states() -> StateList {
        fn open_tab(d: &mut Demo, name: &str) {
            d.tabs.push(name.to_string());
            d.active = Some(name.to_string());
        }
        fn with_view(view: u8) -> Demo {
            let mut d = Demo::new();
            d.view = view;
            open_tab(&mut d, "a.pdf");
            d
        }
        vec![
            ("nothing_open", Demo::new),
            ("file_open", || {
                let mut d = Demo::new();
                open_tab(&mut d, "a.pdf");
                d
            }),
            ("long_name", || {
                let mut d = Demo::new();
                open_tab(
                    &mut d,
                    "a_very_long_file_name_that_keeps_going_0123456789abcdef.pdf",
                );
                d
            }),
            ("forty_tabs", || {
                let mut d = Demo::new();
                for i in 0..40 {
                    d.tabs.push(format!("f{i}.pdf"));
                }
                d.active = Some("f0.pdf".to_string());
                d
            }),
            ("files_view", || with_view(VIEW_TREE)),
            ("search_view", || with_view(VIEW_SEARCH)),
            ("conv_view", || with_view(VIEW_CONV)),
            ("settings_view", || with_view(VIEW_SETTINGS)),
            ("panel_hidden", || {
                let mut d = Demo::new();
                d.sidebar_hidden = true;
                d
            }),
            ("compact_floating", || {
                let mut d = Demo::new();
                d.compact = true;
                d
            }),
            ("compact_away", || {
                let mut d = Demo::new();
                d.compact = true;
                d.pointer = (600.0, 300.0);
                d
            }),
            ("narrow_panel", || {
                let mut d = Demo::new();
                d.sidebar_w_override = Some(220.0);
                d
            }),
        ]
    }

    // The sizes the window is asked about, and the two ends of that range, which
    // are the sizes every state is asked at.
    const SIZES: [(f32, f32); 5] = [
        (256.0, 600.0),
        (400.0, 600.0),
        (1024.0, 768.0),
        (1280.0, 800.0),
        (1920.0, 1080.0),
    ];
    const EDGE_SIZES: [(f32, f32); 2] = [(256.0, 600.0), (1920.0, 1080.0)];

    // The panel is a column of the window and it does not move. Its width is
    // the slot the content leaves for it, its edge is the window's edge, and
    // the content starts where the panel ends - at every window size and in
    // every state the window can be in.
    #[test]
    fn the_panel_is_the_windows_edge_column_whatever_the_window_is_showing() {
        // 29 layouts: each of the five sizes once with the panel in the layout,
        // then each of the twelve states at 256 and at 1920. The count is not 17
        // - the five sizes and the twelve states at 1920 alone - because the
        // narrow end is doing work the wide end cannot. A state that only breaks
        // when the content is squeezed, which is the floor at 256 wide that this
        // test was written for, passes at 1920. Sabotage R8 is that shape and it
        // survives the 17-layout loop.
        let states = states();
        let (panel_open_name, panel_open) = *states
            .iter()
            .find(|(name, _)| *name == "file_open")
            .expect("the list carries a state with the panel in the layout");
        let mut e = engine();
        let mut s = Sink;
        for size in SIZES {
            let mut d = panel_open();
            let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
            let (cx, _, cw, _) = d.content_rect.get();
            assert_eq!(
                cx + cw,
                size.0,
                "{panel_open_name} at {size:?}: the content does not end at the window's edge"
            );
        }
        for size in EDGE_SIZES {
            for (name, build) in states.iter() {
                let mut d = (*build)();
                let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
                let (cx, _, cw, _) = d.content_rect.get();
                assert_eq!(
                    cx + cw,
                    size.0,
                    "{name} at {size:?}: the content does not end at the window's edge"
                );
            }
        }
    }

    // The same rule, mirrored: when the interface runs right to left the panel
    // is the window's last column instead of its first, and the content starts
    // at the window's own edge.
    #[test]
    fn the_panel_is_the_windows_last_column_when_the_interface_runs_right_to_left() {
        // 27 layouts, the same shape as the edge column test: the three sizes
        // once with the panel in the layout, then every state at 256 and at
        // 1920. The 1280 size stays in the sweep because it is the one size
        // neither end of the range asks, and a defect can sit in the middle of
        // a range as easily as at its edge: sabotage R7 only breaks there.
        let states = states();
        let (panel_open_name, panel_open) = *states
            .iter()
            .find(|(name, _)| *name == "file_open")
            .expect("the list carries a state with the panel in the layout");
        let mut e = engine();
        let mut s = Sink;
        for size in [(256.0f32, 600.0f32), (1280.0, 800.0), (1920.0, 1080.0)] {
            let mut d = panel_open();
            d.ui_lang = crate::strings::Lang::Ar;
            let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
            assert_eq!(
                d.content_rect.get().0,
                0.0,
                "{panel_open_name} at {size:?}: the content does not start at the window's edge"
            );
        }
        for size in EDGE_SIZES {
            for (name, build) in states.iter() {
                let mut d = (*build)();
                d.ui_lang = crate::strings::Lang::Ar;
                let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
                assert_eq!(
                    d.content_rect.get().0,
                    0.0,
                    "{name} at {size:?}: the content does not start at the window's edge"
                );
            }
        }
    }
}

#[cfg(test)]
mod count_tests {
    use super::*;

    // The number in the label is a fact about the window, so it is counted from
    // the list the panel draws and not from a second tally that could drift.
    #[test]
    fn the_label_counts_the_open_documents() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx", "c.png"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
            d.tabs.push(name.to_string());
        }
        assert_eq!(d.open_count(), 3, "three files are open");
        d.close_tab(2);
        assert_eq!(d.open_count(), 2, "closing one leaves two");
        d.close_tab(1);
        assert_eq!(d.open_count(), 1, "closing another leaves one");
    }
}

#[cfg(test)]
mod paint_tests {
    use super::*;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    // A sink that hands back one texture for everything. The harness is here to
    // see which commands the window emits, not to draw them.
    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(
            &mut self,
            _key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    // The rail is gone: search and the folder were removed rather than moved,
    // so the window has no icon column of its own and the panel is the edge.
    #[test]
    fn the_window_has_no_rail_column() {
        let mut d = Demo::new();
        let mut e = engine();
        let mut s = Sink;
        let size = (1440.0f32, 900.0f32);
        let (cmds, _) = d.scene(&mut e, &mut s, size, 1.0, 0);
        // The rail's icons were masks of the path geometry. The window draws no
        // masks at all now: the panel is a column of the window and the bar has
        // its own mark, and neither is a strip of activity icons.
        let masks = cmds
            .iter()
            .filter(|c| matches!(c, Cmd::Image { w, h, .. }
                if (*w - 18.0).abs() < 0.01 && (*h - 18.0).abs() < 0.01))
            .count();
        assert_eq!(masks, 0, "the window still draws rail icon masks");
    }

    // The panel used to return early from the scene, so the window behind it was
    // never built. That is invisible while the panel appears and disappears
    // instantly and it is the whole problem the moment it has to be seen
    // leaving, so the test asks for both: the window's own drawing and the
    // panel's, in that order.
    #[test]
    fn the_panel_is_drawn_over_the_window_and_not_instead_of_it() {
        let mut d = Demo::new();
        d.browser_active = true;
        let mut e = engine();
        let mut s = Sink;
        let (cmds, _) = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);
        let behind = cmds.iter().position(|c| matches!(c, Cmd::Rect { x, y, w, h, .. }
                if *x == 0.0 && *y == 0.0 && *w == 1440.0 && (*h - BAR_H).abs() < 0.01));
        let scrim = cmds.iter().position(|c| matches!(c, Cmd::Rect { x, y, w, h, color }
                if *x == 0.0 && *y == 0.0 && *w == 1440.0 && *h == 900.0 && (color[3] - 0.65).abs() < 1e-6));
        assert!(behind.is_some(), "the window behind the panel was not drawn");
        assert!(scrim.is_some(), "the panel did not draw its scrim");
        assert!(behind.unwrap() < scrim.unwrap(), "the panel has to be on top");
    }

    // The bar is drawn over the top of the window and the content is laid out
    // below it. A press in that strip belongs to the window: it must not fall
    // through to whatever the content has there, which at the top left is the
    // rail. A bar laid over the content without that rule is the defect the
    // panel had, one layer up.
    #[test]
    fn a_press_in_the_top_strip_is_the_bars_and_not_the_contents() {
        let mut d = Demo::new();
        let mut e = engine();
        let mut s = Sink;
        let size = (1440.0f32, 900.0f32);
        let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
        assert_eq!(d.hit_at(10.0, 5.0), Some(ID_BAR), "the strip is the bar");
        assert_ne!(
            d.hit_at(10.0, 5.0),
            Some(ID_ACTION),
            "the rail is not under the bar"
        );
        d.handle(&Event::PointerDown {
            x: 10.0,
            y: 5.0,
            button: MouseButton::Left,
        });
        assert_eq!(
            d.pressed, None,
            "a press on the bar is not a press on the content"
        );
    }

    // The window's controls are three rectangles, right to left: close at the
    // edge, then maximise, then minimise, and the settings button a step in from
    // them. One rectangle for the three would close the window from anywhere on
    // the right of the bar.
    #[test]
    fn the_window_controls_are_three_hit_targets_of_their_own() {
        let mut d = Demo::new();
        let mut e = engine();
        let mut s = Sink;
        let size = (1440.0f32, 900.0f32);
        let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
        let y = BAR_H * 0.5;
        let ids: Vec<Option<u64>> = (0..3)
            .map(|i| d.hit_at(size.0 - 4.0 - BAR_H * (i as f32 + 0.5), y))
            .collect();
        assert_eq!(
            ids,
            vec![Some(ID_BAR_CLOSE), Some(ID_BAR_MAX), Some(ID_BAR_MIN)],
            "close, maximise and minimise are three targets, right to left"
        );
        assert_eq!(
            d.hit_at(size.0 - 4.0 - BAR_H * 3.0 - 8.0 - BAR_H * 0.5, y),
            Some(ID_BAR),
            "the settings is in the sidebar now, not a fourth target in the bar"
        );
    }

    // A press on a control asks the window for that action, and the app holds the
    // request until the run loop takes it: the app has no handle to the window,
    // so nothing else can carry it out, and a request that stays behind would be
    // an action taken twice.
    // The whole way a press on the close button travels, from the pointer event
    // the loop feeds in to the answer the loop gives it. The press used to be
    // recorded and never read, so the window stayed open; the two ends are
    // pinned here, and the run that proves the loop reads them is the one that
    // clicks the button on a live window.
    #[test]
    fn a_press_on_the_close_button_ends_the_run() {
        let mut d = Demo::new();
        let mut e = engine();
        let mut s = Sink;
        let size = (1440.0f32, 900.0f32);
        let _ = d.scene(&mut e, &mut s, size, 1.0, 0);
        let x = size.0 - 4.0 - BAR_H * 0.5;
        let y = BAR_H * 0.5;
        d.handle(&Event::PointerMove { x, y });
        d.handle(&Event::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        });
        d.handle(&Event::PointerUp {
            x,
            y,
            button: MouseButton::Left,
        });
        assert_eq!(
            d.take_win_action(),
            Some(WinAction::Close),
            "a press at the close button's own place asks the window to close"
        );
        assert!(
            crate::window::leaves_now(Some("the bar's close button was pressed")),
            "the loop stops for a reason a press left behind"
        );
        assert!(
            !crate::window::leaves_now(None),
            "and keeps running when nothing asked it to stop"
        );
    }

    #[test]
    fn the_bar_records_what_the_window_should_do() {
        let mut d = Demo::new();
        d.click(ID_BAR_CLOSE);
        assert_eq!(d.take_win_action(), Some(WinAction::Close));
        assert_eq!(d.take_win_action(), None, "a request is taken once");
        d.click(ID_BAR_MIN);
        assert_eq!(d.take_win_action(), Some(WinAction::Minimize));
        d.click(ID_BAR_MAX);
        assert_eq!(d.take_win_action(), Some(WinAction::Maximize));
    }
}

#[cfg(test)]
mod open_files_tests {
    use super::*;

    /// The header count and the rows come from one list, so the panel cannot
    /// say one number and draw another. This fails if a filter comes back into
    /// the row loop without the header, or into the header without the rows.
    #[test]
    fn the_open_files_label_counts_the_rows_the_panel_shows() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx", "c.png"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        assert!(!d.files.is_empty(), "the fixture has to reach the panel");
        let rows = d.open_files_rows();
        assert_eq!(
            rows.len(),
            d.files.len(),
            "with no filter, every open file is a row"
        );
        assert_eq!(
            d.open_count(),
            rows.len(),
            "the badge counts the rows the panel shows"
        );
    }
}

#[cfg(test)]
mod open_files_shot {
    use super::*;

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(crate::text::Fonts {
            mono: None,
            arabic: crate::text::Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: crate::text::Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    /// The open files panel as it now opens from the magnifier: the panel with
    /// the files in it and the count in its header, drawn by the window's own
    /// paint code into a buffer rather than onto a display.
    #[test]
    #[ignore = "writes the open files panel sheet; run with --ignored when you want one"]
    fn write_the_open_files_panel() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx", "c.png"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/rail-panel.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("sheet written");
    }

    /// The same panel in the ordinary view, not the search view. The bar has one
    /// label in every view now, so this is the sheet that proves the name a
    /// person actually sees is the name of the thing the panel holds.
    #[test]
    #[ignore = "writes the open files panel in the ordinary view; run with --ignored when you want one"]
    fn write_the_open_files_panel_in_the_ordinary_view() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx", "c.png"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        // The bar hides itself until it is wanted, so the sheet has to ask for
        // it by width: the label lives in the bar, not in the rail.
        d.sidebar_w_override = Some(240.0);
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/rail-panel-ordinary.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("sheet written");
    }

    /// The same window with nothing selected, so the selected row can be judged
    /// against the state it has to be told apart from.
    #[test]
    #[ignore = "writes the unselected row frame; run with --ignored when you want one"]
    fn write_the_unselected_row_frame() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        d.active = Some("a.pdf".to_string());
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/row-unselected.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The theme panel over the window with the accent the tree ships: the state
    /// a new install is in, before anyone has chosen a swatch.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_theme_panel_frame() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        d.selected = vec![0];
        d.active = Some("a.pdf".to_string());
        d.theme_open = true;
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/theme-panel.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// Two files open with one selected in the sidebar list and nothing over the
    /// window, so a selected row's label can be looked at at its own contrast
    /// instead of through a scrim.
    #[test]
    #[ignore = "writes the selected row frame; run with --ignored when you want one"]
    fn write_the_selected_row_frame() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        d.selected = vec![0];
        d.active = Some("a.pdf".to_string());
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/selected-row.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The bar at rest in compact mode: a strip the height of the collapse, with
    /// the content starting right under it and no window controls drawn.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_compact_bar_at_rest() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        d.selected = vec![0];
        d.active = Some("a.pdf".to_string());
        d.compact = true;
        d.set_bar_up(false);
        d.pointer = (4.0, 400.0);
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/compact-rest.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The same window with the bar brought back: the full bar, the name, the
    /// open file and the window controls, over the content it just gave back.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_compact_bar_revealed() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.view = VIEW_SEARCH;
        d.selected = vec![0];
        d.active = Some("a.pdf".to_string());
        d.compact = true;
        d.set_bar_up(true);
        d.pointer = (4.0, 400.0);
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/compact-revealed.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }
}


#[cfg(test)]
mod picker_shot {
    use super::*;

    /// The panel open with no folder: the state the owner photographed, with the
    /// list holding the one start tab and nothing else.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_start_screen_panel_open() {
        let mut d = Demo::new();
        d.active = Some(START_TAB.to_string());
        d.sidebar_hidden = false;
        let rows = d.tabs.iter().filter(|t| t.as_str() == START_TAB).count();
        assert_eq!(rows, 1, "the start document is one tab: {rows}");
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1280, 720);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1280.0, 720.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1280, 720, px).expect("a full buffer");
        let path = "/downloads/shots/start-panel-open.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The narrow window: 256x600 with the settings panel open, the size where
    /// the panel used to be wider than the window it sits in.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_narrow_window() {
        let mut d = Demo::new();
        d.view = VIEW_SETTINGS;
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(256, 600);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (256.0, 600.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(256, 600, px).expect("a full buffer");
        let path = "/downloads/shots/narrow-256.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The start screen and the frame around it at 1280x720, the size the brief
    /// is judged at.
    #[test]
    #[ignore = "writes the theme panel frame; run with --ignored when you want one"]
    fn write_the_start_screen() {
        let mut d = Demo::new();
        d.active = Some(START_TAB.to_string());
        let start_rows = d.tabs.iter().filter(|t| t.as_str() == START_TAB).count();
        assert_eq!(start_rows, 1, "the start document is one tab: {start_rows}");
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1280, 720);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1280.0, 720.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1280, 720, px).expect("a full buffer");
        let path = "/downloads/shots/start-after.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(crate::text::Fonts {
            mono: None,
            arabic: crate::text::Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: crate::text::Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    /// The convert panel over the same window, so the panel that used to have
    /// its own frame can be judged against the picker's frame rather than in
    /// isolation.
    #[test]
    #[ignore = "writes the convert panel frame; run with --ignored when you want one"]
    fn write_the_convert_frame() {
        let mut d = Demo::new();
        for name in ["a.pdf", "b.docx", "c.png", "d.mp4"] {
            let p = std::path::PathBuf::from(name);
            d.files.push(FileEntry::new(&p, &[]));
        }
        d.selected = vec![0];
        d.float_open = Some(0);
        d.float_scroll = 0.0;
        let mut e = engine();
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
        let px = gfx
            .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
            .expect("a frame");
        let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
        let path = "/downloads/shots/convert-panel.png";
        let _ = std::fs::remove_file(path);
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), path).expect("frame written");
    }

    /// The picker in its three states: the file pick over a window that has
    /// files in it, the folder pick with the action that makes a folder, and the
    /// list scrolled away from its first row. Drawn by the window's own paint
    /// code into a buffer, not onto a display.
    #[test]
    #[ignore = "writes the picker frame; run with --ignored when you want one"]
    fn write_the_picker_frames() {
        for (name, mode, many, scrolled) in [
            ("picker-files.png", crate::browser::Mode::Files, 6usize, false),
            ("picker-folders.png", crate::browser::Mode::Folders, 0, false),
            ("picker-scrolled.png", crate::browser::Mode::Files, 24, true),
        ] {
            let dir =
                std::env::temp_dir().join(format!("sigha-picker-shot-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("a scratch dir");
            if many == 0 {
                for d in ["alpha", "beta", "gamma"] {
                    std::fs::create_dir_all(dir.join(d)).expect("a folder");
                }
            } else {
                for i in 0..many {
                    std::fs::write(dir.join(format!("file-{i:02}.txt")), b"x").expect("a file");
                }
            }
            let mut d = Demo::new();
            for n in ["a.pdf", "b.docx", "c.png", "d.mp4"] {
                let p = std::path::PathBuf::from(n);
                d.files.push(FileEntry::new(&p, &[]));
            }
            d.browser.mode = mode;
            d.browser.open(&dir);
            d.browser_active = true;
            let mut e = engine();
            let mut gfx = crate::gfx_cpu::CpuBackend::headless(1440, 900);
            let (mut cmds, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
            if scrolled {
                d.scroll_picker(-4.0 * PICK_ROW_STEP);
                let (c, _) = d.scene(&mut e, &mut gfx, (1440.0, 900.0), 1.0, 0);
                cmds = c;
            }
            let px = gfx
                .render_offscreen_with_threads(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None)
                .expect("a frame");
            let img = fileconv::pix::Rgba8::from_raw(1440, 900, px).expect("a full buffer");
            let path = format!("/downloads/shots/{name}");
            let _ = std::fs::remove_file(&path);
            fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(img), &path).expect("frame written");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod overlay_hit_tests {
    use super::{hit_in, overlay_hits, ID_BACK};

    const PANEL: u64 = 1961;
    const ROW: u64 = 9001;
    const WINDOW: u64 = 42;

    fn table() -> Vec<(u64, (f32, f32, f32, f32))> {
        let base = vec![(WINDOW, (0.0, 0.0, 800.0, 600.0))];
        let rows = vec![
            (PANEL, (200.0, 150.0, 400.0, 300.0)),
            (ROW, (220.0, 200.0, 360.0, 24.0)),
        ];
        overlay_hits(base, rows, (800.0, 600.0))
    }

    #[test]
    fn a_row_takes_the_press() {
        assert_eq!(hit_in(&table(), 300.0, 210.0), Some(ROW));
    }

    #[test]
    fn the_panel_takes_the_press_where_the_window_is_behind_it() {
        assert_eq!(hit_in(&table(), 300.0, 400.0), Some(PANEL));
    }

    #[test]
    fn the_panel_takes_the_press_between_its_rows() {
        assert_eq!(hit_in(&table(), 300.0, 300.0), Some(PANEL));
    }

    #[test]
    fn the_scrim_takes_what_the_panel_does_not() {
        assert_eq!(hit_in(&table(), 50.0, 50.0), Some(ID_BACK));
    }
}

#[cfg(test)]
mod float_hit_tests {
    use super::{float_hits, hit_in, ID_BACK};

    const MENU: u64 = 1915;
    const ROW: u64 = 1930;
    const WINDOW: u64 = 42;

    fn table() -> Vec<(u64, (f32, f32, f32, f32))> {
        let base = vec![(WINDOW, (0.0, 0.0, 800.0, 600.0))];
        let rows = vec![
            (MENU, (250.0, 200.0, 300.0, 220.0)),
            (ROW, (270.0, 260.0, 260.0, 24.0)),
        ];
        float_hits(base, rows, (800.0, 600.0))
    }

    #[test]
    fn a_float_row_takes_the_press() {
        assert_eq!(hit_in(&table(), 300.0, 270.0), Some(ROW));
    }

    #[test]
    fn the_float_body_takes_the_press_where_the_window_is_behind_it() {
        assert_eq!(hit_in(&table(), 300.0, 380.0), Some(MENU));
    }

    #[test]
    fn the_float_body_takes_the_press_between_its_rows() {
        assert_eq!(hit_in(&table(), 300.0, 320.0), Some(MENU));
    }

    #[test]
    fn the_scrim_takes_what_the_float_does_not() {
        assert_eq!(hit_in(&table(), 50.0, 50.0), Some(ID_BACK));
    }
}

#[cfg(test)]
mod start_screen_tests {
    use super::*;

    fn in_list(d: &mut Demo, p: &std::path::Path) {
        let e = d.entry(p);
        d.files.insert(0, e);
    }

    // The four actions are four destinations, and the picker is told which one
    // before it opens. One picker with an intent, not four copies of a picker.
    #[test]
    fn the_four_actions_ask_the_picker_for_four_things() {
        let mut d = Demo::new();
        d.click(ID_START0);
        assert_eq!(d.pick_intent, PickIntent::View, "open file views the file");
        assert!(d.browser_active, "and it opens the one picker");
        assert_eq!(d.browser.mode, crate::browser::Mode::Files);

        d.click(ID_START0 + 1);
        assert_eq!(d.browser.mode, crate::browser::Mode::Folders, "open folder picks a folder");

        d.click(ID_START0 + 2);
        assert_eq!(d.pick_intent, PickIntent::Convert, "convert carries its intent to the pick");
        assert_eq!(d.browser.mode, crate::browser::Mode::Files);

        d.click(ID_START0 + 3);
        assert_eq!(d.pick_intent, PickIntent::Edit, "edit carries its intent to the pick");
    }

    // A recent is named with the folder above it, so two files that share a
    // name are still told apart in a row that shows only the label.
    #[test]
    fn a_recent_is_named_with_the_folder_that_tells_it_apart() {
        let a = std::path::Path::new("/home/me/work/report.docx");
        let b = std::path::Path::new("/home/me/2025/report.docx");
        assert_eq!(recent_label(a), "report.docx  \u{00b7}  work");
        assert_eq!(recent_label(b), "report.docx  \u{00b7}  2025");
        assert_ne!(recent_label(a), recent_label(b));
    }

    // A docx, written the way the window would write one: the three parts a
    // WordprocessingML package needs and nothing else.
    fn write_docx(path: &std::path::Path, body: &str) {
        const CT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
        const RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
        );
        let bytes = fileconv::formats::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", doc.as_bytes()),
        ])
        .unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    // Edit is only real where an editor exists. A docx opens in place, with the
    // document itself as the editor; anything else opens in view mode and
    // carries the list's own "not available" line instead of an editor that
    // cannot edit.
    #[test]
    fn edit_is_real_for_docx_and_says_so_for_anything_else() {
        let dir = std::env::temp_dir().join(format!("sigha-edit-intent-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let docx = dir.join("a.docx");
        let other = dir.join("b.txt");
        write_docx(&docx, "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        std::fs::write(&other, b"text").unwrap();

        let mut d = Demo::new();
        in_list(&mut d, &docx);
        d.begin_edit(&docx);
        let i = d.files.iter().position(|f| f.path == docx).expect("the docx is in the list");
        assert!(d.files[i].editing, "a docx enters edit mode");
        let view = d.docx_view.as_ref().expect("and the document itself is the editor");
        assert_eq!(view.text(), "alpha", "the editor holds the document's own text");
        assert_eq!(d.edit_view().as_ref().map(|v| v.path().to_string()), Some(docx.to_string_lossy().into_owned()), "and it is the surface that has the keyboard");

        in_list(&mut d, &other);
        d.begin_edit(&other);
        let j = d.files.iter().position(|f| f.path == other).expect("the text file is in the list");
        assert!(!d.files[j].editing, "no editor for the format means no edit mode");
        assert!(d.files[j].no_editor, "and the row carries the line that says so");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // A keystroke in the document is a change to the document. This is the
    // whole point of the surface, so it is checked through the window's own
    // handle rather than by calling the model: the key has to reach the editor
    // from the window, and Ctrl+S has to write the file.
    #[test]
    fn a_key_typed_in_the_document_reaches_the_model_and_ctrl_s_writes_it() {
        let dir = std::env::temp_dir().join(format!("sigha-edit-keys-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let docx = dir.join("keys.docx");
        write_docx(&docx, "<w:p><w:r><w:t>alpha</w:t></w:r></w:p><w:p><w:r><w:t>beta</w:t></w:r></w:p>");
        let path = docx.to_string_lossy().into_owned();

        let mut d = Demo::new();
        in_list(&mut d, &docx);
        d.begin_edit(&docx);
        d.handle(&Event::Text('X'));
        let view = d.docx_view.as_ref().expect("the editor is open");
        assert_eq!(view.text(), "Xalpha\nbeta", "the letter landed where the caret was");
        assert_eq!(view.caret(), fileconv::docx_edit::Pos { para: 0, char_off: 1 });
        assert!(view.dirty(), "and the document knows it is not written yet");

        d.ctrl = true;
        d.handle(&Event::Text('s'));
        d.ctrl = false;
        assert!(!d.docx_view.as_ref().expect("still open").dirty(), "Ctrl+S wrote the document");
        let on_disk = fileconv::docx_edit::paragraph_text(&path, 0).expect("the file still reads");
        assert_eq!(on_disk, "Xalpha", "and what is on disk is what was typed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // Escape leaves the document without writing it, and the text that was
    // typed is still there when the editor is opened again: leaving a document
    // is not the same as throwing the edit away.
    #[test]
    fn escape_leaves_the_document_and_keeps_what_was_typed() {
        let dir = std::env::temp_dir().join(format!("sigha-edit-escape-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let docx = dir.join("esc.docx");
        write_docx(&docx, "<w:p><w:r><w:t>alpha</w:t></w:r></w:p>");
        let path = docx.to_string_lossy().into_owned();

        let mut d = Demo::new();
        in_list(&mut d, &docx);
        d.begin_edit(&docx);
        d.handle(&Event::Text('Y'));
        d.handle(&Event::Key { key: Key::Escape, pressed: true });
        assert!(d.edit_view().is_none(), "the keyboard is back with the window");
        assert_eq!(fileconv::docx_edit::paragraph_text(&path, 0).unwrap(), "alpha", "and nothing was written behind the person's back");

        d.begin_edit(&docx);
        let view = d.docx_view.as_ref().expect("the editor is open again");
        assert_eq!(view.text(), "Yalpha", "the unsaved edit is still there");
        assert!(view.dirty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    // A pick lands on the action that asked for it: convert switches to the
    // convert view, and the intent is spent so the next pick is a plain one.
    #[test]
    fn a_convert_pick_lands_in_the_convert_view_and_spends_its_intent() {
        let dir = std::env::temp_dir().join(format!("sigha-pick-intent-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let a = dir.join("a.txt");
        std::fs::write(&a, b"text").unwrap();

        let mut d = Demo::new();
        d.pick_intent = PickIntent::Convert;
        d.add_paths(std::slice::from_ref(&a));
        assert_eq!(d.view, VIEW_CONV, "the convert action ends in the convert view");
        assert_eq!(d.pick_intent, PickIntent::View, "the intent is spent by the pick it belonged to");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod icon_sheet_tests {
    use super::*;

    // The specimen sheet is a developer surface, and the one thing worth
    // pinning is that the seed reaches it: a sheet nobody can open is a sheet
    // that gets judged from memory.
    #[test]
    fn the_uicons_seed_builds_the_icon_sheet() {
        let d = Demo::assemble(Some("uicons".to_string()), false);
        assert!(d.ui_icon_sheet, "the seed selects the sheet");
        let plain = Demo::assemble(Some(String::new()), false);
        assert!(!plain.ui_icon_sheet, "and nothing else does");
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    // The divider follows the pointer while it is held. The rect is supplied
    // rather than laid out, because the point here is the arithmetic and the
    // wiring from a pointer move to the ratio, not the layout that produced the
    // rect: a ratio that never moves is a divider that does not drag.
    #[test]
    fn the_divider_follows_the_pointer_while_it_is_held() {
        let mut d = Demo::assemble(Some("split".to_string()), false);
        assert!(d.split, "the seed leaves the window split");
        assert_eq!(d.split_ratio, 0.5, "and the panes start at half");
        d.content_rect.set((300.0, 40.0, 900.0, 700.0));
        d.divider_drag = true;
        let x = 300.0 + (900.0 - 8.0) * 0.35;
        d.handle(&Event::PointerMove { x, y: 400.0 });
        assert!(
            (d.split_ratio - 0.35).abs() < 0.01,
            "the divider sits where the pointer is, not at half: {}",
            d.split_ratio
        );
        d.handle(&Event::PointerUp { x, y: 400.0, button: MouseButton::Left });
        assert!(!d.divider_drag, "releasing ends the drag");
        d.handle(&Event::PointerMove { x: 400.0, y: 400.0 });
        assert!((d.split_ratio - 0.35).abs() < 0.01, "and the ratio stays put afterwards");
    }

    // A tab chosen while the second pane has focus goes into that pane, which is
    // the only thing focus decides here. Everything that acts on "the file"
    // still acts on the selected row or the document in the first pane, so a
    // conversion does not follow the focus.
    #[test]
    fn choosing_a_tab_with_the_second_pane_focused_fills_that_pane() {
        let mut d = Demo::assemble(Some("split".to_string()), false);
        assert_eq!(d.focus_pane, 1, "the seed focuses the second pane");
        let other = d.tabs.iter().find(|t| Some(t.as_str()) != d.active.as_deref()).cloned();
        let Some(other) = other else { return };
        d.activate_tab(&other);
        assert_eq!(d.pane_b.as_deref(), Some(other.as_str()), "the second pane takes the tab");
    }
}

#[cfg(test)]
mod subject_tests {
    use super::*;

    // With the split on, the pane with the focus is the subject. Before this,
    // subject_file() read the active tab whatever pane had the focus, so an
    // action taken from the second pane acted on the first pane's document.
    #[test]
    fn the_focused_pane_is_the_document_an_action_acts_on() {
        let mut d = Demo::assemble(Some("split".to_string()), false);
        let a = d.active.clone().expect("the first pane has a document");
        let b = d.pane_b.clone().expect("the second pane has a document");
        assert_ne!(a, b, "the seed puts two different documents in the panes");

        d.focus_pane = 1;
        assert_eq!(d.subject_tab(), Some(b.as_str()), "focus in the second pane makes its document the subject");
        d.focus_pane = 0;
        assert_eq!(d.subject_tab(), Some(a.as_str()), "and the first pane takes it back");

        // An explicit selection still wins over the pane: a row the person
        // picked is a stronger statement of intent than which pane has focus.
        d.selected = vec![0];
        d.focus_pane = 1;
        assert_eq!(d.subject_file(), Some(0));
    }
}

#[cfg(test)]
mod split_keeps_its_documents {
    use super::*;

    // Two panes showing one document is not a split, and the way to get there
    // is to choose the other pane's tab. A pane keeps what it has instead.
    #[test]
    fn a_pane_refuses_the_document_the_other_pane_already_shows() {
        let mut d = Demo::assemble(Some("split".to_string()), false);
        let a = d.active.clone().expect("first pane");
        let b = d.pane_b.clone().expect("second pane");

        d.focus_pane = 1;
        d.activate_tab(&a);
        assert_eq!(d.pane_b.as_deref(), Some(b.as_str()), "the second pane keeps its own document");

        d.focus_pane = 0;
        d.activate_tab(&b);
        assert_eq!(d.active.as_deref(), Some(a.as_str()), "and the first pane keeps its own");
    }
}

#[cfg(test)]
mod picker_panel_tests {
    use super::*;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    // A sink that hands back one texture for everything: the frame is built to
    // be measured, not drawn.
    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(
            &mut self,
            _key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-pick-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch dir");
        dir
    }

    fn open_on(dir: &std::path::Path) -> Demo {
        let mut d = Demo::new();
        d.browser.open(dir);
        d.browser_active = true;
        d
    }

    /// The panel has to be closable with the mouse. The close in the header and
    /// a press on the scrim both end in the same close the Esc key uses, and
    /// neither did before: there was no close at all, and the scrim's press went
    /// to the context menu.
    #[test]
    fn the_panel_closes_from_its_x_and_from_the_scrim() {
        let mut d = Demo::new();
        d.browser_active = true;
        let mut e = engine();
        let mut s = Sink;
        let _ = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);

        let close = d
            .hits
            .iter()
            .filter(|(i, _)| *i == ID_PICK_CLOSE)
            .map(|(_, r)| *r)
            .collect::<Vec<_>>();
        assert_eq!(close.len(), 1, "the header draws one close, not {}: {close:?}", close.len());
        assert!(close[0].2 > 0.0 && close[0].3 > 0.0, "the close has no area: {:?}", close[0]);

        d.click(ID_PICK_CLOSE);
        assert!(!d.browser_active, "the close does not close the panel");

        d.browser_active = true;
        let _ = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);
        assert_eq!(
            d.hit_at(4.0, 4.0),
            Some(ID_BACK),
            "the corner of the window is not the scrim while the panel is up"
        );
        d.click(ID_BACK);
        assert!(!d.browser_active, "a press on the scrim does not close the panel");
    }

    /// The list scrolls. The wheel over it moves the view, the content height
    /// counts the gap under each row, and the keyboard keeps the row it is on
    /// inside the view. All three were missing: the offset was written as 0.0,
    /// the wheel did not know the list, and the height counted rows alone.
    #[test]
    fn the_picker_list_scrolls_to_its_last_row() {
        let dir = scratch("scroll");
        for i in 0..20 {
            std::fs::write(dir.join(format!("f{i:02}.txt")), b"x").expect("a file");
        }
        let mut d = open_on(&dir);
        let mut e = engine();
        let mut s = Sink;
        let _ = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);

        assert_eq!(d.picker_order().len(), 20, "the fixture has to reach the list");
        assert_eq!(
            d.picker_content_h(),
            PICK_ROW_STEP * 20.0 - (PICK_ROW_STEP - PICK_ROW_H),
            "the content height has to count the gap under every row but the last"
        );
        let max = d.picker_max_scroll();
        assert!(max > 0.0, "twenty rows have to be more than the view: max scroll is {max}");

        let list = d.hit_rect(ID_BROWSE_LIST).expect("the panel draws a list");
        d.pointer = (list.0 + 8.0, list.1 + 8.0);
        d.handle(&Event::Scroll { dx: 0.0, dy: -3.0 });
        assert!(d.pick_scroll.get() > 0.0, "the wheel over the list does not move it");

        d.pick_scroll.set(0.0);
        d.browser.cursor = d.picker_order()[19];
        d.follow_picker_cursor();
        assert!(
            d.pick_scroll.get() + d.pick_view.get() >= d.picker_content_h() - 0.01,
            "the last row is not reachable: offset {} plus view {} against content {}",
            d.pick_scroll.get(),
            d.pick_view.get(),
            d.picker_content_h()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The header is as tall as what it draws, so the hairline sits on the list
    /// instead of 11 px above it. The box reserved 76 for 65 px of rows.
    #[test]
    fn the_picker_header_is_as_tall_as_what_it_draws() {
        assert_eq!(
            PICK_HEAD,
            24.0 + 6.0 + 28.0 + 6.0 + 1.0,
            "the header box is not the two rows, the two gaps and the hairline"
        );
        let dir = scratch("head");
        std::fs::write(dir.join("a.txt"), b"x").expect("a file");
        let mut d = open_on(&dir);
        let mut e = engine();
        let mut s = Sink;
        let _ = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);
        let panel = d.hit_rect(ID_PICKER).expect("the panel");
        let list = d.hit_rect(ID_BROWSE_LIST).expect("the list");
        assert_eq!(
            list.1 - panel.1,
            PICK_PAD + PICK_HEAD,
            "the list does not start where the header ends: panel {panel:?}, list {list:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The panel says what the pick is for, and both keys it prints carry a word
    /// for what they do. It used to say "Open files" for an open, a convert and
    /// an edit, and print two bare key caps.
    #[test]
    fn the_panel_says_what_it_is_for_and_what_its_buttons_do() {
        let mut d = Demo::new();
        assert_eq!(d.picker_title(), d.t().open_files, "a plain pick is the open");
        assert_eq!(d.picker_primary_word(), d.t().add_word, "and its button adds");

        d.pick_intent = PickIntent::Convert;
        assert_eq!(d.picker_title(), d.t().convert_word, "a convert pick says convert");
        d.pick_intent = PickIntent::Edit;
        assert_eq!(d.picker_title(), d.t().edit_word, "an edit pick says edit");

        assert!(
            !d.picker_primary_shown(),
            "a file opens on the click that picks it, so the footer offers no second press"
        );

        d.browser.mode = crate::browser::Mode::Folders;
        assert_eq!(d.picker_title(), d.t().open_folder, "the folder pick says folder");
        assert!(
            d.picker_primary_shown(),
            "a folder is chosen with a control, since a click on it enters it"
        );
        assert_eq!(d.picker_primary_word(), d.t().open_folder, "and its button opens");

        let buttons = d.picker_buttons();
        assert_eq!(buttons[0].0, d.t().cancel_word, "the way out is the cancel word");
        assert_eq!(buttons[0].1, ID_PICK_CANCEL, "and it closes");
        assert_eq!(buttons[1].0, d.t().open_folder, "the action says what it does");
        assert_eq!(buttons[1].1, ID_BROWSE_ADD, "and it opens the folder");
    }

    /// Ctrl+comma opens the theme panel, Escape closes it, and a comma on its
    /// own does nothing. The binding follows the character, so the test sends
    /// text rather than a key name.
    #[test]
    fn ctrl_comma_opens_the_theme_panel_and_escape_closes_it() {
        let mut d = Demo::new();
        assert!(!d.theme_open, "the panel starts closed");
        d.handle(&Event::Modifiers {
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
        });
        d.handle(&Event::Text(','));
        assert!(!d.theme_open, "a comma without ctrl must not open the panel");
        d.handle(&Event::Modifiers {
            ctrl: true,
            shift: false,
            alt: false,
            logo: false,
        });
        d.handle(&Event::Text(','));
        assert!(d.theme_open, "ctrl and a comma did not open the panel");
        d.handle(&Event::Key {
            key: Key::Escape,
            pressed: true,
        });
        assert!(!d.theme_open, "escape did not close the panel");
    }

    /// A floating surface is drawn on the overlay step. It used to be drawn on
    /// the row step, the same colour as the rows inside it, so the panel read as
    /// one more raised row on top of the window instead of a thing above it.
    /// The palette had defined an overlay step for exactly this and nothing read
    /// it.
    #[test]
    fn the_panel_is_drawn_on_the_overlay_step() {
        let dir = scratch("overlay");
        for i in 0..3 {
            std::fs::write(dir.join(format!("o{i}.txt")), b"x").expect("a file");
        }
        let mut d = open_on(&dir);
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        let mut e = TextEngine::new(crate::text::Fonts {
            mono: None,
            arabic: crate::text::Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: crate::text::Font::from_bytes(la.bytes).expect("latin font"),
        });
        let mut gfx = crate::gfx_cpu::CpuBackend::headless(900, 600);
        let (cmds, _) = d.scene(&mut e, &mut gfx, (900.0, 600.0), 1.0, 0);
        let o = theme::BG_OVERLAY;
        let want = [
            o[0] as f32 / 255.0,
            o[1] as f32 / 255.0,
            o[2] as f32 / 255.0,
            o[3] as f32 / 255.0,
        ];
        let n = cmds
            .iter()
            .filter(|c| matches!(c, Cmd::Rect { color, .. } if *color == want))
            .count();
        assert!(n >= 1, "a floating surface is on the overlay step, found {n}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The picker owns the keyboard while it is open. A terminal underneath it
    /// used to take the arrows, Enter and Esc before the picker saw them, so a
    /// picker over a running shell answered no key at all.
    ///
    /// It needs a live child behind the tab, and this tree has a pty on unix
    /// only, so on Windows there is nothing here to test.
    #[test]
    #[cfg(unix)]
    fn the_picker_answers_the_arrows_with_a_terminal_behind_it() {
        let dir = scratch("term");
        for i in 0..3 {
            std::fs::write(dir.join(format!("g{i}.txt")), b"x").expect("a file");
        }
        let mut d = open_on(&dir);
        // A live child, not just the tab name: with no pty behind the tab the
        // terminal branch does nothing and the test would pass with the guard
        // removed.
        d.toggle_terminal();
        assert!(d.term.is_some(), "a shell was opened");
        d.browser_active = true;
        d.browser.cursor = 0;
        d.handle(&Event::Key {
            key: Key::Down,
            pressed: true,
        });
        assert_eq!(d.browser.cursor, 1, "the picker did not see the down arrow");
        d.handle(&Event::Key {
            key: Key::Up,
            pressed: true,
        });
        assert_eq!(d.browser.cursor, 0, "the picker did not see the up arrow");
        d.handle(&Event::Key {
            key: Key::Enter,
            pressed: true,
        });
        assert!(!d.browser_active, "the picker did not see enter");
        assert!(
            d.files.iter().any(|f| f.path.ends_with("g0.txt")),
            "enter picked the row under the cursor and it opened"
        );
        d.browser_active = true;
        d.browser.cursor = 0;
        d.handle(&Event::Key {
            key: Key::Escape,
            pressed: true,
        });
        assert!(!d.browser_active, "the picker did not see the escape");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// New folder makes a folder, once, and only in the folder mode. The name is
    /// the table's, numbered when it is taken, so the action never asks for one
    /// and never overwrites one.
    #[test]
    fn new_folder_makes_a_folder_in_the_folder_mode_only() {
        let dir = scratch("newdir");
        let mut d = open_on(&dir);
        d.browser.mode = crate::browser::Mode::Folders;
        d.browser.reload();

        d.click(ID_PICK_NEW);
        let first = dir.join(d.t().new_folder_word);
        assert!(first.is_dir(), "new folder made nothing at {first:?}");

        d.click(ID_PICK_NEW);
        let second = dir.join(format!("{} 2", d.t().new_folder_word));
        assert!(second.is_dir(), "the second new folder did not take a number");

        d.browser.mode = crate::browser::Mode::Files;
        d.browser.reload();
        let before = std::fs::read_dir(&dir).expect("the scratch dir").count();
        d.click(ID_PICK_NEW);
        let after = std::fs::read_dir(&dir).expect("the scratch dir").count();
        assert_eq!(before, after, "the file mode made a folder");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The dialog opens with a name in it and the stem selected, so a person
    /// types over the offer instead of deleting it first. The name it offers has
    /// no extension, so its stem is the whole name.
    #[test]
    fn the_new_file_dialog_offers_a_name_with_its_stem_selected() {
        let dir = scratch("newfile-open");
        let mut d = Demo::new();
        d.open_new_file_in(dir.clone());
        {
            let nf = d.new_file.as_ref().expect("the dialog is open");
            assert_eq!(nf.field, NEW_FILE_NAME);
            assert_eq!(nf.caret, NEW_FILE_NAME.chars().count());
            assert_eq!(
                nf.sel,
                Some((0, NEW_FILE_NAME.chars().count())),
                "the stem of the offered name is not selected"
            );
        }
        // The first keystroke replaces the offer rather than landing after it.
        d.handle(&Event::Text('n'));
        let nf = d.new_file.as_ref().expect("the dialog is still open");
        assert_eq!(
            nf.field, "n",
            "the keystroke did not replace the selected stem"
        );
        assert_eq!(nf.sel, None, "the selection outlived the keystroke that used it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name that is already there is refused on the line under the field, and
    /// the dialog stays open with the name in it: the answer to a taken name is
    /// another name, not a retyped one. Nothing is written over.
    #[test]
    fn a_name_that_is_taken_is_refused_and_the_dialog_stays_open() {
        let dir = scratch("newfile-taken");
        let taken = dir.join("untitled-1.txt");
        std::fs::write(&taken, b"keep me").expect("the file that has the name");
        let mut d = Demo::new();
        d.open_new_file_in(dir.clone());
        d.handle(&Event::Key {
            key: Key::Enter,
            pressed: true,
        });

        {
            let nf = d.new_file.as_ref().expect("a taken name closed the dialog");
            assert_eq!(
                nf.why,
                Some(NewFileErr::Taken),
                "the dialog did not say the name is taken"
            );
            assert_eq!(
                nf.field, NEW_FILE_NAME,
                "the refused name was taken out of the field"
            );
        }
        assert_eq!(
            std::fs::read(&taken).expect("the file that had the name is still there"),
            b"keep me",
            "the file that had the name was written over"
        );

        // Another name, and the same Enter, makes the file.
        d.handle(&Event::Text('n'));
        d.handle(&Event::Text('o'));
        d.handle(&Event::Key {
            key: Key::Enter,
            pressed: true,
        });
        assert!(
            d.new_file.is_none(),
            "the dialog stayed open after the file was made"
        );
        assert!(dir.join("no.txt").is_file(), "no file landed in the folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name with no extension lands as `.txt`, in the folder the dialog was
    /// opened on, and the file opens in a tab. Edit mode is the request the Edit
    /// action makes, and a format with no editor carries the line that says so.
    #[test]
    fn a_name_with_no_extension_lands_as_txt_and_opens_in_a_tab() {
        let dir = scratch("newfile-make");
        let mut d = Demo::new();
        d.open_new_file_in(dir.clone());
        for c in "notes".chars() {
            d.handle(&Event::Text(c));
        }
        d.handle(&Event::Key {
            key: Key::Enter,
            pressed: true,
        });

        let path = dir.join("notes.txt");
        assert!(
            path.is_file(),
            "the file did not land as notes.txt in {dir:?}"
        );
        assert_eq!(
            std::fs::metadata(&path).expect("the new file").len(),
            0,
            "a new file is empty"
        );
        assert!(d.new_file.is_none(), "the dialog is still open");
        let tab = d.active.clone().expect("a tab is in front");
        assert_eq!(
            d.path_of(&tab).to_string(),
            path.to_string_lossy(),
            "the tab in front is not the new file"
        );
        let shown = path.to_string_lossy().to_string();
        let f = d.entry_for(&shown).expect("the list has the new file");
        assert!(
            f.no_editor,
            "this tree has no editor for a .txt, so the row carries the line that says so"
        );
        assert!(!f.editing, "no editor for the format means no edit mode");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Escape closes the dialog and writes nothing.
    #[test]
    fn escape_closes_the_new_file_dialog_and_writes_nothing() {
        let dir = scratch("newfile-escape");
        let mut d = Demo::new();
        d.open_new_file_in(dir.clone());
        d.handle(&Event::Key {
            key: Key::Escape,
            pressed: true,
        });
        assert!(d.new_file.is_none(), "the escape did not close the dialog");
        assert_eq!(
            std::fs::read_dir(&dir).expect("the scratch dir").count(),
            0,
            "the dialog wrote something on its way out"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The dialog draws its field, both buttons and the panel, and a press
    /// outside it is the cancel that Escape is.
    #[test]
    fn the_new_file_dialog_draws_its_field_and_both_buttons() {
        let dir = scratch("newfile-draw");
        let mut d = Demo::new();
        d.open_new_file_in(dir.clone());
        let mut e = engine();
        let mut s = Sink;
        let _ = d.scene(&mut e, &mut s, (1440.0, 900.0), 1.0, 0);
        for id in [
            ID_NEWFILE,
            ID_NEWFILE_NAME,
            ID_NEWFILE_CREATE,
            ID_NEWFILE_CANCEL,
        ] {
            let r = d
                .hit_rect(id)
                .unwrap_or_else(|| panic!("the dialog does not draw {id}"));
            assert!(r.2 > 0.0 && r.3 > 0.0, "{id} has no area: {r:?}");
        }
        assert_eq!(
            d.hit_at(4.0, 4.0),
            Some(ID_BACK),
            "the corner of the window is not the scrim while the dialog is up"
        );
        d.click(ID_BACK);
        assert!(
            d.new_file.is_none(),
            "a press outside the dialog did not close it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod lost_script_tests {
    use super::*;
    use fileconv::text::bidi::Dir;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(
            &mut self,
            _key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    /// A real file on disk, because the document is opened the way a person opens
    /// one: through the tab, from a path, not by setting the field the test wants.
    fn write_doc(name: &str, body: &str) -> String {
        let dir = std::env::temp_dir().join(format!("sigha-lost-{}-{}", std::process::id(), name));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        std::fs::write(&path, body).expect("the fixture is written");
        path.to_string_lossy().into_owned()
    }

    // The notice is about the document on screen, so it has to outlive the frame
    // that produced it. It did not: the engine drains its losses once a frame, and
    // the bar was handed an empty set from the next frame on, which on a real
    // window is a notice nobody can read. This is the assertion that would have
    // caught that, and it is the reason the set is kept per document.
    #[test]
    fn the_notice_is_still_said_on_the_frame_after_the_document_was_drawn() {
        let doc = write_doc("cjk.txt", "\u{4E2D}\u{6587}\u{6D4B}\u{8BD5}\nlatin line\n");
        let mut d = Demo::new();
        let mut e = engine();
        let mut s = Sink;
        d.open_tab_inner(&doc, false);

        // The frame that draws the text: the engine records what it could not draw.
        e.shape_run("\u{4E2D}\u{6587}\u{6D4B}\u{8BD5}", Dir::Ltr, 14.0, 1.0);
        let _ = d.scene(&mut e, &mut s, (1280.0, 800.0), 1.0, 0);
        let said = d.text_not_drawn_notice().expect("the frame that drew the text says what it lost");
        assert!(said.contains("Han"), "{said}");

        // The frame after it shapes nothing again, and the notice must not vanish.
        let _ = d.scene(&mut e, &mut s, (1280.0, 800.0), 1.0, 0);
        assert_eq!(
            d.text_not_drawn_notice().as_deref(),
            Some(said.as_str()),
            "the notice was said once and then forgotten"
        );

        // Every builder that reports the file's state carries it, not just one.
        assert!(
            d.status_parts().iter().any(|(t, _, _)| *t == said),
            "the status bar does not carry the notice"
        );
        assert!(
            d.card_state_notes().iter().any(|(t, _, _)| *t == said),
            "the file card does not carry the notice"
        );

        // A second document, opened the way a person opens one, replaces the first:
        // the notice belongs to the document on screen and to no other.
        let plain = write_doc("plain.txt", "nothing was lost here\n");
        d.open_tab_inner(&plain, false);
        let _ = d.scene(&mut e, &mut s, (1280.0, 800.0), 1.0, 0);
        assert!(
            d.text_not_drawn_notice().is_none(),
            "the notice outlived the document that lost the text"
        );
    }
}

#[cfg(test)]
mod probe_video_tests {
    use super::*;

    /// The pane a person looks at when a file will not open. Before this
    /// branch it drew "No preview for this file" for a video the decoder
    /// refuses, because nothing ever asked the reader.
    #[test]
    fn a_video_the_decoder_refuses_comes_back_as_the_decoders_sentence() {
        // Cargo runs a test with the package root as the working directory, and
        // this package is the repository root, so the fixture is two steps away.
        let path = "../../fixtures/h264/uses8x8.264";
        match load_preview(path, "video") {
            Preview::Error(_, why) => assert!(
                why.contains("transform_size_8x8_flag is 1"),
                "the pane has to carry the reader's own sentence, and it carried: {why}"
            ),
            Preview::Empty => panic!("the probe never asked the reader, or the reader did not refuse"),
            Preview::Unrenderable(k) => panic!(
                "a refused video came back as Unrenderable({k}) instead of the decoder's sentence"
            ),
            Preview::Text(_) | Preview::Pages { .. } | Preview::Cad { .. } | Preview::Loading => {
                panic!("a refused video cannot come back drawable")
            }
        }
    }

    /// The other direction: a file the reader can read is not a refusal, and
    /// the pane is not told that it is.
    #[test]
    fn a_video_that_decodes_is_not_reported_as_a_refusal() {
        let path = "../../fixtures/h264/flag8x8.264";
        assert!(
            matches!(load_preview(path, "video"), Preview::Unrenderable(ref k) if k == "video"),
            "a decodable video is not an error, and the pane names the kind it has nothing to draw for"
        );
    }
}

#[cfg(test)]
mod direction_tests {
    use super::*;

    // Two questions, two answers. The window's own furniture follows the
    // interface language; a piece of the user's text follows the text. The
    // window used to answer both, which is how a Latin name came out mirrored
    // in an Arabic window and an Arabic name came out left to right in an
    // English one.
    #[test]
    fn the_window_and_the_document_answer_different_questions() {
        use fileconv::text::bidi::{paragraph_dir, Dir};
        assert!(crate::strings::Lang::Ar.rtl(), "an Arabic window is right to left");
        assert_eq!(content_dir(), Dir::Auto, "a name is drawn in its own direction");
        assert_eq!(paragraph_dir("Quarterly report.pdf"), Dir::Ltr);
        assert!(!crate::strings::Lang::En.rtl(), "an English window is left to right");
        assert_eq!(paragraph_dir("تقرير.pdf"), Dir::Rtl);
        assert_eq!(
            paragraph_dir("تقرير.pdf"),
            Dir::Rtl,
            "and the same name answers the same in either window"
        );
        println!(
            "window ar={} en={} | a name is {:?} | report.pdf is {:?} | تقرير.pdf is {:?}",
            crate::strings::Lang::Ar.rtl(),
            crate::strings::Lang::En.rtl(),
            content_dir(),
            paragraph_dir("Quarterly report.pdf"),
            paragraph_dir("تقرير.pdf"),
        );
    }
}
