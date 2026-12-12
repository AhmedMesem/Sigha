//! The one unit type: a length's named unit, the up axis a model states, and the
//! explicit step that converts between two units.
//!
//! Why one type and not one per lane: the mesh readers grew `mesh::model::Units`
//! (two states) and `UpAxis` (one axis) because STL, OBJ and glTF needed nothing
//! more, and the drawing reader needs a millimetre, a metre and a foot in the same
//! field. Two enums answering "what unit is this" is the second definition of a
//! rule, so this module is the single one and `mesh::model` adopts it. A reader
//! keeps its own format knowledge; what unit a file declares is not format
//! knowledge, it is the same question in every format.
//!
//! Two rules, both inherited from the mesh module's convention sentence ("numbers
//! are never rescaled or flipped"):
//!
//! 1. A reader records the unit the file declared and leaves every number exactly
//!    as it found it. Nothing in this module scales on read, and no field here
//!    invites it: there is no `metres()` accessor that quietly returns a converted
//!    value.
//! 2. A conversion is a named step, [`Conversion`], made deliberately at export.
//!    It says in words what it did, so a report can carry the sentence rather than
//!    a silent factor, and the file we write states the unit it now holds.
//!
//! What this type deliberately does not carry: display precision, measurement
//! system, or a drawing's own header. Those belong to the document that stated
//! them (a DXF states `$LUNITS`, `$LUPREC` and `$MEASUREMENT` in its header), and
//! a shared unit that grew them would be the document model by another name.

use std::fmt;

/// A named length unit, or the absence of one.
///
/// Six units plus unitless, and nothing else: these are the six a drawing or a
/// mesh states in practice, and a unit that has no factor here (a kilometre, a
/// mile, an angstrom) is reported by the reader as a unit it cannot name rather
/// than mapped to the nearest neighbour, because a drawing drawn in the wrong
/// unit is worse than a drawing whose scale is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    /// The file states no unit, and the numbers are counts of something unnamed.
    Unitless,
    Micron,
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    Foot,
}

impl Unit {
    /// Every unit this type names, unitless first.
    pub const ALL: [Unit; 7] = [
        Unit::Unitless,
        Unit::Micron,
        Unit::Millimetre,
        Unit::Centimetre,
        Unit::Metre,
        Unit::Inch,
        Unit::Foot,
    ];

    /// The unit's name as a report prints it.
    pub fn name(self) -> &'static str {
        match self {
            Unit::Unitless => "unitless",
            Unit::Micron => "micron",
            Unit::Millimetre => "millimetre",
            Unit::Centimetre => "centimetre",
            Unit::Metre => "metre",
            Unit::Inch => "inch",
            Unit::Foot => "foot",
        }
    }

    /// The unit's symbol, for a short readout.
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Unitless => "",
            Unit::Micron => "µm",
            Unit::Millimetre => "mm",
            Unit::Centimetre => "cm",
            Unit::Metre => "m",
            Unit::Inch => "in",
            Unit::Foot => "ft",
        }
    }

    /// How many metres one of this unit is, or `None` for [`Unit::Unitless`].
    ///
    /// The four metric factors are exact powers of ten. The two imperial ones are
    /// the exact definitions (1 in = 25.4 mm, 1 ft = 12 in), written as their
    /// defining fractions so the f64 is the nearest value to the exact one rather
    /// than a decimal someone retyped.
    pub fn to_metres(self) -> Option<f64> {
        match self {
            Unit::Unitless => None,
            Unit::Micron => Some(1e-6),
            Unit::Millimetre => Some(1e-3),
            Unit::Centimetre => Some(1e-2),
            Unit::Metre => Some(1.0),
            Unit::Inch => Some(25.4 / 1000.0),
            Unit::Foot => Some(304.8 / 1000.0),
        }
    }

    /// How many of this unit make one metre, the reciprocal of [`Unit::to_metres`].
    pub fn per_metre(self) -> Option<f64> {
        self.to_metres().map(|m| 1.0 / m)
    }

    /// The unit a DXF `$INSUNITS` code names, for the six this type carries.
    ///
    /// The full table is the DXF reference's `$INSUNITS` entry: 0 unitless, 1
    /// inches, 2 feet, 3 miles, 4 millimetres, 5 centimetres, 6 metres, 7
    /// kilometres, 8 microinches, 9 mils, 10 yards, 11 angstroms, 12 nanometres,
    /// 13 microns, 14 decimetres, 15 decametres, 16 hectometres, 17 gigametres,
    /// 18 astronomical units, 19 light years, 20 parsecs. The codes this returns
    /// `None` for are real units the shared type does not name; a reader reports
    /// that as a warning with the code, never as `Unitless` alone.
    pub fn from_dxf_insunits(code: i32) -> Option<Unit> {
        match code {
            0 => Some(Unit::Unitless),
            1 => Some(Unit::Inch),
            2 => Some(Unit::Foot),
            4 => Some(Unit::Millimetre),
            5 => Some(Unit::Centimetre),
            6 => Some(Unit::Metre),
            13 => Some(Unit::Micron),
            _ => None,
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Which way is up in the numbers the file holds.
///
/// A mesh format that states Z-up and a drawing whose plane is XY are the same
/// question asked twice: which axis do the third coordinates run along. Nothing
/// here reorients anything; it records what the file said so an export can say
/// what it is converting from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpAxis {
    /// The file states no up axis, which is what STL and OBJ do.
    Unspecified,
    /// +Y up, which is what glTF states.
    PlusY,
    /// +Z up, which is a drawing's plane: X and Y are the page and Z comes out of it.
    PlusZ,
}

impl UpAxis {
    pub fn name(self) -> &'static str {
        match self {
            UpAxis::Unspecified => "unspecified",
            UpAxis::PlusY => "+Y",
            UpAxis::PlusZ => "+Z",
        }
    }
}

impl fmt::Display for UpAxis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What a reader found the numbers to be: their unit and their up axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Convention {
    pub unit: Unit,
    pub up_axis: UpAxis,
}

impl Convention {
    pub fn new(unit: Unit, up_axis: UpAxis) -> Convention {
        Convention { unit, up_axis }
    }

    /// The sentence a report carries, in the shape the mesh report already uses.
    pub fn statement(&self) -> String {
        format!("units: {}; up axis: {}", self.unit, self.up_axis)
    }
}

/// A conversion from one unit to another, made as an explicit step.
///
/// There is no method on [`Unit`] that converts, on purpose: a caller has to name
/// both ends, and gets back a value that says in words what it did. A conversion
/// from or to [`Unit::Unitless`] does not exist, because there is no factor
/// between a count and a length and a factor of 1.0 would claim there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conversion {
    from: Unit,
    to: Unit,
    factor: f64,
}

impl Conversion {
    /// The step that turns a length in `from` into a length in `to`.
    pub fn new(from: Unit, to: Unit) -> Result<Conversion, UnitError> {
        match (from.to_metres(), to.to_metres()) {
            (Some(f), Some(t)) => Ok(Conversion { from, to, factor: f / t }),
            _ => Err(UnitError::Unitless { from, to }),
        }
    }

    pub fn from(&self) -> Unit {
        self.from
    }

    pub fn to(&self) -> Unit {
        self.to
    }

    /// How many `to` make one `from`.
    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// One length, converted.
    pub fn apply(&self, value: f64) -> f64 {
        value * self.factor
    }

    /// One point, converted. Both coordinates, because a conversion applied to one
    /// axis of a drawing is a shear nobody asked for.
    pub fn apply_point(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] * self.factor, p[1] * self.factor]
    }

    /// The sentence a report carries when it converted.
    pub fn statement(&self) -> String {
        format!(
            "converted {} to {}: every length multiplied by {:e}",
            self.from, self.to, self.factor
        )
    }
}

/// Why a conversion could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitError {
    /// One end is [`Unit::Unitless`], so there is no factor to apply.
    Unitless { from: Unit, to: Unit },
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitError::Unitless { from, to } => write!(
                f,
                "cannot convert {from} to {to}: {} has no length to convert",
                if *from == Unit::Unitless { from } else { to }
            ),
        }
    }
}

impl std::error::Error for UnitError {}
