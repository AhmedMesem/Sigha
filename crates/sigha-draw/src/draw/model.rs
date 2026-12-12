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
//! data. Units are the shared [`sigha_base::unit::Unit`], recorded and never applied.
//!
//! Every reader in this module returns the document plus a [`Report`] naming what
//! it ignored, flattened or assumed, and anything it cannot express is refused by
//! name through [`Error`], which is the mesh readers' error type reused rather
//! than copied: a reader's failures are the same four things in every format.

use sigha_base::GlyphOutlines;

use crate::draw::text::text_box;
use sigha_base::unit::{Convention, Unit, UpAxis};
use std::fmt;

/// A point in the drawing's own plane, in the drawing's own unit.
pub type Point2 = [f64; 2];

/// A placement in the plane: scale, rotate, translate, in that order.
///
/// A block is defined once and placed many times, so the placement is the thing
/// that has to travel with the definition's geometry. Nested placement composes,
/// which is why this is a matrix and not three fields: a block inside a block
/// needs the inner placement applied first and the outer one second, and getting
/// that order wrong is a drawing that looks right until somebody nests one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Place {
    pub const IDENTITY: Place = Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    /// The placement an insert states: the block's base point lands on `at`.
    pub fn insert(at: Point2, base: Point2, scale: Point2, rotation_deg: f64) -> Place {
        let (sin, cos) = rotation_deg.to_radians().sin_cos();
        let (sx, sy) = (scale[0], scale[1]);
        let a = cos * sx;
        let b = sin * sx;
        let c = -sin * sy;
        let d = cos * sy;
        Place {
            a,
            b,
            c,
            d,
            e: at[0] - (a * base[0] + c * base[1]),
            f: at[1] - (b * base[0] + d * base[1]),
        }
    }

    pub fn apply(&self, p: Point2) -> Point2 {
        [self.a * p[0] + self.c * p[1] + self.e, self.b * p[0] + self.d * p[1] + self.f]
    }

    /// This placement, then `outer`.
    pub fn then(&self, outer: &Place) -> Place {
        Place {
            a: outer.a * self.a + outer.c * self.b,
            b: outer.b * self.a + outer.d * self.b,
            c: outer.a * self.c + outer.c * self.d,
            d: outer.b * self.c + outer.d * self.d,
            e: outer.a * self.e + outer.c * self.f + outer.e,
            f: outer.b * self.e + outer.d * self.f + outer.f,
        }
    }

    pub fn is_identity(&self) -> bool {
        *self == Place::IDENTITY
    }

    /// Whether this placement keeps a circle a circle: a uniform scale and a
    /// rotation. A block scaled differently on each axis turns circles into
    /// ellipses, and those are tessellated rather than drawn as circles that lie.
    pub fn is_similarity(&self) -> bool {
        let sx = (self.a * self.a + self.b * self.b).sqrt();
        let sy = (self.c * self.c + self.d * self.d).sqrt();
        let dot = self.a * self.c + self.b * self.d;
        (sx - sy).abs() <= 1e-9 * sx.max(sy).max(1.0) && dot.abs() <= 1e-9 * sx.max(sy).max(1.0)
    }

    /// The rotation this placement adds, in degrees, and its scale on the x axis.
    pub fn rotation_deg(&self) -> f64 {
        self.b.atan2(self.a).to_degrees()
    }

    pub fn scale_x(&self) -> f64 {
        (self.a * self.a + self.b * self.b).sqrt()
    }
}

pub use sigha_base::refusal::Error;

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
            _ => { sigha_base::law!(catchall); None },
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
    Text { at: Point2, height: f64, rotation_deg: f64, text: String, style: Option<u16> },
    MText { at: Point2, height: f64, rotation_deg: f64, text: String, style: Option<u16> },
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
    /// This geometry after a placement.
    ///
    /// A circle, an arc and an ellipse survive a uniform scale and a rotation
    /// exactly; under a scale that differs on each axis they stop being circles,
    /// so they are tessellated into a polyline rather than drawn as a circle that
    /// is not the one the file holds.
    pub fn placed(&self, m: &Place) -> Geometry {
        if m.is_identity() {
            return self.clone();
        }
        let similar = m.is_similarity();
        let k = m.scale_x();
        let turn = m.rotation_deg();
        match self {
            Geometry::Line { a, b } => Geometry::Line { a: m.apply(*a), b: m.apply(*b) },
            Geometry::Polyline { points, bulges, closed } => Geometry::Polyline {
                points: points.iter().map(|p| m.apply(*p)).collect(),
                bulges: bulges.clone(),
                closed: *closed,
            },
            Geometry::Circle { center, radius } => {
                if similar {
                    Geometry::Circle { center: m.apply(*center), radius: radius * k }
                } else {
                    let pts = model_arc_points(*center, [*radius, 0.0], 1.0, 0.0, std::f64::consts::TAU, 96);
                    Geometry::Polyline { points: pts.iter().map(|p| m.apply(*p)).collect(), bulges: vec![], closed: true }
                }
            }
            Geometry::Arc { center, radius, start_deg, end_deg } => {
                if similar {
                    Geometry::Arc {
                        center: m.apply(*center),
                        radius: radius * k,
                        start_deg: start_deg + turn,
                        end_deg: end_deg + turn,
                    }
                } else {
                    let a = start_deg.to_radians();
                    let mut sweep = (end_deg - start_deg).to_radians();
                    if sweep <= 0.0 {
                        sweep += std::f64::consts::TAU;
                    }
                    let pts = model_arc_points(*center, [*radius, 0.0], 1.0, a, sweep, 64);
                    Geometry::Polyline { points: pts.iter().map(|p| m.apply(*p)).collect(), bulges: vec![], closed: false }
                }
            }
            Geometry::Ellipse { center, major_axis, ratio, start_rad, end_rad } => {
                if similar {
                    let axis = m.apply(*major_axis);
                    let moved = m.apply(*center);
                    let axis = [axis[0] - moved[0], axis[1] - moved[1]];
                    Geometry::Ellipse {
                        center: moved,
                        major_axis: axis,
                        ratio: *ratio,
                        start_rad: start_rad + turn.to_radians(),
                        end_rad: end_rad + turn.to_radians(),
                    }
                } else {
                    let mut sweep = end_rad - start_rad;
                    if sweep <= 0.0 {
                        sweep += std::f64::consts::TAU;
                    }
                    let pts = model_arc_points(*center, *major_axis, *ratio, *start_rad, sweep, 64);
                    Geometry::Polyline { points: pts.iter().map(|p| m.apply(*p)).collect(), bulges: vec![], closed: false }
                }
            }
            Geometry::Point { at } => Geometry::Point { at: m.apply(*at) },
            Geometry::Solid { points } => Geometry::Solid { points: points.iter().map(|p| m.apply(*p)).collect() },
            Geometry::Text { at, height, rotation_deg, text, style } => Geometry::Text {
                at: m.apply(*at),
                height: height * k,
                rotation_deg: rotation_deg + turn,
                text: text.clone(),
                style: *style,
            },
            Geometry::MText { at, height, rotation_deg, text, style } => Geometry::MText {
                at: m.apply(*at),
                height: height * k,
                rotation_deg: rotation_deg + turn,
                text: text.clone(),
                style: *style,
            },
            // A placement is expanded before it reaches here; one that does is
            // carried as it stands rather than moved twice.
            Geometry::Insert { .. } => self.clone(),
            Geometry::Dimension { block, at } => Geometry::Dimension { block: *block, at: m.apply(*at) },
            Geometry::Spline { points, control_points } => Geometry::Spline {
                points: points.iter().map(|p| m.apply(*p)).collect(),
                control_points: *control_points,
            },
        }
    }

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
    /// The points a bounding box needs, which is not always the point list.
    ///
    /// A polyline's bulge is an arc that leaves the straight line between two
    /// vertices, so a box drawn round the vertices alone can miss the arc by half
    /// a chord; a page fitted to that box cuts the arc off.
    pub fn bound_points(&self) -> Vec<Point2> {
        match self {
            Geometry::Polyline { points, bulges, .. } if bulges.iter().any(|b| *b != 0.0) => {
                let mut out = points.clone();
                for (i, b) in bulges.iter().enumerate() {
                    if *b == 0.0 {
                        continue;
                    }
                    let Some(a) = points.get(i) else { continue };
                    let Some(c) = points.get((i + 1) % points.len()) else { continue };
                    let chord = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt();
                    let mid = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0];
                    // A sagitta is at most half the chord, so a box this wide
                    // holds the whole arc whichever way it bulges.
                    out.push([mid[0] - chord / 2.0, mid[1] - chord / 2.0]);
                    out.push([mid[0] + chord / 2.0, mid[1] + chord / 2.0]);
                }
                out
            }
            other => other.points(),
        }
    }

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
/// What a file said about one entity's line weight.
///
/// The four states are kept apart because they resolve differently: `Stated` is a
/// width, `ByLayer` is the layer's width, `ByBlock` is the width of the insert
/// that placed this entity and therefore depends on which placement you are
/// drawing, and `Default` is the file declining to say. A renderer that flattened
/// `ByBlock` and `Default` together would draw every door and window in every
/// block at the same floor and no table could say why.
#[derive(Clone, Copy, Debug, PartialEq)]
#[derive(Default)]
pub enum LineWeight {
    /// The file stated this width, in millimetres.
    Stated(f32),
    /// 370 = -1: take the layer's weight.
    ByLayer,
    /// 370 = -2: take the weight of the block that placed this entity.
    ByBlock,
    /// 370 = -3, or no 370 at all: the file stated no weight.
    #[default]
    Default,
}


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
    /// The linetype the entity names, when it names one. `None` means it takes the
    /// layer's, which is what DXF's ByLayer means and what most entities do.
    pub linetype: Option<String>,
    /// The entity's own linetype scale: code 48, which multiplies the dash lengths
    /// this entity draws with and no other's. `$LTSCALE` multiplies every entity's;
    /// a file that states neither draws at 1.0.
    pub linetype_scale: f64,
    /// The entity's own line weight, as the file stated it.
    ///
    /// DXF writes 370 as hundredths of a millimetre, and uses its negative values
    /// for inheritance states rather than for widths: -1 is BYLAYER, -2 is
    /// BYBLOCK, -3 is the application default. Those are four different things and
    /// collapsing them into "no weight" loses the one the page needs, because
    /// BYBLOCK means "the weight of the block that placed me" and that can only be
    /// resolved per placement. Zero is a stated weight and stays `Stated(0.0)`: a
    /// file that asks for a hairline has asked for something.
    pub lineweight: LineWeight,
}

/// A block definition: geometry with a name and a base point, placed by inserts.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// The point of the block that lands on an insert's insertion point.
    pub base: Point2,
    pub entities: Vec<Entity>,
}

/// A text style as the file states it: a name, the font file it asks for, and the
/// width factor and slant it applies.
///
/// The file names a font by file name (`arial.ttf`), not by a face this program
/// can load, so the name is carried and a face is substituted for it where the
/// text is placed. Carrying the name is what lets the substitution be reported
/// rather than silently made.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub name: String,
    /// The font file the style names, as the file writes it.
    pub font: String,
    /// A bigfont for double-byte text, when the style names one.
    pub bigfont: Option<String>,
    /// The style's width factor: text is drawn this many times wider than the face.
    pub width: f64,
    /// The style's slant, in degrees.
    pub oblique_deg: f64,
}

/// A linetype the file defines: its name and its dash pattern.
///
/// The elements are in drawing units, as the file writes them: a positive number
/// is a dash, a negative one a gap, and zero a dot. A reader that kept only the
/// name could say what a layer asked for and not what it looks like, which is the
/// difference between recording a linetype and drawing one.
#[derive(Debug, Clone, PartialEq)]
pub struct LineType {
    pub name: String,
    pub pattern: Vec<f64>,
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
    /// The text styles the file defines, in the order it defines them.
    pub styles: Vec<TextStyle>,
    pub blocks: Vec<Block>,
    /// The entities of the drawing's model space.
    pub entities: Vec<Entity>,
    /// The linetypes the file defines, with their dash patterns.
    pub linetypes: Vec<LineType>,
    /// `$LTSCALE`: the factor the file's dash patterns are scaled by. A file that
    /// does not state one is 1.0, which is what a reader assumes rather than
    /// inventing a scale.
    pub linetype_scale: f64,
}

impl Drawing {
    pub fn new(convention: Convention) -> Drawing {
        Drawing {
            convention,
            extents: None,
            layers: vec![],
            styles: vec![],
            blocks: vec![],
            entities: vec![],
            linetypes: vec![],
            linetype_scale: 1.0,
        }
    }

    /// The dash pattern an entity draws with, in drawing units, when it has one.
    ///
    /// The entity's own name wins over its layer's, which is DXF's rule. ByBlock
    /// resolves to `inherited`, the linetype of the placement the entity is drawn
    /// through: a block's ByBlock entity draws with the linetype of the insert
    /// that placed it, and an insert with no linetype of its own hands down its
    /// layer's. Outside a block there is nothing to inherit, so ByBlock draws
    /// solid. Continuous, ByLayer with no layer linetype, and a name the file never
    /// defined all draw solid too: a name that resolves to nothing is not a
    /// pattern, and inventing one would be the same mistake as inventing a weight.
    pub fn dash_pattern(&self, entity: &Entity, inherited: Option<&str>) -> Option<&[f64]> {
        let name = self.linetype_name(entity, inherited)?;
        self.pattern_named(name)
    }

    /// The linetype an entity draws with, by name, resolved through ByBlock and
    /// then through its layer.
    ///
    /// This is what a placement hands down to what it places, which is why it
    /// returns a name and not a pattern: the block's entities are resolved one at
    /// a time, and each may say ByLayer or a name of its own.
    pub fn linetype_name<'a>(&'a self, entity: &'a Entity, inherited: Option<&'a str>) -> Option<&'a str> {
        match entity.linetype.as_deref() {
            Some(n) if n.eq_ignore_ascii_case("ByBlock") => inherited,
            Some(n) if !n.eq_ignore_ascii_case("ByLayer") => Some(n),
            _ => self.linetype_of_layer(entity.layer),
        }
    }

    fn linetype_of_layer(&self, layer: u16) -> Option<&str> {
        self.layers.get(layer as usize).and_then(|l| l.linetype.as_deref())
    }

    fn pattern_named(&self, name: &str) -> Option<&[f64]> {
        if name.eq_ignore_ascii_case("Continuous") || name.eq_ignore_ascii_case("ByBlock") || name.eq_ignore_ascii_case("ByLayer") {
            return None;
        }
        let lt = self.linetypes.iter().find(|l| l.name.eq_ignore_ascii_case(name))?;
        if lt.pattern.iter().all(|e| *e == 0.0) || lt.pattern.is_empty() {
            return None;
        }
        Some(&lt.pattern)
    }

    /// The RGB an entity draws in, resolved through the layer it sits on.
    ///
    /// An entity that takes its colour from its layer resolves to the layer's
    /// colour, and a layer that itself says ByLayer resolves to the index 7 ink,
    /// which is what a file means by "the drawing's default colour". Index 0 is
    /// ByBlock and carries no colour of its own, so it falls to the same place
    /// rather than to black.
    pub fn ink(&self, layer_index: u16, color: Color, background: super::aci::Background) -> [u8; 3] {
        let own = match color {
            Color::ByLayer => self.layer(layer_index).map(|l| l.color).unwrap_or(Color::ByLayer),
            other => other,
        };
        let own = match own {
            Color::ByLayer | Color::ByBlock => Color::Index(7),
            other => other,
        };
        let rgb = match own {
            Color::Index(i) => super::aci::rgb(i, background),
            other => other.own_rgb(),
        };
        rgb.or_else(|| super::aci::rgb(7, background)).unwrap_or([0, 0, 0])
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
    pub fn drawn_entities(&self) -> Vec<(u16, Color, Geometry)> {
        let mut out = Vec::new();
        for e in &self.entities {
            self.collect(e, 0, Place::IDENTITY, &mut out);
        }
        out
    }

    /// The same records, each with the line weight the file gives it in mm.
    ///
    /// `None` means the file stated no weight that resolves here: the page draws
    /// it at the one-device-pixel floor and the table says so.
    ///
    /// BYBLOCK is resolved against the insert that placed the entity, so one block
    /// placed twice by two inserts of different weights is two different widths.
    /// That is the only way a door defined once and used fifty times can be drawn
    /// at the weight each placement asks for. A block's entity on layer 0 with no
    /// weight of its own takes the same inherited weight: layer 0 inside a block
    /// means "as the insert", which is the convention the file already uses for
    /// colour.
    /// Every record the drawing draws, with the width it draws at and the dash
    /// pattern it draws with.
    ///
    /// The pattern is resolved while the entity is still in hand, because a
    /// flattened record no longer knows which layer it came from. `None` means the
    /// stroke is solid: either nothing names a linetype, or the one named is
    /// Continuous, or the file does not define it.
    pub fn drawn_entities_weighted(&self) -> Vec<(u16, Color, Geometry, Option<f32>, Option<Vec<f64>>)> {
        let mut out = Vec::new();
        for e in &self.entities {
            self.collect_weighted(e, 0, Place::IDENTITY, None, None, &mut out);
        }
        out
    }

    fn collect_weighted<'a>(
        &'a self,
        e: &'a Entity,
        depth: u16,
        m: Place,
        inherited: Option<f32>,
        inherited_lt: Option<&'a str>,
        out: &mut Vec<(u16, Color, Geometry, Option<f32>, Option<Vec<f64>>)>,
    ) {
        const MAX_DEPTH: u16 = 32;
        sigha_base::law!(limits, unclassified);
        if depth > MAX_DEPTH {
            return;
        }
        let (placed, at, scale, rotation_deg) = match &e.kind {
            Geometry::Insert { block, at, scale, rotation_deg } => (Some(*block), *at, *scale, *rotation_deg),
            Geometry::Dimension { block: Some(b), at } => (Some(*b), *at, [1.0, 1.0], 0.0),
            _ => (None, [0.0, 0.0], [1.0, 1.0], 0.0),
        };
        match placed {
            Some(i) => {
                if let Some(b) = self.block(i) {
                    let here = Place::insert(at, b.base, scale, rotation_deg).then(&m);
                    // What this placement hands down to what it places: its own
                    // weight, and the linetype a ByBlock inside it draws with.
                    let inner = self.lineweight_mm(e);
                    let inner_lt = self.linetype_name(e, inherited_lt);
                    for inner_e in &b.entities {
                        self.collect_weighted(inner_e, depth + 1, here, inner, inner_lt, out);
                    }
                }
            }
            None => {
                let w = self.weight_of(e, depth, inherited);
                let dash = self.dash_pattern(e, inherited_lt).map(|p| {
                    // Code 48 scales this entity's dashes and nothing else's, so it
                    // is applied here, where the entity is still in hand, and the
                    // shared pattern in the table is left as the file wrote it.
                    p.iter().map(|v| v * e.linetype_scale).collect::<Vec<f64>>()
                });
                out.push((e.layer, e.color, e.kind.placed(&m), w, dash));
            }
        }
    }

    fn weight_of(&self, e: &Entity, depth: u16, inherited: Option<f32>) -> Option<f32> {
        match e.lineweight {
            LineWeight::Stated(mm) => Some(mm),
            LineWeight::ByBlock => inherited,
            LineWeight::ByLayer | LineWeight::Default => {
                if depth > 0 && e.layer == 0 {
                    inherited.or_else(|| self.lineweight_mm(e))
                } else {
                    self.lineweight_mm(e)
                }
            }
        }
    }

    fn collect(&self, e: &Entity, depth: u16, m: Place, out: &mut Vec<(u16, Color, Geometry)>) {
        const MAX_DEPTH: u16 = 32;
        if depth > MAX_DEPTH {
            return;
        }
        // A placement is not something to draw: it is the instruction to draw the
        // definition's entities here, which means applying its scale, rotation and
        // insertion point to every one of them. Counting the insert as well would
        // count the block once more than it is drawn, and drawing the definition
        // where it was defined puts every door in the building at the origin.
        let (placed, at, scale, rotation_deg) = match &e.kind {
            Geometry::Insert { block, at, scale, rotation_deg } => (Some(*block), *at, *scale, *rotation_deg),
            Geometry::Dimension { block: Some(b), at } => (Some(*b), *at, [1.0, 1.0], 0.0),
            _ => (None, [0.0, 0.0], [1.0, 1.0], 0.0),
        };
        match placed {
            Some(i) => {
                if let Some(b) = self.block(i) {
                    let here = Place::insert(at, b.base, scale, rotation_deg).then(&m);
                    for inner in &b.entities {
                        self.collect(inner, depth + 1, here, out);
                    }
                }
            }
            None => out.push((e.layer, e.color, e.kind.placed(&m))),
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

    /// The bound of what actually reaches the screen, placements included.
    ///
    /// [`Drawing::computed_extents`] walks block definitions where they were
    /// defined, so it is the wrong bound for fitting a page: a block placed far
    /// from its definition would be fitted to a rectangle it does not occupy.
    pub fn drawn_extents(&self) -> Option<(Point2, Point2)> {
        let mut min = [f64::INFINITY, f64::INFINITY];
        let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut any = false;
        for (_, _, g) in self.drawn_entities() {
            for p in g.bound_points() {
                if p[0].is_finite() && p[1].is_finite() {
                    min = [min[0].min(p[0]), min[1].min(p[1])];
                    max = [max[0].max(p[0]), max[1].max(p[1])];
                    any = true;
                }
            }
        }
        if any && min[0] <= max[0] { Some((min, max)) } else { None }
    }

    /// The same bound, with text measured instead of counted as a point.
    ///
    /// `bound_points` gives a text record its insertion point, so a bound built
    /// from it is short by the width of every label that runs past the last
    /// stroke - and a title block is exactly that. With a face the glyph box is
    /// known, so the bound is what the page will ink. Without one it falls back
    /// to the points, which is the same bound as `drawn_extents`.
    pub fn drawn_extents_with_face<F: GlyphOutlines + ?Sized>(
        &self,
        face: Option<&F>,
    ) -> Option<(Point2, Point2)> {
        let Some(face) = face else { return self.drawn_extents() };
        let mut min = [f64::INFINITY, f64::INFINITY];
        let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut any = false;
        let put = |p: Point2, min: &mut [f64; 2], max: &mut [f64; 2], any: &mut bool| {
            if p[0].is_finite() && p[1].is_finite() {
                min[0] = min[0].min(p[0]);
                min[1] = min[1].min(p[1]);
                max[0] = max[0].max(p[0]);
                max[1] = max[1].max(p[1]);
                *any = true;
            }
        };
        for (_, _, g) in self.drawn_entities() {
            let text = matches!(g, Geometry::Text { .. } | Geometry::MText { .. });
            if text
                && let Some((lo, hi)) = text_box(face, self, &g) {
                    put(lo, &mut min, &mut max, &mut any);
                    put(hi, &mut min, &mut max, &mut any);
                    continue;
                }
            for p in g.bound_points() {
                put(p, &mut min, &mut max, &mut any);
            }
        }
        if any && min[0] <= max[0] { Some((min, max)) } else { None }
    }

    /// The width the file states for one entity, in millimetres, outside any
    /// block placement.
    ///
    /// The chain is the entity's own weight, then its layer's, then nothing: a
    /// file that states no weight has no width, and a reader that invents one -
    /// 0.25 mm, or a heavier line for whichever layer sounds structural - is
    /// guessing at a value the file did not give. `None` means the page draws it
    /// at the one-device-pixel floor and says so.
    ///
    /// `ByBlock` resolves to `None` here and not to the layer's weight: at this
    /// level there is no placing insert to ask, so the honest answer is that the
    /// width is not yet known. `by_block` is what a walker that knows the
    /// placement resolves against the insert's own weight.
    pub fn lineweight_mm(&self, e: &Entity) -> Option<f32> {
        match e.lineweight {
            LineWeight::Stated(mm) => Some(mm),
            LineWeight::ByLayer | LineWeight::Default => {
                self.layers.get(e.layer as usize).and_then(|l| l.lineweight_mm)
            }
            LineWeight::ByBlock => None,
        }
    }

    /// Whether this entity's weight comes from the block that placed it.
    pub fn lineweight_is_by_block(e: &Entity) -> bool {
        matches!(e.lineweight, LineWeight::ByBlock)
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
pub use sigha_base::refusal::Level;

/// Note codes that are warnings: something was left out or approximated.
pub const WARNING_CODES: &[&str] = &[
    "dxf.unit_outside_shared_six",
    "dxf.unit_missing",
    "dxf.spline_flattened",
    "dxf.hatch_boundary_not_drawn",
    "dxf.layer_undeclared",
    "dxf.block_missing",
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

/// A parametric arc sampled into points.
///
/// Used only where a placement turned a circle into something a circle can no
/// longer describe: a block scaled differently on each axis. The step count is
/// fixed and generous rather than tied to a zoom, because this is model geometry
/// and the view tessellates again at the resolution the screen has.
fn model_arc_points(center: Point2, major: Point2, ratio: f64, start: f64, sweep: f64, steps: usize) -> Vec<Point2> {
    let n = steps.max(8);
    (0..=n)
        .map(|i| {
            let t = start + sweep * (i as f64 / n as f64);
            let (s, c) = t.sin_cos();
            [
                center[0] + major[0] * c - major[1] * s * ratio,
                center[1] + major[1] * c + major[0] * s * ratio,
            ]
        })
        .collect()
}

pub fn drawing_convention(unit: Unit) -> Convention {
    Convention::new(unit, UpAxis::PlusZ)
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    fn ent(kind: Geometry) -> Entity {
        Entity { layer: 0, color: Color::ByLayer, linetype: None, kind, handle: None, owner: None, linetype_scale: 1.0, lineweight: LineWeight::Default }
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
                ent(Geometry::Text { at: [5.0, 0.0], height: 2.5, rotation_deg: 0.0, text: "10".into(), style: None }),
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
        d.entities.push(ent(Geometry::Text { at: [0.0, 0.0], height: 1.0, rotation_deg: 0.0, text: "x".into(), style: None }));
        d.entities.push(ent(Geometry::Point { at: [0.0, 0.0] }));
        d.entities.push(ent(Geometry::Solid { points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] }));
        let t = view_table(&d);
        assert!(t.contains("drawn as strokes: 1 entities"), "{t}");
        assert!(t.contains("not stroked: 1 filled area(s)"), "{t}");
        assert!(t.contains("not stroked: 1 text item(s)"), "{t}");
        assert!(t.contains("not stroked: 1 point(s)"), "{t}");
    }

    fn placed_drawing(at: Point2, scale: Point2, rotation_deg: f64) -> Drawing {
        let mut d = Drawing::new(drawing_convention(Unit::Millimetre));
        d.layers.push(Layer::new("0", Color::Index(7)));
        d.blocks.push(Block {
            name: "DOOR".into(),
            base: [0.0, 0.0],
            entities: vec![ent(Geometry::Line { a: [0.0, 0.0], b: [1.0, 0.0] })],
        });
        d.entities.push(ent(Geometry::Insert { block: 0, at, scale, rotation_deg }));
        d
    }

    #[test]
    fn a_placed_block_draws_where_it_is_placed_and_not_where_it_was_defined() {
        let d = placed_drawing([10.0, 5.0], [1.0, 1.0], 0.0);
        let drawn = d.drawn_entities();
        assert_eq!(drawn.len(), 1, "one insert draws one line");
        assert_eq!(drawn.first().expect("one block is drawn").2, Geometry::Line { a: [10.0, 5.0], b: [11.0, 5.0] });
        // The bound of what is drawn is the bound of the placement, which is what
        // a page has to fit.
        assert_eq!(d.drawn_extents(), Some(([10.0, 5.0], [11.0, 5.0])));
    }

    #[test]
    fn a_placed_block_turns_and_scales_with_its_insert() {
        let d = placed_drawing([10.0, 5.0], [2.0, 2.0], 90.0);
        let drawn = d.drawn_entities();
        let Geometry::Line { a, b } = drawn.first().expect("one block is drawn").2 else { panic!("a line") };
        assert!((a[0] - 10.0).abs() < 1e-9 && (a[1] - 5.0).abs() < 1e-9, "{a:?}");
        assert!((b[0] - 10.0).abs() < 1e-9 && (b[1] - 7.0).abs() < 1e-9, "{b:?}");
    }

    #[test]
    fn a_block_inside_a_block_composes_both_placements() {
        let mut d = Drawing::new(drawing_convention(Unit::Millimetre));
        d.layers.push(Layer::new("0", Color::Index(7)));
        d.blocks.push(Block {
            name: "INNER".into(),
            base: [0.0, 0.0],
            entities: vec![ent(Geometry::Line { a: [0.0, 0.0], b: [1.0, 0.0] })],
        });
        d.blocks.push(Block {
            name: "OUTER".into(),
            base: [0.0, 0.0],
            entities: vec![ent(Geometry::Insert { block: 0, at: [1.0, 0.0], scale: [1.0, 1.0], rotation_deg: 0.0 })],
        });
        d.entities.push(ent(Geometry::Insert { block: 1, at: [10.0, 0.0], scale: [1.0, 1.0], rotation_deg: 0.0 }));
        let drawn = d.drawn_entities();
        assert_eq!(drawn.first().expect("one block is drawn").2, Geometry::Line { a: [11.0, 0.0], b: [12.0, 0.0] });
    }
}
