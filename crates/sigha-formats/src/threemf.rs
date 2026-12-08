//! 3MF: a zip of OPC parts whose model part is XML.
//!
//! The reader opens the model part, takes the objects it defines, bakes the
//! build-item and component transforms into the vertices, and makes one part
//! per build item. The writer does the reverse, and gives every part its own
//! object with the part name in the name attribute, which is the one thing 3MF
//! carries that STL and PLY cannot.

use crate::opc::{self, Package};
use crate::xml::El;
use crate::Error;
use sigha_base::mesh::loss::Kind;
use sigha_base::mesh::{
    self, Convention, Format, Mesh, Part, Report, Units, UpAxis, Vec3,
};
use std::collections::HashMap;

/// The content type of the model part, which is what separates a 3MF from the
/// other packages that are the same container.
pub const MODEL_TYPE: &str = "application/vnd.ms-package.3dmanufacturing-3dmodel+xml";

/// The relationship type that names the start part of a 3MF package.
pub const MODEL_REL: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";

/// Where the model part sits when the content types cannot be read.
pub const MODEL_PART: &str = "3D/3dmodel.model";

fn bad(part: &str, message: impl Into<String>) -> Error {
    Error::Model { part: part.to_string(), message: message.into() }
}

fn mesh_bad(message: impl Into<String>) -> Error {
    Error::Model { part: MODEL_PART.to_string(), message: message.into() }
}

fn number(text: &str, what: &str) -> Result<f64, Error> {
    text.trim().parse::<f64>().map_err(|_| mesh_bad(format!("{} is not a number: {}", what, text)))
}

const IDENTITY: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// A 3MF transform, row major, written "m00 m01 m02 m10 m11 m12 m20 m21 m22
/// m30 m31 m32". A point is a row vector, so p' = p * M.
fn transform(text: Option<&str>, what: &str) -> Result<[f64; 12], Error> {
    let Some(text) = text else { return Ok(IDENTITY) };
    let mut m = IDENTITY;
    let mut n = 0usize;
    for tok in text.split_whitespace() {
        let v = number(tok, what)?;
        match n {
            0 => m[0] = v,
            1 => m[1] = v,
            2 => m[2] = v,
            3 => m[3] = v,
            4 => m[4] = v,
            5 => m[5] = v,
            6 => m[6] = v,
            7 => m[7] = v,
            8 => m[8] = v,
            9 => m[9] = v,
            10 => m[10] = v,
            11 => m[11] = v,
            _ => return Err(mesh_bad(format!("{} has more than twelve numbers", what))),
        }
        n += 1;
    }
    if n != 12 {
        return Err(mesh_bad(format!("{} has {} numbers and needs twelve", what, n)));
    }
    Ok(m)
}

fn apply(m: &[f64; 12], p: Vec3) -> Vec3 {
    [
        p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
        p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
        p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
    ]
}

/// `a` then `b`, for a row-vector matrix.
fn then(a: &[f64; 12], b: &[f64; 12]) -> [f64; 12] {
    [
        a[0] * b[0] + a[1] * b[3] + a[2] * b[6],
        a[0] * b[1] + a[1] * b[4] + a[2] * b[7],
        a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
        a[3] * b[0] + a[4] * b[3] + a[5] * b[6],
        a[3] * b[1] + a[4] * b[4] + a[5] * b[7],
        a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
        a[6] * b[0] + a[7] * b[3] + a[8] * b[6],
        a[6] * b[1] + a[7] * b[4] + a[8] * b[7],
        a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
        a[9] * b[0] + a[10] * b[3] + a[11] * b[6] + b[9],
        a[9] * b[1] + a[10] * b[4] + a[11] * b[7] + b[10],
        a[9] * b[2] + a[10] * b[5] + a[11] * b[8] + b[11],
    ]
}

struct Obj {
    id: u32,
    name: String,
    verts: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
    components: Vec<(u32, [f64; 12])>,
}

fn read_mesh(el: &El, what: &str) -> Result<(Vec<Vec3>, Vec<[u32; 3]>), Error> {
    let mut verts: Vec<Vec3> = vec![];
    let mut tris: Vec<[u32; 3]> = vec![];
    if let Some(vs) = el.child("vertices") {
        for v in vs.elements().filter(|e| e.local() == "vertex") {
            let x = number(v.attr("x").ok_or_else(|| mesh_bad(format!("{} has a vertex with no x", what)))?, "vertex x")?;
            let y = number(v.attr("y").ok_or_else(|| mesh_bad(format!("{} has a vertex with no y", what)))?, "vertex y")?;
            let z = number(v.attr("z").ok_or_else(|| mesh_bad(format!("{} has a vertex with no z", what)))?, "vertex z")?;
            verts.push([x, y, z]);
        }
    }
    if let Some(ts) = el.child("triangles") {
        for t in ts.elements().filter(|e| e.local() == "triangle") {
            let idx = |name: &str| -> Result<u32, Error> {
                let text = t.attr(name).ok_or_else(|| mesh_bad(format!("{} has a triangle with no {}", what, name)))?;
                let v = number(text, "triangle corner")?;
                if !(v >= 0.0) || v.fract() != 0.0 || v > 4_294_967_295.0 {
                    return Err(mesh_bad(format!("{} has a triangle corner that is not an index: {}", what, text)));
                }
                Ok(v as u32)
            };
            tris.push([idx("v1")?, idx("v2")?, idx("v3")?]);
        }
    }
    Ok((verts, tris))
}

fn flatten(objects: &[Obj], index: usize, m: &[f64; 12], depth: usize, out: &mut Mesh) -> Result<usize, Error> {
    if depth > 64 {
        return Err(mesh_bad("components nest deeper than 64, or the file is cyclic"));
    }
    let obj = objects.get(index).ok_or_else(|| mesh_bad("a build item names an object the file does not define"))?;
    let base = out.positions.len();
    for p in &obj.verts {
        out.positions.push(apply(m, *p));
    }
    let mut added = 0usize;
    for t in &obj.tris {
        let a = t[0] as usize;
        let b = t[1] as usize;
        let c = t[2] as usize;
        if a >= obj.verts.len() || b >= obj.verts.len() || c >= obj.verts.len() {
            return Err(mesh_bad(format!("object {} has a triangle that names a vertex it does not have", obj.id)));
        }
        out.triangles.push([(base + a) as u32, (base + b) as u32, (base + c) as u32]);
        added += 1;
    }
    for (id, child) in &obj.components {
        let at = objects
            .iter()
            .position(|o| o.id == *id)
            .ok_or_else(|| mesh_bad(format!("a component names object {} which the file does not define", id)))?;
        let combined = then(child, m);
        added += flatten(objects, at, &combined, depth + 1, out)?;
    }
    Ok(added)
}

pub fn read(bytes: &[u8]) -> Result<(Mesh, Report), Error> {
    let mut pkg = Package::open(bytes, opc::Limits::DOCUMENT)?;
    let names: Vec<String> = pkg.names().map(|n| n.to_string()).collect();
    let in_package = names.len();
    let types = pkg.content_types()?;
    let mut model_part: Option<String> = None;
    for n in &names {
        if types.of(n) == Some(MODEL_TYPE) {
            model_part = Some(n.clone());
            break;
        }
    }
    let model_part = match model_part {
        Some(p) => p,
        None => {
            if names.iter().any(|n| n.eq_ignore_ascii_case(MODEL_PART)) {
                MODEL_PART.to_string()
            } else {
                return Err(bad(
                    "package",
                    format!("none of the {} parts in this package is a 3MF model", in_package),
                ));
            }
        }
    };
    let root = pkg.xml(&model_part)?.ok_or_else(|| bad(&model_part, "the model part is empty"))?;
    if root.local() != "model" {
        return Err(bad(&model_part, format!("the model part starts with <{}>", root.local())));
    }
    if let Some(required) = root.attr("requiredextensions") {
        if !required.trim().is_empty() {
            return Err(bad(
                &model_part,
                format!("the model requires extensions this build does not implement: {}; the specification forbids processing it without them", required.trim()),
            ));
        }
    }
    let unit = root.attr("unit").unwrap_or("millimeter").to_string();
    let units = if unit == "meter" { Units::Metres } else { Units::Unspecified };
    let convention = Convention { units, up_axis: UpAxis::Unspecified, source: Format::ThreeMf };
    let mut report = Report::new(convention);

    let mut objects: Vec<Obj> = vec![];
    let mut materials = 0usize;
    let mut resources = 0usize;
    if let Some(rs) = root.child("resources") {
        for e in rs.elements() {
            match e.local() {
                "object" => {
                    let id_text = e.attr("id").ok_or_else(|| bad(&model_part, "an object has no id"))?;
                    let id = number(id_text, "object id")?;
                    if !(id >= 0.0) || id.fract() != 0.0 {
                        return Err(bad(&model_part, format!("an object id is not a whole number: {}", id_text)));
                    }
                    let name = e.attr("name").unwrap_or("").to_string();
                    let mut verts: Vec<Vec3> = vec![];
                    let mut tris: Vec<[u32; 3]> = vec![];
                    let mut components: Vec<(u32, [f64; 12])> = vec![];
                    for c in e.elements() {
                        match c.local() {
                            "mesh" => {
                                let (v, t) = read_mesh(c, &format!("object {}", id_text))?;
                                verts = v;
                                tris = t;
                            }
                            "components" => {
                                for comp in c.elements().filter(|x| x.local() == "component") {
                                    let target = comp.attr("objectid").ok_or_else(|| bad(&model_part, "a component has no objectid"))?;
                                    let t = number(target, "component objectid")?;
                                    if !(t >= 0.0) || t.fract() != 0.0 {
                                        return Err(bad(&model_part, format!("a component objectid is not a whole number: {}", target)));
                                    }
                                    components.push((t as u32, transform(comp.attr("transform"), "component transform")?));
                                }
                            }
                            _ => {}
                        }
                    }
                    objects.push(Obj { id: id as u32, name, verts, tris, components });
                }
                "basematerials" | "colorgroup" | "texture2d" | "texture2dgroup" | "multiproperties" => materials += 1,
                other => {
                    resources += 1;
                    let _ = other;
                }
            }
        }
    }

    let mut mesh = Mesh::new(convention);
    let mut items: Vec<(u32, [f64; 12], String)> = vec![];
    if let Some(b) = root.child("build") {
        for item in b.elements().filter(|e| e.local() == "item") {
            let id_text = item.attr("objectid").ok_or_else(|| bad(&model_part, "a build item has no objectid"))?;
            let id = number(id_text, "build item objectid")?;
            if !(id >= 0.0) || id.fract() != 0.0 {
                return Err(bad(&model_part, format!("a build item objectid is not a whole number: {}", id_text)));
            }
            let part_number = item.attr("partnumber").unwrap_or("").to_string();
            items.push((id as u32, transform(item.attr("transform"), "item transform")?, part_number));
        }
    }
    if items.is_empty() {
        return Err(bad(&model_part, "the model has no build items, so there is nothing to convert"));
    }
    for (n, (id, m, part_number)) in items.iter().enumerate() {
        let at = objects
            .iter()
            .position(|o| o.id == *id)
            .ok_or_else(|| bad(&model_part, format!("a build item names object {} which the file does not define", id)))?;
        let first = mesh.triangles.len();
        let added = flatten(&objects, at, m, 0, &mut mesh)?;
        if added == 0 {
            continue;
        }
        let name = match objects.get(at) {
            Some(o) if !o.name.is_empty() => o.name.clone(),
            _ if !part_number.is_empty() => part_number.clone(),
            _ => format!("item{}", n + 1),
        };
        mesh.parts.push(Part { name, first_triangle: first, triangle_count: added });
    }
    if mesh.triangles.is_empty() {
        return Err(bad(&model_part, "every build item was empty, so there is nothing to convert"));
    }

    if in_package > 1 {
        report.loss(
            "threemf.parts_ignored",
            Kind::ExtensionData,
            in_package - 1,
            format!("the package holds {} parts and the reader opens one, the model: thumbnails, print settings and the rest are not geometry", in_package),
        );
    }
    if let Some(rec) = root.attr("recommendedextensions") {
        let count = rec.split_whitespace().count();
        if count > 0 {
            report.loss(
                "threemf.extensions",
                Kind::ExtensionData,
                count,
                format!("{} recommended extension(s) are not implemented and whatever they add is not read: {}", count, rec.trim()),
            );
        }
    }
    if materials > 0 {
        report.loss(
            "threemf.materials",
            Kind::Materials,
            materials,
            format!("{} material statement(s) are not read, so every surface comes out as plain geometry", materials),
        );
    }
    if resources > 0 {
        report.loss(
            "threemf.resources",
            Kind::ExtensionData,
            resources,
            format!("{} resource(s) that are not objects are not read", resources),
        );
    }
    report.loss(
        "threemf.units",
        Kind::UnitsAndUpAxis,
        1,
        if units == Units::Metres {
            "3MF states metres and a z-up space; the mesh model records metres, and only a +Y up axis, so the numbers are carried unchanged and the output says its up axis is unspecified".to_string()
        } else {
            format!("3MF states {} and a z-up space; the mesh model records metres or nothing, and only a +Y up axis, so the numbers are carried unchanged and the output says its units and its up axis are unspecified", unit)
        },
    );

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
        "threemf.normals_computed",
        format!("3MF stores no normals; {} facet normals computed from counter-clockwise winding", computed),
    );
    mesh::finish(mesh, report, "3MF").map_err(|e| mesh_bad(e.to_string()))
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Write a vertex the first time it is used and return its index in this part,
/// so a vertex no triangle uses is never written.
fn vertex_index(model: &mut String, local: &mut HashMap<u32, u32>, mesh: &Mesh, global: u32) -> u32 {
    if let Some(at) = local.get(&global) {
        return *at;
    }
    let at = local.len() as u32;
    if let Some(p) = mesh.positions.get(global as usize) {
        model.push_str(&format!(
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
            num_text(p[0]),
            num_text(p[1]),
            num_text(p[2])
        ));
    }
    local.insert(global, at);
    at
}

fn num_text(v: f64) -> String {
    let s = format!("{}", v);
    if s == "-0" { "0".to_string() } else { s }
}

pub fn write(mesh: &Mesh) -> Result<mesh::Written, Error> {
    mesh.validate("3MF").map_err(|e| mesh_bad(e.to_string()))?;
    let mut report = Report::new(Convention::of(Format::ThreeMf));
    mesh::writer_convention_note(&mut report, mesh.convention, Format::ThreeMf);
    let unit = match mesh.convention.units {
        Units::Metres => "meter",
        Units::Unspecified => {
            report.loss(
                "threemf.unit_declared",
                Kind::UnitsAndUpAxis,
                1,
                "the mesh states no unit and 3MF requires one, so the output declares millimetres, which is the format's default and not a claim the input made".to_string(),
            );
            "millimeter"
        }
    };
    if mesh.corner_normals.is_some() {
        report.loss(
            "threemf.normals",
            Kind::NormalsNotStored,
            0,
            "3MF stores geometry and no normals, so the corner normals are gone and a reader recomputes them from the winding".to_string(),
        );
    }
    let parts = mesh.effective_parts();
    let mut model = String::with_capacity(256 + mesh.triangles.len() * 48);
    model.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    model.push_str(&format!(
        "<model unit=\"{}\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
        unit
    ));
    model.push_str("<resources>\n");
    for (n, part) in parts.iter().enumerate() {
        let id = n + 1;
        let name = if part.name.is_empty() { String::new() } else { format!(" name=\"{}\"", esc(&part.name)) };
        model.push_str(&format!("<object id=\"{}\" type=\"model\"{}>\n<mesh>\n<vertices>\n", id, name));
        let mut local: HashMap<u32, u32> = HashMap::new();
        let mut tris: Vec<[u32; 3]> = vec![];
        for t in part.first_triangle..part.first_triangle + part.triangle_count {
            let Some(tri) = mesh.triangles.get(t) else { continue };
            let a = vertex_index(&mut model, &mut local, mesh, tri[0]);
            let b = vertex_index(&mut model, &mut local, mesh, tri[1]);
            let c = vertex_index(&mut model, &mut local, mesh, tri[2]);
            tris.push([a, b, c]);
        }
        model.push_str("</vertices>\n<triangles>\n");
        for t in &tris {
            model.push_str(&format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n", t[0], t[1], t[2]));
        }
        model.push_str("</triangles>\n</mesh>\n</object>\n");
    }
    model.push_str("</resources>\n<build>\n");
    for n in 0..parts.len() {
        model.push_str(&format!("<item objectid=\"{}\"/>\n", n + 1));
    }
    model.push_str("</build>\n</model>\n");

    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n<Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n</Types>\n";
    let rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n<Relationship Target=\"/{}\" Id=\"rel0\" Type=\"{}\"/>\n</Relationships>\n",
        MODEL_PART, MODEL_REL
    );
    let bytes = crate::zip_write::zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        (MODEL_PART, model.as_bytes()),
    ])
    .map_err(|e| Error::Write { what: "3mf package".to_string(), message: e.to_string() })?;
    Ok(mesh::Written { bytes, report })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<resources>\n<object id=\"1\" type=\"model\" name=\"lid\">\n<mesh>\n<vertices>\n<vertex x=\"0\" y=\"0\" z=\"0\"/>\n<vertex x=\"10\" y=\"0\" z=\"0\"/>\n<vertex x=\"0\" y=\"10\" z=\"0\"/>\n</vertices>\n<triangles>\n<triangle v1=\"0\" v2=\"1\" v3=\"2\"/>\n</triangles>\n</mesh>\n</object>\n</resources>\n<build>\n<item objectid=\"1\"/>\n</build>\n</model>\n";

    fn package(model: &str) -> Option<Vec<u8>> {
        let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>";
        let rels = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/{}\" Id=\"rel0\" Type=\"{}\"/></Relationships>", MODEL_PART, MODEL_REL);
        let made = crate::zip_write::zip(&[
            ("[Content_Types].xml", types.as_bytes()),
            ("_rels/.rels", rels.as_bytes()),
            (MODEL_PART, model.as_bytes()),
        ]);
        made.ok()
    }

    #[test]
    fn a_model_reads_into_one_part() {
        let Some(bytes) = package(MODEL) else {
            assert!(false, "the test package must build");
            return;
        };
        let Ok((mesh, report)) = read(&bytes) else {
            assert!(false, "a one-triangle model must read");
            return;
        };
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.parts.len(), 1);
        assert_eq!(mesh.parts.first().map(|p| p.name.as_str()), Some("lid"));
        assert!(report.has("threemf.units"), "the millimetre unit is reported by name");
        assert!(mesh.corner_normals.is_some(), "normals are computed from the winding");
    }

    #[test]
    fn a_build_item_transform_moves_the_vertices() {
        let moved = MODEL.replace("<item objectid=\"1\"/>", "<item objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 5 0 0\"/>");
        let Some(bytes) = package(&moved) else {
            assert!(false, "the test package must build");
            return;
        };
        let Ok((mesh, _)) = read(&bytes) else {
            assert!(false, "a translated model must read");
            return;
        };
        assert_eq!(mesh.positions.first().copied(), Some([5.0, 0.0, 0.0]));
        assert_eq!(mesh.positions.get(1).copied(), Some([15.0, 0.0, 0.0]));
    }

    #[test]
    fn a_model_that_requires_an_extension_is_refused() {
        let required = MODEL.replace("<model unit=\"millimeter\"", "<model unit=\"millimeter\" requiredextensions=\"p\"");
        let Some(bytes) = package(&required) else {
            assert!(false, "the test package must build");
            return;
        };
        assert!(read(&bytes).is_err(), "the specification forbids processing it without the extension");
    }

    #[test]
    fn a_written_file_reads_back_with_its_part_names() {
        let mut mesh = Mesh::new(Convention { units: Units::Metres, up_axis: UpAxis::Unspecified, source: Format::Obj });
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.parts = vec![Part { name: "lid".into(), first_triangle: 0, triangle_count: 1 }];
        let Ok(written) = write(&mesh) else {
            assert!(false, "a triangle must write");
            return;
        };
        let Ok((back, report)) = read(&written.bytes) else {
            assert!(false, "what we write must read");
            return;
        };
        assert_eq!(back.parts.len(), 1);
        assert_eq!(back.parts.first().map(|p| p.name.as_str()), Some("lid"));
        assert_eq!(back.triangles.len(), 1);
        assert!(report.has("threemf.parts_ignored"), "the package holds three parts and the reader opens one");
    }

    #[test]
    fn a_mesh_with_normals_says_they_are_not_stored() {
        let mut mesh = Mesh::new(Convention::of(Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.corner_normals = Some(vec![[[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]]]);
        let Ok(written) = write(&mesh) else {
            assert!(false, "a triangle with normals must write");
            return;
        };
        assert!(written.report.has("threemf.normals"), "and say the normals did not go with it");
        assert_eq!(written.report.lost(Kind::NormalsNotStored), None, "and give no number for them");
    }
}
