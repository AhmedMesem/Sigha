//! The chain is checked by `cargo test -p burhan`, which is a step the gate
//! already runs. A proof nobody's build consumes is a proof that rots.

use std::path::PathBuf;

fn chain(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("chains").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

#[test]
fn the_render_rgb_bytes_chain_is_a_proof_the_kernel_checks() {
    let out = burhan::chain::check_text(&chain("render_rgb_bytes.chain")).expect("the chain must check");
    assert!(out.contains("OK:"), "{}", out);
    assert!(out.contains("steps: 13"), "{}", out);
    assert!(out.contains("node (w * h) <= u64::MAX"), "{}", out);
    assert!(out.contains("node ((w * h) * 3) <= u64::MAX"), "{}", out);
}

/// The chain's third input is the budget the crate enforces. If the constant
/// moves and the chain does not, this fails: that is the binding, and it is the
/// reason the chain cannot drift away from the number it is about.
#[test]
fn the_budget_the_chain_names_is_the_one_the_crate_uses() {
    let text = chain("render_rgb_bytes.chain");
    let n = sigha_base::pixels::MAX_RENDER_BYTES;
    assert!(
        text.contains(&format!("<= {} (kb)", n)),
        "the chain does not name MAX_RENDER_BYTES = {} as its guard",
        n
    );
    assert!(text.contains(&format!("{} <= 18446744073709551615", n)));
}

#[test]
fn a_forged_numeral_fails_at_the_named_step() {
    let e = burhan::chain::check_text(&chain("mutants/forged-numeral.chain")).unwrap_err();
    assert!(e.contains("step S8"), "{}", e);
    assert!(e.contains("the rule gives"), "{}", e);
    assert!(e.contains("18446744065119617025"), "{}", e);
}

#[test]
fn a_missing_premise_fails_at_the_named_step() {
    let e = burhan::chain::check_text(&chain("mutants/missing-guard.chain")).unwrap_err();
    assert!(e.contains("step S13"), "{}", e);
    assert!(e.contains("no step or input named `I3`"), "{}", e);
}

#[test]
fn an_undeclared_node_fails_by_name() {
    let e = burhan::chain::check_text(&chain("mutants/undeclared-node.chain")).unwrap_err();
    assert!(e.contains("undeclared node"), "{}", e);
    assert!(e.contains("(w * h)"), "{}", e);
}

/// The key names `render_rgb_bytes`. This is the assertion that the chain is
/// about that function, and not about a term that merely looks like it: without
/// it, editing the chain's `term:` line to `(w*h)*4` leaves every other test
/// green and the proof is about nothing the code does.
#[test]
fn the_term_the_chain_proves_is_the_term_the_function_computes() {
    let term = burhan::chain::claim_term(&chain("render_rgb_bytes.chain")).expect("the chain names a term");
    assert_eq!(
        term,
        burhan::machine::render_rgb_bytes(burhan::Expr::var("w"), burhan::Expr::var("h")),
        "the chain's term is not the term sigha-limits::render_rgb_bytes computes"
    );
}
