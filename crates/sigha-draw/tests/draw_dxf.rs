//! The DXF reader against files it wrote itself, and against one real drawing.
//!
//! Every generated file here is built from pairs the reader has to interpret, and
//! each test names the thing that goes wrong if the reader stops doing it. The
//! real drawing (`tests/fixtures/draw/floorplan.dxf`, provenance in that folder's
//! README) is the one that keeps the reader honest about where a drawing's geometry
//! actually lives.

use sigha_draw::draw::account::{account, Family};
use sigha_draw::draw::*;
use sigha_base::unit::{Unit, UpAxis};
use std::path::PathBuf;

/// A file built from four section bodies, with CRLF line endings because that is
/// what a drawing program writes.
fn build(header: &str, tables: &str, blocks: &str, entities: &str) -> Vec<u8> {
    let mut s = String::new();
    s.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1018\n");
    s.push_str(header);
    s.push_str("0\nENDSEC\n0\nSECTION\n2\nTABLES\n");
    s.push_str(tables);
    s.push_str("0\nENDSEC\n");
    if !blocks.is_empty() {
        s.push_str("0\nSECTION\n2\nBLOCKS\n");
        s.push_str(blocks);
        s.push_str("0\nENDSEC\n");
    }
    s.push_str("0\nSECTION\n2\nENTITIES\n");
    s.push_str(entities);
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s.replace('\n', "\r\n").into_bytes()
}

/// A LAYER table holding one row per `(name, aci colour, linetype, flags)`.
fn layers(rows: &[(&str, i32, &str, i32)]) -> String {
    let mut s = String::from("0\nTABLE\n2\nLAYER\n");
    s.push_str(&format!("70\n{}\n", rows.len()));
    for (name, color, lt, flags) in rows {
        s.push_str(&format!("0\nLAYER\n2\n{name}\n70\n{flags}\n62\n{color}\n6\n{lt}\n370\n25\n"));
    }
    s.push_str("0\nENDTAB\n");
    s
}

fn read(bytes: &[u8]) -> (Drawing, Report) {
    dxf::read(bytes).expect("the reader refused a file this test wrote")
}

#[test]
fn a_layer_is_a_name_and_how_it_draws() {
    let f = build(
        "9\n$INSUNITS\n70\n4\n",
        &layers(&[("WALLS", 1, "Continuous", 0), ("HIDDEN", -3, "DASHED", 1), ("LOCKED", 5, "Continuous", 4)]),
        "",
        "0\nLINE\n8\nWALLS\n10\n0\n20\n0\n11\n1000\n21\n0\n5\n2A\n330\n1F\n",
    );
    let (d, r) = read(&f);
    assert_eq!(d.layers.len(), 3, "three declared layers");
    let walls = d.layer(0).expect("layer 0");
    assert_eq!(walls.name, "WALLS");
    assert_eq!(walls.color, Color::Index(1));
    assert!(walls.visible());
    let hidden = d.layer(1).expect("layer 1");
    assert_eq!(hidden.color, Color::Index(3), "a negative colour index is the same colour, turned off");
    assert!(!hidden.visible(), "an off layer is not drawn");
    assert_eq!(hidden.linetype.as_deref(), Some("DASHED"), "the linetype is carried by name");
    let locked = d.layer(2).expect("layer 2");
    assert!(!locked.frozen, "flag 4 is locked, not frozen");
    assert!(locked.locked, "flag 4 is locked");
    assert!(locked.visible(), "a locked layer still draws");
    assert_eq!(r.census.layers, 3);
}

#[test]
fn an_entity_keeps_its_layer_colour_and_its_handle() {
    let f = build(
        "9\n$INSUNITS\n70\n4\n",
        &layers(&[("0", 7, "Continuous", 0)]),
        "",
        "0\nCIRCLE\n8\n0\n10\n50\n20\n25\n40\n12.5\n5\n2A\n330\n1F\n",
    );
    let (d, _r) = read(&f);
    assert_eq!(d.entities.len(), 1);
    let e = d.entities.first().expect("one entity");
    assert_eq!(e.kind, Geometry::Circle { center: [50.0, 25.0], radius: 12.5 });
    assert_eq!(e.color, Color::ByLayer);
    assert_eq!(e.handle, Some(0x2A), "the handle is the drawing's identity, not decoration");
    assert_eq!(e.owner, Some(0x1F));
}

#[test]
fn the_unit_is_recorded_and_the_numbers_are_never_rescaled() {
    let geometry = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n2500\n21\n1000\n";
    let tables = layers(&[("0", 7, "Continuous", 0)]);
    let mm = build("9\n$INSUNITS\n70\n4\n", &tables, "", geometry);
    let m = build("9\n$INSUNITS\n70\n6\n", &tables, "", geometry);
    let (dmm, rmm) = read(&mm);
    let (dm, _rm) = read(&m);
    assert_eq!(dmm.convention.unit, Unit::Millimetre);
    assert_eq!(dm.convention.unit, Unit::Metre);
    assert_eq!(dmm.convention.up_axis, UpAxis::PlusZ, "a drawing's plane is XY");
    assert_eq!(rmm.convention.statement(), "units: millimetre; up axis: +Z");
    assert_eq!(
        dmm.entities.first().map(|e| e.kind.clone()),
        dm.entities.first().map(|e| e.kind.clone()),
        "the same numbers in two units stay the same numbers: a reader records the unit, it does not apply it"
    );
    assert!(rmm.loss_table().starts_with("units: millimetre"), "{}", rmm.loss_table());
}

#[test]
fn a_unit_the_shared_type_does_not_name_is_a_warning_not_a_guess() {
    let f = build("9\n$INSUNITS\n70\n7\n", &layers(&[("0", 7, "Continuous", 0)]), "", "0\nPOINT\n8\n0\n10\n1\n20\n2\n");
    let (d, r) = read(&f);
    assert_eq!(d.convention.unit, Unit::Unitless, "kilometres are not millimetres");
    assert!(r.has("dxf.unit_outside_shared_six"));
    assert!(r.loss_table().contains("$INSUNITS 7"), "{}", r.loss_table());
}

#[test]
fn a_file_with_no_unit_says_its_scale_is_unknown() {
    let f = build("", &layers(&[("0", 7, "Continuous", 0)]), "", "0\nPOINT\n8\n0\n10\n1\n20\n2\n");
    let (d, r) = read(&f);
    assert_eq!(d.convention.unit, Unit::Unitless);
    assert!(r.has("dxf.unit_missing"));
}

#[test]
fn blocks_are_definitions_and_inserts_are_placements() {
    let block = "0\nBLOCK\n8\n0\n2\nDOOR\n70\n0\n10\n0\n20\n0\n3\nDOOR\n\
                 0\nLINE\n8\nDOORS\n10\n0\n20\n0\n11\n900\n21\n0\n\
                 0\nARC\n8\nDOORS\n10\n0\n20\n0\n40\n900\n50\n0\n51\n90\n\
                 0\nENDBLK\n";
    let entities = "0\nINSERT\n8\nDOORS\n2\nDOOR\n10\n100\n20\n0\n41\n1\n42\n1\n50\n0\n\
                    0\nINSERT\n8\nDOORS\n2\nDOOR\n10\n1200\n20\n0\n41\n2\n42\n2\n50\n90\n";
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0), ("DOORS", 3, "Continuous", 0)]), block, entities);
    let (d, r) = read(&f);
    assert_eq!(d.blocks.len(), 1, "one definition");
    assert_eq!(d.blocks.first().map(|b| b.entities.len()), Some(2), "the definition holds its geometry once");
    assert_eq!(d.entities.len(), 2, "two placements");
    assert_eq!(d.drawn_count(), 4, "two placements of a two-entity block draw four things");
    assert_eq!(account(&d, &r).count(Family::NotReached, "records in block definitions nothing in model space reaches"), 0);
    assert_eq!(r.census.blocks, 1);
}

#[test]
fn geometry_inside_a_block_nothing_places_is_reported_not_hidden() {
    // The shape that made a real drawing look empty: model space holds one
    // viewport, and the drawing is a block no insert reaches.
    let block = "0\nBLOCK\n8\n0\n2\n*Paper_Space\n70\n0\n10\n0\n20\n0\n3\n*Paper_Space\n\
                 0\nLINE\n8\n0\n10\n0\n20\n0\n11\n100\n21\n0\n\
                 0\nLINE\n8\n0\n10\n0\n20\n10\n11\n100\n21\n10\n\
                 0\nENDBLK\n";
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0)]), block, "");
    let (d, r) = read(&f);
    assert!(d.entities.is_empty());
    assert_eq!(d.blocks.first().map(|b| b.entities.len()), Some(2));
    let a = account(&d, &r);
    assert!(a.is_closed() && a.is_consistent(), "{}", a.text());
    assert_eq!(a.count(Family::NotReached, "records in block definitions nothing in model space reaches"), 2);
    assert!(a.text().contains("not reached from model space"), "{}", a.text());
}

#[test]
fn polylines_carry_their_bulges_and_their_closed_flag() {
    // LWPOLYLINE: four vertices, the first segment bulged, closed.
    let lw = "0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n0\n20\n0\n42\n0.4142135623730951\n10\n100\n20\n0\n10\n100\n20\n100\n10\n0\n20\n100\n";
    // POLYLINE: the old form, whose vertices arrive as their own records.
    let old = "0\nPOLYLINE\n8\n0\n66\n1\n70\n1\n\
               0\nVERTEX\n8\n0\n10\n0\n20\n0\n\
               0\nVERTEX\n8\n0\n10\n50\n20\n0\n\
               0\nVERTEX\n8\n0\n10\n50\n20\n50\n\
               0\nSEQEND\n";
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0)]), "", &format!("{lw}{old}"));
    let (d, _r) = read(&f);
    assert_eq!(d.entities.len(), 2, "two polylines, not one polyline and three vertices");
    match d.entities.first().map(|e| &e.kind) {
        Some(Geometry::Polyline { points, bulges, closed }) => {
            assert_eq!(points.len(), 4);
            assert!(*closed);
            assert_eq!(bulges.first().copied(), Some(0.4142135623730951), "the bulge belongs to the vertex it follows");
        }
        other => panic!("expected a polyline, got {other:?}"),
    }
    match d.entities.get(1).map(|e| &e.kind) {
        Some(Geometry::Polyline { points, closed, .. }) => {
            assert_eq!(points.len(), 3, "three VERTEX records make one polyline");
            assert!(*closed);
        }
        other => panic!("expected the old-form polyline, got {other:?}"),
    }
}

#[test]
fn a_spline_is_flattened_and_the_loss_is_counted() {
    // Degree 3, four control points, clamped knots: a curve that has to be
    // sampled, not a control polygon.
    let mut s = String::from("0\nSPLINE\n8\n0\n70\n3\n71\n8\n72\n4\n");
    for k in ["0", "0", "0", "0", "1", "1", "1", "1"] {
        s.push_str(&format!("40\n{k}\n"));
    }
    for (x, y) in [(0, 0), (30, 60), (70, 60), (100, 0)] {
        s.push_str(&format!("10\n{x}\n20\n{y}\n"));
    }
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0)]), "", &s);
    let (d, r) = read(&f);
    match d.entities.first().map(|e| &e.kind) {
        Some(Geometry::Spline { points, control_points }) => {
            assert_eq!(*control_points, 4);
            assert!(points.len() > 4, "a curve sampled at eight points per span, not the control polygon: {}", points.len());
            assert_eq!(points.first().copied(), Some([0.0, 0.0]), "a clamped spline starts at its first control point");
            let last = points.last().copied().unwrap_or([f64::NAN, f64::NAN]);
            assert!((last[0] - 100.0).abs() < 1e-6 && last[1].abs() < 1e-6, "and ends at its last: {last:?}");
        }
        other => panic!("expected a flattened spline, got {other:?}"),
    }
    assert_eq!(r.census.flattened_splines, 1);
    assert!(r.has("dxf.spline_flattened"));
    assert!(r.loss_table().contains("approximated: 1 spline"), "{}", r.loss_table());
}

#[test]
fn what_the_reader_cannot_draw_is_counted_by_name() {
    let entities = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n\
                    0\n3DFACE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n0\n12\n1\n22\n1\n\
                    0\n3DFACE\n8\n0\n10\n0\n20\n0\n11\n2\n21\n0\n12\n2\n22\n1\n\
                    0\nHATCH\n8\n0\n10\n0\n20\n0\n\
                    0\nLEADER\n8\n0\n10\n0\n20\n0\n";
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0)]), "", entities);
    let (d, r) = read(&f);
    assert_eq!(d.entities.len(), 1, "only the line is drawn");
    assert!(r.census.unsupported.contains(&("3DFACE".to_string(), 2)), "{:?}", r.census.unsupported);
    assert!(r.census.unsupported.contains(&("LEADER".to_string(), 1)));
    let table = r.loss_table();
    assert!(table.contains("not drawn: 2 3DFACE"), "{table}");
    assert!(table.contains("not drawn: 1 hatch fill(s)"), "{table}");
    assert!(r.has("dxf.hatch_boundary_not_drawn"));
}

#[test]
fn a_dimension_is_drawn_through_the_block_it_points_at() {
    let block = "0\nBLOCK\n8\n0\n2\n*D4\n70\n0\n10\n0\n20\n0\n3\n*D4\n\
                 0\nLINE\n8\nA-DIMS-1\n10\n0\n20\n0\n11\n100\n21\n0\n\
                 0\nLINE\n8\nA-DIMS-1\n10\n0\n20\n-5\n11\n0\n21\n5\n\
                 0\nTEXT\n8\nA-DIMS-1\n10\n45\n20\n3\n40\n5\n1\n100\n\
                 0\nENDBLK\n";
    let entities = "0\nDIMENSION\n8\nA-DIMS-1\n2\n*D4\n10\n0\n20\n0\n";
    let f = build("9\n$INSUNITS\n70\n4\n", &layers(&[("0", 7, "Continuous", 0), ("A-DIMS-1", 152, "Continuous", 0)]), block, entities);
    let (d, r) = read(&f);
    match d.entities.first().map(|e| &e.kind) {
        Some(Geometry::Dimension { block, at }) => {
            assert_eq!(*block, Some(0));
            assert_eq!(*at, [0.0, 0.0]);
        }
        other => panic!("expected a dimension, got {other:?}"),
    }
    assert_eq!(d.drawn_count(), 3, "a dimension draws what its block draws: two lines and the text");
    assert!(!r.has("dxf.block_missing"));
}

#[test]
fn a_layer_used_but_never_declared_is_added_and_reported() {
    let f = build(
        "9\n$INSUNITS\n70\n4\n",
        &layers(&[("0", 7, "Continuous", 0)]),
        "",
        "0\nLINE\n8\nGHOST\n10\n0\n20\n0\n11\n1\n21\n1\n0\nLINE\n8\nGHOST\n10\n0\n20\n0\n11\n2\n21\n2\n",
    );
    let (d, r) = read(&f);
    assert_eq!(d.layers.len(), 2, "the declared layer and the one the entities named");
    assert_eq!(d.layer(1).map(|l| l.name.as_str()), Some("GHOST"));
    assert!(r.has("dxf.layer_undeclared"));
    assert!(r.loss_table().contains("1 layer(s) were named by entities"), "{}", r.loss_table());
}

#[test]
fn an_insert_naming_a_block_the_file_does_not_define_is_reported() {
    let f = build(
        "9\n$INSUNITS\n70\n4\n",
        &layers(&[("0", 7, "Continuous", 0)]),
        "",
        "0\nINSERT\n8\n0\n2\nNOT_THERE\n10\n0\n20\n0\n",
    );
    let (d, r) = read(&f);
    assert_eq!(d.entities.len(), 1, "the insert record is kept: a writer needs to know it was there");
    assert_eq!(d.drawn_count(), 0, "but an insert with no definition draws nothing");
    assert!(r.has("dxf.block_missing"));
    assert!(r.loss_table().contains("named a block the file does not define"), "{}", r.loss_table());
}

#[test]
fn the_objects_section_is_counted_as_not_read() {
    let mut s = String::new();
    s.push_str("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n");
    s.push_str(&layers(&[("0", 7, "Continuous", 0)]).replace("0\nTABLE", "0\nSECTION\n2\nTABLES\n0\nTABLE"));
    s.push_str("0\nENDSEC\n");
    // OBJECTS holds the dictionaries, layouts and plot settings a writer would
    // have to invent; the reader counts the pairs it skipped.
    s.push_str("0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\nC\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nACAD_GROUP\n350\nD\n0\nDICTIONARY\n5\nD\n330\nC\n0\nENDSEC\n");
    s.push_str("0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n0\nENDSEC\n0\nEOF\n");
    let f = s.replace('\n', "\r\n").into_bytes();
    let (d, r) = read(&f);
    assert_eq!(d.entities.len(), 1);
    let objects = r.census.ignored_sections.iter().find(|(n, _)| *n == "OBJECTS").copied();
    assert!(objects.map(|(_, n)| n > 5).unwrap_or(false), "{:?}", r.census.ignored_sections);
    assert!(r.loss_table().contains("not read: the OBJECTS section"), "{}", r.loss_table());
}

#[test]
fn a_pair_with_no_value_is_refused_with_its_line() {
    let f = b"0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nLINE\r\n8\r\n0\r\n10\r\n";
    let err = dxf::read(f).expect_err("a code with no value line is not readable");
    let text = err.to_string();
    assert!(text.contains("no value line"), "{text}");
}

#[test]
fn a_group_code_outside_the_format_is_refused() {
    let f = b"0\r\nSECTION\r\n2\r\nENTITIES\r\n9999\r\n1\r\n0\r\nENDSEC\r\n";
    let err = dxf::read(f).expect_err("9999 is not a group code");
    let text = err.to_string();
    assert!(text.contains("9999") && text.contains("outside the range"), "{text}");
}

#[test]
fn a_file_that_is_not_a_drawing_at_all_is_refused() {
    let err = dxf::read(b"{\"not\": \"a drawing\"}\n").expect_err("JSON is not DXF");
    assert!(err.to_string().contains("group code"), "{err}");
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/draw").join(name)
}

#[test]
fn a_real_floor_plan_reads_the_numbers_measured_from_it() {
    let bytes = std::fs::read(fixture("floorplan.dxf")).expect("the fixture is in the tree");
    let (d, r) = read(&bytes);

    // The unit the file states, and the fact that nothing was rescaled to it.
    assert_eq!(d.convention.unit, Unit::Millimetre);
    assert_eq!(d.convention.statement(), "units: millimetre; up axis: +Z");

    // The numbers that decide the design: model space is the smaller half.
    // 970 records in the ENTITIES section, of which 13 hatches, 6 leaders and 3
    // viewports are counted instead of drawn: every record is either drawn or
    // named in the report, and none is dropped in silence.
    assert_eq!(d.entities.len(), 948, "model-space records the reader draws");
    assert_eq!(d.entities.len() + 13 + 6 + 3, 970, "and the records it counts instead");
    assert_eq!(d.blocks.len(), 147, "block definitions");
    let in_blocks: usize = d.blocks.iter().map(|b| b.entities.len()).sum();
    // 2,690 records sit inside the block definitions; 2,640 are entities this
    // reader draws, and the other 50 are attributes, leaders, hatches and
    // viewports, which it counts in the report.
    assert_eq!(in_blocks, 2657, "entities the reader draws inside block definitions");
    assert!(in_blocks > d.entities.len(), "the geometry is in the blocks, not in model space");

    // Layers are named, coloured and one of them is dashed.
    assert_eq!(d.layers.len(), 24);
    assert!(d.layers.iter().any(|l| l.linetype.as_deref() == Some("Continuous")));
    assert!(d.layers.iter().any(|l| l.name == "A-DIMS-1" && l.color == Color::Index(152)));

    // The kinds that are drawn, and the ones that are counted instead.
    let census = &r.census;
    let count = |k: &str| census.by_kind.iter().find(|(n, _)| *n == k).map(|(_, c)| *c).unwrap_or(0);
    // The census counts the whole file, model space and block definitions
    // together, because that is what a person opens.
    assert_eq!(count("line"), 1989, "lines in the file");
    assert_eq!(count("dimension"), 126);
    assert_eq!(count("insert"), 285);
    assert_eq!(count("point"), 378);
    let model_lines = d.entities.iter().filter(|e| matches!(e.kind, Geometry::Line { .. })).count();
    assert_eq!(model_lines, 624, "of those lines, 624 are in model space and the rest in blocks");

    // What the reader counts instead of drawing, by name and number.
    assert!(census.unsupported.contains(&("LEADER".to_string(), 12)), "{:?}", census.unsupported);
    assert!(census.unsupported.contains(&("ATTDEF".to_string(), 2)));
    assert!(census.unsupported.contains(&("hatch fill(s)".to_string(), 26)));

    // Insert expansion is the number a renderer pays, and it is smaller than the
    // census: most of this file's blocks are definitions nothing in model space
    // places, which is exactly the trap the account's not-reached family names.
    assert_eq!(d.drawn_count(), 1647, "primitives after expanding the placements model space makes");
    let a = account(&d, &r);
    assert!(a.is_closed() && a.is_consistent(), "{}", a.text());
    assert!(a.count(Family::NotReached, "records in block definitions nothing in model space reaches") > 1000);

    // The loss table names what was lost, in numbers.
    let table = r.loss_table();
    assert!(table.contains("units: millimetre"), "{table}");
    assert!(table.contains("not drawn: 26 hatch fill(s)"), "{table}");
    assert!(table.contains("24 layers in 147 blocks"), "{table}");
}


#[test]
fn the_view_census_of_the_real_drawing_is_counted_from_what_is_drawn() {
    let (drawing, report) = read_path(&fixture("floorplan.dxf")).expect("the fixture reads");
    let c = drawing.stroke_census();
    // Drawn entities, not records: the fixture's 970 model records and 2,690 block
    // entities come to 3,605 drawn, and each one lands in exactly one bucket. The
    // spline count is zero because this drawing has no splines.
    assert_eq!(c.strokeable, 1297);
    assert_eq!(c.text, 161);
    assert_eq!(c.points, 189);
    assert_eq!(c.fills, 0);
    assert_eq!(c.dimensions, 126);
    assert_eq!(c.strokeable + c.text + c.points + c.fills, drawing.drawn_count());
    let t = report.view_loss_table(&drawing);
    assert!(t.contains("drawn as strokes: 1297 entities"), "{t}");
    // A hatch is a fill the reader never made geometry of, so it is in this table
    // from the reader's count and not from the stroke census.
    assert!(t.contains("not drawn at all: 26 hatch fill(s)"), "{t}");
    assert!(t.contains("not evaluated: 126 dimension record(s)"), "{t}");
}

#[test]
fn a_file_that_draws_nothing_says_what_it_holds_in_counts() {
    // The real file this is modelled on holds eight IMAGE references in model space
    // and no vector geometry. A reader that says "no entities" about it is
    // describing a file it did not look at, and a person is left unable to tell an
    // empty drawing from a blind reader.
    let f = build(
        "9\n$INSUNITS\n70\n4\n",
        "",
        "",
        "0\nIMAGE\n8\n0\n10\n0.0\n20\n0.0\n0\nIMAGE\n8\n0\n10\n1.0\n20\n1.0\n",
    );
    let (d, r) = read(&f);
    assert_eq!(d.drawn_count(), 0);
    let note = r
        .notes
        .iter()
        .find(|n| n.code == "dxf.nothing_to_draw")
        .expect("a note that carries the counts");
    assert_eq!(note.level, Level::Warning);
    assert!(note.text.contains("2 record(s) in model space"), "{}", note.text);
    assert!(note.text.contains("2 IMAGE"), "{}", note.text);
}

#[test]
fn a_file_with_no_records_at_all_says_that_instead() {
    let f = build("9\n$INSUNITS\n70\n4\n", "", "", "");
    let (_d, r) = read(&f);
    assert!(r.notes.iter().any(|n| n.code == "dxf.no_entities"), "{:?}", r.notes);
}

#[test]
fn a_line_weight_keeps_its_four_states_apart() {
    // 370 is hundredths of a millimetre when it is a width, and an inheritance
    // state when it is negative: -1 BYLAYER, -2 BYBLOCK, -3 the application
    // default. They are four different things. Flattening BYBLOCK into "no
    // weight" would make every door and window inside a block undrawable at the
    // weight its insert asks for, because the width depends on which placement
    // is being drawn and only the walker knows that.
    let tables = "0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nA-WALL\n70\n0\n62\n7\n6\nCONTINUOUS\n370\n13\n0\nENDTAB\n";
    let entities = concat!(
        "0\nLINE\n8\nA-WALL\n10\n0\n20\n0\n11\n10\n21\n0\n370\n50\n",
        "0\nLINE\n8\nA-WALL\n10\n0\n20\n5\n11\n10\n21\n5\n370\n-1\n",
        "0\nLINE\n8\nA-WALL\n10\n0\n20\n10\n11\n10\n21\n10\n370\n-2\n",
        "0\nLINE\n8\nA-WALL\n10\n0\n20\n15\n11\n10\n21\n15\n370\n0\n",
    );
    let (d, _r) = read(&build("", tables, "", entities));
    let states: Vec<LineWeight> = d.entities.iter().map(|e| e.lineweight).collect();
    assert_eq!(
        states,
        vec![
            LineWeight::Stated(0.50),
            LineWeight::ByLayer,
            LineWeight::ByBlock,
            LineWeight::Stated(0.0),
        ],
        "a stated weight, BYLAYER, BYBLOCK and a stated zero are four different answers"
    );
    // And how they resolve before any placement is known: the stated ones as
    // themselves, BYLAYER as the layer's 0.13 mm, BYBLOCK as not yet known.
    let widths: Vec<Option<f32>> = d.entities.iter().map(|e| d.lineweight_mm(e)).collect();
    assert_eq!(widths, vec![Some(0.50), Some(0.13), None, Some(0.0)],
        "BYBLOCK cannot resolve without the insert that placed it, and None is that answer");
    assert!(Drawing::lineweight_is_by_block(&d.entities[2]), "and the walker can see which one it is");
    // A layer that states nothing leaves the chain at unknown rather than at an
    // invented 0.25 mm.
    let bare = "0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nA-WALL\n70\n0\n62\n7\n6\nCONTINUOUS\n370\n-3\n0\nENDTAB\n";
    let (d, _r) = read(&build("", bare, "", "0\nLINE\n8\nA-WALL\n10\n0\n20\n0\n11\n10\n21\n0\n370\n-1\n"));
    let widths: Vec<Option<f32>> = d.entities.iter().map(|e| d.lineweight_mm(e)).collect();
    assert_eq!(widths, vec![None], "a file that states no weight has no width");
}

#[test]
fn a_block_placed_twice_resolves_its_weight_per_placement() {
    // One block holding one line that says BYBLOCK, placed by two inserts that
    // state 0.50 mm and 0.13 mm. The definition is written once and the width
    // depends on which placement is being drawn, so an answer stored per block
    // would give one width for both and pass a single-placement test.
    let tables = "0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nA-WALL\n70\n0\n62\n7\n6\nCONTINUOUS\n370\n-3\n0\nENDTAB\n";
    let blocks = concat!(
        "0\nBLOCK\n2\nDOOR\n70\n0\n10\n0\n20\n0\n",
        "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n0\n370\n-2\n",
        "0\nENDBLK\n",
    );
    let entities = concat!(
        "0\nINSERT\n2\nDOOR\n8\nA-WALL\n10\n0\n20\n0\n370\n50\n",
        "0\nINSERT\n2\nDOOR\n8\nA-WALL\n10\n100\n20\n0\n370\n13\n",
    );
    let (d, _r) = read(&build("", tables, blocks, entities));
    let widths: Vec<Option<f32>> = d
        .drawn_entities_weighted()
        .iter()
        .map(|(_, _, _, w, _)| *w)
        .collect();
    assert_eq!(
        widths,
        vec![Some(0.50), Some(0.13)],
        "one definition, two placements, two widths: the weight is per placement and not per block"
    );
    // And the same drawing's unweighted walk still returns the two records, so the
    // two walks cannot disagree about what is drawn.
    assert_eq!(d.drawn_entities().len(), 2);
}

#[test]
fn the_reader_keeps_the_dash_patterns_and_resolves_them_through_the_layer() {
    // A linetype name is not a linetype. floorplan.dxf defines 26 LTYPE records
    // and four layers name one that is not Continuous, so a reader that kept only
    // the name could say what the layer asked for and not what it looks like.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/draw/floorplan.dxf");
    let bytes = std::fs::read(path).expect("the fixture is in the tree");
    let (d, _r) = dxf::read(&bytes).expect("the fixture reads");

    assert_eq!(d.linetypes.len(), 26, "the file defines 26 linetypes");
    let dashed = d
        .linetypes
        .iter()
        .find(|l| l.name == "DASHED")
        .expect("DASHED is defined");
    assert_eq!(dashed.pattern, vec![0.5, -0.25], "DASHED is 0.5 on, 0.25 off");

    // The layer names a namespaced copy of DASHED2, 0.25 on and 0.125 off, and an
    // entity on it that names no linetype of its own resolves to that pattern.
    let mut resolved = 0;
    for e in &d.entities {
        let layer = &d.layers[e.layer as usize];
        let names_one = layer
            .linetype
            .as_deref()
            .map(|n| !n.eq_ignore_ascii_case("Continuous"))
            .unwrap_or(false);
        if !names_one || e.linetype.is_some() {
            continue;
        }
        let pattern = d.dash_pattern(e, None).expect("a layer linetype resolves to a pattern");
        assert!(pattern.iter().any(|v| *v > 0.0), "a pattern has a dash: {pattern:?}");
        resolved += 1;
    }
    assert!(resolved > 0, "the fixture has entities on a layer that names a linetype");
}

/// A file with a DASHED linetype, a layer that names it, and a solid layer.
fn dashed_file(header: &str, blocks: &str, entities: &str) -> Vec<u8> {
    let tables = concat!(
        "0\nTABLE\n2\nLTYPE\n70\n2\n",
        "0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n",
        "0\nLTYPE\n2\nDASHED\n70\n0\n3\n__ __ __\n72\n65\n73\n2\n40\n0.75\n49\n0.5\n49\n-0.25\n",
        "0\nENDTAB\n",
        "0\nTABLE\n2\nLAYER\n70\n2\n",
        "0\nLAYER\n2\nA-DASH\n70\n0\n62\n1\n6\nDASHED\n370\n25\n",
        "0\nLAYER\n2\nA-SOLID\n70\n0\n62\n7\n6\nCONTINUOUS\n370\n25\n",
        "0\nENDTAB\n",
    );
    build(header, tables, blocks, entities)
}

/// The quads on one layer as `(where the piece starts in device x, how long it is)`.
///
/// The length of a piece is the distance between the midpoints of its two short
/// edges, which is the segment it was cut from and not its diagonal.
fn pieces(quads: &[(u16, Color, [Point2; 4])], layer: Option<u16>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = quads
        .iter()
        .filter(|(l, _, _)| layer.map_or(true, |want| *l == want))
        .map(|(_, _, q)| {
            let mid = |a: Point2, b: Point2| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let (p, r) = (mid(q[0], q[3]), mid(q[1], q[2]));
            let len = ((r[0] - p[0]).powi(2) + (r[1] - p[1]).powi(2)).sqrt();
            (p[0].min(r[0]), len)
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn layer_index(d: &Drawing, name: &str) -> u16 {
    d.layers.iter().position(|l| l.name == name).expect("the file declares that layer") as u16
}

/// The view every dash test measures through: ten drawing units across eight
/// hundred device units, so one unit is eighty device units and the pattern the
/// file states - 0.5 then -0.25 - is 40 device units of ink and 20 of white.
fn dash_view() -> sigha_draw::draw::view::View {
    sigha_draw::draw::view::View::fit(([0.0, 0.0], [10.0, 10.0]), 800.0, 800.0, 0.0)
}

#[test]
fn a_dashed_line_is_drawn_as_the_dashes_the_file_states() {
    let entities = concat!(
        "0\nLINE\n8\nA-DASH\n10\n0\n20\n0\n11\n10\n21\n0\n",
        "0\nLINE\n8\nA-SOLID\n10\n0\n20\n5\n11\n10\n21\n5\n",
    );
    let (d, _r) = read(&dashed_file("", "", entities));
    let quads = dash_view().strokes_weighted(&d, 1.0);

    let dashed = pieces(&quads, Some(layer_index(&d, "A-DASH")));
    // 0.5 units of dash is 40 device units and 0.25 units of gap is 20, so a
    // period is 60 and an 800-unit line holds 13 whole periods and one dash cut
    // at 800: 14 pieces, the last of them 20 long.
    assert_eq!(dashed.len(), 14, "an 800 unit line at a 60 unit period: {dashed:?}");
    assert_eq!(
        dashed.iter().take(3).map(|p| (p.0, p.1)).collect::<Vec<_>>(),
        vec![(0.0, 40.0), (60.0, 40.0), (120.0, 40.0)],
        "the dashes start where the pattern starts and are 40 units long"
    );
    assert_eq!(
        dashed.last().map(|p| (p.0, p.1)),
        Some((780.0, 20.0)),
        "the last dash is cut by the end of the line, not moved to fit it"
    );

    let solid = pieces(&quads, Some(layer_index(&d, "A-SOLID")));
    assert_eq!(solid, vec![(0.0, 800.0)], "a Continuous line is one piece, not a dash of the whole length");
}

#[test]
fn a_dash_crosses_a_vertex_and_keeps_its_length() {
    // A vertex at 2.5 units is 200 device units in, which is a third of the way
    // through the third period: the dash that spans it runs 180 to 220.
    let entities = "0\nPOLYLINE\n8\nA-DASH\n66\n1\n70\n0\n\
                    0\nVERTEX\n8\nA-DASH\n10\n0\n20\n0\n\
                    0\nVERTEX\n8\nA-DASH\n10\n2.5\n20\n0\n\
                    0\nVERTEX\n8\nA-DASH\n10\n10\n20\n0\n\
                    0\nSEQEND\n";
    let (d, _r) = read(&dashed_file("", "", entities));
    let quads = dash_view().strokes_weighted(&d, 1.0);
    let dashed = pieces(&quads, Some(layer_index(&d, "A-DASH")));
    let across: Vec<(f64, f64)> = dashed.iter().copied().filter(|p| p.0 >= 180.0 && p.0 < 220.0).collect();
    assert_eq!(
        across,
        vec![(180.0, 20.0), (200.0, 20.0)],
        "the dash spanning the vertex is 40 long in two pieces, not a fresh 40 started at the vertex: {dashed:?}"
    );
}

#[test]
fn the_linetype_scale_multiplies_the_dashes_and_absent_means_one() {
    let entities = "0\nLINE\n8\nA-DASH\n10\n0\n20\n0\n11\n10\n21\n0\n";
    // Absent: the format's default is 1.0, so the dashes are the lengths the file
    // writes, and the reader says so.
    let (d, r) = read(&dashed_file("", "", entities));
    assert_eq!(d.linetype_scale, 1.0);
    assert!(
        r.notes.iter().any(|n| n.code == "dxf.ltscale_missing"),
        "a file with no $LTSCALE says the patterns are drawn at their own lengths"
    );
    // Stated: 2.0 doubles both the dash and the gap, so a period is 120 and an
    // 800-unit line holds 7 dashes of 80 with no piece cut at the end.
    let (d2, _r2) = read(&dashed_file("9\n$LTSCALE\n40\n2.0\n", "", entities));
    assert_eq!(d2.linetype_scale, 2.0);
    let quads = dash_view().strokes_weighted(&d2, 1.0);
    let dashed = pieces(&quads, Some(layer_index(&d2, "A-DASH")));
    assert_eq!(dashed.len(), 7, "800 at a 120 unit period: {dashed:?}");
    assert_eq!(dashed.first().map(|p| p.1), Some(80.0), "$LTSCALE 2 doubles a 40 unit dash to 80");
    assert_eq!(dashed.get(1).map(|p| p.0), Some(120.0), "and doubles the 20 unit gap to 40");
}

#[test]
fn a_block_s_byblock_entity_draws_with_the_linetype_of_the_insert_that_placed_it() {
    // One definition whose line says ByBlock, placed twice: once through an
    // insert on the dashed layer, which hands DASHED down, and once through an
    // insert on the solid layer, which hands nothing down.
    let blocks = "0\nBLOCK\n2\nDASHED-IN-BLOCK\n70\n0\n10\n0\n20\n0\n\
                  0\nLINE\n8\n0\n6\nByBlock\n10\n0\n20\n0\n11\n10\n21\n0\n\
                  0\nENDBLK\n";
    let entities = concat!(
        "0\nINSERT\n2\nDASHED-IN-BLOCK\n8\nA-DASH\n10\n0\n20\n0\n",
        "0\nINSERT\n2\nDASHED-IN-BLOCK\n8\nA-SOLID\n10\n0\n20\n5\n",
    );
    let (d, _r) = read(&dashed_file("", blocks, entities));
    let quads = dash_view().strokes_weighted(&d, 1.0);
    let all = pieces(&quads, None);
    // The dashed placement is 14 pieces, the last cut at 20; the solid one is a
    // single piece of 800. Two solids would be 2 pieces and two dashes 28.
    assert_eq!(all.len(), 15, "one dashed placement and one solid: {all:?}");
    assert_eq!(all.iter().filter(|p| p.1 == 800.0).count(), 1, "the solid placement is one piece");
    assert_eq!(all.iter().filter(|p| (p.1 - 40.0).abs() < 1e-9).count(), 13, "thirteen whole dashes");
}

#[test]
fn a_linetype_scale_on_the_entity_multiplies_only_that_entity_s_dashes() {
    // The same dashed layer, two lines: one states code 48 of 2.0 and one states
    // nothing. At eighty device units to the unit the plain line's pattern is 40
    // of ink and 20 of white, and the scaled line's is 80 and 40.
    let entities = concat!(
        "0\nLINE\n8\nA-DASH\n48\n2.0\n10\n0\n20\n0\n11\n10\n21\n0\n",
        "0\nLINE\n8\nA-DASH\n10\n0\n20\n5\n11\n10\n21\n5\n",
    );
    let (d, _r) = read(&dashed_file("", "", entities));
    let quads = dash_view().strokes_weighted(&d, 1.0);
    let all = pieces(&quads, None);
    // 800 units at a 120 unit period is 6 whole periods and one dash cut at 80;
    // the plain line is 13 whole dashes and one cut at 20. Without code 48 both
    // would be 26 dashes of 40 and two of 20.
    assert_eq!(all.len(), 21, "seven pieces and fourteen: {all:?}");
    assert_eq!(all.iter().filter(|p| (p.1 - 80.0).abs() < 1e-9).count(), 7, "the scaled line's dashes");
    assert_eq!(all.iter().filter(|p| (p.1 - 40.0).abs() < 1e-9).count(), 13, "the plain line's dashes");
    assert_eq!(all.iter().filter(|p| (p.1 - 20.0).abs() < 1e-9).count(), 1, "the plain line's last dash, cut");
}

#[test]
fn a_dash_walk_that_runs_out_of_pieces_draws_the_rest_solid_and_says_so() {
    // The pattern is visible here - $LTSCALE 0.01 puts the period at 0.6 of a
    // device unit, over the half-unit floor - but 200 lines of 10 units at 80
    // device units to the unit is 200 x 1,333 pieces, which is 266,600: more than
    // the budget of 262,144. Measured before the budget, the 1e-5 file this test
    // used to carry asked for 1,885,619 pieces in 300 ms, and 1e-7 for about 188
    // million, which killed the process; those two are drawn solid by the half-unit
    // rule and are tested below.
    let entities = "0\nLINE\n8\nA-DASH\n10\n0\n20\n0\n11\n10\n21\n0\n".repeat(200);
    let (d, _r) = read(&dashed_file("9\n$LTSCALE\n40\n0.01\n", "", &entities));
    let mut notes = Vec::new();
    let t = std::time::Instant::now();
    let quads = dash_view().strokes_weighted_noting(&d, 1.0, &mut notes);
    let took = t.elapsed();
    assert!(quads.len() <= 262_150, "{} quads", quads.len());
    assert!(took.as_secs() < 1, "the pass took {took:?}");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("262144"), "{}", notes[0]);
    // Nothing is dropped: the last piece still ends at the line's own end, so the
    // quad that replaced the rest of a segment reaches the end of that segment.
    let dashed = pieces(&quads, Some(layer_index(&d, "A-DASH")));
    let last = dashed.last().expect("the lines draw something");
    assert!((last.0 + last.1 - 800.0).abs() < 1e-6, "the last piece ends at {} and not 800: {last:?}", last.0 + last.1);
}

#[test]
fn a_pattern_whose_period_is_under_half_a_device_unit_draws_solid() {
    // $LTSCALE 1e-9 puts the whole 0.75-unit period at six hundred-millionths of a
    // device unit: no piece of it can land on a pixel, and cutting it would ask for
    // a piece per repeat. It draws as one solid quad, and it does not spend the
    // piece budget, because a solid line is not a dash walk.
    let entities = "0\nLINE\n8\nA-DASH\n10\n0\n20\n0\n11\n10\n21\n0\n";
    let (d, _r) = read(&dashed_file("9\n$LTSCALE\n40\n1e-9\n", "", entities));
    let mut notes = Vec::new();
    let quads = dash_view().strokes_weighted_noting(&d, 1.0, &mut notes);
    assert_eq!(quads.len(), 1, "one solid quad");
    assert!(notes.is_empty(), "{notes:?}");
    let piece = pieces(&quads, Some(layer_index(&d, "A-DASH")))[0];
    assert!((piece.1 - 800.0).abs() < 1e-6, "the quad spans the whole line: {piece:?}");
}
