use std::time::Instant;

use crate::ocr::gguf::{self, Gguf};
use crate::ocr::pool::Pool;
use crate::ocr::quant::QTensor;
use crate::ocr::tok::Tokenizer;

pub struct Config {
    pub arch: String,
    pub n_layer: usize,
    pub n_embd: usize,
    pub n_ff: usize,
    pub n_head: usize,
    pub n_kv: usize,
    pub head_dim: usize,
    pub eps: f32,
    pub rope_base: f32,
    pub n_ctx_train: usize,
    pub vocab: usize,
    
    pub rope_sections: [usize; 4],
}

pub struct Layer {
    attn_norm: Vec<f32>,
    wq: QTensor,
    bq: Vec<f32>,
    wk: QTensor,
    bk: Vec<f32>,
    wv: QTensor,
    bv: Vec<f32>,
    wo: QTensor,
    ffn_norm: Vec<f32>,
    wg: QTensor,
    wu: QTensor,
    wd: QTensor,
}

struct Buf {
    x: Vec<f32>,
    h: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn: Vec<f32>,
    o: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    down: Vec<f32>,
    hn: Vec<f32>,
    scores: Vec<f32>,
    logits: Vec<f32>,
}

pub struct Model {
    
    pub int_prefill: bool,
    pub cfg: Config,
    pub tok: Tokenizer,
    embd: QTensor,
    layers: Vec<Layer>,
    out_norm: Vec<f32>,
    out: Option<QTensor>,
    pool: Pool,
    buf: Buf,
    kcache: Vec<Vec<f32>>,
    vcache: Vec<Vec<f32>>,
    rope_sin: Vec<f32>,
    rope_cos: Vec<f32>,
    
    xq: crate::ocr::q4::XQ8,
    pub pos: usize,
    pub max_ctx: usize,
    pub weight_bytes: usize,
    
    inv_freq: Vec<f32>,
    
    pub rope_delta: i64,
    
    head_sub: Option<HeadSub>,
}

struct HeadSub {
    t: QTensor,
    ids: Vec<u32>,
    tmp: Vec<f32>,
}

pub fn rmsnorm_into(x: &[f32], w: &[f32], eps: f32, out: &mut [f32]) {
    assert_eq!(x.len(), w.len());
    assert_eq!(x.len(), out.len());
    
    let mut s0 = 0.0f64;
    let mut s1 = 0.0f64;
    let mut s2 = 0.0f64;
    let mut s3 = 0.0f64;
    let (ch, rem) = x.as_chunks::<4>();
    for c in ch {
        s0 += (c[0] as f64) * (c[0] as f64);
        s1 += (c[1] as f64) * (c[1] as f64);
        s2 += (c[2] as f64) * (c[2] as f64);
        s3 += (c[3] as f64) * (c[3] as f64);
    }
    for &v in rem {
        s0 += (v as f64) * (v as f64);
    }
    let ss = (s0 + s1) + (s2 + s3);
    let scale = (1.0 / (ss / x.len() as f64 + eps as f64).sqrt()) as f32;
    for i in 0..x.len() {
        out[i] = x[i] * scale * w[i];
    }
}

#[inline]
pub fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

pub const PROF_NAMES: [&str; 13] = [
    "embed", "rmsnorm", "quantize", "qkv", "rope+kvcopy", "attention",
    "attn-out(wo)", "ffn gate+up", "silu*mul", "ffn down", "lm_head", "sampling", "fwd+logits copy",
];
thread_local! {
    static PROF: std::cell::RefCell<[u128; 13]> = const { std::cell::RefCell::new([0; 13]) };
}
#[inline]
pub fn prof_add(i: usize, d: std::time::Duration) {
    PROF.with(|p| p.borrow_mut()[i] += d.as_nanos());
}

pub fn prof_report(tokens: usize) {
    PROF.with(|p| {
        let v = *p.borrow();
        let outer = v[12];
        let stages: u128 = v[..12].iter().sum();
        eprintln!(
            "profile     : {tokens} tokens, forward total {:.3} s ({:.1} us/token)",
            outer as f64 / 1e9,
            outer as f64 / 1e3 / tokens.max(1) as f64
        );
        for (i, name) in PROF_NAMES.iter().take(12).enumerate() {
            eprintln!(
                "  {:<13} {:>8.3} s  {:>5.1}%  {:>7.1} us/token",
                name,
                v[i] as f64 / 1e9,
                100.0 * v[i] as f64 / outer.max(1) as f64,
                v[i] as f64 / 1e3 / tokens.max(1) as f64
            );
        }
        eprintln!(
            "  {:<13} {:>8.3} s  {:>5.1}%  {:>7.1} us/token",
            "unattributed",
            outer.saturating_sub(stages) as f64 / 1e9,
            100.0 * outer.saturating_sub(stages) as f64 / outer.max(1) as f64,
            outer.saturating_sub(stages) as f64 / 1e3 / tokens.max(1) as f64
        );
    });
}

pub fn softmax_inplace(v: &mut [f32]) {
    let mut m = f32::NEG_INFINITY;
    for &x in v.iter() {
        if x > m {
            m = x;
        }
    }
    let mut s = 0.0f32;
    for x in v.iter_mut() {
        *x = (*x - m).exp();
        s += *x;
    }
    let inv = 1.0 / s;
    for x in v.iter_mut() {
        *x *= inv;
    }
}

pub fn rope_inplace(v: &mut [f32], n_heads: usize, head_dim: usize, pos: usize, inv_freq: &[f32]) {
    assert_eq!(v.len(), n_heads * head_dim);
    let half = head_dim / 2;
    for h in 0..n_heads {
        let base = h * head_dim;
        for i in 0..half {
            let ang = pos as f32 * inv_freq[i];
            let (s, c) = ang.sin_cos();
            let a = v[base + i];
            let b = v[base + i + half];
            v[base + i] = a * c - b * s;
            v[base + i + half] = a * s + b * c;
        }
    }
}

pub fn rope_inplace_tab(v: &mut [f32], n_heads: usize, head_dim: usize, pos: usize, sin: &[f32], cos: &[f32]) {
    assert_eq!(v.len(), n_heads * head_dim);
    let half = head_dim / 2;
    let srow = &sin[pos * half..(pos + 1) * half];
    let crow = &cos[pos * half..(pos + 1) * half];
    for h in 0..n_heads {
        let base = h * head_dim;
        for i in 0..half {
            let s = srow[i];
            let c = crow[i];
            let a = v[base + i];
            let b = v[base + i + half];
            v[base + i] = a * c - b * s;
            v[base + i + half] = a * s + b * c;
        }
    }
}

pub fn rope_mrope_inplace(
    v: &mut [f32],
    n_heads: usize,
    head_dim: usize,
    pos: [i64; 3],
    sections: [usize; 4],
    inv_freq: &[f32],
) {
    // The three axes of one position: text, height, width. Two of the four callers
    // pass the same value three times, which is what made them one argument.
    let [pt, ph, pw] = pos;
    assert_eq!(v.len(), n_heads * head_dim);
    let half = head_dim / 2;
    let b1 = sections[0];
    let b2 = sections[0] + sections[1];
    for h in 0..n_heads {
        let base = h * head_dim;
        for j in 0..half {
            let p = if j < b1 {
                pt
            } else if j < b2 {
                ph
            } else if j < b2 + sections[2] {
                pw
            } else {
                pt
            };
            let ang = p as f32 * inv_freq[j];
            let (s, c) = ang.sin_cos();
            let a = v[base + j];
            let b = v[base + j + half];
            v[base + j] = a * c - b * s;
            v[base + j + half] = a * s + b * c;
        }
    }
}

pub fn rope_tables(max_pos: usize, head_dim: usize, inv_freq: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let half = head_dim / 2;
    let mut sin = vec![0.0f32; max_pos * half];
    let mut cos = vec![0.0f32; max_pos * half];
    for pos in 0..max_pos {
        for i in 0..half {
            let (s, c) = (pos as f32 * inv_freq[i]).sin_cos();
            sin[pos * half + i] = s;
            cos[pos * half + i] = c;
        }
    }
    (sin, cos)
}

pub fn argmax(v: &[f32]) -> u32 {
    let mut best = 0usize;
    let mut bv = f32::NEG_INFINITY;
    for (i, &x) in v.iter().enumerate() {
        if x > bv {
            bv = x;
            best = i;
        }
    }
    best as u32
}

fn attn_row(
    qh: &[f32],
    kc: &[f32],
    vc: &[f32],
    kvh: usize,
    hd: usize,
    kv_dim: usize,
    pos: usize,
    inv_sqrt_hd: f32,
    scores: &mut [f32],
    ab: &mut [f32],
) {
    let sc = &mut scores[..=pos];
    for (t, s) in sc.iter_mut().enumerate() {
        let kb = &kc[t * kv_dim + kvh * hd..t * kv_dim + kvh * hd + hd];
        *s = dot_hd(qh, kb) * inv_sqrt_hd;
    }
    softmax_inplace(sc);
    for a in ab.iter_mut() {
        *a = 0.0;
    }
    for (t, &p) in sc.iter().enumerate() {
        let vb = &vc[t * kv_dim + kvh * hd..t * kv_dim + kvh * hd + hd];
        axpy_hd(p, vb, ab);
    }
}

/// One attention score: the vector kernel where this build has it, and the same
/// sum taken in order where it does not.
///
/// The two are not equal to the last bit and cannot be: the vector kernel
/// multiplies and adds in one instruction, so it rounds once where the loop
/// rounds twice. That is the difference the vector path has always had against
/// the scalar one, and it is why the scalar loop is the reference the tests
/// compare to rather than a second opinion.
fn dot_hd(qh: &[f32], kb: &[f32]) -> f32 {
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            // SAFETY: the two features dot4_avx2 is compiled for were just
            // checked, and both slices are one head's width by construction.
            return unsafe { dot4_avx2(qh, kb) };
        }
    }
    let mut acc = 0.0f32;
    for d in 0..qh.len() {
        acc += qh[d] * kb[d];
    }
    acc
}

/// `y += p * x` over one head, the vector kernel where this build has it and the
/// loop where it does not.
fn axpy_hd(p: f32, x: &[f32], y: &mut [f32]) {
    #[cfg(sigha_simd)]
    {
        if crate::ocr::gemm::avx2_available() {
            // SAFETY: the two features axpy_avx2 is compiled for were just
            // checked, and both slices are one head's width by construction.
            unsafe { axpy_avx2(p, x, y) };
            return;
        }
    }
    for d in 0..x.len() {
        y[d] += p * x[d];
    }
}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma")]
unsafe fn dot4_avx2(a: &[f32], b: &[f32]) -> f32 { unsafe {
    use std::arch::x86_64::*;
    
    assert_eq!(a.len(), b.len(), "dot4_avx2: lengths differ, {} against {}", a.len(), b.len());
    let n = a.len();
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut acc2 = _mm256_setzero_ps();
    let mut acc3 = _mm256_setzero_ps();
    let mut i = 0;
    while i + 32 <= n {
        acc0 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i)), _mm256_loadu_ps(b.as_ptr().add(i)), acc0);
        acc1 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i + 8)), _mm256_loadu_ps(b.as_ptr().add(i + 8)), acc1);
        acc2 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i + 16)), _mm256_loadu_ps(b.as_ptr().add(i + 16)), acc2);
        acc3 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i + 24)), _mm256_loadu_ps(b.as_ptr().add(i + 24)), acc3);
        i += 32;
    }
    while i + 8 <= n {
        acc0 = _mm256_fmadd_ps(_mm256_loadu_ps(a.as_ptr().add(i)), _mm256_loadu_ps(b.as_ptr().add(i)), acc0);
        i += 8;
    }
    let s = _mm256_add_ps(_mm256_add_ps(acc0, acc1), _mm256_add_ps(acc2, acc3));
    let s = _mm_add_ps(_mm256_castps256_ps128(s), _mm256_extractf128_ps(s, 1));
    let s = _mm_add_ps(s, _mm_movehl_ps(s, s));
    let mut r = _mm_cvtss_f32(_mm_add_ss(s, _mm_shuffle_ps(s, s, 1)));
    while i < n {
        r += a[i] * b[i];
        i += 1;
    }
    r
}}

#[cfg(sigha_simd)]
#[target_feature(enable = "avx2,fma")]
unsafe fn axpy_avx2(p: f32, x: &[f32], y: &mut [f32]) { unsafe {
    use std::arch::x86_64::*;
    
    assert_eq!(x.len(), y.len(), "axpy_avx2: lengths differ, {} against {}", x.len(), y.len());
    let n = x.len();
    let pv = _mm256_set1_ps(p);
    let mut i = 0;
    while i + 8 <= n {
        let yv = _mm256_loadu_ps(y.as_ptr().add(i));
        _mm256_storeu_ps(y.as_mut_ptr().add(i), _mm256_fmadd_ps(pv, _mm256_loadu_ps(x.as_ptr().add(i)), yv));
        i += 8;
    }
    while i < n {
        y[i] += p * x[i];
        i += 1;
    }
}}

pub fn logsumexp(v: &[f32]) -> f64 {
    let mut m = f32::NEG_INFINITY;
    for &x in v {
        if x > m {
            m = x;
        }
    }
    let mut s = 0.0f64;
    for &x in v {
        s += ((x - m) as f64).exp();
    }
    m as f64 + s.ln()
}

fn par_for(pool: &Pool, n: usize, f: &(dyn Fn(usize, usize) + Sync)) {
    let t = pool.threads().min(n).max(1);
    if t == 1 || crate::ocr::gemm::prefill_legacy() {
        f(0, n);
        return;
    }
    let per = n.div_ceil(t);
    pool.run(&|i: usize| {
        let a = (i * per).min(n);
        let b = ((i + 1) * per).min(n);
        if a < b {
            f(a, b);
        }
    });
}

fn matmul_dispatch(t: &QTensor, a: &[f32], m: usize, c: &mut [f32], int_dots: bool, igemm: bool, pool: &Pool) {
    if int_dots {
        t.matmul_int(a, m, c, pool);
    } else if igemm && t.matmul_prefill_int(a, m, c, pool) {
        
    } else {
        t.matmul_into_pool(a, m, c, pool);
    }
}

fn load_qtensor(g: &mut Gguf, name: &str) -> Result<QTensor, String> {
    let info = g.tensor(name).ok_or_else(|| format!("gguf: tensor {name} is missing"))?.clone();
    let raw = g.read_raw(name)?;
    let t = QTensor::from_gguf(info.ty, &raw, info.cols(), info.rows());
    
    t.check_block_alignment(name)?;
    Ok(t)
}

fn load_f32_vec(g: &mut Gguf, name: &str) -> Result<Vec<f32>, String> {
    let info = g.tensor(name).ok_or_else(|| format!("gguf: tensor {name} is missing"))?.clone();
    let raw = g.read_raw(name)?;
    match info.ty {
        gguf::GGML_TYPE_F32 => Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_bits(u32::from_le_bytes(*b)))
            .collect()),
        gguf::GGML_TYPE_F16 => Ok(raw.as_chunks::<2>().0.iter().map(|b| crate::ocr::f16::f16_from_le(b)).collect()),
        other => Err(format!("gguf: tensor {name} has type {} but a norm/bias needs F32/F16", gguf::type_name(other))),
    }
}

fn load_opt_f32(g: &mut Gguf, name: &str, n: usize) -> Result<Vec<f32>, String> {
    if g.has(name) {
        let v = load_f32_vec(g, name)?;
        if v.len() != n {
            return Err(format!("gguf: {name} has {} elements, expected {n}", v.len()));
        }
        Ok(v)
    } else {
        Ok(Vec::new())
    }
}

impl Model {
    pub fn load(path: &str, threads: usize, max_ctx: usize) -> Result<Model, String> {
        let t0 = Instant::now();
        let mut g = Gguf::open(path)?;
        let arch = g.str_of("general.architecture").unwrap_or("llama").to_string();
        if arch != "llama" && arch != "qwen2" && arch != "qwen2vl" {
            return Err(format!(
                "model architecture {arch:?} is not supported by this build (llama, qwen2, qwen2vl)"
            ));
        }
        let k = |s: &str| format!("{arch}.{s}");
        let need = |g: &Gguf, s: &str| -> Result<usize, String> {
            g.u32_of(&k(s)).map(|v| v as usize).ok_or_else(|| format!("gguf: metadata {} is missing", k(s)))
        };

        let n_layer = need(&g, "block_count")?;
        let n_embd = need(&g, "embedding_length")?;
        let n_ff = need(&g, "feed_forward_length")?;
        let n_head = need(&g, "attention.head_count")?;
        if n_head == 0 {
            return Err("gguf: attention.head_count is 0".to_string());
        }
        
        let n_kv = match g.u32s_of(&k("attention.head_count_kv")) {
            Some(v) => {
                if v.is_empty() {
                    return Err("gguf: attention.head_count_kv is an empty array".to_string());
                }
                v[0] as usize
            }
            None => g.u32_of(&k("attention.head_count_kv")).map(|v| v as usize).unwrap_or(n_head),
        };
        if n_kv == 0 {
            return Err("gguf: attention.head_count_kv is 0".to_string());
        }
        if n_head % n_kv != 0 {
            return Err(format!(
                "gguf: attention.head_count {n_head} is not a multiple of head_count_kv {n_kv} (GQA needs whole groups)"
            ));
        }
        let head_dim = match g.u32_of(&k("attention.key_length")) {
            Some(v) => v as usize,
            None => {
                if n_embd % n_head != 0 {
                    return Err(format!(
                        "gguf: embedding_length {n_embd} is not a multiple of head_count {n_head} and attention.key_length is missing"
                    ));
                }
                n_embd / n_head
            }
        };
        if head_dim == 0 {
            return Err("gguf: head dimension is 0 (embedding_length < head_count)".to_string());
        }
        if head_dim % 2 != 0 {
            
            return Err(format!("gguf: head dimension {head_dim} is odd (RoPE needs pairs)"));
        }
        let eps = g.f32_of(&k("attention.layer_norm_rms_epsilon")).unwrap_or(1e-5);
        let rope_base = g.f32_of(&k("rope.freq_base")).unwrap_or(10_000.0);
        
        let rope_sections: [usize; 4] = match g.u32s_of(&k("rope.dimension_sections")) {
            Some(v) if v.len() == 4 => [v[0] as usize, v[1] as usize, v[2] as usize, v[3] as usize],
            _ => [0; 4],
        };
        let n_ctx_train = g.u32_of(&k("context_length")).unwrap_or(2048) as usize;

        let tok = Tokenizer::from_gguf(&g)?;
        let vocab = tok.vocab_len();

        let embd = load_qtensor(&mut g, "token_embd.weight")?;
        if embd.cols() != n_embd || embd.rows() != vocab {
            return Err(format!(
                "gguf: token_embd is {}x{}, expected {n_embd}x{vocab}",
                embd.rows(),
                embd.cols()
            ));
        }

        let q_rows = n_head * head_dim;
        let kv_rows = n_kv * head_dim;
        let mut layers = Vec::with_capacity(n_layer);
        for i in 0..n_layer {
            let p = format!("blk.{i}");
            let t = |s: &str| format!("{p}.{s}");
            let wq = load_qtensor(&mut g, &t("attn_q.weight"))?;
            let wk = load_qtensor(&mut g, &t("attn_k.weight"))?;
            let wv = load_qtensor(&mut g, &t("attn_v.weight"))?;
            let wo = load_qtensor(&mut g, &t("attn_output.weight"))?;
            let wg = load_qtensor(&mut g, &t("ffn_gate.weight"))?;
            let wu = load_qtensor(&mut g, &t("ffn_up.weight"))?;
            let wd = load_qtensor(&mut g, &t("ffn_down.weight"))?;
            let shapes = [
                ("attn_q", wq.rows(), wq.cols(), q_rows, n_embd),
                ("attn_k", wk.rows(), wk.cols(), kv_rows, n_embd),
                ("attn_v", wv.rows(), wv.cols(), kv_rows, n_embd),
                ("attn_output", wo.rows(), wo.cols(), n_embd, q_rows),
                ("ffn_gate", wg.rows(), wg.cols(), n_ff, n_embd),
                ("ffn_up", wu.rows(), wu.cols(), n_ff, n_embd),
                ("ffn_down", wd.rows(), wd.cols(), n_embd, n_ff),
            ];
            for (name, r, c, want_r, want_c) in shapes {
                if r != want_r || c != want_c {
                    return Err(format!(
                        "gguf: {p}.{name} is {r}x{c}, expected {want_r}x{want_c}"
                    ));
                }
            }
            let attn_norm = load_f32_vec(&mut g, &t("attn_norm.weight"))?;
            if attn_norm.len() != n_embd {
                return Err(format!("gguf: {p}.attn_norm.weight has {} elements, expected {n_embd}", attn_norm.len()));
            }
            let ffn_norm = load_f32_vec(&mut g, &t("ffn_norm.weight"))?;
            if ffn_norm.len() != n_embd {
                return Err(format!("gguf: {p}.ffn_norm.weight has {} elements, expected {n_embd}", ffn_norm.len()));
            }
            layers.push(Layer {
                attn_norm,
                bq: load_opt_f32(&mut g, &t("attn_q.bias"), q_rows)?,
                bk: load_opt_f32(&mut g, &t("attn_k.bias"), kv_rows)?,
                bv: load_opt_f32(&mut g, &t("attn_v.bias"), kv_rows)?,
                wq,
                wk,
                wv,
                wo,
                ffn_norm,
                wg,
                wu,
                wd,
            });
        }

        let out_norm = load_f32_vec(&mut g, "output_norm.weight")?;
        if out_norm.len() != n_embd {
            return Err(format!("gguf: output_norm has {} elements, expected {n_embd}", out_norm.len()));
        }
        let out = if g.has("output.weight") {
            let o = load_qtensor(&mut g, "output.weight")?;
            if o.rows() != vocab || o.cols() != n_embd {
                return Err(format!("gguf: output.weight is {}x{}, expected {n_embd}x{vocab}", o.rows(), o.cols()));
            }
            Some(o)
        } else {
            None 
        };

        let mut weight_bytes = embd.nbytes() + out.as_ref().map(|o| o.nbytes()).unwrap_or(0);
        for l in &layers {
            weight_bytes += l.wq.nbytes()
                + l.wk.nbytes()
                + l.wv.nbytes()
                + l.wo.nbytes()
                + l.wg.nbytes()
                + l.wu.nbytes()
                + l.wd.nbytes();
        }

        if max_ctx == 0 {
            return Err("model: context length must be at least 1".to_string());
        }
        let max_ctx = max_ctx.min(n_ctx_train).max(1);
        let kv_dim = n_kv * head_dim;
        let kcache = (0..n_layer).map(|_| vec![0.0f32; max_ctx * kv_dim]).collect();
        let vcache = (0..n_layer).map(|_| vec![0.0f32; max_ctx * kv_dim]).collect();
        let inv_freq = (0..head_dim / 2)
            .map(|i| rope_base.powf(-2.0 * i as f32 / head_dim as f32))
            .collect::<Vec<f32>>();
        let (rope_sin, rope_cos) = rope_tables(max_ctx, head_dim, &inv_freq);

        let cfg = Config {
            arch,
            n_layer,
            n_embd,
            n_ff,
            n_head,
            n_kv,
            head_dim,
            eps,
            rope_base,
            n_ctx_train,
            vocab,
            rope_sections,
        };
        let buf = Buf {
            x: vec![0.0; n_embd],
            h: vec![0.0; n_embd],
            q: vec![0.0; q_rows],
            k: vec![0.0; kv_rows],
            v: vec![0.0; kv_rows],
            attn: vec![0.0; q_rows],
            o: vec![0.0; n_embd],
            gate: vec![0.0; n_ff],
            up: vec![0.0; n_ff],
            down: vec![0.0; n_embd],
            hn: vec![0.0; n_embd],
            scores: vec![0.0; max_ctx],
            logits: vec![0.0; vocab],
        };
        let load_s = t0.elapsed().as_secs_f64();
        let m = Model {
            cfg,
            tok,
            embd,
            layers,
            out_norm,
            out,
            pool: Pool::new(threads),
            int_prefill: crate::ocr::knobs::on_unless_zero(std::env::var("RUTRIX_INT_PREFILL").ok().as_deref()),
            buf,
            kcache,
            vcache,
            rope_sin,
            rope_cos,
            xq: crate::ocr::q4::XQ8::new(),
            pos: 0,
            max_ctx,
            weight_bytes,
            inv_freq,
            rope_delta: 0,
            head_sub: None,
        };
        m.print_load_summary(path, load_s);
        Ok(m)
    }

    fn print_load_summary(&self, path: &str, load_s: f64) {
        let c = &self.cfg;
        println!("  file        : {path}");
        println!(
            "  arch        : {} ({} layers, hidden {}, ffn {}, {} heads / {} kv heads, head_dim {})",
            c.arch, c.n_layer, c.n_embd, c.n_ff, c.n_head, c.n_kv, c.head_dim
        );
        println!(
            "  norm/rope   : rms eps {:.1e}, rope base {:.0}, trained context {} tokens",
            c.eps, c.rope_base, c.n_ctx_train
        );
        println!(
            "  weights     : {:.1} MB in memory ({} tensors: {} Q4 blocks, {} Q8 blocks, tied output: {})",
            self.weight_bytes as f64 / 1e6,
            self.layers.len() * 7 + 2,
            count_q4(self),
            count_q8(self),
            self.out.is_none()
        );
        println!(
            "  tokenizer   : {} tokens, {} merges, pre={:?}, eos {:?}",
            self.tok.vocab_len(),
            self.tok.merge_count(),
            self.tok.pre,
            self.tok.eos
        );
        println!("  kv cache    : {} tokens max ({:.1} MB)", self.max_ctx, self.kv_bytes() as f64 / 1e6);
        println!("  load time   : {:.2} s", load_s);
    }

    fn kv_bytes(&self) -> usize {
        (self.kcache.iter().map(|v| v.len()).sum::<usize>()
            + self.vcache.iter().map(|v| v.len()).sum::<usize>())
            * 4
    }

    pub fn set_threads(&mut self, n: usize) {
        self.pool = Pool::new(n);
    }

    pub fn save_state(&self, path: &str, payload: &[u8]) -> Result<(), String> {
        use std::io::Write;
        let tmp = format!("{path}.tmp");
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("save_state {tmp}: {e}"))?;
        let mut hdr = Vec::with_capacity(40);
        hdr.extend_from_slice(b"RXT1");
        hdr.extend_from_slice(&(self.max_ctx as u64).to_le_bytes());
        hdr.extend_from_slice(&(self.pos as u64).to_le_bytes());
        hdr.extend_from_slice(&self.rope_delta.to_le_bytes());
        hdr.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        f.write_all(&hdr).and_then(|_| f.write_all(payload)).map_err(|e| e.to_string())?;
        for c in self.kcache.iter().chain(self.vcache.iter()) {
            let b = unsafe { std::slice::from_raw_parts(c.as_ptr() as *const u8, c.len() * 4) };
            f.write_all(b).map_err(|e| e.to_string())?;
        }
        drop(f);
        std::fs::rename(&tmp, path).map_err(|e| format!("rename {tmp} -> {path}: {e}"))?;
        Ok(())
    }

    pub fn load_state(&mut self, path: &str) -> Result<Vec<u8>, String> {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(|e| format!("load_state {path}: {e}"))?;
        let mut hdr = [0u8; 36];
        f.read_exact(&mut hdr).map_err(|e| e.to_string())?;
        if &hdr[0..4] != b"RXT1" {
            return Err(format!("{path}: not a rutrix state file"));
        }
        let max_ctx = u64::from_le_bytes(hdr[4..12].try_into().unwrap()) as usize;
        let pos = u64::from_le_bytes(hdr[12..20].try_into().unwrap()) as usize;
        let rope_delta = i64::from_le_bytes(hdr[20..28].try_into().unwrap());
        let plen = u64::from_le_bytes(hdr[28..36].try_into().unwrap()) as usize;
        if max_ctx != self.max_ctx {
            return Err(format!("{path}: state ctx {max_ctx} != model ctx {}", self.max_ctx));
        }
        let mut payload = vec![0u8; plen];
        f.read_exact(&mut payload).map_err(|e| e.to_string())?;
        for c in self.kcache.iter_mut().chain(self.vcache.iter_mut()) {
            let b = unsafe { std::slice::from_raw_parts_mut(c.as_mut_ptr() as *mut u8, c.len() * 4) };
            f.read_exact(b).map_err(|e| e.to_string())?;
        }
        self.pos = pos;
        self.rope_delta = rope_delta;
        Ok(payload)
    }

    pub fn threads(&self) -> usize {
        self.pool.threads()
    }

    pub fn reset(&mut self) {
        self.pos = 0;
    }

    pub fn forward(&mut self, token: u32, pos: usize) -> &[f32] {
        self.forward_opt(token, pos, true, true)
    }

    pub fn forward_ref(&mut self, token: u32, pos: usize) -> &[f32] {
        self.forward_opt(token, pos, true, false)
    }

    pub fn forward_hidden(&mut self, token: u32, pos: usize) {
        let _ = self.forward_opt(token, pos, false, true);
    }

    pub fn forward_ref_hidden(&mut self, token: u32, pos: usize) {
        let _ = self.forward_opt(token, pos, false, false);
    }

    fn forward_opt(&mut self, token: u32, pos: usize, want_logits: bool, int_dots: bool) -> &[f32] {
        assert!(
            (token as usize) < self.cfg.vocab,
            "forward: token id {token} is outside the vocabulary ({} ids)",
            self.cfg.vocab
        );
        let Model { cfg, layers, embd, out, out_norm, pool, buf, kcache, vcache, rope_sin, rope_cos, xq, inv_freq, rope_delta, head_sub, .. } = self;
        let n_embd = cfg.n_embd;
        let n_ff = cfg.n_ff;
        let n_head = cfg.n_head;
        let n_kv = cfg.n_kv;
        let hd = cfg.head_dim;
        let eps = cfg.eps;
        let kv_dim = n_kv * hd;
        let gqa = n_head / n_kv;
        let inv_sqrt_hd = 1.0 / (hd as f32).sqrt();
        assert!(pos < kcache[0].len() / kv_dim, "forward: position {pos} exceeds the kv cache");

        let mut tm = std::time::Instant::now();
        embd.row_f32_into(token as usize, &mut buf.x);
        prof_add(0, tm.elapsed());
        tm = std::time::Instant::now();

        for li in 0..layers.len() {
            let layer = &layers[li];
            rmsnorm_into(&buf.x, &layer.attn_norm, eps, &mut buf.h);
            prof_add(1, tm.elapsed());
            tm = std::time::Instant::now();

            if int_dots {
                
                crate::ocr::q4::quantize_x_into(&buf.h, xq);
                prof_add(2, tm.elapsed());
                tm = std::time::Instant::now();
                
                layer.wq.matvec_decode(pool, xq, &buf.h, &mut buf.q);
                layer.wk.matvec_decode(pool, xq, &buf.h, &mut buf.k);
                layer.wv.matvec_decode(pool, xq, &buf.h, &mut buf.v);
            } else {
                layer.wq.matvec_ref(pool, &buf.h, &mut buf.q);
                layer.wk.matvec_ref(pool, &buf.h, &mut buf.k);
                layer.wv.matvec_ref(pool, &buf.h, &mut buf.v);
            }
            if !layer.bq.is_empty() {
                for i in 0..buf.q.len() {
                    buf.q[i] += layer.bq[i];
                }
            }
            if !layer.bk.is_empty() {
                for i in 0..buf.k.len() {
                    buf.k[i] += layer.bk[i];
                }
            }
            if !layer.bv.is_empty() {
                for i in 0..buf.v.len() {
                    buf.v[i] += layer.bv[i];
                }
            }
            prof_add(3, tm.elapsed());
            tm = std::time::Instant::now();

            if cfg.rope_sections.iter().any(|&s| s != 0) {
                
                let p = pos as i64 + *rope_delta;
                rope_mrope_inplace(&mut buf.q, n_head, hd, [p, p, p], cfg.rope_sections, inv_freq);
                rope_mrope_inplace(&mut buf.k, n_kv, hd, [p, p, p], cfg.rope_sections, inv_freq);
            } else {
                rope_inplace_tab(&mut buf.q, n_head, hd, pos, rope_sin, rope_cos);
                rope_inplace_tab(&mut buf.k, n_kv, hd, pos, rope_sin, rope_cos);
            }

            let kc = &mut kcache[li];
            let vc = &mut vcache[li];
            kc[pos * kv_dim..(pos + 1) * kv_dim].copy_from_slice(&buf.k);
            vc[pos * kv_dim..(pos + 1) * kv_dim].copy_from_slice(&buf.v);
            prof_add(4, tm.elapsed());
            tm = std::time::Instant::now();

            for h in 0..n_head {
                let kvh = h / gqa;
                let qh = &buf.q[h * hd..(h + 1) * hd];
                attn_row(qh, kc, vc, kvh, hd, kv_dim, pos, inv_sqrt_hd, &mut buf.scores, &mut buf.attn[h * hd..(h + 1) * hd]);
            }
            prof_add(5, tm.elapsed());
            tm = std::time::Instant::now();

            if int_dots {
                crate::ocr::q4::quantize_x_into(&buf.attn, xq);
                layer.wo.matvec_decode(pool, xq, &buf.attn, &mut buf.o);
            } else {
                layer.wo.matvec_ref(pool, &buf.attn, &mut buf.o);
            }
            for i in 0..n_embd {
                buf.x[i] += buf.o[i];
            }
            prof_add(6, tm.elapsed());
            tm = std::time::Instant::now();

            rmsnorm_into(&buf.x, &layer.ffn_norm, eps, &mut buf.h);
            prof_add(1, tm.elapsed());
            tm = std::time::Instant::now();
            if int_dots {
                crate::ocr::q4::quantize_x_into(&buf.h, xq);
                layer.wg.matvec_decode(pool, xq, &buf.h, &mut buf.gate);
                layer.wu.matvec_decode(pool, xq, &buf.h, &mut buf.up);
            } else {
                layer.wg.matvec_ref(pool, &buf.h, &mut buf.gate);
                layer.wu.matvec_ref(pool, &buf.h, &mut buf.up);
            }
            prof_add(7, tm.elapsed());
            tm = std::time::Instant::now();
            for i in 0..n_ff {
                buf.gate[i] = silu(buf.gate[i]) * buf.up[i];
            }
            prof_add(8, tm.elapsed());
            tm = std::time::Instant::now();
            if int_dots {
                crate::ocr::q4::quantize_x_into(&buf.gate, xq);
                layer.wd.matvec_decode(pool, xq, &buf.gate, &mut buf.down);
            } else {
                layer.wd.matvec_ref(pool, &buf.gate, &mut buf.down);
            }
            for i in 0..n_embd {
                buf.x[i] += buf.down[i];
            }
            prof_add(9, tm.elapsed());
            tm = std::time::Instant::now();
        }

        if want_logits {
            rmsnorm_into(&buf.x, out_norm, eps, &mut buf.hn);
            let outm = out.as_ref().unwrap_or(embd);
            if int_dots {
                crate::ocr::q4::quantize_x_into(&buf.hn, xq);
                if let Some(hs) = head_sub.as_mut() {
                    hs.t.matvec_decode(pool, xq, &buf.hn, &mut hs.tmp);
                    buf.logits.fill(f32::NEG_INFINITY);
                    for (j, &id) in hs.ids.iter().enumerate() {
                        buf.logits[id as usize] = hs.tmp[j];
                    }
                } else {
                    outm.matvec_decode(pool, xq, &buf.hn, &mut buf.logits);
                }
            } else {
                outm.matvec_ref(pool, &buf.hn, &mut buf.logits);
            }
            prof_add(10, tm.elapsed());
        }
        &buf.logits
    }

    pub fn hidden_logits(&mut self, hidden_row: &[f32]) -> &[f32] {
        let Model { cfg, out, embd, out_norm, pool, buf, xq, head_sub, .. } = self;
        assert_eq!(hidden_row.len(), cfg.n_embd, "hidden_logits: row length must equal n_embd");
        rmsnorm_into(hidden_row, out_norm, cfg.eps, &mut buf.hn);
        let outm = out.as_ref().unwrap_or(embd);
        crate::ocr::q4::quantize_x_into(&buf.hn, xq);
        if let Some(hs) = head_sub.as_mut() {
            hs.t.matvec_decode(pool, xq, &buf.hn, &mut hs.tmp);
            buf.logits.fill(f32::NEG_INFINITY);
            for (j, &id) in hs.ids.iter().enumerate() {
                buf.logits[id as usize] = hs.tmp[j];
            }
        } else {
            outm.matvec_decode(pool, xq, &buf.hn, &mut buf.logits);
        }
        &buf.logits
    }

    pub fn restrict_head_arabic(&mut self) -> Option<(usize, usize)> {
        let outm = self.out.as_ref().unwrap_or(&self.embd);
        let QTensor::Q8 { blocks, cols } = outm else { return None };
        
        assert_eq!(
            cols % 32,
            0,
            "out.weight: the Arabic head subset needs a width of whole Q8 blocks, got {cols}"
        );
        let bpr = cols / 32;
        let vocab = self.cfg.vocab;
        let mut ids = Vec::new();
        let mut piece = Vec::new();
        for id in 0..vocab as u32 {
            piece.clear();
            self.tok.decode_into(id, &mut piece);
            if id >= 151643 || head_token_allowed(&piece) {
                ids.push(id);
            }
        }
        let mut sub = Vec::with_capacity(ids.len() * bpr);
        for &id in &ids {
            sub.extend_from_slice(&blocks[id as usize * bpr..(id as usize + 1) * bpr]);
        }
        let n = ids.len();
        self.head_sub = Some(HeadSub { t: QTensor::Q8 { blocks: sub, cols: *cols }, ids, tmp: vec![0.0; n] });
        Some((n, vocab))
    }

    pub fn hidden_logits_ref(&mut self, hidden_row: &[f32]) -> &[f32] {
        let Model { cfg, out, embd, out_norm, pool, buf, .. } = self;
        assert_eq!(hidden_row.len(), cfg.n_embd, "hidden_logits_ref: row length must equal n_embd");
        rmsnorm_into(hidden_row, out_norm, cfg.eps, &mut buf.hn);
        let outm = out.as_ref().unwrap_or(embd);
        outm.matvec_ref(pool, &buf.hn, &mut buf.logits);
        &buf.logits
    }

    pub fn hidden_logits_rows(&self, hidden: &[f32], rows: usize) -> Vec<f32> {
        self.hidden_logits_rows_opt(hidden, rows, false)
    }

    pub fn hidden_logits_rows_opt(&self, hidden: &[f32], rows: usize, int_dots: bool) -> Vec<f32> {
        let n_embd = self.cfg.n_embd;
        let vocab = self.cfg.vocab;
        assert_eq!(hidden.len(), rows * n_embd, "hidden_logits_rows: hidden must be rows x n_embd");
        let mut hn = vec![0.0f32; rows * n_embd];
        for r in 0..rows {
            rmsnorm_into(
                &hidden[r * n_embd..(r + 1) * n_embd],
                &self.out_norm,
                self.cfg.eps,
                &mut hn[r * n_embd..(r + 1) * n_embd],
            );
        }
        let outm = self.out.as_ref().unwrap_or(&self.embd);
        let mut logits = vec![0.0f32; rows * vocab];
        matmul_dispatch(outm, &hn, rows, &mut logits, int_dots, false, &self.pool);
        logits
    }

    pub fn rollback_to(&mut self, n: usize) {
        assert!(n <= self.max_ctx, "rollback_to: {n} is beyond the kv cache");
        self.pos = n;
    }

    pub const PREFILL_BATCH_MIN: usize = 13;

    pub fn prefill(&mut self, ids: &[u32]) -> PrefillOut {
        self.prefill_opt(ids, true)
    }

    fn prefill_opt(&mut self, ids: &[u32], int_dots: bool) -> PrefillOut {
        if ids.len() < Self::PREFILL_BATCH_MIN {
            return self.prefill_sequential_opt(ids, int_dots);
        }
        
        let ig = self.int_prefill;
        self.prefill_batched_ex(ids, false, ig, None, None)
    }

    pub fn prefill_vl(
        &mut self,
        ids: &[u32],
        emb_over: &[(usize, Vec<f32>)],
        pos3: &[(i64, i64, i64)],
    ) -> PrefillOut {
        assert_eq!(
            pos3.len(),
            ids.len(),
            "prefill_vl: one (t,h,w) position per token"
        );
        assert!(
            self.cfg.rope_sections.iter().any(|&s| s != 0),
            "prefill_vl: model has no mrope sections"
        );
        let ig = self.int_prefill;
        self.prefill_batched_ex(ids, false, ig, Some(emb_over), Some(pos3))
    }

    fn prefill_sequential_opt(&mut self, ids: &[u32], int_dots: bool) -> PrefillOut {
        let t0 = Instant::now();
        let m = ids.len();
        assert!(m > 0, "prefill: empty prompt");
        let pos0 = self.pos;
        assert!(pos0 + m <= self.max_ctx, "prefill: {m} tokens at position {pos0} exceed the kv cache");
        let n_embd = self.cfg.n_embd;
        let mut hidden = vec![0.0f32; m * n_embd];
        for (i, &id) in ids.iter().enumerate() {
            if int_dots {
                self.forward_hidden(id, pos0 + i);
            } else {
                self.forward_ref_hidden(id, pos0 + i);
            }
            hidden[i * n_embd..(i + 1) * n_embd].copy_from_slice(&self.buf.x);
        }
        self.pos = pos0 + m;
        PrefillOut { hidden, tokens: m, secs: t0.elapsed().as_secs_f64() }
    }

    pub fn prefill_batched(&mut self, ids: &[u32]) -> PrefillOut {
        self.prefill_batched_opt(ids, false)
    }

    pub fn prefill_batched_int(&mut self, ids: &[u32]) -> PrefillOut {
        self.prefill_batched_opt(ids, true)
    }

    fn prefill_batched_opt(&mut self, ids: &[u32], int_dots: bool) -> PrefillOut {
        self.prefill_batched_ex(ids, int_dots, false, None, None)
    }

    fn prefill_batched_ex(
        &mut self,
        ids: &[u32],
        int_dots: bool,
        igemm: bool,
        emb_over: Option<&[(usize, Vec<f32>)]>,
        pos3: Option<&[(i64, i64, i64)]>,
    ) -> PrefillOut {
        let t0 = Instant::now();
        let m = ids.len();
        assert!(m > 0, "prefill: empty prompt");
        let Model { cfg, layers, embd, pool, buf: _, kcache, vcache, rope_sin, rope_cos, pos, max_ctx, inv_freq, .. } = self;
        let pos0 = *pos;
        assert!(
            pos0 + m <= *max_ctx,
            "prefill: {m} tokens at position {pos0} exceed the kv cache ({max_ctx})"
        );
        let n_embd = cfg.n_embd;
        let n_ff = cfg.n_ff;
        let n_head = cfg.n_head;
        let n_kv = cfg.n_kv;
        let hd = cfg.head_dim;
        let eps = cfg.eps;
        let q_rows = n_head * hd;
        let kv_dim = n_kv * hd;
        let gqa = n_head / n_kv;
        let inv_sqrt_hd = 1.0 / (hd as f32).sqrt();
        
        let mut x = vec![0.0f32; m * n_embd];
        let mut h = vec![0.0f32; m * n_embd];
        let mut q = vec![0.0f32; m * q_rows];
        let mut kk = vec![0.0f32; m * kv_dim];
        let mut vv = vec![0.0f32; m * kv_dim];
        let mut attn = vec![0.0f32; m * q_rows];
        let mut o = vec![0.0f32; m * n_embd];
        let mut gate = vec![0.0f32; m * n_ff];
        let mut up = vec![0.0f32; m * n_ff];
        for (i, &id) in ids.iter().enumerate() {
            assert!(
                (id as usize) < cfg.vocab,
                "prefill: token id {id} is outside the vocabulary ({} ids)",
                cfg.vocab
            );
            embd.row_f32_into(id as usize, &mut x[i * n_embd..(i + 1) * n_embd]);
        }
        if let Some(over) = emb_over {
            for (i, emb) in over {
                assert_eq!(emb.len(), n_embd, "prefill_vl: override width");
                assert!(*i < m, "prefill_vl: override index {i} past prompt");
                x[i * n_embd..(i + 1) * n_embd].copy_from_slice(emb);
            }
        }

        for li in 0..layers.len() {
            let layer = &layers[li];
            {
                let (xp, hp) = (x.as_ptr() as usize, h.as_mut_ptr() as usize);
                par_for(pool, m, &|r0, r1| {
                    for i in r0..r1 {
                        
                        let (xr, hr) = unsafe {
                            (std::slice::from_raw_parts((xp as *const f32).add(i * n_embd), n_embd),
                             std::slice::from_raw_parts_mut((hp as *mut f32).add(i * n_embd), n_embd))
                        };
                        rmsnorm_into(xr, &layer.attn_norm, eps, hr);
                    }
                });
            }
            matmul_dispatch(&layer.wq, &h, m, &mut q, int_dots, igemm, pool);
            matmul_dispatch(&layer.wk, &h, m, &mut kk, int_dots, igemm, pool);
            matmul_dispatch(&layer.wv, &h, m, &mut vv, int_dots, igemm, pool);
            {
                
                let (qp, kp, vp) = (q.as_mut_ptr() as usize, kk.as_mut_ptr() as usize, vv.as_mut_ptr() as usize);
                let (kcp, vcp) = (kcache[li].as_mut_ptr() as usize, vcache[li].as_mut_ptr() as usize);
                par_for(pool, m, &|r0, r1| {
                    for i in r0..r1 {
                        
                        unsafe {
                            let qr = std::slice::from_raw_parts_mut((qp as *mut f32).add(i * q_rows), q_rows);
                            let kr = std::slice::from_raw_parts_mut((kp as *mut f32).add(i * kv_dim), kv_dim);
                            let vr = std::slice::from_raw_parts_mut((vp as *mut f32).add(i * kv_dim), kv_dim);
                            if !layer.bq.is_empty() {
                                for j in 0..q_rows { qr[j] += layer.bq[j]; }
                            }
                            if !layer.bk.is_empty() {
                                for j in 0..kv_dim { kr[j] += layer.bk[j]; }
                            }
                            if !layer.bv.is_empty() {
                                for j in 0..kv_dim { vr[j] += layer.bv[j]; }
                            }
                            match pos3 {
                                Some(p3) => {
                                    let (pt, ph, pw) = p3[i];
                                    rope_mrope_inplace(qr, n_head, hd, [pt, ph, pw], cfg.rope_sections, inv_freq);
                                    rope_mrope_inplace(kr, n_kv, hd, [pt, ph, pw], cfg.rope_sections, inv_freq);
                                }
                                None => {
                                    rope_inplace_tab(qr, n_head, hd, pos0 + i, rope_sin, rope_cos);
                                    rope_inplace_tab(kr, n_kv, hd, pos0 + i, rope_sin, rope_cos);
                                }
                            }
                            std::slice::from_raw_parts_mut((kcp as *mut f32).add((pos0 + i) * kv_dim), kv_dim).copy_from_slice(kr);
                            std::slice::from_raw_parts_mut((vcp as *mut f32).add((pos0 + i) * kv_dim), kv_dim).copy_from_slice(vr);
                        }
                    }
                });
            }
            let kc = &kcache[li];
            let vc = &vcache[li];
            {
                
                let (qp, ap) = (q.as_ptr() as usize, attn.as_mut_ptr() as usize);
                let nt = if crate::ocr::gemm::prefill_legacy() { 1 } else { pool.threads().min(m).max(1) };
                pool.run(&|t: usize| {
                    if t >= nt {
                        return;
                    }
                    let mut scores = vec![0.0f32; pos0 + m];
                    let mut i = t;
                    while i < m {
                        let p = pos0 + i;
                        for hh in 0..n_head {
                            let kvh = hh / gqa;
                            
                            let (qh, ab) = unsafe {
                                (std::slice::from_raw_parts((qp as *const f32).add(i * q_rows + hh * hd), hd),
                                 std::slice::from_raw_parts_mut((ap as *mut f32).add(i * q_rows + hh * hd), hd))
                            };
                            attn_row(qh, kc, vc, kvh, hd, kv_dim, p, inv_sqrt_hd, &mut scores, ab);
                        }
                        i += nt;
                    }
                });
            }
            matmul_dispatch(&layer.wo, &attn, m, &mut o, int_dots, igemm, pool);
            {
                let (xp, op) = (x.as_mut_ptr() as usize, o.as_ptr() as usize);
                par_for(pool, x.len(), &|a, b| {
                    
                    let (xs, os) = unsafe {
                        (std::slice::from_raw_parts_mut((xp as *mut f32).add(a), b - a),
                         std::slice::from_raw_parts((op as *const f32).add(a), b - a))
                    };
                    for i in 0..xs.len() {
                        xs[i] += os[i];
                    }
                });
            }
            {
                let (xp, hp) = (x.as_ptr() as usize, h.as_mut_ptr() as usize);
                par_for(pool, m, &|r0, r1| {
                    for i in r0..r1 {
                        
                        let (xr, hr) = unsafe {
                            (std::slice::from_raw_parts((xp as *const f32).add(i * n_embd), n_embd),
                             std::slice::from_raw_parts_mut((hp as *mut f32).add(i * n_embd), n_embd))
                        };
                        rmsnorm_into(xr, &layer.ffn_norm, eps, hr);
                    }
                });
            }
            matmul_dispatch(&layer.wg, &h, m, &mut gate, int_dots, igemm, pool);
            matmul_dispatch(&layer.wu, &h, m, &mut up, int_dots, igemm, pool);
            {
                let (gp, up_p) = (gate.as_mut_ptr() as usize, up.as_ptr() as usize);
                par_for(pool, gate.len(), &|a, b| {
                    
                    let (gs, us) = unsafe {
                        (std::slice::from_raw_parts_mut((gp as *mut f32).add(a), b - a),
                         std::slice::from_raw_parts((up_p as *const f32).add(a), b - a))
                    };
                    for i in 0..gs.len() {
                        gs[i] = silu(gs[i]) * us[i];
                    }
                });
            }
            matmul_dispatch(&layer.wd, &gate, m, &mut o, int_dots, igemm, pool);
            {
                let (xp, op) = (x.as_mut_ptr() as usize, o.as_ptr() as usize);
                par_for(pool, x.len(), &|a, b| {
                    
                    let (xs, os) = unsafe {
                        (std::slice::from_raw_parts_mut((xp as *mut f32).add(a), b - a),
                         std::slice::from_raw_parts((op as *const f32).add(a), b - a))
                    };
                    for i in 0..xs.len() {
                        xs[i] += os[i];
                    }
                });
            }
        }
        *pos = pos0 + m;
        PrefillOut { hidden: x, tokens: m, secs: t0.elapsed().as_secs_f64() }
    }

    pub fn output_nll(&self, hidden: &[f32], rows: usize, targets: &[u32]) -> (f64, usize) {
        let n_embd = self.cfg.n_embd;
        assert_eq!(hidden.len(), rows * n_embd, "output_nll: hidden must be rows x n_embd");
        assert_eq!(targets.len(), rows, "output_nll: one target per row");
        let outm = self.out.as_ref().unwrap_or(&self.embd);
        let vocab = self.cfg.vocab;
        if let Some(&t) = targets.iter().find(|&&t| t as usize >= vocab) {
            panic!("output_nll: target id {t} is outside the vocabulary ({vocab} ids)");
        }
        let mut hn = vec![0.0f32; rows * n_embd];
        for r in 0..rows {
            rmsnorm_into(&hidden[r * n_embd..(r + 1) * n_embd], &self.out_norm, self.cfg.eps, &mut hn[r * n_embd..(r + 1) * n_embd]);
        }
        
        const CHUNK: usize = 256;
        let mut c = vec![0.0f32; CHUNK.min(rows).max(1) * vocab];
        let mut total = 0.0f64;
        let mut r0 = 0;
        while r0 < rows {
            let nr = CHUNK.min(rows - r0);
            outm.matmul_into_pool(&hn[r0 * n_embd..(r0 + nr) * n_embd], nr, &mut c[..nr * vocab], &self.pool);
            for r in 0..nr {
                let lg = &c[r * vocab..(r + 1) * vocab];
                total += logsumexp(lg) - lg[targets[r0 + r] as usize] as f64;
            }
            r0 += nr;
        }
        (total, rows)
    }

    pub fn generate(&mut self, prompt: &str, max_new: usize, stop: &[u32]) -> GenResult {
        self.generate_opt(prompt, max_new, stop, true)
    }

    pub fn generate_ref(&mut self, prompt: &str, max_new: usize, stop: &[u32]) -> GenResult {
        self.generate_opt(prompt, max_new, stop, false)
    }

    fn generate_opt(&mut self, prompt: &str, max_new: usize, stop: &[u32], int_dots: bool) -> GenResult {
        let mut ids = self.tok.encode(prompt);
        if ids.is_empty() {
            return GenResult { text: String::new(), ids: Vec::new(), prefill_tokens: 0, prefill_s: 0.0, decode_tokens: 0, decode_s: 0.0 };
        }
        
        if ids.len() > self.max_ctx {
            ids.drain(..ids.len() - self.max_ctx);
        }
        self.reset();
        let t0 = Instant::now();
        let pf = self.prefill_opt(&ids, int_dots);
        let last = pf.hidden.len() - self.cfg.n_embd;
        let mut next = if int_dots {
            argmax(self.hidden_logits(&pf.hidden[last..]))
        } else {
            
            argmax(self.hidden_logits_ref(&pf.hidden[last..]))
        };
        let prefill_s = t0.elapsed().as_secs_f64();

        let mut out_ids: Vec<u32> = Vec::new();
        let mut pos = ids.len();
        let t1 = Instant::now();
        while out_ids.len() < max_new {
            
            if stop.contains(&next) {
                break;
            }
            out_ids.push(next);
            if out_ids.len() >= max_new {
                break;
            }
            if pos >= self.max_ctx {
                break;
            }
            next = if int_dots { argmax(self.forward(next, pos)) } else { argmax(self.forward_ref(next, pos)) };
            pos += 1;
        }
        let decode_s = t1.elapsed().as_secs_f64();
        let text = self.tok.decode(&out_ids);
        GenResult {
            text,
            ids: out_ids.clone(),
            prefill_tokens: ids.len(),
            prefill_s,
            decode_tokens: out_ids.len(),
            decode_s,
        }
    }

    pub fn perplexity(&mut self, text: &str, ctx: usize) -> PplResult {
        self.perplexity_with(text, ctx, false)
    }

    pub fn perplexity_with(&mut self, text: &str, ctx: usize, int_prefill: bool) -> PplResult {
        let saved = self.int_prefill;
        self.int_prefill = int_prefill;
        let r = self.perplexity_inner(text, ctx);
        self.int_prefill = saved;
        r
    }

    fn perplexity_inner(&mut self, text: &str, ctx: usize) -> PplResult {
        let ids = self.tok.encode(text);
        
        let ctx = ctx.min(self.max_ctx).min(ids.len()).max(1);
        if ids.len() < 3 || ctx < 3 {
            
            return PplResult { ppl: f64::NAN, mean_nll: f64::NAN, scored: 0, windows: 0, tokens: ids.len(), secs: 0.0 };
        }
        let first = ctx / 2;
        let mut total_nll = 0.0f64;
        let mut scored = 0usize;
        let mut windows = 0usize;
        let t0 = Instant::now();
        let mut start = 0usize;
        while start + ctx <= ids.len() {
            self.reset();
            let pf = self.prefill(&ids[start..start + ctx]);
            
            let tail = &pf.hidden[first * self.cfg.n_embd..(ctx - 1) * self.cfg.n_embd];
            let (nll, n) = self.output_nll(tail, ctx - 1 - first, &ids[start + first + 1..start + ctx]);
            total_nll += nll;
            scored += n;
            windows += 1;
            start += ctx;
        }
        let secs = t0.elapsed().as_secs_f64();
        let mean_nll = if scored > 0 { total_nll / scored as f64 } else { f64::NAN };
        PplResult { ppl: mean_nll.exp(), mean_nll, scored, windows, tokens: ids.len(), secs }
    }
}

fn count_q4(m: &Model) -> usize {
    let mut n = 0;
    for l in &m.layers {
        for t in [&l.wq, &l.wk, &l.wv, &l.wo, &l.wg, &l.wu, &l.wd] {
            if matches!(t, QTensor::Q4 { .. }) {
                n += 1;
            }
        }
    }
    if matches!(m.embd, QTensor::Q4 { .. }) {
        n += 1;
    }
    n
}

fn count_q8(m: &Model) -> usize {
    let mut n = 0;
    for l in &m.layers {
        for t in [&l.wq, &l.wk, &l.wv, &l.wo, &l.wg, &l.wu, &l.wd] {
            if matches!(t, QTensor::Q8 { .. }) {
                n += 1;
            }
        }
    }
    if matches!(m.embd, QTensor::Q8 { .. }) {
        n += 1;
    }
    if let Some(o) = &m.out
        && matches!(o, QTensor::Q8 { .. }) {
            n += 1;
        }
    n
}

pub struct PrefillOut {
    
    pub hidden: Vec<f32>,
    pub tokens: usize,
    pub secs: f64,
}

pub struct GenResult {
    pub text: String,
    pub ids: Vec<u32>,
    pub prefill_tokens: usize,
    pub prefill_s: f64,
    pub decode_tokens: usize,
    pub decode_s: f64,
}

pub struct PplResult {
    pub ppl: f64,
    pub mean_nll: f64,
    pub scored: usize,
    pub windows: usize,
    pub tokens: usize,
    pub secs: f64,
}

pub fn peak_rss_mb() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: f64 = rest.trim().split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
}

pub fn chatml_prompt(user: &str) -> String {
    format!("<|im_start|>user\n{user}<|im_end|>\n<|im_start|>assistant\n")
}

fn head_token_allowed(b: &[u8]) -> bool {
    let ok = |c: u32| {
        c < 0x80
            || (0xA0..=0xFF).contains(&c)
            || (0x600..=0x6FF).contains(&c)
            || (0x750..=0x77F).contains(&c)
            || (0x2000..=0x206F).contains(&c)
            || (0xFB50..=0xFDFF).contains(&c)
            || (0xFE70..=0xFEFF).contains(&c)
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c < 0x80 {
            i += 1;
        } else if (0x80..0xC0).contains(&c) {
            i += 1; 
        } else {
            let len = if c >= 0xF0 { return false } else if c >= 0xE0 { 3 } else if c >= 0xC2 { 2 } else { return false };
            if i + len > b.len() {
                
                return matches!(c, 0xC2 | 0xC3 | 0xD8..=0xDD | 0xE2 | 0xEF);
            }
            let cont_ok = b[i + 1..i + len].iter().all(|x| (0x80..0xC0).contains(x));
            if !cont_ok {
                return false;
            }
            let cp = if len == 2 {
                ((c as u32 & 0x1F) << 6) | (b[i + 1] as u32 & 0x3F)
            } else {
                ((c as u32 & 0x0F) << 12) | ((b[i + 1] as u32 & 0x3F) << 6) | (b[i + 2] as u32 & 0x3F)
            };
            if !ok(cp) {
                return false;
            }
            i += len;
        }
    }
    true
}
