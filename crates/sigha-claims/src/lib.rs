//! `claim!`: one claim about a narrowing cast, written once, expanded into the
//! two things that have to agree about it.
//!
//! The row in `gates/laws/casts.txt` and the arithmetic behind it were two
//! documents written by hand, and the half that never runs is the half that goes
//! stale: 1815 of the 1888 rows in that file say `legacy: not examined`, which
//! is a row nobody has checked since the day the list was cut. A claim written
//! here expands to both halves from one source: a `#[test]` that runs with the
//! crate it is about, and a `Claim` the gate reads out of the crate's `CLAIMS`.
//!
//! ```text
//! claim! {
//!     zip_member_bytes_fit_u32,
//!     site: "crates/sigha-formats/src/zip_write.rs::add_entry | self.central.extend_from_slice(&(bytes.len() as u32).to_le_bytes());",
//!     claim: "a member's length is measured into the u32 the central directory holds",
//!     limit: "`MAX_BYTES` (u32::MAX): add_entry refuses a member past it before it writes the header",
//!     ceiling: MAX_BYTES as u128,
//!     fits: u32,
//! }
//! ```
//!
//! Three things follow from that, and the first two are checked rather than
//! promised:
//!
//! - The ceiling fits the field, at compile time. A claim whose ceiling does not
//!   fit does not build, so the arithmetic cannot be written down wrong and left
//!   in the tree.
//! - The number that would falsify the claim is the field's maximum plus one, and
//!   the generated test pins it: "the ceiling is below the falsifier" is a fact
//!   about this claim and this field, not a sentence somebody typed.
//! - The row the gate reads is the same sentence the test is about.
//!
//! What the macro cannot check is that the code reaches the cast with a value at
//! or below the ceiling. That is the guard's job, and a claim that rests on one
//! names it in `limit:`. Where the guard cannot be exercised at the falsifying
//! value - a four-gigabyte member is not a test anybody can afford - the claim is
//! arithmetic and only arithmetic, it says so, and the guard stays a review item.
//! Naming that boundary is the point: a claim that quietly covers less than the
//! row it replaces is the failure this whole file is about.

/// Which of the list's reasons a claim is written as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A guard makes the cast safe, and the claim names the guard.
    Limit,
    /// It cannot lose a bit, and the claim says why.
    Cannot,
}

impl Kind {
    /// The word a row in `gates/laws/casts.txt` starts with.
    pub const fn word(self) -> &'static str {
        match self {
            Kind::Limit => "limit",
            Kind::Cannot => "cannot",
        }
    }
}

/// The field a narrowing cast writes into: the largest value it holds, and the
/// name it goes by in a failure message.
pub trait Field {
    /// The largest value the field holds.
    const MAX: u128;
    /// The field's name in the source.
    const NAME: &'static str;
}

impl Field for u8 {
    const MAX: u128 = u8::MAX as u128;
    const NAME: &'static str = "u8";
}

impl Field for u16 {
    const MAX: u128 = u16::MAX as u128;
    const NAME: &'static str = "u16";
}

impl Field for u32 {
    const MAX: u128 = u32::MAX as u128;
    const NAME: &'static str = "u32";
}

impl Field for u64 {
    const MAX: u128 = u64::MAX as u128;
    const NAME: &'static str = "u64";
}

impl Field for usize {
    const MAX: u128 = usize::MAX as u128;
    const NAME: &'static str = "usize";
}

/// One claim, as the macro writes it down: what it is about, what it says, and
/// the two numbers that decide whether it holds.
#[derive(Clone, Copy, Debug)]
pub struct Claim {
    /// The claim's name, which is also the name of its test module.
    pub id: &'static str,
    /// The cast the claim is about, keyed the way `gates/laws/casts.txt` keys a
    /// row: `path::fn | the code on the line`.
    pub site: &'static str,
    /// The claim itself, in one sentence.
    pub claim: &'static str,
    /// Which of the list's reasons this claim is written as.
    pub kind: Kind,
    /// The guard that makes it safe, or the reason it cannot lose a bit.
    pub why: &'static str,
    /// The largest value the cast can see, as the claim's author bounded it.
    pub ceiling: u128,
    /// The largest value the field it is cast to holds.
    pub field_max: u128,
    /// The field's name in the source.
    pub field: &'static str,
}

impl Claim {
    /// The first value the field cannot hold: the number that would falsify the
    /// claim if the cast could see it.
    pub const fn falsifier(&self) -> u128 {
        self.field_max + 1
    }

    /// Whether the ceiling is a value the field holds.
    pub const fn holds(&self) -> bool {
        self.ceiling <= self.field_max
    }

    /// The reason as a row in `gates/laws/casts.txt` writes it.
    pub fn reason(&self) -> String {
        format!("{}: {}", self.kind.word(), self.why)
    }
}

/// Write one claim, and get its test and its row from the same sentence.
///
/// The ceiling is evaluated at compile time and the claim refuses to build if it
/// does not fit `fits`, so the arithmetic cannot be wrong and quiet.
///
/// Two forms, because a row in the list is written one of two ways: `limit:` with
/// the guard that makes the cast safe, or `cannot:` with the reason it cannot
/// lose a bit at all.
#[macro_export]
macro_rules! claim {
    ($id:ident, site: $site:expr, claim: $claim:expr, limit: $why:expr, ceiling: $ceiling:expr, fits: $fits:ty $(,)?) => {
        $crate::claim_as!($id, $site, $claim, $crate::Kind::Limit, $why, $ceiling, $fits);
    };
    ($id:ident, site: $site:expr, claim: $claim:expr, cannot: $why:expr, ceiling: $ceiling:expr, fits: $fits:ty $(,)?) => {
        $crate::claim_as!($id, $site, $claim, $crate::Kind::Cannot, $why, $ceiling, $fits);
    };
}

/// The one expansion both forms of `claim!` go through.
#[doc(hidden)]
#[macro_export]
macro_rules! claim_as {
    ($id:ident, $site:expr, $claim:expr, $kind:expr, $why:expr, $ceiling:expr, $fits:ty $(,)?) => {
        #[doc = concat!("The claim `", stringify!($id), "`, and the test that holds it to its numbers.")]
        pub mod $id {
            // The ceiling is an expression written where the claim is, and the
            // expansion is one module deeper than that. This brings the names the
            // claim module imported into the scope the ceiling is evaluated in, so
            // a claim can say `MAX_BYTES` instead of `crate::zip_write::MAX_BYTES`.
            #[allow(unused_imports)]
            use super::*;

            /// The largest value the cast can see.
            pub const CEILING: u128 = $ceiling;
            /// The claim, as the gate reads it.
            pub static CLAIM: $crate::Claim = $crate::Claim {
                id: stringify!($id),
                site: $site,
                claim: $claim,
                kind: $kind,
                why: $why,
                ceiling: CEILING,
                field_max: <$fits as $crate::Field>::MAX,
                field: <$fits as $crate::Field>::NAME,
            };

            // The arithmetic is checked before the code is built, not when
            // somebody remembers to run a command: a ceiling that does not fit
            // the field it is cast to is a claim that is false, and a false claim
            // does not compile.
            const _: () = assert!(
                CEILING <= <$fits as $crate::Field>::MAX,
                "this claim's ceiling does not fit the field it names"
            );

            #[test]
            fn the_ceiling_fits_and_the_next_number_does_not() {
                let c = &CLAIM;
                assert!(
                    c.holds(),
                    "{}: the ceiling {} is past the largest {} ({}), so the cast can lose bits",
                    c.id, c.ceiling, c.field, c.field_max
                );
                // The number that would falsify the claim is the first value the
                // field cannot hold. A claim that cannot say which number would
                // break it is not a claim about a cast; it is a slogan.
                assert_eq!(
                    c.falsifier(),
                    <$fits as $crate::Field>::MAX + 1,
                    "{}: the falsifier is the first value {} cannot hold",
                    c.id, c.field
                );
                assert!(
                    c.ceiling < c.falsifier(),
                    "{}: the ceiling {} is not below the falsifier {}",
                    c.id, c.ceiling, c.falsifier()
                );
                assert!(
                    !c.why.trim().is_empty(),
                    "{}: a claim has to name the guard that makes it safe, or the reason it cannot lose a bit",
                    c.id
                );
                assert!(
                    c.site.contains(" | "),
                    "{}: the site is keyed `path::fn | the code on the line`",
                    c.id
                );
            }
        }
    };
}

/// Every claim a crate makes, in one list the gate can read.
///
/// The ids are written a second time here, which is the price of a registry with
/// no linker tricks and no dependency. A claim left out of this list is not
/// silent: the cast it was written about is then covered by no row at all, and
/// `cargo xtask casts` refuses the tree with that site named. The gate fails
/// closed on exactly this mistake, which is why the second list is allowed to
/// exist.
#[macro_export]
macro_rules! claims_list {
    ($($id:ident),* $(,)?) => {
        /// Every claim this crate makes.
        pub static CLAIMS: &[&$crate::Claim] = &[$(&$id::CLAIM),*];
    };
}

/// Rows: what a measurement says when it does not match, and the count of what
/// nothing accounts for.
pub mod row;
/// `measured!`: a claim about what a measurement must find, and the test that
/// runs it.
pub mod measure;

pub use measure::{judge, verdict, Bug, Measurement};
pub use row::{Filing, Measure, Outcome, Report, Row, Tree};
