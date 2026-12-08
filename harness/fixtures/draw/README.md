# A real drawing from the wild

`floorplan.dxf` is a real architectural floor plan, not a file we generated. It is
here because the drawing reader's whole design turns on what a real drawing
contains, and a generated file would be a test of our own assumptions.

| what | value |
| --- | --- |
| size | 1,117,143 bytes |
| sha256 | `6d761ecb1ab59664425eb1dcc6837a12611536c8e03e3f7855951a76786d159c` |
| source | `https://raw.githubusercontent.com/bjnortier/dxf/master/test/resources/floorplan.dxf` |
| licence | MIT, from the `dxf` JavaScript parser's test resources (Copyright (c) 2014-2018 Ben Nortier). The file is used as test input only; nothing from that project's code is in this tree. |
| written by | DXF version `AC1018` (AutoCAD 2004), `$INSUNITS` 4 (millimetres), `$DWGCODEPAGE` ANSI_1252 |
| contents | 970 model-space records, 147 block definitions holding 2,690 entities, 275 inserts inside blocks, 24 layers, 26 linetypes, 16 dimension styles, 8 text styles |

What it is used for, and why each number matters:

- **The geometry is not in the ENTITIES section.** Model space holds 970 records;
  the block definitions hold 2,690 entities, and the fixtures, doors and the xref'd
  wall block are placed by inserts. `crates/sigha-core/tests/draw_dxf.rs` pins both
  counts, so a reader that reads only ENTITIES goes red instead of drawing an
  almost empty page and calling it a success.
- **Layers are named and coloured, not just present.** 24 of them, with colours
  from the ACI index and one dashed linetype carried by name.
- **Dimensions point at anonymous blocks.** 63 of them, drawn through blocks named
  `*D4` and its neighbours, which is how a reader shows a dimension without
  evaluating it.
- **Hatches exist and are not drawn yet.** 13 of them, counted in the loss table
  so the gap is a number rather than a silence.
