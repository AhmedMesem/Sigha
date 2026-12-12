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

// The macro itself lives in `sigha-guardmax`, the crate every one of these layers
// already sits above and the only one with no dependencies of its own. It used to
// be defined here, which meant a crate that only wanted the declaration had to
// depend on all of `sigha-base` - and when this crate started depending on
// `sigha-limits` and on `sigha-inflate`, that dependency came back the other way
// and the two crates depended on each other. The declaration is a statement that
// expands to nothing; the crate that owns it needs to own nothing else.
