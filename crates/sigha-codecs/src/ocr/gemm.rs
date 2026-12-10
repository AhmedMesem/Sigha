#[cfg(sigha_simd)]
use std::arch::x86_64::*;

pub const MR: usize = 6;

pub const NR: usize = 16;

pub const MC: usize = 120;

pub const KC: usize = 256;

pub const NC: usize = 512;

/// Whether this build has the vector kernels and this CPU can run them.
///
/// On a target that is not x86_64 they were never compiled, so the answer is
/// false and every dispatcher in this module takes the scalar branch.
pub fn avx2_available() -> bool {
    #[cfg(sigha_simd)]
    {
        is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c")
    }
    #[cfg(not(sigha_simd))]
    {
        false
    }
}

fn par_rows<F>(c: &mut [f32], m: usize, n: usize, threads: usize, f: F)
where
    F: Fn(usize, usize, usize, &mut [f32]) + Sync,
{
    assert_eq!(c.len(), m * n, "C must be m*n elements");
    
    if m == 0 || n == 0 {
        return;
    }
    let threads = threads.max(1).min(m);
    let rows_per = m.div_ceil(threads);
    if threads == 1 {
        f(0, 0, m, c);
        return;
    }
    std::thread::scope(|s| {
        for (t, chunk) in c.chunks_mut(rows_per * n).enumerate() {
            let r0 = t * rows_per;
            let r1 = (r0 + rows_per).min(m);
            let f = &f;
            s.spawn(move || f(t, r0, r1, chunk));
        }
    });
}

pub fn prefill_legacy() -> bool {
    PREFILL_LEGACY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_prefill_legacy(on: bool) {
    PREFILL_LEGACY.store(on, std::sync::atomic::Ordering::Relaxed);
}

static PREFILL_LEGACY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn init_prefill_legacy_from_env() {
    if std::env::var("RUTRIX_PREFILL_LEGACY").map(|v| v == "1").unwrap_or(false) {
        set_prefill_legacy(true);
    }
}

thread_local! {
    static TL_PA: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    static TL_PB: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn panel_scratch(n: usize) -> Vec<f32> {
    vec![0.0f32; n]
}

pub fn sgemm_naive(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize) {
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    par_rows(c, m, n, threads, |_t, r0, r1, cc| {
        for i in r0..r1 {
            for j in 0..n {
                let mut s = 0.0f32;
                for p in 0..k {
                    s += a[i * k + p] * b[p * n + j];
                }
                cc[(i - r0) * n + j] = s;
            }
        }
    });
}

pub fn reference_f64(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    let mut c = vec![0.0f32; m * n];
    for i in 0..m {
        for j in 0..n {
            let mut s = 0.0f64;
            for p in 0..k {
                s += a[i * k + p] as f64 * b[p * n + j] as f64;
            }
            c[i * n + j] = s as f32;
        }
    }
    c
}

pub fn max_rel_err(c: &[f32], r: &[f32]) -> f64 {
    assert_eq!(c.len(), r.len());
    let mut md = 0.0f64;
    let mut mr = 0.0f64;
    for (x, y) in c.iter().zip(r) {
        md = md.max((*x as f64 - *y as f64).abs());
        mr = mr.max((*y as f64).abs());
    }
    md / mr.max(1e-30)
}

fn pack_a(a: &[f32], lda: usize, ic: usize, mc: usize, pc: usize, kc: usize, buf: &mut [f32]) {
    let mut o = 0;
    let mut ir = 0;
    while ir < mc {
        for p in 0..kc {
            for i in 0..MR {
                buf[o] = if ir + i < mc {
                    a[(ic + ir + i) * lda + pc + p]
                } else {
                    0.0
                };
                o += 1;
            }
        }
        ir += MR;
    }
}

fn pack_b(b: &[f32], ldb: usize, pc: usize, kc: usize, jc: usize, nc: usize, buf: &mut [f32]) {
    let mut o = 0;
    let mut jr = 0;
    while jr < nc {
        for p in 0..kc {
            let row = &b[(pc + p) * ldb..(pc + p) * ldb + ldb];
            for j in 0..NR {
                buf[o] = if jr + j < nc { row[jc + jr + j] } else { 0.0 };
                o += 1;
            }
        }
        jr += NR;
    }
}

type Micro = unsafe fn(usize, *const f32, *const f32, *mut f32, usize, usize, usize);

unsafe fn micro_scalar(kc: usize, a: *const f32, b: *const f32, c: *mut f32, ldc: usize, mr: usize, nr: usize) { unsafe {
    
    let mut acc = [0.0f32; MR * NR];
    let mut bv = [0.0f32; NR];
    for p in 0..kc {
        std::ptr::copy_nonoverlapping(b.add(p * NR), bv.as_mut_ptr(), NR);
        for i in 0..MR {
            let av = *a.add(p * MR + i);
            let row = &mut acc[i * NR..(i + 1) * NR];
            for j in 0..NR {
                row[j] += av * bv[j];
            }
        }
    }
    for i in 0..mr {
        for j in 0..nr {
            *c.add(i * ldc + j) += acc[i * NR + j];
        }
    }
}}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma")]
unsafe fn micro_avx2(kc: usize, a: *const f32, b: *const f32, c: *mut f32, ldc: usize, mr: usize, nr: usize) { unsafe {
    let mut acc = [[_mm256_setzero_ps(); 2]; MR];
    for p in 0..kc {
        let b0 = _mm256_loadu_ps(b.add(p * NR));
        let b1 = _mm256_loadu_ps(b.add(p * NR + 8));
        for (i, slot) in acc.iter_mut().enumerate() {
            let av = _mm256_set1_ps(*a.add(p * MR + i));
            slot[0] = _mm256_fmadd_ps(av, b0, slot[0]);
            slot[1] = _mm256_fmadd_ps(av, b1, slot[1]);
        }
    }
    if mr == MR && nr == NR {
        for (i, a) in acc.iter().enumerate() {
            let p = c.add(i * ldc);
            _mm256_storeu_ps(p, _mm256_add_ps(_mm256_loadu_ps(p), a[0]));
            _mm256_storeu_ps(p.add(8), _mm256_add_ps(_mm256_loadu_ps(p.add(8)), a[1]));
        }
    } else {
        let mut tmp = [0.0f32; MR * NR];
        for (i, a) in acc.iter().enumerate() {
            _mm256_storeu_ps(tmp.as_mut_ptr().add(i * NR), a[0]);
            _mm256_storeu_ps(tmp.as_mut_ptr().add(i * NR + 8), a[1]);
        }
        for i in 0..mr {
            for j in 0..nr {
                *c.add(i * ldc + j) += tmp[i * NR + j];
            }
        }
    }
}}

fn gemm_packed(
    micro: Micro,
    a: &[f32],
    b: &[f32],
    c: &mut [f32],
    m: usize,
    k: usize,
    n: usize,
    threads: usize,
) {
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    let threads = threads.max(1).min(m.max(1));
    
    let mut pa_all: Vec<f32> = panel_scratch(threads * MC * KC);
    let mut pb_all: Vec<f32> = panel_scratch(threads * KC * NC);
    let pa_ptr: usize = pa_all.as_mut_ptr() as usize;
    let pb_ptr: usize = pb_all.as_mut_ptr() as usize;
    par_rows(c, m, n, threads, |t, r0, r1, cc| {
        cc.fill(0.0);
        
        let pa = unsafe {
            std::slice::from_raw_parts_mut((pa_ptr as *mut f32).add(t * MC * KC), MC * KC)
        };
        let pb = unsafe {
            std::slice::from_raw_parts_mut((pb_ptr as *mut f32).add(t * KC * NC), KC * NC)
        };
        let cp = cc.as_mut_ptr();
        let mut jc = 0;
        while jc < n {
            let nc = NC.min(n - jc);
            let mut pc = 0;
            while pc < k {
                let kc = KC.min(k - pc);
                pack_b(b, n, pc, kc, jc, nc, pb);
                let mut ic = r0;
                while ic < r1 {
                    let mc = MC.min(r1 - ic);
                    pack_a(a, k, ic, mc, pc, kc, pa);
                    let mut jr = 0;
                    while jr < nc {
                        let nr = NR.min(nc - jr);
                        let mut ir = 0;
                        while ir < mc {
                            let mr = MR.min(mc - ir);
                            unsafe {
                                micro(
                                    kc,
                                    pa.as_ptr().add(ir * kc),
                                    pb.as_ptr().add(jr * kc),
                                    cp.add((ic + ir - r0) * n + jc + jr),
                                    n,
                                    mr,
                                    nr,
                                );
                            }
                            ir += MR;
                        }
                        jr += NR;
                    }
                    ic += MC;
                }
                pc += KC;
            }
            jc += NC;
        }
    });
}

pub fn sgemm_blocked_scalar(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize) {
    gemm_packed(micro_scalar, a, b, c, m, k, n, threads);
}

#[cfg(sigha_simd)]
pub fn sgemm_blocked_avx2(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize) {
    assert!(avx2_available(), "AVX2+FMA not available on this CPU");
    gemm_packed(micro_avx2, a, b, c, m, k, n, threads);
}

#[cfg(sigha_simd)]
pub fn sgemm_square_avx2(a: &[f32], b: &[f32], c: &mut [f32], n: usize, threads: usize) {
    sgemm_blocked_avx2(a, b, c, n, n, n, threads);
}

pub type PackB<'a> = &'a (dyn Fn(usize, usize, usize, usize, &mut [f32]) + Sync);

#[allow(clippy::too_many_arguments)]
fn gemm_packed_bq(micro: Micro, a: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize, pack_b: PackB, pool: Option<&crate::ocr::pool::Pool>) {
    assert_eq!(a.len(), m * k);
    assert_eq!(c.len(), m * n);
    if m == 0 || n == 0 {
        return;
    }
    let threads = threads.max(1).min(n.div_ceil(NR));
    let cols_per = n.div_ceil(threads);
    let c_addr = c.as_mut_ptr() as usize;
    
    const A_HOIST_FLOATS: usize = 512 * 1024; 
    let n_ic = m.div_ceil(MC);
    let n_pc = k.div_ceil(KC);
    let hoist = n_ic * n_pc * MC * KC <= A_HOIST_FLOATS;
    let pa_stride = if hoist { n_ic * n_pc * MC * KC } else { MC * KC };
    
    let legacy = prefill_legacy();
    if legacy {
        
        let mut v = panel_scratch(threads * pa_stride + threads * KC * NC);
        v[0] = 1.0;
        std::hint::black_box(&v);
        c.fill(0.0);
    }
    let run = |_t: usize, j0: usize, j1: usize| {
        if legacy {
            TL_PA.with(|c| c.borrow_mut().clear());
            TL_PB.with(|c| c.borrow_mut().clear());
        }
        let mut pa_vec = TL_PA.with(|c| std::mem::take(&mut *c.borrow_mut()));
        let mut pb_vec = TL_PB.with(|c| std::mem::take(&mut *c.borrow_mut()));
        if pa_vec.len() < pa_stride {
            pa_vec = panel_scratch(pa_stride);
        }
        if pb_vec.len() < KC * NC {
            pb_vec = panel_scratch(KC * NC);
        }
        let pa = pa_vec.as_mut_ptr();
        let pb = &mut pb_vec[..KC * NC];
        let cp = c_addr as *mut f32;
        
        for r in 0..m {
            
            unsafe { std::ptr::write_bytes(cp.add(r * n + j0), 0, j1 - j0) };
        }
        if hoist {
            for ii in 0..n_ic {
                let ic = ii * MC;
                let mc = MC.min(m - ic);
                for pi in 0..n_pc {
                    let pc = pi * KC;
                    let kc = KC.min(k - pc);
                    
                    let panel = unsafe { std::slice::from_raw_parts_mut(pa.add((ii * n_pc + pi) * MC * KC), MC * KC) };
                    pack_a(a, k, ic, mc, pc, kc, panel);
                }
            }
        }
        let mut jc = j0;
        while jc < j1 {
            let nc = NC.min(j1 - jc);
            let mut pc = 0;
            while pc < k {
                let kc = KC.min(k - pc);
                pack_b(pc, kc, jc, nc, pb);
                let mut ic = 0;
                let mut ii = 0;
                while ic < m {
                    let mc = MC.min(m - ic);
                    let pa_block = if hoist {
                        
                        unsafe { pa.add((ii * n_pc + pc / KC) * MC * KC) }
                    } else {
                        
                        let panel = unsafe { std::slice::from_raw_parts_mut(pa, MC * KC) };
                        pack_a(a, k, ic, mc, pc, kc, panel);
                        pa
                    };
                    let mut jr = 0;
                    while jr < nc {
                        let nr = NR.min(nc - jr);
                        let mut ir = 0;
                        while ir < mc {
                            let mr = MR.min(mc - ir);
                            
                            unsafe {
                                micro(
                                    kc,
                                    pa_block.add(ir * kc),
                                    pb.as_ptr().add(jr * kc),
                                    cp.add((ic + ir) * n + jc + jr),
                                    n,
                                    mr,
                                    nr,
                                );
                            }
                            ir += MR;
                        }
                        jr += NR;
                    }
                    ic += MC;
                    ii += 1;
                }
                pc += KC;
            }
            jc += NC;
        }
        if !legacy {
            TL_PA.with(|c| *c.borrow_mut() = pa_vec);
            TL_PB.with(|c| *c.borrow_mut() = pb_vec);
        }
    };
    if threads == 1 {
        run(0, 0, n);
        return;
    }
    
    if let Some(pool) = pool
        && pool.threads() >= threads {
            pool.run(&|t: usize| {
                if t < threads {
                    let j0 = t * cols_per;
                    let j1 = (j0 + cols_per).min(n);
                    if j0 < j1 {
                        run(t, j0, j1);
                    }
                }
            });
            return;
        }
    std::thread::scope(|s| {
        for t in 0..threads {
            let j0 = t * cols_per;
            let j1 = (j0 + cols_per).min(n);
            if j0 < j1 {
                let run = &run;
                s.spawn(move || run(t, j0, j1));
            }
        }
    });
}

pub fn sgemm_packed_bq_scalar(a: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize, pack_b: PackB) {
    gemm_packed_bq(micro_scalar, a, c, m, k, n, threads, pack_b, None);
}

#[cfg(sigha_simd)]
pub fn sgemm_packed_bq_avx2(a: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize, pack_b: PackB) {
    assert!(avx2_available(), "AVX2+FMA not available on this CPU");
    gemm_packed_bq(micro_avx2, a, c, m, k, n, threads, pack_b, None);
}

pub fn sgemm_square_scalar(a: &[f32], b: &[f32], c: &mut [f32], n: usize, threads: usize) {
    sgemm_blocked_scalar(a, b, c, n, n, n, threads);
}

#[cfg(sigha_simd)]
pub fn sgemm_packed_bq_avx2_pool(a: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, pool: &crate::ocr::pool::Pool, pack_b: PackB) {
    assert!(avx2_available(), "AVX2+FMA not available on this CPU");
    gemm_packed_bq(micro_avx2, a, c, m, k, n, pool.threads(), pack_b, Some(pool));
}
