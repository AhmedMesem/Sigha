


















pub const SS: u32 = 4;


pub struct Coverage {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}


#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}




pub fn poly_edges(subpaths: &[&[(f32, f32)]], k: f32, ox: f32, oy: f32) -> Vec<Edge> {
    
    
    
    let (k, ox, oy) = (k * SS as f32, ox * SS as f32, oy * SS as f32);
    let mut out = Vec::new();
    for loop_pts in subpaths {
        if loop_pts.len() < 3 {
            continue;
        }
        for i in 0..loop_pts.len() {
            let (ax, ay) = loop_pts[i];
            let (bx, by) = loop_pts[(i + 1) % loop_pts.len()];
            let (x0, y0) = (ax * k + ox, ay * k + oy);
            let (x1, y1) = (bx * k + ox, by * k + oy);
            if (y0 - y1).abs() < f32::EPSILON {
                continue; 
            }
            out.push(Edge { x0, y0, x1, y1 });
        }
    }
    out
}







pub fn fill_edges(edges: &[Edge], w: u32, h: u32, dx: f32, dy: f32) -> Vec<u8> {
    let c = fill_edges_bbox(edges, w, h, dx, dy);
    let mut out = vec![0u8; (w * h) as usize];
    for row in 0..c.h as usize {
        let src = row * c.w as usize;
        let dst = (c.y as usize + row) * w as usize + c.x as usize;
        out[dst..dst + c.w as usize].copy_from_slice(&c.data[src..src + c.w as usize]);
    }
    out
}












pub fn fill_edges_bbox(edges: &[Edge], w: u32, h: u32, dx: f32, dy: f32) -> Coverage {
    if w == 0 || h == 0 || edges.is_empty() {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let (mut minx, mut maxx) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut miny, mut maxy) = (f32::INFINITY, f32::NEG_INFINITY);
    for e in edges {
        let (x0, x1) = (e.x0 + dx, e.x1 + dx);
        let (y0, y1) = (e.y0 + dy, e.y1 + dy);
        minx = minx.min(x0.min(x1));
        maxx = maxx.max(x0.max(x1));
        miny = miny.min(y0.min(y1));
        maxy = maxy.max(y0.max(y1));
    }
    if !(minx.is_finite() && maxx.is_finite() && miny.is_finite() && maxy.is_finite()) {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let ss = SS as f32;
    let px0 = ((minx / ss).floor() - 1.0).max(0.0) as u32;
    let py0 = ((miny / ss).floor() - 1.0).max(0.0) as u32;
    let px1 = (((maxx / ss).ceil() + 1.0).max(0.0) as u32).min(w);
    let py1 = (((maxy / ss).ceil() + 1.0).max(0.0) as u32).min(h);
    if px1 <= px0 || py1 <= py0 {
        return Coverage { x: 0, y: 0, w: 0, h: 0, data: Vec::new() };
    }
    let (bw, bh) = (px1 - px0, py1 - py0);
    let (sx0, sx1) = (px0 * SS, px1 * SS);
    let mut cov = vec![0u8; (bw * bh) as usize];

    
    
    
    let tops: Vec<f32> = edges.iter().map(|e| e.y0.min(e.y1)).collect();
    let mut order: Vec<u32> = (0..edges.len() as u32).collect();
    order.sort_by(|&a, &b| {
        tops[a as usize]
            .partial_cmp(&tops[b as usize])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut next = 0usize;
    
    
    
    
    
    
    
    
    
    
    
    let mut crossings: Vec<(f32, u32, i32)> = Vec::with_capacity(1024);
    for sy in (py0 * SS)..(py1 * SS) {
        let y = sy as f32 + 0.5 - dy;
        crossings.retain(|&(_, i, _)| edges[i as usize].y0.max(edges[i as usize].y1) > y);
        while next < order.len() && tops[order[next] as usize] <= y {
            let i = order[next];
            let e = &edges[i as usize];
            if e.y0.max(e.y1) > y {
                let t = (y - e.y0) / (e.y1 - e.y0);
                let x = e.x0 + t * (e.x1 - e.x0) + dx;
                let wind = if e.y1 > e.y0 { 1 } else { -1 };
                crossings.push((x, i, wind));
            }
            next += 1;
        }
        if crossings.is_empty() {
            continue;
        }
        
        for c in crossings.iter_mut() {
            let e = &edges[c.1 as usize];
            let t = (y - e.y0) / (e.y1 - e.y0);
            c.0 = e.x0 + t * (e.x1 - e.x0) + dx;
        }
        if crossings.iter().any(|c| c.0.is_nan()) {
            crossings.sort_by(|a, b| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.1.cmp(&b.1))
            });
        } else {
            for i in 1..crossings.len() {
                let mut j = i;
                while j > 0 && crossings[j - 1].0 > crossings[j].0 {
                    crossings.swap(j - 1, j);
                    j -= 1;
                }
            }
        }
        let row = (sy / SS - py0) as usize * bw as usize;
        let mut wind = 0i32;
        let mut prev_x = crossings[0].0;
        for &(x, _, wnd) in &crossings {
            if wind != 0 && x > prev_x {
                
                
                
                
                
                
                
                
                
                let lo = ((prev_x as f64) - 0.5).ceil().max(sx0 as f64).min(sx1 as f64) as usize;
                let hi = ((x as f64) - 0.5).ceil().max(sx0 as f64).min(sx1 as f64) as usize;
                if hi > lo {
                    let ss = SS as usize;
                    let mut p = lo / ss;
                    while p * ss < hi {
                        let a = (p * ss).max(lo);
                        let b = ((p + 1) * ss).min(hi);
                        cov[row + p - px0 as usize] += (b - a) as u8;
                        p += 1;
                    }
                }
            }
            wind += wnd;
            prev_x = x;
        }
    }
    for c in cov.iter_mut() {
        *c = ((*c as u32 * 255 + 8) / (SS * SS)) as u8;
    }
    Coverage { x: px0, y: py0, w: bw, h: bh, data: cov }
}

