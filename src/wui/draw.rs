pub type TexId = u32;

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
