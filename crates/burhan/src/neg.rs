//! Negation, as notation over the arrow.
//!
//! `not p` is `p -> False`. That is the whole definition: `imp_intro` states a
//! negation by discharging `p` and leaving `False`, `imp_elim` uses one against a
//! proof of `p`, and neither is a new rule. What a negation needs from the kernel
//! is a way to reach `False`, and that is `succ_ne_zero`.
//!
//! This module stays intuitionistic. `p or not p` is not provable here and is
//! not meant to be, and neither is `not (not p) -> p`.

use crate::kernel::{imp_elim, imp_intro, Error, Prop, Thm};

/// `not p`, as the proposition `p -> False`.
pub fn not(p: &Prop) -> Prop {
    Prop::Imp(Box::new(p.clone()), Box::new(Prop::False))
}

/// `not p` from a proof of `False` under the hypothesis `p`.
///
/// The premise has to end at `False`; a theorem about something else discharged
/// under `p` is an arrow to that something else, not a negation.
pub fn not_intro(p: &Prop, t: &Thm) -> Result<Thm, Error> {
    if *t.concl() != Prop::False {
        return Err(Error::Shape("not_intro needs a proof of False"));
    }
    imp_intro(p, t)
}

/// `False` from a negation and a proof of the proposition it negates.
pub fn not_elim(t: &Thm, s: &Thm) -> Result<Thm, Error> {
    match t.concl() {
        Prop::Imp(_, q) if **q == Prop::False => imp_elim(t, s),
        _ => Err(Error::Shape("not_elim needs a negation")),
    }
}
