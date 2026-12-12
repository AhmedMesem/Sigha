use std::collections::HashMap;
use std::time::Instant;

use fileconv::raw_handle::{RawDisplayHandle, RawWindowHandle};

use crate::draw_expand::{expand, Batch, Expanded, ExpandParams, VERTEX_BYTES};
use crate::gfx_backend::{Backend, FrameStats, PresentMode, RenderFail};
use fileconv::util::Res;
use fileconv::vk::frame::{
    Buffer, PipelineSpec, Texture, DESC_SAMPLED_IMAGE, DESC_SAMPLER, DESC_UNIFORM_BUFFER, FORMAT_R8, FORMAT_RGBA8,
    FORMAT_RGBA32F, FORMAT_R32F, FORMAT_RGB32F, FORMAT_RG32F, STAGE_FRAGMENT, STAGE_VERTEX,
};
use fileconv::vk::{Vk, VkError, FRAMES_IN_FLIGHT};
use sigha_raster::draw::{Cmd, TexId};
use crate::text::GlyphRaster;
use crate::tree::TextSink;

const WUI_SPV: &[u8] = include_bytes!("vk/wui.spv");

pub const ATLAS_ID: TexId = 1;
const ATLAS_START: u32 = 1024;
const ATLAS_MAX: u32 = 4096;

const PICTURES_MAX: usize = 4;

struct VkAtlas {
    tex: Texture,
    set: u64,
    size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    map: HashMap<u64, [f32; 4]>,
}

impl VkAtlas {
    
    fn white_pixels(size: u32) -> Vec<u8> {
        let mut px = vec![0u8; (size * size) as usize];
        px[0] = 255;
        px[1] = 255;
        px[size as usize] = 255;
        px[size as usize + 1] = 255;
        px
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
    }
}

struct VkPic {
    tex: Texture,
    set: u64,
    w: u32,
    h: u32,
    id: TexId,
    
    seen: u64,

    /// The frame this picture was uploaded for. A picture the frame being built
    /// has already painted is not a candidate for eviction: taking it leaves a
    /// hole where that frame has already asked for it, and the render then
    /// reports success with a blank rectangle in the page.
    frame: u64,
}

struct Planned {
    pipe: usize,
    set1: u64,
    first_index: u32,
    index_count: u32,
    vertex_offset: u32,
    
    clip: Option<(i32, i32, i32, i32)>,
}

fn scissor_for(
    clip: Option<(i32, i32, i32, i32)>,
    dirty: Option<(u32, u32, u32, u32)>,
    extent: (u32, u32),
) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0) = (0i64, 0i64);
    let (mut x1, mut y1) = (extent.0 as i64, extent.1 as i64);
    if let Some((a, b, c, d)) = clip {
        x0 = x0.max(a as i64);
        y0 = y0.max(b as i64);
        x1 = x1.min(c as i64);
        y1 = y1.min(d as i64);
    }
    if let Some((dx, dy, dw, dh)) = dirty {
        x0 = x0.max(dx as i64);
        y0 = y0.max(dy as i64);
        x1 = x1.min(dx as i64 + dw as i64);
        y1 = y1.min(dy as i64 + dh as i64);
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

pub struct VkBackend {
    vk: Vk,
    desc: String,
    l1: u64,
    pipe_glyph: usize,
    pipe_pic: usize,
    sampler: u64,
    sets0: Vec<u64>,
    uniforms: Vec<Buffer>,
    atlas: VkAtlas,
    /// Set to the size of a glyph that found no room in the atlas. The atlas is
    /// grown or started over when the frame ends, never in the middle of one:
    /// either one mid-frame leaves every glyph the frame has already asked for
    /// pointing at another glyph's pixels.
    atlas_want: Option<(u32, u32)>,
    pictures: HashMap<u64, VkPic>,
    
    pic_sets: HashMap<TexId, u64>,
    
    pic_tick: u64,
    next_pic: TexId,
    /// Frames rendered so far. An upload belongs to the frame after this one,
    /// so the budgets can tell a picture this frame paints from one an earlier
    /// frame left behind.
    frame: u64,
    upload_ms: f32,
}

impl VkBackend {
    pub fn new(display: RawDisplayHandle, window: RawWindowHandle, w: u32, h: u32) -> Result<VkBackend, String> {
        let vk = Vk::new(display, window, w, h)?;
        Self::from_vk(vk)
    }

    // The same backend with no window behind it. Everything above the device is
    // identical, so a pixel produced here is a pixel the window would have shown.
    pub fn headless(w: u32, h: u32) -> Result<VkBackend, String> {
        let vk = Vk::new_headless(w, h)?;
        Self::from_vk(vk)
    }

    fn from_vk(mut vk: Vk) -> Result<VkBackend, String> {
        let desc = format!("{} ({}, {})", vk.adapter.name, vk.adapter.device_type, vk.adapter.driver_name);
        let l0 = vk.create_set_layout(&[(0, DESC_UNIFORM_BUFFER, STAGE_VERTEX)])?;
        let l1 = vk.create_set_layout(&[(0, DESC_SAMPLED_IMAGE, STAGE_FRAGMENT), (1, DESC_SAMPLER, STAGE_FRAGMENT)])?;
        let attrs = &[
            (0, FORMAT_RG32F, 0),
            (1, FORMAT_RG32F, 8),
            (2, FORMAT_RGBA32F, 16),
            (3, FORMAT_RGB32F, 32),
            (4, FORMAT_RGB32F, 44),
            (5, FORMAT_RGB32F, 56),
            (6, FORMAT_RGB32F, 68),
            (7, FORMAT_RG32F, 80),
            (8, FORMAT_R32F, 88),
        ];
        let pipe_glyph = vk.create_pipeline(&PipelineSpec {
            spv: WUI_SPV,
            vs: c"vs",
            fs: c"fs",
            stride: VERTEX_BYTES as u32,
            attrs,
            set_layouts: &[l0, l1],
        })?;
        let pipe_pic = vk.create_pipeline(&PipelineSpec {
            spv: WUI_SPV,
            vs: c"vs",
            fs: c"fs_pic",
            stride: VERTEX_BYTES as u32,
            attrs,
            set_layouts: &[l0, l1],
        })?;
        let mut sets0 = Vec::new();
        let mut uniforms = Vec::new();
        for _ in 0..FRAMES_IN_FLIGHT {
            let u = vk.create_host_buffer(256)?;
            let s = vk.create_set(l0)?;
            vk.write_uniform(s, 0, &u, 16);
            uniforms.push(u);
            sets0.push(s);
        }
        let sampler = vk.create_sampler_linear()?;
        let atex = vk.create_texture(ATLAS_START, ATLAS_START, FORMAT_R8, 1, &VkAtlas::white_pixels(ATLAS_START))?;
        let aset = vk.create_set(l1)?;
        vk.write_texture(aset, 0, &atex);
        vk.write_sampler(aset, 1, sampler);
        Ok(VkBackend {
            vk,
            desc,
            l1,
            pipe_glyph,
            pipe_pic,
            sampler,
            sets0,
            uniforms,
            atlas: VkAtlas { tex: atex, set: aset, size: ATLAS_START, cursor_x: 2, cursor_y: 2, row_h: 0, map: HashMap::new() },
            atlas_want: None,
            pictures: HashMap::new(),
            pic_sets: HashMap::new(),
            pic_tick: 0,
            next_pic: 2,
            frame: 0,
            upload_ms: 0.0,
        })
    }

    /// Called once a frame has been drawn. Every upload from here until the
    /// next frame belongs to the frame after this one, so the budgets can tell
    /// a picture this frame paints from one an earlier frame left behind. A
    /// frame that ran out of atlas room starts the atlas over here, where
    /// nothing in it depends on the atlas any more.
    fn end_frame(&mut self) {
        self.frame += 1;
        let Some((w, h)) = self.atlas_want.take() else {
            return;
        };
        let need = w.saturating_add(2).max(h.saturating_add(2));
        let before = self.atlas.size;
        while self.atlas.size < need && self.atlas.size < ATLAS_MAX {
            sigha_base::law!(limits, unclassified);
            if self.atlas_grow().is_err() {
                break;
            }
        }
        if self.atlas.size == before {
            // Either the atlas is already big enough and full, or the glyph is
            // larger than the largest atlas, or the device would not give us a
            // larger one. Growing cannot help in any of them, so everything
            // else gets a fresh atlas.
            self.atlas.reset();
        }
    }

    fn plan(&self, ex: &Expanded) -> Vec<Planned> {
        let trace = std::env::var_os("SIGHA_VK_BATCH").is_some();
        let mut out: Vec<Planned> = Vec::with_capacity(ex.batches.len());
        let mut clip_changes = 0u32;
        let mut tex_changes = 0u32;
        let mut prev: Option<(u32, Option<(i32, i32, i32, i32)>)> = None;
        for b in &ex.batches {
            if let Some((pt, pc)) = prev {
                if pt != b.tex {
                    tex_changes += 1;
                }
                if pc != b.clip {
                    clip_changes += 1;
                }
            }
            prev = Some((b.tex, b.clip));
            let (pipe, set1) = if b.tex == ATLAS_ID {
                (self.pipe_glyph, self.atlas.set)
            } else if let Some(&s) = self.pic_sets.get(&b.tex) {
                (self.pipe_pic, s)
            } else {
                out.push(Planned { pipe: self.pipe_glyph, set1: self.atlas.set, first_index: b.first_index, index_count: 0, vertex_offset: b.vertex_offset, clip: b.clip });
                continue;
            };
            out.push(Planned { pipe, set1, first_index: b.first_index, index_count: b.index_count, vertex_offset: b.vertex_offset, clip: b.clip });
        }
        if trace {
            eprintln!(
                "vk batch: batches {} planned {} clip_changes {} tex_changes {}",
                ex.batches.len(),
                out.len(),
                clip_changes,
                tex_changes
            );
        }
        out
    }

    fn atlas_grow(&mut self) -> Result<(), String> {
        let size = self.atlas.size * 2;
        let tex = self.vk.create_texture(size, size, FORMAT_R8, 1, &VkAtlas::white_pixels(size))?;
        let set = match self.vk.create_set(self.l1) {
            Ok(s) => s,
            Err(e) => {
                // The texture is made and the set that would have named it is
                // not. end_frame asks for the grow again next frame, so a
                // texture left to teardown here is one doubled atlas per frame
                // on a driver that keeps failing at this call.
                self.vk.retire_texture(tex, &[]);
                return Err(e);
            }
        };
        self.vk.write_texture(set, 0, &tex);
        self.vk.write_sampler(set, 1, self.sampler);
        let old = std::mem::replace(
            &mut self.atlas,
            VkAtlas { tex, set, size, cursor_x: 2, cursor_y: 2, row_h: 0, map: HashMap::new() },
        );
        self.vk.retire_texture(old.tex, &[old.set]);
        Ok(())
    }

    fn atlas_upload(&mut self, key: u64, raster: &GlyphRaster) -> ([f32; 4], bool) {
        if let Some(uv) = self.atlas.map.get(&key) {
            return (*uv, false);
        }
        let (w, h) = (raster.w, raster.h);
        let Some(pos) = self.atlas.alloc(w, h) else {
            // The atlas is full, or the glyph is larger than the largest atlas.
            // Either way there is no room for it in this frame, so it draws
            // nothing, and the frame ends by growing the atlas or starting it
            // over. Growing it here would replace the texture every glyph the
            // frame has already asked for is pointing into.
            self.atlas_want = Some((w, h));
            return (self.atlas.blank_uv(), false);
        };
        if w > 0 && h > 0 {
            let _ = self.vk.queue_texture_update(&self.atlas.tex, pos.0, pos.1, w, h, 1, &raster.cov);
        }
        let s = self.atlas.size as f32;
        let uv = [pos.0 as f32 / s, pos.1 as f32 / s, (pos.0 + w) as f32 / s, (pos.1 + h) as f32 / s];
        self.atlas.map.insert(key, uv);
        (uv, true)
    }
}

impl TextSink for VkBackend {
    fn upload_glyph(&mut self, key: u64, raster: &GlyphRaster) -> (TexId, [f32; 4], bool) {
        let t0 = Instant::now();
        let (uv, uploaded) = self.atlas_upload(key, raster);
        if uploaded {
            self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        }
        (ATLAS_ID, uv, uploaded)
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
        // Only a picture that no frame has painted yet is a candidate: the frame
        // being built has already asked for the others, and taking one leaves a
        // hole where it asked, which the render then reports as success.
        let here = self.frame;
        let kept = self.pictures.values().filter(|p| p.frame <= here).count();
        if kept >= PICTURES_MAX && !self.pictures.contains_key(&key) {
            sigha_base::law!(limits, unclassified);
            
            let old = self
                .pictures
                .iter()
                .filter(|(_, p)| p.frame <= here)
                .min_by_key(|(_, p)| p.seen)
                .map(|(k, _)| *k);
            if let Some(old) = old
                && let Some(p) = self.pictures.remove(&old) {
                    self.pic_sets.remove(&p.id);
                    self.vk.retire_texture(p.tex, &[p.set]);
                }
        }
        
        if let Some(p) = self.pictures.remove(&key) {
            self.pic_sets.remove(&p.id);
            self.vk.retire_texture(p.tex, &[p.set]);
        }
        let t0 = Instant::now();
        let bytes = &rgba[..(w as usize) * (h as usize) * 4];
        let tex = self.vk.create_texture(w, h, FORMAT_RGBA8, 4, bytes).ok()?;
        let set = match self.vk.create_set(self.l1) {
            Ok(s) => s,
            Err(_) => {
                // The same picture is asked for again next frame, so a texture
                // left behind on this path is one per attempt.
                self.vk.retire_texture(tex, &[]);
                return None;
            }
        };
        self.vk.write_texture(set, 0, &tex);
        self.vk.write_sampler(set, 1, self.sampler);
        let id = self.next_pic;
        self.next_pic += 1;
        self.pic_sets.insert(id, set);
        self.pictures.insert(key, VkPic { tex, set, w, h, id, seen: now, frame });
        self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        Some(id)
    }
}

impl Backend for VkBackend {
    fn description(&self) -> &str {
        &self.desc
    }

    fn kind(&self) -> &'static str {
        "vulkan"
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.vk.resize(width, height);
    }

    fn physical_size(&self) -> (u32, u32) {
        self.vk.extent()
    }

    fn keeps_its_frame(&self) -> bool {
        self.vk.keeps_frame()
    }

    fn scroll_blit(&mut self, rect: (u32, u32, u32, u32), dy: i32) -> bool {
        self.vk.scroll_blit(rect, dy)
    }

    fn present_mode(&self) -> PresentMode {
        match self.vk.present_mode_name() {
            "FIFO" => PresentMode::Fifo,
            "FIFO_RELAXED" => PresentMode::FifoRelaxed,
            "MAILBOX" => PresentMode::Mailbox,
            "IMMEDIATE" => PresentMode::Immediate,
            _ => PresentMode::Fifo,
        }
    }

    fn render(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        dirty: Option<(u32, u32, u32, u32)>,
    ) -> Result<FrameStats, RenderFail> {
        let mut stats = FrameStats::default();
        stats.upload_ms = self.upload_ms;
        self.upload_ms = 0.0;
        let t = Instant::now();
        let mut ex = expand(cmds, &ExpandParams { scale, white_tex: ATLAS_ID, white_uv: self.atlas.white_uv() });
        
        if std::env::var_os("SIGHA_VK_PROBE").is_some() {
            let (pw, ph) = self.vk.extent();
            let uv = self.atlas.white_uv();
            let col = [0.18f32, 0.18, 0.27, 1.0];
            let mut verts = Vec::with_capacity(4 * VERTEX_BYTES);
            for (x, y) in [(0.0f32, 0.0f32), (pw as f32, 0.0), (0.0, ph as f32), (pw as f32, ph as f32)] {
                for f in [x, y, uv[0], uv[1], col[0], col[1], col[2], col[3]] {
                    verts.extend_from_slice(&f.to_le_bytes());
                }
            }
            ex = Expanded {
                verts,
                indices: vec![0, 1, 2, 0, 2, 3],
                batches: vec![Batch { tex: ATLAS_ID, first_index: 0, index_count: 6, vertex_offset: 0, clip: None }],
                spans: Vec::new(),
                quads: 1,
            };
        }
        let expand_ms = t.elapsed().as_secs_f32() * 1000.0;
        stats.quads = ex.quads;
        stats.draws = ex.batches.len() as u32;
        let clear = [clear[0] as f32, clear[1] as f32, clear[2] as f32, clear[3] as f32];
        let planned = self.plan(&ex);
        let sets0: Vec<u64> = self.sets0.clone();

        let fraglog = std::env::var_os("SIGHA_VK_FRAGLOG").is_some();
        let shaded = std::cell::Cell::new(0u64);
        let shaded_ref = &shaded;
        let uptr: [usize; 2] = [self.uniforms[0].ptr() as usize, self.uniforms[1].ptr() as usize];
        let tiny = std::env::var_os("SIGHA_VK_TINY").is_some();
        let nodraw = std::env::var_os("SIGHA_VK_NODRAW").is_some();
        let record = move |p: &mut fileconv::vk::frame::Pass| -> Result<(), String> {
            let (w, h) = (p.extent.0 as f32, p.extent.1 as f32);
            unsafe {
                let u = std::slice::from_raw_parts_mut(uptr[p.slot] as *mut f32, 4);
                u.copy_from_slice(&[w, h, 0.0, 0.0]);
            }
            let g = p.upload(&ex.verts, &ex.indices)?;
            for b in &planned {
                let Some((sx, sy, sw, sh)) = scissor_for(b.clip, dirty, p.extent) else { continue };
                
                if nodraw {
                    continue;
                }
                if tiny {
                    p.set_scissor(0, 0, 1, 1);
                    shaded_ref.set(shaded_ref.get() + 1);
                } else {
                    p.set_scissor(sx, sy, sw, sh);
                    shaded_ref.set(shaded_ref.get() + (sw as u64) * (sh as u64));
                }
                p.bind_pipeline(b.pipe);
                p.bind_set(0, sets0[p.slot]);
                p.bind_set(1, b.set1);
                p.draw_geo(&g, b.first_index, b.index_count, b.vertex_offset);
            }
            if fraglog {
                eprintln!("vk frags: {} shaded px per frame", shaded_ref.get());
            }
            Ok(())
        };
        let res = self.vk.frame(clear, record);
        self.end_frame();
        match res {
            Ok(s) => {
                if std::env::var_os("SIGHA_VK_SPLIT").is_some() {
                    eprintln!(
                        "vk split: fence {:.2} acquire {:.2} encode {:.2} submit {:.2} present {:.2}",
                        s.fence_ms, s.acquire_ms, s.encode_ms, s.submit_ms, s.present_ms
                    );
                }
                stats.acquire_ms = s.acquire_ms;
                stats.submit_ms = s.submit_ms;
                stats.present_ms = s.present_ms;
                
                stats.expand_ms = expand_ms + s.encode_ms;
                Ok(stats)
            }
            Err(VkError::Skip) => Err(RenderFail::NotReady),
            Err(VkError::Fail(e)) => Err(RenderFail::Broken(e)),
        }
    }

    fn render_offscreen(&mut self, cmds: &[Cmd], scale: f32, clear: [f64; 4]) -> Res<Vec<u8>> {
        let ex = expand(cmds, &ExpandParams { scale, white_tex: ATLAS_ID, white_uv: self.atlas.white_uv() });
        let clear = [clear[0] as f32, clear[1] as f32, clear[2] as f32, clear[3] as f32];
        let planned = self.plan(&ex);
        let sets0: Vec<u64> = self.sets0.clone();

        let uptr: [usize; 2] = [self.uniforms[0].ptr() as usize, self.uniforms[1].ptr() as usize];
        let record = move |p: &mut fileconv::vk::frame::Pass| -> Result<(), String> {
            let (w, h) = (p.extent.0 as f32, p.extent.1 as f32);
            unsafe {
                let u = std::slice::from_raw_parts_mut(uptr[p.slot] as *mut f32, 4);
                u.copy_from_slice(&[w, h, 0.0, 0.0]);
            }
            let g = p.upload(&ex.verts, &ex.indices)?;
            for b in &planned {
                let Some((sx, sy, sw, sh)) = scissor_for(b.clip, None, p.extent) else { continue };
                p.set_scissor(sx, sy, sw, sh);
                p.bind_pipeline(b.pipe);
                p.bind_set(0, sets0[p.slot]);
                p.bind_set(1, b.set1);
                p.draw_geo(&g, b.first_index, b.index_count, b.vertex_offset);
            }
            Ok(())
        };
        let out = self.vk.render_shot(clear, record);
        self.end_frame();
        out
    }
}

// The rectangle that comes out of scissor_for is clamped again in set_scissor
// before it reaches the driver, so a test that drew pixels could not tell this
// arithmetic from that clamp: the clamp would absorb exactly the bugs these
// cases pin. That is why they assert the numbers and not the frame.

#[cfg(test)]
mod tests {
    use super::scissor_for;

    /// No clip and no damage: the batch may paint the whole frame.
    #[test]
    fn a_batch_with_no_clip_paints_the_whole_frame() {
        assert_eq!(scissor_for(None, None, (32, 32)), Some((0, 0, 32, 32)));
    }

    /// A clip on the page is exactly the region that may be painted.
    #[test]
    fn a_clip_on_the_page_is_exactly_the_region_painted() {
        assert_eq!(scissor_for(Some((8, 4, 16, 12)), None, (32, 32)), Some((8, 4, 8, 8)));
    }

    /// A clip that starts outside the frame keeps only the part on the page, and
    /// never asks for a corner the frame does not have.
    #[test]
    fn a_clip_that_starts_outside_the_frame_keeps_the_part_on_the_page() {
        assert_eq!(scissor_for(Some((-10, -10, 20, 20)), None, (32, 32)), Some((0, 0, 20, 20)));
    }

    /// A clip past the far edge keeps only the part on the page.
    #[test]
    fn a_clip_past_the_far_edge_keeps_the_part_on_the_page() {
        assert_eq!(scissor_for(Some((16, 16, 64, 64)), None, (32, 32)), Some((16, 16, 16, 16)));
    }

    /// A clip that misses the page entirely paints nothing, which a person sees
    /// as nothing rather than as a stray pixel in a corner.
    #[test]
    fn a_clip_that_misses_the_page_paints_nothing() {
        assert_eq!(scissor_for(Some((100, 100, 120, 120)), None, (32, 32)), None);
        assert_eq!(scissor_for(Some((-20, 0, -1, 10)), None, (32, 32)), None);
    }

    /// Damage narrows the clip rather than replacing it: a repair inside the
    /// clip paints the repair, and a repair outside the clip paints nothing.
    #[test]
    fn damage_inside_the_clip_narrows_it_and_damage_outside_paints_nothing() {
        assert_eq!(scissor_for(Some((0, 0, 16, 16)), Some((4, 4, 4, 4)), (32, 32)), Some((4, 4, 4, 4)));
        assert_eq!(scissor_for(Some((0, 0, 16, 16)), Some((24, 24, 4, 4)), (32, 32)), None);
    }

    #[test]
    fn the_rectangle_covers_exactly_the_pixels_inside_all_three() {
        let mut cases = 0usize;
        let mut bad = 0usize;
        let mut shown: Vec<String> = Vec::new();
        for extent in [(1u32, 1u32), (3, 3), (5, 3)] {
            let (ew, eh) = extent;
            let mut clips: Vec<Option<(i32, i32, i32, i32)>> = vec![None];
            for a in -2..=2i32 {
                for b in -2..=2i32 {
                    for c in -2..=2i32 {
                        for d in -2..=2i32 {
                            clips.push(Some((a, b, c, d)));
                        }
                    }
                }
            }
            let mut dirties: Vec<Option<(u32, u32, u32, u32)>> = vec![None];
            for dx in 0..=2u32 {
                for dy in 0..=2u32 {
                    for dw in 0..=2u32 {
                        for dh in 0..=2u32 {
                            dirties.push(Some((dx, dy, dw, dh)));
                        }
                    }
                }
            }
            for clip in &clips {
                for dirty in &dirties {
                    cases += 1;
                    let mut want = 0u64;
                    for y in 0..eh {
                        for x in 0..ew {
                            let (px, py) = (x as i32, y as i32);
                            let in_clip = match clip {
                                None => true,
                                Some((a, b, c, d)) => px >= *a && px < *c && py >= *b && py < *d,
                            };
                            let in_dirty = match dirty {
                                None => true,
                                Some((dx, dy, dw, dh)) => {
                                    px >= *dx as i32
                                        && px < *dx as i32 + *dw as i32
                                        && py >= *dy as i32
                                        && py < *dy as i32 + *dh as i32
                                }
                            };
                            if in_clip && in_dirty {
                                want |= 1 << (y * ew + x);
                            }
                        }
                    }
                    let mut have = 0u64;
                    let mut outside = 0usize;
                    if let Some((sx, sy, sw, sh)) = scissor_for(*clip, *dirty, extent) {
                        for y in sy..sy + sh {
                            for x in sx..sx + sw {
                                if x < ew && y < eh {
                                    have |= 1 << (y * ew + x);
                                } else {
                                    outside += 1;
                                }
                            }
                        }
                    }
                    if have != want || outside > 0 {
                        bad += 1;
                        if shown.len() < 5 {
                            shown.push(format!(
                                "extent {extent:?} clip {clip:?} dirty {dirty:?}: {} pixels outside the frame, answer {:?}",
                                outside,
                                scissor_for(*clip, *dirty, extent)
                            ));
                        }
                    }
                }
            }
        }
        for s in &shown {
            eprintln!("  {s}");
        }
        eprintln!("{cases} cases, {bad} disagreements");
        assert_eq!(bad, 0, "{bad} of {cases} cases disagree with the pixels");
    }

    /// Damage larger than the clip does not widen it.
    #[test]
    fn damage_larger_than_the_clip_does_not_widen_it() {
        assert_eq!(scissor_for(Some((8, 8, 16, 16)), Some((0, 0, 32, 32)), (32, 32)), Some((8, 8, 8, 8)));
    }

    // The backend's own reading, taken without a window: one opaque shape,
    // rendered offscreen on both paths and compared pixel for pixel. A pixel is
    // the smallest thing that can be wrong, and this is the only test that asks
    // the device for one.
    #[test]
    fn a_headless_backend_draws_the_same_pixels_as_the_host() {
        use super::*;
        use crate::gfx_cpu::CpuBackend;
        let cmds = vec![Cmd::Rect { x: 8.0, y: 8.0, w: 16.0, h: 16.0, color: [0.25, 0.5, 0.75, 1.0] }];
        let mut gpu = match VkBackend::headless(64, 64) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("no Vulkan device here, so there is no device pixel to compare: {e}");
                return;
            }
        };
        let mut host = CpuBackend::headless(64, 64);
        let g = gpu.render_offscreen(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0]).expect("gpu offscreen");
        let c = host.render_offscreen(&cmds, 1.0, [0.0, 0.0, 0.0, 1.0]).expect("host offscreen");
        assert_eq!(g.len(), c.len(), "the two frames are different sizes");
        let total = g.len() / 4;
        let differing = g.as_chunks::<4>().0.iter().zip(c.chunks_exact(4)).filter(|(a, b)| a != b).count();
        eprintln!("offscreen 64x64, one opaque rect: {differing} of {total} pixels differ from the host");
        assert_eq!(differing, 0, "the device and the host disagree on {differing} of {total} pixels");
    }
}
