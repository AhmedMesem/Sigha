use std::time::Instant;

use crate::util::Res;

use super::demo::Demo;
use super::draw::Cmd;
use super::input::{Event, MouseButton};
use super::wake::{self, Waker};
use super::win::Win;
#[cfg(target_os = "linux")]
use super::win::X11Win;
use super::term_probe;
use super::text::{Fonts, GlyphRaster, TextEngine};
use crate::gfx_backend::{Backend, RenderFail};

pub struct DemoOpts {
    pub shot: Option<String>,
    pub bench: Option<u32>,
    /// Print the per-frame line on every rendered frame. A flag, not an
    /// environment variable: what a shipped binary prints is part of its
    /// surface, and a hidden switch that changes it is not.
    pub frames: bool,
    
    pub idle: Option<u32>,
    pub width: u32,
    pub height: u32,
    
    pub size_set: bool,
    
    pub tick: Option<u32>,

    /// The terminal instruments. Idle unless the command line asks for one.
    pub term: term_probe::ProbeOpts,

    /// The file the command line named, opened as the tab in front once the
    /// session is restored. None when the window was asked for on its own.
    pub open: Option<String>,
}

impl Default for DemoOpts {
    fn default() -> Self {
        DemoOpts {
            shot: None,
            bench: None,
            frames: false,
            idle: None,
            width: 900,
            height: 560,
            size_set: false,
            tick: None,
            term: term_probe::ProbeOpts::default(),
            open: None,
        }
    }
}

#[derive(Default)]
struct Stats {
    intervals_ms: Vec<f32>,
    build_ms: Vec<f32>,
    render_ms: Vec<f32>,
    
    shape_ms: Vec<f32>,
    raster_ms: Vec<f32>,
    upload_ms: Vec<f32>,
    expand_ms: Vec<f32>,
    submit_ms: Vec<f32>,
    present_ms: Vec<f32>,
    
    first: Option<[f32; 7]>,
    rendered: u32,
    skipped: u32,
    uploads: u32,
    draws: u32,
    quads: u32,
    dirty_area_pct: Vec<f32>,
    
    input_ms: Vec<f32>,
    
    bytes_frame: Vec<f32>,
    parse_frame: Vec<f32>,
    /// Time spent inside drain_term per frame, and the running totals used to
    /// turn the reader's cumulative counters into a per-frame delta. The drain
    /// runs from the event loop when the pty reports readable, which is before
    /// render_frame, so the delta has to be taken at the top of the frame.
    drain_ms: Vec<f32>,
    last_bytes: u64,
    last_parse: f64,
}

struct State {
    
    gfx: Box<dyn Backend>,
    window: Win,
    scale: f32,
    size_log: (f32, f32),
    prev_cmds: Vec<Cmd>,
    last_present: Instant,
}

pub struct Shell {
    opts: DemoOpts,
    engine: TextEngine,
    demo: Demo,
    state: Option<State>,
    frames: u32,
    
    shot_settle: u32,
    started: Instant,
    stats: Stats,
    
    not_ready_since: Option<Instant>,
    
    trace: bool,
    
    ctrl: bool,
    
    no_blit: bool,
    
    last_scene_offset: Option<f32>,
    
    idle_deadline: Option<Instant>,
    
    redraw_at: Option<Instant>,
    
    input_flight: InputFlight,
    
    exit_reason: Option<&'static str>,
    
    clipboard: Option<Clip>,
}

pub fn fallback_logical(
    requested: (u32, u32),
    output_px: Option<(u32, u32)>,
    scale: u32,
) -> (u32, u32) {
    let mut w = requested.0.max(1);
    let mut h = requested.1.max(1);
    let scale = scale.max(1);
    if let Some((ow, oh)) = output_px {
        
        let (lw, lh) = (ow / scale, oh / scale);
        if lw > 0 && lh > 0 {
            
            let cap_w = (lw * 4 / 5).max((MIN_W as u32).min(lw));
            let cap_h = (lh * 4 / 5).max((MIN_H as u32).min(lh));
            w = w.min(cap_w);
            h = h.min(cap_h);
        }
    }
    (w.max(1), h.max(1))
}

enum Clip {
    #[cfg(target_os = "linux")]
    X11(crate::wui::x11::X11),
    #[cfg(target_os = "linux")]
    Wayland,
    
    #[cfg(windows)]
    Win32,
    
    #[cfg(target_os = "macos")]
    Mac,
}

impl Clip {
    #[cfg(target_os = "linux")]
    fn open() -> Option<Clip> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let mut notes: Vec<String> = Vec::new();
        let order: [u8; 2] = if wayland { [0, 1] } else { [1, 0] };
        for which in order {
            if which == 0 {
                match crate::wui::wl_clip::Wl::connect() {
                    Ok(_) => return Some(Clip::Wayland),
                    Err(e) => notes.push(format!("wayland: {e}")),
                }
            } else {
                match crate::wui::x11::X11::connect() {
                    Ok(x) => return Some(Clip::X11(x)),
                    Err(e) => notes.push(format!("x11: {e}")),
                }
            }
        }
        
        eprintln!("wui: no clipboard this session: {}", notes.join("; "));
        None
    }

    #[cfg(windows)]
    fn open() -> Option<Clip> {
        Some(Clip::Win32)
    }

    #[cfg(target_os = "macos")]
    fn open() -> Option<Clip> {
        Some(Clip::Mac)
    }

    fn write_text(&mut self, text: &str) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Clip::X11(x) => match x.own_text(text) {
                Ok(_) => true,
                Err(e) => {
                    eprintln!("wui: taking the selection failed: {e:?}");
                    false
                }
            },
            #[cfg(target_os = "linux")]
            Clip::Wayland => {
                eprintln!(
                    "wui: copy is not available on this session yet: the Wayland clipboard needs a data source and this build has none"
                );
                false
            }
            #[cfg(windows)]
            Clip::Win32 => crate::wui::win_clip::write_text(text),
            #[cfg(target_os = "macos")]
            Clip::Mac => crate::wui::mac::clip_write_text(text),
        }
    }

    fn read_text(&mut self) -> Option<String> {
        match self {
            #[cfg(target_os = "linux")]
            Clip::X11(x) => x.read_text(),
            #[cfg(target_os = "linux")]
            Clip::Wayland => crate::wui::wl_clip::read_text(),
            #[cfg(windows)]
            Clip::Win32 => crate::wui::win_clip::read_text(),
            #[cfg(target_os = "macos")]
            Clip::Mac => crate::wui::mac::clip_read_text(),
        }
    }
}

pub const MIN_W: f64 = 640.0;
pub const MIN_H: f64 = 430.0;

const NOT_READY_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

impl Shell {
    pub fn new(opts: DemoOpts, fonts: Fonts) -> Shell {
        
        let mut demo = Demo::new();
        demo.set_stats(opts.frames);
        
        if opts.shot.is_none() && opts.bench.is_none() && std::env::var_os("SIGHA_DEMO").is_none() {
            demo.restore_session();
        }
        // A file named on the command line is the tab in front, so it goes after
        // the restore: the restore puts the last session's tabs up, and the file
        // the person asked for now must not be one of the ones behind them.
        if let Some(path) = opts.open.clone() {
            demo.open_tab(&path);
        }
        
        let clipboard = Clip::open();
        
        let opts_idle = opts
            .idle
            .map(|secs| Instant::now() + std::time::Duration::from_secs(secs as u64));
        Shell {
            opts,
            engine: TextEngine::new(fonts),
            demo,
            state: None,
            frames: 0,
            shot_settle: 500,
            idle_deadline: opts_idle,
            redraw_at: None,
            input_flight: InputFlight::default(),
            started: Instant::now(),
            stats: Stats::default(),
            not_ready_since: None,
            trace: std::env::var("SIGHA_TRACE_INPUT").ok().as_deref() == Some("1"),
            ctrl: false,
            no_blit: std::env::var("SIGHA_CPU_NO_BLIT").ok().as_deref() == Some("1"),
            last_scene_offset: None,
            exit_reason: None,
            clipboard,
        }
    }

    fn scroll_repaint(
        dirty: (f32, f32, f32, f32),
        rect: (f32, f32, f32, f32),
        m: (u32, u32, u32, u32),
        dy: i32,
    ) -> Option<(u32, u32, u32, u32)> {
        let (x0, y0, x1, y1) = m;
        let d = dy.unsigned_abs();
        if x0 >= x1 || y0 >= y1 || d == 0 || d >= (y1 - y0) {
            return None;
        }
        
        let strip = if dy > 0 {
            (x0 as i64, (y1 - d) as i64, x1 as i64, y1 as i64)
        } else {
            (x0 as i64, y0 as i64, x1 as i64, (y0 + d) as i64)
        };
        let (dm0, dm1) = (dirty.0, dirty.1);
        let (dm2, dm3) = (dirty.0 + dirty.2, dirty.1 + dirty.3);
        let (rx0, ry0) = (rect.0.floor() as i64, rect.1.floor() as i64);
        let (rx1, ry1) = ((rect.0 + rect.2).ceil() as i64, (rect.1 + rect.3).ceil() as i64);
        
        let mut out: Option<(i64, i64, i64, i64)> = None;
        let mut add = |a: (i64, i64, i64, i64)| {
            out = Some(match out {
                None => a,
                Some(o) => (o.0.min(a.0), o.1.min(a.1), o.2.max(a.2), o.3.max(a.3)),
            });
        };
        if dm1 < rect.1 {
            add((dm0.floor() as i64, dm1.floor() as i64, dm2.ceil() as i64, ry0));
        }
        if dm3 > rect.1 + rect.3 {
            add((dm0.floor() as i64, ry1, dm2.ceil() as i64, dm3.ceil() as i64));
        }
        if dm0 < rect.0 {
            add((
                dm0.floor() as i64,
                (dm1.floor() as i64).max(ry0),
                rx0,
                (dm3.ceil() as i64).min(ry1),
            ));
        }
        if dm2 > rect.0 + rect.2 {
            add((
                rx1,
                (dm1.floor() as i64).max(ry0),
                dm2.ceil() as i64,
                (dm3.ceil() as i64).min(ry1),
            ));
        }
        let (ax0, ay0, ax1, ay1) = match out {
            None => strip,
            Some(o) => (strip.0.min(o.0), strip.1.min(o.1), strip.2.max(o.2), strip.3.max(o.3)),
        };
        
        let (ax0, ay0) = (ax0.max(0) as u32, ay0.max(0) as u32);
        let (ax1, ay1) = (ax1.max(0) as u32, ay1.max(0) as u32);
        if ax0 >= ax1 || ay0 >= ay1 {
            return None;
        }
        Some((ax0, ay0, ax1 - ax0, ay1 - ay0))
    }

    fn frame_damage(
        dirty: Option<(f32, f32, f32, f32)>,
        forced: bool,
        size: (f32, f32),
    ) -> Option<(f32, f32, f32, f32)> {
        if forced {
            return Some((0.0, 0.0, size.0, size.1));
        }
        dirty
    }

    fn offset_to_compare(last: Option<f32>, forced: bool) -> Option<f32> {
        if forced {
            None
        } else {
            last
        }
    }

    fn dirty_region(
        prev: &[Cmd],
        new: &[Cmd],
        pane: Option<(f32, f32, f32, f32)>,
    ) -> (Option<(f32, f32, f32, f32)>, Option<(f32, f32, f32, f32)>) {
        if prev == new {
            return (None, None);
        }
        // Two unions, not one. `inside` is the damage inside the pane that a
        // scroll moves, and it is what the blit decision is about: those are
        // the pixels the blit has already carried. `outside` is everything
        // else that changed, such as a thumb moving in its lane, and it is
        // repainted whatever happens. Merging the two first is what made a
        // 40 px scroll report a window-sized damage rect and refuse the blit
        // on every frame.
        let mut inside: Option<(f32, f32, f32, f32)> = None;
        let mut outside: Option<(f32, f32, f32, f32)> = None;
        let mut clip: Vec<(f32, f32, f32, f32)> = Vec::new();

        // A scroll inserts and drops lines, so comparing command lists by
        // index marks every command after the first difference and calls it
        // damage. The commands at the end of both lists are still identical,
        // and an identical command draws identical pixels, so the tail is left
        // alone and only the middle is repainted.
        let mut head = 0;
        while head < prev.len() && head < new.len() && prev[head] == new[head] {
            head += 1;
        }
        let mut tail = 0;
        while tail + head < prev.len()
            && tail + head < new.len()
            && prev[prev.len() - 1 - tail] == new[new.len() - 1 - tail]
        {
            tail += 1;
        }
        let prev_end = prev.len() - tail;
        let new_end = new.len() - tail;

        let add = |u: &mut Option<(f32, f32, f32, f32)>, r: (f32, f32, f32, f32)| {
            *u = Some(match *u {
                Some((ux, uy, uw, uh)) => {
                    let (x2, y2) = (ux + uw, uy + uh);
                    let (nx, ny) = (ux.min(r.0), uy.min(r.1));
                    (nx, ny, x2.max(r.0 + r.2) - nx, y2.max(r.1 + r.3) - ny)
                }
                None => r,
            });
        };
        let mut mark = |r: (f32, f32, f32, f32), clip: Option<(f32, f32, f32, f32)>| {
            let (mut x, mut y, mut w, mut h) = r;
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            if let Some((cx, cy, cw, ch)) = clip {
                let x1 = (x + w).min(cx + cw);
                let y1 = (y + h).min(cy + ch);
                x = x.max(cx);
                y = y.max(cy);
                w = x1 - x;
                h = y1 - y;
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
            }
            match pane {
                Some(f) => {
                    let (px1, py1) = (f.0 + f.2, f.1 + f.3);
                    // The part inside the pane is what the blit carried.
                    let ix = x.max(f.0);
                    let iy = y.max(f.1);
                    let ix1 = (x + w).min(px1);
                    let iy1 = (y + h).min(py1);
                    if ix1 > ix && iy1 > iy {
                        add(&mut inside, (ix, iy, ix1 - ix, iy1 - iy));
                    }
                    // The part hanging outside the pane is repainted, and it
                    // has to be marked as its own rect rather than as the whole
                    // box: a glyph's box runs a little above and below the
                    // pane's content box, and sending whole boxes outside
                    // turned every 40 px scroll into a window-sized repaint.
                    if x < f.0 {
                        add(&mut outside, (x, y, f.0.min(x + w) - x, h));
                    }
                    if x + w > px1 {
                        let sx = px1.max(x);
                        add(&mut outside, (sx, y, x + w - sx, h));
                    }
                    if y < f.1 {
                        add(&mut outside, (x, y, w, f.1.min(y + h) - y));
                    }
                    if y + h > py1 {
                        let sy = py1.max(y);
                        add(&mut outside, (x, sy, w, y + h - sy));
                    }
                }
                None => add(&mut outside, (x, y, w, h)),
            }
        };

        for i in 0..new.len() {
            let differs = i >= prev.len() || prev[i] != new[i];
            let under = match &new[i] {
                Cmd::Clip(Some(r)) => {
                    clip.push(*r);
                    None
                }
                Cmd::Clip(None) => {
                    clip.pop();
                    None
                }
                _ => clip.last().copied(),
            };
            if !differs || i < head || i >= new_end {
                continue;
            }
            match &new[i] {
                // A clip that moved governs different pixels now; mark it
                // rather than trust that its contents did not move with it.
                Cmd::Clip(Some(r)) => {
                    let r = *r;
                    mark(r, None);
                }
                Cmd::Clip(None) => {}
                _ => mark(new[i].bounds(), under),
            }
        }
        // What was here matters as much as what is here now. A line that got
        // shorter leaves the tail of the old one on the surface, and only the
        // old command's rect covers it. The old rect is marked under the old
        // frame's own clip stack, which is walked here rather than borrowed
        // from the new frame: the pixels a clipped command painted are inside
        // that clip, and marking the unclipped box instead claimed damage
        // above the scrolled pane that was never painted there.
        let mut prev_clip: Vec<(f32, f32, f32, f32)> = Vec::new();
        for i in 0..prev_end {
            let under = match &prev[i] {
                Cmd::Clip(Some(r)) => {
                    prev_clip.push(*r);
                    None
                }
                Cmd::Clip(None) => {
                    prev_clip.pop();
                    None
                }
                _ => prev_clip.last().copied(),
            };
            if i < head {
                continue;
            }
            mark(prev[i].bounds(), under);
        }
        if damage_log() {
            eprintln!(
                "damage: prev {} new {} head {} tail {} pane {:?} outside {:?}",
                prev.len(),
                new.len(),
                head,
                tail,
                inside,
                outside
            );
        }
        (inside, outside)
    }

    fn leaving(&mut self, why: &'static str) {
        self.exit_reason = Some(why);
        
        self.demo.save_session();
        eprintln!("wui: exiting: {why} (frames drawn: {})", self.frames);
    }

    fn scene_dense_text(be: &mut dyn Backend, size: (f32, f32), scale: f32) -> Vec<Cmd> {
        let (w, h) = size;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let mut cmds: Vec<Cmd> = Vec::with_capacity(20000);
        
        for (i, c) in [
            [0.10f32, 0.11, 0.14, 1.0],
            [0.20, 0.22, 0.30, 0.35],
            [0.40, 0.20, 0.20, 0.25],
            [0.10, 0.30, 0.40, 0.20],
        ]
        .into_iter()
        .enumerate()
        {
            let inset = i as f32 * 6.0;
            cmds.push(Cmd::Rect {
                x: inset,
                y: inset,
                w: w - inset * 2.0,
                h: h - inset * 2.0,
                color: c,
            });
        }
        
        let (gw, gh) = (7u32, 9u32);
        let mut glyphs: Vec<[f32; 4]> = Vec::with_capacity(24);
        for k in 0..24u32 {
            let mut cov = vec![0u8; (gw * gh) as usize];
            for y in 0..gh {
                for x in 0..gw {
                    let stem = x % 3 == 1 && y > 0 && y + 1 < gh;
                    let bar = y == gh / 2 && x > 0 && x + 1 < gw;
                    let dot = (x == 1 || x == 5) && y == 1;
                    if stem || bar || dot {
                        cov[(y * gw + x) as usize] = 140 + ((x * 17 + y * 31 + k * 7) % 116) as u8;
                    }
                }
            }
            let key = 0x9000_0000 + k as u64;
            let (_tex, uv, _new) = be.upload_glyph(
                key,
                &GlyphRaster { w: gw, h: gh, cov, x_off: 0.0, y_off: 0.0 },
            );
            glyphs.push(uv);
        }
        
        let glyph_log = (gw as f32 / scale).max(1.0);
        let glyph_h_log = (gh as f32 / scale).max(1.0);
        let line_h = glyph_h_log + 5.0;
        let rows = (((h - 12.0) / line_h).floor() as i32).max(0);
        for row in 0..rows {
            let y = 8.0 + row as f32 * line_h;
            let mut x = 8.0;
            let mut col = 0usize;
            while x + glyph_log < w - 8.0 {
                let uv = glyphs[(row as usize * 7 + col) % glyphs.len()];
                let tone = 0.55 + 0.35 * ((col * 13 % 24) as f32 / 24.0);
                for (layer, a) in [0.35f32, 0.30, 0.25].into_iter().enumerate() {
                    cmds.push(Cmd::Image {
                        tex: crate::gfx_cpu::ATLAS_ID,
                        src: uv,
                        x: x + layer as f32 * 0.4,
                        y,
                        w: glyph_log,
                        h: glyph_h_log,
                        color: [tone, tone * 0.9, tone * 0.8, a],
                    });
                }
                x += glyph_log + 1.0;
                col += 1;
            }
        }
        eprintln!(
            "wui: scene2 {w}x{h} scale {scale} rows {rows} cmds {}",
            cmds.len()
        );
        cmds
    }

    /// The geometry probe: white shapes whose edges land between pixels, on the
    /// clear colour, drawn the way the window draws them. Two backends given
    /// this scene are given the same edges, so a difference between their
    /// frames is the difference between their rasterisers and nothing else.
    /// `backend_diff` renders it through both and counts.
    fn scene_geom(_be: &mut dyn Backend, size: (f32, f32), _scale: f32) -> Vec<Cmd> {
        let (w, h) = size;
        let white = [1.0f32, 1.0, 1.0, 1.0];
        let mut cmds: Vec<Cmd> = Vec::with_capacity(8);
        // A bar at 33 degrees: no edge of it lies on a pixel boundary, so every
        // row it crosses has a pixel it covers part of.
        let (cx, cy) = (w * 0.5, h * 0.52);
        let (len, wid) = (w * 0.9, 26.0f32);
        let (s, c) = 33.0f32.to_radians().sin_cos();
        let (dx, dy) = (len * 0.5 * c, len * 0.5 * s);
        let (nx, ny) = (-wid * 0.5 * s, wid * 0.5 * c);
        cmds.push(Cmd::Quad {
            p: [
                (cx - dx + nx, cy - dy + ny),
                (cx + dx + nx, cy + dy + ny),
                (cx + dx - nx, cy + dy - ny),
                (cx - dx - nx, cy - dy - ny),
            ],
            color: white,
        });
        // A line one pixel wide at 45 degrees, which is the width the sampler
        // cannot see at all.
        let (lx, ly, half) = (w * 0.2, h * 0.78, 110.0f32);
        let r = std::f32::consts::FRAC_1_SQRT_2 * 0.5;
        cmds.push(Cmd::Quad {
            p: [
                (lx - half + r, ly - half - r),
                (lx + half + r, ly + half - r),
                (lx + half - r, ly + half + r),
                (lx - half - r, ly - half + r),
            ],
            color: white,
        });
        // A band whose top edge is halfway across a row.
        cmds.push(Cmd::Rect { x: w * 0.06, y: 120.5, w: w * 0.34, h: 30.0, color: white });
        // A rounded corner, and a ring.
        cmds.push(Cmd::RoundRect { x: w * 0.62, y: 60.0, w: 200.0, h: 140.0, r: 28.0, color: white });
        cmds.push(Cmd::Arc {
            x: w * 0.2,
            y: 150.0,
            r_outer: 70.0,
            thickness: 12.0,
            start: 0.0,
            sweep: std::f32::consts::TAU,
            color: white,
        });
        cmds
    }

    fn scene_clip_probe(be: &mut dyn Backend, size: (f32, f32), scale: f32) -> Vec<Cmd> {
        let (w, h) = size;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let (cx0, cy0) = (w * 0.15, h * 0.15);
        let (cx1, cy1) = (w * 0.85, h * 0.85);
        let mut cmds: Vec<Cmd> = Vec::with_capacity(2000);
        cmds.push(Cmd::Rect { x: 0.0, y: 0.0, w, h, color: [0.09, 0.09, 0.12, 1.0] });
        cmds.push(Cmd::Clip(Some((cx0, cy0, cx1 - cx0, cy1 - cy0))));
        cmds.push(Cmd::Arc {
            x: w * 0.5,
            y: cy0 + 4.0,
            r_outer: h * 0.3,
            thickness: h * 0.06,
            start: 0.0,
            sweep: std::f32::consts::TAU,
            color: [0.9, 0.3, 0.2, 1.0],
        });
        cmds.push(Cmd::Tri {
            p: [
                (cx0 - w * 0.1, cy0 + h * 0.3),
                (cx0 + w * 0.25, cy0 + h * 0.1),
                (cx0 + w * 0.2, cy0 + h * 0.5),
            ],
            color: [0.2, 0.8, 0.4, 1.0],
        });
        cmds.push(Cmd::RoundRect {
            x: cx0 + w * 0.1,
            y: cy1 - h * 0.12,
            w: w * 0.3,
            h: h * 0.25,
            r: h * 0.08,
            color: [0.3, 0.4, 0.9, 1.0],
        });
        let (gw, gh) = (7u32, 9u32);
        let mut cov = vec![0u8; (gw * gh) as usize];
        for y in 1..gh - 1 {
            for x in 1..gw - 1 {
                if x % 3 == 1 || y == gh / 2 {
                    cov[(y * gw + x) as usize] = 220;
                }
            }
        }
        let (_tex, uv, _new) = be.upload_glyph(
            0x9A00_0001,
            &GlyphRaster { w: gw, h: gh, cov, x_off: 0.0, y_off: 0.0 },
        );
        let glyph_log = (gw as f32 / scale).max(1.0);
        let mut y = cy0 + 12.0;
        while y + 12.0 < cy1 - 6.0 {
            let mut x = cx0 + 8.0;
            while x + glyph_log < cx1 - 8.0 {
                cmds.push(Cmd::Image {
                    tex: crate::gfx_cpu::ATLAS_ID,
                    src: uv,
                    x,
                    y,
                    w: glyph_log,
                    h: (gh as f32 / scale).max(1.0),
                    color: [0.85, 0.85, 0.9, 0.9],
                });
                x += glyph_log + 2.0;
            }
            y += 14.0;
        }
        cmds.push(Cmd::Clip(None));
        cmds
    }

    fn scroll_offset() -> f32 {
        std::env::var("SIGHA_SCROLL")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| *v >= 0.0)
            .unwrap_or(0.0)
    }

    fn scroll_sequence() -> Option<Vec<f32>> {
        Self::parse_scroll_sequence(&std::env::var("SIGHA_SCROLL_SEQ").ok()?)
    }

    fn parse_scroll_sequence(s: &str) -> Option<Vec<f32>> {
        let v: Vec<f32> = s
            .split(',')
            .filter_map(|t| t.trim().parse::<f32>().ok())
            .filter(|v| *v >= 0.0)
            .collect();
        if v.is_empty() {
            None
        } else {
            Some(v)
        }
    }

    fn scene_scroll(
        be: &mut dyn Backend,
        size: (f32, f32),
        scale: f32,
        offset: f32,
    ) -> (Vec<Cmd>, Option<(f32, f32, f32, f32)>) {
        let (w, h) = size;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let side = (w * 0.29).min(280.0);
        let head = 56.0;
        let mut cmds: Vec<Cmd> = Vec::with_capacity(4000);
        cmds.push(Cmd::Rect { x: 0.0, y: 0.0, w, h, color: [0.09, 0.09, 0.12, 1.0] });
        
        let px = side + 24.0;
        cmds.push(Cmd::RoundRect {
            x: px,
            y: 24.0,
            w: (w - px - 24.0).max(0.0),
            h: (h - 48.0).max(0.0),
            r: 12.0,
            color: [0.16, 0.16, 0.2, 1.0],
        });
        cmds.push(Cmd::Rect {
            x: px + 32.0,
            y: 56.0,
            w: (w - px - 88.0).max(0.0),
            h: (h - 112.0).max(0.0),
            color: [0.96, 0.96, 0.97, 1.0],
        });
        
        cmds.push(Cmd::Rect { x: 0.0, y: 0.0, w: side, h, color: [0.13, 0.13, 0.17, 1.0] });
        cmds.push(Cmd::Rect {
            x: 12.0,
            y: 12.0,
            w: (side - 24.0).max(0.0),
            h: 32.0,
            color: [0.18, 0.18, 0.23, 1.0],
        });
        
        let (gw, gh) = (7u32, 9u32);
        let mut cov = vec![0u8; (gw * gh) as usize];
        for y in 0..gh {
            for x in 0..gw {
                if x % 3 == 1 || (y == gh / 2 && x > 0 && x + 1 < gw) {
                    cov[(y * gw + x) as usize] = 200;
                }
            }
        }
        let (_tex, uv, _new) = be.upload_glyph(
            0x9B00_0001,
            &GlyphRaster { w: gw, h: gh, cov, x_off: 0.0, y_off: 0.0 },
        );
        let gl = (gw as f32 / scale).max(1.0);
        let gh_log = (gh as f32 / scale).max(1.0);
        
        let vp_y = head;
        let vp_h = (h - head - 16.0).max(0.0);
        cmds.push(Cmd::Clip(Some((0.0, vp_y, side, vp_h))));
        let row_h = 52.0;
        let step = row_h + 8.0;
        for i in 0..40 {
            let y = vp_y + 8.0 + i as f32 * step - offset;
            if y + row_h < vp_y || y > vp_y + vp_h {
                continue;
            }
            cmds.push(Cmd::RoundRect {
                x: 10.0,
                y,
                w: (side - 20.0).max(0.0),
                h: row_h,
                r: 10.0,
                color: [0.2, 0.2, 0.26, 1.0],
            });
            
            let mut x = side - 24.0;
            let mut n = 0;
            while x - gl > 34.0 && n < 14 {
                cmds.push(Cmd::Image {
                    tex: crate::gfx_cpu::ATLAS_ID,
                    src: uv,
                    x: x - gl,
                    y: y + 12.0,
                    w: gl,
                    h: gh_log,
                    color: [0.86, 0.86, 0.9, 1.0],
                });
                x -= gl + 2.0;
                n += 1;
            }
            let mut x = side - 24.0;
            let mut n = 0;
            while x - gl > 70.0 && n < 8 {
                cmds.push(Cmd::Image {
                    tex: crate::gfx_cpu::ATLAS_ID,
                    src: uv,
                    x: x - gl,
                    y: y + 30.0,
                    w: gl,
                    h: gh_log,
                    color: [0.6, 0.6, 0.66, 1.0],
                });
                x -= gl + 2.0;
                n += 1;
            }
        }
        cmds.push(Cmd::Clip(None));
        
        let content = 40.0 * step;
        let frac = (vp_h / content).clamp(0.0, 1.0);
        let th = (vp_h * frac).max(24.0);
        let max_off = (content - vp_h).max(1.0);
        cmds.push(Cmd::Rect {
            x: side - 4.0,
            y: vp_y + (vp_h - th) * (offset / max_off).clamp(0.0, 1.0),
            w: 4.0,
            h: th,
            color: [0.24, 0.26, 0.31, 0.4],
        });
        eprintln!("wui: scene4 scroll {w}x{h} scale {scale} offset {offset} cmds {}", cmds.len());
        (cmds, Some((0.0, vp_y, side, vp_h)))
    }

    fn scene_page(
        be: &mut dyn Backend,
        size: (f32, f32),
        scale: f32,
        offset: f32,
    ) -> (Vec<Cmd>, Option<(f32, f32, f32, f32)>) {
        let (w, h) = size;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let mut cmds: Vec<Cmd> = Vec::with_capacity(2000);
        cmds.push(Cmd::Rect { x: 0.0, y: 0.0, w, h, color: [0.09, 0.09, 0.12, 1.0] });
        cmds.push(Cmd::RoundRect {
            x: 16.0,
            y: 16.0,
            w: (w - 32.0).max(0.0),
            h: (h - 32.0).max(0.0),
            r: 10.0,
            color: [0.16, 0.16, 0.2, 1.0],
        });
        
        let cx = 48.0;
        let cy = 40.0;
        let cw = (w - 96.0).max(0.0);
        let ch = (h - 80.0).max(0.0);
        cmds.push(Cmd::Rect { x: cx, y: cy, w: cw, h: ch, color: [0.96, 0.96, 0.97, 1.0] });
        let (gw, gh) = (7u32, 9u32);
        let mut cov = vec![0u8; (gw * gh) as usize];
        for y in 0..gh {
            for x in 0..gw {
                if x % 3 == 1 || (y == gh / 2 && x > 0 && x + 1 < gw) {
                    cov[(y * gw + x) as usize] = 200;
                }
            }
        }
        let (_tex, uv, _new) = be.upload_glyph(
            0x9B00_0002,
            &GlyphRaster { w: gw, h: gh, cov, x_off: 0.0, y_off: 0.0 },
        );
        let gl = (gw as f32 / scale).max(1.0);
        let gh_log = (gh as f32 / scale).max(1.0);
        cmds.push(Cmd::Clip(Some((cx, cy, cw, ch))));
        let line = 18.0;
        for i in 0..120 {
            let y = cy + 12.0 + i as f32 * line - offset;
            if y + gh_log < cy || y > cy + ch {
                continue;
            }
            let mut x = cx + 12.0;
            let mut n = 0;
            while x + gl < cx + cw - 12.0 && n < 160 {
                cmds.push(Cmd::Image {
                    tex: crate::gfx_cpu::ATLAS_ID,
                    src: uv,
                    x,
                    y,
                    w: gl,
                    h: gh_log,
                    color: [0.25, 0.25, 0.3, 1.0],
                });
                x += gl + 2.0;
                n += 1;
            }
        }
        cmds.push(Cmd::Clip(None));
        eprintln!("wui: scene5 page {w}x{h} scale {scale} offset {offset} cmds {}", cmds.len());
        (cmds, Some((cx, cy, cw, ch)))
    }

    fn render_frame(&mut self, quit: &mut bool) {
        // What the child cost us since the previous frame. The drain itself
        // happens from the event loop on the pty's readable report, so this is
        // the only place the delta covers it.
        {
            let c = self.demo.term_cost();
            self.stats
                .bytes_frame
                .push(c.0.saturating_sub(self.stats.last_bytes) as f32);
            self.stats
                .parse_frame
                .push((c.2 - self.stats.last_parse) as f32);
            self.stats.last_bytes = c.0;
            self.stats.last_parse = c.2;
        }
        self.redraw_at = Some(Instant::now());
        let Some(state) = &mut self.state else { return };
        let (size_log, scale) = (state.size_log, state.scale);
        let now_secs = match self.opts.tick {
            Some(n) => self.frames / n.max(1),
            None => self.started.elapsed().as_secs() as u32,
        };

        let t0 = Instant::now();
        let scene = std::env::var("SIGHA_SCENE").unwrap_or_default();
        let (cmds, uploads) = if scene == "text2" {
            (
                Self::scene_dense_text(&mut *state.gfx, size_log, scale),
                0u32,
            )
        } else if scene == "clip3" {
            (
                Self::scene_clip_probe(&mut *state.gfx, size_log, scale),
                0u32,
            )
        } else if scene == "geom" {
            (Self::scene_geom(&mut *state.gfx, size_log, scale), 0u32)
        } else if scene == "scroll" || scene == "page5" {
            let offset = match Self::scroll_sequence() {
                Some(seq) => seq[(self.frames as usize).min(seq.len() - 1)],
                None => Self::scroll_offset() + self.frames as f32,
            };
            
            let prev = Self::offset_to_compare(self.last_scene_offset, state.prev_cmds.is_empty());
            self.last_scene_offset = Some(offset);
            let (cmds, moved) = if scene == "scroll" {
                Self::scene_scroll(&mut *state.gfx, size_log, scale, offset)
            } else {
                Self::scene_page(&mut *state.gfx, size_log, scale, offset)
            };
            
            if let (Some(rect), Some(p)) = (moved, prev) {
                let d = offset - p;
                if d != 0.0 {
                    self.demo.scroll_hint = Some((rect, d));
                }
            }
            (cmds, 0u32)
        } else {
            
            if self.opts.bench.is_some()
                && let Some(dy) = std::env::var("SIGHA_SCROLL_PER_FRAME")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                {
                    self.demo.bench_scroll(dy);
                }
            self.demo
                .scene(&mut self.engine, &mut state.gfx, size_log, scale, now_secs)
        };
        // A pane that changed size is the child's news now, not next frame's:
        // the frame that moved the divider is often the last one for a while.
        self.demo.fit_term_now(&mut self.engine);
        let build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let (shape_ms, raster_ms) = self.engine.take_frame_timings();
        self.stats.build_ms.push(build_ms);
        self.stats.uploads += uploads;

        let Some(state) = &mut self.state else { return };

        let hint = self.demo.take_scroll_hint();
        let (dirty_in, dirty_out) = Self::dirty_region(
            &state.prev_cmds,
            &cmds,
            hint.map(|(r, _)| r),
        );
        let dirty_log = Self::frame_damage(
            merge(dirty_in, dirty_out),
            state.prev_cmds.is_empty(),
            size_log,
        );
        if damage_log() {
            eprintln!(
                "damage-log: frame {} forced {} hint {} pane {:?} outside {:?} rect {:?}",
                self.frames,
                state.prev_cmds.is_empty(),
                hint.is_some(),
                dirty_in,
                dirty_out,
                dirty_log
            );
        }
        let Some(dirty_log) = dirty_log else {
            
            if self.frames < 8 {
                eprintln!(
                    "wui: frame skipped: no command changed ({} commands, surface {:?})",
                    cmds.len(),
                    state.gfx.physical_size()
                );
            }
            self.stats.skipped += 1;
            self.stats
                .intervals_ms
                .push(state.last_present.elapsed().as_secs_f32() * 1000.0);
            state.last_present = Instant::now();
            state.prev_cmds = cmds;
            return;
        };

        let t1 = Instant::now();
        
        let (surf_w, surf_h) = state.gfx.physical_size();
        if surf_w == 0 || surf_h == 0 {
            
            self.not_ready_since.get_or_insert_with(Instant::now);
            if let Some(s) = &self.state {
                s.window.request_redraw();
            }
            return;
        }
        let x0 = (dirty_log.0 * scale).floor().max(0.0) as u32;
        let y0 = (dirty_log.1 * scale).floor().max(0.0) as u32;
        let x1 = (((dirty_log.0 + dirty_log.2) * scale).ceil() as u32 + 2).min(surf_w);
        let y1 = (((dirty_log.1 + dirty_log.3) * scale).ceil() as u32 + 2).min(surf_h);
        let x0 = x0.min(x1.saturating_sub(1));
        let y0 = y0.min(y1.saturating_sub(1));
        let dirty_phys = (x0, y0, x1 - x0, y1 - y0);
        
        let mut dirty_arg = if state.gfx.keeps_its_frame() { Some(dirty_phys) } else { None };
        
        if damage_log() {
            eprintln!(
                "blit-gate: dirty_arg {} keeps {} hint {} no_blit {}",
                dirty_arg.is_some(),
                state.gfx.keeps_its_frame(),
                hint.is_some(),
                self.no_blit
            );
        }
        if let (Some(_), true, Some((rect, moved)), false) =
            (dirty_arg, state.gfx.keeps_its_frame(), hint, self.no_blit)
        {
            let m = (
                (rect.0 * scale).floor().max(0.0) as u32,
                (rect.1 * scale).floor().max(0.0) as u32,
                ((rect.0 + rect.2) * scale).ceil().max(0.0) as u32,
                ((rect.1 + rect.3) * scale).ceil().max(0.0) as u32,
            );
            let dy = (moved * scale).round() as i32;
            let repaint = match dirty_in {
                Some(d) => Shell::scroll_repaint(d, rect, m, dy),
                None => None,
            };
            // What the frame has to draw if the blit is taken: the strip the
            // blit did not carry, plus everything outside the pane that
            // changed. That, and not the pane's own damage, is what the blit
            // has to beat.
            let after = repaint.and_then(|r| {
                let (rx, ry, rw, rh) = (
                    r.0 as f32 / scale,
                    r.1 as f32 / scale,
                    r.2 as f32 / scale,
                    r.3 as f32 / scale,
                );
                merge(Some((rx, ry, rw, rh)), dirty_out)
            });
            
            let worth_it = blit_is_worth_it(repaint, dirty_log, scale)
                && matches!(after, Some(a) if area(a) < area(dirty_log));
            let took = dy != 0 && repaint.is_some() && worth_it && state.gfx.scroll_blit(m, dy);
            if damage_log() {
                eprintln!(
                    "scroll: dirty {dirty_log:?} rect {rect:?} dy {dy} repaint {repaint:?} after {after:?} worth {worth_it} blit {took} forced {}",
                    state.prev_cmds.is_empty()
                );
            }
            if took {
                dirty_arg = after.map(|a| phys(a, scale, surf_w, surf_h));
            }
        }
        let frame_stats;
        match state.gfx.render(&cmds, scale, crate::wui::theme::CLEAR, dirty_arg) {
            Ok(fs) => {
                self.stats.draws += fs.draws;
                self.stats.quads += fs.quads;
                self.not_ready_since = None;
                frame_stats = fs;
            }
            Err(RenderFail::NotReady) => {
                
                let since = self.not_ready_since.get_or_insert_with(Instant::now);
                if since.elapsed() > NOT_READY_LIMIT {
                    eprintln!(
                        "wui: surface still not ready after {}s; giving up",
                        NOT_READY_LIMIT.as_secs()
                    );
                    self.leaving("surface never became ready");
                    *quit = true;
                }
                if let Some(s) = &self.state {
                    s.window.request_redraw();
                }
                return;
            }
            Err(RenderFail::Broken(e)) => {
                eprintln!("wui: render failed: {e}");
                self.leaving("render failed");
                *quit = true;
                return;
            }
        }
        
        let render_ms = t1.elapsed().as_secs_f32() * 1000.0;
        if let Some((first, last, events, rounds)) = self.input_flight.finish() {
            let t = first.0;
            // The group's span, and the last event's own latency. Only the
            // second is a latency for one event; the first is an upper bound
            // for every event in the group, because the flight starts at the
            // first of them.
            let total = t.elapsed().as_secs_f64() * 1000.0;
            let last_total = last.0.elapsed().as_secs_f64() * 1000.0;
            let server_span = last.1.wrapping_sub(first.1) as f64;
            let loop_span = last.0.duration_since(first.0).as_secs_f64() * 1000.0;
            self.stats.input_ms.push(total as f32);
            let queue = self
                .redraw_at
                .map(|r| r.saturating_duration_since(t).as_secs_f64() * 1000.0)
                .unwrap_or(0.0);
            if self.opts.frames {
                eprintln!(
                "wui: input to present {total:.2} ms = queue {queue:.2} + build {build_ms:.2} + acquire {:.2} + encode {:.2} + submit {:.2} + present {:.2} (render {render_ms:.2} ms, dirty {}x{} at {},{} of {}x{}, {} events / {} rounds since input)",
                frame_stats.acquire_ms,
                frame_stats.expand_ms,
                frame_stats.submit_ms,
                frame_stats.present_ms,
                dirty_phys.2,
                dirty_phys.3,
                dirty_phys.0,
                dirty_phys.1,
                state.gfx.physical_size().0,
                state.gfx.physical_size().1,
                events,
                rounds,
                );
            }
            if events > 1 {
                println!(
                    "wui: input flight {events} events / {rounds} rounds: server span {server_span:.2} ms, loop span {loop_span:.2} ms, last event {last_total:.2} ms to present (the {total:.2} ms above is an upper bound for the group)"
                );
            }
        }
        if self.frames < 8 {
            let (sw, sh) = state.gfx.physical_size();
            eprintln!(
                "wui: presented full frame on surface {sw}x{sh}, changed {}x{} at {:.0},{:.0} ({} commands, {} draws, {} glyph uploads)",
                dirty_phys.2,
                dirty_phys.3,
                dirty_phys.0,
                dirty_phys.1,
                cmds.len(),
                frame_stats.draws,
                uploads
            );
        }
        self.stats.render_ms.push(render_ms);
        
        let parts = [
            build_ms,
            shape_ms,
            raster_ms,
            frame_stats.upload_ms,
            frame_stats.expand_ms,
            frame_stats.submit_ms,
            frame_stats.present_ms,
        ];
        self.stats.shape_ms.push(shape_ms);
        self.stats.raster_ms.push(raster_ms);
        self.stats.upload_ms.push(frame_stats.upload_ms);
        self.stats.expand_ms.push(frame_stats.expand_ms);
        self.stats.submit_ms.push(frame_stats.submit_ms);
        self.stats.present_ms.push(frame_stats.present_ms);
        if self.stats.first.is_none() {
            self.stats.first = Some(parts);
        }
        self.stats.rendered += 1;
        if self.stats.rendered == 1 {
            
            let first_ms = build_ms + render_ms;
            crate::prof::add(crate::prof::FIRST_FRAME, (first_ms as f64 * 1e6) as u64);
            crate::prof::report();
        }
        
        if self.stats.rendered == 1
            && let Ok(n) = std::env::var("SIGHA_LAYOUT_BENCH")
                && let Ok(n) = n.parse::<usize>() {
                    state.gfx.bench_vertex_layout(n);
                    *quit = true;
                    return;
                }
        let area = (dirty_log.2 * dirty_log.3) / (size_log.0 * size_log.1) * 100.0;
        self.stats.dirty_area_pct.push(area);
        self.stats
            .intervals_ms
            .push(state.last_present.elapsed().as_secs_f32() * 1000.0);
        state.last_present = Instant::now();
        state.prev_cmds = cmds;

        if self.opts.bench.is_some() || self.opts.frames {
            let n = self.stats.rendered + self.stats.skipped;
            let up_ms = frame_stats.upload_ms;
            let (scroll, scroll_max, content, viewport) = self.demo.bench_scroll_state();
            
            if n.is_multiple_of(Self::bench_every()) {
                println!(
                    "frame {n}: build {build_ms:.3}ms upload {up_ms:.3}ms render {render_ms:.2}ms uploads {uploads} dirty {area:.1}% scroll {scroll:.0}/{scroll_max:.0} c {content:.0} v {viewport:.0}"
                );
            }
        }
    }

    fn bench_every() -> u32 {
        std::env::var("SIGHA_BENCH_EVERY")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(10)
            .max(1)
    }

    fn save_shot(&mut self, path: &str) -> Res<()> {
        let Some(state) = &mut self.state else {
            return Err("no window".into());
        };
        let (size_log, scale) = (state.size_log, state.scale);
        let now_secs = match self.opts.tick {
            Some(n) => self.frames / n.max(1),
            None => self.started.elapsed().as_secs() as u32,
        };
        let scene = std::env::var("SIGHA_SCENE").unwrap_or_default();
        let (cmds, _) = if scene == "text2" {
            (
                Self::scene_dense_text(&mut *state.gfx, size_log, scale),
                0u32,
            )
        } else if scene == "clip3" {
            (
                Self::scene_clip_probe(&mut *state.gfx, size_log, scale),
                0u32,
            )
        } else if scene == "geom" {
            (Self::scene_geom(&mut *state.gfx, size_log, scale), 0u32)
        } else if scene == "scroll" || scene == "page5" {
            let offset = Self::scroll_offset() + self.frames as f32;
            let cmds = if scene == "scroll" {
                Self::scene_scroll(&mut *state.gfx, size_log, scale, offset).0
            } else {
                Self::scene_page(&mut *state.gfx, size_log, scale, offset).0
            };
            (cmds, 0u32)
        } else {
            self.demo
                .scene(&mut self.engine, &mut state.gfx, size_log, scale, now_secs)
        };
        let Some(state) = &mut self.state else {
            return Err("no window".into());
        };
        let rgba = state
            .gfx
            .render_offscreen(&cmds, scale, crate::wui::theme::CLEAR)?;
        let (w, h) = state.gfx.physical_size();
        println!(
            "wui: shot backend {}: {}",
            state.gfx.kind(),
            state.gfx.description()
        );
        eprintln!("wui: shot buffer {w}x{h}, size_log {:.0}x{:.0}", size_log.0, size_log.1);
        write_shot(path, w, h, rgba)?;
        Ok(())
    }

    fn print_summary(&self) {
        let s = &self.stats;
        let pct = |v: &[f32], p: f32| -> f32 {
            if v.is_empty() {
                return 0.0;
            }
            let mut sorted = v.to_vec();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
            sorted[((sorted.len() - 1) as f32 * p) as usize]
        };
        let avg = |v: &[f32]| -> f32 {
            if v.is_empty() {
                0.0
            } else {
                v.iter().sum::<f32>() / v.len() as f32
            }
        };
        let es = self.engine.stats;
        let f = self.stats.first.unwrap_or([0.0; 7]);
        println!(
            "bench: {} frames ({} rendered, {} skipped identical)\n\
             part                  p50      p95    first\n\
             scene build        {:7.3}  {:7.3}  {:7.3}\n\
               shaping          {:7.3}  {:7.3}  {:7.3}\n\
               rasterise        {:7.3}  {:7.3}  {:7.3}\n\
               atlas upload     {:7.3}  {:7.3}  {:7.3}\n\
             expand to verts    {:7.3}  {:7.3}  {:7.3}\n\
             submit             {:7.3}  {:7.3}  {:7.3}\n\
             present            {:7.3}  {:7.3}  {:7.3}\n\
             frame interval     {:7.3}  {:7.3}\n\
             uploads {} glyphs | draws {} | quads {}\n\
             engine: {} shape misses, {} edge flattens, {} glyph fills",
            s.rendered + s.skipped,
            s.rendered,
            s.skipped,
            pct(&s.build_ms, 0.5),
            pct(&s.build_ms, 0.95),
            f[0],
            pct(&s.shape_ms, 0.5),
            pct(&s.shape_ms, 0.95),
            f[1],
            pct(&s.raster_ms, 0.5),
            pct(&s.raster_ms, 0.95),
            f[2],
            pct(&s.upload_ms, 0.5),
            pct(&s.upload_ms, 0.95),
            f[3],
            pct(&s.expand_ms, 0.5),
            pct(&s.expand_ms, 0.95),
            f[4],
            pct(&s.submit_ms, 0.5),
            pct(&s.submit_ms, 0.95),
            f[5],
            pct(&s.present_ms, 0.5),
            pct(&s.present_ms, 0.95),
            f[6],
            pct(&s.intervals_ms, 0.5),
            pct(&s.intervals_ms, 0.95),
            s.uploads,
            s.draws,
            s.quads,
            es.shape_misses,
            es.edge_misses,
            es.raster_misses,
        );
        let _ = avg(&s.intervals_ms);
        let max_of = |v: &[f32]| v.iter().cloned().fold(0.0f32, f32::max);
        println!(
            "term: input to present p95 {:.2} ms (max {:.2}, {} samples) | frame interval p95 {:.2} ms (max {:.2}, {} frames) | peak rss {} MB",
            pct(&s.input_ms, 0.95),
            max_of(&s.input_ms),
            s.input_ms.len(),
            pct(&s.intervals_ms, 0.95),
            max_of(&s.intervals_ms),
            s.intervals_ms.len(),
            peak_rss_mb(),
        );
        if let Some((i, v)) = s
            .intervals_ms
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        {
            println!("term: longest gap {v:.2} ms at frame {i} of {}", s.intervals_ms.len());
        }
        if !s.bytes_frame.is_empty() {
            let total: f32 = s.bytes_frame.iter().sum();
            let over = s.bytes_frame.iter().filter(|b| **b > 0.0).count();
            println!(
                "term: bytes read {total:.0} over {} frames ({} carried bytes), bytes/frame p95 {:.0} max {:.0} | parse ms/frame p95 {:.2} max {:.2} | drain ms/frame p95 {:.2} max {:.2} ({} drains)",
                s.bytes_frame.len(),
                over,
                pct(&s.bytes_frame, 0.95),
                max_of(&s.bytes_frame),
                pct(&s.parse_frame, 0.95),
                max_of(&s.parse_frame),
                pct(&s.drain_ms, 0.95),
                max_of(&s.drain_ms),
                s.drain_ms.len(),
            );
        }
        if let Some((count, seen)) = self.demo.term_ignored() {
            let names = if seen.is_empty() {
                "none".to_string()
            } else {
                seen.join(", ")
            };
            println!(
                "term: controls refused {count} ({} distinct: {names})",
                seen.len()
            );
        }
    }
}

/// The high-water mark of this process's resident memory, in megabytes.
///
/// Peak, not current: a flood that allocates and frees has a low current
/// figure and still took the machine's memory while it ran. Read from the
/// kernel's own accounting rather than estimated from what we asked for.
fn peak_rss_mb() -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:")
            && let Some(kb) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()) {
                return kb / 1024;
            }
    }
    0
}

fn damage_log() -> bool {
    std::env::var_os("SIGHA_DAMAGE_LOG").is_some() || std::env::var_os("SIGHA_CPU_DAMAGE_LOG").is_some()
}

fn shot_extra_frames() -> u32 {
    std::env::var("SIGHA_SHOT_EXTRA_FRAMES")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

fn shot_press() -> Option<(f32, f32, MouseButton)> {
    let raw = std::env::var("SIGHA_SHOT_PRESS").ok()?;
    let mut it = raw.split(',');
    let x: f32 = it.next()?.trim().parse().ok()?;
    let y: f32 = it.next()?.trim().parse().ok()?;
    let button = match it.next().map(str::trim) {
        Some("right") => MouseButton::Right,
        _ => MouseButton::Left,
    };
    Some((x, y, button))
}

#[derive(Default)]
struct InputFlight {
    /// The first event of the flight and the last, each with the loop's
    /// arrival time and the server's own timestamp for that event. A flight
    /// can cover several events, so one span for the group says nothing about
    /// any single one of them; both ends are kept so the group's span and the
    /// last event's own latency can be told apart.
    first: Option<(Instant, u32)>,
    last: Option<(Instant, u32)>,
    events: u32,
    rounds: u32,
}

impl InputFlight {
    fn event(&mut self, now: Instant, server_ms: u32) {
        self.first.get_or_insert((now, server_ms));
        self.last = Some((now, server_ms));
        self.events += 1;
    }

    fn round(&mut self) {
        if self.first.is_some() {
            self.rounds += 1;
        }
    }

    fn finish(&mut self) -> Option<((Instant, u32), (Instant, u32), u32, u32)> {
        let first = self.first.take()?;
        let last = self.last.take().unwrap_or(first);
        let result = (first, last, self.events, self.rounds);
        self.events = 0;
        self.rounds = 0;
        Some(result)
    }
}

impl Shell {
    
    fn on_input(&mut self, ev: Event) -> bool {
        
        if ev == Event::Expose {
            self.on_expose();
            return false;
        }
        if ev == Event::Close {
            self.leaving("close requested by the window manager");
            return true;
        }
        // The X11 backend stamps each event with the server's own clock. A
        // backend without that stamp reports zero, and the flight recorder
        // then measures from the local clock alone.
        #[cfg(target_os = "linux")]
        let server_ms = crate::wui::x11::last_server_ms();
        #[cfg(not(target_os = "linux"))]
        let server_ms = 0;
        self.input_flight.event(Instant::now(), server_ms);
        
        if let Event::Modifiers { ctrl, .. } = &ev {
            self.ctrl = *ctrl;
        }
        
        if let Event::KeyCode { code, pressed: true } = &ev {
            let action = shortcut_action(
                self.ctrl,
                self.demo.shift_held(),
                self.demo.terminal_has_focus(),
                Some(*code),
            );
            if self.trace && self.ctrl {
                println!("wui: trace key={code} ctrl={} action={action}", self.ctrl);
            }
            if action != "none" {
                self.run_shortcut(action);
                return false;
            }
        }
        if self.trace
            && let Event::PointerDown { x, y, .. } | Event::PointerUp { x, y, .. } = &ev {
                println!(
                    "wui: trace {} logical=({:.1},{:.1}) hit={}",
                    if matches!(ev, Event::PointerDown { .. }) {
                        "down"
                    } else {
                        "up"
                    },
                    x,
                    y,
                    match self.demo.hit_name_at(*x, *y) {
                        Some(n) => n,
                        None => "none",
                    }
                );
            }
        self.demo.handle(&ev);
        // A press on the bar asks the window to do something the app cannot do
        // for itself. It is taken here, where the handle to the window lives,
        // and after the press has been handled: the app never holds that handle,
        // which is why the bar records the request instead of acting on it.
        match self.demo.take_win_action() {
            Some(crate::wui::demo::WinAction::Close) => {
                self.leaving("the bar's close button was pressed")
            }
            Some(crate::wui::demo::WinAction::Minimize) => {
                if let Some(s) = &self.state {
                    s.window.set_minimized();
                }
            }
            Some(crate::wui::demo::WinAction::Maximize) => {
                if let Some(s) = &self.state {
                    let on = !s.window.is_maximized();
                    s.window.set_maximized(on);
                }
            }
            None => {}
        }
        
        if let Some(s) = &self.state {
            s.window.request_redraw();
        }
        false
    }

    fn run_shortcut(&mut self, action: &str) {
        match action {
            "open-files" => self.demo.open_files(),
            "toggle-sidebar" => self.demo.toggle_compact(),
            "select-all" => self.demo.select_all(),
            "toggle-hidden" => self.demo.toggle_hidden(),
            "toggle-terminal" => self.demo.toggle_terminal(),
            "copy" => {
                if let Some(text) = self.demo.term_selection_text() {
                    // The window answers the request itself, from the pump that
                    // reads its own socket, so it takes the selection. Anything
                    // else on this platform is asked only when the window has no
                    // selection to offer.
                    let owned = match &mut self.state {
                        Some(s) => s.window.own_text(&text),
                        None => None,
                    };
                    if owned.is_none()
                        && let Some(clip) = self.clipboard.as_mut() {
                            clip.write_text(&text);
                        }
                }
            }
            "paste" => {
                self.demo.handle(&Event::PasteRequested);
                
                let text = self.clipboard.as_mut().and_then(|x| x.read_text());
                if let Some(text) = text {
                    self.demo.paste(text);
                }
            }
            _ => return,
        }
        if let Some(s) = &self.state {
            s.window.request_redraw();
        }
    }

    fn exposed(prev: &mut Vec<Cmd>) -> bool {
        prev.clear();
        true
    }

    fn on_expose(&mut self) {
        if let Some(s) = &mut self.state
            && Self::exposed(&mut s.prev_cmds) {
                s.window.request_redraw();
            }
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        if let Some(s) = &mut self.state {
            let before = s.gfx.physical_size();
            s.gfx.resize(width, height);
            s.size_log = (width as f32 / s.scale, height as f32 / s.scale);
            
            s.prev_cmds.clear();
            
            let after = s.gfx.physical_size();
            eprintln!(
                "wui: resized {width}x{height}, surface {before:?} -> {after:?}, size_log {:.0}x{:.0}",
                s.size_log.0, s.size_log.1
            );
            s.window.request_redraw();
        }
    }

    fn on_scale(&mut self, scale_factor: f64) {
        if let Some(s) = &mut self.state {
            s.scale = if scale_factor > 0.0 {
                scale_factor as f32
            } else {
                s.scale
            };
            
            let (pw, ph) = s.window.inner_size();
            if pw > 0 && ph > 0 {
                s.size_log = (pw as f32 / s.scale, ph as f32 / s.scale);
            }
            eprintln!(
                "wui: scale {:.3}, logical {:.0}x{:.0}",
                s.scale, s.size_log.0, s.size_log.1
            );
            let ev = Event::Scale(s.scale);
            self.demo.handle(&ev);
            s.prev_cmds.clear();
            s.window.request_redraw();
        }
    }

    fn open(&mut self, win: Win) -> bool {
        let (width, height) = win.inner_size();
        let handles = win.raw_handles();
        
        let asked = std::env::var("SIGHA_BACKEND").ok();
        let known = matches!(asked.as_deref(), None | Some("vulkan") | Some("cpu"));
        if !known {
            eprintln!(
                "wui: SIGHA_BACKEND={} is not a backend this tree has (vulkan or cpu)",
                asked.as_deref().unwrap_or("")
            );
        }
        let want_vk = !matches!(asked.as_deref(), Some("cpu"));
        let want_cpu = !matches!(asked.as_deref(), Some("vulkan"));
        let mut vk_err = String::new();
        let mut cpu_err = String::new();
        let mut started: Option<Box<dyn Backend>> = None;
        if want_vk {
            match handles {
                Some((d, h)) => {
                    match crate::gfx_vk::VkBackend::new(d, h, width.max(1), height.max(1)) {
                        Ok(be) => {
                            println!("wui: renderer vulkan: {}", be.description());
                            started = Some(Box::new(be));
                        }
                        Err(e) => vk_err = e,
                    }
                }
                None => vk_err = "no raw display/window handle".to_string(),
            }
        }
        if started.is_none() && want_cpu {
            match handles {
                Some((d, h)) => {
                    match crate::gfx_cpu::CpuBackend::new(d, h, width.max(1), height.max(1)) {
                        Ok(be) => {
                            println!("wui: renderer {}", be.description());
                            started = Some(Box::new(be));
                        }
                        Err(e) => cpu_err = e,
                    }
                }
                None => cpu_err = "no raw display/window handle".to_string(),
            }
        }
        let gfx: Box<dyn Backend> = match started {
            Some(g) => g,
            None => {
                eprintln!(
                    "wui: no renderer started: vulkan {}; cpu {}",
                    if vk_err.is_empty() { "not tried" } else { vk_err.as_str() },
                    if cpu_err.is_empty() { "not tried" } else { cpu_err.as_str() },
                );
                
                if let Some(req) = asked.as_deref().filter(|_| known) {
                    let err = if req == "vulkan" { vk_err.as_str() } else { cpu_err.as_str() };
                    eprintln!("wui: {}", crate::gfx_backend::init_failure(req, err));
                    self.leaving("requested backend failed");
                    std::process::exit(2);
                }
                if !known {
                    self.leaving("SIGHA_BACKEND value refused");
                    std::process::exit(2);
                }
                return self.backend_failed();
            }
        };
        if !known {
            eprintln!(
                "wui: failing the run: SIGHA_BACKEND={} is not vulkan or cpu",
                asked.as_deref().unwrap_or("")
            );
            self.leaving("SIGHA_BACKEND value refused");
            std::process::exit(2);
        }
        
        println!("wui: window backend {}, gpu {}", win.backend_name(), gfx.description());
        
        let chosen = gfx.kind();
        let requested = asked.clone();
        
        let why = match asked.as_deref() {
            Some(v) => format!("asked for {v}"),
            None if vk_err.is_empty() => {
                "no SIGHA_BACKEND set, so our Vulkan backend was tried first and ran".to_string()
            }
            None => format!(
                "no SIGHA_BACKEND set and Vulkan did not start ({vk_err}), so our CPU backend runs"
            ),
        };
        println!("wui: backend {chosen}: {why}");
        
        if let Err(why) = crate::gfx_backend::backend_ok(requested.as_deref(), chosen) {
            eprintln!("wui: {why}");
            self.leaving("backend choice refused");
            std::process::exit(2);
        }
        
        let forced_scale = std::env::var("SIGHA_SCALE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|s| *s > 0.0);
        let (scale, scale_source) = match win.scale() {
            Some(s) if s > 0.0 => (s as f32, "the display's own scale"),
            _ => match forced_scale {
                Some(s) => (s, "SIGHA_SCALE"),
                None => (1.0, "no source, 1.0"),
            },
        };
        let (pw, ph) = win.inner_size();
        self.state = Some(State {
            window: win,
            gfx,
            scale,
            size_log: (pw as f32 / scale, ph as f32 / scale),
            prev_cmds: Vec::new(),
            last_present: Instant::now(),
        });
        if let Some(s) = &self.state {
            
            let (sw, sh) = s.gfx.physical_size();
            eprintln!(
                "wui: surface {sw}x{sh}, inner {pw}x{ph}, visible {}, scale {scale} from {scale_source}",
                s.window.is_visible(),
            );
            s.window.request_redraw();
        }
        false
    }

    fn backend_failed(&mut self) -> bool {
        self.leaving("gpu init failed");
        if self.opts.shot.is_some() {
            eprintln!("wui: shot refused: no backend could draw");
            std::process::exit(3);
        }
        true
    }

}

fn own_session() -> Option<&'static str> {
    #[cfg(windows)]
    {
        
        return Some("win32");
    }
    #[cfg(target_os = "macos")]
    {
        
        return Some("macos");
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            Some("wayland")
        } else if std::env::var_os("DISPLAY").is_some() {
            Some("x11")
        } else {
            None
        }
    }
}

fn after_failed_open(kind: &'static str, display_set: bool) -> Option<&'static str> {
    if kind == "wayland" && display_set {
        Some("x11")
    } else {
        None
    }
}

fn open_window_with_fallback(
    kind: &'static str,
    opts: &DemoOpts,
) -> Result<(Win, &'static str), String> {
    match open_own_window(kind, opts) {
        Ok(win) => Ok((win, kind)),
        Err(e) => match after_failed_open(kind, std::env::var_os("DISPLAY").is_some()) {
            Some(next) => {
                eprintln!(
                    "wui: our own {kind} window: {e}; opening an {next} window instead, because DISPLAY is set"
                );
                open_own_window(next, opts)
                    .map(|win| (win, next))
                    .map_err(|e| format!("our own {next} window: {e}"))
            }
            None => Err(format!("our own {kind} window: {e}")),
        },
    }
}

fn open_own_window(kind: &str, opts: &DemoOpts) -> Result<Win, String> {
    #[cfg(target_os = "linux")]
    {
        match kind {
            "wayland" => super::wl_win::Window::open(
                "sigha",
                "sigha",
                (opts.width, opts.height),
                (MIN_W as u32, MIN_H as u32),
            )
                .map(Win::Wayland),
            _ => X11Win::open("sigha", opts.width, opts.height, (MIN_W as u32, MIN_H as u32))
                .map(Win::X11),
        }
    }
    #[cfg(windows)]
    {
        let _ = kind;
        super::win32::Win32Win::open(
            "sigha",
            opts.width,
            opts.height,
            (MIN_W as u32, MIN_H as u32),
        )
        .map(Win::Win32)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = kind;
        super::mac::MacWin::open("sigha", opts.width, opts.height, (MIN_W as u32, MIN_H as u32))
            .map(Win::Mac)
    }
}

fn event_kind(ev: &Event) -> &'static str {
    match ev {
        Event::PointerMove { .. } => "move",
        Event::PointerDown { .. } => "down",
        Event::PointerUp { .. } => "up",
        Event::Scroll { .. } => "scroll",
        Event::Key { .. } => "key",
        Event::KeyCode { .. } => "keycode",
        Event::Text(_) => "text",
        Event::PasteRequested => "paste",
        Event::FileDrop { .. } => "drop",
        Event::FileHover { .. } => "hover",
        Event::Modifiers { .. } => "modifiers",
        Event::Resize { .. } => "resize",
        Event::Expose => "expose",
        Event::Scale(_) => "scale",
        Event::Close => "close",
    }
}

fn owes_frame(woke: bool, jobs_running: bool) -> bool {
    woke || jobs_running
}

/// Whether the loop stops after the input it has just taken.
///
/// A press on the bar asks the window to do something the app cannot do for
/// itself, and one of those answers is to leave: the reason it leaves behind is
/// the only flag that ends a run from the bar. The read lives here, in one
/// named place the loop calls and a test can call, because the defect this
/// replaces was exactly that gap: the press recorded a reason and nothing read
/// it, so the window stayed open and the program ran on.
pub(crate) fn leaves_now(exit_reason: Option<&'static str>) -> bool {
    exit_reason.is_some()
}

fn run_own_loop(opts: DemoOpts, fonts: Fonts, win: Win) -> Res<()> {
    let mut shell = Shell::new(opts, fonts);
    let waker = std::sync::Arc::new(Waker::new()?);
    shell.demo.set_waker(std::sync::Arc::clone(&waker));
    if shell.open(win) {
        return Ok(());
    }
    
    let mut first = false;
    shell.demo.preview_drawn();
    shell.render_frame(&mut first);
    if first {
        return Ok(());
    }
    shell.frames += 1;
    let busy = shell.opts.shot.is_some() || shell.opts.bench.is_some();
    
    let input_trace = std::env::var_os("SIGHA_INPUT_TRACE").is_some();
    if input_trace {
        let (fd, polls, scale) = match &shell.state {
            Some(s) => (
                s.window.fd().is_some(),
                s.window.polls(),
                s.window.scale().unwrap_or(1.0),
            ),
            None => (false, false, 1.0),
        };
        println!(
            "wui: input trace: session={}, window fd={fd}, polls={polls}, scale={scale}",
            own_session().unwrap_or("none")
        );
    }
    loop {
        
        let timeout = if busy {
            Some(std::time::Duration::from_millis(0))
        } else if let Some(dl) = shell.idle_deadline {
            let left = dl.saturating_duration_since(Instant::now());
            Some(left)
        } else if shell.demo.jobs_running() {
            Some(std::time::Duration::from_millis(50))
        } else {
            None
        };
        
        let timeout = match (&shell.state, timeout) {
            (Some(s), t) if s.window.polls() => {
                let cap = std::time::Duration::from_millis(8);
                Some(t.map_or(cap, |t| t.min(cap)))
            }
            (_, t) => t,
        };
        let mut fds = vec![waker.fd()];
        if let Some(s) = &shell.state
            && let Some(fd) = s.window.fd() {
                fds.push(fd);
            }
        // The terminal's pty is one more thing that can wake this loop. It is
        // read here, not on a thread of its own, so the bytes that reach the
        // grid are the bytes the loop saw and nothing has to be locked.
        let term_fd = shell.demo.term_fd();
        if let Some(fd) = term_fd {
            fds.push(fd);
        }
        let ready = wake::wait(&fds, timeout)?;
        let woke = ready.contains(&waker.fd());
        waker.drain();
        let term_ready = match term_fd {
            Some(fd) => ready.contains(&fd),
            None => false,
        };
        if term_ready {
            let t_drain = Instant::now();
            shell.demo.drain_term();
            shell
                .stats
                .drain_ms
                .push(t_drain.elapsed().as_secs_f32() * 1000.0);
        }
        
        let pumped = match &mut shell.state {
            Some(s) => s.window.pump(),
            None => break,
        };
        if input_trace && !pumped.events.is_empty() {
            let kinds: Vec<&str> = pumped.events.iter().map(event_kind).collect();
            println!("wui: input trace: {} event(s): {}", kinds.len(), kinds.join(","));
        }
        let mut quit = false;
        for ev in pumped.events {
            match ev {
                Event::Resize { w, h } => shell.on_resize(w as u32, h as u32),
                Event::Scale(sc) => shell.on_scale(sc as f64),
                other => {
                    if shell.on_input(other) {
                        quit = true;
                        break;
                    }
                }
            }
        }
        shell.input_flight.round();
        if quit {
            break;
        }
        if leaves_now(shell.exit_reason) {
            break;
        }
        if pumped.destroyed {
            shell.leaving("the window was destroyed");
            break;
        }
        if let Some(dl) = shell.idle_deadline
            && Instant::now() >= dl {
                shell.leaving("idle finished");
                break;
            }
        let redraw = match &shell.state {
            Some(s) => s.window.take_redraw(),
            None => false,
        };
        if redraw || term_ready || owes_frame(woke, shell.demo.jobs_running()) {
            shell.demo.preview_drawn();
            shell.render_frame(&mut quit);
            shell.frames += 1;
            if quit {
                break;
            }
            
            if let Some(path) = shell.opts.shot.clone() {
                let n = shell.frames;
                if n == 6 {
                    
                    if let Some((x, y, button)) = shot_press() {
                        shell.demo.handle(&Event::PointerMove { x, y });
                        shell.demo.handle(&Event::PointerDown { x, y, button });
                        shell.demo.handle(&Event::PointerUp { x, y, button });
                    }
                } else if n >= 8 + shot_extra_frames() {
                    
                    if shell.demo.jobs_running() && shell.shot_settle > 0 {
                        shell.shot_settle -= 1;
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        if let Some(s) = &shell.state {
                            s.window.request_redraw();
                        }
                        continue;
                    }
                    match shell.save_shot(&path) {
                        Ok(()) => shell.leaving("shot saved"),
                        Err(e) => {
                            
                            eprintln!("wui: shot failed: {e}");
                            std::process::exit(3);
                        }
                    }
                    break;
                }
            }
            if let Some(max) = shell.opts.bench
                && shell.frames >= max {
                    shell.print_summary();
                    shell.leaving("bench finished");
                    break;
                }
            if busy
                && let Some(s) = &shell.state {
                    s.window.request_redraw();
                }
        }
    }
    if shell.opts.bench.is_some() || shell.opts.idle.is_some() {
        shell.print_summary();
    }
    if shell.exit_reason.is_none() {
        eprintln!(
            "wui: loop ended after {} frames, no exit was requested",
            shell.frames
        );
    }
    Ok(())
}

pub fn run(opts: DemoOpts, fonts: Fonts) -> Res<()> {
    let Some(kind) = own_session() else {
        
        if opts.shot.is_some() {
            return headless_shot(opts, fonts);
        }
        return Err("no display: neither WAYLAND_DISPLAY nor DISPLAY is set".to_string());
    };
    let (win, kind) = open_window_with_fallback(kind, &opts)?;
    println!("wui: loop ours ({kind})");
    run_own_loop(opts, fonts, win)
}

pub fn headless_shot(opts: DemoOpts, fonts: Fonts) -> Res<()> {
    let path = opts.shot.clone().ok_or_else(|| "no shot path".to_string())?;
    let scale = std::env::var("SIGHA_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0);
    let size_log = (opts.width as f32, opts.height as f32);
    let pw = (size_log.0 * scale).round().max(1.0) as u32;
    let ph = (size_log.1 * scale).round().max(1.0) as u32;
    let mut gfx: Box<dyn Backend> = Box::new(crate::gfx_cpu::CpuBackend::headless(pw, ph));
    let asked = std::env::var("SIGHA_BACKEND").ok();
    let why = match asked.as_deref() {
        Some(v) => format!("asked for {v}"),
        None => "no SIGHA_BACKEND set and no display, so the CPU raster path draws".to_string(),
    };
    println!("wui: backend {}: {why}", gfx.kind());
    if let Err(why) = crate::gfx_backend::backend_ok(asked.as_deref(), gfx.kind()) {
        eprintln!("wui: {why}");
        std::process::exit(2);
    }
    let term_cmd = opts.term.cmd.clone();
    let mut shell = Shell::new(opts, fonts);
    let scene = std::env::var("SIGHA_SCENE").unwrap_or_default();
    let (cmds, _) = if scene == "text2" {
        (Shell::scene_dense_text(&mut *gfx, size_log, scale), 0u32)
    } else if scene == "clip3" {
        (Shell::scene_clip_probe(&mut *gfx, size_log, scale), 0u32)
    } else if scene == "geom" {
        (Shell::scene_geom(&mut *gfx, size_log, scale), 0u32)
    } else if scene == "scroll" || scene == "page5" {
        let offset = Shell::scroll_offset();
        let cmds = if scene == "scroll" {
            Shell::scene_scroll(&mut *gfx, size_log, scale, offset).0
        } else {
            Shell::scene_page(&mut *gfx, size_log, scale, offset).0
        };
        (cmds, 0u32)
    } else if scene == "term" {
        // The terminal's face and grid, painted by the code the window paints,
        // so the picture the visual check looks at is the real one.
        shell.demo.toggle_terminal();
        let cmd = term_cmd.unwrap_or_else(|| "echo hello from the terminal".to_string());
        if let Some(t) = shell.demo.term_mut() {
            term_probe::drive(t, &cmd, 200, 5000);
        }
        shell.demo.scene(&mut shell.engine, &mut *gfx, size_log, scale, 0)
    } else {
        shell.demo.scene(&mut shell.engine, &mut *gfx, size_log, scale, 0)
    };
    let rgba = gfx.render_offscreen(&cmds, scale, [0.11, 0.11, 0.14, 1.0])?;
    println!("wui: shot backend {}: {}", gfx.kind(), gfx.description());
    write_shot(&path, pw, ph, rgba)?;
    println!("wui: shot written {path}");
    Ok(())
}

fn write_shot(path: &str, w: u32, h: u32, rgba: Vec<u8>) -> Res<()> {
    let pix = crate::pix::Rgba8::from_raw(w, h, rgba)
        .ok_or_else(|| "shot buffer size mismatch".to_string())?;
    // A capture lands where it was asked, or it fails. Every other write in
    // this program refuses to replace a file, which is right for a conversion:
    // the file at that name is somebody's work. A capture is the opposite, its
    // name is the argument and the picture at it is what a person opens, so a
    // write that quietly took a numbered name left the old picture standing
    // under the name it reported. Clearing the name first is what makes the
    // landing at that name possible.
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {}", path, e)),
    }
    crate::imgconv::save_pix(&crate::pix::Pix::Rgba8(pix), path)
        .map_err(|e| format!("save {path}: {e}"))?;
    Ok(())
}

fn area(r: (f32, f32, f32, f32)) -> f32 {
    r.2.max(0.0) * r.3.max(0.0)
}

/// The smallest rect that holds both, when either may be absent.
fn merge(
    a: Option<(f32, f32, f32, f32)>,
    b: Option<(f32, f32, f32, f32)>,
) -> Option<(f32, f32, f32, f32)> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
            let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
        (Some(r), None) | (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

/// A logical rect as the device rect the backend takes, clamped to the surface.
fn phys(
    r: (f32, f32, f32, f32),
    scale: f32,
    w: u32,
    h: u32,
) -> (u32, u32, u32, u32) {
    let x0 = (r.0 * scale).floor().max(0.0) as u32;
    let y0 = (r.1 * scale).floor().max(0.0) as u32;
    let x1 = (((r.0 + r.2) * scale).ceil() as u32 + 2).min(w);
    let y1 = (((r.1 + r.3) * scale).ceil() as u32 + 2).min(h);
    let x0 = x0.min(x1.saturating_sub(1));
    let y0 = y0.min(y1.saturating_sub(1));
    (x0, y0, x1 - x0, y1 - y0)
}

fn blit_is_worth_it(
    repaint: Option<(u32, u32, u32, u32)>,
    dirty_log: (f32, f32, f32, f32),
    scale: f32,
) -> bool {
    let area = |r: (f32, f32, f32, f32)| r.2.max(0.0) * r.3.max(0.0);
    match repaint {
        Some(r) => {
            area((r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32))
                < area(dirty_log) * scale * scale
        }
        None => false,
    }
}

pub(crate) fn shortcut_action(
    ctrl: bool,
    shift: bool,
    in_terminal: bool,
    code: Option<u16>,
) -> &'static str {
    if !ctrl {
        return "none";
    }
    // In the terminal a ctrl and a letter belongs to the program running there:
    // that is how a shell moves along the line it is editing (ctrl+a to its
    // start, ctrl+e to its end, ctrl+k to cut the rest) and how an editor takes
    // a block (ctrl+v). Taking those for the window leaves a person editing a
    // command line with a key that does nothing, and no way to tell that from
    // the shell ignoring them. The window takes the shifted forms instead, which
    // is what a terminal does for its own keys.
    if in_terminal {
        return match (shift, code) {
            (true, Some(46)) => "copy",
            (true, Some(47)) => "paste",
            (true, Some(20)) => "toggle-terminal",
            _ => "none",
        };
    }
    match code {
        
        Some(24) => "open-files",
        Some(48) => "toggle-sidebar",
        Some(47) => "paste",
        Some(30) => "select-all",
        Some(35) => "toggle-hidden",
        // The terminal. Free before this work: nothing else bound it.
        Some(20) => "toggle-terminal",
        _ => "none",
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::shortcut_action;

    // The physical keys the window reports: 30 is a, 35 is h, 47 is v, 20 is t.
    #[test]
    fn in_the_terminal_a_ctrl_letter_is_the_childs() {
        for code in [30, 35, 47, 48, 24] {
            assert_eq!(shortcut_action(true, false, true, Some(code)), "none");
        }
    }

    #[test]
    fn in_the_terminal_the_window_takes_the_shifted_forms() {
        assert_eq!(shortcut_action(true, true, true, Some(47)), "paste");
        assert_eq!(shortcut_action(true, true, true, Some(20)), "toggle-terminal");
    }

    #[test]
    fn outside_the_terminal_the_window_keeps_its_shortcuts() {
        assert_eq!(shortcut_action(true, false, false, Some(30)), "select-all");
        assert_eq!(shortcut_action(true, false, false, Some(47)), "paste");
        assert_eq!(shortcut_action(true, false, false, Some(20)), "toggle-terminal");
        assert_eq!(shortcut_action(false, true, false, Some(30)), "none");
    }
}

#[cfg(test)]
mod damage_tests {
    use super::*;
    use crate::wui::draw::Cmd;

    fn quad(x: f32, y: f32, w: f32, h: f32) -> Cmd {
        Cmd::Rect { x, y, w, h, color: [0.0, 0.0, 0.0, 1.0] }
    }

    fn damaged(
        old: &[Cmd],
        new: &[Cmd],
        pane: Option<(f32, f32, f32, f32)>,
    ) -> Option<(f32, f32, f32, f32)> {
        let (inside, outside) = Shell::dirty_region(old, new, pane);
        merge(inside, outside)
    }

    #[test]
    fn an_unchanged_frame_marks_nothing() {
        let a = vec![quad(0.0, 536.0, 60.0, 20.0)];
        assert_eq!(damaged(&a, &a, None), None);
    }

    #[test]
    fn a_line_that_gets_shorter_marks_the_tail_it_used_to_cover() {
        // the status line loses its last word: the new frame ends at 600, the
        // old one ended at 700, and the surface between them has to be redrawn
        let old = vec![quad(0.0, 536.0, 60.0, 20.0), quad(670.0, 536.0, 30.0, 20.0)];
        let new = vec![quad(0.0, 536.0, 60.0, 20.0), quad(540.0, 536.0, 60.0, 20.0)];
        let (x, y, w, h) = damaged(&old, &new, None).expect("a changed frame marks something");
        assert!(x <= 540.0 && y <= 536.0, "the region must start at the first change: {x},{y}");
        assert!(
            x + w >= 700.0,
            "the region stops at {:.0} and leaves the old tail on the surface",
            x + w
        );
        assert!(y + h >= 556.0, "the region must cover the line's height");
    }

    #[test]
    fn a_line_that_gets_longer_marks_the_new_tail() {
        let old = vec![quad(0.0, 536.0, 60.0, 20.0), quad(540.0, 536.0, 60.0, 20.0)];
        let new = vec![quad(0.0, 536.0, 60.0, 20.0), quad(540.0, 536.0, 160.0, 20.0)];
        let (x, _, w, _) = damaged(&old, &new, None).expect("a changed frame marks something");
        assert!(x + w >= 700.0, "the new tail must be repainted");
    }

    #[test]
    fn a_frame_that_loses_its_last_commands_marks_them() {
        let old = vec![quad(0.0, 536.0, 60.0, 20.0), quad(670.0, 536.0, 30.0, 20.0)];
        let new = vec![quad(0.0, 536.0, 60.0, 20.0)];
        let (x, _, w, _) = damaged(&old, &new, None).expect("a changed frame marks something");
        assert!(x + w >= 700.0, "the dropped commands must be repainted");
    }

    #[test]
    fn a_moving_thumb_does_not_enlarge_the_damage_inside_the_pane() {
        // The pane holds the scrolled text and the scrollbar lane sits to its
        // right. The text changes inside the pane and the thumb moves in its
        // lane. The two changes are in different places: the blit decision has
        // to see only the text, or a thumb that jumps the height of the window
        // turns every scroll into a full-window repaint.
        let pane = Some((0.0, 0.0, 600.0, 700.0));
        let old = vec![
            quad(0.0, 0.0, 600.0, 700.0),
            quad(0.0, 0.0, 100.0, 20.0),
            quad(610.0, 0.0, 10.0, 40.0),
        ];
        let new = vec![
            quad(0.0, 0.0, 600.0, 700.0),
            quad(0.0, 0.0, 140.0, 20.0),
            quad(610.0, 600.0, 10.0, 40.0),
        ];
        let (inside, outside) = Shell::dirty_region(&old, &new, pane);
        let inside = inside.expect("the text changed inside the pane");
        assert!(inside.0 + inside.2 <= 600.0, "inside damage must stay in the pane: {inside:?}");
        let outside = outside.expect("the thumb moved outside the pane");
        assert!(outside.0 >= 600.0, "outside damage starts at the lane: {outside:?}");
    }

    #[test]
    fn a_rect_that_crosses_the_pane_edge_is_repainted_whole() {
        // A line whose box hangs past the pane's right edge cannot be cut in
        // two: the half outside the pane would never be repainted.
        let pane = Some((0.0, 0.0, 600.0, 700.0));
        let old = vec![quad(0.0, 0.0, 580.0, 20.0)];
        let new = vec![quad(0.0, 0.0, 620.0, 20.0)];
        let (inside, outside) = Shell::dirty_region(&old, &new, pane);
        assert!(outside.is_some(), "the crossing rect goes to the outside union");
        let whole = merge(inside, outside).expect("something changed");
        assert!(whole.0 + whole.2 >= 620.0, "the outer part must be covered: {whole:?}");
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::after_failed_open;

    #[test]
    fn a_failed_wayland_window_falls_through_to_x11_when_display_is_set() {
        assert_eq!(
            after_failed_open("wayland", true),
            Some("x11"),
            "a stale WAYLAND_DISPLAY with a working DISPLAY must still give a window"
        );
    }

    #[test]
    fn a_failed_wayland_window_returns_when_there_is_no_display_to_fall_back_to() {
        assert_eq!(after_failed_open("wayland", false), None);
    }

    #[test]
    fn a_failed_x11_window_does_not_fall_through_to_itself() {
        assert_eq!(after_failed_open("x11", true), None);
    }
}

#[cfg(test)]
mod shot_tests {
    use super::*;

    // A capture lands where it was asked. Writing over a name that already had
    // a picture used to leave that picture in place and put the new one at a
    // numbered name, while the program reported the name it was given.
    #[test]
    fn a_second_capture_replaces_the_first_at_the_same_name() {
        let dir = std::env::temp_dir().join(format!("sigha-shot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("shot.png");
        let p = path.to_string_lossy().into_owned();

        let red = [255u8, 0, 0, 255].repeat(4);
        write_shot(&p, 2, 2, red).expect("first capture");
        let first = std::fs::read(&p).expect("file there");

        let blue = [0u8, 0, 255, 255].repeat(4);
        write_shot(&p, 2, 2, blue).expect("second capture");
        let second = std::fs::read(&p).expect("file there");
        assert_ne!(first, second, "the picture at the name is the new one");

        let mut beside: Vec<String> = std::fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        beside.sort();
        assert_eq!(beside, vec!["shot.png".to_string()], "one name, no numbered copy");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
