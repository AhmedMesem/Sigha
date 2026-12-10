//! Type bridges: what the compiler guarantees, kept apart from what is proved.
//!
//! Nothing here is a theorem and nothing here is an axiom. A bridge is a fact
//! about a Rust type that the compiler enforces, named so that every proof
//! leaning on it says so. The count in `peano::report` keeps them in their own
//! category: "15 axioms + bridge", never "16".

/// A `u16` is at most `2^16 - 1`. The compiler enforces the range.
pub const U16_MAX: u64 = u16::MAX as u64;

/// A `u32` is at most `2^32 - 1`. The compiler enforces the range, so this is
/// not proved and not assumed: it is read off the type. A proof that bounds a
/// product by a `u32` says it used this.
pub const U32_MAX: u64 = u32::MAX as u64;

/// A `usize` is at most `2^64 - 1` **on a 64-bit target**, and this bridge is
/// the only one that depends on the target: on a 32-bit build the number is
/// wrong. The compile error below fires there instead of the number lying.
#[cfg(target_pointer_width = "64")]
pub const USIZE_MAX: u64 = u64::MAX;

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "bridge::USIZE_MAX is stated for a 64-bit target; state it for this target before using it"
);

/// Every bridge, as it is printed: the name, the claim, and who guarantees it.
pub fn report() -> Vec<(&'static str, String)> {
    vec![(
        "u16_max",
        format!("a u16 is at most {} (guaranteed by the compiler, not proved)", U16_MAX),
    ),
    (
        "usize_max",
        format!("a usize is at most {} on a 64-bit target (target assumption, checked at build time)", USIZE_MAX),
    ),
    (
        "u32_max",
        format!("a u32 is at most {} (guaranteed by the compiler, not proved)", U32_MAX),
    )]
}
