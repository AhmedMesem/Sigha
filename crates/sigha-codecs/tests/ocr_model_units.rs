//! Unit coverage for the OCR model path.
//!
//! ocr/model.rs, q4.rs, quant.rs, vit.rs, tok.rs and vlimg.rs run a GGUF model
//! that nothing in this tree contains, so no test has ever called into them.
//! These are not end-to-end tests and do not pretend to be: each one pins one
//! function's contract on an input written out here, so a rewrite of that
//! function has something to disagree with.
//!
//! What they do not prove: that the model reads a page correctly. That needs a
//! committed model; until there is one, this is the coverage these files have.

use sigha_codecs::ocr::{f16, gguf, gemm, model, q4, quant};

#[test]
fn rmsnorm_scales_a_block_that_is_exactly_one_chunk() {
    let x = [1.0f32, 2.0, 3.0, 4.0];
    let w = [1.0f32, 1.0, 1.0, 1.0];
    let mut out = [0.0f32; 4];
    model::rmsnorm_into(&x, &w, 1e-6, &mut out);
    let mean_square = (1.0 + 4.0 + 9.0 + 16.0) / 4.0;
    let scale = 1.0 / (mean_square + 1e-6f64).sqrt();
    for (i, (&xi, &oi)) in x.iter().zip(out.iter()).enumerate() {
        let want = (xi as f64 * scale) as f32;
        assert!((oi - want).abs() <= 1e-6, "element {i}: got {oi}, want {want}");
    }
}

#[test]
fn rmsnorm_carries_the_elements_past_the_last_full_chunk() {
    // Five elements: one chunk of four and a remainder of one. The remainder
    // has to reach the sum of squares, or every element gets the wrong scale.
    let x = [1.0f32, 2.0, 3.0, 4.0, 5.0];
    let w = [1.0f32; 5];
    let mut out = [0.0f32; 5];
    model::rmsnorm_into(&x, &w, 0.0, &mut out);
    let mean_square: f64 = (1.0 + 4.0 + 9.0 + 16.0 + 25.0) / 5.0;
    let scale = 1.0 / mean_square.sqrt();
    for (i, (&xi, &oi)) in x.iter().zip(out.iter()).enumerate() {
        let want = (xi as f64 * scale) as f32;
        assert!((oi - want).abs() <= 1e-6, "element {i}: got {oi}, want {want}");
    }
}

#[test]
fn rmsnorm_applies_the_weight_after_the_scale() {
    let x = [2.0f32, 2.0, 2.0, 2.0];
    let w = [1.0f32, 2.0, 3.0, 4.0];
    let mut out = [0.0f32; 4];
    model::rmsnorm_into(&x, &w, 0.0, &mut out);
    // x is uniform, so the scale is 1/sqrt(4) = 0.5 and out is x * 0.5 * w.
    for (i, (&wi, &oi)) in w.iter().zip(out.iter()).enumerate() {
        let want = 2.0 * 0.5 * wi;
        assert!((oi - want).abs() <= 1e-6, "element {i}: got {oi}, want {want}");
    }
}

#[test]
fn xsum32_sums_each_block_of_thirty_two_separately() {
    let mut xq = q4::XQ8::new();
    xq.qs = (0..64).map(|i| i as i8).collect();
    xq.scales = vec![1.0f32; 2];
    let sums = quant::xsum32(&xq);
    assert_eq!(sums, vec![(0..32).sum::<i32>(), (32..64).sum::<i32>()]);
}

#[test]
fn q4_quantize_and_dequantize_stay_within_half_a_step() {
    let x: Vec<f32> = (0..32).map(|i| (i as f32 - 16.0) / 8.0).collect();
    let blocks = q4::quantize(&x);
    assert_eq!(blocks.len(), 1, "32 elements is one block");
    let step = blocks[0].scale_f32();
    let back = q4::dequantize(&blocks);
    assert_eq!(back.len(), x.len());
    for (i, (&xi, &bi)) in x.iter().zip(back.iter()).enumerate() {
        assert!((xi - bi).abs() <= step / 2.0 + 1e-6, "element {i}: {xi} came back as {bi}, step {step}");
    }
}

#[test]
fn from_gguf_reads_an_f32_payload_as_it_stands() {
    let values = [1.5f32, -2.25, 0.0, 8.0];
    let mut raw = Vec::new();
    for v in values {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    match quant::QTensor::from_gguf(gguf::GGML_TYPE_F32, &raw, 2, 2) {
        quant::QTensor::F32 { data, cols } => {
            assert_eq!(cols, 2);
            assert_eq!(data, values.to_vec());
        }
        _ => panic!("an F32 payload must become an F32 tensor"),
    }
}

#[test]
fn from_gguf_reads_a_q4_0_block_as_its_scale_and_sixteen_bytes() {
    let scale = f16::f16_from_f32(0.5);
    let mut raw = Vec::new();
    raw.extend_from_slice(&scale.to_le_bytes());
    let qs: [u8; 16] = [0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x0f, 0x1e, 0x2d, 0x3c, 0x4b, 0x5a, 0x69, 0x78];
    raw.extend_from_slice(&qs);
    match quant::QTensor::from_gguf(gguf::GGML_TYPE_Q4_0, &raw, 32, 1) {
        quant::QTensor::Q4 { blocks, cols, .. } => {
            assert_eq!(cols, 32);
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].qs, qs);
            assert!((blocks[0].scale_f32() - 0.5).abs() < 1e-3, "scale {}", blocks[0].scale_f32());
        }
        _ => panic!("a Q4_0 payload must become a Q4 tensor"),
    }
}

#[test]
fn from_gguf_reads_a_q8_0_block_as_its_scale_and_thirty_two_signed_bytes() {
    let scale = f16::f16_from_f32(0.25);
    let mut raw = Vec::new();
    raw.extend_from_slice(&scale.to_le_bytes());
    let qs: Vec<i8> = (0..32).map(|i| (i as i8) - 16).collect();
    for q in &qs {
        raw.push(*q as u8);
    }
    match quant::QTensor::from_gguf(gguf::GGML_TYPE_Q8_0, &raw, 32, 1) {
        quant::QTensor::Q8 { blocks, cols } => {
            assert_eq!(cols, 32);
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].qs.to_vec(), qs);
            assert!((blocks[0].scale_f32() - 0.25).abs() < 1e-3);
        }
        _ => panic!("a Q8_0 payload must become a Q8 tensor"),
    }
}

#[test]
fn the_naive_gemm_agrees_with_the_f64_reference() {
    let a = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
    let b = [7.0f32, 8.0, 9.0, 10.0, 11.0, 12.0];
    let mut c = [0.0f32; 4];
    gemm::sgemm_naive(&a, &b, &mut c, 2, 3, 2, 1);
    let r = gemm::reference_f64(&a, &b, 2, 3, 2);
    for (i, (&ci, &ri)) in c.iter().zip(r.iter()).enumerate() {
        assert!((ci - ri).abs() <= 1e-5, "element {i}: {ci} against {ri}");
    }
    assert_eq!(c[0], 1.0 * 7.0 + 2.0 * 9.0 + 3.0 * 11.0);
}
