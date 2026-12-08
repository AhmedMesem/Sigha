//! What every mesh conversion throws away, as data.
//!
//! Three groups, because a loss has three possible causes and they need
//! different fixes: what the reader could not carry, what the mesh model has
//! no field for, and what the writer cannot express in the target format.
//!
//! A row names the note code that announces the drop, or carries an empty
//! code when nothing announces it, and names the function that emits that
//! note. Rows cite functions rather than line numbers: the line moves with
//! every commit from every lane, the note code does not, it is a literal
//! inside that function, and the tests below check each one against the
//! sources.
//!
//! Substitutions are not rows. A file with no normals gets normals computed
//! from its winding, strips and fans become triangle lists with the winding
//! kept, and glTF corners that disagree force extra vertices: each of those is
//! announced by a note, none of them removes anything, so none of them is a
//! loss.

use super::model::Format;

/// The note codes that announce a substitution rather than a loss.
///
/// The header above says substitutions are not rows: a file with no normals gets
/// normals computed from its winding, strips and fans become triangles with the
/// winding kept, glTF corners that disagree force extra vertices, and a
/// convention the file did not state is adopted by the target. Each of those is
/// announced by a note and none of them removes anything, so none is a row.
///
/// This list exists so the distinction can be checked from both sides: an
/// announcement a conversion makes has to be either a row or one of these, and
/// every code here has to be a code some reader or writer actually emits. A
/// substitution that is announced but not written down here fails the test, and
/// so does one written down here that nothing emits.
pub const SUBSTITUTION_CODES: &[&str] = &[
    "convention.stated",
    "convention.assumed",
    "gltf.no_scene",
    "gltf.normals_computed",
    "gltf.strips_fans_converted",
    "gltf.vertices_split",
    "normals.against_winding",
    "obj.normals_computed",
    "stl.mixed_conventions",
    "stl.normals_computed",
    "stl.zero_normals",
];

/// Which side of a conversion a row belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    /// The reader could not carry it, or carried it differently.
    Read,
    /// The mesh model has no field for it, so no path can keep it.
    Model,
    /// The writer cannot express it in the target format.
    Write,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Read => "read",
            Side::Model => "model",
            Side::Write => "write",
        }
    }
}

/// The cost classes a picker offers. Sixteen across the whole program, one
/// per way a conversion can change what a person gets; a mesh conversion can
/// reach eight of them and no more.
///
/// A class is coarser than a Kind on purpose: the picker shows a handful of
/// lines before the conversion, and the result line shows the kinds and their
/// counts after it. A kind that fits no class would be a class we have not
/// found yet, so `Kind::class` is a total function and the test below pins how
/// many kinds land in each class.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    NothingLost,
    AppearanceLost,
    ShadingChanged,
    StructureAndNamesLost,
    MotionLost,
    NumbersChanged,
    FileFeaturesDropped,
    ContentApproximated,
    TextOnly,
    ReEncoded,
    PaletteLimited,
    FixedResolution,
    CharactersReadFromPixels,
    StructureRebuilt,
    OneFrameOnly,
    SoundOnly,
}

impl Class {
    /// The stable name of this class, the one a picker or a translated string
    /// keys on.
    pub fn id(self) -> &'static str {
        match self {
            Class::NothingLost => "nothing lost",
            Class::AppearanceLost => "appearance lost",
            Class::ShadingChanged => "shading changed",
            Class::StructureAndNamesLost => "structure and names lost",
            Class::MotionLost => "motion lost",
            Class::NumbersChanged => "numbers changed",
            Class::FileFeaturesDropped => "file features dropped",
            Class::ContentApproximated => "content approximated",
            Class::TextOnly => "text only",
            Class::ReEncoded => "re-encoded",
            Class::PaletteLimited => "palette limited",
            Class::FixedResolution => "fixed resolution",
            Class::CharactersReadFromPixels => "characters read from pixels",
            Class::StructureRebuilt => "structure rebuilt",
            Class::OneFrameOnly => "one frame only",
            Class::SoundOnly => "sound only",
        }
    }

    /// Every class, for the tests that walk them.
    pub const ALL: &'static [Class] = &[
        Class::NothingLost,
        Class::AppearanceLost,
        Class::ShadingChanged,
        Class::StructureAndNamesLost,
        Class::MotionLost,
        Class::NumbersChanged,
        Class::FileFeaturesDropped,
        Class::ContentApproximated,
        Class::TextOnly,
        Class::ReEncoded,
        Class::PaletteLimited,
        Class::FixedResolution,
        Class::CharactersReadFromPixels,
        Class::StructureRebuilt,
        Class::OneFrameOnly,
        Class::SoundOnly,
    ];
}

/// How many of the kinds land in each class. The test below computes the same
/// counts from `Kind::class` and fails when they disagree, so a reclassified
/// kind cannot leave this list behind.
pub const CLASS_COUNTS: &[(Class, usize)] = &[
    (Class::NothingLost, 1),
    (Class::AppearanceLost, 5),
    (Class::ShadingChanged, 4),
    (Class::StructureAndNamesLost, 4),
    (Class::MotionLost, 2),
    (Class::NumbersChanged, 2),
    (Class::FileFeaturesDropped, 3),
    (Class::ContentApproximated, 1),
];

/// The kinds of thing a mesh conversion can lose.
///
/// One name per kind, here and nowhere else: the table below points at these,
/// the report records them, and the picker reads them. A kind says what kind
/// of information went missing, never which format took it, because the same
/// loss arrives from several directions: texture coordinates are dropped by
/// the OBJ reader, by the glTF reader, and by the model itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    TextureCoordinates,
    Materials,
    SmoothingGroups,
    TextureMapDeclarations,
    PolygonsTriangulated,
    VertexAttributes,
    Skinning,
    Animation,
    NonTrianglePrimitives,
    ExtensionData,
    NodeHierarchy,
    ObjectGroupDistinction,
    CornerNormalsPartlyGiven,
    FacetAttributeBytes,
    PartNames,
    PartNameCharacters,
    PerCornerNormalsAveraged,
    Precision,
    UnreferencedVertices,
    UnitsAndUpAxis,
    LineAndPointElements,
    NormalsNotStored,
}

impl Kind {
    /// The stable name of this kind. It is what a picker, a report or a
    /// translated string keys on, so it does not change once shipped.
    pub fn id(self) -> &'static str {
        match self {
            Kind::TextureCoordinates => "texture coordinates",
            Kind::Materials => "material statements",
            Kind::SmoothingGroups => "smoothing groups",
            Kind::TextureMapDeclarations => "texture map declarations",
            Kind::PolygonsTriangulated => "polygons triangulated",
            Kind::VertexAttributes => "vertex attributes",
            Kind::Skinning => "skinning",
            Kind::Animation => "animation",
            Kind::NonTrianglePrimitives => "non-triangle primitives",
            Kind::ExtensionData => "extension data",
            Kind::NodeHierarchy => "node hierarchy",
            Kind::ObjectGroupDistinction => "object and group names",
            Kind::CornerNormalsPartlyGiven => "corner normals partly given",
            Kind::FacetAttributeBytes => "facet attribute bytes",
            Kind::PartNames => "part names",
            Kind::PartNameCharacters => "part name characters",
            Kind::PerCornerNormalsAveraged => "per-corner normals averaged",
            Kind::Precision => "precision",
            Kind::UnreferencedVertices => "unreferenced vertices",
            Kind::UnitsAndUpAxis => "units and up axis",
            Kind::LineAndPointElements => "line and point elements",
            Kind::NormalsNotStored => "normals not stored",
        }
    }

    /// Whether "how many" means anything for this kind. A picker must not
    /// print a count for a kind that has none: there is no number of units
    /// and up axis, and one precision is not a sentence.
    pub fn countable(self) -> bool {
        !matches!(
            self,
            Kind::Precision
                | Kind::UnitsAndUpAxis
                | Kind::PartNameCharacters
                | Kind::ObjectGroupDistinction
                | Kind::NormalsNotStored
        )
    }

    /// The picker class this kind belongs to. Total on purpose: a kind that
    /// fits no class would mean the class vocabulary is missing one, and that
    /// has to be a decision, not an omission.
    pub fn class(self) -> Class {
        match self {
            Kind::UnreferencedVertices => Class::NothingLost,
            Kind::TextureCoordinates
            | Kind::Materials
            | Kind::TextureMapDeclarations
            | Kind::VertexAttributes
            | Kind::FacetAttributeBytes => Class::AppearanceLost,
            Kind::SmoothingGroups
            | Kind::CornerNormalsPartlyGiven
            | Kind::PerCornerNormalsAveraged
            | Kind::NormalsNotStored => Class::ShadingChanged,
            Kind::NodeHierarchy
            | Kind::ObjectGroupDistinction
            | Kind::PartNames
            | Kind::PartNameCharacters => Class::StructureAndNamesLost,
            Kind::Skinning | Kind::Animation => Class::MotionLost,
            Kind::Precision | Kind::UnitsAndUpAxis => Class::NumbersChanged,
            Kind::NonTrianglePrimitives
            | Kind::ExtensionData
            | Kind::LineAndPointElements => Class::FileFeaturesDropped,
            Kind::PolygonsTriangulated => Class::ContentApproximated,
        }
    }

    /// Every kind, in declaration order, for the tests that walk them.
    pub const ALL: &'static [Kind] = &[
        Kind::TextureCoordinates,
        Kind::Materials,
        Kind::SmoothingGroups,
        Kind::TextureMapDeclarations,
        Kind::PolygonsTriangulated,
        Kind::VertexAttributes,
        Kind::Skinning,
        Kind::Animation,
        Kind::NonTrianglePrimitives,
        Kind::ExtensionData,
        Kind::NodeHierarchy,
        Kind::ObjectGroupDistinction,
        Kind::CornerNormalsPartlyGiven,
        Kind::FacetAttributeBytes,
        Kind::PartNames,
        Kind::PartNameCharacters,
        Kind::PerCornerNormalsAveraged,
        Kind::Precision,
        Kind::UnreferencedVertices,
        Kind::UnitsAndUpAxis,
        Kind::LineAndPointElements,
        Kind::NormalsNotStored,
    ];
}

/// The kinds no reader and no writer announces today, with the reason each
/// one is quiet. The test below pins this list, so a kind cannot join it by
/// accident: a silent loss has to be a decision someone wrote down.
pub const SILENT_KINDS: &[(Kind, &str)] = &[
    (Kind::NodeHierarchy, "the glTF reader bakes node transforms into the vertices and says nothing"),
    (Kind::ObjectGroupDistinction, "an OBJ object line and a group line both become parts, with no note"),
    (Kind::CornerNormalsPartlyGiven, "a face whose corners only partly carry normals loses them all, with no note"),
    (Kind::PartNameCharacters, "the OBJ writer replaces those characters without saying which"),
    (Kind::UnreferencedVertices, "both writers walk triangles, so a stray vertex is never written and never mentioned"),
];

/// One thing a conversion loses.
pub struct Row {
    /// The note code that announces this drop; empty when nothing announces it.
    pub code: &'static str,
    /// What kind of information this is, in the vocabulary the picker reads.
    /// The count recorded beside it counts what the sentence counts, and a
    /// sentence that prints the number says what it counts: the OBJ material
    /// count is statements the file made, so no sentence may print it beside
    /// the word materials.
    pub kind: Kind,
    /// What does not survive, in the user's terms.
    pub what: &'static str,
    /// Why this format, or this model, cannot carry it.
    pub why: &'static str,
    /// Where the announcement is emitted, as "file.rs function".
    pub emitted_by: &'static str,
    /// A label for the same loss short enough to sit in a line of output.
    pub short: &'static str,
}

impl Row {
    /// True when nothing in the program tells the user about this drop.
    pub fn is_silent(&self) -> bool {
        self.code.is_empty()
    }
}

/// The four mesh extensions the program offers, in the order the table prints.
pub const EXTS: &[&str] = &["stl", "obj", "gltf", "glb", "ply", "3mf"];

// ---------------------------------------------------------------- read side

const READ_STL_BINARY: &[Row] = &[Row {
    code: "stl.attribute_bytes",
    kind: Kind::FacetAttributeBytes,
    what: "the two attribute bytes on every facet, which some writers use for colour",
    why: "this reader reads them only to notice they are not zero",
    emitted_by: "stl.rs read",
    short: "facet attribute bytes",
}];

/// An ASCII solid name becomes a part name and nothing else in the file is
/// dropped, so this side is empty rather than missing.
const READ_STL_ASCII: &[Row] = &[];

const READ_OBJ: &[Row] = &[
    Row {
        code: "obj.polygons",
        kind: Kind::PolygonsTriangulated,
        what: "faces with more than three corners, as faces",
        why: "the model is triangles; n-gons are fan-triangulated assuming they are convex",
        emitted_by: "obj.rs read",
        short: "polygons triangulated",
    },
    Row {
        code: "obj.elements_skipped",
        kind: Kind::LineAndPointElements,
        what: "line, point and free-form elements",
        why: "the model is triangles; the faces in the same file are still converted",
        emitted_by: "obj.rs read",
        short: "line and point elements",
    },
    Row {
        code: "obj.vt",
        kind: Kind::TextureCoordinates,
        what: "texture coordinates",
        why: "the mesh model has no field for them",
        emitted_by: "obj.rs read",
        short: "texture coordinates",
    },
    Row {
        code: "obj.mtllib",
        kind: Kind::Materials,
        what: "the material library the file names",
        why: "materials are not modelled",
        emitted_by: "obj.rs read",
        short: "materials",
    },
    Row {
        code: "obj.usemtl",
        kind: Kind::Materials,
        what: "which material each face uses",
        why: "materials are not modelled",
        emitted_by: "obj.rs read",
        short: "materials",
    },
    Row {
        code: "obj.smoothing",
        kind: Kind::SmoothingGroups,
        what: "smoothing groups",
        why: "smoothing is a shading hint the model does not carry",
        emitted_by: "obj.rs read",
        short: "smoothing groups",
    },
    Row {
        code: "obj.maps",
        kind: Kind::TextureMapDeclarations,
        what: "texture map declarations (usemap, maplib)",
        why: "textures are not modelled",
        emitted_by: "obj.rs read",
        short: "texture map declarations",
    },
    Row {
        code: "",
        kind: Kind::ObjectGroupDistinction,
        what: "whether a name came from an object line or a group line",
        why: "both become parts, so the distinction between an object and a group inside it is gone",
        emitted_by: "obj.rs read, silent",
        short: "the object/group distinction",
    },
    Row {
        code: "",
        kind: Kind::CornerNormalsPartlyGiven,
        what: "the normals of a face whose corners only some of which carry one",
        why: "a triangle keeps all three corner normals or none",
        emitted_by: "obj.rs read, silent",
        short: "normals of a face only partly given",
    },
];

const READ_GLTF: &[Row] = &[
    Row {
        code: "gltf.attributes",
        kind: Kind::VertexAttributes,
        what: "texture coordinates, vertex colours and every other vertex attribute",
        why: "only POSITION and NORMAL are read",
        emitted_by: "gltf.rs read",
        short: "vertex attributes",
    },
    Row {
        code: "gltf.primitives_skipped",
        kind: Kind::NonTrianglePrimitives,
        what: "points, lines, line loops and line strips",
        why: "the model is triangles",
        emitted_by: "gltf.rs read",
        short: "non-triangle primitives",
    },
    Row {
        code: "gltf.skins",
        kind: Kind::Skinning,
        what: "skinning: joints, weights and the shape a pose would give",
        why: "skins are ignored and the bind pose is kept",
        emitted_by: "gltf.rs read",
        short: "skinning",
    },
    Row {
        code: "gltf.animations",
        kind: Kind::Animation,
        what: "animation",
        why: "nothing in the model moves",
        emitted_by: "gltf.rs read",
        short: "animation",
    },
    Row {
        code: "gltf.extension_ignored",
        kind: Kind::ExtensionData,
        what: "whatever a non-required extension adds",
        why: "an extension that is not required is ignored rather than guessed at",
        emitted_by: "gltf.rs read",
        short: "extension data",
    },
    Row {
        code: "gltf.materials",
        kind: Kind::Materials,
        what: "materials, textures and images",
        why: "the reader takes the geometry and leaves the surfaces behind, so a textured model arrives plain",
        emitted_by: "gltf.rs read",
        short: "materials",
    },
    Row {
        code: "",
        kind: Kind::NodeHierarchy,
        what: "the node hierarchy and each node's transform",
        why: "transforms are baked into the vertices and the tree is flattened, so which part was a child of which is gone",
        emitted_by: "gltf.rs read, silent",
        short: "the node hierarchy",
    },
];

const READ_PLY: &[Row] = &[
    Row {
        code: "ply.texcoords",
        kind: Kind::TextureCoordinates,
        what: "the vertex texture coordinates",
        why: "the mesh model has no field for them",
        emitted_by: "ply.rs read",
        short: "texture coordinates",
    },
    Row {
        code: "ply.attributes",
        kind: Kind::VertexAttributes,
        what: "vertex attributes other than position and normal: colour, and any property this reader does not know",
        why: "colour is not a field, so a coloured mesh arrives grey, and an unknown property has nowhere to go",
        emitted_by: "ply.rs read",
        short: "vertex attributes",
    },
    Row {
        code: "ply.polygons",
        kind: Kind::PolygonsTriangulated,
        what: "faces with more than three corners, as faces",
        why: "the model is triangles; n-gons are fan-triangulated assuming they are convex",
        emitted_by: "ply.rs read",
        short: "polygons triangulated",
    },
    Row {
        code: "ply.edges",
        kind: Kind::LineAndPointElements,
        what: "edge elements",
        why: "the model is triangles; the faces in the same file are still converted",
        emitted_by: "ply.rs read",
        short: "line and point elements",
    },
    Row {
        code: "ply.elements_skipped",
        kind: Kind::ExtensionData,
        what: "every element that is not vertex or face",
        why: "the model holds positions, triangles, corner normals and parts, and nothing else",
        emitted_by: "ply.rs read",
        short: "extra elements",
    },
];

const READ_3MF: &[Row] = &[
    Row {
        code: "threemf.materials",
        kind: Kind::Materials,
        what: "materials, colour groups and textures",
        why: "the reader takes the geometry and leaves the surfaces behind, so a coloured model arrives plain",
        emitted_by: "threemf.rs read",
        short: "material statements",
    },
    Row {
        code: "threemf.units",
        kind: Kind::UnitsAndUpAxis,
        what: "the unit the model declares and its z-up space",
        why: "the mesh model records metres or nothing, and only +Y up, so the numbers are carried unchanged and the output says what little it knows",
        emitted_by: "threemf.rs read",
        short: "units and up axis",
    },
    Row {
        code: "threemf.parts_ignored",
        kind: Kind::ExtensionData,
        what: "the package parts that are not the model",
        why: "thumbnails, print settings and the rest are not geometry, and the reader opens only the model part",
        emitted_by: "threemf.rs read",
        short: "package parts",
    },
    Row {
        code: "threemf.extensions",
        kind: Kind::ExtensionData,
        what: "recommended extensions",
        why: "this build implements none of them",
        emitted_by: "threemf.rs read",
        short: "extension data",
    },
    Row {
        code: "threemf.resources",
        kind: Kind::ExtensionData,
        what: "resources that are not objects: beams, slices and the like",
        why: "the model is triangles",
        emitted_by: "threemf.rs read",
        short: "extra resources",
    },
    Row {
        code: "",
        kind: Kind::NodeHierarchy,
        what: "the build items, components and their transforms",
        why: "transforms are baked into the vertices and every build item becomes a part, so which object was inside which is gone",
        emitted_by: "threemf.rs read, silent",
        short: "the node hierarchy",
    },
];

// --------------------------------------------------------------- model side

const MODEL_ROWS: &[Row] = &[
    Row {
        code: "",
        kind: Kind::TextureCoordinates,
        what: "texture coordinates",
        why: "a mesh is positions, triangles, corner normals and parts; there is no uv field to put them in",
        emitted_by: "model.rs Mesh, silent",
        short: "texture coordinates",
    },
    Row {
        code: "",
        kind: Kind::Materials,
        what: "materials, textures and the images behind them",
        why: "nothing in the model describes a surface",
        emitted_by: "model.rs Mesh, silent",
        short: "materials",
    },
    Row {
        code: "",
        kind: Kind::VertexAttributes,
        what: "vertex colours",
        why: "colour is not a field, so a coloured mesh arrives grey",
        emitted_by: "model.rs Mesh, silent",
        short: "vertex colours",
    },
    Row {
        code: "",
        kind: Kind::Skinning,
        what: "skinning: joints, weights and the shape a pose would give",
        why: "the model is one static set of triangles",
        emitted_by: "model.rs Mesh, silent",
        short: "skinning",
    },
    Row {
        code: "",
        kind: Kind::Animation,
        what: "animation and morph targets",
        why: "nothing in the model moves",
        emitted_by: "model.rs Mesh, silent",
        short: "animation",
    },
    Row {
        code: "convention",
        kind: Kind::UnitsAndUpAxis,
        what: "the meaning of the numbers when the input states units or an up axis and the target cannot",
        why: "units and up axis are recorded and reported, never applied: the numbers are written unchanged. A convention the input did not state is an assumption the target forces, announced as convention.assumed and counted nowhere: nothing was lost, a value was adopted",
        emitted_by: "model.rs writer_convention_note",
        short: "units and up axis",
    },
];

// --------------------------------------------------------------- write side

const WRITE_STL_BINARY: &[Row] = &[
    Row {
        code: "stl.part_names",
        kind: Kind::PartNames,
        what: "part names, and where one part ended and the next began",
        why: "binary STL is one flat triangle list behind an 80-byte header with no name field",
        emitted_by: "stl.rs write_binary",
        short: "part names",
    },
    Row {
        code: "stl.vertex_normals_averaged",
        kind: Kind::PerCornerNormalsAveraged,
        what: "the difference between the three corner normals of a triangle",
        why: "STL holds one normal per facet",
        emitted_by: "stl.rs write_binary",
        short: "per-corner normals",
    },
    Row {
        code: "stl.f32",
        kind: Kind::Precision,
        what: "coordinate precision beyond what f32 holds",
        why: "binary STL stores f32",
        emitted_by: "stl.rs write_binary",
        short: "precision",
    },
    Row {
        code: "",
        kind: Kind::UnreferencedVertices,
        what: "vertices that no triangle uses",
        why: "the writer walks triangles, so an unreferenced vertex is never written",
        emitted_by: "stl.rs write_binary, silent",
        short: "unreferenced vertices",
    },
];

/// The ASCII writer is in the tree but on no path: the dispatcher always
/// writes binary. Its only difference from the binary rows is that a part name
/// survives, as the name of a solid.
const WRITE_STL_ASCII: &[Row] = &[
    Row {
        code: "stl.vertex_normals_averaged",
        kind: Kind::PerCornerNormalsAveraged,
        what: "the difference between the three corner normals of a triangle",
        why: "STL holds one normal per facet",
        emitted_by: "stl.rs write_ascii",
        short: "per-corner normals",
    },
    Row {
        code: "",
        kind: Kind::UnreferencedVertices,
        what: "vertices that no triangle uses",
        why: "the writer walks triangles, so an unreferenced vertex is never written",
        emitted_by: "stl.rs write_ascii, silent",
        short: "unreferenced vertices",
    },
];

const WRITE_OBJ: &[Row] = &[Row {
    code: "",
    kind: Kind::PartNameCharacters,
    what: "the characters in a part name that are whitespace or control characters",
    why: "an OBJ name is one token, so those characters become '_'",
    emitted_by: "obj.rs write, silent",
    short: "part name characters",
}];

const WRITE_GLTF: &[Row] = &[
    Row {
        code: "gltf.f32",
        kind: Kind::Precision,
        what: "coordinate precision beyond what f32 holds",
        why: "glTF stores f32",
        emitted_by: "gltf.rs build",
        short: "precision",
    },
    Row {
        code: "",
        kind: Kind::UnreferencedVertices,
        what: "vertices that no triangle uses",
        why: "only referenced corners are written",
        emitted_by: "gltf.rs build, silent",
        short: "unreferenced vertices",
    },
];

const WRITE_PLY: &[Row] = &[
    Row {
        code: "ply.part_names",
        kind: Kind::PartNames,
        what: "part names, and where one part ended and the next began",
        why: "PLY has no field for a name",
        emitted_by: "ply.rs write_binary",
        short: "part names",
    },
    Row {
        code: "ply.f32",
        kind: Kind::Precision,
        what: "coordinate precision beyond what f32 holds",
        why: "binary PLY stores f32",
        emitted_by: "ply.rs write_binary",
        short: "precision",
    },
    Row {
        code: "",
        kind: Kind::UnreferencedVertices,
        what: "vertices that no triangle uses",
        why: "the writer walks triangles, so an unreferenced vertex is never written",
        emitted_by: "ply.rs write_binary, silent",
        short: "unreferenced vertices",
    },
];

const WRITE_3MF: &[Row] = &[
    Row {
        code: "threemf.normals",
        kind: Kind::NormalsNotStored,
        what: "the corner normals",
        why: "3MF stores geometry and no normals, so a reader recomputes them from the winding",
        emitted_by: "threemf.rs write",
        short: "normals not stored",
    },
    Row {
        code: "threemf.unit_declared",
        kind: Kind::UnitsAndUpAxis,
        what: "the unit the output has to declare when the mesh states none",
        why: "3MF requires a unit and defaults to millimetres, so the writer has to name one",
        emitted_by: "threemf.rs write",
        short: "units and up axis",
    },
    Row {
        code: "",
        kind: Kind::UnreferencedVertices,
        what: "vertices that no triangle uses",
        why: "the writer walks triangles, so an unreferenced vertex is never written",
        emitted_by: "threemf.rs write, silent",
        short: "unreferenced vertices",
    },
];

// ------------------------------------------------------------------ queries

/// The formats a file with this extension can arrive as. STL is two: the
/// reader decides between binary and ASCII by looking at the bytes.
pub fn read_formats(ext: &str) -> &'static [Format] {
    match ext {
        "stl" => &[Format::StlBinary, Format::StlAscii],
        "obj" => &[Format::Obj],
        "gltf" => &[Format::Gltf],
        "glb" => &[Format::Glb],
        "ply" => &[Format::Ply],
        "3mf" => &[Format::ThreeMf],
        _ => &[],
    }
}

/// The format an output extension is written as.
pub fn write_format(ext: &str) -> Option<Format> {
    match ext {
        "stl" => Some(Format::StlBinary),
        "obj" => Some(Format::Obj),
        "gltf" => Some(Format::Gltf),
        "glb" => Some(Format::Glb),
        "ply" => Some(Format::Ply),
        "3mf" => Some(Format::ThreeMf),
        _ => None,
    }
}

fn read_rows(f: Format) -> &'static [Row] {
    match f {
        Format::StlBinary => READ_STL_BINARY,
        Format::StlAscii => READ_STL_ASCII,
        Format::Obj => READ_OBJ,
        Format::Gltf | Format::Glb => READ_GLTF,
        Format::Ply => READ_PLY,
        Format::ThreeMf => READ_3MF,
    }
}

fn write_rows(f: Format) -> &'static [Row] {
    match f {
        Format::StlBinary => WRITE_STL_BINARY,
        Format::StlAscii => WRITE_STL_ASCII,
        Format::Obj => WRITE_OBJ,
        Format::Gltf | Format::Glb => WRITE_GLTF,
        Format::Ply => WRITE_PLY,
        Format::ThreeMf => WRITE_3MF,
    }
}

/// Every row for one pair of extensions, read side first, then the model, then
/// the write side.
pub fn rows(from_ext: &str, to_ext: &str) -> Vec<(Side, &'static Row)> {
    let mut out: Vec<(Side, &'static Row)> = Vec::new();
    for f in read_formats(from_ext) {
        for r in read_rows(*f) {
            out.push((Side::Read, r));
        }
    }
    for r in MODEL_ROWS {
        out.push((Side::Model, r));
    }
    if let Some(f) = write_format(to_ext) {
        for r in write_rows(f) {
            out.push((Side::Write, r));
        }
    }
    out
}

/// The pairs the program offers: every mesh extension into every other one.
pub fn pairs() -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for from in EXTS {
        for to in EXTS {
            if from != to {
                out.push((*from, *to));
            }
        }
    }
    out
}

/// Every row of every pair, for the checks that walk the whole table.
pub fn all_rows() -> Vec<(Side, &'static Row)> {
    let mut out = Vec::new();
    for (from, to) in pairs() {
        out.extend(rows(from, to));
    }
    out
}

/// One line per row, for a caller that prints the table. Silent drops are
/// marked, since they are the ones the program does not otherwise mention.
pub fn lines(from_ext: &str, to_ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (side, row) in rows(from_ext, to_ext) {
        let mark = if row.is_silent() { "silent" } else { row.code };
        out.push(format!("{} -> {}  {:<5}  {:<28}  {}", from_ext, to_ext, side.name(), mark, row.what));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file a loss row can point at, one entry per codec: the file name a
    /// row writes in `emitted_by`, and its text. This is where a new codec
    /// registers, and adding one without adding its path here fails the table
    /// rather than passing it, because a row whose code the test cannot read is
    /// a row nobody checked.
    const CODEC_SOURCES: &[(&str, &str)] = &[
        ("model.rs", include_str!("model.rs")),
        ("obj.rs", include_str!("obj.rs")),
        ("stl.rs", include_str!("stl.rs")),
        ("gltf.rs", include_str!("gltf.rs")),
        ("ply.rs", include_str!("ply.rs")),
        ("threemf.rs", include_str!("../../../sigha-formats/src/threemf.rs")),
    ];

    fn announced_somewhere(kind: Kind) -> bool {
        all_rows().iter().any(|(_, r)| r.kind == kind && !r.is_silent())
    }

    #[test]
    fn every_announced_row_names_a_note_the_readers_or_writers_emit() {
        for (side, row) in all_rows() {
            if row.is_silent() {
                continue;
            }
            let quoted = format!("\"{}\"", row.code);
            assert!(
                CODEC_SOURCES.iter().any(|(_, s)| s.contains(&quoted)),
                "{} row '{}' names a note code no reader or writer emits",
                side.name(),
                row.code
            );
        }
    }

    #[test]
    fn every_kind_has_a_row_and_a_unique_name() {
        for k in Kind::ALL {
            assert!(
                all_rows().iter().any(|(_, r)| r.kind == *k),
                "kind '{}' has no row in the table",
                k.id()
            );
            assert_eq!(
                Kind::ALL.iter().filter(|o| o.id() == k.id()).count(),
                1,
                "kind id '{}' is used twice",
                k.id()
            );
        }
    }

    #[test]
    fn the_kinds_nothing_announces_are_the_ones_written_down() {
        for k in Kind::ALL {
            let quiet = !announced_somewhere(*k);
            let listed = SILENT_KINDS.iter().any(|(s, _)| s == k);
            assert_eq!(
                quiet,
                listed,
                "kind '{}' is {} announced but {} in SILENT_KINDS",
                k.id(),
                if quiet { "not" } else { "" },
                if listed { "listed" } else { "not listed" }
            );
        }
        for (k, why) in SILENT_KINDS {
            assert!(!why.is_empty(), "kind '{}' is silent with no reason given", k.id());
        }
    }

    #[test]
    fn every_pair_has_rows() {
        for (from, to) in pairs() {
            assert!(!rows(from, to).is_empty(), "{from} -> {to} has no rows");
        }
    }

    #[test]
    fn obj_is_the_target_that_loses_least() {
        let writing: Vec<&Row> = rows("gltf", "obj").into_iter().filter(|(s, _)| *s == Side::Write).map(|(_, r)| r).collect();
        assert_eq!(writing.len(), 1, "writing OBJ loses only the characters in a part name");
        assert!(writing.iter().all(|r| r.is_silent()), "and nothing announces it");
    }

    #[test]
    fn stl_output_is_binary_only_so_its_part_names_are_lost() {
        let writing: Vec<&Row> = rows("obj", "stl").into_iter().filter(|(s, _)| *s == Side::Write).map(|(_, r)| r).collect();
        assert!(
            writing.iter().any(|r| r.what.contains("part names")),
            "the dispatcher writes binary STL, so names do not survive"
        );
    }

    #[test]
    fn the_class_table_matches_what_the_kinds_name() {
        let mut seen: Vec<(Class, usize)> = Vec::new();
        for k in Kind::ALL {
            let c = k.class();
            assert!(
                Class::ALL.contains(&c),
                "kind '{}' names a class that is not in Class::ALL",
                k.id()
            );
            match seen.iter_mut().find(|(s, _)| *s == c) {
                Some((_, n)) => *n += 1,
                None => seen.push((c, 1)),
            }
        }
        assert_eq!(
            seen.len(),
            CLASS_COUNTS.len(),
            "the kinds reach a different number of classes than the table lists"
        );
        for (c, n) in CLASS_COUNTS {
            let got = seen.iter().find(|(s, _)| s == c).map(|(_, n)| *n).unwrap_or(0);
            assert_eq!(
                got, *n,
                "class '{}' has {} kinds in the table and {} in the kinds",
                c.id(),
                n,
                got
            );
        }
    }

    #[test]
    fn every_class_has_a_unique_name() {
        for c in Class::ALL {
            assert_eq!(
                Class::ALL.iter().filter(|o| o.id() == c.id()).count(),
                1,
                "class id '{}' is used twice",
                c.id()
            );
        }
    }

    #[test]
    fn every_row_says_which_file_emits_it() {
        for (side, row) in all_rows() {
            let file = row.emitted_by.split(' ').next().unwrap_or("");
            assert!(
                CODEC_SOURCES.iter().any(|(name, _)| *name == file),
                "{} row '{}' says it is emitted by '{}', which is not one of the mesh sources",
                side.name(),
                row.code,
                row.emitted_by
            );
        }
    }

    /// Both directions of the substitution list: every code in it is a literal
    /// some reader or writer emits, and no code in it is a row. A code that
    /// moves from one side to the other without the list moving fails here.
    #[test]
    fn the_substitution_codes_are_emitted_and_are_not_rows() {
        let row_codes: Vec<&'static str> = all_rows().iter().map(|(_, r)| r.code).filter(|c| !c.is_empty()).collect();
        for code in SUBSTITUTION_CODES {
            let quoted = format!("\"{}\"", code);
            assert!(
                CODEC_SOURCES.iter().any(|(_, s)| s.contains(&quoted)),
                "substitution '{code}' is written down but no reader or writer emits it"
            );
            assert!(
                !row_codes.contains(code),
                "substitution '{code}' is also a row, so it is one or the other"
            );
        }
    }
}
