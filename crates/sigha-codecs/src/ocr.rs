#![allow(unsafe_code)]
// The fast kernels here are AVX2/FMA/F16C intrinsics, which exist on x86_64 and
// nowhere else. Each of them is behind `cfg(sigha_simd)` (set in this crate's
// build.rs), and beside each is the scalar code that computes the same thing
// without an intrinsic. On a target that is not x86_64 only that scalar code is
// compiled, which is why this module builds on Apple Silicon: the vector path
// is not stubbed out, it is absent, and every dispatcher takes the scalar
// branch because `avx2_available()` is false there.

pub mod f16;
pub mod gemm;
pub mod gguf;
pub mod knobs;
pub mod model;
pub mod ocr;
pub mod pool;
pub mod q4;
pub mod quant;
pub mod tok;
pub mod vit;
pub mod vlimg;

pub fn avx2_available() -> bool {
    gemm::avx2_available()
}
