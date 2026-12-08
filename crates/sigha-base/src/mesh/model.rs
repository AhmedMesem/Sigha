use std::collections::HashMap;
use std::fmt;

pub type Vec3 = [f64; 3];

pub const POSITION_REL_TOL: f64 = 1e-6;

pub const NORMAL_ANGLE_TOL: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    StlBinary,
    StlAscii,
    Obj,
    Gltf,
    Glb,
    Ply,
    ThreeMf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    Unspecified,
    Metres,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpAxis {
    Unspecified,
    PlusY,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Convention {
    pub units: Units,
    pub up_axis: UpAxis,
    pub source: Format,
}

impl Convention {
    pub fn of(source: Format) -> Convention {
        match source {
            Format::Gltf | Format::Glb => Convention { units: Units::Metres, up_axis: UpAxis::PlusY, source },
            _ => Convention { units: Units::Unspecified, up_axis: UpAxis::Unspecified, source },
        }
    }
    pub fn statement(&self) -> String {
        let u = match self.units {
            Units::Unspecified => "unspecified (unitless)",
            Units::Metres => "metres",
        };
        let a = match self.up_axis {
            UpAxis::Unspecified => "unspecified",
            UpAxis::PlusY => "+Y",
        };
        format!("units: {}; up axis: {}", u, a)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub first_triangle: usize,
    pub triangle_count: usize,
}

impl Mesh {
    /// The number of parts that carry a name.
    ///
    /// This is what a writer loses when the target format has no field for a
    /// part name, and it is not the number of parts: a part with an empty name
    /// has no name to lose. A binary STL whose eighty-byte header is blank reads
    /// as exactly one such part, so the distinction is real and it lives here
    /// rather than in each writer, where two copies of the condition would drift
    /// apart one codec at a time.
    pub fn named_parts(&self) -> usize {
        self.parts.iter().filter(|p| !p.name.is_empty()).count()
    }
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub corner_normals: Option<Vec<[Vec3; 3]>>,
    
    pub parts: Vec<Part>,
    pub convention: Convention,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    
    Info,
    
    Warning,
}

pub const WARNING_CODES: &[&str] = &[
    "gltf.primitives_skipped",
    "gltf.materials",
    "obj.elements_skipped",
    "normals.against_winding",
    "stl.mixed_conventions",
    "stl.part_names",
    "ply.part_names",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub code: &'static str,
    pub level: Level,
    pub text: String,
}

/// One loss, recorded as structure rather than as a sentence: the kind, and how
/// many of it when the kind has a count at all. The conversion line reads the
/// sentence, a picker reads the kind, and both come from the same call, so they
/// cannot say different things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loss {
    pub kind: super::loss::Kind,
    pub count: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalCheck {
    
    pub checked: usize,
    
    pub reversed: usize,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub notes: Vec<Note>,
    /// One row per kind, with the count summed across every place that kind
    /// was lost in this file.
    pub losses: Vec<Loss>,
    pub normal_check: Option<NormalCheck>,
    pub convention: Convention,
}

impl Report {
    pub fn new(convention: Convention) -> Report {
        Report { notes: vec![], losses: vec![], normal_check: None, convention }
    }
    pub fn note(&mut self, code: &'static str, text: String) {
        let level = if WARNING_CODES.contains(&code) { Level::Warning } else { Level::Info };
        let n = Note { code, level, text };
        if !self.notes.contains(&n) {
            self.notes.push(n);
        }
    }
    /// Record a loss and announce it in one call. The count given here is the
    /// only count taken: the structured row and the sentence both come from
    /// this call, so there is nothing for a second count to drift away from.
    pub fn loss(&mut self, code: &'static str, kind: super::loss::Kind, count: usize, text: String) {
        let counted = if kind.countable() { Some(count) } else { None };
        match self.losses.iter_mut().find(|l| l.kind == kind) {
            Some(l) => {
                if let Some(c) = l.count.as_mut() {
                    *c += count;
                }
            }
            None => self.losses.push(Loss { kind, count: counted }),
        }
        self.note(code, text);
    }
    /// How many of this kind were lost, when the kind has a count.
    pub fn lost(&self, kind: super::loss::Kind) -> Option<usize> {
        self.losses.iter().find(|l| l.kind == kind).and_then(|l| l.count)
    }
    pub fn warnings(&self) -> Vec<&Note> {
        self.notes.iter().filter(|n| n.level == Level::Warning).collect()
    }

    /// Every note, whatever its level, in the order they were recorded.
    ///
    /// warnings() answers "what should a person be told loudly"; this answers
    /// "what did the reader say", which is what a test asserting a sentence needs,
    /// because a loss that is not a warning is still a sentence in the report.
    pub fn notes(&self) -> Vec<&Note> {
        self.notes.iter().collect()
    }
    pub fn has(&self, code: &str) -> bool {
        self.notes.iter().any(|n| n.code == code)
    }
}

pub struct Written {
    pub bytes: Vec<u8>,
    pub report: Report,
}

#[derive(Debug)]
pub enum Error {
    
    Unsupported { feature: String, detail: String },
    
    Malformed { format: &'static str, location: String, message: String },
    NonFinite { format: &'static str, location: String },
    PathEscape(String),
    Io(String),
}

impl Error {
    pub fn io(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
    pub fn unsupported(feature: impl Into<String>, detail: impl Into<String>) -> Error {
        Error::Unsupported { feature: feature.into(), detail: detail.into() }
    }
    pub fn malformed(format: &'static str, location: impl Into<String>, message: impl Into<String>) -> Error {
        Error::Malformed { format, location: location.into(), message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported { feature, detail } => write!(f, "unsupported: {} ({})", feature, detail),
            Error::Malformed { format, location, message } => write!(f, "malformed {} at {}: {}", format, location, message),
            Error::NonFinite { format, location } => write!(f, "non-finite number in {} at {}", format, location),
            Error::PathEscape(p) => write!(f, "refused: resource path escapes the file's directory: {}", p),
            Error::Io(e) => write!(f, "io error: {}", e),
        }
    }
}
impl std::error::Error for Error {}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn len(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
pub fn normalize(a: Vec3) -> Option<Vec3> {
    let l = len(a);
    if l > 0.0 && l.is_finite() {
        Some([a[0] / l, a[1] / l, a[2] / l])
    } else {
        None
    }
}

impl Mesh {
    pub fn new(convention: Convention) -> Mesh {
        Mesh { positions: vec![], triangles: vec![], corner_normals: None, parts: vec![], convention }
    }
    
    #[allow(clippy::indexing_slicing)]
    pub fn corners(&self, t: usize) -> [Vec3; 3] {
        let tri = self.triangles[t];
        [self.positions[tri[0] as usize], self.positions[tri[1] as usize], self.positions[tri[2] as usize]]
    }
    
    pub fn winding_normal(&self, t: usize) -> Option<Vec3> {
        let c = self.corners(t);
        normalize(cross(sub(c[1], c[0]), sub(c[2], c[0])))
    }
    
    pub fn validate(&self, format: &'static str) -> Result<(), Error> {
        for (i, p) in self.positions.iter().enumerate() {
            if !p.iter().all(|x| x.is_finite()) {
                return Err(Error::NonFinite { format, location: format!("vertex {}", i) });
            }
        }
        for (i, t) in self.triangles.iter().enumerate() {
            if t.iter().any(|&v| v as usize >= self.positions.len()) {
                return Err(Error::malformed(format, format!("triangle {}", i), "vertex index out of range"));
            }
        }
        if let Some(n) = &self.corner_normals {
            if n.len() != self.triangles.len() {
                return Err(Error::malformed(format, "normals", "normal count differs from triangle count"));
            }
            if n.iter().flatten().any(|v| !v.iter().all(|x| x.is_finite())) {
                return Err(Error::NonFinite { format, location: "normals".into() });
            }
        }
        let mut next = 0;
        for p in &self.parts {
            if p.first_triangle != next {
                return Err(Error::malformed(format, "parts", "parts must be contiguous and cover all triangles in order"));
            }
            next += p.triangle_count;
        }
        if !self.parts.is_empty() && next != self.triangles.len() {
            return Err(Error::malformed(format, "parts", "parts do not cover all triangles"));
        }
        Ok(())
    }
    
    pub fn effective_parts(&self) -> Vec<Part> {
        if self.parts.is_empty() {
            vec![Part { name: String::new(), first_triangle: 0, triangle_count: self.triangles.len() }]
        } else {
            self.parts.clone()
        }
    }
    fn used_positions(&self) -> Vec<Vec3> {
        let mut used = vec![false; self.positions.len()];
        for t in &self.triangles {
            for &v in t {
                
                if let Some(slot) = used.get_mut(v as usize) {
                    *slot = true;
                }
            }
        }
        self.positions.iter().zip(used).filter(|(_, u)| *u).map(|(p, _)| *p).collect()
    }
    
    #[allow(clippy::indexing_slicing)]
    pub fn bbox_diagonal(&self) -> f64 {
        let u = self.used_positions();
        if u.is_empty() {
            return 0.0;
        }
        let (mut lo, mut hi) = (u[0], u[0]);
        for p in &u {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        len(sub(hi, lo))
    }
    
    pub fn welded_vertex_count(&self) -> usize {
        let mut m: HashMap<[u64; 3], ()> = HashMap::new();
        for p in self.used_positions() {
            m.insert(key(p), ());
        }
        m.len()
    }
    
    #[allow(clippy::indexing_slicing)]
    pub fn check_normals(&self) -> Option<NormalCheck> {
        let n = self.corner_normals.as_ref()?;
        let (mut checked, mut reversed) = (0, 0);
        for t in 0..self.triangles.len() {
            let w = match self.winding_normal(t) {
                Some(w) => w,
                None => continue,
            };
            let s = n[t];
            let sum = [s[0][0] + s[1][0] + s[2][0], s[0][1] + s[1][1] + s[2][1], s[0][2] + s[1][2] + s[2][2]];
            if len(sum) == 0.0 {
                continue;
            }
            checked += 1;
            if dot(w, sum) < 0.0 {
                reversed += 1;
            }
        }
        Some(NormalCheck { checked, reversed })
    }
}

pub fn key(p: Vec3) -> [u64; 3] {
    [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits(), (p[2] + 0.0).to_bits()]
}

/// Close a mesh a reader has built: validate it, check its normals against its
/// winding, and record the convention it arrived with. Public so a codec that
/// lives outside this crate closes a mesh the same way the ones inside it do,
/// instead of writing a second copy of the convention sentence.
pub fn finish(mesh: Mesh, mut report: Report, format: &'static str) -> Result<(Mesh, Report), Error> {
    mesh.validate(format)?;
    report.normal_check = mesh.check_normals();
    if let Some(c) = report.normal_check {
        if c.reversed > 0 {
            let mut t = format!("{} of {} stored normals point against the triangle winding", c.reversed, c.checked);
            if c.reversed * 2 > c.checked {
                t.push_str("; most of the file is reversed, so its winding or normal convention is likely the opposite of counter-clockwise-outward. Normals were kept as stored");
            }
            report.note("normals.against_winding", t);
            if c.reversed * 2 <= c.checked {
                
                if let Some(n) = report.notes.iter_mut().find(|n| n.code == "normals.against_winding") {
                    n.level = Level::Info;
                }
            }
            if c.reversed * 2 > c.checked && report.has("stl.zero_normals") {
                report.note("stl.mixed_conventions", "zero normals were computed from counter-clockwise winding, which is the opposite of the convention of the stored normals in this file; the computed ones disagree with the rest".into());
            }
        }
    }
    // No loss here, and the reason is the type: Mesh has a convention field, so the
    // convention the file stated is carried, not dropped. A row that fires on every
    // file read cannot distinguish the files that lost something from the ones that
    // did not, and a row that is always present carries no information. What the
    // file stated is a statement, and it is recorded as one below.
    //
    // the two are different facts: the loss says one convention was not carried
    // over, the note says what the file declared, so a reader can see whether the
    // numbers they are looking at were labelled by the file or by us.
    let declared = report.convention;
    if declared.units != Units::Unspecified || declared.up_axis != UpAxis::Unspecified {
        report.note(
            "convention.stated",
            format!("the file says {}. Values are not rescaled or reoriented", declared.statement()),
        );
    }
    Ok((mesh, report))
}

/// Record what a writer's output says about units and up axis, and the sentence
/// that goes with it. Public for the same reason as `finish`.
pub fn writer_convention_note(report: &mut Report, from: Convention, to: Format) {
    let target = Convention::of(to);
    let mut t = format!("output {}. Numbers written unchanged", target.statement());
    if from.units != target.units || from.up_axis != target.up_axis {
        t.push_str(&format!("; the input was {} so the output label differs from the input, the numbers do not", from.statement()));
    }
    report.convention = target;
    // The loss is conditional for the same reason as on the read side: it says a
    // label changed hands, and when the input's label is the output's label nothing
    // changed. An obj to obj conversion is the case that proves it, and a row that
    // fires there is a row that fires on every file.
    // A loss only when the input stated a convention and the output's differs: the
    // label changed hands and the numbers did not follow it. When the input said
    // nothing, the target adopted one, which is the assumption recorded below and
    // not a loss of anything the file had.
    let relabelled = (from.units != Units::Unspecified && from.units != target.units)
        || (from.up_axis != UpAxis::Unspecified && from.up_axis != target.up_axis);
    if relabelled {
        report.loss("convention", super::loss::Kind::UnitsAndUpAxis, 1, t);
    }
    // Beside the loss, and not instead of it: when the input said nothing and the
    // output states a convention, a value was adopted. That is an assumption about
    // the numbers, and it is a different fact from the label having changed.
    let mut assumed: Vec<&str> = Vec::new();
    if from.units == Units::Unspecified && target.units != Units::Unspecified {
        assumed.push("units");
    }
    if from.up_axis == UpAxis::Unspecified && target.up_axis != UpAxis::Unspecified {
        assumed.push("up axis");
    }
    if !assumed.is_empty() {
        report.note(
            "convention.assumed",
            format!(
                "read as {}; the file did not say its {}, so that is an assumption about the numbers, and the numbers are unchanged",
                target.statement(),
                assumed.join(" and ")
            ),
        );
    }
}

#[derive(Debug)]
pub struct Comparison {
    pub max_position_error: f64,
    pub position_tolerance: f64,
    pub max_normal_angle: f64,
    pub triangles: usize,
    pub welded_vertices: usize,
}

#[allow(clippy::indexing_slicing)]
pub fn compare(a: &Mesh, b: &Mesh) -> Result<Comparison, String> {
    a.validate("mesh comparison").map_err(|e| e.to_string())?;
    b.validate("mesh comparison").map_err(|e| e.to_string())?;
    if a.triangles.len() != b.triangles.len() {
        return Err(format!("triangle count {} != {}", a.triangles.len(), b.triangles.len()));
    }
    let wa = a.welded_vertex_count();
    let wb = b.welded_vertex_count();
    if wa != wb {
        return Err(format!("welded vertex count {} != {}", wa, wb));
    }
    let tol = POSITION_REL_TOL * a.bbox_diagonal();
    let mut maxp = 0.0f64;
    let mut maxn = 0.0f64;
    for t in 0..a.triangles.len() {
        let (ca, cb) = (a.corners(t), b.corners(t));
        for k in 0..3 {
            let e = len(sub(ca[k], cb[k]));
            maxp = maxp.max(e);
            if e > tol {
                return Err(format!("triangle {} corner {}: position error {:e} exceeds tolerance {:e}", t, k, e, tol));
            }
        }
        if let (Some(na), Some(nb)) = (&a.corner_normals, &b.corner_normals) {
            for k in 0..3 {
                let (x, y) = (na[t][k], nb[t][k]);
                if (len(x) == 0.0) != (len(y) == 0.0) {
                    return Err(format!("triangle {} corner {}: one normal is zero-length and the other is not", t, k));
                }
                let ang = len(cross(x, y)).atan2(dot(x, y));
                maxn = maxn.max(ang);
                if ang > NORMAL_ANGLE_TOL {
                    return Err(format!("triangle {} corner {}: normal angle {:e} rad exceeds {:e}", t, k, ang, NORMAL_ANGLE_TOL));
                }
            }
        } else if a.corner_normals.is_some() != b.corner_normals.is_some() {
            return Err("one mesh has normals and the other does not".into());
        }
    }
    Ok(Comparison { max_position_error: maxp, position_tolerance: tol, max_normal_angle: maxn, triangles: a.triangles.len(), welded_vertices: wa })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::loss::Kind;

    #[test]
    fn one_loss_row_per_kind_carries_the_sum_of_its_counts() {
        let mut r = Report::new(Convention::of(Format::Obj));
        r.loss("obj.vt", Kind::TextureCoordinates, 4, "texture coordinates".into());
        r.loss("obj.vt", Kind::TextureCoordinates, 6, "texture coordinates".into());
        assert_eq!(r.lost(Kind::TextureCoordinates), Some(10), "the row sums what the calls counted");
        assert_eq!(r.losses.len(), 1, "one row per kind, not one per call");
        assert_eq!(r.notes.len(), 1, "the sentence is still written once");
    }

    #[test]
    fn a_kind_with_no_count_stays_uncounted_however_often_it_is_recorded() {
        let mut r = Report::new(Convention::of(Format::Obj));
        r.loss("convention", Kind::UnitsAndUpAxis, 1, "units and up axis".into());
        r.loss("convention", Kind::UnitsAndUpAxis, 1, "units and up axis".into());
        assert_eq!(r.lost(Kind::UnitsAndUpAxis), None, "there is no number of units and up axis");
        assert_eq!(r.losses.len(), 1);
    }

    #[test]
    fn a_countable_kind_says_how_many_even_when_the_number_is_zero() {
        let mut r = Report::new(Convention::of(Format::Obj));
        r.loss("obj.elements_skipped", Kind::LineAndPointElements, 0, "no line or point elements".into());
        assert_eq!(r.lost(Kind::LineAndPointElements), Some(0), "zero is a count, not an absence");
    }
}
