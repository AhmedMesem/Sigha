//! Score the PDF table reader against truth read off the rendered page.
//!
//! `cargo run -p harness --bin pdf_tables_truth` scores every document named in
//! `fixtures/pdf-tables/truth/manifest.tsv` and prints, per document,
//! cells exact, wrong, missed and invented, merges exact, and the class the
//! document belongs to. It also compares the run with the numbers pinned at the
//! bottom of this file and exits non-zero when one of them got worse, so the
//! merge gate runs it and the numbers cannot rot between measurements.
//!
//! The pin below is a per-document cell score and not a count of routes or
//! documents on purpose: a new conversion route changes no cell of any table, so
//! it cannot move these numbers, while a change to the table reader cannot help
//! but move them. A pin on the route table would fail for work that has nothing
//! to do with tables, which is how a ratchet gets switched off.
//!
//! The truth is what a person reading the page would type, cell by cell, with
//! the merged ranges marked, recorded in `truth/*.tsv` beside the rendered page
//! in `truth/rendered/`. It is not the reader's output and not the generator's
//! spec: where those disagree the page wins, which is the only way a number here
//! means anything.
//!
//! A cell is only ever counted once. `exact` is a truth cell the reader returned
//! with the same text, `wrong` a truth cell it filled with something else,
//! `missed` a truth cell it left empty, and `invented` a cell it filled where
//! the page has nothing. A document that refuses is not a failure of this
//! instrument: `scanned` has no text layer and `crossless` draws no grid, and
//! both are scored on the cells the page shows so that a reader which invents a
//! grid out of two boxes is counted, not congratulated.

//! What this set scores today, 2026-12-09, and where it is weak
//! ------------------------------------------------------------
//! Ten documents, 136 truth cells with text: 102 exact, 2 wrong, 32 missed, 0
//! invented, merges 0 of 2, which is 75.0% of the cells that hold text. The 32
//! missed are almost all `scanned.pdf`, which has no text layer and is refused
//! on purpose: read this as coverage and accuracy side by side, because a
//! refusal is scored as missed and must not look like a wrong cell.
//!
//! Every document generated in this tree scores every cell it has. The loss is
//! in two places, and both are one defect seen twice:
//!
//!   mergedrows.pdf   4 exact, 2 wrong, 2 missed, 0 of 1 merge. The page has a
//!                    cell spanning rows 1 and 2 of column 0, and the reader
//!                    does not join it: the two rows stay apart, so "m2" and
//!                    "n2" arrive in one cell ("m2 n2") and the same for the
//!                    next row. Nothing is misplaced; the merge is not made.
//!   grid-4-title-span-three-empty-rows.pdf
//!                    5 exact, 0 wrong, 0 missed, 0 invented, 0 of 1 merge. All
//!                    five cells are read, the title included, and the
//!                    four-column span is still not reported as a merge. The
//!                    pdf.js page this replaced scored 0 exact, 1 wrong, 4
//!                    missed and 3 invented on the same shape, so the cell
//!                    reading improved and the merge did not: what is missing is
//!                    the merge model, not the cell reading.
//!                    A title cell spans four columns over a header row and
//!                    three empty rows. Without the span the reader puts the
//!                    title in one cell, invents cells for the columns it
//!                    thinks the row has, and misses the rest of the block.
//!
//! Both are the merge model, not the grid: the lines are found, the cells are
//! cut, and the spanning cell is what is missing. That is the next change, and
//! these two rows are what it has to move. The Dec 6 numbers that used to be
//! quoted beside these (12 documents, 172 cells, 95 exact, 17 wrong, 30 missed,
//! 9 invented, merges 0 of 8) are withdrawn: the corpus that produced them was
//! deleted on 2026-12-08 with the tests, examples and fixtures, and a number
//! whose inputs are gone cannot be re-run or compared. This set, its manifest
//! and its truth are committed, so it can be.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use fileconv::pdf_tables;

/// The corpus, found from this crate rather than the working directory, so the
/// gate can run it from anywhere.
pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pdf-tables");

/// One truth file, as read.
#[derive(Debug, Default, Clone)]
pub struct Truth {
    pub doc: String,
    pub class: String,
    pub table: Option<usize>,
    pub readable: bool,
    /// (row, col) -> text, only the cells the page has text in
    pub cells: Vec<((usize, usize), String)>,
    pub merges: Vec<(u32, u32, u32, u32)>,
    /// cells the transcriber could not read with confidence
    pub uncertain: Vec<(usize, usize)>,
    pub rows: usize,
    pub cols: usize,
}

/// What the reader returned for one document, already reduced to text.
#[derive(Debug, Default, Clone)]
pub struct Got {
    pub outcome: String,
    pub rows: Vec<Vec<String>>,
    pub merges: BTreeSet<(u32, u32, u32, u32)>,
}

/// What one document scored.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Score {
    pub doc: String,
    pub class: String,
    pub outcome: String,
    pub exact: usize,
    pub wrong: usize,
    pub missed: usize,
    pub invented: usize,
    pub uncertain: usize,
    pub merges_exact: usize,
    pub merges_truth: usize,
    pub merges_invented: usize,
}

pub fn parse_truth(path: &Path) -> Result<Truth, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut t = Truth { readable: true, table: Some(0), ..Default::default() };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ") {
            if let Some((k, v)) = rest.split_once(':') {
                match k.trim() {
                    "doc" => t.doc = v.trim().to_string(),
                    "class" => t.class = v.trim().to_string(),
                    "table" => {
                        t.table = if v.trim() == "none" { None } else { v.trim().parse().ok() }
                    }
                    "readable" => t.readable = v.trim() != "no",
                    _ => {}
                }
            }
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        match f.first().copied() {
            Some("C") if f.len() >= 4 => {
                let r: usize = f[1].parse().map_err(|_| format!("row {}", f[1]))?;
                let c: usize = f[2].parse().map_err(|_| format!("col {}", f[2]))?;
                t.cells.push(((r, c), f[3..].join("\t")));
                t.rows = t.rows.max(r + 1);
                t.cols = t.cols.max(c + 1);
            }
            Some("M") if f.len() >= 5 => t.merges.push((
                f[1].parse().unwrap_or(0),
                f[2].parse().unwrap_or(0),
                f[3].parse().unwrap_or(0),
                f[4].parse().unwrap_or(0),
            )),
            Some("U") if f.len() >= 3 => {
                t.uncertain.push((f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0)))
            }
            _ => {}
        }
    }
    Ok(t)
}

/// Whitespace runs collapse to one space and the ends are trimmed: a page does
/// not say how many spaces a cell holds, so neither does the truth.
pub fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The comparison, with no file reading in it, so a test can hand it both sides.
pub fn score_against(t: &Truth, got: &Got) -> Score {
    let mut s = Score {
        doc: t.doc.clone(),
        class: t.class.clone(),
        outcome: got.outcome.clone(),
        ..Default::default()
    };

    let uncertain: BTreeSet<(usize, usize)> = t.uncertain.iter().copied().collect();
    let truth_cells: BTreeMap<(usize, usize), String> =
        t.cells.iter().map(|(p, v)| (*p, norm(v))).collect();

    let rows = t.rows.max(got.rows.len());
    let cols = t.cols.max(got.rows.iter().map(|r| r.len()).max().unwrap_or(0));
    for r in 0..rows {
        for c in 0..cols {
            if uncertain.contains(&(r, c)) {
                s.uncertain += 1;
                continue;
            }
            let want = truth_cells.get(&(r, c)).cloned().unwrap_or_default();
            // Both sides are compared in the one normalised form, so a caller
            // that hands over raw cell text is scored the same as the reader.
            let have = norm(&got.rows.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_default());
            match (want.is_empty(), have.is_empty()) {
                (false, false) if want == have => s.exact += 1,
                (false, false) => s.wrong += 1,
                (false, true) => s.missed += 1,
                (true, false) => s.invented += 1,
                (true, true) => {}
            }
        }
    }

    let truth_merges: BTreeSet<(u32, u32, u32, u32)> = t.merges.iter().copied().collect();
    s.merges_truth = truth_merges.len();
    s.merges_exact = truth_merges.intersection(&got.merges).count();
    s.merges_invented = got.merges.difference(&truth_merges).count();
    s
}

/// Read one document through the library and score it.
pub fn score(doc_path: &Path, t: &Truth) -> Score {
    let read = pdf_tables::read(&doc_path.to_string_lossy());
    let mut got = Got::default();
    let table = match &read {
        Err(e) => {
            got.outcome = format!("refused: {}", first_line(e));
            None
        }
        Ok(tables) => match t.table {
            None => {
                got.outcome = if tables.tables.is_empty() {
                    "no table (as the page has none)".to_string()
                } else {
                    format!("returned {} table(s) where the page has none", tables.tables.len())
                };
                None
            }
            Some(k) => {
                got.outcome = if tables.tables.len() > k {
                    format!("table {k} of {}", tables.tables.len())
                } else {
                    format!("no table (reader returned {})", tables.tables.len())
                };
                tables.tables.get(k)
            }
        },
    };
    if let Some(tb) = table {
        for row in tb.rows() {
            got.rows.push(row.iter().map(|c| c.text.clone()).collect());
            for c in row {
                if let Some(m) = c.merge {
                    got.merges.insert((m.first_row, m.first_col, m.last_row, m.last_col));
                }
            }
        }
    }
    score_against(t, &got)
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").trim().to_string()
}

/// Every scored document in the manifest, in order.
pub fn manifest(dir: &Path) -> Result<Vec<(PathBuf, Truth)>, String> {
    let path = dir.join("truth/manifest.tsv");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 || f[1] == "NOT SCORED" {
            continue;
        }
        let truth = parse_truth(&dir.join(f[1]))?;
        out.push((dir.join(f[0]), truth));
    }
    Ok(out)
}

pub fn run(dir: &Path) -> Result<Vec<Score>, String> {
    Ok(manifest(dir)?.iter().map(|(doc, t)| score(doc, t)).collect())
}

/// The numbers this corpus scored when the instrument was brought into the tree
/// on 2026-12-09, per document: exact, wrong, missed, invented, and merges
/// exact of merges the page has.
///
/// This is a ratchet, not a target. A document may improve and the pin is then
/// raised in the same commit that improves it; a document may never do worse,
/// and `invented` may never rise, because an invented cell is the one outcome
/// that is worse than a refusal. Anything that moves the reader has to say so
/// here, which is what makes the number a measurement rather than a memory.
pub const BASELINE: &[(&str, usize, usize, usize, usize, (usize, usize))] = &[
    ("ruled.pdf", 30, 0, 0, 0, (0, 0)),
    ("borderless.pdf", 30, 0, 0, 0, (0, 0)),
    ("mergedrows.pdf", 4, 2, 2, 0, (0, 1)),
    ("crossless.pdf", 0, 0, 0, 0, (0, 0)),
    ("scanned.pdf", 0, 0, 30, 0, (0, 0)),
    ("grid-12x8-one-date.pdf", 1, 0, 0, 0, (0, 0)),
    ("grid-2x4-one-empty-cell.pdf", 7, 0, 0, 0, (0, 0)),
    ("form-6x2-two-empty-rows.pdf", 8, 0, 0, 0, (0, 0)),
    ("grid-6x3-empty-header-cell.pdf", 17, 0, 0, 0, (0, 0)),
    ("grid-4-title-span-three-empty-rows.pdf", 5, 0, 0, 0, (0, 1)),
    // The row edge rule, in two documents that differ only in where the short
    // rule is. The first is pinned at what the page shows and fails until a row
    // edge shorter than the table closes the column it spans: on main it scores 1
    // exact, 1 wrong and 1 missed, because the left column's two cells come back
    // as one cell reading "TOP LEFT BOTTOM LEFT", and with that edge closed it
    // scores 3 exact, 0 wrong, 0 missed. The second is pinned at what it
    // scores today, four cells, and fails if a short rule inside a cell starts
    // closing a row: that is what an over-wide fix looks like.
    ("partial-row-edge-closes-a-column.pdf", 3, 0, 0, 0, (0, 0)),
    ("short-rule-inside-a-cell-is-not-a-row-edge.pdf", 4, 0, 0, 0, (0, 0)),
];

#[cfg(not(test))]
fn main() {
    let dir = Path::new(FIXTURES);
    let scores = match run(dir) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("pdf_tables_truth: {e}");
            std::process::exit(2);
        }
    };
    println!("class\tdocument\toutcome\texact\twrong\tmissed\tinvented\tuncertain\tmerges");
    let (mut ex, mut wr, mut mi, mut inv, mut unc, mut me, mut mt) = (0, 0, 0, 0, 0, 0, 0);
    for s in &scores {
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}/{}",
            s.class, s.doc, s.outcome, s.exact, s.wrong, s.missed, s.invented, s.uncertain,
            s.merges_exact, s.merges_truth
        );
        ex += s.exact;
        wr += s.wrong;
        mi += s.missed;
        inv += s.invented;
        unc += s.uncertain;
        me += s.merges_exact;
        mt += s.merges_truth;
    }
    let truth_total = ex + wr + mi;
    println!(
        "TOTAL\t{} documents\t\texact {ex}\twrong {wr}\tmissed {mi}\tinvented {inv}\tuncertain {unc}\tmerges {me}/{mt}",
        scores.len()
    );
    if truth_total > 0 {
        println!(
            "cells exact: {:.1}% of {truth_total} truth cells with text",
            100.0 * ex as f64 / truth_total as f64
        );
    }

    let mut regressions: Vec<String> = Vec::new();
    for (doc, b_exact, b_wrong, b_missed, b_invented, (b_me, b_mt)) in BASELINE {
        let Some(s) = scores.iter().find(|s| s.doc == *doc) else {
            regressions.push(format!("{doc}: pinned, but no longer in the manifest"));
            continue;
        };
        if s.exact < *b_exact {
            regressions.push(format!("{doc}: exact {} was {b_exact}", s.exact));
        }
        if s.wrong > *b_wrong {
            regressions.push(format!("{doc}: wrong {} was {b_wrong}", s.wrong));
        }
        if s.missed > *b_missed {
            regressions.push(format!("{doc}: missed {} was {b_missed}", s.missed));
        }
        if s.invented > *b_invented {
            regressions.push(format!("{doc}: invented {} was {b_invented}", s.invented));
        }
        if s.merges_exact < *b_me || s.merges_truth != *b_mt {
            regressions.push(format!(
                "{doc}: merges {}/{} was {b_me}/{b_mt}",
                s.merges_exact, s.merges_truth
            ));
        }
    }
    if !BASELINE.is_empty() {
        for name in &scores {
            if !BASELINE.iter().any(|(d, ..)| *d == name.doc) {
                regressions.push(format!("{}: scored, but not pinned", name.doc));
            }
        }
    }
    if regressions.is_empty() {
        println!("baseline: every pinned document holds");
    } else {
        for r in &regressions {
            println!("REGRESSION: {r}");
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truth() -> Truth {
        let mut t = Truth {
            doc: "synthetic.pdf".into(),
            class: "test".into(),
            table: Some(0),
            readable: true,
            ..Default::default()
        };
        t.cells = vec![
            ((0, 0), "Ref".into()),
            ((0, 1), "Item".into()),
            ((1, 0), "1001".into()),
            ((1, 1), "bolt".into()),
        ];
        t.rows = 2;
        t.cols = 2;
        t.merges = vec![(0, 0, 1, 0)];
        t
    }

    #[test]
    fn whitespace_never_decides_a_cell() {
        assert_eq!(norm("  a   b \n c "), "a b c");
        assert_eq!(norm(""), "");
    }

    #[test]
    fn an_exact_cell_is_exact_and_nothing_else_is() {
        let t = truth();
        let got = Got {
            outcome: "table 0 of 1".into(),
            rows: vec![
                vec!["Ref".into(), "Item".into()],
                vec!["1001".into(), " bolt ".into()],
            ],
            merges: [(0, 0, 1, 0)].into_iter().collect(),
        };
        let s = score_against(&t, &got);
        assert_eq!((s.exact, s.wrong, s.missed, s.invented), (4, 0, 0, 0));
        assert_eq!((s.merges_exact, s.merges_truth), (1, 1));
    }

    #[test]
    fn a_wrong_cell_is_not_a_missed_one() {
        let t = truth();
        let got = Got {
            outcome: "table 0 of 1".into(),
            rows: vec![vec!["Ref".into(), "Item".into()], vec!["l001".into(), String::new()]],
            merges: BTreeSet::new(),
        };
        let s = score_against(&t, &got);
        assert_eq!((s.exact, s.wrong, s.missed, s.invented), (2, 1, 1, 0));
        assert_eq!((s.merges_exact, s.merges_truth), (0, 1));
    }

    #[test]
    fn a_cell_where_the_page_has_none_is_invented_not_exact() {
        let t = truth();
        let got = Got {
            outcome: "table 0 of 1".into(),
            rows: vec![
                vec!["Ref".into(), "Item".into()],
                vec!["1001".into(), "bolt".into()],
                vec!["".into(), "ghost".into()],
            ],
            merges: [(0, 0, 1, 0), (2, 0, 2, 1)].into_iter().collect(),
        };
        let s = score_against(&t, &got);
        assert_eq!((s.exact, s.wrong, s.missed, s.invented), (4, 0, 0, 1));
        assert_eq!(s.merges_invented, 1);
    }

    #[test]
    fn a_refusal_scores_every_truth_cell_as_missed() {
        let t = truth();
        let got = Got { outcome: "refused: no ruled lines".into(), ..Default::default() };
        let s = score_against(&t, &got);
        assert_eq!((s.exact, s.wrong, s.missed, s.invented), (0, 0, 4, 0));
    }

    #[test]
    fn a_truth_file_is_read_as_it_is_written() {
        let dir = std::env::temp_dir().join("pdf-tables-truth-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.tsv");
        std::fs::write(
            &path,
            "# doc: x.pdf\n# class: ruled-clean\n# page: 1\n# table: none\n# readable: no\n\
             C\t0\t0\tRef\nC\t0\t1\ttwo\twords\nM\t0\t0\t1\t0\nU\t1\t1\n",
        )
        .unwrap();
        let t = parse_truth(&path).unwrap();
        assert_eq!(t.doc, "x.pdf");
        assert_eq!(t.class, "ruled-clean");
        assert_eq!(t.table, None);
        assert!(!t.readable);
        assert_eq!(t.cells.len(), 2);
        assert_eq!(t.cells[1].1, "two\twords");
        assert_eq!(t.merges, vec![(0, 0, 1, 0)]);
        assert_eq!(t.uncertain, vec![(1, 1)]);
        assert_eq!((t.rows, t.cols), (1, 2));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_corpus_is_the_manifest_and_every_truth_is_beside_it() {
        let dir = Path::new(FIXTURES);
        let docs = manifest(dir).expect("the manifest and every truth file it names");
        assert!(docs.len() >= 10, "the corpus shrank to {} documents", docs.len());
        for (doc, t) in &docs {
            assert!(doc.is_file(), "{} is in the manifest and not on disk", doc.display());
            assert!(!t.class.is_empty(), "{} has no class", doc.display());
        }
    }

    #[test]
    fn every_pinned_document_is_one_the_manifest_still_scores() {
        if BASELINE.is_empty() {
            return;
        }
        let docs = manifest(Path::new(FIXTURES)).unwrap();
        for (doc, ..) in BASELINE {
            assert!(
                docs.iter().any(|(_, t)| t.doc == *doc),
                "{doc} is pinned and the manifest no longer scores it"
            );
        }
    }
}
