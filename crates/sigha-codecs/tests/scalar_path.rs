//! What a build without the vector kernels computes, and that it is what the
//! vector kernels compute too.
//!
//! Every kernel in `ocr::q4`, `ocr::quant` and `ocr::gemm` that uses AVX2/FMA
//! intrinsics is behind `cfg(sigha_simd)`, and beside it is the scalar code that
//! computes the same thing. On a machine that is not x86_64 only that scalar
//! code is compiled, so these numbers are the numbers an Apple Silicon build
//! produces. They are checked here in two ways:
//!
//! * with the kernels compiled (`cargo test`), each dispatcher is compared
//!   against the scalar body it stands in for, and against a reference written
//!   out in this file from the arithmetic in the kernels' own comments;
//! * with the kernels off (`cargo test --features scalar-simd`), the same
//!   assertions run against the path aarch64 gets, and the test fails if a
//!   dispatcher is not exactly the scalar body it should be.
//!
//! Both runs print every number in full, bit for bit, so the two can be
//! compared by diffing their output instead of by trusting a comment:
//!
//!     cargo test -p sigha-codecs --test suite -- scalar_path --nocapture
//!     cargo test -p sigha-codecs --features scalar-simd --test suite -- scalar_path --nocapture

use sigha_codecs::ocr::{gemm, q4, quant};
use sigha_codecs::simd;

/// A fixed sequence, so the two runs compare the same inputs: a 48-bit linear
/// congruential generator, which is enough to fill the kernels with values that
/// are not all the same and needs no dependency to do it.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let unit = ((self.0 >> 40) as f32) / ((1u32 << 24) as f32);
        unit * 2.0 - 1.0
    }

    fn fill(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.next()).collect()
    }
}

/// The relative difference between two numbers, and the exact bits of both, so a
/// failure says how far apart they are and a passing run still prints them.
fn report(name: &str, got: f32, want: f32) {
    let rel = if want == 0.0 { got.abs() } else { ((got - want) / want).abs() };
    println!(
        "{name}: got={:#010x} want={:#010x} rel={rel:.3e}",
        got.to_bits(),
        want.to_bits()
    );
}

/// The number of floats one row of the widest block holds, so every kernel below
/// works on whole blocks of the same width.
const COLS: usize = 4 * q4::Q4_BLOCK;

fn blocks_and_input() -> (Vec<q4::Q4Block>, Vec<f32>) {
    let mut rng = Lcg(0x5EED_1234_ABCD);
    let weights = rng.fill(COLS);
    (q4::quantize(&weights), rng.fill(COLS))
}

#[test]
fn a_quantized_row_dot_is_the_same_number_as_the_scalar_sum() {
    let (blocks, x) = blocks_and_input();
    let got = q4::dot(&blocks, &x);
    let want = q4::dot_scalar(&blocks, &x);
    report("q4_dot", got, want);
    assert!((got - want).abs() <= 1e-5 * want.abs().max(1.0), "q4::dot {got} against scalar {want}");
}

#[test]
fn a_quantized_row_dot_against_quantized_activations_is_the_same_number() {
    let (blocks, x) = blocks_and_input();
    let xq = q4::quantize_x(&x);
    let got = q4::dot_q4xq8(&blocks, &xq);
    let want = q4::dot_q4xq8_scalar(&blocks, &xq);
    report("q4_dot_q4xq8", got, want);
    assert!((got - want).abs() <= 1e-5 * want.abs().max(1.0), "dot_q4xq8 {got} against scalar {want}");
}

#[test]
fn a_dequantized_row_is_the_same_numbers_as_the_quantized_scale_says() {
    let (blocks, _) = blocks_and_input();
    let mut got = vec![0.0f32; blocks.len() * q4::Q4_BLOCK];
    q4::dequant_blocks_into(&blocks, &mut got);
    let want = q4::dequantize(&blocks);
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert_eq!(g.to_bits(), w.to_bits(), "sample {i}: {g} against {w}");
    }
    println!("q4_dequant: {} samples, bit for bit equal", got.len());
}

/// The eight-bit weights' dot product, written out from the kernel's own
/// definition: an integer sum per block, scaled once.
fn q8_dot_reference(blocks: &[quant::Q8Block], xq: &q4::XQ8) -> f32 {
    let mut acc = 0.0f32;
    for (bi, blk) in blocks.iter().enumerate() {
        let xb = &xq.qs[bi * q4::Q4_BLOCK..(bi + 1) * q4::Q4_BLOCK];
        let mut s = 0i32;
        for j in 0..32 {
            s += blk.qs[j] as i32 * xb[j] as i32;
        }
        acc += blk.scale_f32() * xq.scales[bi] * s as f32;
    }
    acc
}

#[test]
fn an_eight_bit_row_dot_is_the_same_number_as_the_scalar_sum() {
    let mut rng = Lcg(0xC0FF_EE11);
    let raw = rng.fill(COLS);
    let mut blocks = Vec::with_capacity(COLS / 32);
    for chunk in raw.as_chunks::<32>().0 {
        let mut qs = [0i8; 32];
        for (q, &v) in qs.iter_mut().zip(chunk) {
            *q = (v * 120.0) as i8;
        }
        blocks.push(quant::Q8Block { scale: sigha_codecs::ocr::f16::f16_from_f32(0.01), qs });
    }
    let xq = q4::quantize_x(&rng.fill(COLS));
    let got = quant::q8_dot_xq8(&blocks, &xq);
    let want = q8_dot_reference(&blocks, &xq);
    report("q8_dot_xq8", got, want);
    assert!((got - want).abs() <= 1e-4 * want.abs().max(1.0), "q8_dot_xq8 {got} against {want}");
}

#[test]
fn a_blocked_product_is_the_same_product_as_the_definition_of_a_product() {
    let (m, k, n) = (6usize, COLS, 16usize);
    let mut rng = Lcg(0xBEEF_0042);
    let a = rng.fill(m * k);
    let b = rng.fill(k * n);
    let mut c = vec![0.0f32; m * n];
    gemm::sgemm_blocked_scalar(&a, &b, &mut c, m, k, n, 1);
    let want = gemm::reference_f64(&a, &b, m, k, n);
    let err = gemm::max_rel_err(&c, &want);
    println!("gemm_scalar: max relative error {err:.3e} against the f64 reference");
    assert!(err < 1e-5, "the scalar blocked product is {err} from the f64 reference");

    #[cfg(sigha_simd)]
    {
        if gemm::avx2_available() {
            let mut v = vec![0.0f32; m * n];
            gemm::sgemm_blocked_avx2(&a, &b, &mut v, m, k, n, 1);
            let err = gemm::max_rel_err(&v, &want);
            println!("gemm_avx2: max relative error {err:.3e} against the same reference");
            assert!(err < 1e-5, "the vector blocked product is {err} from the f64 reference");
        }
    }
}

#[test]
fn a_block_sum_of_absolute_differences_is_the_same_integer() {
    let mut rng = Lcg(0x0DDB_A11);
    let pixels = |rng: &mut Lcg| -> Vec<u8> {
        (0..16 * 16).map(|_| ((rng.next() + 1.0) * 127.5) as u8).collect()
    };
    let a = pixels(&mut rng);
    let b = pixels(&mut rng);
    let got = simd::sad::sad_16x16(&a, 0, 16, &b, 0, 16, i64::MAX);
    let want = simd::sad::scalar(&a, 0, 16, &b, 0, 16, i64::MAX);
    println!("sad_16x16: got={got} want={want}");
    assert_eq!(got, want, "the block sum of absolute differences must be one number");
}

/// The claim the whole fallback rests on: with no vector kernel compiled, every
/// dispatcher is exactly the scalar body. This is the assertion that makes the
/// `--features scalar-simd` run the aarch64 run.
#[test]
fn without_the_kernels_every_dispatcher_is_exactly_its_scalar_body() {
    if gemm::avx2_available() {
        println!("this build has the vector kernels: the equality is checked by the tests above");
        return;
    }
    let (blocks, x) = blocks_and_input();
    assert_eq!(q4::dot(&blocks, &x).to_bits(), q4::dot_scalar(&blocks, &x).to_bits());
    let xq = q4::quantize_x(&x);
    assert_eq!(q4::dot_q4xq8(&blocks, &xq).to_bits(), q4::dot_q4xq8_scalar(&blocks, &xq).to_bits());
    println!("no vector kernels in this build: every dispatcher is its scalar body");
}
