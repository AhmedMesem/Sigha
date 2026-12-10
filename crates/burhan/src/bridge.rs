//! Type bridges: what the compiler guarantees, kept apart from what is proved.
//!
//! Nothing here is a theorem and nothing here is an axiom. A bridge is a fact
//! about a Rust type that the compiler enforces, named so that every proof
//! leaning on it says so. The count in `peano::report` keeps them in their own
//! category: "15 axioms + bridge", never "16".

/// A `u32` is at most `2^32 - 1`. The compiler enforces the range, so this is
/// not proved and not assumed: it is read off the type. A proof that bounds a
/// product by a `u32` says it used this.
pub const U32_MAX: u64 = u32::MAX as u64;

/// Every bridge, as it is printed: the name, the claim, and who guarantees it.
pub fn report() -> Vec<(&'static str, String)> {
    vec![(
        "u32_max",
        format!("a u32 is at most {} (guaranteed by the compiler, not proved)", U32_MAX),
    )]
}
