mod base64;
pub mod json;
pub mod loss;
mod model;
pub mod gltf;
pub mod obj;
pub mod ply;
pub mod stl;
pub use model::*;

use std::path::Path;

pub fn read_path(path: &Path) -> Result<(Mesh, Report), Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "gltf" | "glb" => gltf::read_path(path),
        "stl" => stl::read(&std::fs::read(path).map_err(Error::io)?),
        "obj" => obj::read(&std::fs::read(path).map_err(Error::io)?),
        "ply" => ply::read(&std::fs::read(path).map_err(Error::io)?),
        other => Err(Error::Unsupported {
            feature: format!("file extension .{}", other),
            detail: "expected .stl, .obj, .gltf or .glb".into(),
        }),
    }
}

pub fn write_path(mesh: &Mesh, path: &Path) -> Result<Report, Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let w = match ext.as_str() {
        "stl" => stl::write_binary(mesh)?,
        "obj" => obj::write(mesh)?,
        "ply" => ply::write_binary(mesh)?,
        "gltf" => gltf::write_gltf_embedded(mesh)?,
        "glb" => gltf::write_glb(mesh)?,
        other => {
            return Err(Error::Unsupported {
                feature: format!("file extension .{}", other),
                detail: "expected .stl, .obj, .gltf, .glb or .ply".into(),
            })
        }
    };
    std::fs::write(path, &w.bytes).map_err(Error::io)?;
    Ok(w.report)
}

#[cfg(test)]
mod roundtrip {
    //! Every format goes out and comes back, and the report is checked in both
    //! directions: what the conversion must announce, and what it must not.
    //!
    //! The silence matters as much as the announcement. A test that only looks
    //! for the losses it expected cannot see an extra one, and a picker that
    //! warns about a loss that did not happen teaches people to ignore the
    //! warnings.
    use super::*;
    use crate::mesh::model::{Convention, Format, UpAxis, Units};

    /// A cube with corner normals and two parts: enough for every format to
    /// have something it can keep and something it has to drop.
    fn cube(units: Units, up: UpAxis) -> Mesh {
        let positions: Vec<Vec3> = vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0],
        ];
        let triangles = vec![
            [0u32, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7],
            [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5],
            [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7],
        ];
        let normals: Vec<[Vec3; 3]> = triangles
            .iter()
            .map(|t| {
                let (a, b, c) = (positions[t[0] as usize], positions[t[1] as usize], positions[t[2] as usize]);
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                [n, n, n]
            })
            .collect();
        Mesh {
            positions,
            triangles,
            corner_normals: Some(normals),
            parts: vec![
                Part { name: "bottom".into(), first_triangle: 0, triangle_count: 2 },
                Part { name: "rest".into(), first_triangle: 2, triangle_count: 10 },
            ],
            convention: Convention { units, up_axis: up, source: Format::Obj },
        }
    }

    fn convert(m: &Mesh, ext: &str) -> (Mesh, Vec<&'static str>, Vec<&'static str>) {
        let dir = std::env::temp_dir().join("sigha-roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("cube.{ext}"));
        let w = write_path(m, &path).unwrap_or_else(|e| panic!("{ext}: write failed: {e:?}"));
        let (back, r) = read_path(&path).unwrap_or_else(|e| panic!("{ext}: read failed: {e:?}"));
        let wn: Vec<&'static str> = w.notes.iter().map(|n| n.code).collect();
        let rn: Vec<&'static str> = r.notes.iter().map(|n| n.code).collect();
        (back, wn, rn)
    }

    fn bounds(m: &Mesh) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in &m.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }

    /// What each format must announce for this cube, and what it must not.
    ///
    /// The "must stay silent" column is the part a one-sided test cannot see: a
    /// format that carries parts must not announce that it dropped them, and a
    /// format that writes text must not announce a precision loss it did not have.
    #[test]
    fn every_format_keeps_what_it_can_and_announces_only_what_it_dropped() {
        let m = cube(Units::Metres, UpAxis::PlusY);
        let cases: &[(&str, usize, usize, bool, &[&str], &[&str])] = &[
            // ext, positions back, parts back, normals back, must announce, must stay silent
            ("stl", 8, 1, true, &["convention", "stl.part_names", "stl.f32"], &["obj.elements_skipped", "ply.part_names"]),
            ("obj", 8, 2, true, &["convention"], &["stl.part_names", "stl.f32", "gltf.f32", "gltf.vertices_split"]),
            ("ply", 36, 0, true, &["convention", "ply.part_names", "ply.f32"], &["stl.part_names", "gltf.vertices_split"]),
            ("gltf", 26, 2, true, &["convention", "gltf.f32", "gltf.vertices_split"], &["stl.part_names", "ply.part_names"]),
            ("glb", 26, 2, true, &["convention", "gltf.f32", "gltf.vertices_split"], &["stl.part_names", "ply.part_names"]),
        ];
        for (ext, pos, parts, normals, must, must_not) in cases {
            let (back, wn, rn) = convert(&m, ext);
            assert_eq!(back.triangles.len(), m.triangles.len(), "{ext}: triangles");
            assert_eq!(back.positions.len(), *pos, "{ext}: positions");
            assert_eq!(back.parts.len(), *parts, "{ext}: parts");
            assert_eq!(back.corner_normals.is_some(), *normals, "{ext}: normals");
            assert_eq!(bounds(&back), bounds(&m), "{ext}: bounds moved");
            for code in must.iter() {
                assert!(wn.contains(code), "{ext}: should have announced {code}, announced {wn:?}");
            }
            for code in must_not.iter() {
                assert!(!wn.contains(code), "{ext}: announced {code} and did not lose it: {wn:?}");
            }
            // The read side is silence for all five: a reader of a file this
            // writer produced has nothing to report but the label it found.
            assert_eq!(rn, vec!["convention"], "{ext}: the reader announced {rn:?}");
        }
    }

    /// A conversion that loses nothing announces nothing. The mesh carries no
    /// convention and one part, so OBJ has nothing to drop in either direction.
    ///
    /// The convention note is the one that is always there, because the output
    /// file always carries a label whether or not the input had one; it is
    /// recorded uncounted and states what the output says. Everything else is
    /// silence, and the loss channel has to be empty.
    #[test]
    fn a_conversion_that_loses_nothing_announces_nothing() {
        let mut m = cube(Units::Unspecified, UpAxis::Unspecified);
        m.parts = vec![Part { name: String::new(), first_triangle: 0, triangle_count: 12 }];
        let dir = std::env::temp_dir().join("sigha-roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("quiet.obj");
        let w = write_path(&m, &path).expect("write obj");
        let (back, r) = read_path(&path).expect("read obj");
        let wn: Vec<&'static str> = w.notes.iter().map(|n| n.code).collect();
        let rn: Vec<&'static str> = r.notes.iter().map(|n| n.code).collect();
        assert_eq!(back.triangles.len(), 12, "the cube came back whole");
        assert_eq!(wn, vec!["convention"], "OBJ dropped nothing but announced {wn:?}");
        assert_eq!(rn, vec!["convention"], "the reader dropped nothing but announced {rn:?}");
        // The writer records the units and up axis line for every output,
        // because every output carries a label. Nothing else may be counted
        // here: no part names, no precision, no splitting.
        for loss in w.losses.iter().chain(r.losses.iter()) {
            assert_eq!(
                loss.kind,
                crate::mesh::loss::Kind::UnitsAndUpAxis,
                "OBJ lost nothing of this kind: {loss:?}"
            );
        }
    }

    /// A data URI wrapped in line breaks is the same buffer as the unwrapped
    /// one. The private decoder refused it, the shared one skips whitespace, so
    /// this is the case whose behaviour changed when the mesh copy went.
    #[test]
    fn a_data_uri_wrapped_in_line_breaks_reads_the_same_as_the_unwrapped_one() {
        let m = cube(Units::Unspecified, UpAxis::Unspecified);
        let dir = std::env::temp_dir().join("sigha-roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("plain.gltf");
        write_path(&m, &plain).expect("write gltf");
        let text = std::fs::read_to_string(&plain).expect("read gltf text");
        let at = text.find(";base64,").expect("a data URI");
        let head = &text[..at + 8];
        let rest = &text[at + 8..];
        let end = rest.find('"').expect("the payload ends at a quote");
        let payload = &rest[..end];
        let wrapped: String = payload
            .as_bytes()
            .chunks(8)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\\r\\n");
        let broken = format!("{}{}{}", head, wrapped, &rest[end..]);
        assert_ne!(broken, text, "the wrap has to change the file");
        let path = dir.join("wrapped.gltf");
        std::fs::write(&path, broken).expect("write wrapped");
        let (unwrapped, _) = read_path(&plain).expect("the unwrapped file reads");
        let (back, _) = read_path(&path).expect("a wrapped data URI reads");
        assert_eq!(back.positions, unwrapped.positions, "same vertices");
        assert_eq!(back.triangles, unwrapped.triangles, "same triangles");
        assert_eq!(back.corner_normals, unwrapped.corner_normals, "same normals");
        assert_eq!(bounds(&back), bounds(&m), "same bounds");
    }
}
