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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx_backend::Backend;
    use crate::gfx_cpu::CpuBackend;

    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

    fn frame(cmds: &[Cmd], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
        let mut b = CpuBackend::headless(w, h);
        let px = b.render_offscreen(cmds, 1.0, [0.0, 0.0, 0.0, 1.0]).expect("render");
        (w, h, px)
    }

    fn alpha_at(f: &(u32, u32, Vec<u8>), x: u32, y: u32) -> f32 {
        let (w, _, px) = f;
        let i = ((y * w + x) * 4) as usize;
        px[i] as f32 / 255.0
    }
    
    fn run(f: &(u32, u32, Vec<u8>), y: u32) -> (f32, u32) {
        let (w, _, _) = f;
        let (mut sum, mut n) = (0.0, 0);
        for x in 0..*w {
            let a = alpha_at(f, x, y);
            sum += a;
            if a >= 0.5 {
                n += 1;
            }
        }
        (sum, n)
    }

    #[test]
    fn a_stroke_covers_the_width_it_is_given_at_each_zoom() {
        let mut report = Vec::new();
        for &k in &[1.0f32, 2.0, 3.0] {
            for &w in &[1.0f32, 2.0] {
                let view = View::new(k, 4.0, 4.0);
                
                let cx = 10.0 + w * 0.5;
                let cmds = view.stroke(cx, 6.0, cx, 20.0, w, WHITE);
                let f = frame(&cmds, 96, 96);
                let y = (4.0 + 13.0 * k) as u32;
                let (cov, n) = run(&f, y);
                report.push(format!(
                    "zoom {k} width {w}: coverage {cov:.2} px, run {n} px, row {y}"
                ));
                assert!(
                    (cov - w * k).abs() < 0.1,
                    "zoom {k} width {w}: covered {cov:.2} px, wanted {:.2}",
                    w * k
                );
                assert_eq!(n, (w * k).round() as u32, "zoom {k} width {w}: run {n} px");
            }
        }
        for line in &report {
            eprintln!("{line}");
        }
    }

    #[test]
    fn a_diagonal_stroke_is_one_continuous_band() {
        let mut report = Vec::new();
        for &k in &[1.0f32, 2.0] {
            for &w in &[1.0f32, 2.0, 4.0] {
                let view = View::new(k, 3.0, 3.0);
                let cmds = view.stroke(10.0, 10.0, 40.0, 30.0, w, WHITE);
                let f = frame(&cmds, 80, 60);
                let (_, _, _) = (0, 0, 0);
                let mut rows: Vec<(u32, u32)> = Vec::new();
                for y in 0..60u32 {
                    let mut n = 0;
                    for x in 0..80u32 {
                        if alpha_at(&f, x, y) >= 0.5 {
                            n += 1;
                        }
                    }
                    if n > 0 {
                        rows.push((y, n));
                    }
                }
                let first = rows.first().map(|r| r.0).unwrap_or(0);
                let last = rows.last().map(|r| r.0).unwrap_or(0);
                assert!(!rows.is_empty(), "zoom {k} width {w}: the stroke did not draw");
                assert_eq!(
                    rows.len() as u32,
                    last - first + 1,
                    "zoom {k} width {w}: a row between {first} and {last} has no stroke in it"
                );
                let min = rows.iter().map(|r| r.1).min().unwrap_or(0);
                let max = rows.iter().map(|r| r.1).max().unwrap_or(0);
                report.push(format!(
                    "zoom {k} width {w}: {} rows from {first} to {last}, lit per row {min} to {max}",
                    rows.len()
                ));
            }
        }
        for line in &report {
            eprintln!("{line}");
        }
    }

    #[test]
    fn the_view_transform_applies_once() {
        let v = View::new(2.0, 5.0, 7.0);
        let c = Cmd::Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0, color: WHITE };
        let m = v.map_cmd(&c);
        match m {
            Cmd::Rect { x, y, w, h, .. } => {
                assert_eq!((x, y, w, h), (5.0, 7.0, 20.0, 20.0), "near corner and size");
                assert_eq!((x + w, y + h), (25.0, 27.0), "far corner");
            }
            other => panic!("a rect stays a rect, got {other:?}"),
        }
        
        let twice = v.map_cmd(&v.map_cmd(&c));
        match twice {
            Cmd::Rect { x, y, w, h, .. } => assert_eq!((x, y, w, h), (15.0, 21.0, 40.0, 40.0)),
            other => panic!("got {other:?}"),
        }
        assert_eq!(v.then(&v).map_cmd(&c), twice, "composition says twice when twice is meant");

        let f = frame(&[m], 64, 64);
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
        for py in 0..64u32 {
            for px in 0..64u32 {
                if alpha_at(&f, px, py) >= 0.5 {
                    x0 = x0.min(px);
                    y0 = y0.min(py);
                    x1 = x1.max(px);
                    y1 = y1.max(py);
                }
            }
        }
        assert_eq!(
            (x0, y0, x1 + 1, y1 + 1),
            (5, 7, 25, 27),
            "the rectangle's lit bounds in pixels"
        );
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    // A mesh corner has five numbers and only two of them are in the space a
    // view transform acts on. Scaling z by the zoom would change nothing about
    // which face wins - the order is preserved either way - so the arm leaves
    // it, the way `shifted` leaves it, and the test says so rather than leaving
    // the next reader to guess which of the two it was.
    #[test]
    fn a_mesh_maps_its_corners_and_leaves_depth_and_texture_alone() {
        let v = View {
            k: 2.0,
            ox: 10.0,
            oy: 20.0,
        };
        let c = Cmd::Mesh {
            verts: vec![MeshVert {
                x: 1.0,
                y: 2.0,
                z: 0.5,
                u: 0.25,
                v: 0.75,
                color: [1.0, 0.0, 0.0, 1.0],
            }],
            tris: vec![[0, 0, 0]],
            texture: Some(7),
        };
        match v.map_cmd(&c) {
            Cmd::Mesh {
                verts,
                tris,
                texture,
            } => {
                assert_eq!(verts[0].x, 12.0);
                assert_eq!(verts[0].y, 24.0);
                assert_eq!(verts[0].z, 0.5, "depth is not in the view's space");
                assert_eq!((verts[0].u, verts[0].v), (0.25, 0.75));
                assert_eq!(verts[0].color, [1.0, 0.0, 0.0, 1.0]);
                assert_eq!(tris, vec![[0, 0, 0]]);
                assert_eq!(texture, Some(7));
            }
            _ => panic!("a mesh has to map to a mesh"),
        }
    }
}
