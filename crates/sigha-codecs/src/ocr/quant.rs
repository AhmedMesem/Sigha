#[cfg(sigha_simd)]
use std::arch::x86_64::*;

use crate::ocr::f16::{f16_from_f32, f16_from_le, f16_to_f32};
use crate::ocr::gguf;
use crate::ocr::pool::Pool;
use crate::ocr::q4::{self, Q4Block, Q4_BLOCK, Q4_BLOCK_BYTES};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Q8Block {
    pub scale: u16,
    pub qs: [i8; 32],
}

impl Q8Block {
    
    #[inline]
    pub fn scale_f32(&self) -> f32 {
        f16_to_f32(self.scale)
    }
}

pub const Q8_BLOCK: usize = 32;
pub const Q8_BLOCK_BYTES: usize = 34; 

pub const Q4K_BLOCK: usize = 256;
pub const Q4K_BLOCK_BYTES: usize = 144; 

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Q4KBlock {
    pub d: u16,
    pub dmin: u16,
    pub scales: [u8; 12],
    pub qs: [u8; 128],
}

impl Q4KBlock {
    #[inline]
    pub fn d_f32(&self) -> f32 {
        f16_to_f32(self.d)
    }
    #[inline]
    pub fn dmin_f32(&self) -> f32 {
        f16_to_f32(self.dmin)
    }
    
    #[inline]
    pub fn scale_min(&self, j: usize) -> (u8, u8) {
        let q = &self.scales;
        if j < 4 {
            (q[j] & 63, q[j + 4] & 63)
        } else {
            ((q[j + 4] & 0x0F) | ((q[j - 4] >> 6) << 4), (q[j + 4] >> 4) | ((q[j] >> 6) << 4))
        }
    }
}

pub fn q4k_dequant_blocks_into(blocks: &[Q4KBlock], out: &mut [f32]) {
    for (bi, b) in blocks.iter().enumerate() {
        let d = b.d_f32();
        let dmin = b.dmin_f32();
        let o = &mut out[bi * Q4K_BLOCK..(bi + 1) * Q4K_BLOCK];
        for j in 0..4 {
            let (s0, m0) = b.scale_min(2 * j);
            let (s1, m1) = b.scale_min(2 * j + 1);
            let (ds0, dm0) = (d * s0 as f32, dmin * m0 as f32);
            let (ds1, dm1) = (d * s1 as f32, dmin * m1 as f32);
            for l in 0..32 {
                let byte = b.qs[j * 32 + l];
                o[j * 64 + l] = ds0 * (byte & 0x0F) as f32 - dm0;
                o[j * 64 + 32 + l] = ds1 * (byte >> 4) as f32 - dm1;
            }
        }
    }
}

pub fn xsum32(xq: &q4::XQ8) -> Vec<i32> {
    xq.qs.as_chunks::<32>().0.iter().map(|c| c.iter().map(|&v| v as i32).sum()).collect()
}

pub fn dot_q4k_xq8_scalar(blocks: &[Q4KBlock], xq: &q4::XQ8, xsum: &[i32]) -> f32 {
    let mut acc = 0.0f32;
    for (bi, b) in blocks.iter().enumerate() {
        let d = b.d_f32();
        let dmin = b.dmin_f32();
        let base = bi * Q4K_BLOCK;
        for j in 0..4 {
            let (s0, m0) = b.scale_min(2 * j);
            let (s1, m1) = b.scale_min(2 * j + 1);
            let (mut sum0, mut sum1) = (0i32, 0i32);
            for l in 0..32 {
                let byte = b.qs[j * 32 + l];
                sum0 += (byte & 0x0F) as i32 * xq.qs[base + j * 64 + l] as i32;
                sum1 += (byte >> 4) as i32 * xq.qs[base + j * 64 + 32 + l] as i32;
            }
            let g0 = bi * 8 + 2 * j;
            let g1 = g0 + 1;
            
            acc += xq.scales[g0] * (d * s0 as f32 * sum0 as f32 - dmin * m0 as f32 * xsum[g0] as f32);
            acc += xq.scales[g1] * (d * s1 as f32 * sum1 as f32 - dmin * m1 as f32 * xsum[g1] as f32);
        }
    }
    acc
}

pub fn dot_q4k_xq8(blocks: &[Q4KBlock], xq: &q4::XQ8, xsum: &[i32]) -> f32 {
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            // SAFETY: the features dot_q4k_xq8_avx2 is compiled for were just checked.
            return unsafe { dot_q4k_xq8_avx2(blocks, xq, xsum) };
        }
    }
    dot_q4k_xq8_scalar(blocks, xq, xsum)
}

#[cfg(sigha_simd)]
#[inline]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn hsum_i32(v: __m256i) -> i32 {
    let a = _mm_add_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256(v, 1));
    let b = _mm_add_epi32(a, _mm_srli_si128(a, 8));
    let c = _mm_add_epi32(b, _mm_srli_si128(b, 4));
    _mm_cvtsi128_si32(c)
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_q4k_xq8_avx2(blocks: &[Q4KBlock], xq: &q4::XQ8, xsum: &[i32]) -> f32 { unsafe {
    let nib = _mm256_set1_epi8(0x0F);
    let ones16 = _mm256_set1_epi16(1);
    let xp = xq.qs.as_ptr();
    let mut acc = 0.0f32;
    for (bi, b) in blocks.iter().enumerate() {
        let d = b.d_f32();
        let dmin = b.dmin_f32();
        let base = bi * Q4K_BLOCK;
        for j in 0..4 {
            let raw = _mm256_loadu_si256(b.qs.as_ptr().add(j * 32) as *const __m256i);
            let lo = _mm256_and_si256(raw, nib);
            let hi = _mm256_and_si256(_mm256_srli_epi16(raw, 4), nib);
            let xlo = _mm256_loadu_si256(xp.add(base + j * 64) as *const __m256i);
            let xhi = _mm256_loadu_si256(xp.add(base + j * 64 + 32) as *const __m256i);
            let slo = hsum_i32(_mm256_madd_epi16(_mm256_maddubs_epi16(lo, xlo), ones16)) as f32;
            let shi = hsum_i32(_mm256_madd_epi16(_mm256_maddubs_epi16(hi, xhi), ones16)) as f32;
            let (s0, m0) = b.scale_min(2 * j);
            let (s1, m1) = b.scale_min(2 * j + 1);
            let g0 = bi * 8 + 2 * j;
            let g1 = g0 + 1;
            
            acc += xq.scales[g0] * (d * s0 as f32 * slo - dmin * m0 as f32 * xsum[g0] as f32);
            acc += xq.scales[g1] * (d * s1 as f32 * shi - dmin * m1 as f32 * xsum[g1] as f32);
        }
    }
    acc
}}

use crate::ocr::gemm::KC;

#[derive(Clone)]
pub enum QTensor {
    F32 { data: Vec<f32>, cols: usize },
    
    Q4 { blocks: Vec<Q4Block>, cols: usize, rep: Option<std::sync::Arc<q4::Q4Rep4>> },
    Q8 { blocks: Vec<Q8Block>, cols: usize },
    
    Q4K { blocks: Vec<Q4KBlock>, cols: usize },
}

impl QTensor {
    
    pub fn rows(&self) -> usize {
        let cols = self.cols();
        if cols == 0 {
            return 0;
        }
        match self {
            QTensor::F32 { data, .. } => data.len() / cols,
            QTensor::Q4 { blocks, .. } => {
                assert_eq!(cols % Q4_BLOCK, 0, "rows: Q4 row length {cols} is not a multiple of {Q4_BLOCK}");
                blocks.len() / (cols / Q4_BLOCK)
            }
            QTensor::Q8 { blocks, .. } => {
                assert_eq!(cols % Q8_BLOCK, 0, "rows: Q8 row length {cols} is not a multiple of {Q8_BLOCK}");
                blocks.len() / (cols / Q8_BLOCK)
            }
            QTensor::Q4K { blocks, .. } => {
                assert_eq!(cols % Q4K_BLOCK, 0, "rows: Q4_K row length {cols} is not a multiple of {Q4K_BLOCK}");
                blocks.len() / (cols / Q4K_BLOCK)
            }
        }
    }

    pub fn block(&self) -> usize {
        match self {
            QTensor::F32 { .. } => 0,
            QTensor::Q4 { .. } => Q4_BLOCK,
            QTensor::Q8 { .. } => Q8_BLOCK,
            QTensor::Q4K { .. } => Q4K_BLOCK,
        }
    }

    pub fn check_block_alignment(&self, name: &str) -> Result<(), String> {
        let b = self.block();
        if b == 0 {
            return Ok(());
        }
        let cols = self.cols();
        if !cols.is_multiple_of(b) {
            return Err(format!(
                "gguf: tensor {name} has {cols} columns, not a multiple of its block size {b}"
            ));
        }
        Ok(())
    }

    pub fn cols(&self) -> usize {
        match self {
            QTensor::F32 { cols, .. } | QTensor::Q4 { cols, .. } | QTensor::Q8 { cols, .. } | QTensor::Q4K { cols, .. } => *cols,
        }
    }

    pub fn nbytes(&self) -> usize {
        match self {
            QTensor::F32 { data, .. } => data.len() * 4,
            QTensor::Q4 { blocks, .. } => blocks.len() * Q4_BLOCK_BYTES,
            QTensor::Q8 { blocks, .. } => blocks.len() * Q8_BLOCK_BYTES,
            QTensor::Q4K { blocks, .. } => blocks.len() * Q4K_BLOCK_BYTES,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            QTensor::F32 { .. } => "F32",
            QTensor::Q4 { .. } => "Q4",
            QTensor::Q8 { .. } => "Q8",
            QTensor::Q4K { .. } => "Q4K",
        }
    }

    pub fn from_gguf(ty: u32, raw: &[u8], cols: usize, rows: usize) -> QTensor {
        match ty {
            gguf::GGML_TYPE_F32 => {
                assert_eq!(raw.len(), cols * rows * 4, "F32 payload size");
                let data = raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_bits(u32::from_le_bytes(*b)))
                    .collect();
                QTensor::F32 { data, cols }
            }
            gguf::GGML_TYPE_Q4_0 => {
                assert_eq!(cols % Q4_BLOCK, 0, "Q4_0 row length must be a multiple of 32");
                assert_eq!(raw.len(), cols * rows / Q4_BLOCK * 18, "Q4_0 payload size");
                let mut blocks = Vec::with_capacity(raw.len() / 18);
                for b in raw.as_chunks::<18>().0 {
                    let mut qs = [0u8; 16];
                    qs.copy_from_slice(&b[2..18]);
                    
                    blocks.push(Q4Block { scale: u16::from_le_bytes([b[0], b[1]]), qs });
                }
                let rep = if crate::ocr::gemm::avx2_available()
                    && crate::ocr::knobs::on_unless_zero(std::env::var("RUTRIX_REPACK").ok().as_deref())
                {
                    Some(std::sync::Arc::new(q4::repack4(&blocks, cols / Q4_BLOCK)))
                } else {
                    None
                };
                QTensor::Q4 { blocks, cols, rep }
            }
            gguf::GGML_TYPE_Q8_0 => {
                assert_eq!(cols % Q8_BLOCK, 0, "Q8_0 row length must be a multiple of 32");
                assert_eq!(raw.len(), cols * rows / Q8_BLOCK * 34, "Q8_0 payload size");
                let mut blocks = Vec::with_capacity(raw.len() / 34);
                for b in raw.as_chunks::<34>().0 {
                    let mut qs = [0i8; 32];
                    for (q, &v) in qs.iter_mut().zip(&b[2..34]) {
                        *q = v as i8;
                    }
                    blocks.push(Q8Block { scale: u16::from_le_bytes([b[0], b[1]]), qs });
                }
                QTensor::Q8 { blocks, cols }
            }
            gguf::GGML_TYPE_Q4_K => {
                assert_eq!(cols % Q4K_BLOCK, 0, "Q4_K row length must be a multiple of 256");
                assert_eq!(raw.len(), cols * rows / Q4K_BLOCK * Q4K_BLOCK_BYTES, "Q4_K payload size");
                let mut blocks = Vec::with_capacity(raw.len() / Q4K_BLOCK_BYTES);
                for b in raw.as_chunks::<Q4K_BLOCK_BYTES>().0 {
                    let mut scales = [0u8; 12];
                    scales.copy_from_slice(&b[4..16]);
                    let mut qs = [0u8; 128];
                    qs.copy_from_slice(&b[16..144]);
                    
                    blocks.push(Q4KBlock {
                        d: u16::from_le_bytes([b[0], b[1]]),
                        dmin: u16::from_le_bytes([b[2], b[3]]),
                        scales,
                        qs,
                    });
                }
                QTensor::Q4K { blocks, cols }
            }
            gguf::GGML_TYPE_Q6_K => {
                assert_eq!(cols % 256, 0, "Q6_K row length must be a multiple of 256");
                assert_eq!(raw.len(), cols * rows / 256 * 210, "Q6_K payload size");
                let mut blocks = Vec::with_capacity(cols * rows / Q8_BLOCK);
                let mut buf = [0.0f32; 256];
                for sb in raw.as_chunks::<210>().0 {
                    q6k_dequant_block(sb, &mut buf);
                    for g in buf.as_chunks::<Q8_BLOCK>().0 {
                        let mut amax = 0.0f32;
                        for &v in g {
                            amax = amax.max(v.abs());
                        }
                        
                        let scale_h = f16_from_f32(amax / 127.0);
                        let scale = f16_to_f32(scale_h);
                        let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
                        let mut qs = [0i8; Q8_BLOCK];
                        for i in 0..Q8_BLOCK {
                            qs[i] = (g[i] * inv).round().clamp(-127.0, 127.0) as i8;
                        }
                        blocks.push(Q8Block { scale: scale_h, qs });
                    }
                }
                QTensor::Q8 { blocks, cols }
            }
            other => panic!("gguf: unsupported weight type {other} ({})", gguf::type_name(other)),
        }
    }

    pub fn row_f32_into(&self, row: usize, out: &mut [f32]) {
        if let QTensor::Q4K { blocks, cols } = self {
            let bpr = cols / Q4K_BLOCK;
            q4k_dequant_blocks_into(&blocks[row * bpr..(row + 1) * bpr], out);
            return;
        }
        let cols = self.cols();
        assert_eq!(out.len(), cols, "row_f32_into: out length must equal cols");
        match self {
            QTensor::Q4K { .. } => unreachable!("Q4_K is dequantized before this match"),
            QTensor::F32 { data, .. } => out.copy_from_slice(&data[row * cols..(row + 1) * cols]),
            QTensor::Q4 { blocks, .. } => {
                let bpr = cols / Q4_BLOCK;
                let bl = &blocks[row * bpr..(row + 1) * bpr];
                q4::dequant_blocks_into(bl, out);
            }
            QTensor::Q8 { blocks, .. } => {
                let bpr = cols / Q8_BLOCK;
                let bl = &blocks[row * bpr..(row + 1) * bpr];
                q8_dequant_blocks_into(bl, out);
            }
        }
    }

    pub fn row_f32(&self, row: usize) -> Vec<f32> {
        let mut v = vec![0.0f32; self.cols()];
        self.row_f32_into(row, &mut v);
        v
    }

    pub fn row_dot_scalar(&self, row: usize, x: &[f32]) -> f32 {
        
        let cols = self.cols();
        assert_eq!(x.len(), cols, "row_dot_scalar: x length must equal cols");
        if let QTensor::Q4K { .. } = self {
            let r = self.row_f32(row);
            return r.iter().zip(x).map(|(a, b)| a * b).sum();
        }
        match self {
            QTensor::Q4K { .. } => unreachable!("Q4_K is dequantized before this match"),
            QTensor::F32 { data, .. } => {
                let w = &data[row * cols..(row + 1) * cols];
                let mut s = 0.0f32;
                for i in 0..cols {
                    s += w[i] * x[i];
                }
                s
            }
            QTensor::Q4 { blocks, .. } => {
                let bpr = cols / Q4_BLOCK;
                q4::dot_scalar(&blocks[row * bpr..(row + 1) * bpr], x)
            }
            QTensor::Q8 { blocks, .. } => {
                let bpr = cols / Q8_BLOCK;
                let bl = &blocks[row * bpr..(row + 1) * bpr];
                let mut acc = 0.0f32;
                for (bi, blk) in bl.iter().enumerate() {
                    let xb = &x[bi * Q8_BLOCK..(bi + 1) * Q8_BLOCK];
                    let mut s = 0.0f32;
                    for j in 0..32 {
                        s += blk.qs[j] as f32 * xb[j];
                    }
                    acc += s * blk.scale_f32();
                }
                acc
            }
        }
    }

    pub fn row_dot(&self, row: usize, x: &[f32]) -> f32 {
        
        let cols = self.cols();
        assert_eq!(x.len(), cols, "row_dot: x length must equal cols");
        if let QTensor::Q4K { .. } = self {
            let r = self.row_f32(row);
            return r.iter().zip(x).map(|(a, b)| a * b).sum();
        }
        #[cfg(not(sigha_simd))]
        {
            return self.row_dot_scalar(row, x);
        }
        #[cfg(sigha_simd)]
        {
            if !crate::ocr::gemm::avx2_available() {
                return self.row_dot_scalar(row, x);
            }
            match self {
                QTensor::Q4K { .. } => unreachable!("Q4_K is dequantized before this match"),
                QTensor::F32 { data, .. } => {
                    let w = &data[row * cols..(row + 1) * cols];
                    // SAFETY: dot_f32_avx2's features were checked above.
                    unsafe { dot_f32_avx2(w, x) }
                }
                QTensor::Q4 { blocks, .. } => {
                    let bpr = cols / Q4_BLOCK;
                    q4::dot_avx2(&blocks[row * bpr..(row + 1) * bpr], x)
                }
                QTensor::Q8 { blocks, .. } => {
                    let bpr = cols / Q8_BLOCK;
                    // SAFETY: q8_dot_avx2's features were checked above.
                    unsafe { q8_dot_avx2(&blocks[row * bpr..(row + 1) * bpr], x) }
                }
            }
        }
    }

    pub fn matvec_st(&self, x: &[f32], out: &mut [f32]) {
        if let QTensor::Q4K { .. } = self {
            for (r, slot) in out.iter_mut().enumerate().take(self.rows()) {
                *slot = self.row_dot(r, x);
            }
            return;
        }
        assert_eq!(out.len(), self.rows(), "matvec: out length must equal rows");
        for (r, slot) in out.iter_mut().enumerate() {
            *slot = self.row_dot(r, x);
        }
    }

    pub fn dequant_rows_t_into(&self, row0: usize, nrows: usize, out: &mut [f32]) {
        if let QTensor::Q4K { .. } = self {
            let cols = self.cols();
            let mut data = vec![0f32; nrows * cols];
            for r in 0..nrows {
                self.row_f32_into(row0 + r, &mut data[r * cols..(r + 1) * cols]);
            }
            let t = QTensor::F32 { data, cols };
            t.dequant_rows_t_into(0, nrows, out);
            return;
        }
        let cols = self.cols();
        assert!(row0 + nrows <= self.rows(), "dequant_rows_t: row range out of bounds");
        assert_eq!(out.len(), cols * nrows, "dequant_rows_t: out length must equal cols*nrows");
        match self {
            QTensor::Q4K { .. } => unreachable!("Q4_K is dequantized before this match"),
            QTensor::F32 { data, .. } => {
                for j in 0..nrows {
                    let row = &data[(row0 + j) * cols..(row0 + j + 1) * cols];
                    for (p, &v) in row.iter().enumerate() {
                        out[p * nrows + j] = v;
                    }
                }
            }
            QTensor::Q4 { blocks, .. } => {
                let bpr = cols / Q4_BLOCK;
                for j in 0..nrows {
                    let bl = &blocks[(row0 + j) * bpr..(row0 + j + 1) * bpr];
                    for (bi, blk) in bl.iter().enumerate() {
                        let s = blk.scale_f32();
                        let base = bi * Q4_BLOCK;
                        for q in 0..16 {
                            out[(base + q) * nrows + j] = ((blk.qs[q] & 0x0F) as i32 - 8) as f32 * s;
                            out[(base + q + 16) * nrows + j] = ((blk.qs[q] >> 4) as i32 - 8) as f32 * s;
                        }
                    }
                }
            }
            QTensor::Q8 { blocks, .. } => {
                let bpr = cols / Q8_BLOCK;
                for j in 0..nrows {
                    let bl = &blocks[(row0 + j) * bpr..(row0 + j + 1) * bpr];
                    for (bi, blk) in bl.iter().enumerate() {
                        let s = blk.scale_f32();
                        let base = bi * Q8_BLOCK;
                        for q in 0..32 {
                            out[(base + q) * nrows + j] = blk.qs[q] as f32 * s;
                        }
                    }
                }
            }
        }
    }

    pub fn matmul_into(&self, a: &[f32], m: usize, c: &mut [f32], threads: usize) {
        self.matmul_into_opt(a, m, c, threads, None)
    }

    pub fn matmul_into_pool(&self, a: &[f32], m: usize, c: &mut [f32], pool: &Pool) {
        self.matmul_into_opt(a, m, c, pool.threads(), Some(pool))
    }

    fn matmul_into_opt(&self, a: &[f32], m: usize, c: &mut [f32], threads: usize, pool: Option<&Pool>) {
        let k = self.cols();
        let n = self.rows();
        
        debug_assert!(
            self.check_block_alignment("matmul").is_ok(),
            "matmul: width {k} is not a whole number of blocks ({})",
            self.block()
        );
        assert_eq!(a.len(), m * k, "matmul: a must be m x cols");
        assert_eq!(c.len(), m * n, "matmul: c must be m x rows");
        if m == 0 || n == 0 {
            return;
        }
        // Exactly one of the two calls in each arm below runs: the vector one
        // only exists in a build that compiled it, and `has_avx2` is false on a
        // machine that cannot run it. A build without the kernels has the
        // scalar call alone, which is why the pool is not read there.
        let has_avx2 = crate::ocr::gemm::avx2_available();
        #[cfg(not(sigha_simd))]
        let _ = pool;
        match self {
            QTensor::F32 { data, .. } => {
                let pack = move |pc: usize, kc: usize, jc: usize, nc: usize, buf: &mut [f32]| {
                    pack_b_f32(data, k, pc, kc, jc, nc, n, buf);
                };
                #[cfg(sigha_simd)]
                if has_avx2 {
                    match pool {
                        Some(p) => crate::ocr::gemm::sgemm_packed_bq_avx2_pool(a, c, m, k, n, p, &pack),
                        None => crate::ocr::gemm::sgemm_packed_bq_avx2(a, c, m, k, n, threads, &pack),
                    }
                }
                if !has_avx2 {
                    crate::ocr::gemm::sgemm_packed_bq_scalar(a, c, m, k, n, threads, &pack);
                }
            }
            QTensor::Q4 { blocks, .. } => {
                let bpr = k / Q4_BLOCK;
                let pack = move |pc: usize, kc: usize, jc: usize, nc: usize, buf: &mut [f32]| {
                    pack_b_q4(blocks, bpr, pc, kc, jc, nc, n, buf);
                };
                #[cfg(sigha_simd)]
                if has_avx2 {
                    match pool {
                        Some(p) => crate::ocr::gemm::sgemm_packed_bq_avx2_pool(a, c, m, k, n, p, &pack),
                        None => crate::ocr::gemm::sgemm_packed_bq_avx2(a, c, m, k, n, threads, &pack),
                    }
                }
                if !has_avx2 {
                    crate::ocr::gemm::sgemm_packed_bq_scalar(a, c, m, k, n, threads, &pack);
                }
            }
            QTensor::Q4K { blocks, .. } => {
                let bpr = k / Q4K_BLOCK;
                let pack = move |pc: usize, kc: usize, jc: usize, nc: usize, buf: &mut [f32]| {
                    pack_b_q4k(blocks, bpr, pc, kc, jc, nc, n, buf);
                };
                #[cfg(sigha_simd)]
                if has_avx2 {
                    match pool {
                        Some(p) => crate::ocr::gemm::sgemm_packed_bq_avx2_pool(a, c, m, k, n, p, &pack),
                        None => crate::ocr::gemm::sgemm_packed_bq_avx2(a, c, m, k, n, threads, &pack),
                    }
                }
                if !has_avx2 {
                    crate::ocr::gemm::sgemm_packed_bq_scalar(a, c, m, k, n, threads, &pack);
                }
            }
            QTensor::Q8 { blocks, .. } => {
                let bpr = k / Q8_BLOCK;
                let pack = move |pc: usize, kc: usize, jc: usize, nc: usize, buf: &mut [f32]| {
                    pack_b_q8(blocks, PackGeom { bpr, pc, kc, jc, nc, nrows: n }, buf);
                };
                #[cfg(sigha_simd)]
                if has_avx2 {
                    match pool {
                        Some(p) => crate::ocr::gemm::sgemm_packed_bq_avx2_pool(a, c, m, k, n, p, &pack),
                        None => crate::ocr::gemm::sgemm_packed_bq_avx2(a, c, m, k, n, threads, &pack),
                    }
                }
                if !has_avx2 {
                    crate::ocr::gemm::sgemm_packed_bq_scalar(a, c, m, k, n, threads, &pack);
                }
            }
        }
    }

    pub fn matmul_prefill_int(&self, a: &[f32], m: usize, c: &mut [f32], pool: &Pool) -> bool {
        let (rep, k, n) = match self {
            QTensor::Q4 { rep: Some(rep), cols, .. } => (rep, *cols, self.rows()),
            _ => return false,
        };
        if n % 4 != 0 || m == 0 || !crate::ocr::gemm::avx2_available() {
            return false;
        }
        #[cfg(not(sigha_simd))]
        {
            // A build without the vector kernels has no integer prefill: the
            // caller keeps the packed scalar product it already did.
            let _ = (a, c, pool, rep, k);
            return false;
        }
        #[cfg(sigha_simd)]
        {
            assert_eq!(a.len(), m * k, "matmul_prefill_int: a must be m x cols");
            assert_eq!(c.len(), m * n, "matmul_prefill_int: c must be m x rows");
            let nb = k / Q4_BLOCK;
        
            let mut act = q4::ActQ8 { m, k, qs: vec![0i8; m * k], scales: vec![0.0; m * nb], corr: vec![[0; 4]; m * nb] };
            {
                let (qp, sp, cp) = (act.qs.as_mut_ptr() as usize, act.scales.as_mut_ptr() as usize, act.corr.as_mut_ptr() as usize);
                let t = pool.threads().min(m).max(1);
                let per = m.div_ceil(t);
                pool.run(&move |i: usize| {
                    let (r0, r1) = ((i * per).min(m), ((i + 1) * per).min(m));
                    let mut x = q4::XQ8::new();
                    for r in r0..r1 {
                        q4::quantize_x_into(&a[r * k..(r + 1) * k], &mut x);
                    
                        unsafe {
                            std::ptr::copy_nonoverlapping(x.qs.as_ptr(), (qp as *mut i8).add(r * k), k);
                            std::ptr::copy_nonoverlapping(x.scales.as_ptr(), (sp as *mut f32).add(r * nb), nb);
                            for b in 0..nb {
                                let sum: i32 = x.qs[b * Q4_BLOCK..(b + 1) * Q4_BLOCK].iter().map(|&v| v as i32).sum();
                                *(cp as *mut [i32; 4]).add(r * nb + b) = [8 * sum, 0, 0, 0];
                            }
                        }
                    }
                });
            }
            let groups = rep.groups;
            let t = pool.threads().min(groups).max(1);
            let per = groups.div_ceil(t);
            let c_addr = c.as_mut_ptr() as usize;
            let act_ref = &act;
            pool.run(&move |i: usize| {
                let (g0, g1) = ((i * per).min(groups), ((i + 1) * per).min(groups));
                if g0 < g1 {
                    for r in 0..m {
                    
                        unsafe { std::ptr::write_bytes((c_addr as *mut f32).add(r * n + g0 * 4), 0, (g1 - g0) * 4) };
                    }
                    q4::gemm_rep4_int_groups(rep, act_ref, c_addr, n, g0, g1);
                }
            });
            true
        }
    }

    pub fn matmul_int(&self, a: &[f32], m: usize, c: &mut [f32], pool: &Pool) {
        let k = self.cols();
        let n = self.rows();
        assert_eq!(a.len(), m * k, "matmul_int: a must be m x cols");
        assert_eq!(c.len(), m * n, "matmul_int: c must be m x rows");
        if m == 0 || n == 0 {
            return;
        }
        if matches!(self, QTensor::F32 { .. }) {
            
            for j in 0..m {
                let x = &a[j * k..(j + 1) * k];
                for r in 0..n {
                    c[j * n + r] = self.row_dot(r, x);
                }
            }
            return;
        }
        let xq: Vec<q4::XQ8> = (0..m).map(|r| q4::quantize_x(&a[r * k..(r + 1) * k])).collect();
        let t = pool.threads().min(n);
        let rows_per = n.div_ceil(t);
        let c_addr = c.as_mut_ptr() as usize;
        let xq_ref = &xq;
        pool.run(&move |i: usize| {
            let r0 = i * rows_per;
            let r1 = ((i + 1) * rows_per).min(n);
            for r in r0..r1 {
                for (j, x) in xq_ref.iter().enumerate() {
                    let v = self.row_dot_xq8(r, x);
                    
                    unsafe { *(c_addr as *mut f32).add(j * n + r) = v };
                }
            }
        });
    }

    pub fn matvec(&self, pool: &Pool, x: &[f32], out: &mut [f32]) {
        let rows = self.rows();
        assert_eq!(out.len(), rows, "matvec: out length must equal rows");
        assert_eq!(x.len(), self.cols(), "matvec: x length must equal cols");
        match self {
            QTensor::F32 { .. } => self.matvec_rows(pool, out, &|t, r| t.row_dot(r, x)),
            QTensor::Q4 { .. } | QTensor::Q8 { .. } | QTensor::Q4K { .. } => {
                let xq = q4::quantize_x(x);
                self.matvec_xq(pool, &xq, out);
            }
        }
    }

    pub fn matvec_xq(&self, pool: &Pool, xq: &q4::XQ8, out: &mut [f32]) {
        let rows = self.rows();
        assert_eq!(out.len(), rows, "matvec_xq: out length must equal rows");
        assert_eq!(xq.qs.len(), self.cols(), "matvec_xq: xq length must equal cols");
        match self {
            QTensor::F32 { .. } => {
                
                let x = xq.dequantize();
                self.matvec_rows(pool, out, &|t, r| t.row_dot(r, &x));
            }
            #[cfg(sigha_simd)]
            QTensor::Q4 { rep: Some(rep), .. } => {
                
                let groups = rep.groups;
                let t = pool.threads().min(groups.max(1));
                let per = groups.div_ceil(t.max(1));
                let out_addr = out.as_mut_ptr() as usize;
                pool.run(&move |i: usize| {
                    let g0 = (i * per).min(groups);
                    let g1 = ((i + 1) * per).min(groups);
                    if g0 < g1 {
                        
                        let o = unsafe { std::slice::from_raw_parts_mut((out_addr as *mut f32).add(g0 * 4), (g1 - g0) * 4) };
                        q4::dot_rep4(rep, g0, g1, xq, o);
                    }
                    if i == 0 {
                        for r in groups * 4..rows {
                            let v = self.row_dot_xq8(r, xq);
                            unsafe { *(out_addr as *mut f32).add(r) = v };
                        }
                    }
                });
            }
            QTensor::Q4K { blocks, cols } => {
                let bpr = cols / Q4K_BLOCK;
                let xs = xsum32(xq);
                self.matvec_rows(pool, out, &|_t, r| dot_q4k_xq8(&blocks[r * bpr..(r + 1) * bpr], xq, &xs));
            }
            #[cfg(sigha_simd)]
            QTensor::Q8 { blocks, cols } if std::env::var("RUTRIX_Q8_SCALAR").is_err() => {
                let bpr = cols / Q8_BLOCK;
                let groups = rows / 4;
                if groups == 0 {
                    self.matvec_rows(pool, out, &|t, r| t.row_dot_xq8(r, xq));
                } else {
                    let t = pool.threads().min(groups.max(1));
                    let per = groups.div_ceil(t.max(1));
                    let out_addr = out.as_mut_ptr() as usize;
                    let bp = blocks.as_ptr() as usize;
                    pool.run(&move |i: usize| {
                        let g0 = (i * per).min(groups);
                        let g1 = ((i + 1) * per).min(groups);
                        if g0 < g1 {
                            
                            let b = unsafe { std::slice::from_raw_parts(bp as *const Q8Block, groups * 4 * bpr) };
                            let o = unsafe { std::slice::from_raw_parts_mut((out_addr as *mut f32).add(g0 * 4), (g1 - g0) * 4) };
                            q8_dot4_rows(b, bpr, g0, g1, xq, o);
                        }
                        if i == 0 {
                            for r in groups * 4..rows {
                                let v = self.row_dot_xq8(r, xq);
                                unsafe { *(out_addr as *mut f32).add(r) = v };
                            }
                        }
                    });
                }
            }
            QTensor::Q4 { .. } | QTensor::Q8 { .. } => {
                self.matvec_rows(pool, out, &|t, r| t.row_dot_xq8(r, xq));
            }
        }
    }

    pub fn matvec_decode(&self, pool: &Pool, xq: &q4::XQ8, x: &[f32], out: &mut [f32]) {
        assert_eq!(out.len(), self.rows(), "matvec_decode: out length must equal rows");
        assert_eq!(x.len(), self.cols(), "matvec_decode: x length must equal cols");
        match self {
            QTensor::F32 { .. } => self.matvec_rows(pool, out, &|t, r| t.row_dot(r, x)),
            _ => self.matvec_xq(pool, xq, out),
        }
    }

    pub fn matvec_ref(&self, pool: &Pool, x: &[f32], out: &mut [f32]) {
        assert_eq!(out.len(), self.rows(), "matvec_ref: out length must equal rows");
        assert_eq!(x.len(), self.cols(), "matvec_ref: x length must equal cols");
        self.matvec_rows(pool, out, &|t, r| t.row_dot(r, x));
    }

    pub fn row_dot_xq8(&self, row: usize, xq: &q4::XQ8) -> f32 {
        match self {
            QTensor::Q4 { blocks, cols, .. } => {
                let bpr = cols / Q4_BLOCK;
                q4::dot_q4xq8(&blocks[row * bpr..(row + 1) * bpr], xq)
            }
            QTensor::Q8 { blocks, cols } => {
                let bpr = cols / Q8_BLOCK;
                q8_dot_xq8(&blocks[row * bpr..(row + 1) * bpr], xq)
            }
            QTensor::Q4K { blocks, cols } => {
                let bpr = cols / Q4K_BLOCK;
                let xs = xsum32(xq);
                dot_q4k_xq8(&blocks[row * bpr..(row + 1) * bpr], xq, &xs)
            }
            QTensor::F32 { .. } => panic!("row_dot_xq8: F32 weights use row_dot"),
        }
    }

    fn matvec_rows(&self, pool: &Pool, out: &mut [f32], f: &(dyn Fn(&QTensor, usize) -> f32 + Sync)) {
        let rows = self.rows();
        let t = pool.threads().min(rows.max(1));
        let rows_per = rows.div_ceil(t);
        let out_addr = out.as_mut_ptr() as usize;
        pool.run(&move |i: usize| {
            let r0 = i * rows_per;
            let r1 = ((i + 1) * rows_per).min(rows);
            for r in r0..r1 {
                let v = f(self, r);
                
                unsafe { *(out_addr as *mut f32).add(r) = v };
            }
        });
    }
}

type BTile = [f32; 16 * KC];

fn pack_tile_transpose(tile: &BTile, rows_here: usize, kc: usize, o: &mut usize, buf: &mut [f32]) {
    for p in 0..kc {
        for j in 0..crate::ocr::gemm::NR {
            buf[*o] = if j < rows_here { tile[j * KC + p] } else { 0.0 };
            *o += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pack_b_q4(blocks: &[Q4Block], bpr: usize, pc: usize, kc: usize, jc: usize, nc: usize, nrows: usize, buf: &mut [f32]) {
    debug_assert_eq!(pc % Q4_BLOCK + kc % Q4_BLOCK, 0, "Q4 pack bounds must be block aligned");
    let mut tile: BTile = [0.0; 16 * KC];
    let mut o = 0;
    let mut jr = 0;
    while jr < nc {
        let rows_here = crate::ocr::gemm::NR.min(nc - jr).min(nrows - jc - jr);
        for j in 0..rows_here {
            let row = jc + jr + j;
            let bl = &blocks[row * bpr + pc / Q4_BLOCK..row * bpr + (pc + kc) / Q4_BLOCK];
            q4::dequant_blocks_into(bl, &mut tile[j * KC..j * KC + kc]);
        }
        pack_tile_transpose(&tile, rows_here, kc, &mut o, buf);
        jr += crate::ocr::gemm::NR;
    }
    debug_assert!(o <= buf.len());
}

#[allow(clippy::too_many_arguments)]

#[allow(clippy::too_many_arguments)]
fn pack_b_q4k(blocks: &[Q4KBlock], bpr: usize, pc: usize, kc: usize, jc: usize, nc: usize, nrows: usize, buf: &mut [f32]) {
    let mut tile: BTile = [0.0; 16 * KC];
    let mut o = 0;
    let mut jr = 0;
    while jr < nc {
        let rows_here = crate::ocr::gemm::NR.min(nc - jr).min(nrows - jc - jr);
        for j in 0..rows_here {
            let row = jc + jr + j;
            let bl = &blocks[row * bpr + pc / Q4K_BLOCK..row * bpr + (pc + kc) / Q4K_BLOCK];
            q4k_dequant_blocks_into(bl, &mut tile[j * KC..j * KC + kc]);
        }
        pack_tile_transpose(&tile, rows_here, kc, &mut o, buf);
        jr += crate::ocr::gemm::NR;
    }
    debug_assert!(o <= buf.len());
}

/// The tiling coordinates one pack_b_q8 call works in: how long a block row is,
/// where the blocks start, and which tile of the output it fills. They travel
/// together and mean nothing apart, which is why they are one argument.
struct PackGeom {
    bpr: usize,
    pc: usize,
    kc: usize,
    jc: usize,
    nc: usize,
    nrows: usize,
}

fn pack_b_q8(blocks: &[Q8Block], g: PackGeom, buf: &mut [f32]) {
    let PackGeom { bpr, pc, kc, jc, nc, nrows } = g;
    let mut tile: BTile = [0.0; 16 * KC];
    let mut o = 0;
    let mut jr = 0;
    while jr < nc {
        let rows_here = crate::ocr::gemm::NR.min(nc - jr).min(nrows - jc - jr);
        for j in 0..rows_here {
            let row = jc + jr + j;
            let bl = &blocks[row * bpr + pc / Q8_BLOCK..row * bpr + (pc + kc) / Q8_BLOCK];
            q8_dequant_blocks_into(bl, &mut tile[j * KC..j * KC + kc]);
        }
        pack_tile_transpose(&tile, rows_here, kc, &mut o, buf);
        jr += crate::ocr::gemm::NR;
    }
    debug_assert!(o <= buf.len());
}

#[allow(clippy::too_many_arguments)]
fn pack_b_f32(data: &[f32], k: usize, pc: usize, kc: usize, jc: usize, nc: usize, nrows: usize, buf: &mut [f32]) {
    let mut tile: BTile = [0.0; 16 * KC];
    let mut o = 0;
    let mut jr = 0;
    while jr < nc {
        let rows_here = crate::ocr::gemm::NR.min(nc - jr).min(nrows - jc - jr);
        for j in 0..rows_here {
            let row = jc + jr + j;
            tile[j * KC..j * KC + kc].copy_from_slice(&data[row * k + pc..row * k + pc + kc]);
        }
        pack_tile_transpose(&tile, rows_here, kc, &mut o, buf);
        jr += crate::ocr::gemm::NR;
    }
    debug_assert!(o <= buf.len());
}

pub fn q8_dequant_blocks_into(blocks: &[Q8Block], out: &mut [f32]) {
    assert_eq!(out.len(), blocks.len() * Q8_BLOCK, "q8_dequant_blocks_into: out length");
    #[cfg(sigha_simd)]
    if crate::ocr::gemm::avx2_available() {
        // SAFETY: the features q8_dequant_blocks_avx2 is compiled for were just checked.
        unsafe { q8_dequant_blocks_avx2(blocks, out) };
        return;
    }
    {
        for (bi, blk) in blocks.iter().enumerate() {
            let s = blk.scale_f32();
            let o = &mut out[bi * Q8_BLOCK..(bi + 1) * Q8_BLOCK];
            for q in 0..32 {
                o[q] = blk.qs[q] as f32 * s;
            }
        }
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn q8_dequant_blocks_avx2(blocks: &[Q8Block], out: &mut [f32]) { unsafe {
    for (bi, blk) in blocks.iter().enumerate() {
        let q = _mm256_loadu_si256(blk.qs.as_ptr() as *const __m256i); 
        let s = _mm256_cvtph_ps(_mm_set1_epi16(blk.scale as i16));
        let o = out.as_mut_ptr().add(bi * Q8_BLOCK);
        let lo = _mm256_castsi256_si128(q);
        let hi = _mm256_extracti128_si256(q, 1);
        _mm256_storeu_ps(o, _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(lo)), s));
        _mm256_storeu_ps(o.add(8), _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(lo, 8))), s));
        _mm256_storeu_ps(o.add(16), _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(hi)), s));
        _mm256_storeu_ps(o.add(24), _mm256_mul_ps(_mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(_mm_srli_si128(hi, 8))), s));
    }
}}

pub fn q8_dot_xq8(blocks: &[Q8Block], xq: &q4::XQ8) -> f32 {
    assert_eq!(xq.scales.len(), blocks.len(), "q8_dot_xq8: block count mismatch");
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            // SAFETY: the features q8_dot_xq8_avx2 is compiled for were just checked.
            return unsafe { q8_dot_xq8_avx2(blocks, xq) };
        }
    }
    {
        let mut acc = 0.0f32;
        for (bi, blk) in blocks.iter().enumerate() {
            let xb = &xq.qs[bi * Q8_BLOCK..(bi + 1) * Q8_BLOCK];
            let mut s = 0i32;
            for j in 0..32 {
                s += blk.qs[j] as i32 * xb[j] as i32;
            }
            acc += blk.scale_f32() * xq.scales[bi] * s as f32;
        }
        acc
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn q8_dot_xq8_avx2(blocks: &[Q8Block], xq: &q4::XQ8) -> f32 { unsafe {
    let mut acc = 0.0f32;
    for (bi, blk) in blocks.iter().enumerate() {
        let w = _mm256_loadu_si256(blk.qs.as_ptr() as *const __m256i); 
        let x = _mm256_loadu_si256(xq.qs.as_ptr().add(bi * Q8_BLOCK) as *const __m256i);
        let s = _mm256_add_epi32(
            _mm256_madd_epi16(
                _mm256_cvtepi8_epi16(_mm256_castsi256_si128(w)),
                _mm256_cvtepi8_epi16(_mm256_castsi256_si128(x)),
            ),
            _mm256_madd_epi16(
                _mm256_cvtepi8_epi16(_mm256_extracti128_si256(w, 1)),
                _mm256_cvtepi8_epi16(_mm256_extracti128_si256(x, 1)),
            ),
        );
        let v = _mm_add_epi32(_mm256_castsi256_si128(s), _mm256_extracti128_si256(s, 1));
        let v = _mm_add_epi32(v, _mm_srli_si128(v, 8));
        let v = _mm_add_epi32(v, _mm_srli_si128(v, 4));
        acc += crate::ocr::f16::hw(blk.scale) * xq.scales[bi] * _mm_cvtsi128_si32(v) as f32;
    }
    acc
}}

pub fn q8_dot4_rows(blocks: &[Q8Block], bpr: usize, g0: usize, g1: usize, xq: &q4::XQ8, out: &mut [f32]) {
    #[cfg(sigha_simd)]
    if crate::ocr::gemm::avx2_available() {
        // SAFETY: the features q8_dot4_avx2 is compiled for were just checked.
        unsafe { q8_dot4_avx2(blocks, bpr, g0, g1, xq, out) };
        return;
    }
    {
        for g in g0..g1 {
            for r in 0..4 {
                let b = &blocks[(g * 4 + r) * bpr..(g * 4 + r + 1) * bpr];
                out[g * 4 + r] = q8_dot_xq8(b, xq);
            }
        }
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn q8_dot4_avx2(blocks: &[Q8Block], bpr: usize, g0: usize, g1: usize, xq: &q4::XQ8, out: &mut [f32]) { unsafe {
    let ones16 = _mm256_set1_epi16(1);
    let bp = blocks.as_ptr();
    let xp = xq.qs.as_ptr();
    let sp = xq.scales.as_ptr();
    for g in g0..g1 {
        let mut a0 = _mm256_setzero_ps();
        let mut a1 = _mm256_setzero_ps();
        let mut a2 = _mm256_setzero_ps();
        let mut a3 = _mm256_setzero_ps();
        let r0 = bp.add(g * 4 * bpr);
        let r1 = bp.add((g * 4 + 1) * bpr);
        let r2 = bp.add((g * 4 + 2) * bpr);
        let r3 = bp.add((g * 4 + 3) * bpr);
        for bi in 0..bpr {
            let x = _mm256_loadu_si256(xp.add(bi * Q8_BLOCK) as *const __m256i);
            let dx = *sp.add(bi);
            macro_rules! row {
                ($rp:expr, $acc:ident) => {{
                    let b = &*$rp.add(bi);
                    let w = _mm256_loadu_si256(b.qs.as_ptr() as *const __m256i);
                    let prod = _mm256_maddubs_epi16(_mm256_sign_epi8(w, w), _mm256_sign_epi8(x, w));
                    let s32 = _mm256_madd_epi16(prod, ones16);
                    let sc = _mm256_set1_ps(f16_to_f32(b.scale) * dx);
                    $acc = _mm256_fmadd_ps(_mm256_cvtepi32_ps(s32), sc, $acc);
                }};
            }
            row!(r0, a0);
            row!(r1, a1);
            row!(r2, a2);
            row!(r3, a3);
        }
        let base = (g - g0) * 4;
        out[base] = hsum_ps(a0);
        out[base + 1] = hsum_ps(a1);
        out[base + 2] = hsum_ps(a2);
        out[base + 3] = hsum_ps(a3);
    }
}}

#[cfg(sigha_simd)]
#[inline]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn hsum_ps(v: __m256) -> f32 { unsafe {
    let mut t = [0.0f32; 8];
    _mm256_storeu_ps(t.as_mut_ptr(), v);
    t.iter().sum()
}}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn dot_f32_avx2(a: &[f32], b: &[f32]) -> f32 { unsafe {
    
    assert_eq!(a.len(), b.len(), "dot_f32_avx2: lengths differ, {} against {}", a.len(), b.len());
    let n = a.len();
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut i = 0;
    while i + 16 <= n {
        acc0 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i)), _mm256_loadu_ps(b.as_ptr().add(i)), acc0);
        acc1 = _mm256_fmadd_ps(
            _mm256_loadu_ps(a.as_ptr().add(i + 8)),
            _mm256_loadu_ps(b.as_ptr().add(i + 8)),
            acc1,
        );
        i += 16;
    }
    let mut s = hsum_ps(_mm256_add_ps(acc0, acc1));
    while i < n {
        s += a[i] * b[i];
        i += 1;
    }
    s
}}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn q8_dot_avx2(blocks: &[Q8Block], x: &[f32]) -> f32 { unsafe {
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut acc2 = _mm256_setzero_ps();
    let mut acc3 = _mm256_setzero_ps();
    for (i, blk) in blocks.iter().enumerate() {
        let q = _mm256_loadu_si256(blk.qs.as_ptr() as *const __m256i); 
        let lo = _mm256_castsi256_si128(q); 
        let hi = _mm256_extracti128_si256(q, 1); 
        let q0 = _mm256_cvtepi8_epi32(lo); 
        let q1 = _mm256_cvtepi8_epi32(_mm_srli_si128(lo, 8)); 
        let q2 = _mm256_cvtepi8_epi32(hi); 
        let q3 = _mm256_cvtepi8_epi32(_mm_srli_si128(hi, 8)); 
        let d = _mm256_cvtph_ps(_mm_set1_epi16(blk.scale as i16));
        let xp = x.as_ptr().add(i * Q8_BLOCK);
        acc0 = _mm256_fmadd_ps(_mm256_mul_ps(_mm256_cvtepi32_ps(q0), d), _mm256_loadu_ps(xp), acc0);
        acc1 = _mm256_fmadd_ps(_mm256_mul_ps(_mm256_cvtepi32_ps(q1), d), _mm256_loadu_ps(xp.add(8)), acc1);
        acc2 = _mm256_fmadd_ps(_mm256_mul_ps(_mm256_cvtepi32_ps(q2), d), _mm256_loadu_ps(xp.add(16)), acc2);
        acc3 = _mm256_fmadd_ps(_mm256_mul_ps(_mm256_cvtepi32_ps(q3), d), _mm256_loadu_ps(xp.add(24)), acc3);
    }
    hsum_ps(_mm256_add_ps(_mm256_add_ps(acc0, acc1), _mm256_add_ps(acc2, acc3)))
}}

pub fn q6k_dequant_block(b: &[u8], out: &mut [f32; 256]) {
    assert_eq!(b.len(), 210, "q6k_dequant_block: a Q6_K super-block is 210 bytes");
    let d = f16_from_le(&b[208..210]);
    for half in 0..2 {
        let sb = 192 + half * 8;
        for l in 0..32 {
            let is = l / 16;
            let qh = b[128 + half * 32 + l];
            let ql0 = b[half * 64 + l];
            let ql1 = b[half * 64 + l + 32];
            let q1 = ((ql0 & 0x0F) | ((qh & 0x03) << 4)) as i32 - 32;
            let q2 = ((ql1 & 0x0F) | (((qh >> 2) & 0x03) << 4)) as i32 - 32;
            let q3 = ((ql0 >> 4) | (((qh >> 4) & 0x03) << 4)) as i32 - 32;
            let q4 = ((ql1 >> 4) | (((qh >> 6) & 0x03) << 4)) as i32 - 32;
            let s = |i: usize| b[sb + i] as i8 as f32;
            let o = half * 128 + l;
            out[o] = d * s(is) * q1 as f32;
            out[o + 32] = d * s(is + 2) * q2 as f32;
            out[o + 64] = d * s(is + 4) * q3 as f32;
            out[o + 96] = d * s(is + 6) * q4 as f32;
        }
    }
}
