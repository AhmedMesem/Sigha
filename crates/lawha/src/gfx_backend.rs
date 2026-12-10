use fileconv::util::Res;
use sigha_raster::draw::Cmd;
use crate::text::GlyphRaster;
use crate::tree::TextSink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentMode {
    
    Fifo,
    FifoRelaxed,
    
    Mailbox,
    
    Immediate,
    
    Shm,
}

impl PresentMode {
    
    pub fn is_non_blocking(self) -> bool {
        !matches!(self, PresentMode::Fifo | PresentMode::FifoRelaxed)
    }
    pub fn name(self) -> &'static str {
        match self {
            PresentMode::Fifo => "fifo",
            PresentMode::FifoRelaxed => "fifo-relaxed",
            PresentMode::Mailbox => "mailbox",
            PresentMode::Immediate => "immediate",
            PresentMode::Shm => "shm",
        }
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct FrameStats {
    pub draws: u32,
    pub quads: u32,
    pub expand_ms: f32,
    pub submit_ms: f32,
    pub present_ms: f32,
    pub upload_ms: f32,
    
    pub acquire_ms: f32,
}

#[derive(Debug)]
pub enum RenderFail {
    
    NotReady,
    Broken(String),
}

impl std::fmt::Display for RenderFail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderFail::NotReady => write!(f, "not ready"),
            RenderFail::Broken(s) => write!(f, "{s}"),
        }
    }
}

pub trait Backend: TextSink {
    
    fn description(&self) -> &str;
    
    fn kind(&self) -> &'static str;
    fn resize(&mut self, width: u32, height: u32);
    fn physical_size(&self) -> (u32, u32);
    fn present_mode(&self) -> PresentMode;
    
    fn render(
        &mut self,
        cmds: &[Cmd],
        scale: f32,
        clear: [f64; 4],
        dirty: Option<(u32, u32, u32, u32)>,
    ) -> Result<FrameStats, RenderFail>;
    
    fn render_offscreen(&mut self, cmds: &[Cmd], scale: f32, clear: [f64; 4]) -> Res<Vec<u8>>;
    
    fn keeps_its_frame(&self) -> bool {
        false
    }
    
    fn scroll_blit(&mut self, _rect: (u32, u32, u32, u32), _dy: i32) -> bool {
        false
    }

    fn bench_vertex_layout(&mut self, _n: usize) {}
}

impl TextSink for Box<dyn Backend> {
    fn upload_glyph(&mut self, key: u64, raster: &GlyphRaster) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
        (**self).upload_glyph(key, raster)
    }
    fn upload_picture(&mut self, key: u64, w: u32, h: u32, rgba: &[u8]) -> Option<sigha_raster::draw::TexId> {
        (**self).upload_picture(key, w, h, rgba)
    }
    fn upload_surface(&mut self, key: u64, w: u32, h: u32, rgba: &[u8]) -> Option<sigha_raster::draw::TexId> {
        (**self).upload_surface(key, w, h, rgba)
    }
}

pub fn backend_ok(requested: Option<&str>, chosen: &str) -> Result<(), String> {
    match requested {
        Some(req) if req != chosen => Err(format!(
            "SIGHA_BACKEND={req} was asked for but {chosen} is drawing; \
             refusing to continue on a backend that was not requested"
        )),
        _ => Ok(()),
    }
}

pub fn init_failure(requested: &str, err: &str) -> String {
    format!(
        "SIGHA_BACKEND={requested} was asked for but {requested} could not start: {err}; \
         refusing to run on another backend - unset SIGHA_BACKEND to let the default chain choose"
    )
}
