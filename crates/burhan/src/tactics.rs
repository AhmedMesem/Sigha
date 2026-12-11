//! Tactics: sugar over the rules, and nothing else.
//!
//! A tactic here expands to calls the kernel already checks, so nothing it builds
//! is a theorem a rule would refuse. None of them adds a rule, none widens
//! `TRUSTED`, and none of them searches: each one is a fixed sequence written
//! once instead of at every site.
//!
//! Measured on the tree before they existed: 87 proof functions carry 861 rule
//! calls in 1858 lines, and the binder plumbing alone was 23 chains of
//! `all_elim` (35 lines) and 25 chains of `all_intro` (34 lines) - the same two
//! shapes, written out by hand 48 times.

/// Instantiate a quantified theorem at a list of terms: `all_elim`, repeated.
///
/// ```ignore
/// let t = at!(pow_add_all()?, a, p, x, q, y)?;   // five lines before
/// ```
#[macro_export]
macro_rules! at {
    ($t:expr, $($term:expr),+ $(,)?) => {{
        let mut __thm = $t;
        $(
            __thm = $crate::kernel::all_elim(&__thm, $term)?;
        )+
        ::core::result::Result::<_, $crate::kernel::Error>::Ok(__thm)
    }};
}

/// Close a theorem over a list of variable names: `all_intro`, repeated.
///
/// ```ignore
/// let t = close!(t, "__px", "__pp", "__pa")?;   // three lines before
/// ```
#[macro_export]
macro_rules! close {
    ($t:expr, $($name:expr),+ $(,)?) => {{
        let mut __thm = $t;
        $(
            __thm = $crate::kernel::all_intro($name, &__thm)?;
        )+
        ::core::result::Result::<_, $crate::kernel::Error>::Ok(__thm)
    }};
}

#[cfg(test)]
mod tests {
    use crate::kernel::*;
    use crate::peano;

    /// `at!` is `all_elim` repeated: the same theorem, instantiated at the same
    /// terms, and the kernel checks every step.
    #[test]
    fn at_is_all_elim_repeated() -> Result<(), Error> {
        let (x, y) = (Expr::var("x"), Expr::var("y"));
        let by_hand = all_elim(&all_elim(&peano::mul_assoc()?, &x)?, &y)?;
        let by_tactic = at!(peano::mul_assoc()?, &x, &y)?;
        assert_eq!(peano::show(by_hand.concl()), peano::show(by_tactic.concl()));
        Ok(())
    }

    /// `close!` is `all_intro` repeated, in the order it is given.
    #[test]
    fn close_is_all_intro_repeated() -> Result<(), Error> {
        let inner = peano::add_zero()?;
        // The tree writes these chains innermost first, so the last name is the
        // outermost binder; the tactic keeps that order.
        let by_hand = all_intro("y", &all_intro("x", &inner)?)?;
        let by_tactic = close!(inner, "x", "y")?;
        assert_eq!(peano::show(by_hand.concl()), peano::show(by_tactic.concl()));
        Ok(())
    }
}
