//! Write the table fixtures this tree generates itself.
//!
//! `cargo run -p harness --features checks --bin make_pdf_fixtures`
//!
//! The files it writes are committed, so determinism is a requirement and not an
//! accident: a run on the tree must produce the bytes already in it, and
//! `git status --porcelain` after a run must print nothing. Nothing here reads the
//! clock, the environment or the machine. There is no creation date and no
//! producer string, the object numbers are the order they are written in, and the
//! cross-reference offsets are measured from the bytes as they are written rather
//! than computed from a guess about them. Run it after changing a page below, and
//! commit the PDFs it rewrites in the same commit as the change.
//!
//! Every page is drawn from the fourteen standard fonts, so no font is embedded
//! and no font licence travels with these files. The truth beside each document
//! is read off the rendered page, not off this program: what this writes is the
//! generator's intent, and where the page and the intent disagree the page wins.
//!
//! A page is a function that returns the PDF bytes and the cells it put text in,
//! and `main` writes the bytes and prints the cells, so the list a person reads
//! when the file is rewritten is the same list the page was drawn from.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// A4 in points, the page every document here is written on.
const PAGE_W: u32 = 595;
const PAGE_H: u32 = 842;

/// A one-page PDF with a line and a text primitive, and nothing else.
struct Pdf {
    ops: Vec<String>,
}

impl Pdf {
    fn new() -> Self {
        Pdf { ops: Vec::new() }
    }

    /// A stroked line from (x0, y0) to (x1, y1) at `w` points.
    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, w: f64) {
        self.ops
            .push(format!("{} w {x0:.2} {y0:.2} m {x1:.2} {y1:.2} l S", number(w)));
    }

    /// One run of text at (x, y) in the first font, which is Helvetica.
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64) {
        self.ops.push(format!(
            "BT /F1 {} Tf {x:.2} {y:.2} Td ({}) Tj ET",
            number(size),
            escape(s)
        ));
    }

    /// The file: header, six objects, cross-reference table, trailer. The
    /// offsets are the length of the bytes written so far, which is what makes a
    /// run reproduce the committed file exactly.
    fn bytes(&self) -> Vec<u8> {
        let content = self.ops.join("\n").into_bytes();
        let mut objects: Vec<Vec<u8>> = Vec::new();
        objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objects.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] \
                 /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>"
            )
            .into_bytes(),
        );
        let mut stream = Vec::new();
        stream.extend_from_slice(format!("<< /Length {} >>\nstream\n", content.len()).as_bytes());
        stream.extend_from_slice(&content);
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
        objects.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );
        objects.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );

        let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

/// A number as the PDF writes it: an integer when it is one, so that `10` is not
/// written `10.00` and the bytes do not depend on which type the caller chose.
fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// A string literal with the three characters a PDF string reserves escaped.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '(' => out.push_str(r"\("),
            ')' => out.push_str(r"\)"),
            _ => out.push(c),
        }
    }
    out
}

/// The cells a page put text in, in the order they were drawn.
type Cells = Vec<(usize, usize, &'static str)>;

/// A 2 by 4 ruled grid: a header row of four cells, and a body row whose second
/// cell is drawn and empty. The property is that the empty cell is neither
/// invented nor dropped: four cells in the header, four ruled cells in the body,
/// one of them holding nothing.
fn grid_2x4_one_empty_cell() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 640.0);
    let (cw, ch) = (108.0, 26.0);
    let (cols, rows): (usize, usize) = (4, 2);
    let cells: Cells = vec![
        (0, 0, "HEAD 1"),
        (0, 1, "HEAD 2"),
        (0, 2, "HEAD 3"),
        (0, 3, "HEAD 4"),
        (1, 0, "BODY 1"),
        (1, 2, "BODY 3"),
        (1, 3, "BODY 4"),
    ];
    for c in 0..=cols {
        p.line(x0 + c as f64 * cw, y0, x0 + c as f64 * cw, y0 + rows as f64 * ch, 0.6);
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.6);
    }
    for (r, c, s) in &cells {
        p.text(
            x0 + *c as f64 * cw + 4.0,
            y0 + (rows - 1 - *r) as f64 * ch + 9.0,
            s,
            10.0,
        );
    }
    for i in 1..=4usize {
        p.text(x0, y0 - 40.0 - (i - 1) as f64 * 16.0, &format!("{i}. list item {i}"), 10.0);
    }
    (p, cells)
}

/// A spreadsheet export: 12 rows by 8 columns, every cell ruled, and the only
/// text on the page one date in the top-left cell. The property is the grid's
/// shape and where that one value lands: 95 of the 96 cells are drawn empty, so a
/// reader that invents a cell or drops a column shows up in the shape alone.
fn grid_12x8_one_date() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 600.0);
    let (cw, ch) = (56.0, 15.0);
    let (cols, rows): (usize, usize) = (8, 12);
    for c in 0..=cols {
        p.line(x0 + c as f64 * cw, y0, x0 + c as f64 * cw, y0 + rows as f64 * ch, 0.5);
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.5);
    }
    p.text(x0 + 3.0, y0 + (rows - 1) as f64 * ch + 4.0, "1/10/2012", 9.0);
    (p, vec![(0, 0, "1/10/2012")])
}

/// A 6 by 2 ruled form. Rows 3 and 6 are drawn empty on both sides, and the right
/// cell of row 3 holds a small square drawn with four lines rather than a glyph,
/// which is what a checkbox widget looks like on a page like this: the property is
/// that a cell whose only content is a drawn box is left empty rather than filled
/// with an invented character. The one-column panel on the right is page text and
/// not part of the grid, and the truth beside the page leaves it out.
fn form_6x2_two_empty_rows() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 600.0);
    let ch = 24.0;
    let rows: usize = 6;
    let edges = [x0, x0 + 100.0, x0 + 320.0];
    for x in edges {
        p.line(x, y0, x, y0 + rows as f64 * ch, 0.6);
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, edges[2], y0 + r as f64 * ch, 0.6);
    }
    let cells: Cells = vec![
        (0, 0, "Name"),
        (0, 1, "Click or tap here to enter text."),
        (1, 0, "Id"),
        (1, 1, "Click or tap here to enter text."),
        (2, 0, "Age"),
        (3, 1, "Click or tap here to enter a date."),
        (4, 0, "Organization"),
        (4, 1, "Click or tap here to enter a date."),
    ];
    for (r, c, s) in &cells {
        p.text(edges[*c] + 4.0, y0 + (rows - 1 - *r) as f64 * ch + 8.0, s, 10.0);
    }
    let bx = edges[1] + 4.0;
    let by = y0 + (rows - 1 - 2) as f64 * ch + 7.0;
    p.line(bx, by, bx + 9.0, by, 0.6);
    p.line(bx, by + 9.0, bx + 9.0, by + 9.0, 0.6);
    p.line(bx, by, bx, by + 9.0, 0.6);
    p.line(bx + 9.0, by, bx + 9.0, by + 9.0, 0.6);
    let (px, pw) = (420.0, 120.0);
    for r in 0..=rows {
        p.line(px, y0 + r as f64 * ch, px + pw, y0 + r as f64 * ch, 0.6);
    }
    p.line(px, y0, px, y0 + rows as f64 * ch, 0.6);
    p.line(px + pw, y0, px + pw, y0 + rows as f64 * ch, 0.6);
    for (i, label) in ["One", "Two", "Three", "Four", "Five"].iter().enumerate() {
        p.text(px + 4.0, y0 + (rows - 1 - i) as f64 * ch + 8.0, label, 10.0);
    }
    (p, cells)
}

/// A 6 by 3 ruled grid whose header row starts with a cell drawn empty, then five
/// weekday rows of temperatures. The title and the sentence above the grid are page
/// text and not part of it, and the truth beside the page leaves them out. The
/// property is that an empty first cell in a header row does not shift the row: the
/// two city names stay in their own columns and the five rows keep three cells each.
fn grid_6x3_empty_header_cell() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 600.0);
    let (cw, ch) = (120.0, 24.0);
    let (cols, rows): (usize, usize) = (3, 6);
    p.text(x0, y0 + rows as f64 * ch + 40.0, "Table sample", 14.0);
    p.text(
        x0,
        y0 + rows as f64 * ch + 20.0,
        "Temperatures in two cities, in degrees.",
        10.0,
    );
    for c in 0..=cols {
        p.line(x0 + c as f64 * cw, y0, x0 + c as f64 * cw, y0 + rows as f64 * ch, 0.6);
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.6);
    }
    let cells: Cells = vec![
        (0, 1, "Sydney"),
        (0, 2, "Melbourne"),
        (1, 0, "Monday"),
        (1, 1, "23"),
        (1, 2, "15"),
        (2, 0, "Tuesday"),
        (2, 1, "28"),
        (2, 2, "13"),
        (3, 0, "Wednesday"),
        (3, 1, "18"),
        (3, 2, "20"),
        (4, 0, "Thursday"),
        (4, 1, "30"),
        (4, 2, "22"),
        (5, 0, "Friday"),
        (5, 1, "17"),
        (5, 2, "19"),
    ];
    for (r, c, s) in &cells {
        p.text(
            x0 + *c as f64 * cw + 4.0,
            y0 + (rows - 1 - *r) as f64 * ch + 8.0,
            s,
            10.0,
        );
    }
    (p, cells)
}

/// A revision record: a title cell spanning all four columns, a header row of four
/// labels, and three rows drawn empty. The property is the span and the empty rows
/// under it: a reader that cannot join the title to one cell invents a cell for each
/// column it thinks the row has and misses the rest of the block. The outer verticals
/// run the full height so the grid closes on every side, and the inner ones stop at
/// the title's bottom edge, which is what makes the span a span rather than four
/// cells with the lines painted over.
fn grid_4_title_span_three_empty_rows() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 620.0);
    let (cw, ch) = (110.0, 24.0);
    let (cols, rows): (usize, usize) = (4, 5);
    p.line(x0, y0, x0, y0 + rows as f64 * ch, 0.6);
    p.line(
        x0 + cols as f64 * cw,
        y0,
        x0 + cols as f64 * cw,
        y0 + rows as f64 * ch,
        0.6,
    );
    for c in 1..cols {
        p.line(
            x0 + c as f64 * cw,
            y0,
            x0 + c as f64 * cw,
            y0 + (rows - 1) as f64 * ch,
            0.6,
        );
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.6);
    }
    let cells: Cells = vec![
        (0, 0, "REVISION RECORD"),
        (1, 0, "LTR"),
        (1, 1, "ECO NO."),
        (1, 2, "APPROVED"),
        (1, 3, "DATE"),
    ];
    for (r, c, s) in &cells {
        p.text(
            x0 + *c as f64 * cw + 4.0,
            y0 + (rows - 1 - *r) as f64 * ch + 8.0,
            s,
            10.0,
        );
    }
    (p, cells)
}

/// A 2 by 2 grid whose middle row edge spans only the left column.
///
/// The right column is one cell two rows tall and the left column is two cells,
/// which is what the page shows: the short rule closes the left column and
/// nothing else. The property is that a row edge shorter than the table still
/// closes the column it spans. A reader that only counts a row edge covering the
/// full width sees one row of two cells, with `TOP LEFT` and `BOTTOM LEFT` run
/// together in one cell, which is the defect this document is here to show.
fn partial_row_edge_closes_a_column() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 600.0);
    let (cw, ch) = (150.0, 44.0);
    let (cols, rows): (usize, usize) = (2, 2);
    for c in 0..=cols {
        p.line(x0 + c as f64 * cw, y0, x0 + c as f64 * cw, y0 + rows as f64 * ch, 0.6);
    }
    for r in [0, rows] {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.6);
    }
    // The middle edge stops at the first column's right side.
    p.line(x0, y0 + ch, x0 + cw, y0 + ch, 0.6);
    let cells: Cells = vec![(0, 0, "TOP LEFT"), (0, 1, "TALL RIGHT"), (1, 0, "BOTTOM LEFT")];
    for (r, c, s) in &cells {
        p.text(x0 + *c as f64 * cw + 6.0, y0 + (rows - 1 - *r) as f64 * ch + 16.0, s, 11.0);
    }
    (p, cells)
}

/// The same grid, the same stroke weight and the same text, with the short edge
/// inside a cell instead of between two.
///
/// `BOTTOM LEFT` has a rule under it at the same weight as every other rule on
/// the page and nearly as long, so a rule that only measures length cannot tell
/// it from the row edge above it. It closes nothing: the page has four cells and
/// the underline is part of the first one. This is the document that stops a fix
/// from accepting every partial edge and inventing a row where a word is
/// underlined.
fn short_rule_inside_a_cell_is_not_a_row_edge() -> (Pdf, Cells) {
    let mut p = Pdf::new();
    let (x0, y0) = (72.0, 600.0);
    let (cw, ch) = (150.0, 44.0);
    let (cols, rows): (usize, usize) = (2, 2);
    for c in 0..=cols {
        p.line(x0 + c as f64 * cw, y0, x0 + c as f64 * cw, y0 + rows as f64 * ch, 0.6);
    }
    for r in 0..=rows {
        p.line(x0, y0 + r as f64 * ch, x0 + cols as f64 * cw, y0 + r as f64 * ch, 0.6);
    }
    // An underline inside the bottom left cell, 10 points in from each side so it
    // is visibly not a row edge, at the weight every other rule uses.
    p.line(x0 + 10.0, y0 + ch / 2.0, x0 + cw - 10.0, y0 + ch / 2.0, 0.6);
    let cells: Cells = vec![
        (0, 0, "TOP LEFT"),
        (0, 1, "TOP RIGHT"),
        (1, 0, "BOTTOM LEFT"),
        (1, 1, "BOTTOM RIGHT"),
    ];
    for (r, c, s) in &cells {
        p.text(x0 + *c as f64 * cw + 6.0, y0 + (rows - 1 - *r) as f64 * ch + 16.0, s, 11.0);
    }
    (p, cells)
}

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf-tables");
    let docs: [(&str, fn() -> (Pdf, Cells)); 7] = [
        ("form-6x2-two-empty-rows.pdf", form_6x2_two_empty_rows),
        ("grid-4-title-span-three-empty-rows.pdf", grid_4_title_span_three_empty_rows),
        ("grid-6x3-empty-header-cell.pdf", grid_6x3_empty_header_cell),
        ("grid-2x4-one-empty-cell.pdf", grid_2x4_one_empty_cell),
        ("grid-12x8-one-date.pdf", grid_12x8_one_date),
        ("partial-row-edge-closes-a-column.pdf", partial_row_edge_closes_a_column),
        ("short-rule-inside-a-cell-is-not-a-row-edge.pdf", short_rule_inside_a_cell_is_not_a_row_edge),
    ];
    for (name, make) in docs {
        let (pdf, cells) = make();
        let path = dir.join(name);
        if let Err(e) = fs::write(&path, pdf.bytes()) {
            eprintln!("{}: {e}", path.display());
            std::process::exit(1);
        }
        let mut line = String::new();
        let _ = writeln!(line, "{name}: {} cells with text", cells.len());
        for (r, c, s) in cells {
            let _ = writeln!(line, "C\t{r}\t{c}\t{s}");
        }
        print!("{line}");
    }
}
