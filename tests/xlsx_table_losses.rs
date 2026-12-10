//! A workbook holds facts a table cannot: a merged range, and a formula.
//!
//! Both used to leave the conversion line silent. `A1:C1` came back as the value
//! in A1 with two empty cells beside it, and a formula with no stored result
//! came back as an empty cell. Neither cell is wrong on its own; together they
//! are a table a person reads as data that is missing, with nothing saying a
//! merge or a formula was ever there.
//!
//! The fixtures are real workbooks. The first two are what a library writes
//! (openpyxl stores no result for a formula it never calculated); the third is
//! the same file opened in an office suite and saved again, which stores the
//! result it calculated. That difference is the point of the last test: a
//! calculated workbook comes through with its numbers, and only an uncached one
//! leaves a hole, so only an uncached one gets the sentence about an empty cell.

use fileconv::{Args, convert};

const MERGED: &[u8] = include_bytes!("../fixtures/xlsx/merged-a1c1.xlsx");
const FORMULA_NO_RESULT: &[u8] = include_bytes!("../fixtures/xlsx/formula-no-result.xlsx");
const FORMULA_WITH_RESULT: &[u8] = include_bytes!("../fixtures/xlsx/formula-with-result.xlsx");

fn scratch(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("fileconv-xlsx-losses-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Converts a fixture and returns the line the program printed, with the text of
/// the file it wrote beside it.
fn run(fixture: &[u8], to: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let input = dir.join("book.xlsx");
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join(to);
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        ..Args::default()
    };
    let line = convert(&args).expect("the conversion runs");
    let written = std::fs::read_to_string(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (line, written)
}

#[test]
fn a_merged_range_the_target_cannot_hold_is_named_in_the_line() {
    let (line, md) = run(MERGED, "book.md", "merged-md");
    assert!(
        line.contains("merged cell range A1:C1 was flattened"),
        "the line does not name the merged range that was lost: {line}"
    );
    assert!(
        line.contains(".md has no merged cells"),
        "the line does not say why the range could not travel: {line}"
    );
    // The value in the range's top-left cell survives; the loss is the range, not
    // the text, and a sentence that overstated it would be its own kind of wrong.
    assert!(md.contains("Merged title"), "the anchor value was lost as well: {md}");
}

#[test]
fn a_workbook_that_can_hold_the_merge_says_nothing_about_it() {
    let (line, _) = run(MERGED, "back.xlsx", "merged-xlsx");
    assert!(
        !line.contains("merged cell range"),
        "a workbook keeps its merged ranges, so the line must not report one as flattened: {line}"
    );
}

#[test]
fn a_formula_with_no_stored_result_is_named_rather_than_left_empty() {
    let (line, md) = run(FORMULA_NO_RESULT, "book.md", "formula-md");
    assert!(
        line.contains("a cell holds a formula with no stored result, so it is empty"),
        "the empty cell was not explained: {line}"
    );
    assert!(
        line.contains("this program does not calculate formulas"),
        "the line does not say why the cell is empty: {line}"
    );
    // The cell is still empty, and that is the point: the sentence is what keeps
    // the emptiness from reading as a zero somebody measured.
    let row = md.lines().find(|l| l.starts_with("| 1 |")).expect("the row holding A1");
    assert_eq!(row.trim_end(), "| 1 |  |", "B1 is not the empty cell this test is about: {md}");
}

#[test]
fn a_formula_with_a_stored_result_keeps_the_result_and_names_the_loss() {
    let (line, md) = run(FORMULA_WITH_RESULT, "book.md", "formula-cached-md");
    assert!(
        line.contains("the result stored in the file was carried, not the formula"),
        "the formula that did not travel was not named: {line}"
    );
    assert!(md.contains("| 6 |"), "the stored result did not survive the conversion: {md}");
}

const THREE_MERGES: &[u8] = include_bytes!("../fixtures/xlsx/three-merged-ranges.xlsx");
const LOST_ANCHOR: &[u8] = include_bytes!("../fixtures/xlsx/merged-anchor-not-in-sheet.xlsx");

#[test]
fn three_merged_ranges_are_counted_and_the_first_two_are_named() {
    let (line, _) = run(THREE_MERGES, "book.md", "three-merges-md");
    assert!(
        line.contains("3 merged cell ranges, among them A1:B1 and A3:B3, were flattened"),
        "the line does not count and name the ranges it flattened: {line}"
    );
}

#[test]
fn a_merged_range_whose_anchor_is_not_in_the_sheet_is_named() {
    // The merge lives on its top-left cell, so a range whose anchor cell the
    // sheet does not have has nowhere to go. Dropped in silence it would be a
    // merge that is in the file and in no output at all.
    let (line, _) = run(LOST_ANCHOR, "book.md", "lost-anchor-md");
    assert!(
        line.contains("merged range B9:C9 has no cell at its top left, so it was not carried"),
        "the merged range that had no anchor was dropped without a word: {line}"
    );
}

const NUMBER_FORMATS: &[u8] = include_bytes!("../fixtures/xlsx/number-formats.xlsx");

#[test]
fn a_currency_format_is_counted_and_named_and_a_percent_reads_as_the_sheet_shows() {
    let (line, md) = run(NUMBER_FORMATS, "book.md", "number-formats-md");
    // One cell carries a format a table cannot hold: 1234.5 shown as $1,234.50.
    // The percent cell is neither counted nor named, because it is no longer
    // read as stored: 0.5 under 0.0% comes through as 50.0%, which is what the
    // sheet shows, so a sentence about it would be false. The date is carried as
    // a date, and the plain decimal is the same number either way.
    assert!(
        line.contains(
            "a cell carries a number format this conversion does not carry (currency)"
        ),
        "the line does not count and name the format that was dropped: {line}"
    );
    assert!(
        !line.contains("percent"),
        "a percent cell is read as the sheet shows, so naming it as a loss is wrong: {line}"
    );
    assert!(
        line.contains("as stored rather than as the sheet shows"),
        "the line does not say what the reader will see instead: {line}"
    );
    // The percent cell reads as the sheet shows it, the currency cell keeps its
    // stored number, and the date is carried as a date: that is what makes the
    // count of one true rather than an assumption.
    assert!(
        md.contains("| 50.0% |"),
        "the percent cell was not read as the sheet shows: {md}"
    );
    assert!(md.contains("| 1234.5 |"), "the currency cell's stored number was lost: {md}");
    assert!(md.contains("| 2026-01-02 |"), "the date was not carried as a date: {md}");
}

const HIDDEN_SHEET: &[u8] = include_bytes!("../fixtures/xlsx/hidden-sheet.xlsx");

#[test]
fn a_hidden_sheet_is_named_in_the_line() {
    let (line, md) = run(HIDDEN_SHEET, "book.md", "hidden-md");
    assert!(
        line.contains("sheet Hidden: hidden in the file, and read like any other sheet"),
        "a sheet the workbook hides was written out with no word that it was hidden: {line}"
    );
    // The content does travel, and that is exactly why the sentence is needed:
    // what the author hid is in the output as ordinary text.
    assert!(md.contains("secret"), "the hidden sheet's content did not travel: {md}");
}

#[test]
fn a_workbook_with_no_hidden_sheet_says_nothing_about_hidden_sheets() {
    let (line, _) = run(NUMBER_FORMATS, "book.md", "no-hidden-md");
    assert!(
        !line.contains("hidden in the file"),
        "every sheet in this workbook is visible, so the note must not appear: {line}"
    );
}
