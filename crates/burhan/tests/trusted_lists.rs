//! The kernel's rules are three lists, and the total is pinned.
//!
//! Rust cannot enumerate a module's functions at run time, so the twenty logic
//! rules are written down here by hand. What the test can do is check that
//! hand-written list against the two places the tree already keeps the rules:
//! the kernel source (every name in the list is a `pub fn` in `kernel.rs`, and
//! the source holds 40 of them once the two helpers are taken out) and
//! `peano::TRUSTED` (the arithmetic axioms, the arrow's two, the disjunction's three,
//! the conjunction's three, the false lane's two and the existential lane's two). So the
//! numbers cannot drift quietly: a rule added to the kernel breaks the count,
//! a rule renamed breaks the name check, and a rule moved between lists breaks
//! the sum. That is the point of the pin - the three numbers are cheap to
//! state and expensive to leave wrong.

use burhan::peano;

/// The nine structural rules, which live only in `kernel.rs`, plus the arrow's
/// two, the disjunction's three, the conjunction's three, `false_elim` and the
/// existential's two, which are also listed in `TRUSTED` because a caller asks
/// for them by name.
const LOGIC: &[&str] = &[
    "assume",
    "refl",
    "sym",
    "trans",
    "add_congr",
    "mul_congr",
    "all_elim",
    "all_intro",
    "induction",
    "imp_intro",
    "imp_elim",
    "or_intro_left",
    "or_intro_right",
    "or_elim",
    "and_intro",
    "and_elim_left",
    "and_elim_right",
    "false_elim",
    "exists_intro",
    "exists_elim",
];

/// The nine that are only in the kernel: not one of them is listed in `TRUSTED`.
const LOGIC_ONLY_IN_KERNEL: &[&str] = &[
    "assume",
    "refl",
    "sym",
    "trans",
    "add_congr",
    "mul_congr",
    "all_elim",
    "all_intro",
    "induction",
];

/// Numeral computation, which is one rule.
const NUMERAL: &[&str] = &["eval_lit"];

/// The kernel source, read at compile time so the counts below are measured on
/// the file rather than remembered.
const KERNEL_SRC: &str = include_str!("../src/kernel.rs");

/// The helpers that are public but are not rules: `mentions` asks a question
/// about a proposition and `subst` rewrites one. Neither makes a theorem.
const HELPERS: usize = 2;

fn public_fns() -> Vec<&'static str> {
    KERNEL_SRC
        .lines()
        .filter_map(|l| l.strip_prefix("pub fn "))
        .map(|rest| rest.split('(').next().unwrap_or(rest).trim())
        .collect()
}

fn trusted_names() -> Vec<&'static str> {
    peano::TRUSTED
        .iter()
        .map(|t| t.split(':').next().unwrap_or(t).trim())
        .collect()
}

#[test]
fn the_rules_are_three_lists_and_the_total_is_pinned() {
    let rules = public_fns().len() - HELPERS;
    assert_eq!(
        rules, 44,
        "the kernel holds {} rules; the three lists say 23 arithmetic + 20 logic + 1 numeral = \
         44. Add the new rule to the list it belongs to and raise these numbers in the same \
         commit, or take it back out.",
        rules
    );

    let names = trusted_names();
    let logic_in_trusted = LOGIC.iter().filter(|n| names.contains(n)).count();
    assert_eq!(
        logic_in_trusted, 11,
        "TRUSTED should carry the arrow's two directions, the disjunction's three, the conjunction's three, `false_elim` and the existential's two, and no other logic rule; it carries {}",
        logic_in_trusted
    );
    let arithmetic = peano::TRUSTED.len() - logic_in_trusted;
    assert_eq!(arithmetic, 23, "the arithmetic axioms are the entries of TRUSTED that are not logic");
    assert_eq!(LOGIC.len(), 20, "the logic rules are the nine structural ones, the arrow's two, the disjunction's three, the conjunction's three, `false_elim` and the existential's two");
    assert_eq!(NUMERAL.len(), 1, "numeral computation is eval_lit alone");

    assert_eq!(
        arithmetic + LOGIC.len() + NUMERAL.len(),
        rules,
        "19 + 20 + 1 is the kernel's rule count, and the three lists have to add up to it"
    );
}

#[test]
fn every_rule_the_lists_name_is_a_public_function_in_the_kernel() {
    let fns = public_fns();
    for name in LOGIC.iter().chain(NUMERAL.iter()) {
        assert!(
            fns.contains(name),
            "`{}` is named as a rule but is not a `pub fn` in kernel.rs: the list is stale",
            name
        );
    }
}

#[test]
fn the_nine_structural_rules_are_not_listed_in_trusted() {
    let names = trusted_names();
    for name in LOGIC_ONLY_IN_KERNEL {
        assert!(
            !names.contains(name),
            "`{}` is a structural logic rule and is not in TRUSTED; if it moved there, the split \
             is different and the arithmetic count changes with it",
            name
        );
    }
}
