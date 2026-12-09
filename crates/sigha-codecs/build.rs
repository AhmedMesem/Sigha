// Whether this build compiles the x86_64 vector kernels.
//
// Every kernel in `src/ocr` and `src/simd` that uses AVX2/FMA/F16C intrinsics
// is behind `cfg(sigha_simd)`, and so is every place that calls one. Beside
// each kernel is the scalar code that produces the same result without any
// intrinsic, and on a target that is not x86_64 that scalar code is the only
// code that exists: nothing here has to be stubbed out, and the crate builds
// for aarch64 and anywhere else.
//
// The decision is made in one place rather than repeated as
// `cfg(target_arch = "x86_64")` at every kernel, because the second half of it
// is the `scalar-simd` feature: with that feature on, an x86_64 build compiles
// the scalar path too, which is the only way the fallback can be run and
// compared against the kernels it replaces on the machine that has both.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(sigha_simd)");
    println!("cargo:rerun-if-changed=build.rs");
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let scalar = std::env::var_os("CARGO_FEATURE_SCALAR_SIMD").is_some();
    if arch == "x86_64" && !scalar {
        println!("cargo:rustc-cfg=sigha_simd");
    }
}
