use std::collections::HashMap;
use std::time::Instant;

use fileconv::raw_handle::{RawDisplayHandle, RawWindowHandle};

use crate::draw_expand::{expand, ExpandParams};
use crate::gfx_backend::{Backend, FrameStats, PresentMode, RenderFail};
use fileconv::util::Res;
use sigha_raster::draw::{Cmd, TexId};
use crate::text::GlyphRaster;
use crate::tree::TextSink;
use sigha_raster::raster::{self, Stats as Profile};
#[cfg(target_os = "linux")]
use fileconv::x11_shm::X11Shm;

pub const ATLAS_ID: TexId = 1;
const ATLAS_START: u32 = 1024;
const ATLAS_MAX: u32 = 4096;

const PICTURES_MAX: usize = 4;

/// Live surfaces are counted apart from pictures.
///
/// A picture is evicted when it has not been seen for a while, which is right
/// for a page and wrong for a frame: a surface is redrawn every frame and the
/// page beside it is not, so one budget would let a stream eat the pages or a
/// page eat the stream depending on which painted first. Two, because the
/// window can show two panes and each can hold a player.
const SURFACES_MAX: usize = 2;

struct CpuAtlas {
    
    px: Vec<u8>,
    size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    map: HashMap<u64, [f32; 4]>,
}

impl CpuAtlas {
    fn new() -> CpuAtlas {
        let mut px = vec![0u8; (ATLAS_START * ATLAS_START) as usize];
        
        px[0] = 255;
        px[1] = 255;
        px[ATLAS_START as usize] = 255;
        px[ATLAS_START as usize + 1] = 255;
        CpuAtlas { px, size: ATLAS_START, cursor_x: 2, cursor_y: 2, row_h: 0, map: HashMap::new() }
    }

    fn white_uv(&self) -> [f32; 4] {
        let u = 0.5 / self.size as f32;
        [u, u, u, u]
    }

    /// The transparent texel beside the white one. A picture that samples it
    /// draws nothing, which is what a glyph with no room in the atlas should
    /// do: the run still lays out, because an advance comes from the shape and
    /// not from the raster.
    fn blank_uv(&self) -> [f32; 4] {
        let u = 2.5 / self.size as f32;
        let v = 0.5 / self.size as f32;
        [u, v, u, v]
    }

    fn alloc(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let (pw, ph) = (w.saturating_add(2), h.saturating_add(2));
        if pw > self.size || ph > self.size {
            return None;
        }
        if self.cursor_x + pw > self.size {
            self.cursor_x = 0;
            self.cursor_y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.cursor_y + ph > self.size {
            return None;
        }
        let pos = (self.cursor_x + 1, self.cursor_y + 1);
        self.cursor_x += pw;
        self.row_h = self.row_h.max(ph);
        Some(pos)
    }

    fn reset(&mut self) {
        self.cursor_x = 2;
        self.cursor_y = 2;
        self.row_h = 0;
        self.map.clear();
        
        let s = self.size as usize;
        self.px[0] = 255;
        self.px[1] = 255;
        self.px[2] = 0;
        self.px[s] = 255;
        self.px[s + 1] = 255;
    }

    fn grow(&mut self) {
        let size = self.size * 2;
        let mut px = vec![0u8; (size * size) as usize];
        px[0] = 255;
        px[1] = 255;
        px[2] = 0;
        px[size as usize] = 255;
        px[size as usize + 1] = 255;
        self.px = px;
        self.size = size;
        self.cursor_x = 2;
        self.cursor_y = 2;
        self.row_h = 0;
        self.map.clear();
    }
}

struct CpuPic {
    
    px: Vec<u8>,
    w: u32,
    h: u32,
    id: TexId,
    
    seen: u64,

    /// A surface is drawn again next frame and its pixels change; a picture is
    /// what it is. Only pictures are evicted by the picture budget, and only
    /// surfaces by the surface budget.
    live: bool,

    /// The frame this picture was uploaded for. A picture that the frame being
    /// built has already painted is not a candidate for eviction: taking it
    /// leaves a hole where that frame has already asked for it, and the render
    /// then reports success with a blank rectangle in the page.
    frame: u64,
}

enum TexRef<'a> {
    Atlas(&'a [u8], u32),
    Pic(&'a [u8], u32, u32),
}

trait PresentSink {
    fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String>;
    fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), String>;
}

#[cfg(target_os = "linux")]
impl PresentSink for crate::wl_shm::WlShm {
    fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String> {
        crate::wl_shm::WlShm::ensure(self, w, h)
    }
    fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), String> {
        crate::wl_shm::WlShm::put_band(self, y0, y1)
    }
}

#[cfg(target_os = "linux")]
impl PresentSink for X11Shm {
    fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String> {
        X11Shm::ensure(self, w, h).map_err(|e| e.to_string())
    }
    fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), String> {
        X11Shm::put_band(self, y0, y1).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
struct WinDib {
    hwnd: isize,
    fb: Vec<u8>,
    w: u32,
    h: u32,
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn StretchDIBits(
        hdc: isize,
        x_dest: i32,
        y_dest: i32,
        w_dest: i32,
        h_dest: i32,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        bits: *const std::ffi::c_void,
        bmi: *const BitmapInfoHeader,
        usage: u32,
        rop: u32,
    ) -> i32;
}

#[cfg(windows)]
impl WinDib {
    fn new(hwnd: isize, w: u32, h: u32) -> WinDib {
        WinDib { hwnd, fb: vec![0u8; (w as usize) * (h as usize) * 4], w, h }
    }

    fn header(&self) -> BitmapInfoHeader {
        BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: self.w as i32,
            bi_height: -(self.h as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, 
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        }
    }
}

#[cfg(windows)]
impl PresentSink for WinDib {
    fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String> {
        if (w, h) != (self.w, self.h) {
            self.w = w;
            self.h = h;
            self.fb = vec![0u8; (w as usize) * (h as usize) * 4];
        }
        Ok(self.fb.as_mut_ptr())
    }

    fn put_band(&mut self, y0: u32, y1: u32) -> Result<(), String> {
        let rows = y1.saturating_sub(y0);
        if rows == 0 {
            return Ok(());
        }
        let header = self.header();
        let row_bytes = self.w as usize * 4;
        let start = y0 as usize * row_bytes;
        unsafe {
            let hdc = GetDC(self.hwnd);
            if hdc == 0 {
                return Err("GetDC returned null".to_string());
            }
            let got = StretchDIBits(
                hdc,
                0,
                y0 as i32,
                self.w as i32,
                rows as i32,
                0,
                y0 as i32,
                self.w as i32,
                rows as i32,
                self.fb.as_ptr().add(start) as *const std::ffi::c_void,
                &header,
                0,          
                0x00CC_0020, 
            );
            ReleaseDC(self.hwnd, hdc);
            if got == 0 {
                return Err("StretchDIBits drew nothing".to_string());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl PresentSink for crate::mac::LayerPresent {
    fn ensure(&mut self, w: u32, h: u32) -> Result<*mut u8, String> {
        Ok(crate::mac::LayerPresent::ensure(self, w, h))
    }

    fn put_band(&mut self, _y0: u32, _y1: u32) -> Result<(), String> {
        self.present()
    }
}

fn present_band(
    sink: &mut dyn PresentSink,
    fb: &[u8],
    w: u32,
    h: u32,
    y0: u32,
    y1: u32,
    stats: &mut FrameStats,
) -> Result<(), String> {
    let t = Instant::now();
    let ptr = sink.ensure(w, h)?;
    let seg = unsafe { std::slice::from_raw_parts_mut(ptr, (w as usize) * (h as usize) * 4) };
    let row_bytes = w as usize * 4;
    let (b0, b1) = (y0 as usize * row_bytes, y1 as usize * row_bytes);
    for (dst, src) in seg[b0..b1]
        .as_chunks_mut::<4>().0.iter_mut()
        .zip(fb[b0..b1].chunks_exact(4))
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
    stats.submit_ms = t.elapsed().as_secs_f32() * 1000.0;
    let t = Instant::now();
    sink.put_band(y0, y1)?;
    stats.present_ms = t.elapsed().as_secs_f32() * 1000.0;
    Ok(())
}

pub struct CpuBackend {
    desc: String,
    w: u32,
    h: u32,
    
    fb: Vec<u8>,
    atlas: CpuAtlas,
    pictures: HashMap<u64, CpuPic>,
    
    pic_tick: u64,
    next_pic: TexId,

    /// Frames rendered so far. An upload belongs to the frame after this one,
    /// which is how the budgets tell a picture in use from a stale one.
    frame: u64,
    shm: Option<Box<dyn PresentSink>>,
    upload_ms: f32,
    
    moved_rows: Option<(u32, u32)>,

    /// Set to the size of a glyph that found no room in the atlas. The atlas is
    /// grown or started over at the end of the frame, never in the middle of
    /// one: growing or resetting mid-frame leaves every glyph the frame has
    /// already asked for pointing at another glyph's pixels. The size is kept
    /// rather than a flag so the grow at the frame boundary can make enough
    /// room in one step instead of one doubling per frame.
    atlas_want: Option<(u32, u32)>,
    
    spans_dump: Vec<(TexId, (u32, u32, u32, u32, Vec<u8>))>,
    tris_dump: Vec<String>,
    dump_done: bool,
}

struct Shade {
    uv: [[f32; 2]; 3],
    col: [[f32; 4]; 3],
    /// The depth at each corner. A command with no depth of its own leaves
    /// them all at zero, so its corners tie and the first face to reach a
    /// pixel carries it.
    z: [f32; 3],
    
    solid: bool,
}

impl CpuBackend {
    
    #[cfg(target_os = "linux")]
    pub fn new(display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<CpuBackend, String> {
        let xid = match window {
            RawWindowHandle::Xlib(wh) => wh.window as u32,
            RawWindowHandle::Xcb(wh) => wh.window.get(),
            RawWindowHandle::Wayland(_) => {
                
                let (display, surface, shm) = crate::wl_win::shm_handles()
                    .ok_or_else(|| "cpu backend on wayland: no window on this thread".to_string())?;
                let p = crate::wl_shm::WlShm::connect(display, surface, shm);
                return Ok(CpuBackend::with_shm(
                    Some(Box::new(p)),
                    w,
                    h,
                    "cpu/shm (wayland)".to_string(),
                ));
            }
            _ => return Err("cpu backend needs an x11 window".to_string()),
        };
        let _ = display;
        let shm = X11Shm::connect(xid).map_err(|e| format!("cpu/x11 shm: {e}"))?;
        Ok(CpuBackend::with_shm(Some(Box::new(shm)), w, h, "cpu/shm (x11)".to_string()))
    }

    #[cfg(windows)]
    pub fn new(_display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<CpuBackend, String> {
        let hwnd = match window {
            RawWindowHandle::Win32(wh) => wh.window.get(),
            _ => return Err("cpu backend needs a win32 window".to_string()),
        };
        let dib = WinDib::new(hwnd, w, h);
        Ok(CpuBackend::with_shm(Some(Box::new(dib)), w, h, "cpu/gdi (win32)".to_string()))
    }

    #[cfg(target_os = "macos")]
    pub fn new(_display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<CpuBackend, String> {
        let view = match window {
            RawWindowHandle::AppKit(wh) => wh.ns_view.as_ptr(),
            _ => return Err("cpu backend needs an appkit window".to_string()),
        };
        let sink = crate::mac::LayerPresent::new(view, w, h);
        Ok(CpuBackend::with_shm(Some(Box::new(sink)), w, h, "cpu/layer (appkit)".to_string()))
    }

    pub fn headless(w: u32, h: u32) -> CpuBackend {
        CpuBackend::with_shm(None, w, h, "cpu (offscreen)".to_string())
    }

    fn with_shm(shm: Option<Box<dyn PresentSink>>, w: u32, h: u32, desc: String) -> CpuBackend {
        let (w, h) = (w.max(1), h.max(1));
        CpuBackend {
            desc,
            w,
            h,
            fb: vec![0u8; (w as usize) * (h as usize) * 4],
            atlas: CpuAtlas::new(),
            pictures: HashMap::new(),
            pic_tick: 0,
            next_pic: 2,
            frame: 0,
            shm,
            upload_ms: 0.0,
            moved_rows: None,
            atlas_want: None,
            spans_dump: Vec::new(),
            tris_dump: Vec::new(),
            dump_done: false,
        }
    }

    /// Called once a frame has been drawn. A frame that ran out of atlas room
    /// grows the atlas or starts it over here, where nothing in it depends on
    /// the atlas any more. Growing and resetting both used to happen in the
    /// middle of the frame instead, which left every glyph the frame had
    /// already asked for pointing at another glyph's pixels.
    fn end_frame(&mut self) {
        let Some((w, h)) = self.atlas_want.take() else {
            return;
        };
        let need = w.saturating_add(2).max(h.saturating_add(2));
        let before = self.atlas.size;
        while self.atlas.size < need && self.atlas.size < ATLAS_MAX {
            sigha_base::law!(limits, unclassified);
            self.atlas.grow();
        }
        if self.atlas.size == before {
            // Either the atlas is already big enough and full, or the glyph is
            // larger than the largest atlas. Growing cannot help in either
            // case, so everything else gets a fresh atlas.
            self.atlas.reset();
        }
    }

    fn sample_r8(px: &[u8], size: u32, u: f32, v: f32) -> f32 {
        let x = u * size as f32 - 0.5;
        let y = v * size as f32 - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let at = |ix: i32, iy: i32| -> f32 {
            let ix = ix.clamp(0, size as i32 - 1) as usize;
            let iy = iy.clamp(0, size as i32 - 1) as usize;
            px[iy * size as usize + ix] as f32 / 255.0
        };
        let (x0, y0) = (x0 as i32, y0 as i32);
        let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * fx;
        let bot = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * fx;
        top + (bot - top) * fy
    }

    fn sample_rgba(px: &[u8], w: u32, h: u32, u: f32, v: f32) -> [f32; 4] {
        let x = u * w as f32 - 0.5;
        let y = v * h as f32 - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let at = |ix: i32, iy: i32, c: usize| -> f32 {
            let ix = ix.clamp(0, w as i32 - 1) as usize;
            let iy = iy.clamp(0, h as i32 - 1) as usize;
            px[(iy * w as usize + ix) * 4 + c] as f32 / 255.0
        };
        let (x0, y0) = (x0 as i32, y0 as i32);
        let mut out = [0.0f32; 4];
        for (c, slot) in out.iter_mut().enumerate() {
            let top = at(x0, y0, c) + (at(x0 + 1, y0, c) - at(x0, y0, c)) * fx;
            let bot = at(x0, y0 + 1, c) + (at(x0 + 1, y0 + 1, c) - at(x0, y0 + 1, c)) * fx;
            *slot = top + (bot - top) * fy;
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn span_band(
        fb: &mut [u8],
        band_y0: u32,
        band_y1: u32,
        fw: u32,
        tris: &[raster::Triangle],
        shade: &[Shade],
        tex: &TexRef,
        clip: Option<(i32, i32, i32, i32)>,
        dump: bool,
        prof: &mut Profile,
        skip: u8,
        walk: &mut raster::SpanWalk,
        slanted: bool,
    ) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
        if tris.is_empty() {
            return None;
        }
        prof.spans += 1;
        prof.tris += tris.len() as u64;
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for t in tris {
            min_x = min_x.min(t.min_x);
            min_y = min_y.min(t.min_y);
            max_x = max_x.max(t.max_x);
            max_y = max_y.max(t.max_y);
        }
        let mut bx0 = (min_x.floor() as i32).clamp(0, fw as i32);
        let mut bx1 = (max_x.ceil() as i32).clamp(0, fw as i32);
        let mut by0 = (min_y.floor() as i32).max(band_y0 as i32);
        let mut by1 = (max_y.ceil() as i32).min(band_y1 as i32);
        
        if let Some((cx0, cy0, cx1, cy1)) = clip {
            let c = raster::Scissor::new(cx0, cy0, cx1, cy1);
            bx0 = bx0.max(c.x0);
            bx1 = bx1.min(c.x1);
            by0 = by0.max(c.y0);
            by1 = by1.min(c.y1);
        }
        if bx0 >= bx1 || by0 >= by1 {
            return None;
        }
        let (bw, bh) = ((bx1 - bx0) as u32, (by1 - by0) as u32);
        // A span whose edges are all axis-aligned keeps the point path: its
        // coverage is whole pixels and the sampler's rows are exact there, so
        // nothing about it should change. A span with a slanted edge does not:
        // the sampler lights whole pixels along that edge however far the edge
        // runs across them, which is the staircase. Those spans are swept for
        // coverage instead, and the sampler is used only to say what colour a
        // pixel is.
        let cov = if slanted {
            let edges = raster::tri_edges(tris);
            // The sweep works in sub-scanline space, so the shift that puts the
            // span's box at the tile's origin is a pixel offset scaled by the
            // sub-scanline count.
            let ss = raster::SS as f32;
            Some(raster::fill_edges_bbox(
                &edges,
                bw,
                bh,
                -(bx0 as f32) * ss,
                -(by0 as f32) * ss,
            ))
        } else {
            None
        };
        // The coverage of a pixel in the band, 255 where there is no tile.
        let cov_at = |lx: i32, ly: u32| -> u8 {
            match &cov {
                None => 255,
                Some(c) => {
                    // A pixel left of the band's box has no column in the
                    // tile. It used to be read as column 0, which painted the
                    // band's left edge with its neighbour's coverage.
                    //
                    // Nothing reaches this today: the span loop clips a widened
                    // span to the band's box before it asks for a column, so lx
                    // arrives non-negative. It is kept because it is what makes
                    // narrowing that clip safe. Whoever moves the clip should
                    // find this here rather than find out from the left edge of
                    // a slanted shape.
                    if lx < 0 {
                        return 0;
                    }
                    let (tx, ty) = (lx as u32, ly);
                    if tx < c.x || ty < c.y || tx >= c.x + c.w || ty >= c.y + c.h {
                        0
                    } else {
                        c.data[((ty - c.y) * c.w + (tx - c.x)) as usize]
                    }
                }
            }
        };
        let mut mask = if dump { Some(raster::Mask::new(bw, bh)) } else { None };
        prof.px_tests += (bw * bh) as u64;
        let hi_class = tris.len() > 8;
        if hi_class {
            prof.px_tests_hi += (bw * bh) as u64;
        }
        // One pixel is painted once. Two faces that share an edge both report
        // the pixel that edge runs through, and blending it twice leaves 0.99
        // of the colour where the shape covers 0.9. The face that carries a
        // pixel is the one nearest the eye at its centre: a list of faces is
        // one surface, and where two of them reach the same pixel the one in
        // front is what is seen. A command with no depth of its own puts every
        // corner at zero, so its faces tie and the first one to reach the
        // pixel carries it, which is what this did before there was a depth.
        let mut owner = vec![u32::MAX; bw as usize];
        let mut owner_z = vec![f32::INFINITY; bw as usize];
        for ly in 0..bh {
            owner.iter_mut().for_each(|o| *o = u32::MAX);
            owner_z.iter_mut().for_each(|z| *z = f32::INFINITY);
            let py = (by0 + ly as i32) as f32 + 0.5;
            
            let spans = walk.row(tris, py, bx0, bx1 - 1, hi_class, prof);
            // A sliver thinner than a pixel can have no pixel centre inside it,
            // and the sampler then reports nothing for a row the sweep covers:
            // a 0.4px stroke at a fractional angle drew 4 rows of the 20 it
            // covers, which is a dotted line. The tile is the record of what
            // the row covers, so a row the sampler skipped is drawn from it,
            // through the triangle that holds most of it.
            let mut from_tile: Option<(usize, i32, i32)> = None;
            if slanted && spans.is_empty() {
                let (mut tlo, mut thi, mut peak) = (i32::MAX, i32::MIN, (0i32, 0u8));
                for kx in 0..bw as i32 {
                    let cv = cov_at(kx, ly);
                    if cv == 0 {
                        continue;
                    }
                    tlo = tlo.min(kx);
                    thi = thi.max(kx);
                    if cv > peak.1 {
                        peak = (kx, cv);
                    }
                }
                if thi >= tlo {
                    let px = (bx0 + peak.0) as f32 + 0.5;
                    let mut owner = (0usize, f32::NEG_INFINITY);
                    for (i, t) in tris.iter().enumerate() {
                        let (l0, l1, l2) = t.weights(px, py);
                        let sum = l0.max(0.0) + l1.max(0.0) + l2.max(0.0);
                        if sum > owner.1 {
                            owner = (i, sum);
                        }
                    }
                    from_tile = Some((owner.0, bx0 + tlo, bx0 + thi));
                }
            }
            for &(ti, slo, shi) in spans.iter().chain(from_tile.iter()) {
                let t = &tris[ti];
                let sh = &shade[ti];
                // The widened span is clipped to the band's box. A shape that
                // starts outside the frame reaches column -1 here, and the
                // framebuffer index for that pixel overflowed: the program
                // stopped instead of drawing the part of the shape that is on
                // the page.
                //
                // The widening is not only a guard against that column: it is
                // what includes the partly covered pixel at the right edge of
                // a slanted shape. Remove it and the thing that changes is not
                // the left edge but the coverage on the right one. The clamp
                // on the low side is what keeps the index non-negative, and it
                // is the reason the negative-column guard in cov_at is never
                // reached.
                let (lo, hi) = if slanted {
                    ((slo - 1).max(bx0), (shi + 1).min(bx1 - 1))
                } else {
                    (slo, shi)
                };
                for lx in lo..=hi {
                    let kx = (lx - bx0).clamp(0, bw as i32 - 1) as usize;
                    let (l0, l1, l2) = t.weights(lx as f32 + 0.5, py);
                    let z = l0 * sh.z[0] + l1 * sh.z[1] + l2 * sh.z[2];
                    if z < owner_z[kx] {
                        owner_z[kx] = z;
                        owner[kx] = ti as u32;
                    }
                }
            }
            for (kx, &ti) in owner.iter().enumerate() {
                if ti == u32::MAX {
                    continue;
                }
                let cv = cov_at(kx as i32, ly);
                if cv == 0 {
                    continue;
                }
                let lx = bx0 + kx as i32;
                let ti = ti as usize;
                let t = &tris[ti];
                let sh = &shade[ti];
                    let px = lx as f32 + 0.5;
                    let (mut l0, mut l1, mut l2) = t.weights(px, py);
                    if slanted {
                        l0 = l0.max(0.0);
                        l1 = l1.max(0.0);
                        l2 = l2.max(0.0);
                        let s = l0 + l1 + l2;
                        if s > 0.0 {
                            l0 /= s;
                            l1 /= s;
                            l2 /= s;
                        } else {
                            l0 = 0.0;
                            l1 = 0.0;
                            l2 = 1.0;
                        }
                    }
                    if let Some(m) = &mut mask {
                        m.set((lx - bx0) as u32, ly, 255);
                    }
                    prof.covered += 1;
                    if hi_class {
                        prof.covered_hi += 1;
                    }
                    if skip == 2 {
                        
                        continue;
                    }
                    
                    let mut cc = [0.0f32; 4];
                    if sh.solid {
                        cc = sh.col[0];
                    } else {
                        for k in 0..4 {
                            cc[k] = l0 * sh.col[0][k] + l1 * sh.col[1][k] + l2 * sh.col[2][k];
                        }
                    }
                    
                    let src = if sh.solid && matches!(tex, TexRef::Atlas(..)) {
                        prof.solid += 1;
                        let a = cc[3];
                        [cc[0] * a, cc[1] * a, cc[2] * a, a]
                    } else {
                        prof.taps += match tex {
                            TexRef::Atlas(..) => 4,
                            TexRef::Pic(..) => 16,
                        };
                        let u = l0 * sh.uv[0][0] + l1 * sh.uv[1][0] + l2 * sh.uv[2][0];
                        let v = l0 * sh.uv[0][1] + l1 * sh.uv[1][1] + l2 * sh.uv[2][1];
                        match tex {
                            TexRef::Atlas(apx, size) => {
                                let a = Self::sample_r8(apx, *size, u, v) * cc[3];
                                [cc[0] * a, cc[1] * a, cc[2] * a, a]
                            }
                            TexRef::Pic(ppx, pw, ph) => {
                                let c = Self::sample_rgba(ppx, *pw, *ph, u, v);
                                let a = c[3] * cc[3];
                                [c[0] * a, c[1] * a, c[2] * a, a]
                            }
                        }
                    };
                    let di = ((by0 as u32 + ly - band_y0) as usize * fw as usize
                        + lx as usize)
                        * 4;
                    // The shape covers part of this pixel, so it contributes
                    // part of its colour. The sampler gave the whole pixel the
                    // colour at its centre; the sweep says how much of it the
                    // shape actually reaches.
                    let src = if cv == 255 {
                        src
                    } else {
                        let a = cv as f32 / 255.0;
                        [src[0] * a, src[1] * a, src[2] * a, src[3] * a]
                    };
                    if skip == 3 {
                        
                        std::hint::black_box(src);
                        continue;
                    }
                    if src[3] == 1.0 {
                        
                        prof.opaque += 1;
                    }
                    raster::blend_over_at(fb, di, src);
            }
        }

        let m = mask?.into_vec();
        Some((bx0 as u32, by0 as u32, bw, bh, m))
    }

    /// Renders a frame offscreen into a fresh buffer, on the caller's thread,
    /// with the frame cut into row bands across `threads` workers.
    ///
    /// `None` is the count the renderer uses for itself, read from the
    /// environment in one place. `Some(n)` forces n. A caller that wants a
    /// known number of bands passes it here rather than setting the variable:
    /// the variable is process wide, so a test that set it would change the
    /// count for every other test running beside it in the same binary, and a
    /// measurement that depends on which tests run beside it cannot be
    /// repeated.
    pub fn render_offscreen_with_threads(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        threads: Option<usize>,
    ) -> Res<Vec<u8>> {
        let mut stats = FrameStats::default();
        let _ = threads;
        self.rasterize_with_threads(cmds, scale, clear, &mut stats, threads, None);
        self.end_frame();
        #[cfg(feature = "devtools")]
        if let Some(dir) = std::env::var_os("SIGHA_CPU_DUMP") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).map_err(|e| format!("dump dir: {e}"))?;
            let mut index = String::new();
            for (i, (tex, (x, y, w, h, cov))) in self.spans_dump.iter().enumerate() {
                let img = fileconv::pix::L8::from_raw(*w, *h, cov.clone())
                    .ok_or_else(|| "dump image size".to_string())?;
                let path = dir.join(format!("span_{i:03}.png"));
                fileconv::png_write::save(&fileconv::pix::Pix::L8(img), &path.to_string_lossy())
                    .map_err(|e| format!("dump save: {e}"))?;
                index.push_str(&format!("span {i}: tex {tex}, bbox {x},{y} {w}x{h}\n"));
            }
            std::fs::write(dir.join("spans.txt"), index).map_err(|e| format!("dump index: {e}"))?;
            std::fs::write(dir.join("tris.txt"), self.tris_dump.join("\n"))
                .map_err(|e| format!("dump tris: {e}"))?;
        }
        Ok(self.fb.clone())
    }

    fn rasterize_rect(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        stats: &mut FrameStats,
        rect: (u32, u32, u32, u32),
    ) {
        self.rasterize_with_threads(cmds, scale, clear, stats, None, Some(rect));
        self.end_frame();
    }

    fn rasterize_with_threads(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        stats: &mut FrameStats,
        threads: Option<usize>,
        rows: Option<(u32, u32, u32, u32)>,
    ) {
        let t = Instant::now();
        let ex = expand(cmds, &ExpandParams { scale, white_tex: ATLAS_ID, white_uv: self.atlas.white_uv() });
        stats.quads = ex.quads;
        stats.draws = ex.batches.len() as u32;
        
        let ca = clear[3] as f32;
        let cpx = [
            (clear[0] as f32 * ca).clamp(0.0, 1.0),
            (clear[1] as f32 * ca).clamp(0.0, 1.0),
            (clear[2] as f32 * ca).clamp(0.0, 1.0),
            ca.clamp(0.0, 1.0),
        ];
        let cb = [
            (cpx[0] * 255.0 + 0.5) as u8,
            (cpx[1] * 255.0 + 0.5) as u8,
            (cpx[2] * 255.0 + 0.5) as u8,
            (cpx[3] * 255.0 + 0.5) as u8,
        ];
        let (rx0, ry0, rx1, ry1) = match rows {
            Some((a, b, c, d)) => (a.min(self.w), b.min(self.h), c.min(self.w), d.min(self.h)),
            None => (0, 0, self.w, self.h),
        };
        
        let damage = (rx0 as i32, ry0 as i32, rx1 as i32, ry1 as i32);
        if ry0 >= ry1 {
            stats.expand_ms = 0.0;
            return;
        }
        let row_bytes = self.w as usize * 4;
        let (r0, r1) = (ry0 as usize * row_bytes, ry1 as usize * row_bytes);
        
        let (c0, c1) = (rx0 as usize * 4, rx1 as usize * 4);
        for row in self.fb[r0..r1].chunks_exact_mut(row_bytes) {
            for px in row[c0..c1].as_chunks_mut::<4>().0 {
                px.copy_from_slice(&cb);
            }
        }
        let CpuBackend { fb, atlas, pictures, w: fw, h: fh, .. } = self;
        let (fw, _fh) = (*fw, *fh);
        
        let fb = &mut fb[r0..r1];
        #[cfg(feature = "devtools")]
        let mut dump: Option<Vec<(TexId, (u32, u32, u32, u32, Vec<u8>), String)>> =
            std::env::var_os("SIGHA_CPU_DUMP").map(|_| Vec::new());
        // Without the feature the switch that turns collection on does not
        // exist, so nothing is collected: the plumbing below is compiled but
        // never entered.
        #[cfg(not(feature = "devtools"))]
        let mut dump: Option<Vec<(TexId, (u32, u32, u32, u32, Vec<u8>), String)>> = None;
        if dump.is_some() && self.dump_done {
            dump = None;
        }
        self.dump_done = dump.is_some();

        let wuv = atlas.white_uv();
        let white = [wuv[0], wuv[1]];
        let render_band = |tris: &mut Vec<raster::Triangle>,
                           shade: &mut Vec<Shade>,
                           band: &mut [u8],
                           by0: u32,
                           by1: u32,
                           mut dump_out: Option<
            &mut Vec<(TexId, (u32, u32, u32, u32, Vec<u8>), String)>,
        >,
                           prof: &mut Profile,
                           skip: u8,
                           walk: &mut raster::SpanWalk| {
            for b in &ex.spans {
                let tex = if b.tex == ATLAS_ID {
                    TexRef::Atlas(&atlas.px, atlas.size)
                } else {
                    match pictures.values().find(|p| p.id == b.tex) {
                        Some(p) => TexRef::Pic(&p.px, p.w, p.h),
                        None => continue, 
                    }
                };
                tris.clear();
                shade.clear();
                let mut slanted = false;
                for i in (b.first_index..b.first_index + b.index_count).step_by(3) {
                    let mut p = [[0.0f32; 2]; 3];
                    let mut uv = [[0.0f32; 2]; 3];
                    let mut col = [[0.0f32; 4]; 3];
                    let mut z = [0.0f32; 3];
                    for k in 0..3 {
                        let idx =
                            ex.indices[(i + k as u32) as usize] as usize + b.vertex_offset as usize;
                        let (vp, vu, vc) = ex.vertex(idx);
                        p[k] = vp;
                        uv[k] = vu;
                        col[k] = vc;
                        z[k] = ex.depth(idx);
                    }
                    
                    let (tri, swapped) = match raster::Triangle::new(
                        raster::Pt::new(p[0][0], p[0][1]),
                        raster::Pt::new(p[1][0], p[1][1]),
                        raster::Pt::new(p[2][0], p[2][1]),
                    ) {
                        Some(v) => v,
                        None => continue, 
                    };
                    if swapped {
                        uv.swap(1, 2);
                        col.swap(1, 2);
                        z.swap(1, 2);
                    }
                    
                    let solid = uv[0] == white
                        && uv[1] == white
                        && uv[2] == white
                        && col[0] == col[1]
                        && col[1] == col[2];
                    // The point sampler is exact for a shape whose edges all
                    // lie on whole numbers in device pixels: every pixel is then
                    // wholly inside the shape or wholly outside it, and the
                    // sampler's rows say which. An edge anywhere else is not
                    // exact: at 20.5 the sampler lights a whole row where the
                    // shape covers half of the next one as well, and below one
                    // pixel it finds no pixel centre at all, so a 0.5px divider
                    // drew nothing. A shape with a slant, or with any edge
                    // between two pixels, is swept for coverage instead.
                    {
                        let base = b.first_index + ((i - b.first_index) / 6) * 6;
                        let mut xs: Vec<f32> = Vec::new();
                        let mut ys: Vec<f32> = Vec::new();
                        for k in 0..6u32 {
                            let ii = base + k;
                            if ii >= b.first_index + b.index_count {
                                break;
                            }
                            let idx =
                                ex.indices[ii as usize] as usize + b.vertex_offset as usize;
                            let (vp, _, _) = ex.vertex(idx);
                            if !xs.iter().any(|v| (*v - vp[0]).abs() < 1e-4) {
                                xs.push(vp[0]);
                            }
                            if !ys.iter().any(|v| (*v - vp[1]).abs() < 1e-4) {
                                ys.push(vp[1]);
                            }
                        }
                        let off_grid = xs
                            .iter()
                            .chain(ys.iter())
                            .any(|v| (v - v.round()).abs() > 1e-4);
                        if xs.len() > 2 || ys.len() > 2 || off_grid {
                            slanted = true;
                        }
                    }
                    tris.push(tri);
                    shade.push(Shade { uv, col, z, solid });
                }
                
                let clip = match b.clip {
                    Some((x, y, x1, y1)) => Some((
                        x.max(damage.0),
                        y.max(damage.1),
                        x1.min(damage.2),
                        y1.min(damage.3),
                    )),
                    None => Some(damage),
                };
                let covered = Self::span_band(
                    band,
                    by0,
                    by1,
                    fw,
                    tris,
                    shade,
                    &tex,
                    clip,
                    dump_out.is_some(),
                    prof,
                    skip,
                    walk,
                    slanted,
                );
                if let (Some(d), Some(c)) = (dump_out.as_deref_mut(), covered) {
                    let mut line = format!("tex {}", b.tex);
                    for t in tris.iter() {
                        let p = t.points();
                        line.push_str(&format!(
                            " | ({},{}) ({},{}) ({},{})",
                            p[0].x, p[0].y, p[1].x, p[1].y, p[2].x, p[2].y
                        ));
                    }
                    d.push((b.tex, c, line));
                }
            }
        };

        let skip = std::env::var("SIGHA_CPU_PROFILE")
            .ok()
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let mut prof = Profile::default();
        if let Some(mut d) = dump {
            
            let mut tris = Vec::new();
            let mut shade = Vec::new();
            let mut walk = raster::SpanWalk::new();
            render_band(&mut tris, &mut shade, fb, ry0, ry1, Some(&mut d), &mut prof, skip, &mut walk);
            self.spans_dump = d.iter().map(|(t, m, _)| (*t, m.clone())).collect();
            self.tris_dump = d.into_iter().map(|(_, _, s)| s).collect();
        } else {
            let rows = (ry1 - ry0) as usize;
            let want = threads.unwrap_or_else(fileconv::util::raster_threads).clamp(1, rows.max(1));
            if want <= 1 {
                let mut tris = Vec::new();
                let mut shade = Vec::new();
                let mut walk = raster::SpanWalk::new();
                render_band(
                    &mut tris,
                    &mut shade,
                    &mut fb[..],
                    ry0,
                    ry1,
                    None,
                    &mut prof,
                    skip,
                    &mut walk,
                );
            } else {
                let band_rows = rows / want; 
                let stride = fw as usize * 4 * band_rows;
                std::thread::scope(|s| {
                    let rb = &render_band;
                    let mut rest: &mut [u8] = &mut fb[..];
                    let mut by0 = ry0;
                    let mut handles = Vec::new();
                    while !rest.is_empty() {
                        let take = stride.min(rest.len());
                        let (head, tail) = rest.split_at_mut(take);
                        let rows_here = (head.len() / (fw as usize * 4)) as u32;
                        let by1 = by0 + rows_here;
                        handles.push(s.spawn(move || {
                            let mut tris = Vec::new();
                            let mut shade = Vec::new();
                            let mut walk = raster::SpanWalk::new();
                            let mut p = Profile::default();
                            rb(&mut tris, &mut shade, head, by0, by1, None, &mut p, skip, &mut walk);
                            p
                        }));
                        rest = tail;
                        by0 = by1;
                    }
                    for h in handles {
                        prof.merge(h.join().unwrap_or_default());
                    }
                });
            }
        }
        // Every upload from here until the next render belongs to the frame
        // after this one, so the budgets can tell a picture this frame paints
        // from one an earlier frame left behind.
        self.frame += 1;
        stats.expand_ms = t.elapsed().as_secs_f32() * 1000.0;
        if std::env::var_os("SIGHA_CPU_PROFILE").is_some() {
            eprintln!(
                "cpu profile: spans {} tris {} px_tests {} edge_tests {} covered {} solid {} opaque {} taps {} | hi: px {} edge {} cov {} | {} ms",
                prof.spans,
                prof.tris,
                prof.px_tests,
                prof.edge_tests,
                prof.covered,
                prof.solid,
                prof.opaque,
                prof.taps,
                prof.px_tests_hi,
                prof.edge_tests_hi,
                prof.covered_hi,
                stats.expand_ms,
            );
        }
    }
}

impl TextSink for CpuBackend {
    fn upload_glyph(&mut self, key: u64, raster: &GlyphRaster) -> (TexId, [f32; 4], bool) {
        if let Some(uv) = self.atlas.map.get(&key) {
            return (ATLAS_ID, *uv, false);
        }
        let t0 = Instant::now();
        let (w, h) = (raster.w, raster.h);
        let Some(pos) = self.atlas.alloc(w, h) else {
            // The atlas is full, or the glyph is larger than the largest atlas.
            // Either way there is no room for it in this frame, so it draws
            // nothing, and the frame ends by growing the atlas or starting it
            // over. Growing it here would replace the pixels of every glyph the
            // frame has already asked for, which is how the same zoomed view
            // used to draw text from the wrong glyphs instead of stopping on a
            // glyph it could not fit.
            self.atlas_want = Some((w, h));
            return (ATLAS_ID, self.atlas.blank_uv(), false);
        };
        if w > 0 && h > 0 {
            let s = self.atlas.size as usize;
            for row in 0..h as usize {
                let dst = (pos.1 as usize + row) * s + pos.0 as usize;
                let src = &raster.cov[row * w as usize..(row + 1) * w as usize];
                self.atlas.px[dst..dst + w as usize].copy_from_slice(src);
            }
        }
        let s = self.atlas.size as f32;
        let uv = [pos.0 as f32 / s, pos.1 as f32 / s, (pos.0 + w) as f32 / s, (pos.1 + h) as f32 / s];
        self.atlas.map.insert(key, uv);
        self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        (ATLAS_ID, uv, true)
    }

    fn upload_picture(&mut self, key: u64, w: u32, h: u32, rgba: &[u8]) -> Option<TexId> {
        if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
            return None;
        }
        self.pic_tick += 1;
        let now = self.pic_tick;
        let frame = self.frame + 1;
        if let Some(p) = self.pictures.get_mut(&key)
            && p.w == w && p.h == h {
                p.seen = now;
                p.frame = frame;
                return Some(p.id);
            }
        let here = self.frame;
        let kept = self.pictures
            .values()
            .filter(|p| !p.live && p.frame <= here)
            .count();
        sigha_base::law!(limits, unclassified);
        if kept >= PICTURES_MAX && !self.pictures.contains_key(&key)
            
            && let Some(old) = self
                .pictures
                .iter()
                .filter(|(_, p)| !p.live && p.frame <= here)
                .min_by_key(|(_, p)| p.seen)
                .map(|(k, _)| *k)
            {
                self.pictures.remove(&old);
            }
        self.pictures.remove(&key);
        let t0 = Instant::now();
        let id = self.next_pic;
        self.next_pic += 1;
        let px = rgba[..(w as usize) * (h as usize) * 4].to_vec();
        self.pictures.insert(key, CpuPic { px, w, h, id, seen: now, live: false, frame });
        self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        Some(id)
    }

    fn upload_surface(&mut self, key: u64, w: u32, h: u32, rgba: &[u8]) -> Option<TexId> {
        if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
            return None;
        }
        let n = (w as usize) * (h as usize) * 4;
        let t0 = Instant::now();
        self.pic_tick += 1;
        let now = self.pic_tick;
        let frame = self.frame + 1;

        let refreshed = self.pictures.get_mut(&key).map(|p| {
            if p.w == w && p.h == h {
                p.px.copy_from_slice(&rgba[..n]);
            } else {
                p.px.clear();
                p.px.extend_from_slice(&rgba[..n]);
                p.w = w;
                p.h = h;
            }
            p.live = true;
            p.seen = now;
            p.frame = frame;
            p.id
        });
        if let Some(id) = refreshed {
            self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
            return Some(id);
        }
        let here = self.frame;
        let live = self.pictures.values().filter(|p| p.live).count();
        sigha_base::law!(limits, unclassified);
        if live >= SURFACES_MAX
            && let Some(old) = self
                .pictures
                .iter()
                .filter(|(_, p)| p.live && p.frame <= here)
                .min_by_key(|(_, p)| p.seen)
                .map(|(k, _)| *k)
            {
                self.pictures.remove(&old);
            }
        let id = self.next_pic;
        self.next_pic += 1;
        let px = rgba[..n].to_vec();
        self.pictures.insert(key, CpuPic { px, w, h, id, seen: now, live: true, frame });
        self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        Some(id)
    }
}

impl Backend for CpuBackend {
    fn description(&self) -> &str {
        &self.desc
    }

    fn kind(&self) -> &'static str {
        "cpu"
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.w = width;
        self.h = height;
        self.fb.resize((width as usize) * (height as usize) * 4, 0);
    }

    fn physical_size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    fn present_mode(&self) -> PresentMode {
        PresentMode::Shm
    }

    fn keeps_its_frame(&self) -> bool {
        true
    }

    fn scroll_blit(&mut self, rect: (u32, u32, u32, u32), dy: i32) -> bool {
        let (x0, y0, x1, y1) = rect;
        let (w, h) = (self.w, self.h);
        if x0 >= x1 || y0 >= y1 || x1 > w || y1 > h {
            return false;
        }
        let d = dy.unsigned_abs();
        if d == 0 || d >= (y1 - y0) {
            return false;
        }
        let stride = w as usize * 4;
        let (xa, xb) = (x0 as usize * 4, x1 as usize * 4);
        if dy > 0 {
            for y in y0..(y1 - d) {
                let (src, dst) = (y + d, y);
                self.fb
                    .copy_within(src as usize * stride + xa..src as usize * stride + xb, dst as usize * stride + xa);
            }
        } else {
            for y in ((y0 + d)..y1).rev() {
                let (src, dst) = (y - d, y);
                self.fb
                    .copy_within(src as usize * stride + xa..src as usize * stride + xb, dst as usize * stride + xa);
            }
        }
        self.moved_rows = Some((y0, y1));
        true
    }

    fn render(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        dirty: Option<(u32, u32, u32, u32)>,
    ) -> Result<FrameStats, RenderFail> {
        
        let (rx, ry, rw, rh) = match dirty {
            Some((x, y, w, h)) => (
                x.min(self.w),
                y.min(self.h),
                w.min(self.w.saturating_sub(x)),
                h.min(self.h.saturating_sub(y)),
            ),
            None => (0, 0, self.w, self.h),
        };
        let mut stats = FrameStats::default();
        stats.upload_ms = self.upload_ms;
        self.upload_ms = 0.0;
        if rw == 0 || rh == 0 {
            return Ok(stats); 
        }
        if std::env::var_os("SIGHA_CPU_DAMAGE_LOG").is_some() {
            eprintln!("cpu damage: {}x{} at {rx},{ry} of {}x{}", rw, rh, self.w, self.h);
        }
        self.rasterize_rect(cmds, scale, clear, &mut stats, (rx, ry, rx + rw, ry + rh));
        
        let (py0, py1) = match self.moved_rows.take() {
            Some((a, b)) => (a.min(ry), b.max(ry + rh).min(self.h)),
            None => (ry, (ry + rh).min(self.h)),
        };
        let Some(shm) = self.shm.as_mut() else {
            return Ok(stats);
        };
        let (w, h) = (self.w, self.h);
        present_band(shm.as_mut(), &self.fb, w, h, py0, py1, &mut stats)
            .map_err(RenderFail::Broken)?;
        Ok(stats)
    }

    fn render_offscreen(&mut self, cmds: &[Cmd], scale: f32, clear: [f64; 4]) -> Res<Vec<u8>> {
        CpuBackend::render_offscreen_with_threads(self, cmds, scale, clear, None)
    }

}

#[cfg(test)]
mod tests {
    /// The uv a vertex carries must belong to the corner its weight is built
    /// from. It used to belong to the point one pixel further out, which the
    /// dilation draws at, so the sampler was handed the uv of a point outside
    /// the pixel it was drawing: a one-texel shift and a stretch of the padded
    /// size over the real one. A checkerboard is the instrument because every
    /// pixel in it is an edge, so neither error can hide anywhere in the image,
    /// and a draw into part of the window puts the rim under the same test.
    #[test]
    fn a_surface_lands_on_its_own_texels_anywhere_in_the_window() {
        let checker = |n: usize| {
            let mut src = vec![0u8; n * n * 4];
            for y in 0..n {
                for x in 0..n {
                    let v = if (x + y) % 2 == 0 { 255u8 } else { 0 };
                    let i = (y * n + x) * 4;
                    src[i] = v;
                    src[i + 1] = v;
                    src[i + 2] = v;
                    src[i + 3] = 255;
                }
            }
            src
        };
        let (w, h) = (8u32, 8u32);
        for (key, ax, ay, size) in [(9u64, 2.0f32, 1.0f32, 4.0f32), (10, 0.0, 0.0, 8.0)] {
            let n = size as usize;
            let src = checker(n);
            let mut b = CpuBackend::headless(w, h);
            let tex = b.upload_surface(key, size as u32, size as u32, &src).expect("surface");
            let cmd = Cmd::Image { tex, src: [0.0, 0.0, 1.0, 1.0], x: ax, y: ay, w: size, h: size, color: [1.0, 1.0, 1.0, 1.0] };
            let _ = b.render(&[cmd], 1.0, [0.0, 0.0, 0.0, 1.0], None);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let sx = x as f32 - ax;
                    let sy = y as f32 - ay;
                    let want = if sx >= 0.0 && sy >= 0.0 && sx < size && sy < size {
                        let v = if ((sx as usize) + (sy as usize)).is_multiple_of(2) { 255u8 } else { 0 };
                        [v, v, v, 255]
                    } else {
                        [0, 0, 0, 255]
                    };
                    let d = (y * w as usize + x) * 4;
                    assert_eq!(&b.fb[d..d + 4], &want[..], "pixel {x},{y} of a {size} square at {ax},{ay}");
                }
            }
        }
    }


    use super::*;

    /// A 2x2 tile of one colour, opaque, so a drawn pixel is exactly that colour.
    fn tile(v: u8) -> Vec<u8> {
        let mut p = Vec::new();
        for _ in 0..4 {
            p.extend_from_slice(&[v, v, v, 255]);
        }
        p
    }

    fn image(tex: TexId) -> Cmd {
        Cmd::Image {
            tex,
            src: [0.0, 0.0, 1.0, 1.0],
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 2.0,
            color: [1.0, 1.0, 1.0, 1.0],
        }
    }

    /// A glyph bigger than the atlas is a real glyph: a zoomed view asks for
    /// one. The atlas used to grow once and then expect the glyph to fit, so a
    /// glyph of 2400 pixels stopped the program on an ordinary zoom.
    #[test]
    fn a_glyph_bigger_than_the_atlas_grows_it_until_it_fits() {
        let mut b = CpuBackend::headless(8, 8);
        let (w, h) = (2400u32, 8u32);
        let r = GlyphRaster { w, h, cov: vec![255u8; (w * h) as usize], x_off: 0.0, y_off: 0.0 };
        // The atlas grows when a frame ends, so the frame the glyph arrives in
        // draws nothing for it and the next one has the room.
        let (_tex, uv, new) = b.upload_glyph(7, &r);
        assert!(!new, "a glyph too large for the atlas draws nothing in the frame it arrives in");
        assert_eq!(uv, b.atlas.blank_uv(), "it samples the blank texel");
        assert_eq!(b.atlas.size, ATLAS_START, "the atlas did not grow in the middle of a frame");
        let _ = b.render(&[], 1.0, [0.0, 0.0, 0.0, 1.0], None);
        let (_tex, uv, new) = b.upload_glyph(7, &r);
        assert!(new, "the glyph was uploaded once the frame ended");
        assert_eq!(b.atlas.size, ATLAS_MAX, "the atlas grew until the glyph fit");
        assert_eq!(
            ((uv[2] - uv[0]) * b.atlas.size as f32).round(),
            w as f32,
            "the whole glyph is in the atlas"
        );
    }

    /// A glyph the atlas has no room for draws nothing in that frame, and it
    /// is drawn in the next one. The atlas starts over when a frame ends rather
    /// than in the middle of one, so a glyph the frame has already asked for
    /// keeps the pixels it was given.
    #[test]
    fn a_glyph_that_finds_no_room_is_drawn_once_the_frame_ends() {
        let mut b = CpuBackend::headless(8, 8);
        let raster = GlyphRaster { w: 32, h: 32, cov: vec![200u8; 32 * 32], x_off: 0.0, y_off: 0.0 };
        let mut key = 1000u64;
        let mut refused = None;
        while key < 40_000 {
            let (_tex, uv, new) = b.upload_glyph(key, &raster);
            if !new {
                refused = Some((key, uv));
                break;
            }
            key += 1;
        }
        let (key, uv) = refused.expect("the atlas fills and then has no room");
        assert_eq!(uv, b.atlas.blank_uv(), "the glyph with no room draws nothing");

        let _ = b.render(&[], 1.0, [0.0, 0.0, 0.0, 1.0], None);

        let (_tex, uv, new) = b.upload_glyph(key, &raster);
        assert!(new, "the glyph that had no room is drawn once the frame has ended");
        assert_ne!(uv, b.atlas.blank_uv(), "it has a place in the atlas again");
    }

    /// The defect this closes: a refresh on an existing key used to return the
    /// old pixels, so a player would show its first frame forever and look like
    /// a decoder that stopped.
    #[test]
    fn drawing_a_surface_twice_shows_the_second_frame() {
        let mut b = CpuBackend::headless(8, 8);
        let first = b.upload_surface(9, 2, 2, &tile(30)).expect("first frame");
        let _ = b.render(&[image(first)], 1.0, [0.0, 0.0, 0.0, 1.0], None);
        assert_eq!(&b.fb[0..4], &[30u8, 30, 30, 255][..], "the first frame is on screen");

        let second = b.upload_surface(9, 2, 2, &tile(220)).expect("second frame");
        assert_eq!(first, second, "a surface keeps its texture id");
        let _ = b.render(&[image(second)], 1.0, [0.0, 0.0, 0.0, 1.0], None);
        assert_eq!(&b.fb[0..4], &[220u8, 220, 220, 255][..], "the window shows the new frame");
    }

    /// The two verbs differ in what the key means, and a picture must keep
    /// returning the pixels it was given: a page is uploaded once and painted
    /// many times, so re-copying it on every paint would be a copy per frame.
    #[test]
    fn a_picture_key_keeps_its_pixels_and_a_surface_key_replaces_them() {
        let mut b = CpuBackend::headless(8, 8);
        assert!(b.upload_picture(1, 2, 2, &tile(10)).is_some());
        assert!(b.upload_picture(1, 2, 2, &tile(200)).is_some());
        assert_eq!(b.pictures[&1].px, tile(10), "a picture is what it is");

        assert!(b.upload_surface(2, 2, 2, &tile(10)).is_some());
        assert!(b.upload_surface(2, 2, 2, &tile(200)).is_some());
        assert_eq!(b.pictures[&2].px, tile(200), "a surface is where it goes");
    }

    /// The defect this closes: one budget shared by pages and frames lets a
    /// stream evict a page, and which one it eats then depends on paint order.
    #[test]
    fn a_surface_never_takes_a_page_s_slot_and_a_page_never_takes_a_surface_s() {
        let mut b = CpuBackend::headless(8, 8);
        for k in 0..PICTURES_MAX as u64 {
            assert!(b.upload_picture(k, 2, 2, &tile(1)).is_some());
        }
        // A picture is only evictable once the frame that paints it is done,
        // so the first page has to be drawn before the next one arrives.
        let _ = b.render(&[], 1.0, [0.0, 0.0, 0.0, 1.0], None);
        assert!(b.upload_surface(100, 2, 2, &tile(2)).is_some());
        for k in 0..PICTURES_MAX as u64 {
            assert!(b.pictures.contains_key(&k), "the surface took a page's slot");
        }

        assert!(b.upload_picture(99, 2, 2, &tile(3)).is_some());
        assert!(b.pictures.contains_key(&100), "a page evicted the surface");
        assert_eq!(
            b.pictures.len(),
            PICTURES_MAX + 1,
            "four pages and one surface, and the fifth page replaced a page"
        );
    }

    #[test]
    fn a_third_surface_replaces_the_oldest_surface() {
        let mut b = CpuBackend::headless(8, 8);
        for k in 0..SURFACES_MAX as u64 {
            assert!(b.upload_surface(k, 2, 2, &tile(1)).is_some());
        }
        let _ = b.render(&[], 1.0, [0.0, 0.0, 0.0, 1.0], None);
        assert!(b.upload_surface(50, 2, 2, &tile(1)).is_some());
        assert_eq!(
            b.pictures.values().filter(|p| p.live).count(),
            SURFACES_MAX,
            "the surface budget holds"
        );
        assert!(!b.pictures.contains_key(&0), "the oldest surface went");
    }
    /// The defect this closes: the picture budget evicted the least recently
    /// seen picture at upload time, and a page with more pictures than the
    /// budget has already painted the one it evicts, so the first image on the
    /// page was a hole in the frame and the render still reported success.
    #[test]
    fn a_page_with_more_pictures_than_the_budget_draws_them_all() {
        let n = PICTURES_MAX as u64 + 1;
        let mut b = CpuBackend::headless(4 * n as u32, 2);
        let mut cmds = Vec::new();
        for k in 0..n {
            let v = 10 + k as u8;
            let tex = b.upload_picture(k, 2, 2, &tile(v)).expect("a picture");
            cmds.push(Cmd::Image {
                tex,
                src: [0.0, 0.0, 1.0, 1.0],
                x: (k * 4) as f32,
                y: 0.0,
                w: 2.0,
                h: 2.0,
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        let _ = b.render(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0], None);
        for k in 0..n {
            let v = 10 + k as u8;
            let at = (k * 4) as usize * 4;
            assert_eq!(&b.fb[at..at + 4], &[v, v, v, 255][..], "picture {k} is on the page");
        }
    }
}
