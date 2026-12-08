//! What every mesh conversion throws away, as data.
//!
//! One row per thing that does not survive a path, in three groups: what the
//! reader could not carry, what the mesh model has no field for, and what the
//! writer cannot express in the target format. A row names the note code that
//! announces the drop, or carries an empty code when the drop is silent.
//!
//! Rows cite the function that emits the note rather than a line number. The
//! line moves with every commit from every lane; the note code does not, it is
//! a literal inside that function, and `every_announced_row_names_a_note`
//! checks each one against the sources at test time.
//!
//! Substitutions are not rows. A file with no normals gets normals computed
//! from its winding, strips and fans become triangle lists with the winding
//! kept, and glTF corners that disagree force extra vertices: each of those is
//! announced by a note, none of them removes anything, so none of them is a
//! loss.

use super::model::Format;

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

/// One thing a conversion loses.
pub struct Row {
    /// The note code that announces this drop; empty when nothing announces it.
    pub code: &'static str,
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
pub const EXTS: &[&str] = &["stl", "obj", "gltf", "glb"];

// ---------------------------------------------------------------- read side

const READ_STL_BINARY: &[Row] = &[Row {
    code: "stl.attribute_bytes",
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
        what: "faces with more than three corners, as faces",
        why: "the model is triangles; n-gons are fan-triangulated assuming they are convex",
        emitted_by: "obj.rs read",
        short: "polygons triangulated",
    },
    Row {
        code: "obj.elements_skipped",
        what: "line, point and free-form elements",
        why: "the model is triangles; the faces in the same file are still converted",
        emitted_by: "obj.rs read",
        short: "line and point elements",
    },
    Row {
        code: "obj.vt",
        what: "texture coordinates",
        why: "the mesh model has no field for them",
        emitted_by: "obj.rs read",
        short: "texture coordinates",
    },
    Row {
        code: "obj.mtllib",
        what: "the material library the file names",
        why: "materials are not modelled",
        emitted_by: "obj.rs read",
        short: "materials",
    },
    Row {
        code: "obj.usemtl",
        what: "which material each face uses",
        why: "materials are not modelled",
        emitted_by: "obj.rs read",
        short: "materials",
    },
    Row {
        code: "obj.smoothing",
        what: "smoothing groups",
        why: "smoothing is a shading hint the model does not carry",
        emitted_by: "obj.rs read",
        short: "smoothing groups",
    },
    Row {
        code: "obj.maps",
        what: "texture map declarations (usemap, maplib)",
        why: "textures are not modelled",
        emitted_by: "obj.rs read",
        short: "texture map declarations",
    },
    Row {
        code: "",
        what: "whether a name came from an object line or a group line",
        why: "both become parts, so the distinction between an object and a group inside it is gone",
        emitted_by: "obj.rs read, silent",
        short: "the object/group distinction",
    },
    Row {
        code: "",
        what: "the normals of a face whose corners only some of which carry one",
        why: "a triangle keeps all three corner normals or none",
        emitted_by: "obj.rs read, silent",
        short: "normals of a face only partly given",
    },
];

const READ_GLTF: &[Row] = &[
    Row {
        code: "gltf.attributes",
        what: "texture coordinates, vertex colours and every other vertex attribute",
        why: "only POSITION and NORMAL are read",
        emitted_by: "gltf.rs read",
        short: "vertex attributes",
    },
    Row {
        code: "gltf.primitives_skipped",
        what: "points, lines, line loops and line strips",
        why: "the model is triangles",
        emitted_by: "gltf.rs read",
        short: "non-triangle primitives",
    },
    Row {
        code: "gltf.skins",
        what: "skinning: joints, weights and the shape a pose would give",
        why: "skins are ignored and the bind pose is kept",
        emitted_by: "gltf.rs read",
        short: "skinning",
    },
    Row {
        code: "gltf.animations",
        what: "animation",
        why: "nothing in the model moves",
        emitted_by: "gltf.rs read",
        short: "animation",
    },
    Row {
        code: "gltf.extension_ignored",
        what: "whatever a non-required extension adds",
        why: "an extension that is not required is ignored rather than guessed at",
        emitted_by: "gltf.rs read",
        short: "extension data",
    },
    Row {
        code: "gltf.materials",
        what: "materials, textures and images",
        why: "the reader takes the geometry and leaves the surfaces behind, so a textured model arrives plain",
        emitted_by: "gltf.rs read",
        short: "materials",
    },
    Row {
        code: "",
        what: "the node hierarchy and each node's transform",
        why: "transforms are baked into the vertices and the tree is flattened, so which part was a child of which is gone",
        emitted_by: "gltf.rs read, silent",
        short: "the node hierarchy",
    },
];

// --------------------------------------------------------------- model side

const MODEL_ROWS: &[Row] = &[
    Row {
        code: "",
        what: "texture coordinates",
        why: "a mesh is positions, triangles, corner normals and parts; there is no uv field to put them in",
        emitted_by: "model.rs Mesh, silent",
        short: "texture coordinates",
    },
    Row {
        code: "",
        what: "materials, textures and the images behind them",
        why: "nothing in the model describes a surface",
        emitted_by: "model.rs Mesh, silent",
        short: "materials",
    },
    Row {
        code: "",
        what: "vertex colours",
        why: "colour is not a field, so a coloured mesh arrives grey",
        emitted_by: "model.rs Mesh, silent",
        short: "vertex colours",
    },
    Row {
        code: "",
        what: "skinning, animation and morph targets",
        why: "the model is one static set of triangles",
        emitted_by: "model.rs Mesh, silent",
        short: "motion",
    },
    Row {
        code: "convention",
        what: "the meaning of the numbers when the two files disagree about units or up axis",
        why: "units and up axis are recorded and reported, never applied: the numbers are written unchanged",
        emitted_by: "model.rs finish",
        short: "units and up axis",
    },
];

// --------------------------------------------------------------- write side

const WRITE_STL_BINARY: &[Row] = &[
    Row {
        code: "stl.part_names",
        what: "part names, and where one part ended and the next began",
        why: "binary STL is one flat triangle list behind an 80-byte header with no name field",
        emitted_by: "stl.rs write_binary",
        short: "part names",
    },
    Row {
        code: "stl.vertex_normals_averaged",
        what: "the difference between the three corner normals of a triangle",
        why: "STL holds one normal per facet",
        emitted_by: "stl.rs write_binary",
        short: "per-corner normals",
    },
    Row {
        code: "stl.f32",
        what: "coordinate precision beyond what f32 holds",
        why: "binary STL stores f32",
        emitted_by: "stl.rs write_binary",
        short: "precision",
    },
    Row {
        code: "",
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
        what: "the difference between the three corner normals of a triangle",
        why: "STL holds one normal per facet",
        emitted_by: "stl.rs write_ascii",
        short: "per-corner normals",
    },
    Row {
        code: "stl.f32",
        what: "coordinate precision beyond what f32 holds",
        why: "STL stores f32",
        emitted_by: "stl.rs write_ascii",
        short: "precision",
    },
    Row {
        code: "",
        what: "vertices that no triangle uses",
        why: "the writer walks triangles, so an unreferenced vertex is never written",
        emitted_by: "stl.rs write_ascii, silent",
        short: "unreferenced vertices",
    },
];

const WRITE_OBJ: &[Row] = &[Row {
    code: "",
    what: "the characters in a part name that are whitespace or control characters",
    why: "an OBJ name is one token, so those characters become '_'",
    emitted_by: "obj.rs write, silent",
    short: "part name characters",
}];

const WRITE_GLTF: &[Row] = &[
    Row {
        code: "gltf.f32",
        what: "coordinate precision beyond what f32 holds",
        why: "glTF stores f32",
        emitted_by: "gltf.rs build",
        short: "precision",
    },
    Row {
        code: "",
        what: "vertices that no triangle uses",
        why: "only referenced corners are written",
        emitted_by: "gltf.rs build, silent",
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
        _ => None,
    }
}

fn read_rows(f: Format) -> &'static [Row] {
    match f {
        Format::StlBinary => READ_STL_BINARY,
        Format::StlAscii => READ_STL_ASCII,
        Format::Obj => READ_OBJ,
        Format::Gltf | Format::Glb => READ_GLTF,
    }
}

fn write_rows(f: Format) -> &'static [Row] {
    match f {
        Format::StlBinary => WRITE_STL_BINARY,
        Format::StlAscii => WRITE_STL_ASCII,
        Format::Obj => WRITE_OBJ,
        Format::Gltf | Format::Glb => WRITE_GLTF,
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

/// Every row of every pair, for a check that all the citations are real.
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

    const SOURCES: &[&str] = &[
        include_str!("model.rs"),
        include_str!("obj.rs"),
        include_str!("stl.rs"),
        include_str!("gltf.rs"),
    ];

    #[test]
    fn every_announced_row_names_a_note_the_readers_or_writers_emit() {
        for (side, row) in all_rows() {
            if row.is_silent() {
                continue;
            }
            let quoted = format!("\"{}\"", row.code);
            assert!(
                SOURCES.iter().any(|s| s.contains(&quoted)),
                "{} row '{}' names a note code no reader or writer emits",
                side.name(),
                row.code
            );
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
}
