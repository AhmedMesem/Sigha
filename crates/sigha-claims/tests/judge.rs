//! What the run does with a row, and what it refuses.
//!
//! The rule is "a row is either a claim or a bug", and each half is held to a
//! list. The claim half is a lookup in `MEASUREMENTS`. The bug half was a string
//! typed into the row until these tests existed: a row could name a defect
//! nobody had written down and the run would pass, which is the same hole as an
//! unfiled row with a nicer name on it.

use sigha_claims::{judge, measure::row_of, Bug, Measure, Measurement};

/// One claim, over one case family, with no theorem behind it.
static GRID: Measurement = Measurement {
    id: "grid",
    site: "tests/judge.rs::GRID",
    claim: "a picture comes back as it went in",
    falsifier: "one sample differs",
    covers: &["grid:"],
    proves: None,
};

/// One measurement that produced one row, filed as given.
fn one_row(filed: impl FnOnce(sigha_claims::Row) -> sigha_claims::Row) -> Measure {
    let mut m = Measure { cases: 1, rows: Vec::new() };
    m.push(filed(row_of(
        "grid:Rgb8 1x1",
        "Rgb8 1x1 built by rgb8",
        "the same picture back",
        "went in as Rgb8, came back as Rgb8 with 1 sample different",
    )));
    m
}

#[test]
fn a_bug_id_nobody_wrote_down_is_refused() {
    // The row says it is filed. The registry has never heard of it.
    let measure = one_row(|r| r.bug("tiff-not-a-bug"));
    let outcome = judge(&[&GRID], &[], "judge::unknown_bug", file!(), measure);
    assert_eq!(outcome.unknown_bugs, 1, "a bug id that no registry holds is counted");
    assert!(!outcome.clean(), "a run with a row filed against nothing must not be clean");
    let why = sigha_claims::verdict(&outcome).expect("the run has to say why it failed");
    assert!(
        why.contains("name a bug no registry holds"),
        "the failure does not name the hole it is about: {why}"
    );
}

#[test]
fn an_open_bug_is_a_row_that_does_not_fail_the_run() {
    static BUGS: [Bug; 1] = [Bug {
        id: "tiff-drops-alpha",
        claim: "the writer refuses a picture whose layout it has no tag for",
        open: true,
    }];
    let measure = one_row(|r| r.bug("tiff-drops-alpha"));
    let outcome = judge(&[&GRID], &BUGS, "judge::open_bug", file!(), measure);
    assert_eq!(outcome.bugs, 1);
    assert_eq!(outcome.unknown_bugs, 0);
    assert_eq!(outcome.regressions, 0);
    assert!(outcome.clean(), "a defect that is written down and open is not a failure of the run");
}

#[test]
fn a_bug_marked_fixed_that_comes_back_is_a_regression() {
    static BUGS: [Bug; 1] = [Bug {
        id: "tiff-drops-alpha",
        claim: "the writer refuses a picture whose layout it has no tag for",
        open: false,
    }];
    let measure = one_row(|r| r.bug("tiff-drops-alpha"));
    let outcome = judge(&[&GRID], &BUGS, "judge::fixed_bug", file!(), measure);
    assert_eq!(outcome.regressions, 1);
    assert!(!outcome.clean(), "a fixed defect that is back is a failure");
    let why = sigha_claims::verdict(&outcome).expect("the run has to say why it failed");
    assert!(why.contains("marked fixed"), "the failure does not name the regression: {why}");
}

#[test]
fn a_row_no_claim_covers_is_neither() {
    let measure = one_row(|r| r);
    let outcome = judge(&[], &[], "judge::neither", file!(), measure);
    assert_eq!(outcome.neither, 1);
    assert!(!outcome.clean());
    let why = sigha_claims::verdict(&outcome).expect("the run has to say why it failed");
    assert!(why.contains("neither a claim nor a bug"), "the failure does not name the hole: {why}");
}

#[test]
fn a_row_a_claim_covers_is_filed_against_it_and_refutes_it() {
    let measure = one_row(|r| r);
    let outcome = judge(&[&GRID], &[], "judge::refuted", file!(), measure);
    assert_eq!(outcome.claims, 1, "the row is filed against the claim that speaks for its family");
    assert!(!outcome.clean(), "a refuted claim is a failure");
}

#[test]
#[should_panic(expected = "can never be refuted")]
fn two_claims_over_one_family_are_refused() {
    static WIDER: Measurement = Measurement {
        id: "grid_wider",
        site: "tests/judge.rs::WIDER",
        claim: "a bigger picture comes back as it went in",
        falsifier: "one sample differs",
        covers: &["grid:big:"],
        proves: None,
    };
    // `grid:` and `grid:big:` overlap: a case in the longer family matches both,
    // so one of the two claims could never be refuted by anything.
    let measure = one_row(|r| r);
    let _ = judge(&[&GRID, &WIDER], &[], "judge::two_claims", file!(), measure);
}
