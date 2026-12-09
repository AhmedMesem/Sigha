//! A table column can be squeezed by a wide table, and a squeezed column must
//! not cut a token in two: `Percent` becoming `Percen` and `t` reads as two
//! words, and a number cut in two reads as two numbers.

use crate::model::*;

fn squeezed_doc(long: &str) -> Doc {
    let mut d = Doc::new();
    // Six narrow columns of filler beside one long token: the table is wider
    // than the page, so every column is scaled down and the token no longer
    // fits the column it is in.
    let rows: Vec<Vec<Cell>> = (0..6)
        .map(|_| {
            vec![
                Cell::from(long),
                Cell::from("aaaa"),
                Cell::from("bbbb"),
                Cell::from("cccc"),
                Cell::from("dddd"),
                Cell::from("eeee"),
            ]
        })
        .collect();
    d.blocks = vec![Block::Table { header: None, rows, rtl: false, name: None, hidden: false }];
    d
}

fn render_text(doc: &Doc, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("sigha-pdf-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of this run's own");
    let out = dir.join("squeezed.pdf");
    assert!(!out.exists(), "the output path must not already exist");
    crate::pdf_write::render(doc, &out.to_string_lossy()).expect("a table renders");
    let bytes = std::fs::read(&out).expect("the pdf is on disk");
    sigha_formats::pdf_text::extract(&bytes).expect("the pdf has a text layer")
}

#[test]
fn a_token_too_wide_for_its_column_is_shown_whole() {
    let long = "Supercalifragilisticexpialidocious";
    let text = render_text(&squeezed_doc(long), "whole");
    assert!(text.contains(long), "the token is whole in the PDF text:\n{text}");
    assert!(!text.contains("Supercalifragilisticexpialido\n"), "and not cut:\n{text}");
}

#[test]
fn a_number_too_wide_for_its_column_is_shown_whole() {
    // A long integer, so the six-significant-digit display rule leaves it alone
    // and the only thing under test is that it is not cut in two.
    let long = "123456789012345";
    let text = render_text(&squeezed_doc(long), "number");
    assert!(text.contains(long), "the number is one number in the PDF text:\n{text}");
}

#[test]
fn a_long_mantissa_is_shown_at_six_significant_digits() {
    let text = render_text(&squeezed_doc("0.93827160493827155"), "mantissa");
    assert!(text.contains("0.938272"), "six digits, not the stored double:\n{text}");
    assert!(!text.contains("0.93827160493827155"), "and not the stored double:\n{text}");
}
