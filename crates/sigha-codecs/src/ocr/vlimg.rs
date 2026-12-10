pub struct ImageU8 {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

pub fn load_ppm(path: &str) -> Result<ImageU8, String> {
    let raw = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut i = 0usize;
    let field = |raw: &[u8], i: &mut usize| -> Result<Vec<u8>, String> {
        
        loop {
            while *i < raw.len() && (raw[*i] as char).is_ascii_whitespace() {
                *i += 1;
            }
            if *i < raw.len() && raw[*i] == b'#' {
                while *i < raw.len() && raw[*i] != b'\n' {
                    *i += 1;
                }
            } else {
                break;
            }
        }
        let s = *i;
        while *i < raw.len() && !(raw[*i] as char).is_ascii_whitespace() {
            *i += 1;
        }
        if s == *i {
            return Err("ppm: unexpected end of header".into());
        }
        Ok(raw[s..*i].to_vec())
    };
    if field(&raw, &mut i)? != b"P6" {
        return Err(format!("{path}: not a binary PPM (P6)"));
    }
    let w: usize = String::from_utf8_lossy(&field(&raw, &mut i)?)
        .parse()
        .map_err(|_| "ppm: bad width".to_string())?;
    let h: usize = String::from_utf8_lossy(&field(&raw, &mut i)?)
        .parse()
        .map_err(|_| "ppm: bad height".to_string())?;
    let maxv: u32 = String::from_utf8_lossy(&field(&raw, &mut i)?)
        .parse()
        .map_err(|_| "ppm: bad maxval".to_string())?;
    if maxv != 255 {
        return Err(format!("ppm: maxval {maxv} unsupported (want 255)"));
    }
    i += 1; 
    let need = w * h * 3;
    if raw.len() - i < need {
        return Err(format!("ppm: truncated pixel data ({} < {need})", raw.len() - i));
    }
    Ok(ImageU8 { w, h, data: raw[i..i + need].to_vec() })
}

fn round_half_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    let r = if d < 0.5 {
        f
    } else if d > 0.5 {
        f + 1.0
    } else if (f as i64) % 2 == 0 {
        f
    } else {
        f + 1.0
    };
    r as i64
}

pub fn smart_resize(w: usize, h: usize, align: i64, min_pixels: i64, max_pixels: i64) -> (usize, usize) {
    let (w, h) = (w as i64, h as i64);
    if w <= 0 || h <= 0 {
        return (0, 0);
    }
    let round_by = |x: f64| round_half_even(x / align as f64) * align;
    let ceil_by = |x: f64| (x / align as f64).ceil() as i64 * align;
    let floor_by = |x: f64| (x / align as f64).floor() as i64 * align;

    let mut w_bar = round_by(w as f64).max(align);
    let mut h_bar = round_by(h as f64).max(align);
    if max_pixels > 0 && h_bar * w_bar > max_pixels {
        let beta = ((h * w) as f64 / max_pixels as f64).sqrt();
        h_bar = floor_by(h as f64 / beta).max(align);
        w_bar = floor_by(w as f64 / beta).max(align);
    } else if min_pixels > 0 && h_bar * w_bar < min_pixels {
        let beta = (min_pixels as f64 / (h * w) as f64).sqrt();
        h_bar = ceil_by(h as f64 * beta);
        w_bar = ceil_by(w as f64 * beta);
    }
    (w_bar as usize, h_bar as usize)
}

const PRECISION_BITS: i32 = 32 - 8 - 2; 

fn bicubic_filter(mut x: f64) -> f64 {
    const A: f64 = -0.5;
    if x < 0.0 {
        x = -x;
    }
    if x < 1.0 {
        ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * A
    } else {
        0.0
    }
}

fn precompute_weights(in_size: usize, out_size: usize) -> (Vec<(i32, i32)>, Vec<i32>, usize) {
    let filter_support = 2.0f64; 
    let scale = in_size as f64 / out_size as f64;
    let filterscale = scale.max(1.0);
    let support = filter_support * filterscale;
    let ksize = (support.ceil() as usize) * 2 + 1;

    let mut bounds = vec![(0i32, 0i32); out_size];
    let mut weights = vec![0i32; out_size * ksize];
    let fxp_scale = (1u64 << PRECISION_BITS) as f64;

    for xx in 0..out_size {
        let center = (xx as f64 + 0.5) * scale;
        let ss = 1.0 / filterscale;
        let mut xmin = (center - support + 0.5) as i32; 
        if xmin < 0 {
            xmin = 0;
        }
        let mut xmax = (center + support + 0.5) as i32;
        if xmax > in_size as i32 {
            xmax = in_size as i32;
        }
        let xcnt = xmax - xmin;
        let mut ww = 0.0f64;
        let row = &mut weights[xx * ksize..(xx + 1) * ksize];
        let mut fw = vec![0.0f64; ksize];
        for (x, slot) in fw.iter_mut().enumerate().take(xcnt as usize) {
            let w = bicubic_filter(((x as i32 + xmin) as f64 - center + 0.5) * ss);
            *slot = w;
            ww += w;
        }
        if ww != 0.0 {
            for slot in fw.iter_mut().take(xcnt as usize) {
                *slot /= ww;
            }
        }
        
        for x in 0..ksize {
            let v = fw[x] * fxp_scale + if fw[x] < 0.0 { -0.5 } else { 0.5 };
            row[x] = v as i32; 
        }
        bounds[xx] = (xmin, xcnt);
    }
    (bounds, weights, ksize)
}

fn clip8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

pub fn resize_bicubic(img: &ImageU8, out_w: usize, out_h: usize) -> ImageU8 {
    let (in_w, in_h) = (img.w, img.h);
    
    let (hb, hw, hks) = precompute_weights(in_w, out_w);
    let mut tmp = vec![0u8; out_w * in_h * 3];
    let bias = 1i32 << (PRECISION_BITS - 1);
    for yy in 0..in_h {
        let srow = &img.data[yy * in_w * 3..(yy + 1) * in_w * 3];
        let drow = &mut tmp[yy * out_w * 3..(yy + 1) * out_w * 3];
        for xx in 0..out_w {
            let (xmin, xcnt) = hb[xx];
            let k = &hw[xx * hks..xx * hks + hks];
            let p = &srow[xmin as usize * 3..];
            let (mut s0, mut s1, mut s2) = (bias, bias, bias);
            for x in 0..xcnt as usize {
                s0 += p[x * 3] as i32 * k[x];
                s1 += p[x * 3 + 1] as i32 * k[x];
                s2 += p[x * 3 + 2] as i32 * k[x];
            }
            drow[xx * 3] = clip8(s0 >> PRECISION_BITS);
            drow[xx * 3 + 1] = clip8(s1 >> PRECISION_BITS);
            drow[xx * 3 + 2] = clip8(s2 >> PRECISION_BITS);
        }
    }
    
    let (vb, vw, vks) = precompute_weights(in_h, out_h);
    let row_elems = out_w * 3;
    let mut out = vec![0u8; row_elems * out_h];
    let mut acc = vec![0i32; row_elems];
    for yy in 0..out_h {
        let (ymin, ycnt) = vb[yy];
        let k = &vw[yy * vks..yy * vks + vks];
        acc.fill(bias);
        for y in 0..ycnt as usize {
            let srow = &tmp[(ymin as usize + y) * row_elems..(ymin as usize + y) * row_elems + row_elems];
            let w = k[y];
            for i in 0..row_elems {
                acc[i] += srow[i] as i32 * w;
            }
        }
        let drow = &mut out[yy * row_elems..(yy + 1) * row_elems];
        for i in 0..row_elems {
            drow[i] = clip8(acc[i] >> PRECISION_BITS);
        }
    }
    ImageU8 { w: out_w, h: out_h, data: out }
}

pub fn to_f32_norm(img: &ImageU8, mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let plane = img.w * img.h;
    let mut out = vec![0.0f32; 3 * plane];
    for i in 0..plane {
        for c in 0..3 {
            out[c * plane + i] = (img.data[i * 3 + c] as f32 / 255.0 - mean[c]) / std[c];
        }
    }
    out
}
