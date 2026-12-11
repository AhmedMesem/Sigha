//! The kernel's rules are three lists, and the total is pinned.
//!
//! Rust cannot enumerate a module's functions at run time, so the twenty logic
//! rules are written down here by hand. What the test can do is check that
//! hand-written list against the two places the tree already keeps the rules:
//! the kernel source (every name in the list is a `pub fn` in `kernel.rs`, and
//! the source holds 45 of them once the two helpers are taken out) and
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
        rules, 45,
        "the kernel holds {} rules; the three lists say 24 arithmetic + 20 logic + 1 numeral = \
         45. Add the new rule to the list it belongs to and raise these numbers in the same \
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
    assert_eq!(arithmetic, 24, "the arithmetic axioms are the entries of TRUSTED that are not logic");
    assert_eq!(LOGIC.len(), 20, "the logic rules are the nine structural ones, the arrow's two, the disjunction's three, the conjunction's three, `false_elim` and the existential's two");
    assert_eq!(NUMERAL.len(), 1, "numeral computation is eval_lit alone");

    assert_eq!(
        arithmetic + LOGIC.len() + NUMERAL.len(),
        rules,
        "24 + 20 + 1 is the kernel's rule count, and the three lists have to add up to it"
    );
}

/// The prose that states these numbers, read at compile time.
const README: &str = include_str!("../README.md");
const PEANO_SRC: &str = include_str!("../src/peano.rs");

/// The integer written immediately before `needle`, if there is one.
///
/// The documentation states the counts in prose, and a prose number is written
/// by hand and nothing re-runs it: the README said 40 rules and 30 of them
/// trusted while the tree held 45 and 35, and `peano`'s own comment on
/// `TRUSTED` said the same 30 of 40. A count that lives in two places drifts,
/// and the prose is the copy people read, so the prose is the copy a test has
/// to read as well.
fn count_before(text: &str, needle: &str) -> Option<usize> {
    let at = text.find(needle)?;
    let head = &text[..at];
    let digits: String = head
        .chars()
        .rev()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

/// The integer written immediately after `needle`, if there is one.
fn count_after(text: &str, needle: &str) -> Option<usize> {
    let at = text.find(needle)? + needle.len();
    text[at..]
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

#[test]
fn the_documented_counts_are_the_measured_ones() {
    let rules = public_fns().len() - HELPERS;
    let names = trusted_names();
    let logic_in_trusted = LOGIC.iter().filter(|n| names.contains(n)).count();
    let arithmetic = peano::TRUSTED.len() - logic_in_trusted;
    let trusted = peano::TRUSTED.len();

    let cases: [(&str, &str, &str, usize); 5] = [
        ("README.md", README, " rules are trusted, in three lists", rules),
        ("README.md", README, " arithmetic axioms", arithmetic),
        ("README.md", README, " logic rules", LOGIC.len()),
        ("README.md", README, " numeral computation", NUMERAL.len()),
        ("src/peano.rs", PEANO_SRC, " of the kernel's", trusted),
    ];
    for (file, text, needle, measured) in cases {
        let Some(said) = count_before(text, needle) else {
            panic!(
                "{file} no longer states a count before `{needle}`: the sentence was rewritten and this test can no longer read it, so the number it guarded is unguarded again"
            );
        };
        assert_eq!(
            said, measured,
            "{file} says {said} before `{needle}` and the tree has {measured} ({rules} rules = {arithmetic} arithmetic + {} logic + {} numeral; {trusted} in TRUSTED). The prose is written by hand and nothing re-runs it, so it moves in the same commit as the rule, or the rule comes back out.",
            LOGIC.len(),
            NUMERAL.len()
        );
    }

    // `TRUSTED` names N of M: both numbers come after the phrase.
    let named = count_after(README, "`peano::TRUSTED` names ").expect("the README states how many rules TRUSTED names");
    assert_eq!(
        named, trusted,
        "the README says `TRUSTED` names {named} rules and TRUSTED has {trusted} entries"
    );
    // `TRUSTED` names N of M: the M is the rule count, and it is stated after the N.
    let at = README.find("`peano::TRUSTED` names").expect("the README states how many rules TRUSTED names");
    let stated_total = count_after(&README[at..], " of ");
    assert_eq!(
        stated_total,
        Some(rules),
        "the README says `TRUSTED` names {} of {stated_total:?}, and the kernel holds {rules} rules",
        trusted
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
