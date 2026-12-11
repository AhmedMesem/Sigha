//! Every rule that takes a premise carries the hypotheses of the premises it was
//! built from.
//!
//! This is a soundness property, not bookkeeping: a rule that drops a premise's
//! hypothesis hands back a theorem stronger than what was proved, and every later
//! use of it inherits the lie. The first version of this file checked `trans`,
//! `add_congr` and `mul_congr` and said "a theorem" - three of the thirty-one
//! rules that take a premise.
//!
//! The list of rules is read out of `src/kernel.rs`, not typed here, so a rule
//! added to the kernel without a fixture fails this test by name.

use burhan::kernel::*;

fn v(n: &str) -> Expr {
    Expr::var(n)
}
fn l(n: u128) -> Expr {
    Expr::lit(n)
}
fn eq(a: &Expr, b: &Expr) -> Prop {
    Prop::Eq(a.clone(), b.clone())
}
fn s(e: &Expr) -> Expr {
    Expr::Succ(Box::new(e.clone()))
}
fn imp(a: &Prop, b: &Prop) -> Prop {
    Prop::Imp(Box::new(a.clone()), Box::new(b.clone()))
}
fn and(a: &Prop, b: &Prop) -> Prop {
    Prop::And(Box::new(a.clone()), Box::new(b.clone()))
}
fn or(a: &Prop, b: &Prop) -> Prop {
    Prop::Or(Box::new(a.clone()), Box::new(b.clone()))
}
fn all(n: &str, p: &Prop) -> Prop {
    Prop::All(n.to_string(), Box::new(p.clone()))
}
fn exists(n: &str, p: &Prop) -> Prop {
    Prop::Exists(n.to_string(), Box::new(p.clone()))
}
/// A theorem that carries `p` as its only hypothesis: the fixture's premise.
fn hyp(p: Prop) -> Thm {
    assume(p).expect("a hypothesis is a theorem")
}

/// `(the rule's name, the theorem it built, the hypotheses that theorem must carry)`
type Fixture = fn() -> (Thm, Vec<Prop>);

fn sym_f() -> (Thm, Vec<Prop>) {
    let h = eq(&v("a"), &v("b"));
    (sym(&hyp(h.clone())).expect("sym"), vec![h])
}
fn trans_f() -> (Thm, Vec<Prop>) {
    let (h1, h2) = (eq(&l(1), &l(2)), eq(&l(2), &l(3)));
    (trans(&hyp(h1.clone()), &hyp(h2.clone())).expect("trans"), vec![h1, h2])
}
fn add_congr_f() -> (Thm, Vec<Prop>) {
    let (h1, h2) = (eq(&v("a"), &v("b")), eq(&v("c"), &v("d")));
    (add_congr(&hyp(h1.clone()), &hyp(h2.clone())).expect("add_congr"), vec![h1, h2])
}
fn mul_congr_f() -> (Thm, Vec<Prop>) {
    let (h1, h2) = (eq(&v("a"), &v("b")), eq(&v("c"), &v("d")));
    (mul_congr(&hyp(h1.clone()), &hyp(h2.clone())).expect("mul_congr"), vec![h1, h2])
}
fn le_intro_f() -> (Thm, Vec<Prop>) {
    let (a, b, k) = (v("a"), v("b"), v("k"));
    let h = eq(&(a.clone() + k.clone()), &b);
    (
        le_intro(&a, &b, &k, &hyp(h.clone())).expect("le_intro"),
        vec![h],
    )
}
fn le_elim_f() -> (Thm, Vec<Prop>) {
    let h = Prop::Le(v("a"), v("b"), v("k"));
    (le_elim(&hyp(h.clone())).expect("le_elim"), vec![h])
}
fn divmod_intro_f() -> (Thm, Vec<Prop>) {
    let (a, k, q, r, w) = (v("a"), v("k"), v("q"), v("r"), v("w"));
    let h1 = eq(&a, &(q.clone() * k.clone() + r.clone()));
    let h2 = eq(&(s(&r) + w.clone()), &k);
    (
        divmod_intro(&a, &k, &q, &r, &w, &hyp(h1.clone()), &hyp(h2.clone())).expect("divmod_intro"),
        vec![h1, h2],
    )
}
fn divmod_eq_f() -> (Thm, Vec<Prop>) {
    let h = Prop::DivMod(v("a"), v("k"), v("q"), v("r"), v("w"));
    (divmod_eq(&hyp(h.clone())).expect("divmod_eq"), vec![h])
}
fn divmod_lt_f() -> (Thm, Vec<Prop>) {
    let h = Prop::DivMod(v("a"), v("k"), v("q"), v("r"), v("w"));
    (divmod_lt(&hyp(h.clone())).expect("divmod_lt"), vec![h])
}
fn ceil_intro_f() -> (Thm, Vec<Prop>) {
    let (a, k, c, e) = (v("a"), v("k"), v("c"), v("e"));
    let ck = c.clone() * k.clone();
    let h1 = Prop::Le(a.clone(), ck.clone(), v("u"));
    let h2 = Prop::Le(ck, a.clone() + e.clone(), v("d"));
    let h3 = eq(&s(&e), &k);
    (
        ceil_intro(&a, &k, &c, &e, &hyp(h1.clone()), &hyp(h2.clone()), &hyp(h3.clone()))
            .expect("ceil_intro"),
        vec![h1, h2, h3],
    )
}
fn ceil_up_f() -> (Thm, Vec<Prop>) {
    let h = Prop::Ceil(v("a"), v("k"), v("c"), v("e"), v("u"), v("d"));
    (ceil_up(&hyp(h.clone())).expect("ceil_up"), vec![h])
}
fn ceil_down_f() -> (Thm, Vec<Prop>) {
    let h = Prop::Ceil(v("a"), v("k"), v("c"), v("e"), v("u"), v("d"));
    (ceil_down(&hyp(h.clone())).expect("ceil_down"), vec![h])
}
fn z_intro_f() -> (Thm, Vec<Prop>) {
    let (a, b, c, d) = (v("a"), v("b"), v("c"), v("d"));
    let h = eq(&(a.clone() + d.clone()), &(c.clone() + b.clone()));
    (
        z_intro(&a, &b, &c, &d, &hyp(h.clone())).expect("z_intro"),
        vec![h],
    )
}
fn z_elim_f() -> (Thm, Vec<Prop>) {
    let h = Prop::ZEq(v("a"), v("b"), v("c"), v("d"));
    (z_elim(&hyp(h.clone())).expect("z_elim"), vec![h])
}
fn imp_intro_f() -> (Thm, Vec<Prop>) {
    // the one rule that must NOT carry its premise's hypothesis: it discharges it
    let p = eq(&v("a"), &v("b"));
    (imp_intro(&p, &hyp(p.clone())).expect("imp_intro"), vec![])
}
fn imp_elim_f() -> (Thm, Vec<Prop>) {
    let (p, q) = (eq(&v("a"), &v("b")), eq(&v("c"), &v("d")));
    let h1 = imp(&p, &q);
    let h2 = p;
    (
        imp_elim(&hyp(h1.clone()), &hyp(h2.clone())).expect("imp_elim"),
        vec![h1, h2],
    )
}
fn or_intro_left_f() -> (Thm, Vec<Prop>) {
    let h = eq(&v("a"), &v("b"));
    (
        or_intro_left(&hyp(h.clone()), &eq(&v("c"), &v("d"))).expect("or_intro_left"),
        vec![h],
    )
}
fn or_intro_right_f() -> (Thm, Vec<Prop>) {
    let h = eq(&v("c"), &v("d"));
    (
        or_intro_right(&eq(&v("a"), &v("b")), &hyp(h.clone())).expect("or_intro_right"),
        vec![h],
    )
}
fn or_elim_f() -> (Thm, Vec<Prop>) {
    let (p, q, r) = (eq(&v("a"), &v("b")), eq(&v("c"), &v("d")), eq(&v("e"), &v("f")));
    let h1 = or(&p, &q);
    let h2 = imp(&p, &r);
    let h3 = imp(&q, &r);
    (
        or_elim(&hyp(h1.clone()), &hyp(h2.clone()), &hyp(h3.clone())).expect("or_elim"),
        vec![h1, h2, h3],
    )
}
fn and_intro_f() -> (Thm, Vec<Prop>) {
    let (h1, h2) = (eq(&v("a"), &v("b")), eq(&v("c"), &v("d")));
    (
        and_intro(&hyp(h1.clone()), &hyp(h2.clone())).expect("and_intro"),
        vec![h1, h2],
    )
}
fn and_elim_left_f() -> (Thm, Vec<Prop>) {
    let h = and(&eq(&v("a"), &v("b")), &eq(&v("c"), &v("d")));
    (and_elim_left(&hyp(h.clone())).expect("and_elim_left"), vec![h])
}
fn and_elim_right_f() -> (Thm, Vec<Prop>) {
    let h = and(&eq(&v("a"), &v("b")), &eq(&v("c"), &v("d")));
    (and_elim_right(&hyp(h.clone())).expect("and_elim_right"), vec![h])
}
fn false_elim_f() -> (Thm, Vec<Prop>) {
    let h = Prop::False;
    (
        false_elim(&hyp(h.clone()), &eq(&v("a"), &v("b"))).expect("false_elim"),
        vec![h],
    )
}
fn succ_ne_zero_f() -> (Thm, Vec<Prop>) {
    let h = eq(&s(&v("a")), &l(0));
    (succ_ne_zero(&hyp(h.clone())).expect("succ_ne_zero"), vec![h])
}
fn exists_intro_f() -> (Thm, Vec<Prop>) {
    let p = eq(&v("x"), &l(1));
    let h = eq(&l(1), &l(1)); // p[x := 1]
    (
        exists_intro(&p, "x", &l(1), &hyp(h.clone())).expect("exists_intro"),
        vec![h],
    )
}
fn exists_elim_f() -> (Thm, Vec<Prop>) {
    // the eigenvariable's own assumption leaves, the rest stays
    let h_exists = exists("x", &eq(&v("x"), &l(1)));
    let assumed = eq(&v("y"), &l(1)); // the body at the fresh name `y`
    let h_other = eq(&l(2), &l(2));
    let both = and_intro(&hyp(assumed), &hyp(h_other.clone())).expect("and_intro");
    let branch = and_elim_right(&both).expect("a branch whose goal does not mention the eigenvariable");
    (
        exists_elim(&hyp(h_exists.clone()), "y", &branch).expect("exists_elim"),
        vec![h_exists, h_other],
    )
}
fn lit_ne_f() -> (Thm, Vec<Prop>) {
    let h = eq(&l(1), &l(2));
    (lit_ne(&hyp(h.clone())).expect("lit_ne"), vec![h])
}
fn succ_congr_f() -> (Thm, Vec<Prop>) {
    let h = eq(&v("a"), &v("c"));
    (succ_congr(&hyp(h.clone())).expect("succ_congr"), vec![h])
}
fn succ_inj_f() -> (Thm, Vec<Prop>) {
    let h = eq(&s(&v("a")), &s(&v("c")));
    (succ_inj(&hyp(h.clone())).expect("succ_inj"), vec![h])
}
fn all_elim_f() -> (Thm, Vec<Prop>) {
    let h = all("x", &eq(&v("x"), &v("x")));
    (all_elim(&hyp(h.clone()), &l(0)).expect("all_elim"), vec![h])
}
fn all_intro_f() -> (Thm, Vec<Prop>) {
    let h = eq(&l(1), &l(1));
    (all_intro("x", &hyp(h.clone())).expect("all_intro"), vec![h])
}
fn induction_f() -> (Thm, Vec<Prop>) {
    // p is `x = x`: the base is `0 = 0`, and the step is `succ_congr` of `x = x`
    let p = eq(&v("x"), &v("x"));
    let h_base = eq(&l(0), &l(0));
    let base = hyp(h_base.clone());
    let step = succ_congr(&hyp(p.clone())).expect("the step assumes p");
    (
        induction("x", &p, &base, &step).expect("induction"),
        vec![h_base],
    )
}

/// The rules that take a premise, read out of the kernel's own source.
///
/// A `pub fn` whose signature mentions `&Thm` is a rule that consumes a theorem,
/// and every one of them owes the caller the hypotheses it was handed.
fn premise_taking_rules() -> Vec<String> {
    let src = include_str!("../src/kernel.rs");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = src[from..].find("pub fn ") {
        let start = from + p + "pub fn ".len();
        let name: String = src[start..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let open = src[start..].find('{').map(|k| start + k).unwrap_or(src.len());
        let sig = &src[start..open];
        if sig.contains("&Thm") {
            out.push(name);
        }
        from = open.max(start);
    }
    out
}

fn pow_succ_f() -> (Thm, Vec<Prop>) {
    // two premises: a power, and the product it steps to
    let (a, b, c, d) = (v("a"), v("b"), v("c"), v("d"));
    let h1 = Prop::Pow(a.clone(), b.clone(), c.clone());
    let h2 = eq(&(c.clone() * a.clone()), &d);
    (
        pow_succ(&hyp(h1.clone()), &hyp(h2.clone())).expect("pow_succ"),
        vec![h1, h2],
    )
}
fn pow_zero_inv_f() -> (Thm, Vec<Prop>) {
    let h = Prop::Pow(v("a"), l(0), v("c"));
    (pow_zero_inv(&hyp(h.clone())).expect("pow_zero_inv"), vec![h])
}
fn pow_succ_inv_f() -> (Thm, Vec<Prop>) {
    let h = Prop::Pow(v("a"), s(&v("b")), v("c"));
    (pow_succ_inv(&hyp(h.clone())).expect("pow_succ_inv"), vec![h])
}
fn pow_congr_f() -> (Thm, Vec<Prop>) {
    // The equation and the power each carry a different hypothesis, and the
    // result must carry both. A `pow_congr` that returned only the equation's
    // hypotheses would fail this fixture, which is the point: the power's
    // hypothesis is the one a rewrite is most likely to drop.
    let h1 = eq(&v("a"), &v("a2"));
    let h2 = Prop::Pow(v("a"), v("b"), v("c"));
    (
        pow_congr(&hyp(h1.clone()), &hyp(h2.clone())).expect("pow_congr"),
        vec![h1, h2],
    )
}

fn fixtures() -> Vec<(&'static str, Fixture)> {
    vec![
        ("sym", sym_f as Fixture),
        ("trans", trans_f),
        ("add_congr", add_congr_f),
        ("mul_congr", mul_congr_f),
        ("le_intro", le_intro_f),
        ("le_elim", le_elim_f),
        ("divmod_intro", divmod_intro_f),
        ("divmod_eq", divmod_eq_f),
        ("divmod_lt", divmod_lt_f),
        ("ceil_intro", ceil_intro_f),
        ("ceil_up", ceil_up_f),
        ("ceil_down", ceil_down_f),
        ("z_intro", z_intro_f),
        ("z_elim", z_elim_f),
        ("imp_intro", imp_intro_f),
        ("imp_elim", imp_elim_f),
        ("or_intro_left", or_intro_left_f),
        ("or_intro_right", or_intro_right_f),
        ("or_elim", or_elim_f),
        ("and_intro", and_intro_f),
        ("and_elim_left", and_elim_left_f),
        ("and_elim_right", and_elim_right_f),
        ("false_elim", false_elim_f),
        ("succ_ne_zero", succ_ne_zero_f),
        ("exists_intro", exists_intro_f),
        ("exists_elim", exists_elim_f),
        ("lit_ne", lit_ne_f),
        ("succ_congr", succ_congr_f),
        ("succ_inj", succ_inj_f),
        ("all_elim", all_elim_f),
        ("all_intro", all_intro_f),
        ("induction", induction_f),
        ("pow_succ", pow_succ_f),
        ("pow_zero_inv", pow_zero_inv_f),
        ("pow_succ_inv", pow_succ_inv_f),
        ("pow_congr", pow_congr_f),
    ]
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn every_rule_that_takes_a_premise_has_a_fixture() {
    let from_source = sorted(premise_taking_rules());
    let mut from_table: Vec<String> = fixtures().iter().map(|(n, _)| n.to_string()).collect();
    from_table = sorted(from_table);
    let missing: Vec<&String> = from_source.iter().filter(|n| !from_table.contains(n)).collect();
    let extra: Vec<&String> = from_table.iter().filter(|n| !from_source.contains(n)).collect();
    assert!(
        missing.is_empty(),
        "these rules take a premise and no fixture checks what they carry: {:?}",
        missing
    );
    assert!(
        extra.is_empty(),
        "these fixtures name something that is not a premise-taking rule in kernel.rs: {:?}",
        extra
    );
    assert_eq!(
        from_source.len(),
        36,
        "the number of premise-taking rules moved: add the new rule's fixture to \
         `fixtures()` and raise this number in the same commit, or say why it carries \
         nothing"
    );
}

#[test]
fn every_rule_carries_the_hypotheses_of_its_premises() {
    for (name, f) in fixtures() {
        let (built, want) = f();
        let got: Vec<String> = built.hyps().iter().map(|h| format!("{:?}", h)).collect();
        let want_sorted = sorted(want.iter().map(|h| format!("{:?}", h)).collect());
        let got_sorted = sorted(got.clone());
        assert_eq!(
            got_sorted, want_sorted,
            "`{}` carried {} hypothes(es) {:?}, and the premises it was built from carried {:?}",
            name,
            got.len(),
            got,
            want
        );
    }
}
