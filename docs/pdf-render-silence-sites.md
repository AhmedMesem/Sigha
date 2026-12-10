# PDF render: the silent arms

**The rule.** A reader may drop content only when the drop is either correct by
construction or reported where the user sees it. The entry below violates the
second half.

Everything here was measured on the tree at 14411b0, on one page of a document
this tree did not write: page 3 of `/usr/share/texmf/doc/fonts/tex-gyre/qhv-info.pdf`,
a TeX Gyre Heros manual set by pdfTeX, whose three fonts `pdffonts` calls
`Type 1C` - CFF charstring programs. The page is `fixtures/foreign/type1c.pdf`,
and `tests/foreign_files.rs` renders it and compares the result against
ghostscript's own raster of the same page at the same resolution.

## Group 1 - should never be silent (the page can hold this text)

1. **A font program that will not parse is drawn in another face, and nobody is
   told** - `src/pdf_text.rs:678`. `embedded_simple_cff` ends in
   `crate::text::cff::Program::parse(&data)?`, so a program this tree cannot
   read returns `None` for the whole font. The renderer then takes the third
   arm of the glyph lookup at `src/pdf_raster.rs:1517`, `faces.pick(c, bold)`,
   which is `FaceSet::pick` (`:573`) over `crate::font_source` - the machine's
   own fonts, chosen by character and weight. Every glyph of the document's font
   is now a glyph of a different font, at the same size and position, and the
   page still looks like a page. Nothing reaches `stats.text_refusals`, so the
   report line built by `drawn_note` (`src/pdf_read.rs:100`) and the window's
   warning rows say the page was drawn.

   The same shape exists for CID-keyed text: `load_cid_font`
   (`src/pdf_raster.rs:1680`) sets `cff: None` when the program will not parse,
   `handled` stays false at `:1372`, and the pre-shaped path falls through
   without a word.

   Proof, with `sigha_text::cff::Program::parse` returning `None` and nothing
   else changed:

   - the page's ink, pixels darker than 200, goes 16,438 to 21,103 - a quarter
     more ink, and no warning anywhere;
   - the picture row fails: mean difference 6 against a tolerance of 4, and
     10,648 pixels past a difference of 128 against 457 when the program parses;
   - page 5 of the same document, whose text is set in a CID-keyed CFF face,
     goes 19,864 to 20,604: four percent. Ink is not a detector. The report is
     what is missing, not a measurement.

   Ranked first because it is the only entry here, and because a person reading
   a converted page cannot tell a substituted face from the document's own - the
   file opens, the text is where it was, and the typeface is wrong.

## Where a report has to land

Not a log. The same two visible places the docx reader uses, both already built:

- the window draws one row per distinct warning kind under the file's own card,
  in the reader's language, in the warning colour (`src/wui/demo.rs:7422`,
  `crate::wui::strings::warning_words`);
- the report line carries the same text in brackets, deduplicated against what
  the sentence already said (`src/lib.rs:778-795`).

Both read `Outcome.warnings`, which is filled from `Stats.text_refusals` through
`drawn_note`. So the fix is a `bump_reason(&mut stats.text_refusals, ...)` on the
substitution path, once per font rather than once per glyph, carrying the font's
name and how many characters were drawn in its place. Because the window
collapses rows by kind, the sentence has to carry its own count ("3 fonts, 1,204
characters drawn in another face") or the second font is invisible.

This is a ticket, not a fix: the tree is red on clippy and the queue comes
first.
