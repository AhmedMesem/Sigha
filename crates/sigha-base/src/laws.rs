//! The law declarations: `law!`.
//!
//! A law is a decision about one place in the code. This narrowing cast is safe
//! because the ceiling bounds it; this `_` arm answers for a shape the matcher
//! does not know; this function may only be called from here. The record used to
//! be a row in `gates/laws/*.txt`, keyed by `file:line`, and a row is a claim
//! about a line that moves: the lists said so themselves, and re-keying rows
//! after an edit above them is a chore that leaves the ones nobody noticed.
//!
//! `law!` is the same decision, written where the code is. Its position is the
//! record: `cargo xtask laws --check` reads the declarations out of the source,
//! refuses a site that carries none, and refuses a declaration that sits where
//! no site is.
//!
//! The macro has one arm per law, so a law's name that is not one of them does
//! not compile on the line that wrote it. What it leaves behind is empty: a
//! declaration says where it is, not what it holds, and the law's own doc says
//! what the site is allowed to do.
//!
//! It is a statement, not an item, so it goes inside the arm or the block the
//! law is about, and it changes nothing about what that code does.
//!
//! `limits` is the one law whose declaration carries a word of its own:
//! `law!(limits, witness, "the witness must name the input")` is the row the list
//! used to hold, written at the statement the limit is in. The word is one of the
//! classes the gate knows, or `unclassified`, which says the site has been found
//! and not yet read - a fact, not an absence.
//!
//! Three laws carry a sentence the gate computes, and there the declaration
//! holds the same sentence: `law!(halfmb, "...")` sits at the write the law is
//! about and states why that write is allowed, `law!(kinds, "...")` sits on the
//! kind table's row and states the defect that row carries. A sentence that no
//! site computes is a declaration about nothing, and the gate says so. `lzw` is
//! declared by position alone: the declaration sits in the function that calls
//! the decoder, and the list of callers is what the law is.

/// One site's decision, at the site.
///
/// ```ignore
/// _ => { law!(catchall); Ok(None) }
/// ```
///
/// ```ignore
/// law!(halfmb, "the write is loop-carried and comes after the call");
/// st.mvd_abs[0][i] = dx.unsigned_abs();
/// ```
#[macro_export]
macro_rules! law {
    (catchall) => {
        const _: () = ();
    };
    (lzw) => {
        const _: () = ();
    };
    (halfmb, $why:literal) => {
        const _: () = ();
    };
    (kinds, $what:literal) => {
        const _: () = ();
    };
    // A limit site: the class is the declaration's own word, so a site's class
    // cannot live in a file beside it. `unclassified` is a word too - it says
    // nobody has read this one yet, which is a fact and not an absence.
    // `not-a-limit` is one of the classes the list always allowed, and a hyphen is
    // not an identifier: the word needs arms of its own so a site can say it where
    // the site is, spelled the way the vocabulary spells it.
    (limits, not-a-limit) => {
        const _: () = ();
    };
    (limits, not-a-limit, $why:literal) => {
        const _: () = ();
    };
    (limits, $class:ident) => {
        const _: () = ();
    };
    (limits, $class:ident, $why:literal) => {
        const _: () = ();
    };
}
