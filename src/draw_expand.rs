use crate::wui::draw::{round_rect_outline, Cmd, TexId};

pub const VERTEX_BYTES: usize = 32;
const QUAD_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

const MAX_VERTS_PER_CMD: usize = 600;
const CHUNK_LIMIT: usize = 65535 - MAX_VERTS_PER_CMD;

#[derive(Clone, Copy, Debug)]
pub struct ExpandParams {
    
    pub scale: f32,
    
    pub white_tex: TexId,
    pub white_uv: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batch {
    pub tex: TexId,
    pub first_index: u32,
    pub index_count: u32,
    pub vertex_offset: u32,
    
    pub clip: Option<(i32, i32, i32, i32)>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Expanded {
    pub verts: Vec<u8>,
    pub indices: Vec<u16>,
    pub batches: Vec<Batch>,
    
    pub spans: Vec<Batch>,
    
    pub quads: u32,
}

impl Expanded {
    pub fn vertex_count(&self) -> usize {
        self.verts.len() / VERTEX_BYTES
    }
    
    pub fn vertex(&self, i: usize) -> ([f32; 2], [f32; 2], [f32; 4]) {
        let b = &self.verts[i * VERTEX_BYTES..(i + 1) * VERTEX_BYTES];
        let f = |k: usize| f32::from_le_bytes([b[k * 4], b[k * 4 + 1], b[k * 4 + 2], b[k * 4 + 3]]);
        ([f(0), f(1)], [f(2), f(3)], [f(4), f(5), f(6), f(7)])
    }
}

fn clamp_quad(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    clip: Option<(f32, f32, f32, f32)>,
) -> Option<(f32, f32, f32, f32)> {
    let (cx0, cy0, cx1, cy1) = match clip {
        Some((a, b, c, d)) => (x0.max(a), y0.max(b), x1.min(c), y1.min(d)),
        None => (x0, y0, x1, y1),
    };
    if cx1 - cx0 <= 0.0 || cy1 - cy0 <= 0.0 {
        None
    } else {
        Some((cx0, cy0, cx1, cy1))
    }
}

fn push_vertex(buf: &mut Vec<u8>, pos: [f32; 2], uv: [f32; 2], col: [f32; 4]) {
    for f in [pos[0], pos[1], uv[0], uv[1], col[0], col[1], col[2], col[3]] {
        buf.extend_from_slice(&f.to_le_bytes());
    }
}

pub fn expand(cmds: &[Cmd], p: &ExpandParams) -> Expanded {
    let scale = p.scale;
    let mut verts: Vec<u8> = Vec::with_capacity(cmds.len() * 4 * VERTEX_BYTES);
    let mut indices: Vec<u16> = Vec::with_capacity(cmds.len() * 6);
    let mut batches: Vec<Batch> = Vec::new();
    let mut spans: Vec<Batch> = Vec::new();
    
    let mut clip: Option<(f32, f32, f32, f32)> = None;
    
    let mut clip_px: Option<(i32, i32, i32, i32)> = None;
    
    let mut chunk_start: usize = 0;
    let uv = p.white_uv;

    for cmd in cmds {
        if let Cmd::Clip(rect) = cmd {
            clip = rect.map(|(x, y, w, h)| (x * scale, y * scale, (x + w) * scale, (y + h) * scale));
            clip_px = clip.map(|(a, b, c, e)| {
                (
                    (a - 0.5).ceil() as i32,
                    (b - 0.5).ceil() as i32,
                    (c - 0.5).ceil() as i32,
                    (e - 0.5).ceil() as i32,
                )
            });
            continue;
        }
        if verts.len() / VERTEX_BYTES - chunk_start > CHUNK_LIMIT {
            chunk_start = verts.len() / VERTEX_BYTES;
        }
        let base = (verts.len() / VERTEX_BYTES - chunk_start) as u16;
        let idx_before = indices.len();
        let tex = match cmd {
            Cmd::Clip(_) => unreachable!(),
            Cmd::Rect { x, y, w, h, color } => {
                let src = uv;
                let (x0, y0) = (x * scale, y * scale);
                let (x1, y1) = ((x + w) * scale, (y + h) * scale);
                let (x0, y0, x1, y1) = match clamp_quad(x0, y0, x1, y1, clip) {
                    Some(q) => q,
                    None => continue,
                };
                for (px, py, u, v) in [
                    (x0, y0, src[0], src[1]),
                    (x1, y0, src[2], src[1]),
                    (x1, y1, src[2], src[3]),
                    (x0, y1, src[0], src[3]),
                ] {
                    push_vertex(&mut verts, [px, py], [u, v], *color);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                p.white_tex
            }
            Cmd::Image { tex, src, x, y, w, h, color } => {
                let (x0, y0) = (x * scale, y * scale);
                let (x1, y1) = ((x + w) * scale, (y + h) * scale);
                let (cx0, cy0, cx1, cy1) = match clamp_quad(x0, y0, x1, y1, clip) {
                    Some(q) => q,
                    None => continue,
                };
                
                let ux = |px: f32| src[0] + (src[2] - src[0]) * (px - x0) / (x1 - x0).max(1e-6);
                let vy = |py: f32| src[1] + (src[3] - src[1]) * (py - y0) / (y1 - y0).max(1e-6);
                for (px, py, u, v) in [
                    (cx0, cy0, ux(cx0), vy(cy0)),
                    (cx1, cy0, ux(cx1), vy(cy0)),
                    (cx1, cy1, ux(cx1), vy(cy1)),
                    (cx0, cy1, ux(cx0), vy(cy1)),
                ] {
                    push_vertex(&mut verts, [px, py], [u, v], *color);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                *tex
            }
            Cmd::Arc { x, y, r_outer, thickness, start, sweep, color } => {
                let (cx, cy) = (x * scale, y * scale);
                let r_out = r_outer * scale;
                let r_in = (r_outer - thickness).max(0.0) * scale;
                let solid = *color;
                let fade = [color[0], color[1], color[2], 0.0];
                
                let n = ((sweep.abs() * r_out / 4.0).ceil() as usize).clamp(8, 128);
                for k in 0..=n {
                    let a = start + sweep * k as f32 / n as f32;
                    let (sin, cos) = (a.sin(), a.cos());
                    for (r, col) in [(r_out + 1.0, fade), (r_out, solid), (r_in, solid), (r_in - 1.0, fade)] {
                        push_vertex(&mut verts, [cx + sin * r, cy - cos * r], [uv[0], uv[1]], col);
                    }
                    if k > 0 {
                        let pp = base + 4 * (k as u16 - 1);
                        let q = pp + 4;
                        
                        for (a0, a1) in [(0u16, 1u16), (1, 2), (2, 3)] {
                            for i in [pp + a0, pp + a1, q + a1, pp + a0, q + a1, q + a0] {
                                indices.push(i);
                            }
                        }
                    }
                }
                p.white_tex
            }
            Cmd::RoundRect { x, y, w, h, r, color } => {
                let segs = (((*r * scale) * 0.5).ceil() as usize).clamp(2, 16);
                
                let (x0, y0) = (x * scale, y * scale);
                let (x1, y1) = ((x + w) * scale, (y + h) * scale);
                
                if clamp_quad(x0, y0, x1, y1, clip).is_none() {
                    continue;
                }
                let poly = round_rect_outline(x0, y0, x1 - x0, y1 - y0, r * scale, segs);
                let cx: f32 = poly.iter().map(|q| q.0).sum::<f32>() / poly.len() as f32;
                let cy: f32 = poly.iter().map(|q| q.1).sum::<f32>() / poly.len() as f32;
                push_vertex(&mut verts, [cx, cy], [uv[0], uv[1]], *color);
                for q in &poly {
                    push_vertex(&mut verts, [q.0, q.1], [uv[0], uv[1]], *color);
                }
                for i in 0..poly.len() as u16 {
                    let a = base + 1 + i;
                    let b = base + 1 + (i + 1) % poly.len() as u16;
                    indices.extend_from_slice(&[base, a, b]);
                }
                p.white_tex
            }
            Cmd::Tri { p: pts, color } => {
                for q in pts {
                    push_vertex(&mut verts, [q.0 * scale, q.1 * scale], [uv[0], uv[1]], *color);
                }
                indices.extend_from_slice(&[base, base + 1, base + 2]);
                p.white_tex
            }
            // A quad is one shape. Its two triangles share an edge, and a pixel
            // on that edge carries half of each: emitted as two draws, only the
            // half that wins the fill rule reaches the framebuffer and the
            // middle of a slanted stroke comes out dimmer than its ends. One
            // span keeps both halves in one coverage tile, blended once.
            Cmd::Quad { p: pts, color } => {
                for q in pts {
                    push_vertex(&mut verts, [q.0 * scale, q.1 * scale], [uv[0], uv[1]], *color);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                p.white_tex
            }
            Cmd::Gradient { x, y, w, h, top, bottom } => {
                
                let (x0, y0) = (x * scale, y * scale);
                let (x1, y1) = ((x + w) * scale, (y + h) * scale);
                for (px, py, c) in [(x0, y0, *top), (x1, y0, *top), (x1, y1, *bottom), (x0, y1, *bottom)] {
                    push_vertex(&mut verts, [px, py], [uv[0], uv[1]], c);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                p.white_tex
            }
        };
        let count = (indices.len() - idx_before) as u32;
        let first = idx_before as u32;
        if count > 0 {
            spans.push(Batch {
                tex,
                first_index: first,
                index_count: count,
                vertex_offset: chunk_start as u32,
                clip: clip_px,
            });
        }
        match batches.last_mut() {
            Some(b)
                if b.tex == tex
                    && b.vertex_offset == chunk_start as u32
                    && b.clip == clip_px =>
            {
                b.index_count += count
            }
            _ => batches.push(Batch {
                tex,
                first_index: first,
                index_count: count,
                vertex_offset: chunk_start as u32,
                clip: clip_px,
            }),
        }
    }
    Expanded { verts, indices, batches, spans, quads: cmds.len() as u32 }
}
