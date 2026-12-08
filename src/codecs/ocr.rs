




















#![allow(unsafe_code)]
#[cfg(not(target_arch = "x86_64"))]
compile_error!("sigha-ocr targets x86_64 only: the fast kernels are AVX2/FMA intrinsics.");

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
