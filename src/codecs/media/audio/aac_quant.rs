




































pub fn gain(sf: u8) -> f32 {
    2f64.powf((sf as f64 - 100.0) / 4.0) as f32
}




pub fn magnitude(q: i32) -> f32 {
    (q.unsigned_abs() as f64).powf(4.0 / 3.0) as f32
}




pub const MAX_QUANT: i32 = 8191;






pub fn quantise(x: f32, sf: u8) -> i32 {
    if x == 0.0 || !x.is_finite() {
        return 0;
    }
    let g = gain(sf) as f64;
    let ax = x.abs() as f64;
    
    
    
    
    let mut q = (ax / g).powf(0.75).floor() as i64;
    if q < 0 {
        q = 0;
    }
    if q < MAX_QUANT as i64 {
        let mid = g * ((q as f64).powf(4.0 / 3.0) + ((q + 1) as f64).powf(4.0 / 3.0)) / 2.0;
        if ax > mid {
            q += 1;
        }
    }
    
    let q = q.clamp(0, MAX_QUANT as i64) as i32;
    if x < 0.0 {
        -q
    } else {
        q
    }
}



pub fn dequantise(q: i32, sf: u8) -> f32 {
    let v = magnitude(q) * gain(sf);
    if q < 0 {
        -v
    } else {
        v
    }
}









pub fn sf_to_fit(peak: f32, lav: i16) -> Option<u8> {
    if lav <= 0 || !peak.is_finite() {
        return None;
    }
    let pk = peak.abs() as f64;
    if pk == 0.0 {
        return Some(255);
    }
    
    
    
    
    let fits = |sf: u8| quantise(peak, sf).unsigned_abs() as i32 <= lav as i32;
    if !fits(255) {
        return None;
    }
    let (mut lo, mut hi) = (0u8, 255u8);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if fits(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

