//! PLY: the polygon file format, in its three encodings.
//!
//! The header says which encoding the body is in and what each element holds,
//! so this reader is driven by the header rather than by a fixed layout: a
//! vertex can carry x, y, z, normals, colours and texture coordinates in any
//! order, and a face is a list of any length. Everything the model has no field
//! for is counted and announced through the loss table.

use sigha_base::buf::Reader;
use crate::mesh::loss::Kind;
use crate::mesh::*;

fn mal(location: impl Into<String>, message: impl Into<String>) -> Error {
    Error::malformed("PLY", location, message)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Ty {
    fn named(s: &str) -> Option<Ty> {
        Some(match s {
            "char" | "int8" => Ty::I8,
            "uchar" | "uint8" => Ty::U8,
            "short" | "int16" => Ty::I16,
            "ushort" | "uint16" => Ty::U16,
            "int" | "int32" => Ty::I32,
            "uint" | "uint32" => Ty::U32,
            "float" | "float32" => Ty::F32,
            "double" | "float64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 => 1,
            Ty::I16 | Ty::U16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 => 8,
        }
    }
    /// One value from exactly its own bytes. None when `b` is shorter than the
    /// type, which the caller has already ruled out; it is still a refusal and
    /// not an index panic.
    fn value(self, b: &[u8], big_endian: bool) -> Option<f64> {
        let mut r = Reader::new(b);
        let v = match (self, big_endian) {
            (Ty::I8, _) => f64::from(r.read_i8().ok()?),
            (Ty::U8, _) => f64::from(r.read_u8().ok()?),
            (Ty::I16, true) => f64::from(r.read_be_i16().ok()?),
            (Ty::I16, false) => f64::from(r.read_le_i16().ok()?),
            (Ty::U16, true) => f64::from(r.read_be_u16().ok()?),
            (Ty::U16, false) => f64::from(r.read_le_u16().ok()?),
            (Ty::I32, true) => f64::from(r.read_be_i32().ok()?),
            (Ty::I32, false) => f64::from(r.read_le_i32().ok()?),
            (Ty::U32, true) => f64::from(r.read_be_u32().ok()?),
            (Ty::U32, false) => f64::from(r.read_le_u32().ok()?),
            (Ty::F32, true) => f64::from(f32::from_bits(r.read_be_u32().ok()?)),
            (Ty::F32, false) => f64::from(f32::from_bits(r.read_le_u32().ok()?)),
            (Ty::F64, true) => f64::from_bits(r.read_be_u64().ok()?),
            (Ty::F64, false) => f64::from_bits(r.read_le_u64().ok()?),
        };
        Some(v)
    }
}

#[derive(Clone, Debug)]
enum Prop {
    One { name: String, ty: Ty },
    List { name: String, count: Ty, item: Ty },
}

#[derive(Clone, Debug)]
struct Element {
    name: String,
    count: usize,
    props: Vec<Prop>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ascii,
    Little,
    Big,
}

/// The header, and the offset of the first byte of the body.
// nl comes from position() on rest, and lines holds at least the "ply" line checked above,
// so every slice end here is one the search already proved.
#[allow(clippy::indexing_slicing)]
fn header(bytes: &[u8]) -> Result<(Encoding, Vec<Element>, usize), Error> {
    let mut at = 0usize;
    let mut lines: Vec<String> = vec![];
    loop {
        let rest = bytes.get(at..).ok_or_else(|| mal("header", "file ends before end_header"))?;
        let nl = rest.iter().position(|b| *b == b'\n').ok_or_else(|| mal("header", "no end_header before end of file"))?;
        let mut line = rest.get(..nl).unwrap_or(&[]);
        if let Some(stripped) = line.strip_suffix(b"\r") {
            line = stripped;
        }
        let text = std::str::from_utf8(line).map_err(|_| mal("header", "the header is not text"))?;
        at += nl + 1;
        if text.trim() == "end_header" {
            break;
        }
        lines.push(text.to_string());
        if lines.len() > 4096 {
            sigha_base::law!(limits, unclassified);
            return Err(mal("header", "the header is longer than any PLY header"));
        }
    }
    if lines.first().map(|l| l.trim()) != Some("ply") {
        return Err(mal("header", "the first line is not ply"));
    }
    let mut encoding: Option<Encoding> = None;
    let mut els: Vec<Element> = vec![];
    for line in lines.iter().skip(1) {
        let toks: Vec<&str> = line.split_whitespace().collect();
        match toks.as_slice() {
            ["comment", ..] | ["obj_info", ..] | [] => {}
            ["format", enc, version] => {
                if *version != "1.0" {
                    return Err(mal("header", format!("format version {} is not 1.0", version)));
                }
                encoding = Some(match *enc {
                    "ascii" => Encoding::Ascii,
                    "binary_little_endian" => Encoding::Little,
                    "binary_big_endian" => Encoding::Big,
                    other => return Err(mal("header", format!("unknown encoding {}", other))),
                });
            }
            ["element", name, count] => {
                let count: usize = count.parse().map_err(|_| mal("header", format!("element {} has a count that is not a number", name)))?;
                els.push(Element { name: (*name).to_string(), count, props: vec![] });
            }
            ["property", "list", count, item, name] => {
                let el = els.last_mut().ok_or_else(|| mal("header", "a property comes before any element"))?;
                let count = Ty::named(count).ok_or_else(|| mal("header", format!("unknown property type {}", count)))?;
                let item = Ty::named(item).ok_or_else(|| mal("header", format!("unknown property type {}", item)))?;
                el.props.push(Prop::List { name: (*name).to_string(), count, item });
            }
            ["property", ty, name] => {
                let el = els.last_mut().ok_or_else(|| mal("header", "a property comes before any element"))?;
                let ty = Ty::named(ty).ok_or_else(|| mal("header", format!("unknown property type {}", ty)))?;
                el.props.push(Prop::One { name: (*name).to_string(), ty });
            }
            _ => return Err(mal("header", format!("unexpected header line: {}", line.trim()))),
        }
    }
    let encoding = encoding.ok_or_else(|| mal("header", "no format line"))?;
    // A row with no properties holds no bytes, so its count could be any number
    // at no cost in the file while the reader loops, and allocates, that many
    // times. Refuse it here, before anything is read.
    if let Some(el) = els.iter().find(|e| e.props.is_empty() && e.count > 0) {
        return Err(mal(
            "header",
            format!("element {} declares {} rows and no properties", el.name, el.count),
        ));
    }
    Ok((encoding, els, at))
}

struct Body<'a> {
    text: Option<std::str::SplitWhitespace<'a>>,
    bin: &'a [u8],
    at: usize,
    big_endian: bool,
}

impl Body<'_> {
    fn number(&mut self, ty: Ty, what: &str) -> Result<f64, Error> {
        match self.text.as_mut() {
            Some(t) => {
                let tok = t.next().ok_or_else(|| mal(what, "the file ends before the data does"))?;
                tok.parse::<f64>().map_err(|_| mal(what, format!("{} is not a number", tok)))
            }
            None => {
                sigha_base::law!(limits, unclassified);
                let end = self.at.checked_add(ty.size()).ok_or_else(|| mal(what, "offset overflow"))?;
                let b = self.bin.get(self.at..end).ok_or_else(|| mal(what, "the file ends before the data does"))?;
                self.at = end;
                ty.value(b, self.big_endian).ok_or_else(|| mal(what, "the file ends before the data does"))
            }
        }
    }
    fn index(&mut self, ty: Ty, what: &str) -> Result<usize, Error> {
        let v = self.number(ty, what)?;
        if !(v >= 0.0) || v.fract() != 0.0 || v > 4_294_967_295.0 {
            sigha_base::law!(limits, unclassified);
            return Err(mal(what, format!("{} is not an index", v)));
        }
        Ok(v as usize)
    }
}

#[allow(clippy::indexing_slicing)]
pub fn read(bytes: &[u8]) -> Result<(Mesh, Report), Error> {
    let (encoding, els, body_at) = header(bytes)?;
    let mut body = match encoding {
        Encoding::Ascii => {
            let text = std::str::from_utf8(bytes.get(body_at..).unwrap_or(&[])).map_err(|_| mal("body", "an ascii body is not text"))?;
            Body { text: Some(text.split_whitespace()), bin: &[], at: 0, big_endian: false }
        }
        Encoding::Little => Body { text: None, bin: bytes.get(body_at..).unwrap_or(&[]), at: 0, big_endian: false },
        Encoding::Big => Body { text: None, bin: bytes.get(body_at..).unwrap_or(&[]), at: 0, big_endian: true },
    };
    let mut mesh = Mesh::new(Convention::of(Format::Ply));
    let mut report = Report::new(mesh.convention);
    let mut normals: Vec<Vec3> = vec![];
    let mut normal_vertices = 0usize;
    let mut uv_vertices = 0usize;
    let mut colour_vertices = 0usize;
    let mut unknown: Vec<String> = vec![];
    let mut ngons = 0usize;
    let mut skipped: Vec<(String, usize)> = vec![];
    for el in &els {
        match el.name.as_str() {
            "vertex" => {
                for _ in 0..el.count {
                    let mut p = [0.0f64; 3];
                    let mut n = [0.0f64; 3];
                    let mut have_n = 0usize;
                    let mut have_uv = false;
                    let mut have_colour = false;
                    for pr in &el.props {
                        match pr {
                            Prop::One { name, ty } => {
                                let v = body.number(*ty, "vertex")?;
                                match name.as_str() {
                                    "x" => p[0] = v,
                                    "y" => p[1] = v,
                                    "z" => p[2] = v,
                                    "nx" => {
                                        n[0] = v;
                                        have_n += 1;
                                    }
                                    "ny" => {
                                        n[1] = v;
                                        have_n += 1;
                                    }
                                    "nz" => {
                                        n[2] = v;
                                        have_n += 1;
                                    }
                                    "s" | "t" | "u" | "v" | "texture_u" | "texture_v" => have_uv = true,
                                    "red" | "green" | "blue" | "alpha" => have_colour = true,
                                    "diffuse_red" | "diffuse_green" | "diffuse_blue" | "diffuse_alpha" => have_colour = true,
                                    _ => {
                                        if !unknown.contains(name) {
                                            unknown.push(name.clone());
                                        }
                                    }
                                }
                            }
                            Prop::List { count, item, .. } => {
                                let k = body.index(*count, "vertex")?;
                                for _ in 0..k {
                                    body.number(*item, "vertex")?;
                                }
                            }
                        }
                    }
                    mesh.positions.push(p);
                    normals.push(n);
                    if have_n == 3 {
                        normal_vertices += 1;
                    }
                    if have_uv {
                        uv_vertices += 1;
                    }
                    if have_colour {
                        colour_vertices += 1;
                    }
                }
            }
            "face" => {
                for _ in 0..el.count {
                    let mut idx: Vec<usize> = vec![];
                    let mut took_list = false;
                    for pr in &el.props {
                        match pr {
                            Prop::List { name, count, item } => {
                                let k = body.index(*count, "face")?;
                                let named = name == "vertex_indices" || name == "vertex_index";
                                let mut vals: Vec<usize> = Vec::with_capacity(k.min(1024));
                                for _ in 0..k {
                                    let v = body.index(*item, "face")?;
                                    if named || !took_list {
                                        vals.push(v);
                                    }
                                }
                                if named || !took_list {
                                    idx = vals;
                                    took_list = true;
                                }
                            }
                            Prop::One { ty, .. } => {
                                body.number(*ty, "face")?;
                            }
                        }
                    }
                    if idx.len() < 3 {
                        return Err(mal("face", "a face has fewer than three corners"));
                    }
                    if idx.len() > 3 {
                        ngons += 1;
                    }
                    for v in &idx {
                        if *v >= mesh.positions.len() {
                            return Err(mal("face", format!("corner {} is past the {} vertices the file declares", v, mesh.positions.len())));
                        }
                    }
                    for k in 1..idx.len() - 1 {
                        mesh.triangles.push([idx[0] as u32, idx[k] as u32, idx[k + 1] as u32]);
                    }
                }
            }
            other => {
                for _ in 0..el.count {
                    for pr in &el.props {
                        match pr {
                            Prop::One { ty, .. } => {
                                body.number(*ty, other)?;
                            }
                            Prop::List { count, item, .. } => {
                                let k = body.index(*count, other)?;
                                for _ in 0..k {
                                    body.number(*item, other)?;
                                }
                            }
                        }
                    }
                }
                skipped.push((other.to_string(), el.count));
            }
        }
    }

    if ngons > 0 {
        report.loss(
            "ply.polygons",
            Kind::PolygonsTriangulated,
            ngons,
            "faces with more than three corners were fan-triangulated assuming they are convex".into(),
        );
    }
    if uv_vertices > 0 {
        report.loss(
            "ply.texcoords",
            Kind::TextureCoordinates,
            uv_vertices,
            format!("{} vertex texture coordinate pairs parsed and dropped", uv_vertices),
        );
    }
    let attributes = unknown.len() + usize::from(colour_vertices > 0);
    if attributes > 0 {
        let mut named: Vec<&str> = vec![];
        if colour_vertices > 0 {
            named.push("colour");
        }
        for u in &unknown {
            named.push(u.as_str());
        }
        report.loss(
            "ply.attributes",
            Kind::VertexAttributes,
            attributes,
            format!("vertex attributes ignored: {}", named.join(", ")),
        );
    }
    for (name, count) in &skipped {
        if name == "edge" || name == "edges" {
            report.loss(
                "ply.edges",
                Kind::LineAndPointElements,
                *count,
                format!("{} edge elements skipped, because they are not triangles", count),
            );
        }
    }
    let extra: Vec<String> = skipped
        .iter()
        .filter(|(n, _)| n != "edge" && n != "edges")
        .map(|(n, c)| format!("{} x{}", n, c))
        .collect();
    if !extra.is_empty() {
        report.loss(
            "ply.elements_skipped",
            Kind::ExtensionData,
            extra.len(),
            format!("elements the model has no field for, skipped: {}", extra.join(", ")),
        );
    }

    if mesh.triangles.is_empty() {
        return Err(Error::unsupported(
            "PLY has no faces",
            format!("{} vertices were read and no face was; the model is triangles and a point set has none to convert", mesh.positions.len()),
        ));
    }

    if normal_vertices == mesh.positions.len() && !normals.is_empty() {
        let corner: Vec<[Vec3; 3]> = mesh
            .triangles
            .iter()
            .map(|t| [normals[t[0] as usize], normals[t[1] as usize], normals[t[2] as usize]])
            .collect();
        mesh.corner_normals = Some(corner);
    } else {
        let mut computed = 0usize;
        let corner: Vec<[Vec3; 3]> = (0..mesh.triangles.len())
            .map(|t| {
                computed += 1;
                let n = mesh.winding_normal(t).unwrap_or([0.0; 3]);
                [n, n, n]
            })
            .collect();
        mesh.corner_normals = Some(corner);
        report.note(
            "ply.normals_computed",
            format!("input had no per-vertex normals; {} facet normals computed from counter-clockwise winding", computed),
        );
    }
    finish(mesh, report, "PLY")
}

#[allow(clippy::indexing_slicing)]
pub fn write_binary(mesh: &Mesh) -> Result<Written, Error> {
    mesh.validate("PLY")?;
    let mut report = Report::new(Convention::of(Format::Ply));
    writer_convention_note(&mut report, mesh.convention, Format::Ply);
    // Parts without a name have no name to lose; the model decides which those
    // are, so both writers read one predicate rather than keeping a copy each.
    let named_parts = mesh.named_parts();
    if named_parts > 0 {
        report.loss(
            "ply.part_names",
            Kind::PartNames,
            named_parts,
            format!(
                "PLY has no field for a part name, so the {} part name(s) were dropped and the triangles are written as one list",
                named_parts
            ),
        );
    }
    let per_corner = mesh.corner_normals.is_some();
    let vertices = if per_corner { mesh.triangles.len() * 3 } else { mesh.positions.len() };
    let mut out: Vec<u8> = Vec::with_capacity(200 + vertices * 24 + mesh.triangles.len() * 13);
    out.extend_from_slice(b"ply\nformat binary_little_endian 1.0\ncomment written by mesh_convert\n");
    out.extend_from_slice(format!("element vertex {}\n", vertices).as_bytes());
    out.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    if per_corner {
        out.extend_from_slice(b"property float nx\nproperty float ny\nproperty float nz\n");
    }
    out.extend_from_slice(format!("element face {}\n", mesh.triangles.len()).as_bytes());
    out.extend_from_slice(b"property list uchar int vertex_indices\nend_header\n");
    let mut floats = 0usize;
    let mut put = |v: f64, out: &mut Vec<u8>| {
        out.extend_from_slice(&(v as f32).to_le_bytes());
        floats += 1;
    };
    if per_corner {
        let normals = mesh.corner_normals.as_ref();
        for t in 0..mesh.triangles.len() {
            let c = mesh.corners(t);
            let n = match normals {
                Some(n) => n[t],
                None => [[0.0; 3]; 3],
            };
            for k in 0..3 {
                for &v in &c[k] {
                    put(v, &mut out);
                }
                for &v in &n[k] {
                    put(v, &mut out);
                }
            }
        }
        for t in 0..mesh.triangles.len() {
            out.push(3);
            for k in 0..3 {
                out.extend_from_slice(&((t * 3 + k) as i32).to_le_bytes());
            }
        }
    } else {
        for p in &mesh.positions {
            for &v in p {
                put(v, &mut out);
            }
        }
        for t in &mesh.triangles {
            out.push(3);
            for &i in t {
                out.extend_from_slice(&(i as i32).to_le_bytes());
            }
        }
    }
    report.loss(
        "ply.f32",
        Kind::Precision,
        floats,
        "binary PLY stores f32; coordinates were rounded to f32 (relative error about 6e-8)".into(),
    );
    Ok(Written { bytes: out, report })
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used)]
#[cfg(test)]
mod tests {
    use super::*;

    const TRIANGLE: &str = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";

    fn binary(header: &str, vertices: &[[f32; 3]], faces: &[[i32; 3]], big_endian: bool) -> Vec<u8> {
        let mut out = header.as_bytes().to_vec();
        for v in vertices {
            for x in v {
                if big_endian {
                    out.extend_from_slice(&x.to_be_bytes());
                } else {
                    out.extend_from_slice(&x.to_le_bytes());
                }
            }
        }
        for f in faces {
            out.push(3);
            for i in f {
                if big_endian {
                    out.extend_from_slice(&i.to_be_bytes());
                } else {
                    out.extend_from_slice(&i.to_le_bytes());
                }
            }
        }
        out
    }

    const BINARY_HEADER: &str = "ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
    const BIG_HEADER: &str = "ply\nformat binary_big_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";

    const VERTS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    const FACES: [[i32; 3]; 1] = [[0, 1, 2]];

    #[test]
    fn an_ascii_file_reads() {
        let (mesh, _) = read(TRIANGLE.as_bytes()).expect("a three-vertex ascii triangle must read");
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.positions.get(2), Some(&[0.0, 1.0, 0.0]));
    }

    #[test]
    fn a_binary_little_endian_file_reads() {
        let bytes = binary(BINARY_HEADER, &VERTS, &FACES, false);
        let (mesh, _) = read(&bytes).expect("a little-endian binary triangle must read");
        assert_eq!(mesh.positions.get(2), Some(&[0.0, 2.0, 0.0]));
        assert_eq!(mesh.triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn a_binary_big_endian_file_reads() {
        let bytes = binary(BIG_HEADER, &VERTS, &FACES, true);
        let (mesh, _) = read(&bytes).expect("a big-endian binary triangle must read");
        assert_eq!(mesh.positions.get(2), Some(&[0.0, 2.0, 0.0]));
        assert_eq!(mesh.triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn a_quad_is_triangulated_and_announced() {
        let text = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n4 0 1 2 3\n";
        let (mesh, report) = read(text.as_bytes()).expect("a quad must read");
        assert_eq!(mesh.triangles.len(), 2, "a quad becomes two triangles");
        assert_eq!(report.lost(Kind::PolygonsTriangulated), Some(1));
    }

    #[test]
    fn colours_and_texture_coordinates_are_announced_and_dropped() {
        let text = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty float s\nproperty float t\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 255 0 0 0.5 0.5\n1 0 0 0 255 0 0.5 0.5\n0 1 0 0 0 255 0.5 0.5\n3 0 1 2\n";
        let (mesh, report) = read(text.as_bytes()).expect("a coloured triangle must read");
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(report.lost(Kind::VertexAttributes), Some(1), "one vertex attribute was not carried: colour");
        assert_eq!(report.lost(Kind::TextureCoordinates), Some(3), "and three carried texture coordinates");
    }

    #[test]
    fn an_edge_element_is_skipped_and_announced() {
        let text = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nelement edge 1\nproperty int vertex1\nproperty int vertex2\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n0 1\n";
        let (mesh, report) = read(text.as_bytes()).expect("a triangle with one edge must read");
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(report.lost(Kind::LineAndPointElements), Some(1));
    }

    #[test]
    fn a_point_set_is_refused() {
        let text = "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n";
        assert!(read(text.as_bytes()).is_err(), "there is nothing in it to convert");
    }

    #[test]
    fn a_written_file_reads_back_with_its_normals() {
        let mut mesh = Mesh::new(Convention::of(Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.corner_normals = Some(vec![[[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]]]);
        let written = write_binary(&mesh).expect("a triangle must write");
        // The writer announces the rounding by note code and records no count:
        // precision is one of the kinds where "how many" is not a sentence, so
        // the report says precision was lost and not how many coordinates.
        assert!(written.report.has("ply.f32"), "the writer says the coordinates were rounded");
        assert_eq!(written.report.lost(Kind::Precision), None, "precision carries no count");
        let (back, _) = read(&written.bytes).expect("what we write must read");
        assert_eq!(back.triangles.len(), 1);
        assert_eq!(back.positions.get(1), Some(&[1.0, 0.0, 0.0]));
        let n = back.corner_normals.expect("normals survive a round trip");
        assert_eq!(n.first().and_then(|c| c.get(2)), Some(&[0.0, 0.0, 1.0]));
    }

    #[test]
    fn part_names_are_dropped_on_write_and_announced() {
        let mut mesh = Mesh::new(Convention::of(Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.parts = vec![Part { name: "lid".into(), first_triangle: 0, triangle_count: 1 }];
        let written = write_binary(&mesh).expect("a named part must write");
        assert_eq!(written.report.lost(Kind::PartNames), Some(1));
    }
}
