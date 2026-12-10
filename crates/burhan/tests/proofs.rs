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
    let a = assume(Prop::Le(Expr::var("x"), Expr::lit(5)));
    let b = lit_le(6, 9).unwrap();
    assert_eq!(trans(&a, &b).unwrap_err(), Error::Mismatch("trans: the middle terms differ"));
}

#[test]
fn certificate_rejects_missing_wrong_and_hypothesis_leaking_proofs() {
    let (pre, proofs, expr) = prove_double_plus_one(K).unwrap();
    // missing node
    assert!(matches!(certify_no_overflow(&expr, &pre, &proofs[..1]), Err(CertError::Missing(_))));
    // proof of a weaker claim (<= 2K instead of <= MAX)
    let weak = {
        let x = Expr::var("x");
        let h = assume(pre[0].clone());
        trans(&mul_le_left(&h, &Expr::lit(2)).unwrap(), &le_of_eq(&eval_lit(Op::Mul, 2, K).unwrap()).unwrap()).unwrap()
            .clone_with(&x)
    };
    assert!(matches!(certify_no_overflow(&expr, &pre, &[weak, proofs[1].clone()]), Err(CertError::WrongClaim(_) | CertError::Missing(_))));
    // proofs resting on a hypothesis that the stated precondition does not give
    assert!(matches!(certify_no_overflow(&expr, &[], &proofs), Err(CertError::ExtraHyp(_))));
}

trait Same { fn clone_with(self, _x: &Expr) -> Self; }
impl Same for Thm { fn clone_with(self, _x: &Expr) -> Thm { self } }

#[test]
fn unproved_function_is_not_certified() {
    // x*x + 1 has no bound proof under x <= K: no theorem exists, certificate refuses
    let x = Expr::var("x");
    let e = x.clone() * x + Expr::lit(1);
    let (pre, proofs, _) = prove_double_plus_one(K).unwrap();
    assert!(certify_no_overflow(&e, &pre, &proofs).is_err());
    assert_eq!(eval_u64(&e, &HashMap::from([("x".into(), K as u64)])), None); // and it really overflows
}
