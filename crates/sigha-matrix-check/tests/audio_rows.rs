//! The matrix's audio claims, checked against the route.
//!
//! Rows already known to disagree are in `baseline.txt`, so this fails on a new
//! disagreement and on a baseline line that has been fixed and left behind.

use sigha_matrix_check::{against_baseline, disagreements, notes, table, walk_audio_rows, Answer};

#[test]
fn no_new_disagreement_between_the_matrix_and_the_route() {
    let rows = walk_audio_rows();
    assert!(rows.len() >= 20, "the walk found only {} audio rows", rows.len());
    let (fresh, gone) = against_baseline(&rows);
    assert!(
        fresh.is_empty() && gone.is_empty(),
        "\n{} rows, {} disagree, {} notes\nnew: {fresh:?}\nbaseline lines no longer seen: {gone:?}\n\n{}",
        rows.len(),
        disagreements(&rows).len(),
        notes(&rows).len(),
        table(&rows)
    );
}

#[test]
fn a_direct_row_never_comes_back_unidentified_or_undecodable() {
    for row in walk_audio_rows()
        .iter()
        .filter(|r| r.declared == "direct" || r.declared == "by-codec")
    {
        assert!(
            !matches!(row.answer, Answer::Unidentified | Answer::NoDecoder),
            "{}: the matrix says {} and the route answered {} ({})",
            row.ext,
            row.declared,
            row.answer.label(),
            row.detail
        );
    }
}
