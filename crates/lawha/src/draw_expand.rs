use sigha_raster::draw::{round_rect_outline, Cmd, TexId};

/// A vertex is the position, the texture coordinate, the colour, the four edge
/// equations of the shape it belongs to, and the depth of the corner: each `(a, b, c)` with
/// `a*a + b*b = 1`, positive on the side the shape is on, so `a*x + b*y + c` is
/// the distance in pixels from a point to the edge's line. A slot of zero is
/// not an edge and bounds nothing.
///
/// Those equations are what lets the device put a slanted edge where the sweep
/// on the host puts it: the fragment shader measures the part of its pixel that
/// lies inside them, so both rasterisers are solving the same line instead of
/// one of them asking which side the pixel's centre fell on.
///
/// The depth is the last four bytes, because it is the one attribute a shape
/// without a depth of its own can leave at zero and the one a list of faces
/// cannot: it is what says which face is in front where two of them reach the
/// same pixel, and it is in the buffer rather than beside it because a device
/// cannot read a host array.
pub const VERTEX_BYTES: usize = 92;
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
    
    /// The depth of a corner, read from the vertex the device is given rather
    /// than from an array beside it. A command with no depth of its own leaves
    /// every corner at zero, so its faces tie and the first to reach a pixel
    /// carries it.
    pub fn depth(&self, i: usize) -> f32 {
        let at = i * VERTEX_BYTES + 88;
        match self.verts.get(at..at + 4) {
            Some(b) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            None => 0.0,
        }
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

const NO_EDGE: [f32; 3] = [0.0, 0.0, 0.0];

/// The equation of the edge from `p` to `q`, turned so that `inside` is on the
/// positive side. `a` and `b` are unit length, so the left-hand side is a
/// distance in pixels rather than a multiple of one.
fn edge_eq(p: (f32, f32), q: (f32, f32), inside: (f32, f32)) -> [f32; 3] {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let len = (dx * dx + dy * dy).sqrt();
    if !(len > 1e-6) {
        return NO_EDGE;
    }
    let (mut a, mut b) = (-dy / len, dx / len);
    if a * (inside.0 - p.0) + b * (inside.1 - p.1) < 0.0 {
        a = -a;
        b = -b;
    }
    [a, b, -(a * p.0 + b * p.1)]
}

/// The edges of a convex polygon, taken in the order given, oriented so that
/// its middle is the inside. A polygon of fewer than four points leaves the
/// rest of the slots empty.
fn edges_of(poly: &[(f32, f32)], inside: (f32, f32)) -> [[f32; 3]; 4] {
    let mut out = [NO_EDGE; 4];
    for i in 0..poly.len().min(4) {
        out[i] = edge_eq(poly[i], poly[(i + 1) % poly.len()], inside);
    }
    out
}

fn centroid(poly: &[(f32, f32)]) -> (f32, f32) {
    let n = poly.len().max(1) as f32;
    let sx: f32 = poly.iter().map(|q| q.0).sum();
    let sy: f32 = poly.iter().map(|q| q.1).sum();
    (sx / n, sy / n)
}

/// The polygon pushed out by `d` pixels on every edge: each vertex moves to
/// where the two edges meeting in it cross once both are `d` further out.
///
/// The device draws the shape this much wider than itself, and the coverage it
/// measures is still the true shape's. Without the extra width the rasteriser
/// never runs a fragment for a pixel whose centre falls outside the geometry,
/// and a pixel the edge crosses in half would be left as the background: the
/// sweep on the host gives that pixel half a shape, so the two would disagree
/// by half a shape exactly where the edge is.
fn dilate(poly: &[(f32, f32)], e: &[[f32; 3]], d: f32) -> Vec<(f32, f32)> {
    let n = poly.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (p, q) = (e[(i + n - 1) % n], e[i]);
        let det = p[0] * q[1] - q[0] * p[1];
        if !(det.abs() > 1e-6) {
            out.push(poly[i]);
            continue;
        }
        let (r1, r2) = (-(p[2] + d), -(q[2] + d));
        out.push(((r1 * q[1] - r2 * p[1]) / det, (p[0] * r2 - q[0] * r1) / det));
    }
    out
}

fn push_vertex(
    buf: &mut Vec<u8>,
    z: f32,
    pos: [f32; 2],
    uv: [f32; 2],
    col: [f32; 4],
    edges: &[[f32; 3]; 4],
) {
    for f in [pos[0], pos[1], uv[0], uv[1], col[0], col[1], col[2], col[3]] {
        buf.extend_from_slice(&f.to_le_bytes());
    }
    for e in edges {
        for f in e {
            buf.extend_from_slice(&f.to_le_bytes());
        }
    }
    buf.extend_from_slice(&pos[0].to_le_bytes());
    buf.extend_from_slice(&pos[1].to_le_bytes());
    buf.extend_from_slice(&z.to_le_bytes());
}

/// Push a vertex the device should draw at `drawn` while the host keeps
/// `pos`: the host sweeps the true shape, the device needs the wider one.
fn push_wide(
    buf: &mut Vec<u8>,
    z: f32,
    pos: [f32; 2],
    drawn: (f32, f32),
    uv: [f32; 2],
    col: [f32; 4],
    edges: &[[f32; 3]; 4],
) {
    let start = buf.len();
    push_vertex(buf, z, pos, uv, col, edges);
    let b = &mut buf[start + 80..start + 88];
    b[0..4].copy_from_slice(&drawn.0.to_le_bytes());
    b[4..8].copy_from_slice(&drawn.1.to_le_bytes());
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
            sigha_guardmax::law!(limits, unclassified);
            chunk_start = verts.len() / VERTEX_BYTES;
        }
        let base = (verts.len() / VERTEX_BYTES - chunk_start) as u16;
        let idx_before = indices.len();
        let mut own_spans = false;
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
                let poly = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
                let e = edges_of(&poly, centroid(&poly));
                let dp = dilate(&poly, &e, 1.0);
                for (i, (px, py, u, v)) in [
                    (x0, y0, src[0], src[1]),
                    (x1, y0, src[2], src[1]),
                    (x1, y1, src[2], src[3]),
                    (x0, y1, src[0], src[3]),
                ]
                .into_iter()
                .enumerate()
                {
                    push_wide(&mut verts, 0.0, [px, py], dp[i], [u, v], *color, &e);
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
                let poly = [(cx0, cy0), (cx1, cy0), (cx1, cy1), (cx0, cy1)];
                let e = edges_of(&poly, centroid(&poly));
                let dp = dilate(&poly, &e, 1.0);
                for (i, (px, py)) in [(cx0, cy0), (cx1, cy0), (cx1, cy1), (cx0, cy1)].into_iter().enumerate() {
                    let (dx, dy) = dp[i];
                    push_wide(&mut verts, 0.0, [px, py], (dx, dy), [ux(px), vy(py)], *color, &e);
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
                let n = ((sweep.abs() * r_out / 4.0).ceil() as usize).clamp(8, 128);
                let full = (sweep.abs() - std::f32::consts::TAU).abs() < 1e-4;
                let at = |k: usize, r: f32| {
                    let a = start + sweep * k as f32 / n as f32;
                    (cx + a.sin() * r, cy - a.cos() * r)
                };
                // A ring is a band, and each piece of it between two stations is
                // a quad whose two long sides are chords of its two rims. Those
                // two are the edges: the sides running from one rim to the other
                // are inside the band, and a pixel is covered once however many
                // pieces meet in it. A ring that does not close also has a real
                // edge where it starts and where it stops.
                for k in 1..=n {
                    let (o0, o1) = (at(k - 1, r_out), at(k, r_out));
                    let (i0, i1) = (at(k - 1, r_in), at(k, r_in));
                    let mid = (
                        (o0.0 + o1.0 + i1.0 + i0.0) * 0.25,
                        (o0.1 + o1.1 + i1.1 + i0.1) * 0.25,
                    );
                    let mut e = [NO_EDGE; 4];
                    e[0] = edge_eq(o0, o1, mid);
                    e[1] = edge_eq(i0, i1, mid);
                    if !full {
                        if k == 1 {
                            e[2] = edge_eq(i0, o0, mid);
                        }
                        if k == n {
                            e[3] = edge_eq(i1, o1, mid);
                        }
                    }
                    let voff = verts.len() / VERTEX_BYTES - chunk_start;
                    for tri in [[o0, o1, i1], [o0, i1, i0]] {
                        for q in tri {
                            push_vertex(&mut verts, 0.0, [q.0, q.1], [uv[0], uv[1]], *color, &e);
                        }
                    }
                    for i in 0..6u16 {
                        indices.push(voff as u16 + i);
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
                push_vertex(&mut verts, 0.0, [cx, cy], [uv[0], uv[1]], *color, &[NO_EDGE; 4]);
                let rim: Vec<[f32; 3]> = (0..poly.len())
                    .map(|i| edge_eq(poly[i], poly[(i + 1) % poly.len()], (cx, cy)))
                    .collect();
                let dp = dilate(&poly, &rim, 1.0);
                for i in 0..poly.len() {
                    // A rim vertex carries the edge that leaves it, which is the
                    // one boundary edge of the triangle it opens. The centre
                    // carries none: the two edges a fan triangle runs from the
                    // centre to the rim are inside the shape, and a pixel is
                    // covered once however many triangles meet in it.
                    let mut e = [NO_EDGE; 4];
                    e[0] = rim[i];
                    let q = poly[i];
                    push_wide(&mut verts, 0.0, [q.0, q.1], dp[i], [uv[0], uv[1]], *color, &e);
                }
                for i in 0..poly.len() as u16 {
                    // The rim vertex goes first so a flat attribute reads the
                    // edge this triangle owns and not the centre's empty slot.
                    let a = base + 1 + i;
                    let b = base + 1 + (i + 1) % poly.len() as u16;
                    indices.extend_from_slice(&[a, base, b]);
                }
                p.white_tex
            }
            Cmd::Tri { p: pts, color } => {
                let poly = [
                    (pts[0].0 * scale, pts[0].1 * scale),
                    (pts[1].0 * scale, pts[1].1 * scale),
                    (pts[2].0 * scale, pts[2].1 * scale),
                ];
                let e = edges_of(&poly, centroid(&poly));
                let dp = dilate(&poly, &e, 1.0);
                for (i, q) in poly.into_iter().enumerate() {
                    push_wide(&mut verts, 0.0, [q.0, q.1], dp[i], [uv[0], uv[1]], *color, &e);
                }
                indices.extend_from_slice(&[base, base + 1, base + 2]);
                p.white_tex
            }
            // A triangle list is one shape, so it is one span: the sweep
            // covers the whole list in one tile and a pixel on a shared edge
            // carries the surface once. The faces are emitted farthest first,
            // which is the order a path that blends as it draws needs: the
            // host does not depend on it, because it picks the nearest face at
            // the pixel's centre from the depth rather than from the order.
            Cmd::Mesh { verts: mv, tris, texture } => {
                let mut order: Vec<u32> = (0..tris.len() as u32).collect();
                let depth_of = |f: u32| -> f32 {
                    let t = tris[f as usize];
                    (mv[t[0] as usize].z + mv[t[1] as usize].z + mv[t[2] as usize].z) / 3.0
                };
                order.sort_by(|&l, &r| {
                    depth_of(r).partial_cmp(&depth_of(l)).unwrap_or(std::cmp::Ordering::Equal)
                });
                let tex = texture.unwrap_or(p.white_tex);
                // An index is sixteen bits, so a chunk holds about twenty
                // thousand faces. A list longer than that is drawn in several
                // spans, and the one edge that falls on the boundary between
                // two of them is the one seam such a list keeps.
                let mut i = 0usize;
                while i < order.len() {
                    let used = verts.len() / VERTEX_BYTES - chunk_start;
                    if used > 0 && used + 3 * (order.len() - i) > CHUNK_LIMIT {
                        sigha_guardmax::law!(limits, untestable, "no test of `lawha` reaches expand (proved by moving the limit)");
                        chunk_start = verts.len() / VERTEX_BYTES;
                    }
                    let room = (CHUNK_LIMIT - (verts.len() / VERTEX_BYTES - chunk_start)) / 3;
                    let n = room.max(1).min(order.len() - i);
                    let b0 = (verts.len() / VERTEX_BYTES - chunk_start) as u16;
                    let first = indices.len() as u32;
                    for k in 0..n {
                        let t = tris[order[i + k] as usize];
                        let (Some(a), Some(b), Some(c)) =
                            (mv.get(t[0] as usize), mv.get(t[1] as usize), mv.get(t[2] as usize))
                        else {
                            continue;
                        };
                        let poly = [
                            (a.x * scale, a.y * scale),
                            (b.x * scale, b.y * scale),
                            (c.x * scale, c.y * scale),
                        ];
                        let e = edges_of(&poly, centroid(&poly));
                        let dp = dilate(&poly, &e, 1.0);
                        for (j, (q, v)) in poly.into_iter().zip([a, b, c]).enumerate() {
                            let st = if texture.is_some() { [v.u, v.v] } else { [uv[0], uv[1]] };
                            push_wide(
                                &mut verts,
                                v.z,
                                [q.0, q.1],
                                dp[j],
                                st,
                                v.color,
                                &e,
                            );
                        }
                        let at = b0 + (3 * k) as u16;
                        indices.extend_from_slice(&[at, at + 1, at + 2]);
                    }
                    let count = indices.len() as u32 - first;
                    if count > 0 {
                        let b = Batch {
                            tex,
                            first_index: first,
                            index_count: count,
                            vertex_offset: chunk_start as u32,
                            clip: clip_px,
                        };
                        spans.push(b);
                        batches.push(b);
                    }
                    i += n;
                }
                own_spans = true;
                tex
            }
            // A quad is one shape. Its two triangles share an edge, and a pixel
            // on that edge carries half of each: emitted as two draws, only the
            // half that wins the fill rule reaches the framebuffer and the
            // middle of a slanted stroke comes out dimmer than its ends. One
            // span keeps both halves in one coverage tile, blended once.
            Cmd::Quad { p: pts, color } => {
                let poly = [
                    (pts[0].0 * scale, pts[0].1 * scale),
                    (pts[1].0 * scale, pts[1].1 * scale),
                    (pts[2].0 * scale, pts[2].1 * scale),
                    (pts[3].0 * scale, pts[3].1 * scale),
                ];
                let e = edges_of(&poly, centroid(&poly));
                let dp = dilate(&poly, &e, 1.0);
                for (i, q) in poly.into_iter().enumerate() {
                    push_wide(&mut verts, 0.0, [q.0, q.1], dp[i], [uv[0], uv[1]], *color, &e);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                p.white_tex
            }
            Cmd::Gradient { x, y, w, h, top, bottom } => {
                
                let (x0, y0) = (x * scale, y * scale);
                let (x1, y1) = ((x + w) * scale, (y + h) * scale);
                let poly = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
                let e = edges_of(&poly, centroid(&poly));
                let dp = dilate(&poly, &e, 1.0);
                for (i, (px, py, c)) in [(x0, y0, *top), (x1, y0, *top), (x1, y1, *bottom), (x0, y1, *bottom)]
                    .into_iter()
                    .enumerate()
                {
                    push_wide(&mut verts, 0.0, [px, py], dp[i], [uv[0], uv[1]], c, &e);
                }
                for i in QUAD_INDICES {
                    indices.push(base + i);
                }
                p.white_tex
            }
        };
        let count = (indices.len() - idx_before) as u32;
        let first = idx_before as u32;
        if count > 0 && !own_spans {
            spans.push(Batch {
                tex,
                first_index: first,
                index_count: count,
                vertex_offset: chunk_start as u32,
                clip: clip_px,
            });
        }
        if own_spans {
            continue;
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
