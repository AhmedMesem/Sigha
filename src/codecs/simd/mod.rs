#![allow(unsafe_code)]






pub mod sad;




pub fn butterfly_scalar(lo_r: &mut [f32], lo_i: &mut [f32], hi_r: &mut [f32], hi_i: &mut [f32], wr: &[f32], wi: &[f32]) {
    for k in 0..lo_r.len() {
        let tr = hi_r[k] * wr[k] - hi_i[k] * wi[k];
        let ti = hi_r[k] * wi[k] + hi_i[k] * wr[k];
        hi_r[k] = lo_r[k] - tr; hi_i[k] = lo_i[k] - ti;
        lo_r[k] += tr; lo_i[k] += ti;
    }
}


pub fn butterfly(lo_r: &mut [f32], lo_i: &mut [f32], hi_r: &mut [f32], hi_i: &mut [f32], wr: &[f32], wi: &[f32]) {
    let n = lo_r.len();
    assert!(lo_i.len() == n && hi_r.len() == n && hi_i.len() == n && wr.len() == n && wi.len() == n);
    #[cfg(target_arch = "x86_64")]
    {
        if n % 8 == 0 && std::is_x86_feature_detected!("avx") {
            
            
            
            
            unsafe { butterfly_avx(lo_r, lo_i, hi_r, hi_i, wr, wi) };
            return;
        }
    }
    butterfly_scalar(lo_r, lo_i, hi_r, hi_i, wr, wi);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
unsafe fn butterfly_avx(lo_r: &mut [f32], lo_i: &mut [f32], hi_r: &mut [f32], hi_i: &mut [f32], wr: &[f32], wi: &[f32]) {
    use std::arch::x86_64::*;
    let n = lo_r.len();
    let mut k = 0;
    while k < n {
        
        let hr = _mm256_loadu_ps(hi_r.as_ptr().add(k));
        let hi = _mm256_loadu_ps(hi_i.as_ptr().add(k));
        let cr = _mm256_loadu_ps(wr.as_ptr().add(k));
        let ci = _mm256_loadu_ps(wi.as_ptr().add(k));
        let tr = _mm256_sub_ps(_mm256_mul_ps(hr, cr), _mm256_mul_ps(hi, ci));
        let ti = _mm256_add_ps(_mm256_mul_ps(hr, ci), _mm256_mul_ps(hi, cr));
        let lr = _mm256_loadu_ps(lo_r.as_ptr().add(k));
        let li = _mm256_loadu_ps(lo_i.as_ptr().add(k));
        _mm256_storeu_ps(hi_r.as_mut_ptr().add(k), _mm256_sub_ps(lr, tr));
        _mm256_storeu_ps(hi_i.as_mut_ptr().add(k), _mm256_sub_ps(li, ti));
        _mm256_storeu_ps(lo_r.as_mut_ptr().add(k), _mm256_add_ps(lr, tr));
        _mm256_storeu_ps(lo_i.as_mut_ptr().add(k), _mm256_add_ps(li, ti));
        k += 8;
    }
}

