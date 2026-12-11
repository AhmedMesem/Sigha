use crate::ocr::f16::f16_from_le;
use crate::ocr::gemm;
use crate::ocr::gguf::Gguf;
use crate::ocr::pool::Pool;
use crate::ocr::quant::QTensor;

const D: usize = 1280; 
const HEADS: usize = 16;
const HD: usize = 80; 
const PATCH: usize = 14;
const MERGE: usize = 2;
const LN_EPS: f32 = 1e-6;

struct VitLayer {
    ln1w: Vec<f32>,
    ln1b: Vec<f32>,
    wq: QTensor,
    bq: Vec<f32>,
    wk: QTensor,
    bk: Vec<f32>,
    wv: QTensor,
    bv: Vec<f32>,
    wo: QTensor,
    bo: Vec<f32>,
    ln2w: Vec<f32>,
    ln2b: Vec<f32>,
    ffn_up: QTensor,
    b_up: Vec<f32>,
    ffn_down: QTensor,
    b_down: Vec<f32>,
}

pub struct Vit {
    
    patch_k: QTensor,
    layers: Vec<VitLayer>,
    post_ln_w: Vec<f32>,
    post_ln_b: Vec<f32>,
    mm0: QTensor,
    b0: Vec<f32>,
    mm2: QTensor,
    b2: Vec<f32>,
    pub out_dim: usize,
}

fn read_f32(g: &mut Gguf, name: &str) -> Result<Vec<f32>, String> {
    let raw = g.read_raw(name)?;
    if raw.len() % 4 != 0 {
        return Err(format!("{name}: F32 payload size {}", raw.len()));
    }
    Ok(raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

fn read_q(g: &mut Gguf, name: &str) -> Result<QTensor, String> {
    let info = g
        .tensor(name)
        .ok_or_else(|| format!("missing tensor {name}"))?;
    let (ty, cols, rows) = (info.ty, info.cols(), info.rows());
    let raw = g.read_raw(name)?;
    Ok(QTensor::from_gguf(ty, &raw, cols, rows))
}

impl Vit {
    pub fn load(g: &mut Gguf) -> Result<Vit, String> {
        
        let read_kernel = |g: &mut Gguf, name: &str| -> Result<Vec<f32>, String> {
            let raw = g.read_raw(name)?;
            let want = PATCH * PATCH * 3 * D * 2;
            if raw.len() != want {
                return Err(format!("{name}: F16 payload {} != {want}", raw.len()));
            }
            Ok(raw.as_chunks::<2>().0.iter().map(|b| f16_from_le(b)).collect())
        };
        let k0 = read_kernel(g, "v.patch_embd.weight")?;
        let k1 = read_kernel(g, "v.patch_embd.weight.1")?;
        let mut kdata = vec![0.0f32; D * PATCH * PATCH * 3];
        for o in 0..D {
            for k in 0..PATCH * PATCH * 3 {
                kdata[o * 588 + k] = k0[k + 588 * o] + k1[k + 588 * o];
            }
        }
        let patch_k = QTensor::F32 { data: kdata, cols: 588 };

        let n_layers = g
            .u32_of("clip.vision.block_count")
            .ok_or("missing clip.vision.block_count")? as usize;
        let mut layers = Vec::with_capacity(n_layers);
        for i in 0..n_layers {
            let p = format!("v.blk.{i}");
            layers.push(VitLayer {
                ln1w: read_f32(g, &format!("{p}.ln1.weight"))?,
                ln1b: read_f32(g, &format!("{p}.ln1.bias"))?,
                wq: read_q(g, &format!("{p}.attn_q.weight"))?,
                bq: read_f32(g, &format!("{p}.attn_q.bias"))?,
                wk: read_q(g, &format!("{p}.attn_k.weight"))?,
                bk: read_f32(g, &format!("{p}.attn_k.bias"))?,
                wv: read_q(g, &format!("{p}.attn_v.weight"))?,
                bv: read_f32(g, &format!("{p}.attn_v.bias"))?,
                wo: read_q(g, &format!("{p}.attn_out.weight"))?,
                bo: read_f32(g, &format!("{p}.attn_out.bias"))?,
                ln2w: read_f32(g, &format!("{p}.ln2.weight"))?,
                ln2b: read_f32(g, &format!("{p}.ln2.bias"))?,
                ffn_up: read_q(g, &format!("{p}.ffn_up.weight"))?,
                b_up: read_f32(g, &format!("{p}.ffn_up.bias"))?,
                ffn_down: read_q(g, &format!("{p}.ffn_down.weight"))?,
                b_down: read_f32(g, &format!("{p}.ffn_down.bias"))?,
            });
        }
        let mm0 = read_q(g, "mm.0.weight")?;
        let b0 = read_f32(g, "mm.0.bias")?;
        let mm2 = read_q(g, "mm.2.weight")?;
        let b2 = read_f32(g, "mm.2.bias")?;
        let out_dim = mm2.rows();
        Ok(Vit {
            patch_k,
            layers,
            post_ln_w: read_f32(g, "v.post_ln.weight")?,
            post_ln_b: read_f32(g, "v.post_ln.bias")?,
            mm0,
            b0,
            mm2,
            b2,
            out_dim,
        })
    }

    pub fn forward(
        &self,
        img: &[f32],
        w: usize,
        h: usize,
        pool: &Pool,
    ) -> Result<(Vec<f32>, usize, usize), String> {
        assert!(w.is_multiple_of(PATCH * MERGE) && h.is_multiple_of(PATCH * MERGE));
        dump("inp", img);
        let pw = w / PATCH;
        let ph = h / PATCH;
        let n = pw * ph;
        let plane = w * h;
        let d = D;

        let mut a = vec![0.0f32; n * 588];
        for py in 0..ph {
            for px in 0..pw {
                let p = py * pw + px;
                let row = &mut a[p * 588..(p + 1) * 588];
                for c in 0..3 {
                    let base = c * plane + py * PATCH * w + px * PATCH;
                    for dy in 0..PATCH {
                        for dx in 0..PATCH {
                            row[dx + PATCH * dy + PATCH * PATCH * c] =
                                img[base + dy * w + dx];
                        }
                    }
                }
            }
        }
        let mut x = vec![0.0f32; n * d];
        self.patch_k.matmul_into_pool(&a, n, &mut x, pool);
        drop(a);

        let nx = pw / MERGE; 
        let ny = ph / MERGE;
        let mut perm = vec![0usize; n];
        let mut pos_y = vec![0i32; n];
        let mut pos_x = vec![0i32; n];
        let variant: u32 = std::env::var("RUTRIX_PERM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let sub_order: [(usize, usize); 4] = match variant & 3 {
            0 => [(0, 0), (0, 1), (1, 0), (1, 1)],
            1 => [(0, 0), (1, 0), (0, 1), (1, 1)],
            2 => [(1, 1), (1, 0), (0, 1), (0, 0)],
            _ => [(0, 0), (0, 1), (1, 0), (1, 1)],
        };
        let outer_major = variant < 4;
        for a in 0..ny {
            for b in 0..nx {
                let (ty, tx) = if outer_major { (a, b) } else { (b, a) };
                for (sub, &(dy, dx)) in sub_order.iter().enumerate() {
                    let i = (a * nx + b) * 4 + sub;
                    let (py, px) = (2 * ty + dy, 2 * tx + dx);
                    perm[i] = py * pw + px;
                    pos_y[i] = py as i32;
                    pos_x[i] = px as i32;
                }
            }
        }
        let mut xr = vec![0.0f32; n * d];
        for i in 0..n {
            xr[i * d..(i + 1) * d].copy_from_slice(&x[perm[i] * d..(perm[i] + 1) * d]);
        }
        let mut x = xr;
        dump("patch", &x);

        let inv40: Vec<f32> = (0..40).map(|j| 10000f32.powf(-2.0 * j as f32 / 40.0)).collect();

        let mut hbuf = vec![0.0f32; n * d];
        let mut q = vec![0.0f32; n * d];
        let mut kbuf = vec![0.0f32; n * d];
        let mut vbuf = vec![0.0f32; n * d];
        let mut attn = vec![0.0f32; n * d];
        let mut obuf = vec![0.0f32; n * d];
        let n_ff = self.layers[0].ffn_up.rows();
        let mut gbuf = vec![0.0f32; n * n_ff];

        let prof = std::env::var("RUTRIX_PROFILE").is_ok();
        let (mut t_att, mut t_mm, mut t_oth) = (0f64, 0f64, 0f64);
        for layer in &self.layers {
            let tl0 = std::time::Instant::now();
            ln_rows(&x, n, d, &layer.ln1w, &layer.ln1b, &mut hbuf, pool);
            layer.wq.matmul_into_pool(&hbuf, n, &mut q, pool);
            layer.wk.matmul_into_pool(&hbuf, n, &mut kbuf, pool);
            layer.wv.matmul_into_pool(&hbuf, n, &mut vbuf, pool);
            add_bias_rows(&mut q, &layer.bq, pool);
            add_bias_rows(&mut kbuf, &layer.bk, pool);
            add_bias_rows(&mut vbuf, &layer.bv, pool);
            let q_pre: Option<Vec<f32>> = if std::env::var("RUTRIX_ROPE_DEBUG").is_ok() { Some(q.clone()) } else { None };
            vision_rope(&mut q, &pos_y, &pos_x, &inv40, pool);
            vision_rope(&mut kbuf, &pos_y, &pos_x, &inv40, pool);
            if let Some(qp) = q_pre {
                let dmax = qp.iter().zip(q.iter()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                let mut nz = 0; for i in 0..n { if pos_y[i] != 0 || pos_x[i] != 0 { nz += 1; } }
                eprintln!("ROPE_DEBUG: pos_y[0..6]={:?} pos_x[0..6]={:?} nonzero_pos_tokens={}/{} max|q_rope-q|={:.6}",
                    &pos_y[0..6.min(n)], &pos_x[0..6.min(n)], nz, n, dmax);
            }
            let ta = std::time::Instant::now();
            attention(&q, &kbuf, &vbuf, n, &mut attn, pool);
            t_att += ta.elapsed().as_secs_f64();
            layer.wo.matmul_into_pool(&attn, n, &mut obuf, pool);
            add_bias_rows(&mut obuf, &layer.bo, pool);
            add_rows(&mut x, &obuf, pool);

            ln_rows(&x, n, d, &layer.ln2w, &layer.ln2b, &mut hbuf, pool);
            layer.ffn_up.matmul_into_pool(&hbuf, n, &mut gbuf, pool);
            add_bias_rows(&mut gbuf, &layer.b_up, pool);
            for v in gbuf.iter_mut() {
                
                *v = *v / (1.0 + (-1.702f32 * *v).exp());
            }
            layer.ffn_down.matmul_into_pool(&gbuf, n, &mut obuf, pool);
            add_bias_rows(&mut obuf, &layer.b_down, pool);
            add_rows(&mut x, &obuf, pool);
            t_oth += tl0.elapsed().as_secs_f64();
            #[cfg(feature = "devtools")]
            if std::env::var("RUTRIX_VIT_DUMP").is_ok() && std::ptr::eq(layer, &self.layers[0]) {
                dump("l0", &x);
            }
        }

        if prof { eprintln!("vit profile : layers total {:.1} s, attention {:.1} s, rest (matmul+norm+gelu) {:.1} s", t_oth, t_att, t_oth - t_att); }
        let _ = (&mut t_mm,);
        dump("prepostln", &x);
        ln_rows(&x, n, d, &self.post_ln_w, &self.post_ln_b, &mut hbuf, pool);

        let nm = n / 4;
        let mut xm = vec![0.0f32; nm * 4 * d];
        xm.copy_from_slice(&hbuf[..nm * 4 * d]); 
        let hidden = self.mm0.rows();
        let mut h1 = vec![0.0f32; nm * hidden];
        self.mm0.matmul_into_pool(&xm, nm, &mut h1, pool);
        add_bias_rows(&mut h1, &self.b0, pool);
        for v in h1.iter_mut() {
            let x = *v;
            
            *v = 0.5 * x * (1.0 + (0.797_884_6_f32 * x * (1.0 + 0.044715 * x * x)).tanh());
        }
        let mut out = vec![0.0f32; nm * self.out_dim];
        self.mm2.matmul_into_pool(&h1, nm, &mut out, pool);
        add_bias_rows(&mut out, &self.b2, pool);
        Ok((out, nx, ny))
    }
}

fn ln_rows(x: &[f32], n: usize, d: usize, w: &[f32], b: &[f32], out: &mut [f32], pool: &Pool) {
    let xp = x.as_ptr() as usize;
    let op = out.as_mut_ptr() as usize;
    par_rows(pool, n, |r0, r1| {
        for i in r0..r1 {
            
            let (xr, orow) = unsafe {
                (
                    std::slice::from_raw_parts((xp as *const f32).add(i * d), d),
                    std::slice::from_raw_parts_mut((op as *mut f32).add(i * d), d),
                )
            };
            let mean = xr.iter().sum::<f32>() / d as f32;
            let var = xr.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / d as f32;
            let inv = 1.0 / (var + LN_EPS).sqrt();
            for j in 0..d {
                orow[j] = (xr[j] - mean) * inv * w[j] + b[j];
            }
        }
    });
}

fn add_bias_rows(x: &mut [f32], b: &[f32], pool: &Pool) {
    let d = b.len();
    let n = x.len() / d;
    let xp = x.as_mut_ptr() as usize;
    par_rows(pool, n, |r0, r1| {
        for i in r0..r1 {
            
            let xr = unsafe { std::slice::from_raw_parts_mut((xp as *mut f32).add(i * d), d) };
            for j in 0..d {
                xr[j] += b[j];
            }
        }
    });
}

fn add_rows(x: &mut [f32], o: &[f32], pool: &Pool) {
    let len = x.len();
    let d = 8192;
    let xp = x.as_mut_ptr() as usize;
    let op = o.as_ptr() as usize;
    par_rows(pool, len.div_ceil(d), |r0, r1| {
        let a = r0 * d;
        let b = (r1 * d).min(len);
        
        let (xs, os) = unsafe {
            (
                std::slice::from_raw_parts_mut((xp as *mut f32).add(a), b - a),
                std::slice::from_raw_parts((op as *const f32).add(a), b - a),
            )
        };
        for i in 0..xs.len() {
            xs[i] += os[i];
        }
    });
}

fn par_rows(pool: &Pool, n: usize, f: impl Fn(usize, usize) + Sync) {
    let nt = pool.threads().min(n).max(1);
    pool.run(&|t| {
        if t >= nt {
            return;
        }
        let chunk = n.div_ceil(nt);
        let r0 = t * chunk;
        let r1 = ((t + 1) * chunk).min(n);
        if r0 < r1 {
            f(r0, r1);
        }
    });
}

fn vision_rope(v: &mut [f32], pos_y: &[i32], pos_x: &[i32], inv40: &[f32], pool: &Pool) {
    let n = pos_y.len();
    let vp = v.as_mut_ptr() as usize;
    
    let variant: u32 = std::env::var("RUTRIX_ROPE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    par_rows(pool, n, |r0, r1| {
        for i in r0..r1 {
            
            let row = unsafe { std::slice::from_raw_parts_mut((vp as *mut f32).add(i * D), D) };
            let (py, px) = (pos_y[i] as f32, pos_x[i] as f32);
            for hd in 0..HEADS {
                let base = hd * HD;
                let neox = variant & 1 == 0;
                let restart = variant & 2 == 0;
                for j in 0..40 {
                    let (pos, fi) = if j < 20 { (py, j) } else if restart { (px, j - 20) } else { (px, j) };
                    let ang = pos * inv40[fi];
                    let (s, c) = ang.sin_cos();
                    let (ia, ib) = if neox { (j, j + 40) } else { (2 * j, 2 * j + 1) };
                    let a = row[base + ia];
                    let b = row[base + ib];
                    row[base + ia] = a * c - b * s;
                    row[base + ib] = a * s + b * c;
                }
            }
        }
    });
}

/// The blocked GEMM this build has: the vector kernel where it was compiled and
/// the CPU has it, and the scalar one that takes the same product everywhere
/// else. Both block the same way, so the only difference is how one 6x16 tile
/// is accumulated.
fn gemm_blocked(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize, threads: usize) {
    #[cfg(sigha_simd)]
    {
        if gemm::avx2_available() {
            gemm::sgemm_blocked_avx2(a, b, c, m, k, n, threads);
            return;
        }
    }
    gemm::sgemm_blocked_scalar(a, b, c, m, k, n, threads);
}

fn attention(q: &[f32], k: &[f32], v: &[f32], n: usize, out: &mut [f32], pool: &Pool) {
    const QC: usize = 512; 
    let inv_sqrt_hd = 1.0 / (HD as f32).sqrt();
    let qp = q.as_ptr() as usize;
    let kp = k.as_ptr() as usize;
    let vp = v.as_ptr() as usize;
    let op = out.as_mut_ptr() as usize;
    let nt = pool.threads().min(HEADS).max(1);
    pool.run(&|t| {
        if t >= nt {
            return;
        }
        
        let mut qh = vec![0.0f32; n * HD];
        let mut kht = vec![0.0f32; n * HD];
        let mut vh = vec![0.0f32; n * HD];
        let mut scores = vec![0.0f32; QC * n];
        let mut oc = vec![0.0f32; QC * HD];
        let mut hd = t;
        while hd < HEADS {
            
            let (qs, ks, vs) = unsafe {
                (
                    std::slice::from_raw_parts(qp as *const f32, n * D),
                    std::slice::from_raw_parts(kp as *const f32, n * D),
                    std::slice::from_raw_parts(vp as *const f32, n * D),
                )
            };
            for i in 0..n {
                let src = i * D + hd * HD;
                qh[i * HD..(i + 1) * HD].copy_from_slice(&qs[src..src + HD]);
                vh[i * HD..(i + 1) * HD].copy_from_slice(&vs[src..src + HD]);
                for j in 0..HD {
                    kht[j * n + i] = ks[src + j];
                }
            }
            let mut r0 = 0;
            while r0 < n {
                let m = QC.min(n - r0);
                gemm_blocked(
                    &qh[r0 * HD..(r0 + m) * HD],
                    &kht,
                    &mut scores[..m * n],
                    m,
                    HD,
                    n,
                    1,
                );
                for r in 0..m {
                    let row = &mut scores[r * n..(r + 1) * n];
                    softmax_row(row, inv_sqrt_hd);
                }
                gemm_blocked(&scores[..m * n], &vh, &mut oc[..m * HD], m, n, HD, 1);
                for r in 0..m {
                    
                    let orow = unsafe {
                        std::slice::from_raw_parts_mut((op as *mut f32).add((r0 + r) * D + hd * HD), HD)
                    };
                    orow.copy_from_slice(&oc[r * HD..(r + 1) * HD]);
                }
                r0 += m;
            }
            hd += nt;
        }
    });
}

fn dump(tag: &str, x: &[f32]) {
    // The switch that names the output prefix is compiled in only with the
    // feature; without it this is a call that does nothing, so the call sites
    // stay readable and the name stays out of the shipped binary.
    #[cfg(feature = "devtools")]
    if let Ok(prefix) = std::env::var("RUTRIX_VIT_DUMP") {
        let path = format!("{prefix}.{tag}");
        let mut bytes = Vec::with_capacity(x.len() * 4);
        for v in x {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let _ = std::fs::write(&path, &bytes);
    }
    #[cfg(not(feature = "devtools"))]
    {
        let _ = (tag, x);
    }
}

fn softmax_row(row: &mut [f32], scale: f32) {
    #[cfg(sigha_simd)]
    if crate::ocr::gemm::avx2_available() && !scalar_softmax() {
        
        unsafe { softmax_row_avx2(row, scale) };
        return;
    }
    let mut mx = f32::NEG_INFINITY;
    for &s in row.iter() {
        let s = s * scale;
        if s > mx {
            mx = s;
        }
    }
    let mut sum = 0.0f32;
    for s in row.iter_mut() {
        *s = (*s * scale - mx).exp();
        sum += *s;
    }
    for s in row.iter_mut() {
        *s /= sum;
    }
}

#[cfg(sigha_simd)]
fn scalar_softmax() -> bool {
    use std::sync::OnceLock;
    static F: OnceLock<bool> = OnceLock::new();
    *F.get_or_init(|| std::env::var("RUTRIX_SCALAR_SOFTMAX").is_ok())
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma")]
unsafe fn exp256(x: std::arch::x86_64::__m256) -> std::arch::x86_64::__m256 {
    use std::arch::x86_64::*;
    let x = _mm256_max_ps(_mm256_min_ps(x, _mm256_set1_ps(88.0)), _mm256_set1_ps(-87.0));
    let n = _mm256_round_ps::<{ _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC }>(_mm256_mul_ps(x, _mm256_set1_ps(std::f32::consts::LOG2_E)));
    
    let r = _mm256_fnmadd_ps(n, _mm256_set1_ps(0.693_359_4), x);
    let r = _mm256_fnmadd_ps(n, _mm256_set1_ps(-2.121_944_4e-4), r);
    let r2 = _mm256_mul_ps(r, r);
    let mut p = _mm256_set1_ps(1.987_569_1e-4);
    p = _mm256_fmadd_ps(p, r, _mm256_set1_ps(1.398_199_9e-3));
    p = _mm256_fmadd_ps(p, r, _mm256_set1_ps(8.333_452e-3));
    p = _mm256_fmadd_ps(p, r, _mm256_set1_ps(4.166_579_6e-2));
    p = _mm256_fmadd_ps(p, r, _mm256_set1_ps(1.666_666_6e-1));
    p = _mm256_fmadd_ps(p, r, _mm256_set1_ps(5e-1));
    let y = _mm256_fmadd_ps(p, r2, _mm256_add_ps(r, _mm256_set1_ps(1.0)));
    let e = _mm256_slli_epi32::<23>(_mm256_add_epi32(_mm256_cvtps_epi32(n), _mm256_set1_epi32(127)));
    _mm256_mul_ps(y, _mm256_castsi256_ps(e))
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma")]
unsafe fn softmax_row_avx2(row: &mut [f32], scale: f32) { unsafe {
    use std::arch::x86_64::*;
    let n = row.len();
    let p = row.as_mut_ptr();
    let vs = _mm256_set1_ps(scale);
    let mut vmx = _mm256_set1_ps(f32::NEG_INFINITY);
    let mut i = 0;
    while i + 8 <= n {
        vmx = _mm256_max_ps(vmx, _mm256_mul_ps(_mm256_loadu_ps(p.add(i)), vs));
        i += 8;
    }
    let mut t = [0.0f32; 8];
    _mm256_storeu_ps(t.as_mut_ptr(), vmx);
    let mut mx = t.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    while i < n {
        mx = mx.max(*p.add(i) * scale);
        i += 1;
    }
    let vm = _mm256_set1_ps(mx);
    let mut vsum = _mm256_setzero_ps();
    i = 0;
    while i + 8 <= n {
        let e = exp256(_mm256_sub_ps(_mm256_mul_ps(_mm256_loadu_ps(p.add(i)), vs), vm));
        _mm256_storeu_ps(p.add(i), e);
        vsum = _mm256_add_ps(vsum, e);
        i += 8;
    }
    _mm256_storeu_ps(t.as_mut_ptr(), vsum);
    let mut sum: f32 = t.iter().sum();
    while i < n {
        let e = (*p.add(i) * scale - mx).exp();
        *p.add(i) = e;
        sum += e;
        i += 1;
    }
    let inv = _mm256_set1_ps(1.0 / sum);
    i = 0;
    while i + 8 <= n {
        _mm256_storeu_ps(p.add(i), _mm256_mul_ps(_mm256_loadu_ps(p.add(i)), inv));
        i += 8;
    }
    while i < n {
        *p.add(i) *= 1.0 / sum;
        i += 1;
    }
}}
