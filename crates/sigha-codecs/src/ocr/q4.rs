#[cfg(sigha_simd)]
use std::arch::x86_64::*;

pub const Q4_BLOCK: usize = 32;

pub const Q4_BLOCK_BYTES: usize = 18;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Q4Block {
    pub scale: u16,
    pub qs: [u8; 16],
}

impl Q4Block {
    pub const ZERO: Q4Block = Q4Block { scale: 0, qs: [0x88; 16] }; 

    #[inline]
    pub fn scale_f32(&self) -> f32 {
        crate::ocr::f16::f16_to_f32(self.scale)
    }
}

pub fn quantize(x: &[f32]) -> Vec<Q4Block> {
    assert!(
        x.len().is_multiple_of(Q4_BLOCK),
        "quantize: length {} is not a multiple of {Q4_BLOCK}",
        x.len()
    );
    let mut out = Vec::with_capacity(x.len() / Q4_BLOCK);
    for blk in x.as_chunks::<Q4_BLOCK>().0 {
        let mut amax = 0.0f32;
        for &v in blk {
            amax = amax.max(v.abs());
        }
        
        let scale_h = if amax == 0.0 {
            0
        } else {
            crate::ocr::f16::f16_from_f32((amax / 7.0).min(crate::ocr::f16::F16_MAX))
        };
        let scale = crate::ocr::f16::f16_to_f32(scale_h);
        let mut q = [8i8; Q4_BLOCK];
        if scale != 0.0 {
            for (i, &v) in blk.iter().enumerate() {
                q[i] = (v / scale).round().clamp(-8.0, 7.0) as i8;
            }
        }
        
        let mut qs = [0u8; 16];
        for j in 0..16 {
            let lo = (q[j] + 8) as u8 & 0x0F;
            let hi = (q[j + 16] + 8) as u8 & 0x0F;
            qs[j] = lo | (hi << 4);
        }
        out.push(Q4Block { scale: scale_h, qs });
    }
    out
}

pub fn dequantize(blocks: &[Q4Block]) -> Vec<f32> {
    let mut out = Vec::with_capacity(blocks.len() * Q4_BLOCK);
    for blk in blocks {
        let scale = blk.scale_f32();
        let mut vals = [0.0f32; Q4_BLOCK];
        for j in 0..16 {
            let lo = (blk.qs[j] & 0x0F) as i32 - 8;
            let hi = (blk.qs[j] >> 4) as i32 - 8;
            vals[j] = lo as f32 * scale;
            vals[j + 16] = hi as f32 * scale;
        }
        out.extend_from_slice(&vals);
    }
    out
}

pub fn dot_scalar(blocks: &[Q4Block], x: &[f32]) -> f32 {
    assert_eq!(x.len(), blocks.len() * Q4_BLOCK, "dot: x length must match blocks");
    let mut acc = 0.0f32;
    for (bi, blk) in blocks.iter().enumerate() {
        let xb = &x[bi * Q4_BLOCK..(bi + 1) * Q4_BLOCK];
        let mut s = 0.0f32;
        for j in 0..16 {
            let lo = (blk.qs[j] & 0x0F) as i32 - 8;
            let hi = (blk.qs[j] >> 4) as i32 - 8;
            s += lo as f32 * xb[j] + hi as f32 * xb[j + 16];
        }
        acc += s * blk.scale_f32();
    }
    acc
}

#[cfg(sigha_simd)]
#[inline]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn hsum_ps(v: __m256) -> f32 { unsafe {
    let mut t = [0.0f32; 8];
    _mm256_storeu_ps(t.as_mut_ptr(), v);
    t.iter().sum()
}}

#[cfg(sigha_simd)]
pub fn dot_avx2(blocks: &[Q4Block], x: &[f32]) -> f32 {
    assert!(crate::ocr::gemm::avx2_available(), "AVX2+FMA not available on this CPU");
    assert_eq!(x.len(), blocks.len() * Q4_BLOCK, "dot: x length must match blocks");
    unsafe { dot_avx2_unchecked(blocks, x) }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_avx2_unchecked(blocks: &[Q4Block], x: &[f32]) -> f32 { unsafe {
    let nib = _mm_set1_epi8(0x0F);
    let eight = _mm_set1_epi8(8);
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut acc2 = _mm256_setzero_ps();
    let mut acc3 = _mm256_setzero_ps();
    for (bi, blk) in blocks.iter().enumerate() {
        
        let raw = _mm_loadu_si128(blk.qs.as_ptr() as *const __m128i);
        let lo = _mm_sub_epi8(_mm_and_si128(raw, nib), eight);
        let hi = _mm_sub_epi8(_mm_and_si128(_mm_srli_epi16(raw, 4), nib), eight);
        let q8 = _mm256_set_m128i(hi, lo);

        let xp = x.as_ptr().add(bi * Q4_BLOCK);
        let q0 = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm256_castsi256_si128(q8)));
        let q1 = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(_mm256_castsi256_si128(q8), 8)));
        let q2 = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm256_extracti128_si256(q8, 1)));
        let q3 = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(_mm256_extracti128_si256(q8, 1), 8)));

        let s = _mm256_cvtph_ps(_mm_set1_epi16(blk.scale as i16));
        acc0 = _mm256_fmadd_ps(_mm256_mul_ps(q0, s), _mm256_loadu_ps(xp), acc0);
        acc1 = _mm256_fmadd_ps(_mm256_mul_ps(q1, s), _mm256_loadu_ps(xp.add(8)), acc1);
        acc2 = _mm256_fmadd_ps(_mm256_mul_ps(q2, s), _mm256_loadu_ps(xp.add(16)), acc2);
        acc3 = _mm256_fmadd_ps(_mm256_mul_ps(q3, s), _mm256_loadu_ps(xp.add(24)), acc3);
    }
    hsum_ps(_mm256_add_ps(_mm256_add_ps(acc0, acc1), _mm256_add_ps(acc2, acc3)))
}}

pub fn dot(blocks: &[Q4Block], x: &[f32]) -> f32 {
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            return dot_avx2(blocks, x);
        }
    }
    dot_scalar(blocks, x)
}

pub fn blocks_per_row(ncols: usize) -> usize {
    assert!(ncols.is_multiple_of(Q4_BLOCK), "ncols must be a multiple of {Q4_BLOCK}");
    ncols / Q4_BLOCK
}

pub fn dequant_blocks_into(blocks: &[Q4Block], out: &mut [f32]) {
    assert_eq!(out.len(), blocks.len() * Q4_BLOCK, "dequant_blocks_into: out length");
    #[cfg(sigha_simd)]
    if crate::ocr::gemm::avx2_available() {
        // SAFETY: the features dequant_blocks_avx2 is compiled for were just checked.
        unsafe { dequant_blocks_avx2(blocks, out) };
        return;
    }
    {
        for (bi, blk) in blocks.iter().enumerate() {
            let scale = blk.scale_f32();
            let o = &mut out[bi * Q4_BLOCK..(bi + 1) * Q4_BLOCK];
            for j in 0..16 {
                o[j] = ((blk.qs[j] & 0x0F) as i32 - 8) as f32 * scale;
                o[j + 16] = ((blk.qs[j] >> 4) as i32 - 8) as f32 * scale;
            }
        }
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dequant_blocks_avx2(blocks: &[Q4Block], out: &mut [f32]) { unsafe {
    let nib = _mm_set1_epi8(0x0F);
    let eight = _mm_set1_epi8(8);
    for (bi, blk) in blocks.iter().enumerate() {
        let raw = _mm_loadu_si128(blk.qs.as_ptr() as *const __m128i);
        let lo = _mm_sub_epi8(_mm_and_si128(raw, nib), eight); 
        let hi = _mm_sub_epi8(_mm_and_si128(_mm_srli_epi16(raw, 4), nib), eight); 
        let s = _mm256_cvtph_ps(_mm_set1_epi16(blk.scale as i16));
        let o = out.as_mut_ptr().add(bi * Q4_BLOCK);
        let f0 = _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(lo)), s);
        let f1 = _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(lo, 8))), s);
        let f2 = _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(hi)), s);
        let f3 = _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(hi, 8))), s);
        _mm256_storeu_ps(o, f0);
        _mm256_storeu_ps(o.add(8), f1);
        _mm256_storeu_ps(o.add(16), f2);
        _mm256_storeu_ps(o.add(24), f3);
    }
}}

pub struct XQ8 {
    pub qs: Vec<i8>,
    pub scales: Vec<f32>,
    
    pub corr: Vec<f32>,
}

impl XQ8 {
    
    pub fn new() -> XQ8 {
        XQ8 { qs: Vec::new(), scales: Vec::new(), corr: Vec::new() }
    }

    pub fn dequantize(&self) -> Vec<f32> {
        assert_eq!(self.scales.len() * Q4_BLOCK, self.qs.len(), "dequantize: block count");
        let mut out = vec![0.0f32; self.qs.len()];
        for (i, &q) in self.qs.iter().enumerate() {
            out[i] = q as f32 * self.scales[i / Q4_BLOCK];
        }
        out
    }
}

impl Default for XQ8 {
    fn default() -> XQ8 {
        XQ8::new()
    }
}

pub fn quantize_x(x: &[f32]) -> XQ8 {
    let mut out = XQ8::new();
    quantize_x_into(x, &mut out);
    out
}

pub fn quantize_x_into(x: &[f32], out: &mut XQ8) {
    assert!(x.len().is_multiple_of(Q4_BLOCK), "quantize_x: length {} not a multiple of 32", x.len());
    let nb = x.len() / Q4_BLOCK;
    out.qs.clear();
    out.scales.clear();
    out.corr.clear();
    out.qs.resize(x.len(), 0i8);
    out.scales.resize(nb, 0.0f32);
    out.corr.resize(nb, 0.0f32);
    #[cfg(sigha_simd)]
    if crate::ocr::gemm::avx2_available() {
        // SAFETY: the features quantize_x_avx2 is compiled for were just checked.
        unsafe { quantize_x_avx2(x, out) };
        return;
    }
    quantize_x_scalar(x, out);
}

fn quantize_x_scalar(x: &[f32], out: &mut XQ8) {
    for (bi, blk) in x.as_chunks::<Q4_BLOCK>().0.iter().enumerate() {
        let mut amax = 0.0f32;
        for &v in blk {
            amax = amax.max(v.abs());
        }
        let d = if amax == 0.0 { 1.0 } else { amax / 127.0 };
        let mut s = 0i32;
        for (j, &v) in blk.iter().enumerate() {
            let q = (v / d).round().clamp(-127.0, 127.0) as i8;
            out.qs[bi * Q4_BLOCK + j] = if amax == 0.0 { 0 } else { q };
            s += out.qs[bi * Q4_BLOCK + j] as i32;
        }
        out.scales[bi] = if amax == 0.0 { 0.0 } else { d };
        out.corr[bi] = -8.0 * s as f32;
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn quantize_x_avx2(x: &[f32], out: &mut XQ8) { unsafe {
    let sign = _mm256_set1_ps(-0.0);
    let half = _mm256_set1_ps(0.5);
    let lo_c = _mm256_set1_ps(-127.0);
    let hi_c = _mm256_set1_ps(127.0);
    for (bi, blk) in x.as_chunks::<Q4_BLOCK>().0.iter().enumerate() {
        let v0 = _mm256_loadu_ps(blk.as_ptr());
        let v1 = _mm256_loadu_ps(blk.as_ptr().add(8));
        let v2 = _mm256_loadu_ps(blk.as_ptr().add(16));
        let v3 = _mm256_loadu_ps(blk.as_ptr().add(24));
        let a0 = _mm256_andnot_ps(sign, v0);
        let a1 = _mm256_andnot_ps(sign, v1);
        let a2 = _mm256_andnot_ps(sign, v2);
        let a3 = _mm256_andnot_ps(sign, v3);
        let m = _mm256_max_ps(_mm256_max_ps(a0, a1), _mm256_max_ps(a2, a3));
        
        let m = _mm_max_ps(_mm256_castps256_ps128(m), _mm256_extractf128_ps(m, 1));
        let m = _mm_max_ps(m, _mm_movehl_ps(m, m));
        let m = _mm_max_ss(m, _mm_shuffle_ps(m, m, 1));
        let amax = _mm_cvtss_f32(m);
        if amax == 0.0 {
            
            out.scales[bi] = 0.0;
            out.corr[bi] = -8.0 * 0.0f32;
            continue;
        }
        if !amax.is_finite() {
            
            let mut s32 = 0i32;
            for (j, &v) in blk.iter().enumerate() {
                let q = if amax == 0.0 { 0.0 } else { (v / (amax / 127.0)).round().clamp(-127.0, 127.0) };
                let q = if q.is_nan() { 0 } else { q as i8 };
                out.qs[bi * Q4_BLOCK + j] = q;
                s32 += q as i32;
            }
            out.scales[bi] = amax / 127.0;
            out.corr[bi] = -8.0 * s32 as f32;
            continue;
        }
        let d = amax / 127.0;
        let dv = _mm256_set1_ps(d);
        let qf = |v: __m256| -> __m256i {
            let q = _mm256_div_ps(v, dv);
            
            let t = _mm256_round_ps(q, _MM_FROUND_TO_ZERO);
            let f = _mm256_sub_ps(q, t);
            let up = _mm256_cmp_ps(f, half, _CMP_GE_OQ);
            let down = _mm256_cmp_ps(f, _mm256_sub_ps(_mm256_setzero_ps(), half), _CMP_LE_OQ);
            let one = _mm256_set1_ps(1.0);
            let adj = _mm256_sub_ps(_mm256_and_ps(up, one), _mm256_and_ps(down, one));
            let q = _mm256_add_ps(t, adj);
            let q = _mm256_min_ps(_mm256_max_ps(q, lo_c), hi_c);
            _mm256_cvtps_epi32(q) 
        };
        let q0 = qf(v0);
        let q1 = qf(v1);
        let q2 = qf(v2);
        let q3 = qf(v3);
        
        let p01 = _mm256_packs_epi32(q0, q1); 
        let p23 = _mm256_packs_epi32(q2, q3);
        let pb = _mm256_packs_epi16(p01, p23); 
        
        let bytes = _mm256_permutevar8x32_epi32(pb, _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7));
        _mm256_storeu_si256(out.qs.as_mut_ptr().add(bi * Q4_BLOCK) as *mut __m256i, bytes);
        
        let s32 = _mm256_add_epi32(_mm256_add_epi32(q0, q1), _mm256_add_epi32(q2, q3));
        let s = _mm_add_epi32(_mm256_castsi256_si128(s32), _mm256_extracti128_si256(s32, 1));
        let s = _mm_add_epi32(s, _mm_srli_si128(s, 8));
        let s = _mm_add_epi32(s, _mm_srli_si128(s, 4));
        let s = _mm_cvtsi128_si32(s);
        out.scales[bi] = d;
        out.corr[bi] = -8.0 * s as f32;
    }
}}

pub fn dot_q4xq8_scalar(blocks: &[Q4Block], xq: &XQ8) -> f32 {
    assert_eq!(xq.scales.len(), blocks.len(), "dot_q4xq8: block count mismatch");
    
    assert_eq!(xq.qs.len(), blocks.len() * Q4_BLOCK, "dot_q4xq8: qs length mismatch");
    assert_eq!(xq.corr.len(), blocks.len(), "dot_q4xq8: corr length mismatch");
    let mut acc = 0.0f32;
    for (bi, blk) in blocks.iter().enumerate() {
        let xb = &xq.qs[bi * Q4_BLOCK..(bi + 1) * Q4_BLOCK];
        let mut s = 0i32;
        for j in 0..16 {
            s += (blk.qs[j] & 0x0F) as i32 * xb[j] as i32;
            s += (blk.qs[j] >> 4) as i32 * xb[j + 16] as i32;
        }
        acc += blk.scale_f32() * xq.scales[bi] * (s as f32 + xq.corr[bi]);
    }
    acc
}

#[cfg(sigha_simd)]
pub fn dot_q4xq8_avx2(blocks: &[Q4Block], xq: &XQ8) -> f32 {
    assert!(crate::ocr::gemm::avx2_available(), "AVX2+FMA not available on this CPU");
    assert_eq!(xq.scales.len(), blocks.len(), "dot_q4xq8: block count mismatch");
    assert_eq!(xq.qs.len(), blocks.len() * Q4_BLOCK, "dot_q4xq8: qs length mismatch");
    assert_eq!(xq.corr.len(), blocks.len(), "dot_q4xq8: corr length mismatch");
    unsafe { dot_q4xq8_avx2_unchecked(blocks, xq) }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_q4xq8_avx2_unchecked(blocks: &[Q4Block], xq: &XQ8) -> f32 { unsafe {
    
    let nib = _mm256_set1_epi8(0x0F);
    let eight = _mm256_set1_epi8(8);
    let ones16 = _mm256_set1_epi16(1);
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let nb = blocks.len();
    let bp = blocks.as_ptr();
    let xp = xq.qs.as_ptr();
    let sp = xq.scales.as_ptr();
    let mut bi = 0;
    macro_rules! blk {
        ($i:expr, $d:expr, $acc:ident) => {{
            let b = &*bp.add($i);
            let raw = _mm_loadu_si128(b.qs.as_ptr() as *const __m128i);
            let w = _mm256_set_m128i(_mm_srli_epi16(raw, 4), raw);
            let w = _mm256_sub_epi8(_mm256_and_si256(w, nib), eight);
            let x = _mm256_loadu_si256(xp.add($i * Q4_BLOCK) as *const __m256i);
            let prod = _mm256_maddubs_epi16(_mm256_sign_epi8(w, w), _mm256_sign_epi8(x, w));
            let s32 = _mm256_madd_epi16(prod, ones16);
            $acc = _mm256_fmadd_ps(_mm256_broadcastss_ps($d), _mm256_cvtepi32_ps(s32), $acc);
        }};
    }
    
    while bi + 4 <= nb {
        let ws = _mm_cvtph_ps(_mm_set_epi16(
            0, 0, 0, 0,
            (*bp.add(bi + 3)).scale as i16,
            (*bp.add(bi + 2)).scale as i16,
            (*bp.add(bi + 1)).scale as i16,
            (*bp.add(bi)).scale as i16,
        ));
        let d4 = _mm_mul_ps(ws, _mm_loadu_ps(sp.add(bi)));
        blk!(bi, d4, acc0);
        blk!(bi + 1, _mm_shuffle_ps(d4, d4, 0x55), acc1);
        blk!(bi + 2, _mm_shuffle_ps(d4, d4, 0xAA), acc0);
        blk!(bi + 3, _mm_shuffle_ps(d4, d4, 0xFF), acc1);
        bi += 4;
    }
    while bi < nb {
        let d = _mm_set1_ps(crate::ocr::f16::hw((*bp.add(bi)).scale) * *sp.add(bi));
        blk!(bi, d, acc0);
        bi += 1;
    }
    hsum_ps(_mm256_add_ps(acc0, acc1))
}}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_q4xq8_rows_avx2<const R: usize, const PF: bool>(
    rows: *const Q4Block,
    bpr: usize,
    xq: &XQ8,
    out: &mut [f32; R],
) { unsafe {
    let nib = _mm256_set1_epi8(0x0F);
    let eight = _mm256_set1_epi8(8);
    let ones16 = _mm256_set1_epi16(1);
    let mut acc = [_mm256_setzero_ps(); R];
    let xp = xq.qs.as_ptr();
    let sp = xq.scales.as_ptr();
    for i in 0..bpr {
        let x = _mm256_loadu_si256(xp.add(i * Q4_BLOCK) as *const __m256i);
        let xs = *sp.add(i);
        for (r, slot) in acc.iter_mut().enumerate() {
            let b = rows.add(r * bpr + i);
            if PF && (i & 3) == 0 {
                _mm_prefetch(b.add(28) as *const i8, _MM_HINT_T0);
            }
            let raw = _mm_loadu_si128((*b).qs.as_ptr() as *const __m128i);
            let w = _mm256_set_m128i(_mm_srli_epi16(raw, 4), raw);
            let w = _mm256_sub_epi8(_mm256_and_si256(w, nib), eight);
            let prod = _mm256_maddubs_epi16(_mm256_sign_epi8(w, w), _mm256_sign_epi8(x, w));
            let s32 = _mm256_madd_epi16(prod, ones16);
            let d = _mm_cvtss_f32(_mm_cvtph_ps(_mm_cvtsi32_si128((*b).scale as i32))) * xs;
            *slot = _mm256_fmadd_ps(_mm256_set1_ps(d), _mm256_cvtepi32_ps(s32), *slot);
        }
    }
    for r in 0..R {
        out[r] = hsum_ps(acc[r]);
    }
}}

pub fn dot_rows_q4xq8(weights: &[Q4Block], bpr: usize, xq: &XQ8, out: &mut [f32], group: usize, prefetch: bool) {
    assert_eq!(weights.len(), out.len() * bpr);
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            dot_rows_q4xq8_simd(weights, bpr, xq, out, group, prefetch);
            return;
        }
    }
    let _ = (group, prefetch);
    for (r, o) in out.iter_mut().enumerate() {
        *o = dot_q4xq8_scalar(&weights[r * bpr..(r + 1) * bpr], xq);
    }
}

/// The vector half of [`dot_rows_q4xq8`], which has already established that
/// this build and this CPU have the kernels it uses.
#[cfg(sigha_simd)]
fn dot_rows_q4xq8_simd(weights: &[Q4Block], bpr: usize, xq: &XQ8, out: &mut [f32], group: usize, prefetch: bool) {
    assert!(xq.qs.len() >= bpr * Q4_BLOCK && xq.scales.len() >= bpr);
    let n = out.len();
    let mut r = 0;
    
    unsafe {
        macro_rules! go {
            ($g:literal, $pf:literal) => {
                while r + $g <= n {
                    let mut o = [0.0f32; $g];
                    dot_q4xq8_rows_avx2::<$g, $pf>(weights.as_ptr().add(r * bpr), bpr, xq, &mut o);
                    out[r..r + $g].copy_from_slice(&o);
                    r += $g;
                }
            };
        }
        match (group, prefetch) {
            (4, true) => go!(4, true),
            (4, false) => go!(4, false),
            (2, true) => go!(2, true),
            (2, false) => go!(2, false),
            (_, true) => go!(1, true),
            (_, false) => go!(1, false),
        }
        while r < n {
            out[r] = dot_q4xq8_avx2(&weights[r * bpr..(r + 1) * bpr], xq);
            r += 1;
        }
    }
}

#[repr(C, align(64))]
#[derive(Clone, Copy)]
pub struct Q4Line(pub [u8; 64]);

pub struct Q4Rep4 {
    pub lines: Vec<Q4Line>,
    pub scales: Vec<[u16; 4]>,
    pub groups: usize,
    pub bpr: usize,
}

pub fn repack4(blocks: &[Q4Block], bpr: usize) -> Q4Rep4 {
    assert!(bpr > 0 && blocks.len().is_multiple_of(bpr), "repack4: blocks must be whole rows");
    let rows = blocks.len() / bpr;
    let groups = rows / 4;
    let mut lines = Vec::with_capacity(groups * bpr);
    let mut scales = Vec::with_capacity(groups * bpr);
    for g in 0..groups {
        for b in 0..bpr {
            let mut l = [0u8; 64];
            let mut sc = [0u16; 4];
            for r in 0..4 {
                let blk = &blocks[(g * 4 + r) * bpr + b];
                l[r * 16..r * 16 + 16].copy_from_slice(&blk.qs);
                sc[r] = blk.scale;
            }
            lines.push(Q4Line(l));
            scales.push(sc);
        }
    }
    Q4Rep4 { lines, scales, groups, bpr }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_group_rep4_avx2(rep: &Q4Rep4, g: usize, xq: &XQ8, out: &mut [f32; 4]) { unsafe {
    let nib = _mm256_set1_epi8(0x0F);
    let ones8 = _mm256_set1_epi8(1);
    let ones16 = _mm256_set1_epi16(1);
    let idx01 = _mm256_setr_epi32(0, 0, 0, 0, 1, 1, 1, 1);
    let idx23 = _mm256_setr_epi32(2, 2, 2, 2, 3, 3, 3, 3);
    let bpr = rep.bpr;
    let lp = rep.lines.as_ptr().add(g * bpr);
    let sp = rep.scales.as_ptr().add(g * bpr);
    let xp = xq.qs.as_ptr();
    let xs = xq.scales.as_ptr();
    let mut a0 = _mm256_setzero_ps(); 
    let mut a1 = _mm256_setzero_ps(); 
    macro_rules! blk {
        ($i:expr) => {{
            let i = $i;
            let line = lp.add(i) as *const __m256i;
            let v01 = _mm256_load_si256(line);
            let v23 = _mm256_load_si256(line.add(1));
            let xlo = _mm256_broadcastsi128_si256(_mm_loadu_si128(xp.add(i * Q4_BLOCK) as *const __m128i));
            let xhi = _mm256_broadcastsi128_si256(_mm_loadu_si128(xp.add(i * Q4_BLOCK + 16) as *const __m128i));
            
            let sx = _mm256_add_epi16(_mm256_maddubs_epi16(ones8, xlo), _mm256_maddubs_epi16(ones8, xhi));
            let c8 = _mm256_slli_epi32(_mm256_madd_epi16(sx, ones16), 3);
            let lo01 = _mm256_and_si256(v01, nib);
            let hi01 = _mm256_and_si256(_mm256_srli_epi16(v01, 4), nib);
            let lo23 = _mm256_and_si256(v23, nib);
            let hi23 = _mm256_and_si256(_mm256_srli_epi16(v23, 4), nib);
            let p01 = _mm256_add_epi16(_mm256_maddubs_epi16(lo01, xlo), _mm256_maddubs_epi16(hi01, xhi));
            let p23 = _mm256_add_epi16(_mm256_maddubs_epi16(lo23, xlo), _mm256_maddubs_epi16(hi23, xhi));
            let s01 = _mm256_sub_epi32(_mm256_madd_epi16(p01, ones16), c8);
            let s23 = _mm256_sub_epi32(_mm256_madd_epi16(p23, ones16), c8);
            let ws = _mm_cvtph_ps(_mm_loadl_epi64(sp.add(i) as *const __m128i));
            let d4 = _mm256_castps128_ps256(_mm_mul_ps(ws, _mm_set1_ps(*xs.add(i))));
            a0 = _mm256_fmadd_ps(_mm256_permutevar8x32_ps(d4, idx01), _mm256_cvtepi32_ps(s01), a0);
            a1 = _mm256_fmadd_ps(_mm256_permutevar8x32_ps(d4, idx23), _mm256_cvtepi32_ps(s23), a1);
        }};
    }
    for i in 0..bpr {
        blk!(i);
    }
    let h = _mm256_hadd_ps(a0, a1); 
    let h = _mm256_hadd_ps(h, h); 
    let lo = _mm256_castps256_ps128(h);
    let hi = _mm256_extractf128_ps(h, 1);
    out[0] = _mm_cvtss_f32(lo);
    out[2] = _mm_cvtss_f32(_mm_shuffle_ps(lo, lo, 0x55));
    out[1] = _mm_cvtss_f32(hi);
    out[3] = _mm_cvtss_f32(_mm_shuffle_ps(hi, hi, 0x55));
}}

#[cfg(sigha_simd)]
pub fn dot_rep4(rep: &Q4Rep4, g0: usize, g1: usize, xq: &XQ8, out: &mut [f32]) {
    assert!(g0 <= g1 && g1 <= rep.groups);
    assert_eq!(out.len(), 4 * (g1 - g0));
    assert!(xq.qs.len() >= rep.bpr * Q4_BLOCK && xq.scales.len() >= rep.bpr);
    assert!(crate::ocr::gemm::avx2_available(), "dot_rep4 needs AVX2+FMA+F16C");
    for g in g0..g1 {
        let mut o = [0.0f32; 4];
        
        unsafe { dot_group_rep4_avx2(rep, g, xq, &mut o) };
        out[(g - g0) * 4..(g - g0) * 4 + 4].copy_from_slice(&o);
    }
}

pub struct ActQ8 {
    pub m: usize,
    pub k: usize,
    pub qs: Vec<i8>,
    pub scales: Vec<f32>,
    pub corr: Vec<[i32; 4]>,
}

pub fn quantize_acts(a: &[f32], m: usize, k: usize) -> ActQ8 {
    assert_eq!(a.len(), m * k);
    let nb = k / Q4_BLOCK;
    let mut out = ActQ8 { m, k, qs: Vec::with_capacity(m * k), scales: Vec::with_capacity(m * nb), corr: Vec::with_capacity(m * nb) };
    let mut x = XQ8::new();
    for r in 0..m {
        quantize_x_into(&a[r * k..(r + 1) * k], &mut x);
        out.qs.extend_from_slice(&x.qs);
        out.scales.extend_from_slice(&x.scales);
        for b in 0..nb {
            let sum: i32 = x.qs[b * Q4_BLOCK..(b + 1) * Q4_BLOCK].iter().map(|&q| q as i32).sum();
            out.corr.push([8 * sum, 0, 0, 0]);
        }
    }
    out
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn gemm_group_rep4<const R: usize>(rep: &Q4Rep4, g: usize, act: &ActQ8, j0: usize, i0: usize, i1: usize, out: &mut [[f32; 4]; R]) { unsafe {
    let nib = _mm256_set1_epi8(0x0F);
    let ones16 = _mm256_set1_epi16(1);
    let idx01 = _mm256_setr_epi32(0, 0, 0, 0, 1, 1, 1, 1);
    let idx23 = _mm256_setr_epi32(2, 2, 2, 2, 3, 3, 3, 3);
    let bpr = rep.bpr;
    let nb = act.k / Q4_BLOCK;
    debug_assert_eq!(nb, bpr);
    let lp = rep.lines.as_ptr().add(g * bpr);
    let sp = rep.scales.as_ptr().add(g * bpr);
    let mut a0 = [_mm256_setzero_ps(); R];
    let mut a1 = [_mm256_setzero_ps(); R];
    for i in i0..i1 {
        let line = lp.add(i) as *const __m256i;
        let v01 = _mm256_load_si256(line);
        let v23 = _mm256_load_si256(line.add(1));
        let lo01 = _mm256_and_si256(v01, nib);
        let hi01 = _mm256_and_si256(_mm256_srli_epi16(v01, 4), nib);
        let lo23 = _mm256_and_si256(v23, nib);
        let hi23 = _mm256_and_si256(_mm256_srli_epi16(v23, 4), nib);
        let ws = _mm256_castps128_ps256(_mm_cvtph_ps(_mm_loadl_epi64(sp.add(i) as *const __m128i)));
        let w01 = _mm256_permutevar8x32_ps(ws, idx01);
        let w23 = _mm256_permutevar8x32_ps(ws, idx23);
        for r in 0..R {
            let row = j0 + r;
            let xp = act.qs.as_ptr().add(row * act.k + i * Q4_BLOCK);
            let xlo = _mm256_broadcastsi128_si256(_mm_loadu_si128(xp as *const __m128i));
            let xhi = _mm256_broadcastsi128_si256(_mm_loadu_si128(xp.add(16) as *const __m128i));
            let cv = _mm256_broadcastsi128_si256(_mm_loadu_si128(act.corr.as_ptr().add(row * nb + i) as *const __m128i));
            let xs = _mm256_broadcast_ss(&*act.scales.as_ptr().add(row * nb + i));
            let p01 = _mm256_add_epi16(_mm256_maddubs_epi16(lo01, xlo), _mm256_maddubs_epi16(hi01, xhi));
            let p23 = _mm256_add_epi16(_mm256_maddubs_epi16(lo23, xlo), _mm256_maddubs_epi16(hi23, xhi));
            let s01 = _mm256_sub_epi32(_mm256_madd_epi16(p01, ones16), cv);
            let s23 = _mm256_sub_epi32(_mm256_madd_epi16(p23, ones16), cv);
            a0[r] = _mm256_fmadd_ps(w01, _mm256_mul_ps(_mm256_cvtepi32_ps(s01), xs), a0[r]);
            a1[r] = _mm256_fmadd_ps(w23, _mm256_mul_ps(_mm256_cvtepi32_ps(s23), xs), a1[r]);
        }
    }
    for r in 0..R {
        let h = _mm256_hadd_ps(a0[r], a1[r]);
        let h = _mm256_hadd_ps(h, h);
        let lo = _mm256_castps256_ps128(h);
        let hi = _mm256_extractf128_ps(h, 1);
        out[r][0] = _mm_cvtss_f32(lo);
        out[r][2] = _mm_cvtss_f32(_mm_shuffle_ps(lo, lo, 0x55));
        out[r][1] = _mm_cvtss_f32(hi);
        out[r][3] = _mm_cvtss_f32(_mm_shuffle_ps(hi, hi, 0x55));
    }
}}

#[cfg(sigha_simd)]
pub fn gemm_rep4_int(rep: &Q4Rep4, act: &ActQ8, c: &mut [f32], r_tile: usize) {
    let n = rep.groups * 4;
    assert_eq!(c.len(), act.m * n);
    assert!(crate::ocr::gemm::avx2_available());
    let m = act.m;
    macro_rules! run {
        ($r:literal) => {{
            let mut j = 0;
            while j + $r <= m {
                for g in 0..rep.groups {
                    let mut o = [[0.0f32; 4]; $r];
                    
                    unsafe { gemm_group_rep4::<$r>(rep, g, act, j, 0, rep.bpr, &mut o) };
                    for r in 0..$r {
                        c[(j + r) * n + g * 4..(j + r) * n + g * 4 + 4].copy_from_slice(&o[r]);
                    }
                }
                j += $r;
            }
            j
        }};
    }
    let done = match r_tile {
        4 => run!(4),
        3 => run!(3),
        _ => run!(2),
    };
    for j in done..m {
        for g in 0..rep.groups {
            let mut o = [[0.0f32; 4]; 1];
            unsafe { gemm_group_rep4::<1>(rep, g, act, j, 0, rep.bpr, &mut o) };
            c[j * n + g * 4..j * n + g * 4 + 4].copy_from_slice(&o[0]);
        }
    }
}

#[cfg(sigha_simd)]
pub fn gemm_rep4_int_groups(rep: &Q4Rep4, act: &ActQ8, c_addr: usize, ldc: usize, g0: usize, g1: usize) {
    const MB: usize = 64;
    const KB: usize = 32;
    assert!(g1 <= rep.groups && act.k / Q4_BLOCK == rep.bpr && crate::ocr::gemm::avx2_available());
    let cp = c_addr as *mut f32;
    let m = act.m;
    let mut mb = 0;
    while mb < m {
        let mend = (mb + MB).min(m);
        let mut i0 = 0;
        while i0 < rep.bpr {
            let i1 = (i0 + KB).min(rep.bpr);
            for g in g0..g1 {
                let mut j = mb;
                while j + 4 <= mend {
                    let mut o = [[0.0f32; 4]; 4];
                    
                    unsafe { gemm_group_rep4::<4>(rep, g, act, j, i0, i1, &mut o) };
                    for (r, orow) in o.iter().enumerate() {
                        for (q, &v) in orow.iter().enumerate() {
                            
                            unsafe { *cp.add((j + r) * ldc + g * 4 + q) += v };
                        }
                    }
                    j += 4;
                }
                while j < mend {
                    let mut o = [[0.0f32; 4]; 1];
                    unsafe { gemm_group_rep4::<1>(rep, g, act, j, i0, i1, &mut o) };
                    for (q, &v) in o[0].iter().enumerate() {
                        unsafe { *cp.add(j * ldc + g * 4 + q) += v };
                    }
                    j += 1;
                }
            }
            i0 = i1;
        }
        mb = mend;
    }
}

pub const ROWS_GROUP: usize = 1;

pub fn dot_q4xq8(blocks: &[Q4Block], xq: &XQ8) -> f32 {
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            return dot_q4xq8_avx2(blocks, xq);
        }
    }
    dot_q4xq8_scalar(blocks, xq)
}

pub fn matvec_scalar(weights: &[Q4Block], ncols: usize, x: &[f32], out: &mut [f32], threads: usize) {
    matvec_with(dot_scalar, weights, ncols, x, out, threads)
}

#[cfg(sigha_simd)]
pub fn matvec_avx2(weights: &[Q4Block], ncols: usize, x: &[f32], out: &mut [f32], threads: usize) {
    assert!(crate::ocr::gemm::avx2_available(), "AVX2+FMA not available on this CPU");
    matvec_with(dot_avx2, weights, ncols, x, out, threads)
}

fn matvec_with(
    f: fn(&[Q4Block], &[f32]) -> f32,
    weights: &[Q4Block],
    ncols: usize,
    x: &[f32],
    out: &mut [f32],
    threads: usize,
) {
    let bpr = blocks_per_row(ncols);
    assert_eq!(x.len(), ncols, "matvec: x length must equal ncols");
    assert_eq!(weights.len(), out.len() * bpr, "matvec: weights length must be rows * blocks_per_row");
    let rows = out.len();
    if rows == 0 {
        return;
    }
    let threads = threads.max(1).min(rows);
    let rows_per = rows.div_ceil(threads);
    if threads == 1 {
        for r in 0..rows {
            out[r] = f(&weights[r * bpr..(r + 1) * bpr], x);
        }
        return;
    }
    std::thread::scope(|s| {
        for (t, chunk) in out.chunks_mut(rows_per).enumerate() {
            let r0 = t * rows_per;
            s.spawn(move || {
                for (i, o) in chunk.iter_mut().enumerate() {
                    let r = r0 + i;
                    *o = f(&weights[r * bpr..(r + 1) * bpr], x);
                }
            });
        }
    });
}

pub fn matvec_pool_int(
    pool: &crate::ocr::pool::Pool,
    weights: &[Q4Block],
    ncols: usize,
    x: &[f32],
    out: &mut [f32],
) {
    let xq = quantize_x(x);
    let bpr = blocks_per_row(ncols);
    assert_eq!(x.len(), ncols, "matvec: x length must equal ncols");
    assert_eq!(weights.len(), out.len() * bpr, "matvec: weights length must be rows * blocks_per_row");
    let rows = out.len();
    if rows == 0 {
        return;
    }
    let t = pool.threads().min(rows);
    let rows_per = rows.div_ceil(t);
    let out_addr = out.as_mut_ptr() as usize;
    pool.run(&|i: usize| {
        let r0 = i * rows_per;
        let r1 = ((i + 1) * rows_per).min(rows);
        if r0 < r1 {
            
            let o = unsafe { std::slice::from_raw_parts_mut((out_addr as *mut f32).add(r0), r1 - r0) };
            dot_rows_q4xq8(&weights[r0 * bpr..r1 * bpr], bpr, &xq, o, ROWS_GROUP, true);
        }
    });
}

pub fn matvec_pool(
    pool: &crate::ocr::pool::Pool,
    weights: &[Q4Block],
    ncols: usize,
    x: &[f32],
    out: &mut [f32],
) {
    #[cfg(sigha_simd)]
    let f: fn(&[Q4Block], &[f32]) -> f32 =
        if crate::ocr::gemm::avx2_available() { dot_avx2 } else { dot_scalar };
    #[cfg(not(sigha_simd))]
    let f: fn(&[Q4Block], &[f32]) -> f32 = dot_scalar;
    let bpr = blocks_per_row(ncols);
    assert_eq!(x.len(), ncols, "matvec: x length must equal ncols");
    assert_eq!(weights.len(), out.len() * bpr, "matvec: weights length must be rows * blocks_per_row");
    let rows = out.len();
    if rows == 0 {
        return;
    }
    let t = pool.threads().min(rows);
    let rows_per = rows.div_ceil(t);
    let out_addr = out.as_mut_ptr() as usize;
    pool.run(&|i: usize| {
        let r0 = i * rows_per;
        let r1 = ((i + 1) * rows_per).min(rows);
        for r in r0..r1 {
            let v = f(&weights[r * bpr..(r + 1) * bpr], x);
            
            unsafe { *(out_addr as *mut f32).add(r) = v };
        }
    });
}
