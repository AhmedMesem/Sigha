//! The command stream's own tests, kept on the drawing side because they render
//! what they build: the stream is the engine's, the rasterizer is the window's.

#[cfg(test)]
mod tests {
    use sigha_raster::draw::*;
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
        for &k in &[1.0f32, 2.0, 3.0] {
            for &w in &[1.0f32, 2.0] {
                let view = View::new(k, 4.0, 4.0);
                
                let cx = 10.0 + w * 0.5;
                let cmds = view.stroke(cx, 6.0, cx, 20.0, w, WHITE);
                let f = frame(&cmds, 96, 96);
                let y = (4.0 + 13.0 * k) as u32;
                let (cov, n) = run(&f, y);
                assert!(
                    (cov - w * k).abs() < 0.1,
                    "zoom {k} width {w}: covered {cov:.2} px, wanted {:.2}",
                    w * k
                );
                assert_eq!(n, (w * k).round() as u32, "zoom {k} width {w}: run {n} px");
            }
        }
    }

    #[test]
    fn a_diagonal_stroke_is_one_continuous_band() {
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
            }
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
    use sigha_raster::draw::*;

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
