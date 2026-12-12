//! burhan: a proof checker for natural-number arithmetic.
//!
//! Trust base: the `kernel` module only. `Thm` has private fields, so a theorem
//! can only come from a kernel rule, and every rule checks its own premises.
//! Semantics: unbounded naturals (u128 with checked arithmetic; a kernel step
//! that would overflow u128 is refused, never wrapped).
//! Not trusted: everything else, including the proof search, which is the caller,
//! and the chain reader, which only recomputes steps the kernel can check.
//!
//! Definitions (`defs`) are notation, not truth: a table of `name | parameters |
//! body` is checked for arity, free variables, self-reference and cycles, every
//! application is unfolded before a rule sees the term, and `mk` refuses a
//! theorem that still names one. `peano::TRUSTED` does not grow.

pub mod bounds;
pub mod bits;
pub mod bridge;
pub mod cells;
pub mod chain;
pub mod contracts;
pub mod defs;
pub mod divmod;
pub mod kernel;
pub mod machine;
pub mod neg;
pub mod order;
pub mod peano;
pub mod pi;
pub mod pow;
pub mod prove;
pub mod tiff;
pub mod total;
pub mod tactics;
pub mod z;
pub mod zorder;
pub mod source;
pub mod environment;

pub use kernel::{Error, Expr, Prop, Thm};
