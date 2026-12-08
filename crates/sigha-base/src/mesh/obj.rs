use crate::mesh::loss::Kind;
use crate::mesh::*;

fn bad(ln: usize, m: impl Into<String>) -> Error {
    Error::malformed("OBJ", format!("line {}", ln), m)
}

fn floats(t: &[&str], n: usize, ln: usize, what: &str) -> Result<Vec<f64>, Error> {
    if t.len() < n {
        return Err(bad(ln, format!("{} needs at least {} numbers, found {}", what, n, t.len())));
    }
    t.iter()
        .take(n)
        .map(|s| match s.parse::<f64>() {
            Ok(x) if x.is_finite() => Ok(x),
            Ok(_) => Err(Error::NonFinite { format: "OBJ", location: format!("line {}", ln) }),
            Err(_) => Err(bad(ln, format!("expected a number in {}, found '{}'", what, s))),
        })
        .collect()
}

fn resolve(tok: &str, count: usize, ln: usize, what: &str) -> Result<usize, Error> {
    let i: i64 = tok.parse().map_err(|_| bad(ln, format!("expected an integer {} index, found '{}'", what, tok)))?;
    let r = if i > 0 { i - 1 } else if i < 0 { count as i64 + i } else { -1 };
    if r < 0 || r as usize >= count {
        return Err(bad(ln, format!("{} index {} out of range (have {})", what, i, count)));
    }
    Ok(r as usize)
}

#[allow(clippy::indexing_slicing)]
pub fn read(bytes: &[u8]) -> Result<(Mesh, Report), Error> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut mesh = Mesh::new(Convention::of(Format::Obj));
    let mut report = Report::new(mesh.convention);
    let mut vn: Vec<Vec3> = vec![];
    let mut corner: Vec<Option<[Vec3; 3]>> = vec![];
    let mut part: Option<(String, usize)> = None;
    let mut dropped_vt = 0usize;
    let mut ngons = 0usize;
    let mut smoothing: Vec<String> = vec![];
    let mut skipped_lines = 0usize;
    let mut skipped_points = 0usize;
    let mut skipped_freeform = 0usize;
    let mut joined = String::new();
    for (i, raw) in text.lines().enumerate() {
        let ln = i + 1;
        let piece = raw.split('#').next().unwrap_or("");
        if let Some(p) = piece.trim_end().strip_suffix('\\') {
            joined.push_str(p);
            joined.push(' ');
            continue;
        }
        joined.push_str(piece);
        let line = std::mem::take(&mut joined);
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        let args = &toks[1..];
        match toks[0] {
            "v" => {
                let f = floats(args, 3, ln, "v")?;
                mesh.positions.push([f[0], f[1], f[2]]);
            }
            "vn" => {
                let f = floats(args, 3, ln, "vn")?;
                vn.push(normalize([f[0], f[1], f[2]]).unwrap_or([0.0; 3]));
            }
            "vt" => {
                floats(args, 1, ln, "vt")?;
                dropped_vt += 1;
            }
            "f" => {
                if args.len() < 3 {
                    return Err(bad(ln, format!("face has {} vertices, needs at least 3", args.len())));
                }
                let mut vs = vec![];
                let mut ns: Vec<Option<usize>> = vec![];
                for a in args {
                    let mut it = a.split('/');
                    let v = resolve(it.next().unwrap_or(""), mesh.positions.len(), ln, "vertex")?;
                    let _vt = it.next();
                    let n = match it.next() {
                        Some(s) if !s.is_empty() => Some(resolve(s, vn.len(), ln, "normal")?),
                        _ => None,
                    };
                    if it.next().is_some() {
                        return Err(bad(ln, format!("face element '{}' has more than 3 index parts", a)));
                    }
                    vs.push(v as u32);
                    ns.push(n);
                }
                for k in 1..vs.len() - 1 {
                    mesh.triangles.push([vs[0], vs[k], vs[k + 1]]);
                    corner.push(match (ns[0], ns[k], ns[k + 1]) {
                        (Some(a), Some(b), Some(c)) => Some([vn[a], vn[b], vn[c]]),
                        _ => None,
                    });
                }
                if vs.len() > 3 {
                    ngons += 1;
                }
            }
            "o" | "g" => {
                let name = line.trim()[1..].trim().to_string();
                if let Some((n, first)) = part.take() {
                    let cnt = mesh.triangles.len() - first;
                    if cnt > 0 {
                        mesh.parts.push(Part { name: n, first_triangle: first, triangle_count: cnt });
                    }
                }
                part = Some((name, mesh.triangles.len()));
            }
            "mtllib" => {
                for f in args {
                    report.loss("obj.mtllib", Kind::Materials, 1, format!("material library not resolved: {}", f));
                }
            }
            "usemtl" => report.loss("obj.usemtl", Kind::Materials, 1, format!("material assignment ignored: {}", args.join(" "))),
            "s" => {
                let group = args.join(" ");
                if !smoothing.contains(&group) {
                    smoothing.push(group);
                }
            }
            "usemap" | "maplib" => report.loss("obj.maps", Kind::TextureMapDeclarations, 1, format!("{} ignored", toks[0])),
            "l" => skipped_lines += 1,
            "p" => skipped_points += 1,
            "curv" | "curv2" | "surf" | "cstype" | "deg" | "bmat" | "step" | "parm" | "trim" | "hole" | "scrv" | "sp" | "con" | "end" | "vp" => {
                skipped_freeform += 1;
            }
            d => return Err(Error::unsupported(format!("OBJ directive '{}'", d), format!("line {}", ln))),
        }
    }

    if !smoothing.is_empty() {
        report.loss(
            "obj.smoothing",
            Kind::SmoothingGroups,
            smoothing.len(),
            "smoothing groups ignored".into(),
        );
    }
    if ngons > 0 {
        report.loss(
            "obj.polygons",
            Kind::PolygonsTriangulated,
            ngons,
            "faces with more than 3 vertices were fan-triangulated assuming they are convex".into(),
        );
    }

    let skipped = skipped_lines + skipped_points + skipped_freeform;
    if mesh.triangles.is_empty() && skipped > 0 {
        return Err(Error::unsupported(
            "OBJ with no faces",
            format!(
                "this file has no faces, only {} line, {} point and {} free-form element(s), and none of those can be turned into triangles",
                skipped_lines, skipped_points, skipped_freeform
            ),
        ));
    }
    if skipped > 0 {
        let mut said: Vec<String> = Vec::new();
        if skipped_lines > 0 {
            said.push(format!("{} line element(s)", skipped_lines));
        }
        if skipped_points > 0 {
            said.push(format!("{} point element(s)", skipped_points));
        }
        if skipped_freeform > 0 {
            said.push(format!("{} free-form element(s)", skipped_freeform));
        }
        report.loss(
            "obj.elements_skipped",
            Kind::LineAndPointElements,
            skipped,
            format!("skipped, because they are not triangles: {}; every face in the file was kept", said.join(", ")),
        );
    }
    if let Some((n, first)) = part.take() {
        let cnt = mesh.triangles.len() - first;
        if cnt > 0 {
            mesh.parts.push(Part { name: n, first_triangle: first, triangle_count: cnt });
        }
    }
    
    if let Some(first) = mesh.parts.first().map(|p| p.first_triangle) {
        if first > 0 {
            mesh.parts.insert(0, Part { name: String::new(), first_triangle: 0, triangle_count: first });
        }
    }
    if dropped_vt > 0 {
        report.loss(
            "obj.vt",
            Kind::TextureCoordinates,
            dropped_vt,
            format!("{} texture coordinates parsed and dropped", dropped_vt),
        );
    }
    if corner.iter().any(|c| c.is_some()) {
        let missing = corner.iter().filter(|c| c.is_none()).count();
        let normals: Vec<[Vec3; 3]> = corner
            .iter()
            .enumerate()
            .map(|(t, c)| {
                c.unwrap_or_else(|| {
                    let n = mesh.winding_normal(t).unwrap_or([0.0; 3]);
                    [n, n, n]
                })
            })
            .collect();
        if missing > 0 {
            report.note("obj.normals_computed", format!("{} faces had no vn; normals computed from winding", missing));
        }
        mesh.corner_normals = Some(normals);
    }
    finish(mesh, report, "OBJ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A_LINE_AND_A_FACE: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nl 1 2\nf 1 2 3\n";

    #[test]
    fn a_line_element_is_skipped_and_the_face_survives() {
        let Ok((mesh, report)) = read(A_LINE_AND_A_FACE.as_bytes()) else {
            assert!(false, "a file with one line element and one face must still read");
            return;
        };
        assert_eq!(mesh.triangles.len(), 1, "the face is kept");
        assert!(report.has("obj.elements_skipped"), "and the skipped line is announced");
    }

    #[test]
    fn a_file_with_no_faces_and_only_lines_is_refused() {
        let only_lines = "v 0 0 0\nv 1 0 0\nl 1 2\n";
        assert!(read(only_lines.as_bytes()).is_err(), "there is nothing in it to convert");
    }
}

fn sanitize(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if t.is_empty() { "part".into() } else { t }
}

#[allow(clippy::indexing_slicing)]
pub fn write(mesh: &Mesh) -> Result<Written, Error> {
    mesh.validate("OBJ")?;
    let mut report = Report::new(Convention::of(Format::Obj));
    writer_convention_note(&mut report, mesh.convention, Format::Obj);
    let mut s = String::from("# written by mesh_convert\n");
    s.push_str(&format!("# {}\n", Convention::of(Format::Obj).statement()));
    for p in &mesh.positions {
        s.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
    }
    let mut nmap = std::collections::HashMap::new();
    let mut cn: Vec<[usize; 3]> = vec![];
    if let Some(ns) = &mesh.corner_normals {
        for tri in ns {
            let mut e = [0; 3];
            for k in 0..3 {
                let n = tri[k];
                let next = nmap.len() + 1;
                let id = *nmap.entry(key(n)).or_insert_with(|| {
                    s.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
                    next
                });
                e[k] = id;
            }
            cn.push(e);
        }
    }
    for p in mesh.effective_parts() {
        if !mesh.parts.is_empty() {
            s.push_str(&format!("o {}\n", sanitize(&p.name)));
        }
        for t in p.first_triangle..p.first_triangle + p.triangle_count {
            let v = mesh.triangles[t];
            if mesh.corner_normals.is_some() {
                s.push_str(&format!("f {}//{} {}//{} {}//{}\n", v[0] + 1, cn[t][0], v[1] + 1, cn[t][1], v[2] + 1, cn[t][2]));
            } else {
                s.push_str(&format!("f {} {} {}\n", v[0] + 1, v[1] + 1, v[2] + 1));
            }
        }
    }
    Ok(Written { bytes: s.into_bytes(), report })
}
