//! burhan: a proof checker for natural-number arithmetic.
//!
//! Trust base: the `kernel` module only. `Thm` has private fields, so a theorem
//! can only come from a kernel rule, and every rule checks its own premises.
//! Semantics: unbounded naturals (u128 with checked arithmetic; a kernel step
//! that would overflow u128 is refused, never wrapped).
//! Not trusted: everything else, including the proof search, which is the caller,
//! and the chain reader, which only recomputes steps the kernel can check.

pub mod bridge;
pub mod chain;
pub mod divmod;
pub mod kernel;
pub mod machine;
pub mod order;
pub mod peano;

pub use kernel::{Error, Expr, Prop, Thm};
