//! The drawing document: the geometry a precision file holds, with the layers,
//! blocks and unit it stated.
//!
//! This is not a picture. A drawing is geometry plus the names it was organised
//! under: a layer is not a colour, it is a named class of things with a colour and
//! a line style, and a block is not a group of shapes, it is a definition placed
//! any number of times at any scale. Everything here keeps those distinctions, so
//! a window can zoom into a line and the line stays a line, and a writer can put
//! back what it took.
//!
//! What is deliberately not here: rasterisation, page layout, or a colour palette.
//! A colour is carried as the file stated it (an index or a true colour), because
//! resolving an index is the renderer's table and the index is the file's own
//! data. Units are the shared [`crate::unit::Unit`], recorded and never applied.
//!
//! Every reader in this module returns the document plus a [`Report`] naming what
//! it ignored, flattened or assumed, and anything it cannot express is refused by
//! name through [`Error`], which is the mesh readers' error type reused rather
//! than copied: a reader's failures are the same four things in every format.

use crate::unit::{Convention, Unit, UpAxis};
use std::fmt;

/// A point in the drawing's own plane, in the drawing's own unit.
pub type Point2 = [f64; 2];

pub use crate::mesh::Error;

/// How an entity is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// Take the layer's colour, which is what most of a drawing does.
    ByLayer,
    /// Take the colour of the block reference that placed it.
    ByBlock,
    /// An AutoCAD Color Index, 1 to 255. The index is the file's own data; the
    /// palette that resolves it belongs to the renderer.
    Index(u8),
    /// A 24-bit colour, 0xRRGGBB, as the file stated it.
    True(u32),
}

impl Color {
    /// The RGB a colour resolves to, when it carries one of its own.
    pub fn own_rgb(self) -> Option<[u8; 3]> {
        match self {
            Color::True(v) => Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]),
            _ => None,
        }
    }
}

/// A named class of entities: what it is called, how it draws, and whether it is
/// shown at all.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    /// The line style's name as the file stated it. The dash pattern that name
    /// stands for is the file's linetype table, which a reader records by name.
    pub linetype: Option<String>,
    /// Line weight in millimetres when the file states one; None means "default".
    pub lineweight_mm: Option<f32>,
    /// Off layers are not drawn. A file can turn a layer off and still hold
    /// entities on it, which is not the same as those entities not existing.
    pub off: bool,
    /// A frozen layer is not drawn and is not regenerated either.
    pub frozen: bool,
    pub locked: bool,
}

impl Layer {
    pub fn new(name: impl Into<String>, color: Color) -> Layer {
        Layer { name: name.into(), color, linetype: None, lineweight_mm: None, off: false, frozen: false, locked: false }
    }

    /// Whether anything on this layer reaches the screen.
    pub fn visible(&self) -> bool {
        !self.off && !self.frozen
    }
}

/// One piece of geometry.
///
/// Two-dimensional on purpose: a drawing's entities live in its plane, and the
/// third coordinate a file may carry is not a modelling dimension. A format with
/// real 3D bodies is a mesh format and belongs to the mesh lane.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Line { a: Point2, b: Point2 },
    /// A run of vertices, optionally closed. `bulges` is parallel to `points` and
    /// holds the arc bulge of the segment that starts at each vertex, which is
    /// how a drawing states an arc inside a polyline: `tan(included_angle / 4)`,
    /// zero for a straight segment, negative for a clockwise one. An empty
    /// `bulges` means every segment is straight.
    Polyline { points: Vec<Point2>, bulges: Vec<f64>, closed: bool },
    Circle { center: Point2, radius: f64 },
    /// A circular arc. Angles are degrees counter-clockwise from +X, as the file
    /// states them, and the arc runs from `start_deg` to `end_deg`; when the end
    /// is less than the start it wraps through 360.
    Arc { center: Point2, radius: f64, start_deg: f64, end_deg: f64 },
    /// An elliptical arc: the major axis as a vector from the centre, the ratio of
    /// the minor to the major axis, and the parametric angles in radians.
    Ellipse { center: Point2, major_axis: Point2, ratio: f64, start_rad: f64, end_rad: f64 },
    Point { at: Point2 },
    /// A filled triangle or quadrilateral, in the file's own vertex order.
    Solid { points: Vec<Point2> },
    Text { at: Point2, height: f64, rotation_deg: f64, text: String },
    MText { at: Point2, height: f64, rotation_deg: f64, text: String },
    /// A block placed in the drawing: the block's index, the point its base lands
    /// on, a per-axis scale and a rotation. This is a placement, not a copy: the
    /// definition stays in [`Drawing::blocks`] once however many times it is used.
    Insert { block: u16, at: Point2, scale: Point2, rotation_deg: f64 },
    /// A dimension, drawn through the anonymous block it points at. The block
    /// holds the lines, arrows and text that were drawn for it, so a first reader
    /// can show a dimension without evaluating it. `block` is None when the file
    /// references a block it does not define, which is reported.
    Dimension { block: Option<u16>, at: Point2 },
    /// A spline flattened to a polyline by the reader, with the count of control
    /// points it came from so a report can say what was approximated.
    Spline { points: Vec<Point2>, control_points: usize },
}

impl Geometry {
    /// The name a report prints for this kind of geometry.
    pub fn kind(&self) -> &'static str {
        match self {
            Geometry::Line { .. } => "line",
            Geometry::Polyline { .. } => "polyline",
            Geometry::Circle { .. } => "circle",
            Geometry::Arc { .. } => "arc",
            Geometry::Ellipse { .. } => "ellipse",
            Geometry::Point { .. } => "point",
            Geometry::Solid { .. } => "solid",
            Geometry::Text { .. } => "text",
            Geometry::MText { .. } => "mtext",
            Geometry::Insert { .. } => "insert",
            Geometry::Dimension { .. } => "dimension",
            Geometry::Spline { .. } => "spline",
        }
    }

    /// The points this geometry places, for an extents calculation.
    pub fn points(&self) -> Vec<Point2> {
        match self {
            Geometry::Line { a, b } => vec![*a, *b],
            Geometry::Polyline { points, .. } => points.clone(),
            Geometry::Circle { center, radius } | Geometry::Arc { center, radius, .. } => {
                vec![[center[0] - radius, center[1] - radius], [center[0] + radius, center[1] + radius]]
            }
            Geometry::Ellipse { center, major_axis, ratio, .. } => {
                let r = (major_axis[0] * major_axis[0] + major_axis[1] * major_axis[1]).sqrt();
                let m = r.max(r * ratio);
                vec![[center[0] - m, center[1] - m], [center[0] + m, center[1] + m]]
            }
            Geometry::Point { at } => vec![*at],
            Geometry::Solid { points } => points.clone(),
            Geometry::Text { at, .. } | Geometry::MText { at, .. } => vec![*at],
            Geometry::Insert { at, .. } | Geometry::Dimension { at, .. } => vec![*at],
            Geometry::Spline { points, .. } => points.clone(),
        }
    }
}

/// One entity: its geometry, the layer it belongs to, and its own colour when it
/// overrides the layer's.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    /// Index into [`Drawing::layers`]. A reader appends a layer for a name the
    /// file used without declaring, so this always resolves.
    pub layer: u16,
    pub color: Color,
    pub kind: Geometry,
    /// The entity's own identifier in the file, when it has one. A drawing's
    /// handles are its identity: two drawings that look the same and differ in
    /// their handles are different drawings, and a writer that drops them writes a
    /// new drawing. Kept here so a writer does not have to invent them.
    pub handle: Option<u64>,
    /// The identifier of the entity that owns this one, when the file states it.
    pub owner: Option<u64>,
}

/// A block definition: geometry with a name and a base point, placed by inserts.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// The point of the block that lands on an insert's insertion point.
    pub base: Point2,
    pub entities: Vec<Entity>,
}

/// A drawing as a reader found it.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// The unit and up axis the file stated. Nothing is rescaled to match them.
    pub convention: Convention,
    /// The drawing's own stated extents, when it states them. This is a hint from
    /// the file, not a computed bound.
    pub extents: Option<(Point2, Point2)>,
    pub layers: Vec<Layer>,
    pub blocks: Vec<Block>,
    /// The entities of the drawing's model space.
    pub entities: Vec<Entity>,
}

impl Drawing {
    pub fn new(convention: Convention) -> Drawing {
        Drawing { convention, extents: None, layers: vec![], blocks: vec![], entities: vec![] }
    }

    pub fn layer(&self, index: u16) -> Option<&Layer> {
        self.layers.get(index as usize)
    }

    pub fn block(&self, index: u16) -> Option<&Block> {
        self.blocks.get(index as usize)
    }

    /// The index of the block called `name`, if the file defined one.
    pub fn block_index(&self, name: &str) -> Option<u16> {
        self.blocks.iter().position(|b| b.name == name).map(|i| i as u16)
    }

    /// Every entity that reaches the screen, with block inserts expanded.
    ///
    /// The count is what a renderer has to draw, which is the number that matters:
    /// a drawing whose model space holds 970 records and whose blocks hold 2,690
    /// entities draws far more than 970 things. Expansion is bounded by depth so a
    /// block that places itself cannot loop, and a block index that does not
    /// resolve contributes nothing (the reader reports that case).
    pub fn drawn_entities(&self) -> Vec<(u16, Color, &Geometry)> {
        let mut out = Vec::new();
        for e in &self.entities {
            self.collect(e, 0, &mut out);
        }
        out
    }

    fn collect<'a>(&'a self, e: &'a Entity, depth: u16, out: &mut Vec<(u16, Color, &'a Geometry)>) {
        const MAX_DEPTH: u16 = 32;
        if depth > MAX_DEPTH {
            return;
        }
        // A placement is not something to draw: it is the instruction to draw the
        // definition's entities here. Counting the insert as well would count the
        // block once more than it is drawn.
        let placed = match &e.kind {
            Geometry::Insert { block, .. } => Some(*block),
            Geometry::Dimension { block: Some(b), .. } => Some(*b),
            _ => None,
        };
        match placed {
            Some(i) => {
                if let Some(b) = self.block(i) {
                    for inner in &b.entities {
                        self.collect(inner, depth + 1, out);
                    }
                }
            }
            None => out.push((e.layer, e.color, &e.kind)),
        }
    }

    /// How many primitives the drawing draws once blocks are expanded.
    pub fn drawn_count(&self) -> usize {
        self.drawn_entities().len()
    }

    /// The bound of every point the drawing holds, in its own unit.
    ///
    /// Used when a file states no extents, and for a page that has to fit the
    /// drawing. It walks block definitions as definitions, not as placements, so a
    /// block that is never inserted still widens the bound; a renderer that wants
    /// the visible bound should use [`Drawing::drawn_entities`].
    pub fn computed_extents(&self) -> Option<(Point2, Point2)> {
        let mut min = [f64::INFINITY, f64::INFINITY];
        let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut any = false;
        let mut take = |p: Point2| {
            if p[0].is_finite() && p[1].is_finite() {
                min = [min[0].min(p[0]), min[1].min(p[1])];
                max = [max[0].max(p[0]), max[1].max(p[1])];
            }
        };
        for e in &self.entities {
            for p in e.kind.points() {
                take(p);
                any = true;
            }
        }
        for b in &self.blocks {
            for e in &b.entities {
                for p in e.kind.points() {
                    take(p);
                    any = true;
                }
            }
        }
        if any && min[0] <= max[0] {
            Some((min, max))
        } else {
            None
        }
    }

    /// What the reader found, as counts a loss table can be written from.
    pub fn census(&self) -> Census {
        let mut by_kind: Vec<(&'static str, usize)> = Vec::new();
        let mut bump = |k: &'static str| match by_kind.iter_mut().find(|(n, _)| *n == k) {
            Some((_, c)) => *c += 1,
            None => by_kind.push((k, 1)),
        };
        for e in &self.entities {
            bump(e.kind.kind());
        }
        for b in &self.blocks {
            for e in &b.entities {
                bump(e.kind.kind());
            }
        }
        let mut flattened = 0;
        for e in self.entities.iter().chain(self.blocks.iter().flat_map(|b| b.entities.iter())) {
            if matches!(e.kind, Geometry::Spline { .. }) {
                flattened += 1;
            }
        }
        Census { by_kind, blocks: self.blocks.len(), layers: self.layers.len(), flattened_splines: flattened, unsupported: vec![], ignored_sections: vec![] }
    }

    /// What a view that draws lines can and cannot carry, counted from the geometry
    /// it would actually draw rather than from the file's records.
    ///
    /// The reader's [`Report::loss_table`] counts what the file holds; this counts
    /// what a window shows, and the two are different numbers for the same drawing.
    /// A block defined and never placed is in the first and not the second, an
    /// insert is one record in the first and every entity of its definition in the
    /// second. A view that reported one total would let a drawing of a thousand
    /// hatches read as a drawing of a thousand things drawn.
    pub fn stroke_census(&self) -> StrokeCensus {
        let mut c = StrokeCensus::default();
        for (_, _, g) in self.drawn_entities() {
            match g {
                Geometry::Line { .. }
                | Geometry::Polyline { .. }
                | Geometry::Circle { .. }
                | Geometry::Arc { .. }
                | Geometry::Ellipse { .. } => c.strokeable += 1,
                Geometry::Spline { .. } => {
                    c.strokeable += 1;
                    c.approximated += 1;
                }
                Geometry::Solid { .. } => c.fills += 1,
                Geometry::Text { .. } | Geometry::MText { .. } => c.text += 1,
                Geometry::Point { .. } => c.points += 1,
                // A placement and a dimension are not drawn as themselves: they are
                // expanded into their block, whose entities were counted above.
                Geometry::Insert { .. } | Geometry::Dimension { .. } => {}
            }
        }
        for e in self.entities.iter().chain(self.blocks.iter().flat_map(|b| b.entities.iter())) {
            if matches!(e.kind, Geometry::Dimension { .. }) {
                c.dimensions += 1;
            }
        }
        c
    }

}

/// What a stroke-only view can carry, counted from the geometry it would draw.
///
/// Every field but `dimensions` counts entities in the drawn set, so inserts are
/// expanded and a block placed three times contributes three times. `dimensions`
/// counts records, because a dimension is expanded into its block before it is
/// drawn and there is nothing left in the drawn set to recognise it by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StrokeCensus {
    /// Geometry a stroked line can draw.
    pub strokeable: usize,
    /// How many of `strokeable` are flattened splines rather than exact curves.
    pub approximated: usize,
    /// Filled areas, which a line cannot draw.
    pub fills: usize,
    /// Text, which needs a font the drawing does not carry.
    pub text: usize,
    /// Point markers.
    pub points: usize,
    /// Dimension records whose measurement is not evaluated.
    pub dimensions: usize,
}

/// The counts a report is written from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// Entities by geometry kind, in the order they were first seen.
    pub by_kind: Vec<(&'static str, usize)>,
    pub blocks: usize,
    pub layers: usize,
    /// Splines the reader approximated as polylines.
    pub flattened_splines: usize,
    /// Entity types the reader did not draw, with how many of each.
    pub unsupported: Vec<(String, usize)>,
    /// File sections the reader did not read, with how many group pairs each held.
    pub ignored_sections: Vec<(&'static str, usize)>,
}

/// One thing a reader wants the person to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub code: &'static str,
    pub level: Level,
    pub text: String,
}

/// How serious a note is. The mesh report's severity, reused: what a warning means
/// is the same in every reader, and only the codes differ.
pub use crate::mesh::Level;

/// Note codes that are warnings: something was left out or approximated.
pub const WARNING_CODES: &[&str] = &[
    "dxf.unit_outside_shared_six",
    "dxf.unit_missing",
    "dxf.spline_flattened",
    "dxf.hatch_boundary_not_drawn",
    "dxf.layer_undeclared",
    "dxf.block_missing",
    "dxf.block_not_placed",
    "dxf.entity_not_drawn",
    "dxf.insert_attributes_not_drawn",
    "dxf.text_style_not_carried",
    "dxf.name_not_utf8",
    "dxf.no_entities",
    "dxf.nothing_to_draw",
];

/// What a reader found and what it could not carry.
#[derive(Clone, Debug)]
pub struct Report {
    pub notes: Vec<Note>,
    pub convention: Convention,
    pub census: Census,
}

impl Report {
    pub fn new(convention: Convention) -> Report {
        Report { notes: vec![], convention, census: Census::default() }
    }

    pub fn note(&mut self, code: &'static str, text: String) {
        let level = if WARNING_CODES.contains(&code) { Level::Warning } else { Level::Info };
        let n = Note { code, level, text };
        if !self.notes.contains(&n) {
            self.notes.push(n);
        }
    }

    pub fn warnings(&self) -> Vec<&Note> {
        self.notes.iter().filter(|n| n.level == Level::Warning).collect()
    }

    pub fn has(&self, code: &str) -> bool {
        self.notes.iter().any(|n| n.code == code)
    }

    /// The loss table, as text: one line per thing this reader could not carry,
    /// and one line saying what it did carry.
    ///
    /// Written from the counts rather than from prose, so it cannot disagree with
    /// what the reader actually did. A reader that lost nothing prints the carried
    /// line and nothing else.
    pub fn loss_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("units: {}\n", self.convention.unit));
        let carried: Vec<String> = self
            .census
            .by_kind
            .iter()
            .map(|(k, c)| format!("{c} {k}"))
            .collect();
        out.push_str(&format!(
            "carried: {} entities on {} layers in {} blocks\n",
            carried.join(", "),
            self.census.layers,
            self.census.blocks
        ));
        if self.census.flattened_splines > 0 {
            out.push_str(&format!(
                "approximated: {} spline(s) drawn as polylines, not as exact curves\n",
                self.census.flattened_splines
            ));
        }
        for (name, count) in &self.census.unsupported {
            out.push_str(&format!("not drawn: {count} {name}\n"));
        }
        for (name, pairs) in &self.census.ignored_sections {
            out.push_str(&format!("not read: the {name} section ({pairs} group pairs)\n"));
        }
        for n in self.warnings() {
            out.push_str(&format!("warning [{}]: {}\n", n.code, n.text));
        }
        out
    }

    /// The view's loss table: what a window that draws lines can carry, and what it
    /// cannot, from the drawing's own counts plus everything the reader did not read.
    ///
    /// Two tables, two readers: [`Report::loss_table`] is for someone asking what the
    /// file held, this one is for someone looking at the window. A hatch appears here
    /// and not in the stroke census because it never becomes geometry at all.
    pub fn view_loss_table(&self, drawing: &Drawing) -> String {
        let c = drawing.stroke_census();
        let mut out = String::new();
        out.push_str(&format!("drawn as strokes: {} entities\n", c.strokeable));
        if c.approximated > 0 {
            out.push_str(&format!(
                "approximated: {} of them are flattened splines, not exact curves\n",
                c.approximated
            ));
        }
        if c.fills > 0 {
            out.push_str(&format!(
                "not stroked: {} filled area(s), which a line cannot draw\n",
                c.fills
            ));
        }
        for (name, count) in &self.census.unsupported {
            out.push_str(&format!("not drawn at all: {count} {name}\n"));
        }
        if c.text > 0 {
            out.push_str(&format!(
                "not stroked: {} text item(s), which need a font the drawing does not carry\n",
                c.text
            ));
        }
        if c.points > 0 {
            out.push_str(&format!("not stroked: {} point(s), which are markers\n", c.points));
        }
        if c.dimensions > 0 {
            out.push_str(&format!(
                "not evaluated: {} dimension record(s); the lines and text drawn for them are counted above, the measurement is not read\n",
                c.dimensions
            ));
        }
        out
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.loss_table())
    }
}

/// The convention a drawing states when it states none: its plane is XY and the
/// third axis comes out of the page.
pub fn drawing_convention(unit: Unit) -> Convention {
    Convention::new(unit, UpAxis::PlusZ)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(kind: Geometry) -> Entity {
        Entity { layer: 0, color: Color::ByLayer, kind, handle: None, owner: None }
    }

    fn seg(a: Point2, b: Point2) -> Geometry {
        Geometry::Line { a, b }
    }

    fn drawing() -> Drawing {
        Drawing::new(drawing_convention(Unit::Millimetre))
    }

    fn door() -> Block {
        Block {
            name: "door".into(),
            base: [0.0, 0.0],
            entities: vec![ent(seg([0.0, 0.0], [1.0, 0.0])), ent(seg([0.0, 0.0], [0.0, 1.0]))],
        }
    }

    fn insert(block: u16, at: Point2) -> Geometry {
        Geometry::Insert { block, at, scale: [1.0, 1.0], rotation_deg: 0.0 }
    }

    fn view_table(d: &Drawing) -> String {
        Report::new(drawing_convention(Unit::Millimetre)).view_loss_table(d)
    }

    #[test]
    fn a_stroke_census_counts_what_is_drawn_not_what_the_file_holds() {
        let mut d = drawing();
        d.blocks.push(door());
        d.entities.push(ent(seg([0.0, 0.0], [5.0, 5.0])));
        d.entities.push(ent(insert(0, [0.0, 0.0])));
        d.entities.push(ent(insert(0, [9.0, 0.0])));
        let c = d.stroke_census();
        // Six records, five drawn: the one line, plus the block's two lines twice.
        assert_eq!(d.entities.len(), 3);
        assert_eq!(c.strokeable, 5);
    }

    #[test]
    fn a_block_defined_and_never_placed_is_not_in_the_view_census() {
        let mut d = drawing();
        d.blocks.push(door());
        d.entities.push(ent(seg([0.0, 0.0], [1.0, 1.0])));
        // The reader's census counts the definition; a window never shows it.
        assert_eq!(d.census().by_kind.iter().map(|(_, c)| c).sum::<usize>(), 3);
        assert_eq!(d.stroke_census().strokeable, 1);
    }

    #[test]
    fn a_spline_is_stroked_and_says_it_is_approximated() {
        let mut d = drawing();
        d.entities.push(ent(Geometry::Spline { points: vec![[0.0, 0.0], [1.0, 2.0]], control_points: 4 }));
        let c = d.stroke_census();
        assert_eq!(c.strokeable, 1);
        assert_eq!(c.approximated, 1);
        assert!(view_table(&d).contains("1 of them are flattened splines"));
    }

    #[test]
    fn a_dimension_is_one_record_and_its_block_is_what_gets_drawn() {
        let mut d = drawing();
        d.blocks.push(Block {
            name: "*D1".into(),
            base: [0.0, 0.0],
            entities: vec![
                ent(seg([0.0, 0.0], [10.0, 0.0])),
                ent(Geometry::Text { at: [5.0, 0.0], height: 2.5, rotation_deg: 0.0, text: "10".into() }),
            ],
        });
        d.entities.push(ent(Geometry::Dimension { block: Some(0), at: [0.0, 0.0] }));
        let c = d.stroke_census();
        assert_eq!(c.dimensions, 1);
        assert_eq!(c.strokeable, 1);
        assert_eq!(c.text, 1);
    }

    #[test]
    fn a_dimension_pointing_at_no_block_draws_nothing_and_still_counts() {
        let mut d = drawing();
        d.entities.push(ent(Geometry::Dimension { block: None, at: [0.0, 0.0] }));
        let c = d.stroke_census();
        assert_eq!(c.dimensions, 1);
        assert_eq!(c.strokeable, 0);
    }

    #[test]
    fn the_view_loss_table_names_each_thing_it_cannot_carry() {
        let mut d = drawing();
        d.entities.push(ent(seg([0.0, 0.0], [1.0, 0.0])));
        d.entities.push(ent(Geometry::Text { at: [0.0, 0.0], height: 1.0, rotation_deg: 0.0, text: "x".into() }));
        d.entities.push(ent(Geometry::Point { at: [0.0, 0.0] }));
        d.entities.push(ent(Geometry::Solid { points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] }));
        let t = view_table(&d);
        assert!(t.contains("drawn as strokes: 1 entities"), "{t}");
        assert!(t.contains("not stroked: 1 filled area(s)"), "{t}");
        assert!(t.contains("not stroked: 1 text item(s)"), "{t}");
        assert!(t.contains("not stroked: 1 point(s)"), "{t}");
    }
}
