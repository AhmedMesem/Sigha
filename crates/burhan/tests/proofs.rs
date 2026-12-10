use burhan::kernel::*;
use burhan::machine::*;
use std::collections::HashMap;

const K: u128 = (1u128 << 63) - 1;

#[test]
fn accepts_the_true_bound_and_binds_to_the_real_function() {
    let (pre, proofs, expr) = prove_double_plus_one(K).expect("kernel accepts every step");
    // the Expr is what the generic source produces, not a second hand-written copy
    assert_eq!(expr, double_plus_one(Expr::var("x")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    // semantic check of the binding at the edge and a sweep: u64 eval == math eval == real fn
    let mut xs: Vec<u64> = vec![0, 1, 2, u64::MAX / 4, K as u64 - 1, K as u64];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..10_000 { s ^= s << 13; s ^= s >> 7; s ^= s << 17; xs.push(s % (K as u64 + 1)); }
    for x in xs {
        let m = eval_math(&expr, &HashMap::from([("x".into(), x as u128)])).unwrap();
        let u = eval_u64(&expr, &HashMap::from([("x".into(), x)])).expect("no overflow under pre");
        assert_eq!(m, u as u128);
        assert_eq!(u, double_plus_one::<u64>(x));
        assert_eq!(m, 2 * x as u128 + 1);
    }
    // the bound is tight: just outside the precondition the machine does overflow
    assert_eq!(eval_u64(&expr, &HashMap::from([("x".into(), K as u64 + 1)])), None);
}

#[test]
fn rejects_a_bound_one_too_large() {
    // x <= 2^63 : 2*2^63+1 = 2^64+1 > MAX, so lit_le (a kernel rule) refuses
    assert!(prove_double_plus_one(K + 1).is_err());
}

#[test]
fn rejects_a_forged_numeral() {
    // the kernel computes numerals itself; there is no way to claim 2*5 = 11
    let t = eval_lit(Op::Mul, 2, 5).unwrap();
    assert_eq!(*t.concl(), Prop::Eq(Expr::lit(2) * Expr::lit(5), Expr::lit(10)));
    assert!(eval_lit(Op::Mul, u128::MAX, 2).is_err());
}

#[test]
fn rejects_a_broken_transitivity_chain() {
    let a = assume(Prop::Eq(Expr::var("x"), Expr::lit(5)));
    let b = eval_lit(Op::Add, 6, 3).unwrap();
    assert_eq!(trans(&a, &b).unwrap_err(), Error::Mismatch("trans: the middle terms differ"));
}

#[test]
fn certificate_rejects_missing_wrong_and_hypothesis_leaking_proofs() {
    let (pre, proofs, expr) = prove_double_plus_one(K).unwrap();
    // missing node
    assert!(matches!(certify_no_overflow(&expr, &pre, &proofs[..1]), Err(CertError::Missing(_))));
    // proof of a weaker claim (<= 2K instead of <= MAX), shaped like the node
    let weak = {
        let h = assume(pre[0].clone());
        let s = burhan::order::mul_le_left(&h, &Expr::lit(2)).unwrap();
        burhan::order::le_congr_right(&s, &eval_lit(Op::Mul, 2, K).unwrap()).unwrap()
    };
    assert!(matches!(certify_no_overflow(&expr, &pre, &[weak, proofs[1].clone()]), Err(CertError::WrongClaim(_) | CertError::Missing(_))));
    // proofs resting on a hypothesis that the stated precondition does not give
    assert!(matches!(certify_no_overflow(&expr, &[], &proofs), Err(CertError::ExtraHyp(_))));
}

#[test]
fn unproved_function_is_not_certified() {
    // x*x + 1 has no bound proof under x <= K: no theorem exists, certificate refuses
    let x = Expr::var("x");
    let e = x.clone() * x + Expr::lit(1);
    let (pre, proofs, _) = prove_double_plus_one(K).unwrap();
    assert!(certify_no_overflow(&e, &pre, &proofs).is_err());
    assert_eq!(eval_u64(&e, &HashMap::from([("x".into(), K as u64)])), None); // and it really overflows
}

#[test]
fn the_byte_count_the_kernel_proves_is_the_one_the_tree_calls() {
    // The certificate is about the real function, not a copy of its shape: the
    // term the kernel checked and `sigha_base::pixels::rgba_bytes` are compared here.
    let (pre, proofs, expr) = prove_rgba_bytes().expect("kernel accepts every step");
    assert_eq!(expr, rgba_bytes(Expr::var("w"), Expr::var("h")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    let mut hs: Vec<(u32, u32)> =
        vec![(0, 0), (1, 1), (1, 4), (8192, 8192), (8000, 8000), (u32::MAX, 2), (u32::MAX, u32::MAX)];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..2000 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        hs.push(((s >> 32) as u32, s as u32));
    }
    for (w, h) in hs {
        let real = sigha_base::pixels::rgba_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 4);
        }
    }
    // the budget the third hypothesis names is the one check_pixels enforces
    assert_eq!(sigha_base::pixels::MAX_PIXELS * 4, 320_000_000);
}

#[test]
fn the_rgb_render_count_the_kernel_proves_is_the_one_the_tree_calls() {
    let (pre, proofs, expr) = prove_render_rgb_bytes().expect("kernel accepts every step");
    assert_eq!(expr, render_rgb_bytes(Expr::var("w"), Expr::var("h")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    // the budget the third hypothesis names is the one pdf_raster enforces
    assert_eq!(sigha_base::pixels::MAX_RENDER_BYTES, 1 << 30);
    let mut hs: Vec<(u32, u32)> =
        vec![(0, 0), (1, 1), (8192, 8192), (18919, 18919), (65536, 65536), (u32::MAX, u32::MAX)];
    let mut s = 0x2545F4914F6CDD1Du64;
    for _ in 0..2000 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        hs.push(((s >> 32) as u32, s as u32));
    }
    for (w, h) in hs {
        let real = sigha_base::pixels::render_rgb_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 3);
        }
    }
    // 8192 x 8192 fits the page budget, 65536 x 65536 does not
    assert!(sigha_base::pixels::rgb_fits_render_budget(8192, 8192));
    assert!(!sigha_base::pixels::rgb_fits_render_budget(65536, 65536));
}
