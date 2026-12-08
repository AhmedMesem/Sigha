

















const A: f64 = 3.0;

fn kernel(x: f64) -> f64 {
    let x = x.abs();
    if x < 1e-9 {
        return 1.0;
    }
    if x >= A {
        return 0.0;
    }
    let px = std::f64::consts::PI * x;
    (px.sin() / px) * ((px / A).sin() / (px / A))
}





pub fn lanczos3_rgb(src: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    resample_8(src, w, h, nw, nh, 3, Kernel::Lanczos3)
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    
    
    Lanczos3,
    
    
    
    Triangle,
}

impl Kernel {
    fn support(self) -> f64 {
        match self {
            Kernel::Lanczos3 => A,
            Kernel::Triangle => 1.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        match self {
            Kernel::Lanczos3 => kernel(x),
            Kernel::Triangle => (1.0 - x.abs()).max(0.0),
        }
    }
}











fn taps_k(src_len: usize, dst_len: usize, k: Kernel) -> Vec<Vec<(usize, f32)>> {
    let mut out = Vec::with_capacity(dst_len);
    if src_len == 0 || dst_len == 0 {
        return out;
    }
    let ratio = src_len as f64 / dst_len as f64;
    let stretch = ratio.max(1.0);
    let support = k.support() * stretch;
    for d in 0..dst_len {
        let center = (d as f64 + 0.5) * ratio - 0.5;
        let lo = (center - support + 0.5).floor() as i64;
        let hi = (center + support - 0.5).floor() as i64;
        let mut row: Vec<(usize, f64)> = Vec::new();
        let mut sum = 0.0;
        for i in lo..=hi {
            let w = k.weight((i as f64 - center) / stretch);
            if w == 0.0 {
                continue;
            }
            row.push((i.clamp(0, src_len as i64 - 1) as usize, w));
            sum += w;
        }
        if sum != 0.0 {
            for t in &mut row {
                t.1 /= sum;
            }
        }
        
        
        
        out.push(row.into_iter().map(|(i, w)| (i, w as f32)).collect());
    }
    out
}


fn resample_8(
    src: &[u8],
    w: usize,
    h: usize,
    nw: usize,
    nh: usize,
    ch: usize,
    k: Kernel,
) -> Vec<u8> {
    assert!(src.len() >= w * h * ch, "source is shorter than {w}x{h} with {ch} channels");
    assert!(nw > 0 && nh > 0, "a resampled picture needs a size");
    if (nw, nh) == (w, h) {
        return src[..w * h * ch].to_vec();
    }
    let xw = taps_k(w, nw, k);
    let yw = taps_k(h, nh, k);
    let mut mid = vec![0f32; nw * h * ch];
    for y in 0..h {
        let row = &src[y * w * ch..(y + 1) * w * ch];
        for (x, row_taps) in xw.iter().enumerate() {
            let o = (y * nw + x) * ch;
            let mut acc = [0f32; 4];
            for &(i, kw) in row_taps {
                let p = &row[i * ch..i * ch + ch];
                for c in 0..ch {
                    acc[c] += p[c] as f32 * kw;
                }
            }
            mid[o..o + ch].copy_from_slice(&acc[..ch]);
        }
    }
    let mut out = vec![0u8; nw * nh * ch];
    for (y, col_taps) in yw.iter().enumerate() {
        for x in 0..nw {
            let mut acc = [0f32; 4];
            for &(i, kw) in col_taps {
                let p = &mid[(i * nw + x) * ch..(i * nw + x) * ch + ch];
                for c in 0..ch {
                    acc[c] += p[c] * kw;
                }
            }
            let o = (y * nw + x) * ch;
            for c in 0..ch {
                out[o + c] = acc[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}




fn resample_16(
    src: &[u16],
    w: usize,
    h: usize,
    nw: usize,
    nh: usize,
    ch: usize,
    k: Kernel,
) -> Vec<u16> {
    assert!(src.len() >= w * h * ch, "source is shorter than {w}x{h} with {ch} channels");
    assert!(nw > 0 && nh > 0, "a resampled picture needs a size");
    if (nw, nh) == (w, h) {
        return src[..w * h * ch].to_vec();
    }
    let xw = taps_k(w, nw, k);
    let yw = taps_k(h, nh, k);
    let mut mid = vec![0f32; nw * h * ch];
    for y in 0..h {
        let row = &src[y * w * ch..(y + 1) * w * ch];
        for (x, row_taps) in xw.iter().enumerate() {
            let o = (y * nw + x) * ch;
            let mut acc = [0f32; 4];
            for &(i, kw) in row_taps {
                let p = &row[i * ch..i * ch + ch];
                for c in 0..ch {
                    acc[c] += p[c] as f32 * kw;
                }
            }
            mid[o..o + ch].copy_from_slice(&acc[..ch]);
        }
    }
    let mut out = vec![0u16; nw * nh * ch];
    for (y, col_taps) in yw.iter().enumerate() {
        for x in 0..nw {
            let mut acc = [0f32; 4];
            for &(i, kw) in col_taps {
                let p = &mid[(i * nw + x) * ch..(i * nw + x) * ch + ch];
                for c in 0..ch {
                    acc[c] += p[c] * kw;
                }
            }
            let o = (y * nw + x) * ch;
            for c in 0..ch {
                out[o + c] = acc[c].round().clamp(0.0, 65535.0) as u16;
            }
        }
    }
    out
}







pub fn pix(img: &crate::pix::Pix, nw: usize, nh: usize, k: Kernel) -> crate::pix::Pix {
    use crate::pix::Pix;
    let (w, h) = (img.width() as usize, img.height() as usize);
    macro_rules! go8 {
        ($b:expr, $v:ident, $ch:expr) => {{
            let d = resample_8($b.as_raw(), w, h, nw, nh, $ch, k);
            Pix::$v(crate::pix::$v::from_raw(nw as u32, nh as u32, d).expect("resampled length"))
        }};
    }
    macro_rules! go16 {
        ($b:expr, $v:ident, $ch:expr) => {{
            let d = resample_16($b.as_raw(), w, h, nw, nh, $ch, k);
            Pix::$v(crate::pix::$v::from_raw(nw as u32, nh as u32, d).expect("resampled length"))
        }};
    }
    match img {
        Pix::L8(b) => go8!(b, L8, 1),
        Pix::La8(b) => go8!(b, La8, 2),
        Pix::Rgb8(b) => go8!(b, Rgb8, 3),
        Pix::Rgba8(b) => go8!(b, Rgba8, 4),
        Pix::L16(b) => go16!(b, L16, 1),
        Pix::La16(b) => go16!(b, La16, 2),
        Pix::Rgb16(b) => go16!(b, Rgb16, 3),
        Pix::Rgba16(b) => go16!(b, Rgba16, 4),
    }
}

