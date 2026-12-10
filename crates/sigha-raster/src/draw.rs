pub type TexId = u32;

/// A corner of a face in a [`Cmd::Mesh`]: where it is, how deep it is, which
/// part of the texture it reads, and what colour it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVert {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub u: f32,
    pub v: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    
    Image {
        tex: TexId,
        src: [f32; 4],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    
    Arc {
        x: f32,
        y: f32,
        r_outer: f32,
        thickness: f32,
        start: f32,
        sweep: f32,
        color: [f32; 4],
    },
    
    RoundRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: [f32; 4],
    },
    
    Tri {
        p: [(f32, f32); 3],
        color: [f32; 4],
    },
    /// A quad as one shape, corners in order round it. Two triangles that share
    /// an edge are not two shapes: a pixel on that edge carries half of each,
    /// and drawn as two the pixel takes only the half that wins the fill rule.
    /// One quad keeps both halves in one coverage tile, blended once.
    Quad {
        p: [(f32, f32); 4],
        color: [f32; 4],
    },
    /// A triangle list as one shape.
    ///
    /// The faces of one surface are not separate shapes. Emitted one command
    /// each, every pixel their shared edge runs through is covered twice and
    /// blended twice, and the surface comes out with a dim line along each
    /// edge it is built from. As one command the whole list is swept in one
    /// tile, so a pixel on a shared edge carries the surface once, and the
    /// list reaches the device as one draw instead of one per face.
    ///
    /// The faces are not expected to overlap in screen space. Where two of
    /// them do, the one nearer the eye carries the pixel, which is what the
    /// depth is for. Nothing here resolves more than that one comparison: a
    /// list that crosses itself is a list the caller should have split.
    Mesh {
        /// Position, depth, texture coordinate and paint of each corner. The
        /// paint is per corner because the shading of a surface varies across
        /// a face, the depth is per corner because a face at an angle is at a
        /// different depth at each of them, and the texture coordinate is per
        /// corner because the part of the texture a face reads is not the same
        /// at all three.
        verts: Vec<MeshVert>,
        /// Three corner indices per face, wound the same way as `Tri`.
        tris: Vec<[u32; 3]>,
        /// The texture the corners read, or `None` for a list painted in the
        /// colour each corner carries. A list that reads a texture and one
        /// that does not are the same command: a surface with a picture on it
        /// and a surface shaded by its own normals are the same kind of thing.
        texture: Option<TexId>,
    },
    Gradient {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top: [f32; 4],
        bottom: [f32; 4],
    },
    
    Clip(Option<(f32, f32, f32, f32)>),
}

impl Cmd {
    
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        match self {
            Cmd::Rect { x, y, w, h, .. } => (*x, *y, *w, *h),
            Cmd::Image { x, y, w, h, .. } => (*x, *y, *w, *h),
            
            Cmd::Arc { x, y, r_outer, .. } => {
                (x - r_outer, y - r_outer, 2.0 * r_outer, 2.0 * r_outer)
            }
            Cmd::RoundRect { x, y, w, h, .. } => (*x, *y, *w, *h),
            Cmd::Gradient { x, y, w, h, .. } => (*x, *y, *w, *h),
            Cmd::Tri { p, .. } => {
                let x0 = p[0].0.min(p[1].0).min(p[2].0);
                let y0 = p[0].1.min(p[1].1).min(p[2].1);
                let x1 = p[0].0.max(p[1].0).max(p[2].0);
                let y1 = p[0].1.max(p[1].1).max(p[2].1);
                (x0, y0, x1 - x0, y1 - y0)
            }
            Cmd::Mesh { verts, .. } => {
                let mut it = verts.iter();
                match it.next() {
                    None => (0.0, 0.0, 0.0, 0.0),
                    Some(first) => {
                        let (mut x0, mut y0) = (first.x, first.y);
                        let (mut x1, mut y1) = (first.x, first.y);
                        for v in it {
                            x0 = x0.min(v.x);
                            y0 = y0.min(v.y);
                            x1 = x1.max(v.x);
                            y1 = y1.max(v.y);
                        }
                        (x0, y0, x1 - x0, y1 - y0)
                    }
                }
            }
            Cmd::Quad { p, .. } => {
                let mut x0 = p[0].0;
                let mut y0 = p[0].1;
                let mut x1 = p[0].0;
                let mut y1 = p[0].1;
                for q in p {
                    x0 = x0.min(q.0);
                    y0 = y0.min(q.1);
                    x1 = x1.max(q.0);
                    y1 = y1.max(q.1);
                }
                (x0, y0, x1 - x0, y1 - y0)
            }
            
            Cmd::Clip(_) => (0.0, 0.0, 0.0, 0.0),
        }
    }

    pub fn shifted(&self, dx: f32, dy: f32) -> Cmd {
        let mut c = self.clone();
        match &mut c {
            Cmd::Rect { x, y, .. } | Cmd::Image { x, y, .. } | Cmd::Arc { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Cmd::RoundRect { x, y, .. } | Cmd::Gradient { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Cmd::Tri { p, .. } => {
                for q in p.iter_mut() {
                    q.0 += dx;
                    q.1 += dy;
                }
            }
            Cmd::Quad { p, .. } => {
                for q in p.iter_mut() {
                    q.0 += dx;
                    q.1 += dy;
                }
            }
            Cmd::Mesh { verts, .. } => {
                for v in verts.iter_mut() {
                    v.x += dx;
                    v.y += dy;
                }
            }
            Cmd::Clip(Some((x, y, _, _))) => {
                *x += dx;
                *y += dy;
            }
            Cmd::Clip(None) => {}
        }
        c
    }
}

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> [f32; 4] {
    [
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a as f32 / 255.0,
    ]
}

pub fn round_rect_outline(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    segs: usize,
) -> Vec<(f32, f32)> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pts = Vec::with_capacity(4 * (segs + 1));
    if r <= 0.0 {
        pts.extend_from_slice(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
        return pts;
    }
    let n = segs.max(1);
    
    let corners = [
        (x + r, y + r, std::f32::consts::PI),
        (x + w - r, y + r, 1.5 * std::f32::consts::PI),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 0.5 * std::f32::consts::PI),
    ];
    for (cx, cy, a0) in corners {
        for i in 0..=n {
            let a = a0 + 0.5 * std::f32::consts::PI * i as f32 / n as f32;
            pts.push((cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    pts
}

pub fn point_in_polygon(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > p.1) != (yj > p.1) {
            let t = (p.1 - yi) / (yj - yi);
            if p.0 < xi + t * (xj - xi) {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

pub fn seg_cmds(x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [f32; 4]) -> Vec<Cmd> {
    if !(width > 0.0) {
        return Vec::new();
    }
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return Vec::new();
    }
    let (dx, dy) = (x1 - x0, y1 - y0);
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return Vec::new();
    }
    let h = width * 0.5;
    
    if dx.abs() < 1e-4 {
        return vec![Cmd::Rect {
            x: x0 - h,
            y: y0.min(y1),
            w: width,
            h: dy.abs(),
            color,
        }];
    }
    if dy.abs() < 1e-4 {
        return vec![Cmd::Rect {
            x: x0.min(x1),
            y: y0 - h,
            w: dx.abs(),
            h: width,
            color,
        }];
    }
    
    let len = (dx * dx + dy * dy).sqrt();
    let (nx, ny) = (-dy / len * h, dx / len * h);
    let p = [
        (x0 + nx, y0 + ny),
        (x1 + nx, y1 + ny),
        (x1 - nx, y1 - ny),
        (x0 - nx, y0 - ny),
    ];
    // One quad, not two triangles: a pixel on the shared edge would carry half
    // of each triangle and take only the half that wins the fill rule, so a
    // diagonal stroke drawn as two comes out lighter along its middle.
    vec![Cmd::Quad { p, color }]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub k: f32,
    pub ox: f32,
    pub oy: f32,
}

impl View {
    pub const IDENTITY: View = View { k: 1.0, ox: 0.0, oy: 0.0 };

    pub fn new(k: f32, ox: f32, oy: f32) -> View {
        View { k, ox, oy }
    }

    pub fn map(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.k + self.ox, p.1 * self.k + self.oy)
    }

    pub fn then(&self, outer: &View) -> View {
        View {
            k: self.k * outer.k,
            ox: self.ox * outer.k + outer.ox,
            oy: self.oy * outer.k + outer.oy,
        }
    }

    pub fn map_cmd(&self, c: &Cmd) -> Cmd {
        let (k, ox, oy) = (self.k, self.ox, self.oy);
        match c {
            Cmd::Rect { x, y, w, h, color } => Cmd::Rect {
                x: x * k + ox,
                y: y * k + oy,
                w: w * k,
                h: h * k,
                color: *color,
            },
            Cmd::RoundRect { x, y, w, h, r, color } => Cmd::RoundRect {
                x: x * k + ox,
                y: y * k + oy,
                w: w * k,
                h: h * k,
                r: r * k,
                color: *color,
            },
            Cmd::Gradient { x, y, w, h, top, bottom } => Cmd::Gradient {
                x: x * k + ox,
                y: y * k + oy,
                w: w * k,
                h: h * k,
                top: *top,
                bottom: *bottom,
            },
            Cmd::Image { tex, src, x, y, w, h, color } => Cmd::Image {
                tex: *tex,
                src: *src,
                x: x * k + ox,
                y: y * k + oy,
                w: w * k,
                h: h * k,
                color: *color,
            },
            Cmd::Arc { x, y, r_outer, thickness, start, sweep, color } => Cmd::Arc {
                x: x * k + ox,
                y: y * k + oy,
                r_outer: r_outer * k,
                thickness: thickness * k,
                start: *start,
                sweep: *sweep,
                color: *color,
            },
            Cmd::Tri { p, color } => Cmd::Tri {
                p: [self.map(p[0]), self.map(p[1]), self.map(p[2])],
                color: *color,
            },
            Cmd::Quad { p, color } => Cmd::Quad {
                p: [self.map(p[0]), self.map(p[1]), self.map(p[2]), self.map(p[3])],
                color: *color,
            },
            Cmd::Mesh { verts, tris, texture } => Cmd::Mesh {
                verts: verts
                    .iter()
                    .map(|v| MeshVert {
                        x: v.x * k + ox,
                        y: v.y * k + oy,
                        z: v.z,
                        u: v.u,
                        v: v.v,
                        color: v.color,
                    })
                    .collect(),
                tris: tris.clone(),
                texture: *texture,
            },
            Cmd::Clip(Some((x, y, w, h))) => {
                Cmd::Clip(Some((x * k + ox, y * k + oy, w * k, h * k)))
            }
            Cmd::Clip(None) => Cmd::Clip(None),
        }
    }

    pub fn map_cmds(&self, cs: &[Cmd]) -> Vec<Cmd> {
        cs.iter().map(|c| self.map_cmd(c)).collect()
    }

    pub fn stroke(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [f32; 4]) -> Vec<Cmd> {
        let (ax, ay) = self.map((x0, y0));
        let (bx, by) = self.map((x1, y1));
        seg_cmds(ax, ay, bx, by, width * self.k, color)
    }
}
