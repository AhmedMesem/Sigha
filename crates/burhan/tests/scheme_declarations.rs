//! Every theorem in a report declares whether it is closed or a scheme.
//!
//! A theorem here is not always closed. `add_comm` is `forall n. n + m = m + n`
//! with `m` free: a scheme whose remaining parameter the `*_at` wrappers bind
//! before they use it. That is a legitimate design - the kernel refuses a free
//! variable in a hypothesis, so any such theorem can be closed with `all_intro`
//! and every consumer in the tree goes through a wrapper that does exactly that -
//! but it was never written down, so `add_cancel` (closed) and `add_comm` (open)
//! printed the same shape and a reader could not tell them apart.
//!
//! So each printed theorem declares its shape here, and this test holds the
//! declaration against the tree: a theorem with no declaration fails by name, a
//! declaration for a theorem that is gone fails by name, and a theorem whose
//! shape does not match its declaration fails with both shapes. There is no
//! default: a new theorem has to say which of the two it is.

use burhan::peano;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    /// No free variables: the statement stands on its own.
    Closed,
    /// Free variables the caller binds: a scheme, and the report says which.
    Scheme,
}

/// Every theorem a report prints, with the shape it is declared to have.
const DECLARED: &[(&str, Shape)] = &[
    ("add_zero", Shape::Closed),
    ("add_succ", Shape::Scheme),
    ("add_comm", Shape::Scheme),
    ("add_assoc", Shape::Scheme),
    ("mul_zero", Shape::Closed),
    ("mul_succ", Shape::Scheme),
    ("mul_comm", Shape::Scheme),
    ("mul_assoc", Shape::Closed),
    ("distrib", Shape::Scheme),
    ("add_cancel", Shape::Closed),
    // Landed with the pow batch and its two lemmas. Declared closed and held against
    // the tree by this test: it prints both shapes when a declaration is wrong.
    ("zero_sum_all", Shape::Closed),
    ("mul_distrib_right", Shape::Scheme),
    ("no_self_successor", Shape::Closed),
    ("pow_total", Shape::Closed),
    ("pow_add", Shape::Closed),
    ("pow_add_all", Shape::Closed),
    ("pow_associative", Shape::Closed),
    ("pow_monotone", Shape::Closed),
    // Landed in main after this gate was written: three cells from the `mul_cancel`
    // lane, each with its own binders and no free variable.
    ("mul_cancel", Shape::Closed),
    ("mul_distinct", Shape::Closed),
    ("mul_injective", Shape::Closed),
    // And two from the `divmod` lane, likewise closed.
    ("divmod_identity", Shape::Closed),
    ("divmod_total", Shape::Closed),
    ("le_add_right", Shape::Scheme),
    ("aligned16_stride", Shape::Scheme),
    ("aligned16_least", Shape::Scheme),
    ("ceil_two_costs_one", Shape::Scheme),
    ("ceil_two_covers", Shape::Scheme),
    ("mul_one", Shape::Scheme),
    ("mul_le_right", Shape::Scheme),
    ("picture_fits_budget", Shape::Scheme),
    ("luma_fits_budget", Shape::Scheme),
    ("add_le_left", Shape::Scheme),
    ("remainder_le_divisor", Shape::Scheme),
    ("quotient_le_dividend", Shape::Scheme),
    ("remainder_under_two", Shape::Scheme),
    ("remainder_le_one", Shape::Scheme),
    ("ceil_costs_one", Shape::Scheme),
    ("mask_is_the_fields_top", Shape::Closed),
    ("shift_entry_is_a_bit", Shape::Closed),
    ("two_positions_are_two_bits", Shape::Closed),
    ("ceil_by_eight_exists", Shape::Closed),
    ("le_refl", Shape::Scheme),
    ("zero_le", Shape::Scheme),
    ("lit_le", Shape::Closed),
    ("le_of_eq", Shape::Scheme),
    ("add_le_right", Shape::Scheme),
    ("mul_le_left", Shape::Scheme),
    ("le_trans", Shape::Scheme),
    ("le_congr_left", Shape::Scheme),
    ("le_congr_right", Shape::Scheme),
    ("z_refl", Shape::Scheme),
    ("z_sym", Shape::Scheme),
    ("z_add_congr", Shape::Scheme),
    ("z_trans", Shape::Scheme),
    ("pow_unique", Shape::Scheme),
    ("zero_or_succ_all", Shape::Closed),
    ("le_total", Shape::Closed),
    // The nine branches ahead of this commit prove four theorems a report prints.
    // Three are stated at free variables; `z_distinct` is the literal pair and
    // stands on its own.
    ("distrib_right", Shape::Scheme),
    ("add_distinct", Shape::Scheme),
    ("le_cancel_right", Shape::Scheme),
    ("le_antisym", Shape::Closed),
    ("le_antisym_at", Shape::Closed),
    ("le_antisym_of", Shape::Scheme),
    ("z_distinct", Shape::Closed),
];

/// The derived theorems `report()` prints, and whether the line says a variable
/// is free.
fn printed() -> Vec<(String, bool)> {
    let report = peano::report().expect("the report builds");
    let mut out = Vec::new();
    let mut in_derived = false;
    for line in report.lines() {
        let is_header = !line.starts_with(' ') && line.ends_with(':');
        if is_header {
            in_derived = line.starts_with("derived");
            continue;
        }
        if !in_derived {
            continue;
        }
        if let Some(rest) = line.strip_prefix("  ") {
            if let Some((name, statement)) = rest.split_once(": ") {
                out.push((name.to_string(), statement.contains(" free]")));
            }
        }
    }
    out
}

/// Every printed theorem is declared, and the declaration matches the tree.
#[test]
fn every_printed_theorem_declares_its_shape() {
    let printed = printed();
    assert!(
        printed.len() > 30,
        "the report printed only {} derived theorems, so this is not reading it",
        printed.len()
    );

    let mut undeclared = Vec::new();
    let mut wrong = Vec::new();
    for (name, free_note) in &printed {
        match DECLARED.iter().find(|(n, _)| n == name) {
            None => undeclared.push(name.clone()),
            Some((_, shape)) => {
                let measured = if *free_note { Shape::Scheme } else { Shape::Closed };
                if *shape != measured {
                    wrong.push((name.clone(), *shape, measured));
                }
            }
        }
    }
    let stale: Vec<String> = DECLARED
        .iter()
        .map(|(n, _)| n.to_string())
        .filter(|n| !printed.iter().any(|(p, _)| p == n))
        .collect();

    assert!(
        undeclared.is_empty(),
        "these theorems are printed and declare no shape: {:?}",
        undeclared
    );
    assert!(
        stale.is_empty(),
        "these theorems are declared and printed by nothing: {:?}",
        stale
    );
    assert!(
        wrong.is_empty(),
        "these theorems do not have the shape they declare: {:?}",
        wrong
    );
}

/// The count is stated here so the shape of the tree is visible at a glance.
#[test]
fn the_tree_is_mostly_schemes_and_that_is_written_down() {
    let schemes = DECLARED.iter().filter(|(_, s)| *s == Shape::Scheme).count();
    let closed = DECLARED.len() - schemes;
    assert_eq!(
        (closed, schemes),
        (26, 39),
        "the tree has {} closed theorems and {} schemes; this line says what it is so a change is visible",
        closed,
        schemes
    );
}
