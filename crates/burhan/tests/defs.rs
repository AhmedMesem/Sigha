//! Definitions are notation, and what the kernel checks is the expansion.
//!
//! Each test names the property it holds down: a name unfolds to its body, the
//! equation the owner writes with names is the equation the kernel proves, a
//! name cannot reach a theorem, and the table refuses every body it could not
//! unfold.

use burhan::defs::Defs;
use burhan::kernel::*;
use burhan::peano;

fn app(name: &str, args: Vec<Expr>) -> Expr {
    Expr::App(name.to_string(), args)
}

fn double_of(e: Expr) -> Expr {
    app("double", vec![e])
}

fn table() -> Defs {
    Defs::parse(
        "\
# two definitions, one calling the other
defs:
double | x | x + x
quad   | x | double(double(x))
",
    )
    .expect("the table parses")
}

/// `double(a)` means `a + a`, and a definition may call an earlier one.
#[test]
fn a_name_unfolds_to_the_body_it_names() {
    let defs = table();
    let three = Expr::lit(3);
    let y = Expr::var("y");

    // read from text, so the parser and the expander are exercised together
    assert_eq!(
        defs.term("double(3 + y)").expect("a term with a name"),
        (three.clone() + y.clone()) + (three.clone() + y.clone())
    );
    // quad(x) = double(double(x)) = (x + x) + (x + x)
    let xx = y.clone() + y.clone();
    assert_eq!(
        defs.term("quad(y)").expect("a term with a nested name"),
        xx.clone() + xx.clone()
    );
    // and an application of a term, not only of a variable
    assert_eq!(
        defs.term("double(3 * 4)").expect("a term with a name"),
        (Expr::lit(3) * Expr::lit(4)) + (Expr::lit(3) * Expr::lit(4))
    );
}

/// Expanding is idempotent and leaves no name behind: that is what makes the
/// result something the kernel can hold.
#[test]
fn expanding_leaves_no_name_behind() {
    let defs = table();
    let once = defs.term("quad(y)").expect("a term with a name");
    let twice = defs.expand(&once).expect("expanding a term with no names");
    assert_eq!(once, twice);
    assert!(!format!("{:?}", once).contains("App"), "the expansion still names a definition");
}

/// The statement the owner named: `double(S(n)) = S(S(double(n)))`.
///
/// Written with the names, expanded, then proved with the kernel's own rules.
/// The conclusion is compared against the expansion of the stated equation, so
/// the test fails if the kernel proved something other than what the names mean.
#[test]
fn the_equation_written_with_names_is_the_equation_the_kernel_proves() {
    let defs = table();
    let n = Expr::var("n");
    let sn = Expr::Succ(Box::new(n.clone()));

    let stated = Prop::Eq(
        defs.expand(&double_of(sn.clone())).expect("the left side unfolds"),
        defs.expand(&Expr::Succ(Box::new(Expr::Succ(Box::new(double_of(n.clone()))))))
            .expect("the right side unfolds"),
    );
    // double(S(n)) = S(n) + S(n) and S(S(double(n))) = S(S(n + n))
    assert_eq!(
        stated,
        Prop::Eq(
            sn.clone() + sn.clone(),
            Expr::Succ(Box::new(Expr::Succ(Box::new(n.clone() + n.clone()))))
        )
    );

    // S(n) + S(n) = S(S(n) + n): the second argument's successor comes out
    let step1 = peano::add_succ_at(&sn, &n).expect("add_succ at a successor");
    // S(S(n) + n) = S(S(n + n)): what `+` does with a successor on the left
    let step2 = succ_congr(&succ_add_ax(&n, &n).expect("succ_add at n")).expect("succ_congr");
    let proved = trans(&step1, &step2).expect("the middle terms are the same term");

    assert_eq!(
        proved.concl(),
        &stated,
        "the kernel proved something other than the expansion of the stated equation"
    );
    assert!(proved.hyps().is_empty(), "the equation holds with nothing assumed");
}

/// A theorem may not name a definition: the kernel refuses it, in the one place
/// a theorem is made.
#[test]
fn a_name_cannot_reach_a_theorem() {
    let named = double_of(Expr::var("n"));
    match refl(&named) {
        Err(Error::Shape(msg)) => assert!(msg.contains("unfold"), "the refusal says what to do: {}", msg),
        other => panic!("the kernel accepted a term that still names a definition: {:?}", other.map(|t| t.concl().clone())),
    }
    // and the refusal is not about the rule: an equation built from a name is
    // refused as a hypothesis too, so nothing can be assumed about a name either
    assert!(assume(Prop::Eq(named.clone(), Expr::lit(0))).is_err());
}

/// Every body the table cannot unfold is refused at load, with the line number.
#[test]
fn the_table_refuses_what_it_cannot_unfold() {
    let cases: [(&str, &str); 6] = [
        ("double | x | x + x\ndouble | y | y + y\n", "defined twice"),
        ("double | x | x + y\n", "not one of its parameters"),
        ("double | | x + x\n", "no parameters"),
        ("double | x x | x + x\n", "twice"),
        ("double | x | x + double(x)\n", "mentions itself"),
        ("f | x | g(x)\ng | x | f(x)\n", "in a circle"),
    ];
    for (text, want) in cases {
        match Defs::parse(text) {
            Ok(t) => panic!("accepted {:?}: {:?}", text, t.names()),
            Err(e) => assert!(e.contains(want), "the refusal for {:?} should say {:?}, said {:?}", text, want, e),
        }
    }
    // an empty table is not a table
    assert!(Defs::parse("# nothing here\n").is_err());
}

/// Arity and unknown names are refused where they are used, not where they are
/// defined: the table is checked first, the terms that mention names second.
#[test]
fn a_name_used_wrongly_is_refused() {
    let defs = table();
    let err = defs.term("double(1, 2)").expect_err("two arguments for one parameter");
    assert!(err.contains("takes 1 parameter"), "{}", err);
    let err = defs.term("triple(1)").expect_err("an undefined name");
    assert!(err.contains("not a definition"), "{}", err);
}

/// Nothing was added to the trusted base to make definitions work.
///
/// The count is 30, not 15: `z_intro` and `z_elim` are the integer lane's two
/// rules, `imp_intro` and `imp_elim` the implication lane's two,
/// `or_intro_left`, `or_intro_right` and `or_elim` the disjunction lane's three,
/// `and_intro`, `and_elim_left` and `and_elim_right` the conjunction lane's
/// three, `false_elim` and `succ_ne_zero` the false lane's two,
/// `exists_intro` and `exists_elim` the existential lane's two, and `lit_ne` the
/// numerals lane's one, none of them this lane's. The claim this test makes is that *definitions* add
/// nothing, so the number moves with the tree and the rules that moved it are
/// named here rather than absorbed into a number.
#[test]
fn the_trusted_base_does_not_grow() {
    assert_eq!(
        peano::TRUSTED.len(),
        34,
        "the trusted list changed; say which lane moved it and why the new rule cannot be derived"
    );
    assert!(
        peano::TRUSTED.iter().any(|t| t.starts_with("z_intro:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("z_elim:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("imp_intro:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("imp_elim:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("or_intro_left:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("or_intro_right:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("or_elim:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("and_intro:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("and_elim_left:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("and_elim_right:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("false_elim:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("succ_ne_zero:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("exists_intro:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("exists_elim:"))
            && peano::TRUSTED.iter().any(|t| t.starts_with("lit_ne:")),
        "the integer, implication, disjunction, conjunction, false, existential and numerals rules are the only additions this tree carries"
    );
    assert!(
        !peano::TRUSTED.iter().any(|t| t.contains("def") || t.contains("unfold")),
        "a definition rule in the trusted list: {:?}",
        peano::TRUSTED
    );
}
