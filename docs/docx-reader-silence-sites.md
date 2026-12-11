# Docx reader: the silent arms

**The rule.** A reader may drop content only when the drop is either correct by
construction or reported where the user sees it. Every entry below violates one
half or the other. Group 3 exists to say which drops are correct by
construction, so nobody later adds a warning to them and teaches people to skip
warnings.

Every claim here was produced by building the construct into a docx with the
reader's own zip writer, reading it back, and printing the blocks and the
warnings. File:line is crates/sigha-formats/src/docx_model.rs at 67c5539.

There are four text paths and only one lacks a catch-all. `paragraph()` ends in
`_ => self.inline(...)` (:671) and `inline()` in the same (:668), so an unknown
wrapper still gets its runs read. `cell_text()` (:825-864) matches `p`, `tbl`,
`sdt` and then `_ => {}` (:860) with no recursion; `table_rows()` (:810) is the
same. That is why three of the four real losses are in table cells: the cell
path turns "unknown wrapper" into "cell is empty".

## Group 1 - should never be silent (the model can hold this text)

Ranked by what a person would notice in a document they made.

1. **A paragraph inside `w:ins` in a cell** - `cell_text()` :860. A tracked
   insertion is a reviewer's own words. The cell keeps the paragraphs outside
   the marker and loses the ones inside, so the table still looks complete and
   reads as if the reviewer wrote nothing.
   Proof: `<w:ins><w:p>tracked insert</w:p></w:ins>` plus `<w:p>kept</w:p>` in
   one cell reads `Cell { text: "kept" }`, no warning.

2. **A paragraph inside `w:customXml` or `w:smartTag` in a cell** - :860.
   Content controls and data-bound content. The cell comes back as an empty
   string, so a cell that had words reads blank, which changes the table's
   meaning rather than shortening it.
   Proof: both read `Cell { text: "" }`, no warning.

3. **`w:moveTo` in a cell** - :860. Moved-in text is current text, and
   `blocks()` :414 reads it at body level; the cell path does not.
   Proof: `Cell { text: "" }`, no warning.

4. **`w:sym`, anywhere** - no arm in `text_of_element()` :866-876 or
   `inline()` :578-668, so the catch-all recurses into an element whose content
   is two attributes. A symbol-font character is a character the author placed:
   a checkbox, a bullet, an arrow. It disappears and the words either side close
   up. Ranked below 1-3 because it costs one character per hit, not a paragraph.
   Proof: `<w:t>before</w:t><w:sym w:font="Wingdings" w:char="F0A8"/><w:t>after</w:t>`
   reads "beforeafter"; the same in a cell reads "box" from "box" plus a tick.
   `symbol_fonts.rs` already maps these fonts for `w:t`, so `w:sym` goes through
   the same table rather than a new one, and a font that is not in the table is
   emitted as-is or reported, never mapped through a default.

## Group 2 - cannot be represented yet, so the report is the fix (items 5 and 6)

5. **`w:subDoc` at body level** - `blocks()` :422. The text lives in another
   file the reader never opens. Rare and legacy, but the loss is unbounded.
   Proof: the text either side survives, the subdocument leaves no trace, no
   warning.

6. **`w:altChunk` inside a table cell** - :860. `alt_chunk()` (:678) names the
   part, but the cell path never calls it, so an imported part in a cell is
   silent while the same part at body level is named.

7. **Withdrawn: header and footer text is already reported.** `read()` calls
   `furniture_lines()` (:290-307), which walks the header and footer
   relationships, dedups parts by target, counts the non-empty lines after trim,
   and pushes `Warning::HeaderFooterDropped { header, footer }` (:258). The
   variant, its two counts and its ten language renderings were all there. This
   entry was wrong because the inventory read `blocks()` and the paragraph paths
   and never the top of `read()`. Kept here rather than deleted, because the
   mistake is the instructive part: read the entry point, not the branch.

## Group 3 - genuinely nothing; the arm stays silent, with a comment

- `w:del`, `w:moveFrom` at body (:416), paragraph (:665), cell (:860): tracked
  deletions. Dropping them is the point of the arm.
- `w:delText`, `w:instrText`, `w:delInstrText` (:665, :873): deleted text and
  field instruction codes. The field's result is read.
  Verified: a `fldSimple` DATE paragraph reads "12/10/2026".
- `w:pPr`, `w:rPr`, `w:tcPr`, `w:tblPr`, `w:tblGrid` (:665, :810, :860):
  formatting only.
- `w:bookmarkStart`, `w:bookmarkEnd`, `w:commentRangeStart`,
  `w:commentRangeEnd`, `w:proofErr`, `w:permStart`, `w:permEnd` (:665-670,
  :422): markers with no text. Verified: a bookmarked paragraph reads "marked".
- `w:commentReference` (:669): counted; the comment body is a separate part.
- `w:Fallback` (:665): the duplicate rendering of `mc:Choice`, which is read.
  Correct while Choice exists, which it does in anything Word writes.
- `w:softHyphen`: an invisible break hint.
- Not defects, do not touch: `paragraph()`'s `_ => self.inline(...)` (:671) is
  the recursion that makes run-level `w:ins` and `w:smartTag` work; `w:bdo` at
  body level is run-level content in the schema, so the fixture that dropped it
  was malformed, not the reader.

## Where a report has to land

Not a log. One source, two visible places, both already built:

- the window draws one row per distinct warning kind under the file's own card,
  in the reader's language, in the warning colour, wrapped so a long sentence is
  not cut (`crates/lawha/src/demo.rs`, the warning row it builds from
  `crate::strings::warning_words` in `crates/lawha/src/strings.rs`);
- the report line carries the same text in brackets, deduplicated against what
  the sentence already said (`src/lib.rs:778-795`).

Both read `Outcome.warnings`. Because the window collapses rows by warning kind,
a group 2 sentence must carry its own count ("3 headers, 1 subdocument") or the
second occurrence of a kind is invisible.
