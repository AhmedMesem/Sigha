pub fn sad_16x16(
    a: &[u8],
    a_off: usize,
    a_stride: usize,
    b: &[u8],
    b_off: usize,
    b_stride: usize,
    cap: i64,
) -> i64 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("sse2") {
            
            #[allow(unsafe_code)]
            return unsafe { x86::sad_16x16(a, a_off, a_stride, b, b_off, b_stride, cap) };
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("neon") {
            
            #[allow(unsafe_code)]
            return unsafe { neon::sad_16x16(a, a_off, a_stride, b, b_off, b_stride, cap) };
        }
    }
    scalar(a, a_off, a_stride, b, b_off, b_stride, cap)
}

pub fn scalar(
    a: &[u8],
    a_off: usize,
    a_stride: usize,
    b: &[u8],
    b_off: usize,
    b_stride: usize,
    cap: i64,
) -> i64 {
    let mut sad = 0i64;
    for y in 0..16 {
        let ra = &a[a_off + y * a_stride..a_off + y * a_stride + 16];
        let rb = &b[b_off + y * b_stride..b_off + y * b_stride + 16];
        for (p, q) in ra.iter().zip(rb.iter()) {
            sad += (*p as i32 - *q as i32).abs() as i64;
        }
        if sad > cap {
            return sad;
        }
    }
    sad
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    use std::arch::x86_64::*;

    #[target_feature(enable = "sse2")]
    #[allow(unsafe_code)]
    pub unsafe fn sad_16x16(
        a: &[u8],
        a_off: usize,
        a_stride: usize,
        b: &[u8],
        b_off: usize,
        b_stride: usize,
        cap: i64,
    ) -> i64 { unsafe {
        let mut sad = 0i64;
        for y in 0..16 {
            let pa = a.as_ptr().add(a_off + y * a_stride);
            let pb = b.as_ptr().add(b_off + y * b_stride);
            let va = _mm_loadu_si128(pa as *const __m128i);
            let vb = _mm_loadu_si128(pb as *const __m128i);
            
            let sums = _mm_sad_epu8(va, vb);
            let lo = _mm_cvtsi128_si64(sums) as i64;
            let hi = _mm_cvtsi128_si64(_mm_unpackhi_epi64(sums, sums)) as i64;
            sad += lo + hi;
            if sad > cap {
                return sad;
            }
        }
        sad
    }}
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::*;

    #[target_feature(enable = "neon")]
    #[allow(unsafe_code)]
    pub unsafe fn sad_16x16(
        a: &[u8],
        a_off: usize,
        a_stride: usize,
        b: &[u8],
        b_off: usize,
        b_stride: usize,
        cap: i64,
    ) -> i64 {
        let mut sad = 0i64;
        for y in 0..16 {
            let pa = a.as_ptr().add(a_off + y * a_stride);
            let pb = b.as_ptr().add(b_off + y * b_stride);
            let va = vld1q_u8(pa);
            let vb = vld1q_u8(pb);
            
            let d = vabdq_u8(va, vb);
            
            let pair = vpaddlq_u8(d);
            let quad = vpaddlq_u16(pair);
            sad += (vgetq_lane_u32(quad, 0) + vgetq_lane_u32(quad, 1)
                + vgetq_lane_u32(quad, 2) + vgetq_lane_u32(quad, 3)) as i64;
            if sad > cap {
                return sad;
            }
        }
        sad
    }
}
