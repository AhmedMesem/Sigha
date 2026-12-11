//! The chain reader's rule table is the whole of what it can apply.
//!
//! Before the table, every arm of `apply` repeated `need(args, 2, rule)?` and
//! fetched its premises out of the environment by name. The argument count was
//! written down once per arm, a wrong one was a runtime error rather than a
//! compile error, and an arm could reach for a premise the chain never gave it.
//!
//! Now the count and the premise positions live in one table, the premises are
//! resolved there once, and the arms index the slice. This test holds the table
//! to what the reader actually does: the rule set the table names, the argument
//! count of each rule, and that a chain which gives a rule the wrong number of
//! arguments fails by name instead of panicking on an index.

use burhan::chain;

/// The rules the reader declares, with the argument count each one takes.
const DECLARED: &[(&str, usize)] = &[
    ("add_comm", 2),
    ("add_le_right", 2),
    ("eval_lit", 3),
    ("le_congr_left", 2),
    ("le_congr_right", 2),
    ("le_of_eq", 1),
    ("le_trans", 2),
    ("lit_le", 2),
    ("mul_comm", 2),
    ("mul_le_left", 2),
];

/// The table names exactly these rules, with exactly these counts.
#[test]
fn the_rule_table_is_what_the_reader_applies() {
    let mut declared: Vec<(String, usize)> = chain::rule_table()
        .iter()
        .map(|(name, args)| ((*name).to_string(), *args))
        .collect();
    declared.sort();
    let mut expected: Vec<(String, usize)> = DECLARED
        .iter()
        .map(|(n, a)| ((*n).to_string(), *a))
        .collect();
    expected.sort();
    assert_eq!(
        declared, expected,
        "the rule table and the rules this test declares have drifted apart"
    );
}

/// A rule with the wrong number of arguments fails by name, not by panic.
#[test]
fn a_wrong_argument_count_fails_by_name() {
    let bad = chain::check_text("term:\n3 + 3\ninputs:\nsteps:\nS1 | lit_le | 3 | 3 <= 18446744073709551615 (_)\nnodes:\n3 + 3 -> S1\n");
    let message = match bad {
        Ok(_) => panic!("a rule with one argument was accepted"),
        Err(e) => e,
    };
    assert!(
        message.contains("rule `lit_le` takes 2 arguments"),
        "the refusal does not name the rule and its count: {message}"
    );
}

/// A premise that names nothing fails by name.
#[test]
fn a_missing_premise_fails_by_name() {
    let bad = chain::check_text("term:\n3 + 3\ninputs:\nsteps:\nS1 | le_of_eq | nope | 3 <= 3 (_)\nnodes:\n3 + 3 -> S1\n");
    let message = match bad {
        Ok(_) => panic!("a step that names no premise was accepted"),
        Err(e) => e,
    };
    assert!(
        message.contains("no step or input named `nope`"),
        "the refusal does not name the missing premise: {message}"
    );
}

/// Every rule the table declares has an arm that applies it.
///
/// A table entry with no arm would fall through to `unknown rule` at run time,
/// which is exactly the failure the table is supposed to make impossible. The
/// arguments here are nonsense on purpose: the check is that the reader gets past
/// the rule's name and fails somewhere else.
#[test]
fn every_declared_rule_has_an_arm() {
    let mut without_arm = Vec::new();
    for (name, args) in chain::rule_table() {
        let junk: Vec<&str> = (0..args).map(|_| "0").collect();
        let text = format!(
            "term:\n3 + 3\ninputs:\nsteps:\nS1 | {name} | {} | 3 <= 3 (_)\nnodes:\n3 + 3 -> S1\n",
            junk.join(" ")
        );
        if let Err(e) = chain::check_text(&text) {
            if e.contains("unknown rule") {
                without_arm.push(name);
            }
        }
    }
    assert!(
        without_arm.is_empty(),
        "these rules are declared and have no arm: {:?}",
        without_arm
    );
}
