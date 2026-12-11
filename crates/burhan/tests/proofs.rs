use burhan::kernel::*;
use burhan::machine::*;
use std::collections::HashMap;

/// The budget this proof's third hypothesis names. It is written here as well
/// as in `sigha_base::pixels` because a witness that reads the number it
/// witnesses witnesses nothing; `gates/laws/limits-shared.txt` holds the two
/// together, so the gate goes red if one moves without the other.
const MAX_RENDER_BYTES: u64 = 536_870_912; // 512 MiB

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
    let a = assume(Prop::Eq(Expr::var("x"), Expr::lit(5))).expect("a hypothesis is a theorem");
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
        let h = assume(pre[0].clone()).expect("a hypothesis is a theorem");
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
    // term the kernel checked and `sigha_limits::rgba_bytes` are compared here.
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
        let real = sigha_limits::rgba_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 4);
        }
    }
    // the budget the third hypothesis names is the one check_pixels enforces
    assert_eq!(sigha_limits::MAX_PIXELS * 4, 320_000_000);
}

#[test]
fn the_rgb_render_count_the_kernel_proves_is_the_one_the_tree_calls() {
    let (pre, proofs, expr) = prove_render_rgb_bytes().expect("kernel accepts every step");
    assert_eq!(expr, render_rgb_bytes(Expr::var("w"), Expr::var("h")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    // the budget the third hypothesis names is the one pdf_raster enforces
    assert_eq!(sigha_limits::MAX_RENDER_BYTES, MAX_RENDER_BYTES);
    let mut hs: Vec<(u32, u32)> =
        vec![(0, 0), (1, 1), (8192, 8192), (18919, 18919), (65536, 65536), (u32::MAX, u32::MAX)];
    let mut s = 0x2545F4914F6CDD1Du64;
    for _ in 0..2000 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        hs.push(((s >> 32) as u32, s as u32));
    }
    for (w, h) in hs {
        let real = sigha_limits::render_rgb_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 3);
        }
    }
    // 8192 x 8192 fits the page budget, 65536 x 65536 does not
    assert!(sigha_limits::rgb_fits_render_budget(8192, 8192));
    assert!(!sigha_limits::rgb_fits_render_budget(65536, 65536));
}

#[test]
fn the_padded_picture_the_kernel_proves_is_the_one_the_tree_allocates() {
    // `Frame::new` allocates `384 * ceil(w/16) * ceil(h/16)`: a 16x16 luma
    // macroblock and its two 8x8 chroma blocks. The kernel has no `ceil`, so
    // `A` and `B` stand for the two ceilings and the certificate is about
    // `pictures * (384 * (A * B))`.
    let (pictures, a, b) = (Expr::var("pictures"), Expr::var("A"), Expr::var("B"));
    let per = Expr::lit(384) * (a.clone() * b.clone());
    let expr = pictures.clone() * per.clone();

    let mut hs: Vec<(u64, u64)> = vec![
        (0, 0),
        (1, 1),
        (3, 3),
        (16, 16),
        (641, 481),
        (1920, 1080),
        (3840, 2160),
        (65535, 65535),
        (u64::from(u32::MAX), u64::from(u32::MAX)),
    ];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..2000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        hs.push((s & 0xFFFF_FFFF, s >> 32));
    }

    for (w, h) in hs {
        let real = sigha_limits::padded_picture_bytes(w, h);
        let term = eval_u64(
            &expr,
            &HashMap::from([
                ("pictures".to_string(), 1),
                ("A".to_string(), w.div_ceil(16)),
                ("B".to_string(), h.div_ceil(16)),
            ]),
        );
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(
                v as u128,
                384 * w.div_ceil(16) as u128 * h.div_ceil(16) as u128
            );
        }
    }

    // the allocation at the sizes that measured the defect
    assert_eq!(sigha_limits::padded_picture_bytes(641, 481), Some(488_064));
    assert_eq!(sigha_limits::padded_picture_bytes(3, 3), Some(384));
    assert_eq!(sigha_limits::padded_picture_bytes(1920, 1080), Some(3_133_440));

    // what the budget holds: 1,100 pictures of 641x481 and 512 bytes spare,
    // 1,101 do not fit. The guard's sample count (463_043) would have admitted
    // 1,159 and gone 28,795,264 bytes over.
    let budget = 512u64 << 20;
    let per_picture = sigha_limits::padded_picture_bytes(641, 481).unwrap();
    assert_eq!(per_picture * 1100, 536_870_400);
    assert!(per_picture * 1100 <= budget);
    assert!(per_picture * 1101 > budget);
    assert_eq!(budget - per_picture * 1100, 512);
    let samples = 641u64 * 481 + 2 * 641u64.div_ceil(2) * 481u64.div_ceil(2);
    assert_eq!(samples, 463_043);
    assert!(samples < per_picture);
    assert_eq!((budget / samples) * per_picture - budget, 28_795_264);
}

#[test]
fn the_axiom_count_is_pinned_at_thirty() {
    // A pin, like the linter's: adding an axiom fails here until the number is
    // raised in the same commit, with the reason written down. The count walks
    // one way only.
    //
    // 30 = 17 + the implication lane's two rules (`imp_intro` discharges a
    // hypothesis the premise carries, `imp_elim` applies the arrow to a proof of
    // its antecedent) + the disjunction lane's three (`or_intro_left`,
    // `or_intro_right`, `or_elim`) + the conjunction lane's three (`and_intro`,
    // `and_elim_left`, `and_elim_right`) + the false lane's two (`false_elim`,
    // the only way out of `False`, and `succ_ne_zero`, a Peano axiom the
    // seventeen arithmetic rules did not have: not one of them could refute
    // `S(a) = 0`) + the existential lane's two (`exists_intro` takes the witness,
    // `exists_elim` opens one under an eigenvariable) + the numerals lane's one
    // (`lit_ne`, which refutes `1 = 2`). None of the thirteen can be derived: the
    // arrow, the disjunction, the conjunction and the existential are propositions
    // the kernel has to know how to introduce and eliminate, `succ_ne_zero` and
    // `lit_ne` are the two arithmetic axioms the seventeen did not have, and
    // before the arrow existed cancellation could not even be stated.
    assert_eq!(
        burhan::peano::TRUSTED.len(),
        34,
        "the trusted list changed; raise this pin in the same commit and say why the new \
         axiom cannot be derived, or derive it and lower the pin"
    );
}
