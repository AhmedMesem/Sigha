

/// The gif writer refuses a side over `MAX_SIDE` and then writes both sides
/// The field-width lemma is one proof and the widths are instances of it: the
/// The second writer, bound the same way and independently: `avc1_entry` writes
/// The third writer, same bound, its own guard: `mpegts_mux` refuses an audio
/// The other guard shape: `mp4_write` does not refuse a duration over `u32::MAX`,
/// The third guard shape: `mvhd_box` does not clamp and does not refuse, it moves
/// The length rule at a field, at the two places `tls.rs` states a bound on a
/// A nonzero factor cancels: at `2`, `2` and `3` the theorem reads
/// `2*S(3) = 2*S(3) -> 2 = 2`, and the kernel takes it.
#[test]
fn a_nonzero_factor_cancels() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_cancel().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "the theorem is unconditional");
    let at = |x: u128, y: u128, m: u128| -> Result<Thm, Error> {
        let t = all_elim(&t, &Expr::lit(x))?;
        let t = all_elim(&t, &Expr::lit(y))?;
        all_elim(&t, &Expr::lit(m))
    };
    let inst = at(2, 2, 3).expect("the conclusion instantiates");
    let sm = Expr::Succ(Box::new(Expr::lit(3)));
    assert_eq!(
        *inst.concl(),
        Prop::Imp(
            Box::new(Prop::Eq(Expr::lit(2) * sm.clone(), Expr::lit(2) * sm.clone())),
            Box::new(Prop::Eq(Expr::lit(2), Expr::lit(2))),
        ),
        "a*S(m) = b*S(m) -> a = b"
    );
    let same = refl(&(Expr::lit(2) * sm)).expect("refl");
    let done = imp_elim(&inst, &same).expect("the kernel applies the arrow");
    assert_eq!(*done.concl(), Prop::Eq(Expr::lit(2), Expr::lit(2)));
    assert!(done.hyps().is_empty());
    println!("{}", t.measure_line());
}

/// A nonzero factor tells products apart: `1 = 2` is refused, so
/// `1*S(0) = 2*S(0)` is refused.
#[test]
fn a_nonzero_factor_tells_products_apart() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_distinct().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let t = all_elim(&t, &Expr::lit(1)).expect("a");
    let t = all_elim(&t, &Expr::lit(2)).expect("b");
    let t = all_elim(&t, &Expr::lit(0)).expect("m");

    let one_is_two = Prop::Eq(Expr::lit(1), Expr::lit(2));
    let refused = {
        let h = assume(one_is_two.clone()).expect("assume");
        let f = lit_ne(&h).expect("1 is not 2");
        imp_intro(&one_is_two, &f).expect("discharge")
    };
    let products = imp_elim(&t, &refused).expect("the premise is what the arrow wants");
    let s0 = Expr::Succ(Box::new(Expr::lit(0)));
    let h = assume(Prop::Eq(Expr::lit(1) * s0.clone(), Expr::lit(2) * s0.clone()))
        .expect("assume");
    let absurd = imp_elim(&products, &h).expect("the products are refused");
    assert_eq!(*absurd.concl(), Prop::False, "the conclusion is False");
    assert_eq!(absurd.hyps().len(), 1, "only the assumed product equation is left");
    println!("{}", t.measure_line());
}

/// The same cancellation on the left factor: `S(1)*2 = S(1)*3 -> 2 = 3`.
#[test]
fn a_nonzero_left_factor_cancels() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_injective().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let t = all_elim(&t, &Expr::lit(2)).expect("a");
    let t = all_elim(&t, &Expr::lit(3)).expect("b");
    let t = all_elim(&t, &Expr::lit(1)).expect("m");
    let s1 = Expr::Succ(Box::new(Expr::lit(1)));
    assert_eq!(
        *t.concl(),
        Prop::Imp(
            Box::new(Prop::Eq(s1.clone() * Expr::lit(2), s1 * Expr::lit(3))),
            Box::new(Prop::Eq(Expr::lit(2), Expr::lit(3))),
        ),
        "S(m)*a = S(m)*b -> a = b"
    );
    println!("{}", t.measure_line());
}

/// Dividing by one keeps the number: `DivMod(a, S(0), a, 0, 0)`.
#[test]
fn dividing_by_one_keeps_the_number() {
    use burhan::kernel::*;
    let t = burhan::divmod::divmod_identity().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses: both equations are the kernel's own");
    let a = Expr::var("a");
    let want = Prop::All(
        "a".into(),
        Box::new(Prop::DivMod(
            a.clone(),
            Expr::Succ(Box::new(Expr::lit(0))),
            a,
            Expr::lit(0),
            Expr::lit(0),
        )),
    );
    assert_eq!(*t.concl(), want, "quotient a, remainder 0, no room left");
    // and the whole report rebuilds it, which is the check that matters
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("divmod_identity:"), "report names divmod_identity");
    println!("{}", t.measure_line());
}

/// Division is total: every dividend, every nonzero divisor, a quotient, a
/// remainder and the room it leaves.
#[test]
fn division_is_total() {
    use burhan::kernel::*;
    let t = burhan::divmod::divmod_total().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses: nothing about division is assumed");
    let a = Expr::var("a");
    let dm = Prop::DivMod(
        a.clone(),
        Expr::Succ(Box::new(Expr::var("m"))),
        Expr::var("q"),
        Expr::var("r"),
        Expr::var("w"),
    );
    let body = Prop::Exists(
        "w".into(),
        Box::new(Prop::Exists(
            "r".into(),
            Box::new(Prop::Exists("q".into(), Box::new(dm))),
        )),
    );
    let want = Prop::All("m".into(), Box::new(Prop::All("a".into(), Box::new(body))));
    assert_eq!(*t.concl(), want, "forall m. forall a. exists q r w. DivMod(a, S(m), q, r, w)");
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("divmod_total:"), "report names divmod_total");
    println!("{}", t.measure_line());
}
/// `(2^3)^2 = 2^(3*2)`: the association is a composition of relations.
#[test]
fn a_power_of_a_power_multiplies_the_exponents() {
    use burhan::kernel::*;
    let three = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))))));
    let two = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))));
    let t = burhan::pow::pow_associative().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let t = all_elim(&t, &Expr::lit(2)).expect("a");
    let t = all_elim(&t, &three).expect("m");
    let t = all_elim(&t, &Expr::lit(8)).expect("b");
    let t = all_elim(&t, &two).expect("n");
    let t = all_elim(&t, &Expr::lit(64)).expect("c");
    let inner = burhan::pow::pow_at(2, 3).expect("2^3 = 8");
    let outer = burhan::pow::pow_at(8, 2).expect("8^2 = 64");
    let done = imp_elim(&imp_elim(&t, &inner).expect("the inner power"), &outer)
        .expect("the outer power");
    assert_eq!(
        *done.concl(),
        Prop::Pow(Expr::lit(2), three * two, Expr::lit(64)),
        "Pow(2, 3*2, 64)"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_associative:"), "report names pow_associative");
    println!("{}", t.measure_line());
}

/// A power of a base at least one grows with its exponent.
#[test]
fn a_power_grows_with_its_exponent() {
    use burhan::kernel::*;
    let t = burhan::pow::pow_monotone().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let zero = Expr::lit(0);
    let one = Expr::Succ(Box::new(zero.clone()));
    let two = Expr::Succ(Box::new(one.clone()));
    let three = Expr::Succ(Box::new(two.clone()));
    let t = all_elim(&t, &one).expect("j, so the base is S(1) = 2");
    let t = all_elim(&t, &two).expect("m");
    let t = all_elim(&t, &one).expect("k, since 2 + 1 is 3");
    let t = all_elim(&t, &three).expect("n");
    let t = all_elim(&t, &Expr::lit(4)).expect("b, since 2^2 = 4");
    let t = all_elim(&t, &Expr::lit(8)).expect("c, since 2^3 = 8");
    let rest = Prop::Imp(
        Box::new(Prop::Pow(
            Expr::Succ(Box::new(one.clone())),
            two.clone(),
            Expr::lit(4),
        )),
        Box::new(Prop::Imp(
            Box::new(Prop::Pow(
                Expr::Succ(Box::new(one)),
                three.clone(),
                Expr::lit(8),
            )),
            Box::new(Prop::Exists(
                "w".into(),
                Box::new(Prop::Le(Expr::lit(4), Expr::lit(8), Expr::var("w"))),
            )),
        )),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(Prop::Le(two, three, Expr::Succ(Box::new(zero)))), Box::new(rest)),
        "2 <= 3 gives 2^2 <= 2^3, with the witness carried"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_monotone:"), "report names pow_monotone");
    println!("{}", t.measure_line());
}

/// Every power has a value, and `pow_unique` says it has only one.
#[test]
fn every_power_has_a_value() {
    use burhan::kernel::*;
    let t = burhan::pow::pow_total().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let a = Expr::var("a");
    let want = Prop::All(
        "a".into(),
        Box::new(Prop::All(
            "b".into(),
            Box::new(Prop::Exists(
                "c".into(),
                Box::new(Prop::Pow(a, Expr::var("b"), Expr::var("c"))),
            )),
        )),
    );
    assert_eq!(*t.concl(), want, "forall a b. exists c. Pow(a, b, c)");
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_total:"), "report names pow_total");
    println!("{}", t.measure_line());
}
/// A positive step changes the number: `a + S(k)` is never `a`.
/// Distribution on the right, `(a + b) * c = a * c + b * c`, is the left form
/// read through `mul_comm`. The test states the conclusion it must have: the
/// proof is four steps and none of them is an induction.
#[test]
fn distrib_right_states_the_right_distribution() {
    use burhan::kernel::*;
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let t = burhan::peano::distrib_right().expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::Eq(
            (a.clone() + b.clone()) * c.clone(),
            a * c.clone() + b * c
        ),
        "the claim is: (a + b) * c = a * c + b * c"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
    println!("{}", t.measure_line());
}

/// The sum of two integers does not depend on the order they are written in.
/// An integer is the pair `(x, y)` for `x - y` and the sum adds the sides, so
/// the claim is that `(a + c, b + d)` and `(c + a, d + b)` are one integer.
#[test]
fn integer_addition_does_not_depend_on_the_order() {
    use burhan::kernel::*;
    let (a, b, c, d) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("d"));
    let t = burhan::z::z_add_comm(&a, &b, &c, &d).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::ZEq(
            a.clone() + c.clone(),
            b.clone() + d.clone(),
            c.clone() + a.clone(),
            d.clone() + b.clone()
        ),
        "the claim is: (a + c, b + d) and (c + a, d + b) are the same integer"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
    println!("{}", t.measure_line());
}

/// Adding three integers does not depend on how the sum is bracketed: the two
/// bracketings are the same integer when both sides of the equation `z_intro`
/// asks for are the same natural number.
#[test]
fn integer_addition_does_not_depend_on_the_bracketing() {
    use burhan::kernel::*;
    let (a, b, c, d, e, f) = (
        Expr::var("a"), Expr::var("b"), Expr::var("c"),
        Expr::var("d"), Expr::var("e"), Expr::var("f"),
    );
    let t = burhan::z::z_add_assoc(&a, &b, &c, &d, &e, &f).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::ZEq(
            (a.clone() + c.clone()) + e.clone(),
            (b.clone() + d.clone()) + f.clone(),
            a.clone() + (c.clone() + e.clone()),
            b.clone() + (d.clone() + f.clone())
        ),
        "the claim is: ((a+c)+e, (b+d)+f) and (a+(c+e), b+(d+f)) are one integer"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
    println!("{}", t.measure_line());
}

/// The same term can be cancelled on the right of an inequality: if
/// `a + c <= b + c` then `a <= b`. The proof is `+`'s own laws plus
/// `add_cancel_at`; no lemma was needed beyond what the tree already proves.
#[test]
fn a_term_cancels_on_the_right_of_an_inequality() {
    use burhan::kernel::*;
    let (a, b, c, j) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("j"));
    let t = burhan::order::le_cancel_right(&a, &b, &c, &j).expect("the kernel accepts every step");
    let hyp = Prop::Le(a.clone() + c.clone(), b.clone() + c.clone(), j.clone());
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::Le(a.clone(), b.clone(), j.clone()))),
        "the claim is: (a + c <= b + c) -> (a <= b), with the same witness"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
    println!("{}", t.measure_line());
}

/// The first power of a base is the base: `Pow(a, 1, a)`. `pow_zero` and
/// `pow_succ` with the product `1 * a`, which is `a` by commutativity and
/// `mul_one`; the exponent is a numeral, so nothing is inducted.
#[test]
fn the_first_power_of_a_base_is_the_base() {
    use burhan::kernel::*;
    let a = Expr::var("a");
    let t = burhan::pow::pow_identity(&a).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::Pow(a.clone(), Expr::Succ(Box::new(Expr::lit(0))), a.clone()),
        "the claim is: a ^ 1 = a"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
    println!("{}", t.measure_line());
}

/// Adding one is not adding nothing: `a + 1 = a + 0` is false. The proof
/// commutes both sides, cancels the `a`, and hands `1 = 0` to `succ_ne_zero`.
#[test]
fn adding_one_is_not_adding_nothing() {
    use burhan::kernel::*;
    let a = Expr::var("a");
    let t = burhan::peano::add_distinct(&a).expect("the kernel accepts every step");
    let hyp = Prop::Eq(
        a.clone() + Expr::Succ(Box::new(Expr::lit(0))),
        a.clone() + Expr::lit(0),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::False)),
        "the claim is: (a + 1 = a + 0) -> False"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
    println!("{}", t.measure_line());
}

/// An integer cancels out of a sum: if `(a, b) + (c, d)` equals
/// `(e, f) + (c, d)` then `(a, b)` equals `(e, f)`. The proof interchanges each
/// side with `add4_at` and drops the common sum with `add_cancel_at`.
#[test]
fn an_integer_cancels_out_of_a_sum() {
    use burhan::kernel::*;
    let (a, b, c, d, e, f) = (
        Expr::var("a"), Expr::var("b"), Expr::var("c"),
        Expr::var("d"), Expr::var("e"), Expr::var("f"),
    );
    let t = burhan::z::z_cancel_right(&a, &b, &c, &d, &e, &f).expect("the kernel accepts every step");
    let hyp = Prop::ZEq(
        a.clone() + c.clone(), b.clone() + d.clone(),
        e.clone() + c.clone(), f.clone() + d.clone(),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(
            Box::new(hyp),
            Box::new(Prop::ZEq(a.clone(), b.clone(), e.clone(), f.clone()))
        ),
        "the claim is: (a+c, b+d) = (e+c, f+d) -> (a, b) = (e, f)"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
    println!("{}", t.measure_line());
}

/// Writing a natural as an integer loses nothing: if `(a, 0)` and `(c, 0)` are
/// the same integer then `a = c`. The proof reads `ZEq` back into `a + 0 = c + 0`
/// and uses `+`'s zero clause on both sides.
#[test]
fn writing_a_natural_as_an_integer_loses_nothing() {
    use burhan::kernel::*;
    let (a, c) = (Expr::var("a"), Expr::var("c"));
    let t = burhan::z::z_injective(&a, &c).expect("the kernel accepts every step");
    let hyp = Prop::ZEq(a.clone(), Expr::lit(0), c.clone(), Expr::lit(0));
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::Eq(a.clone(), c.clone()))),
        "the claim is: (a, 0) = (c, 0) -> a = c"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
    println!("{}", t.measure_line());
}

/// Two different integers are different: `(1, 2)` is not the integer `(0, 0)`.
/// `ZEq` says the pair means `1 + 0 = 0 + 2`, which is `1 = 2`, and `lit_ne`
/// refuses it.
#[test]
fn two_different_integers_are_different() {
    use burhan::kernel::*;
    let t = burhan::z::z_distinct().expect("the kernel accepts every step");
    let hyp = Prop::ZEq(
        Expr::lit(1), Expr::lit(2), Expr::lit(0), Expr::lit(0),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::False)),
        "the claim is: (1, 2) = (0, 0) -> False"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
    println!("{}", t.measure_line());
}

/// A division with remainder is about the dividend it names. `7 = 3*2 + 1` with
/// no room under the divisor is `DivMod(7, 2, 3, 1, 0)`, and a value equal to
/// the dividend has the same quotient, remainder and room: `5 + 2` is that
/// value, and the kernel takes the transport. The divisor's transport is a
/// different proof, because the divisor is in both equations the division
/// carries.
#[test]
fn a_dividend_that_changed_by_an_equation_keeps_its_division() {
    use burhan::divmod::{divmod_congr_divisor, divmod_congr_left};
    use burhan::kernel::*;

    let (seven, two, three, one, zero) = (
        Expr::lit(7),
        Expr::lit(2),
        Expr::lit(3),
        Expr::lit(1),
        Expr::lit(0),
    );
    let join = |steps: &[Thm]| {
        let mut it = steps.iter();
        let mut acc = it.next().expect("a step").clone();
        for t in it {
            acc = trans(&acc, t).expect("transitivity");
        }
        acc
    };

    // 7 = 3*2 + 1, the equation a division by two carries at remainder one.
    let eq = {
        let product = eval_lit(Op::Mul, 3, 2).expect("3 * 2 = 6");
        let widened = add_congr(&product, &refl(&one).expect("refl")).expect("add_congr");
        let total = eval_lit(Op::Add, 6, 1).expect("6 + 1 = 7");
        sym(&join(&[widened, total])).expect("symmetry")
    };
    // S(1) + 0 = 2: the room under the divisor, which is zero at remainder one.
    let lt = {
        let successor = succ_lit(1).expect("S(1) = 2");
        let widened = add_congr(&successor, &refl(&zero).expect("refl")).expect("add_congr");
        let room = all_elim(&burhan::peano::add_zero().expect("add_zero"), &two).expect("at 2");
        join(&[widened, room])
    };
    let division = divmod_intro(&seven, &two, &three, &one, &zero, &eq, &lt)
        .expect("the kernel accepts the division it is handed");
    assert_eq!(
        *division.concl(),
        Prop::DivMod(seven.clone(), two.clone(), three.clone(), one.clone(), zero.clone()),
        "7 = 3*2 + 1 with S(1) + 0 = 2 is DivMod(7, 2, 3, 1, 0)"
    );
    assert!(division.hyps().is_empty(), "no hypotheses: both equations are the kernel's");

    // 5 + 2 = 7, so `5 + 2` is the dividend under another name.
    let moved = eval_lit(Op::Add, 5, 2).expect("5 + 2 = 7");
    let transported = divmod_congr_left(&moved, &division).expect("the kernel takes the transport");
    assert_eq!(
        *transported.concl(),
        Prop::DivMod(
            Expr::lit(5) + Expr::lit(2),
            two.clone(),
            three.clone(),
            one.clone(),
            zero.clone()
        ),
        "the same quotient, remainder and room at the value that equals the dividend"
    );
    assert!(transported.hyps().is_empty());

    // 2 = S(1): the same division read at the divisor's other name.
    let other_two = sym(&succ_lit(1).expect("S(1) = 2")).expect("symmetry");
    let at_successor = divmod_congr_divisor(&other_two, &division).expect("the divisor's transport");
    assert_eq!(
        *at_successor.concl(),
        Prop::DivMod(
            seven.clone(),
            Expr::Succ(Box::new(one.clone())),
            three.clone(),
            one.clone(),
            zero.clone()
        ),
        "the divisor moves in both equations the division carries"
    );
    assert!(at_successor.hyps().is_empty());

    // A transport whose equation is about another value is refused, not
    // generalised: `1 = 0` is not a name for the dividend.
    let wrong = eval_lit(Op::Add, 1, 0).expect("1 + 0 = 1");
    assert!(
        divmod_congr_left(&wrong, &division).is_err(),
        "an equation about a value that is not the dividend states nothing about the division"
    );
    assert!(
        divmod_congr_divisor(&moved, &division).is_err(),
        "the dividend's equation is not the divisor's"
    );
    println!("{}", transported.measure_line());
}

/// The order on the integers survives adding the same integer to both sides: the
/// witness is the one the premise carried, and the two sums are the same sum of
/// five summands on each side.
#[test]
fn the_integer_order_survives_addition() {
    use burhan::kernel::*;
    let (a, b, c, d) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("d"));
    let (e, f) = (Expr::var("e"), Expr::var("f"));
    let k = Expr::var("k");
    let t = burhan::zorder::z_le_add(&a, &b, &c, &d, &e, &f, &k).expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "the premise is discharged into the arrow");
    let mut current = t.concl().clone();
    loop {
        match current {
            Prop::All(_, next) => current = (*next).clone(),
            Prop::Imp(_, next) => current = (*next).clone(),
            other => {
                assert_eq!(
                    other,
                    burhan::zorder::zle(
                        &(a.clone() + e.clone()),
                        &(b.clone() + f.clone()),
                        &(c.clone() + e.clone()),
                        &(d.clone() + f.clone()),
                        &k
                    ),
                    "the claim is: the order survives adding (e, f) to both sides"
                );
                break;
            }
        }
    }
    println!("{}", t.measure_line());
}

/// The order on the integers is total: one of the two directions holds, with the
/// witness the naturals hand over, and nothing is decided.
#[test]
fn the_integer_order_is_total() {
    use burhan::kernel::*;
    let t = burhan::zorder::z_le_total().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "nothing is assumed");
    let (a, b, c, d) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("d"));
    let left = Prop::Exists("k".to_string(), Box::new(burhan::zorder::zle(&a, &b, &c, &d, &Expr::var("k"))));
    let right = Prop::Exists("k".to_string(), Box::new(burhan::zorder::zle(&c, &d, &a, &b, &Expr::var("k"))));
    let mut current = t.concl().clone();
    loop {
        match current {
            Prop::All(_, next) => current = (*next).clone(),
            other => {
                assert_eq!(
                    other,
                    Prop::Or(Box::new(left), Box::new(right)),
                    "the claim is: one of the two orders holds, with its witness"
                );
                break;
            }
        }
    }
    println!("{}", t.measure_line());
}
