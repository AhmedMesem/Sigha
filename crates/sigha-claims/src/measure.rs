//! `measured!`: one claim about what a measurement must find, written once,
//! expanded into the two things that have to agree about it.
//!
//! `claim!` is about a cast: the arithmetic decides whether it can lose a bit, so
//! the claim is a number and the kernel can prove it. Most of what this tree does
//! is not a cast. A writer and a reader are put against each other, and the claim
//! is "what went in comes back", which no ceiling settles: it is decided by
//! running the two against each other on inputs somebody chose.
//!
//! So a measurement claim carries what a cast claim carries - an id, a site, one
//! sentence, the thing that would refute it - plus the two things only a
//! measurement has: the families of case it speaks for, and the function that
//! runs them. The macro expands that into a registry entry and a `#[test]` that
//! calls the function and judges the rows it produced. One source, so the claim
//! cannot describe a measurement nobody runs.
//!
//! ```text
//! measured! {
//!     tiff_grid_roundtrip,
//!     site: "tests/tiff_writer_roundtrip.rs::grid",
//!     claim: "every picture the writer carries comes back sample for sample",
//!     falsifier: "any sample differs, or the reader refuses bytes the writer wrote",
//!     covers: ["grid:"],
//!     measure: grid,
//! }
//! ```
//!
//! `covers` is the list of case families the claim speaks for, as prefixes of a
//! row's case. A row whose family no claim covers is not quietly folded into
//! "some test failed": it stays unfiled, it is counted as `neither`, and the test
//! says so. That count is the whole point. A measurement can always be extended
//! to a family nobody wrote a claim about, and the moment it is, the run tells
//! you the theory is behind the code.
//!
//! What a measurement claim cannot do is prove anything. Where the claim behind a
//! family is arithmetic - the byte count of a strip, the offset a field holds -
//! `proves` names the kernel theorem that settles it, and the claim is only as
//! strong as that link. Where nothing in the kernel reaches it, `proves` is
//! absent and the claim is a record of what has been measured, not of what is
//! known.

// `pub` because a measurement's own module reaches its input and output types
// through here, and a test crate that writes a measurement should not have to
// import from two paths to do it.
pub use crate::row::{Measure, Outcome, Row};
use crate::row::{Filing, Report};

/// A defect written down, so a row can be filed against it instead of against a
/// claim.
///
/// The row names the id and nothing else. Whether the defect is still open lives
/// here, in one place: a row that carried its own `open` flag would be a second
/// copy of the same fact, and the copy nobody reads is the one that goes stale -
/// which is the reason `casts.txt` refuses a claim written both by hand and by a
/// macro.
#[derive(Clone, Copy, Debug)]
pub struct Bug {
    /// The id a row files against.
    pub id: &'static str,
    /// What should be true, in one sentence. A bug that cannot say what it
    /// breaks is a complaint.
    pub claim: &'static str,
    /// Whether the defect is still there. A row against a bug that is not open is
    /// a regression.
    pub open: bool,
}

/// One claim about a measurement: what it says, what would refute it, and which
/// cases it speaks for.
#[derive(Clone, Copy, Debug)]
pub struct Measurement {
    /// The claim's name, which is also the name of the module and its test.
    pub id: &'static str,
    /// Where the measurement lives: `path::function`.
    pub site: &'static str,
    /// The claim itself, in one sentence.
    pub claim: &'static str,
    /// The observation that would refute it. A claim that cannot say which
    /// observation would break it is not a claim about the world.
    pub falsifier: &'static str,
    /// The case families this claim speaks for, as prefixes of a row's case.
    pub covers: &'static [&'static str],
    /// The kernel theorem behind the claim, where the claim is arithmetic.
    pub proves: Option<&'static str>,
}

impl Measurement {
    /// Whether this claim speaks for a case.
    pub fn covers_case(&self, case: &str) -> bool {
        self.covers.iter().any(|p| case.starts_with(p))
    }
}

/// Run a measurement, file its rows against the claims that speak for them, and
/// hold the run to what the row counts mean.
///
/// Filing is a lookup, not an assertion: a row's family is matched against the
/// claims in `registry`, and the first claim that covers it accounts for it. A
/// row no claim covers stays unfiled even when a bug id was written on it, and
/// the run fails - a bug id for a case no claim covers is a note, not a theory.
pub fn judge(
    registry: &[&Measurement],
    bugs: &[Bug],
    test: &'static str,
    file: &'static str,
    mut measure: Measure,
) -> Outcome {
    refuse_two_claims_on_one_family(registry);
    for row in &mut measure.rows {
        if row.filed == Filing::Unfiled
            && let Some(m) = registry.iter().find(|m| m.covers_case(&row.case))
        {
            row.filed = Filing::Claim(m.id);
        }
    }
    Report::new(test, file).of(measure).finish(bugs)
}

/// Refuse a registry where one case family is spoken for twice.
///
/// Filing takes the first claim whose `covers` matches a row, so a second claim
/// over the same family can never be refuted by anything: it is a claim that
/// cannot fail, sitting in the registry looking like the others. Two families
/// overlap when one prefix is a prefix of the other, and a case in the longer one
/// would then match both, so that is refused too.
///
/// This is `casts`' rule in a different place: a claim that exists twice is a
/// claim where one copy is the one nobody compiles.
fn refuse_two_claims_on_one_family(registry: &[&Measurement]) {
    for (i, a) in registry.iter().enumerate() {
        for b in registry.iter().skip(i + 1) {
            for pa in a.covers {
                for pb in b.covers {
                    if pa.starts_with(pb) || pb.starts_with(pa) {
                        panic!(
                            "claims `{}` and `{}` both speak for `{pa}` / `{pb}`: a row in that family is filed against whichever is read first, and the other can never be refuted. One family, one claim",
                            a.id, b.id
                        );
                    }
                }
            }
        }
    }
}

/// The words a run's counts have to be read with, in one place so every test
/// that measures says the same thing.
pub fn verdict(outcome: &Outcome) -> Option<String> {
    if outcome.unknown_bugs > 0 {
        return Some(format!(
            "{} rows name a bug no registry holds: the id was typed, not written down, so nothing says what it breaks or whether it is still open",
            outcome.unknown_bugs
        ));
    }
    if outcome.neither > 0 {
        return Some(format!(
            "{} rows are neither a claim nor a bug: something was measured, the tree disagreed, and no claim or bug accounts for it",
            outcome.neither
        ));
    }
    if outcome.claims > 0 {
        return Some(format!(
            "{} rows refute the claims that cover them: the claim is false until the code or the claim changes",
            outcome.claims
        ));
    }
    if outcome.regressions > 0 {
        return Some(format!(
            "{} rows are filed against bugs marked fixed: the defect is back",
            outcome.regressions
        ));
    }
    None
}

/// The row a case produces, with the filing left to the registry.
///
/// A helper rather than a `Row::new` call at every site so the four fields are
/// always in the same order: a row with a missing field is the failure mode this
/// whole file exists to stop.
pub fn row_of(case: &str, input: &str, expected: &str, actual: &str) -> Row {
    Row::new(case.to_string(), input.to_string(), expected.to_string(), actual.to_string())
}

/// One claim about a measurement, and the test that holds the tree to it.
#[macro_export]
macro_rules! measured {
    ($id:ident, site: $site:expr, claim: $claim:expr, falsifier: $falsifier:expr, covers: $covers:expr, measure: $measure:path $(,)?) => {
        $crate::measured_as!($id, $site, $claim, $falsifier, $covers, None, $measure);
    };
    ($id:ident, site: $site:expr, claim: $claim:expr, falsifier: $falsifier:expr, covers: $covers:expr, measure: $measure:path, proves: $proves:expr $(,)?) => {
        $crate::measured_as!($id, $site, $claim, $falsifier, $covers, Some($proves), $measure);
    };
}

/// The one expansion both forms of `measured!` go through.
#[doc(hidden)]
#[macro_export]
macro_rules! measured_as {
    ($id:ident, $site:expr, $claim:expr, $falsifier:expr, $covers:expr, $proves:expr, $measure:path $(,)?) => {
        #[doc = concat!("The claim `", stringify!($id), "`, and the measurement that holds the tree to it.")]
        pub mod $id {
            // The case families and the measurement are written where the claim
            // is, and this module is one level below that.
            #[allow(unused_imports)]
            use super::*;

            /// The claim, as the registry reads it.
            pub static MEASUREMENT: $crate::Measurement = $crate::Measurement {
                id: stringify!($id),
                site: $site,
                claim: $claim,
                falsifier: $falsifier,
                covers: $covers,
                proves: $proves,
            };

            #[test]
            fn the_measurement_leaves_no_row_unfiled() {
                let m = &MEASUREMENT;
                assert!(
                    !m.claim.trim().is_empty(),
                    "{}: a measurement claim has to say what it claims",
                    m.id
                );
                assert!(
                    !m.falsifier.trim().is_empty(),
                    "{}: a measurement claim has to say which observation would refute it",
                    m.id
                );
                assert!(
                    m.site.contains("::"),
                    "{}: the site is keyed `path::function`",
                    m.id
                );
                assert!(
                    !m.covers.is_empty(),
                    "{}: a claim that speaks for no case family covers nothing and can never be refuted",
                    m.id
                );
                let outcome = $crate::judge(super::MEASUREMENTS, super::BUGS, m.id, file!(), $measure());
                if let Some(why) = $crate::verdict(&outcome) {
                    panic!("{}: {why} (rows: {})", m.id, outcome.path);
                }
            }
        }
    };
}

/// Every measurement claim a crate makes, in one list the run can read.
#[macro_export]
macro_rules! measurements_list {
    ($($id:ident),* $(,)?) => {
        /// Every measurement claim this crate makes.
        pub static MEASUREMENTS: &[&$crate::Measurement] = &[$(&$id::MEASUREMENT),*];
    };
}

/// Every defect a crate has written down, in one list the run reads.
///
/// A row filed against a bug id that is not here is counted as an unknown bug and
/// fails the run: "a claim or a bug" is only a rule if the second half is held to
/// a list the way the first half is.
#[macro_export]
macro_rules! bugs_list {
    ($(($id:literal, $claim:literal, $open:literal)),* $(,)?) => {
        /// Every defect this crate has written down.
        pub static BUGS: &[$crate::Bug] = &[$($crate::Bug { id: $id, claim: $claim, open: $open }),*];
    };
}
