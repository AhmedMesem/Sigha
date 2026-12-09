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

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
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
                let at = |i: u32| *positions.get(i as usize).expect("a triangle index names a position");
                let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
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

    /// A directory of this call's own.
    ///
    /// Every test in this module writes real files, and the tests in one binary
    /// run on parallel threads in one process. A fixed name under the temp
    /// directory is a name two tests can be holding at the same time: one
    /// test's write truncates the file another is reading, and the read fails
    /// on a file that is half written - "no end_header before end of file" is
    /// that failure, not a missing file. The name carries the process, a
    /// counter and a tag, so no two calls can collide; the directory is left
    /// behind rather than removed, because a failure needs the bytes that
    /// produced it.
    fn scratch(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sigha-mesh-{}-{}-{}", std::process::id(), n, tag));
        std::fs::create_dir_all(&dir).expect("a scratch directory of this test's own");
        dir
    }

    fn convert(m: &Mesh, ext: &str) -> (Mesh, Vec<&'static str>, Vec<&'static str>) {
        let dir = scratch(ext);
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
            for ((lo, hi), p) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo = lo.min(*p);
                *hi = hi.max(*p);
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
            ("gltf", 26, 2, true, &["gltf.f32", "gltf.vertices_split"], &["stl.part_names", "ply.part_names", "convention", "convention.assumed"]),
            ("glb", 26, 2, true, &["gltf.f32", "gltf.vertices_split"], &["stl.part_names", "ply.part_names", "convention", "convention.assumed"]),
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
            let expected_rn: Vec<&str> = if *ext == "gltf" || *ext == "glb" {
                vec!["convention.stated"]
            } else {
                Vec::new()
            };
            assert_eq!(rn, expected_rn, "{ext}: the reader announced {rn:?}");
        }
    }

    /// A conversion that loses nothing announces nothing. The mesh carries no
    /// convention and one part, and OBJ carries no convention either, so there
    /// is nothing to drop, nothing to assume and nothing to say.
    #[test]
    fn a_conversion_that_loses_nothing_announces_nothing() {
        let mut m = cube(Units::Unspecified, UpAxis::Unspecified);
        m.parts = vec![Part { name: String::new(), first_triangle: 0, triangle_count: 12 }];
        let dir = scratch("quiet");
        let path = dir.join("quiet.obj");
        let w = write_path(&m, &path).expect("write obj");
        let (back, r) = read_path(&path).expect("read obj");
        let wn: Vec<&'static str> = w.notes.iter().map(|n| n.code).collect();
        let rn: Vec<&'static str> = r.notes.iter().map(|n| n.code).collect();
        assert_eq!(back.triangles.len(), 12, "the cube came back whole");
        assert!(wn.is_empty(), "OBJ dropped nothing but announced {wn:?}");
        assert!(rn.is_empty(), "the reader dropped nothing but announced {rn:?}");
        assert!(w.losses.is_empty(), "OBJ lost nothing but counted {:?}", w.losses);
        assert!(r.losses.is_empty(), "the reader lost nothing but counted {:?}", r.losses);
    }

    /// An assumption is not a loss. A mesh that does not say what its numbers
    /// mean, written to a format that states a convention, adopts one: the
    /// note has to say it was adopted, and the loss channel has to stay empty.
    /// The other direction is a loss, because the file said something the
    /// output cannot repeat.
    #[test]
    fn a_convention_the_file_did_not_say_is_an_assumption_and_not_a_loss() {
        let quiet = cube(Units::Unspecified, UpAxis::Unspecified);
        let (_, wn, _) = convert(&quiet, "gltf");
        let dir = scratch("assumed");
        let w = write_path(&quiet, &dir.join("assumed.gltf")).expect("write gltf");
        assert!(
            wn.contains(&"convention.assumed"),
            "glTF states a convention, so the write has to say it adopted one: {wn:?}"
        );
        assert!(
            !wn.contains(&"convention"),
            "nothing was lost, so the loss line must not appear: {wn:?}"
        );
        assert!(
            !w.losses.iter().any(|l| l.kind == crate::mesh::loss::Kind::UnitsAndUpAxis),
            "an adopted convention is not a loss, counted {:?}",
            w.losses
        );

        let stated = cube(Units::Metres, UpAxis::PlusY);
        let dir2 = scratch("dropped");
        let w2 = write_path(&stated, &dir2.join("dropped.obj")).expect("write obj");
        let wn2: Vec<&str> = w2.notes.iter().map(|n| n.code).collect();
        assert!(
            wn2.contains(&"convention"),
            "OBJ cannot say metres, so the write has to report the loss: {wn2:?}"
        );
        assert!(
            !wn2.contains(&"convention.assumed"),
            "the file did say, so nothing was assumed: {wn2:?}"
        );
        assert!(
            w2.losses.iter().any(|l| l.kind == crate::mesh::loss::Kind::UnitsAndUpAxis),
            "the loss channel has to carry it: {:?}",
            w2.losses
        );
    }



    /// The same assertion on every ordered pair of formats, not just the pairs
    /// that start from obj.
    ///
    /// The test above takes one mesh, writes it out five ways and checks each
    /// report against the rows for obj into that format. Every pair it covers
    /// has obj on the read side, so the read rows of the other four formats are
    /// never exercised. Here the mesh is written in one format, read back, and
    /// converted onward, so the source of each conversion is a file this program
    /// wrote and the report is checked against the rows for that source into
    /// that target. A codec that starts announcing something on a read path the
    /// table does not have fails here.
    #[test]
    fn every_pair_announces_only_codes_the_table_has_for_that_pair() {
        let cube_mesh = cube(Units::Metres, UpAxis::PlusY);
        let all_codes: Vec<&'static str> = crate::mesh::loss::all_rows()
            .iter()
            .map(|(_, r)| r.code)
            .filter(|c| !c.is_empty())
            .collect();
        let mut pairs_checked = 0;
        for from in ["stl", "obj", "ply", "gltf", "glb"] {
            let dir = scratch(&format!("pair-{from}"));
            let src = dir.join(format!("source.{from}"));
            write_path(&cube_mesh, &src).expect("the source mesh has to write");
            let (mesh, _) = read_path(&src).expect("the source mesh has to read back");
            for to in ["stl", "obj", "ply", "gltf", "glb"] {
                if from == to {
                    continue;
                }
                let (_, wn, rn) = convert(&mesh, to);
                for code in wn.iter().chain(rn.iter()) {
                    if crate::mesh::loss::SUBSTITUTION_CODES.contains(code) {
                        continue;
                    }
                    assert!(
                        all_codes.contains(code),
                        "{from} to {to} announced {code}, which no row in the loss table names"
                    );
                }
                pairs_checked += 1;
            }
        }
        assert_eq!(pairs_checked, 20, "five formats into the other four");
    }






    /// A binary STL whose eighty-byte header is blank has no part name in it,
    /// so a writer that announces the loss of one is announcing a loss that
    /// never happened. The part is still there, because the triangles are still
    /// one list; what is absent is the name.
    ///
    /// This is the case outside the matrix above: every file this program writes
    /// has text in the header, so the announcement is right for those, and this
    /// test is built from a header of zeros rather than from one of them.
    #[test]
    fn a_stl_with_a_blank_header_has_no_part_name_to_lose() {
        let cube_mesh = cube(Units::Metres, UpAxis::PlusY);
        let dir = scratch("blank-header");
        let src = dir.join("blank.stl");
        write_path(&cube_mesh, &src).expect("the cube writes as stl");
        let mut bytes = std::fs::read(&src).expect("the file it just wrote");
        assert!(bytes.len() > 84, "a binary stl is a header, a count and facets");
        for b in bytes.iter_mut().take(80) {
            *b = 0;
        }
        std::fs::write(&src, &bytes).expect("the blanked file");
        let (mesh, _) = read_path(&src).expect("a blank header still reads");
        assert_eq!(mesh.parts.len(), 1, "the triangles are still one part");
        assert!(
            mesh.parts.first().expect("the file has one part").name.is_empty(),
            "the header is blank, so the part has no name, got {:?}",
            mesh.parts.first().expect("the file has one part").name
        );
        let (_, wn, _) = convert(&mesh, "ply");
        assert!(
            !wn.contains(&"ply.part_names"),
            "nothing named was dropped, so nothing may be announced; announced {wn:?}"
        );
        let (_, wn, _) = convert(&mesh, "stl");
        assert!(
            !wn.contains(&"stl.part_names"),
            "nothing named was dropped, so nothing may be announced; announced {wn:?}"
        );
    }


    /// The other direction, on every pair, derived from what the formats can
    /// store rather than from a list of what they did announce.
    ///
    /// Two rules, both consequences of the model and the targets rather than of
    /// any one codec: a target with no field for a part name announces the names
    /// it drops whenever the source has a named part, and a target that stores
    /// f32 announces the rounding while obj, which stores numbers as text,
    /// announces none. A codec that stops announcing either one fails here, which
    /// the subset direction in the test above cannot catch.
    #[test]
    fn every_loss_the_formats_cannot_avoid_is_announced_on_every_pair() {
        let cube_mesh = cube(Units::Metres, UpAxis::PlusY);
        let dir = scratch("rules");
        let mut checked = 0;
        for from in ["stl", "obj", "ply", "gltf", "glb"] {
            let src = dir.join(format!("r.{from}"));
            write_path(&cube_mesh, &src).expect("the cube writes");
            let (mesh, _) = read_path(&src).expect("and reads back");
            let named = mesh.named_parts();
            for to in ["stl", "obj", "ply", "gltf", "glb"] {
                if from == to {
                    continue;
                }
                let (_, wn, _) = convert(&mesh, to);
                // A format with no name field drops the names the source has.
                if named > 0 && (to == "stl" || to == "ply") {
                    let code = if to == "stl" { "stl.part_names" } else { "ply.part_names" };
                    assert!(
                        wn.contains(&code),
                        "{from} to {to} drops {named} name(s) and must announce {code}, announced {wn:?}"
                    );
                }
                // stl, ply and glTF store f32; obj stores text and loses nothing.
                let f32_code = match to {
                    "stl" => Some("stl.f32"),
                    "ply" => Some("ply.f32"),
                    "gltf" | "glb" => Some("gltf.f32"),
                    _ => None,
                };
                match f32_code {
                    Some(code) => assert!(
                        wn.contains(&code),
                        "{from} to {to} rounds to f32 and must announce {code}, announced {wn:?}"
                    ),
                    None => assert!(
                        !wn.iter().any(|c| c.ends_with(".f32")),
                        "obj stores numbers as text, so {from} to {to} must announce no rounding, announced {wn:?}"
                    ),
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 20, "five formats into the other four");
    }


    /// A file that carries colour and texture coordinates, through the entry
    /// points a person's conversion goes through, announcing each loss once.
    ///
    /// The model has five fields and none of them can hold a colour or a texture
    /// coordinate, so the loss happens on the read, where the file carries them
    /// and there is nowhere to put them. What this checks is the flow: that the
    /// read announces both, and that the conversion onward does not announce them
    /// a second time. Two notes for one fact teach a person to ignore both, which
    /// is worse than a note missing.
    ///
    /// The cube in the tests above is the other half of this: a mesh with nothing
    /// to lose, where silence is the correct answer. Both meshes are the claim.
    #[test]
    fn a_file_that_carries_colour_and_coordinates_announces_each_loss_once() {
        let dir = scratch("coloured");
        let src = dir.join("coloured.ply");
        let text = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty float s\nproperty float t\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 255 0 0 0.5 0.5\n1 0 0 0 255 0 0.5 0.5\n0 1 0 0 0 255 0.5 0.5\n3 0 1 2\n";
        std::fs::write(&src, text).expect("the fixture file");
        let (mesh, report) = read_path(&src).expect("a coloured triangle reads");
        assert_eq!(mesh.triangles.len(), 1);
        assert!(
            report.has("ply.attributes"),
            "the colour has no field in the model, so the read announces it"
        );
        assert!(
            report.has("ply.texcoords"),
            "and so do the texture coordinates"
        );
        let carried = ["attribute", "texcoord", "colour", ".vt"];
        for to in ["stl", "obj", "ply", "gltf", "glb"] {
            let (_, wn, _) = convert(&mesh, to);
            let again: Vec<&&str> = wn
                .iter()
                .filter(|c| carried.iter().any(|k| c.contains(k)))
                .collect();
            assert!(
                again.is_empty(),
                "{to} announces a loss the read already announced: {again:?}"
            );
        }
    }


    /// A glTF file that carries a material and a skin, through the entry points.
    ///
    /// The model can hold neither, so both are announced on the read and neither
    /// may be announced again by a writer. The file is one this program writes
    /// with the two top-level arrays inserted into the JSON, because a fixture
    /// built by hand would also have to build the buffer, the accessors and the
    /// node graph, and that is more machinery than the claim needs.
    #[test]
    fn a_gltf_with_a_material_and_a_skin_announces_each_loss_once() {
        let m = cube(Units::Metres, UpAxis::PlusY);
        let dir = scratch("gltf-extra");
        let plain = dir.join("plain.gltf");
        write_path(&m, &plain).expect("the cube writes as gltf");
        let text = std::fs::read_to_string(&plain).expect("gltf is text");
        let extra = "\"materials\":[{\"name\":\"red\",\"pbrMetallicRoughness\":{\"baseColorFactor\":[1.0,0.0,0.0,1.0]}}],\"skins\":[{\"name\":\"rig\",\"joints\":[0]}],";
        let with_extra = format!("{}{}{}", &text[..1], extra, &text[1..]);
        assert!(with_extra.len() > text.len(), "the insertion has to change the file");
        // The file without the two arrays must announce neither, so the
        // assertion below is about the arrays and not about the format.
        let (_, plain_report) = read_path(&plain).expect("the file this program wrote reads");
        assert!(!plain_report.has("gltf.materials"), "no material in the file, nothing to announce");
        assert!(!plain_report.has("gltf.skins"), "no skin in the file, nothing to announce");
        let path = dir.join("extra.gltf");
        std::fs::write(&path, with_extra).expect("the fixture file");
        let (mesh, report) = read_path(&path).expect("a gltf with a material and a skin reads");
        assert_eq!(mesh.triangles.len(), 12, "the cube is still a cube");
        // The code is not enough: a person reading "materials were dropped" asks
        // how many, and a count beside the code is the same move as the named
        // part count. One material statement and one skin are in the file, so
        // one of each is what the report has to say.
        assert_eq!(
            report.lost(crate::mesh::loss::Kind::Materials),
            Some(1),
            "one material statement, announced with its count"
        );
        assert_eq!(
            report.lost(crate::mesh::loss::Kind::Skinning),
            Some(1),
            "one skin, announced with its count"
        );
        for to in ["stl", "obj", "ply", "gltf", "glb"] {
            let (_, wn, _) = convert(&mesh, to);
            let again: Vec<&&str> = wn.iter().filter(|c| c.contains("material") || c.contains("skin")).collect();
            assert!(again.is_empty(), "{to} announces a loss the read already announced: {again:?}");
        }
    }


    /// Two images and no materials must not be reported as two material
    /// statements: the count is right and the words were not, and a number that
    /// does not mean what the sentence beside it says is the same defect as a
    /// condition that does not match the count it reports.
    #[test]
    fn a_gltf_with_images_and_no_materials_says_images() {
        let m = cube(Units::Metres, UpAxis::PlusY);
        let dir = scratch("gltf-images");
        let plain = dir.join("plain.gltf");
        write_path(&m, &plain).expect("the cube writes as gltf");
        let text = std::fs::read_to_string(&plain).expect("gltf is text");
        let extra = "\"images\":[{\"uri\":\"a.png\"},{\"uri\":\"b.png\"}],";
        let with_images = format!("{}{}{}", &text[..1], extra, &text[1..]);
        let path = dir.join("images.gltf");
        std::fs::write(&path, with_images).expect("the fixture file");
        let (mesh, report) = read_path(&path).expect("a gltf with images reads");
        assert_eq!(mesh.triangles.len(), 12);
        assert_eq!(
            report.lost(crate::mesh::loss::Kind::Materials),
            Some(2),
            "two surfaces' worth of material data, counted"
        );
        let note = report
            .warnings()
            .into_iter()
            .find(|n| n.code == "gltf.materials")
            .expect("the loss is announced");
        assert!(
            note.text.contains("2 image(s)"),
            "the sentence has to name what is in the file, got {:?}",
            note.text
        );
        assert!(
            !note.text.contains("material statement"),
            "there is no material in this file, got {:?}",
            note.text
        );
    }


    /// A glTF with an animation whose channels point at real nodes, and a skin.
    ///
    /// The reader parses neither: it counts the arrays and says so, and joints,
    /// inverse bind matrices and animation channels are never read. So the
    /// fixture needs no rig, and what it has to prove is that the count in the
    /// sentence is the count in the file and that removing the arrays silences
    /// it. Without the second half the test would pass on a reader that
    /// announced an animation for every file it saw.
    #[test]
    fn a_gltf_with_an_animation_names_what_it_ignored() {
        let m = cube(Units::Metres, UpAxis::PlusY);
        let dir = scratch("gltf-animation");
        let plain = dir.join("plain.gltf");
        write_path(&m, &plain).expect("the cube writes as gltf");
        let text = std::fs::read_to_string(&plain).expect("gltf is text");
        let extra = "\"skins\":[{\"joints\":[0]}],\"animations\":[{\"channels\":[],\"samplers\":[]}],";
        let with_extra = format!("{}{}{}", &text[..1], extra, &text[1..]);
        let path = dir.join("animated.gltf");
        std::fs::write(&path, with_extra).expect("the fixture file");

        let (_, plain_report) = read_path(&plain).expect("the file without the arrays reads");
        assert!(!plain_report.has("gltf.skins"), "no skin in the file, nothing to announce");
        assert!(!plain_report.has("gltf.animations"), "no animation in the file, nothing to announce");

        let (mesh, report) = read_path(&path).expect("a gltf with an animation reads");
        assert_eq!(mesh.triangles.len(), 12, "the geometry is untouched by either");
        assert_eq!(
            report.lost(crate::mesh::loss::Kind::Skinning),
            Some(1),
            "one skin, counted"
        );
        assert_eq!(
            report.lost(crate::mesh::loss::Kind::Animation),
            Some(1),
            "one animation, counted"
        );
        let skin_note = report
            .notes()
            .into_iter()
            .find(|n| n.code == "gltf.skins")
            .expect("the skin is announced");
        assert!(
            skin_note.text.contains("1 skin(s)"),
            "the sentence has to carry the number, got {:?}",
            skin_note.text
        );
        let anim_note = report
            .notes()
            .into_iter()
            .find(|n| n.code == "gltf.animations")
            .expect("the animation is announced");
        assert!(
            anim_note.text.contains("1 animation(s)"),
            "the sentence has to carry the number, got {:?}",
            anim_note.text
        );
    }

    /// Every announcement a conversion makes has to be a row the table already
    /// has, and every unconditional loss the table names for a pair has to be
    /// announced by it.
    ///
    /// This is the direction the round-trip test above cannot check. That test
    /// compares the report against a list I wrote by reading the table, so the
    /// list is a copy and a copy can drift; this one reads the table itself. A
    /// codec that starts announcing a loss nobody wrote down fails here, and a
    /// row that promises an announcement no codec makes fails here too.
    #[test]
    fn every_announcement_is_a_row_and_every_unconditional_loss_is_announced() {
        let m = cube(Units::Metres, UpAxis::PlusY);
        let all_codes: Vec<&'static str> = crate::mesh::loss::all_rows()
            .iter()
            .map(|(_, r)| r.code)
            .filter(|c| !c.is_empty())
            .collect();
        // A substitution is announced and removes nothing, so it is neither a
        // row nor an error; the list lives in the module that owns the
        // distinction rather than here, so it cannot drift from the table.
        let substitutions = crate::mesh::loss::SUBSTITUTION_CODES;
        for ext in ["stl", "obj", "ply", "gltf", "glb"] {
            let (_, wn, rn) = convert(&m, ext);
            for code in wn.iter().chain(rn.iter()) {
                if substitutions.contains(code) {
                    continue;
                }
                assert!(
                    all_codes.contains(code),
                    "obj to {ext} announced {code}, which no row in the loss table names"
                );
            }
        }

        // The losses this cube cannot avoid, per target, from the table: a
        // format with no place for part names drops them, and a format that
        // stores f32 rounds to it. Each one has to be announced by the write.
        for (ext, code) in [
            ("stl", "stl.part_names"),
            ("stl", "stl.f32"),
            ("ply", "ply.part_names"),
            ("ply", "ply.f32"),
            ("gltf", "gltf.f32"),
            ("glb", "gltf.f32"),
        ] {
            let (_, wn, _) = convert(&m, ext);
            assert!(
                wn.contains(&code),
                "obj to {ext} must announce {code}, announced {wn:?}"
            );
        }
    }

    /// A data URI wrapped in line breaks is the same buffer as the unwrapped
    /// one. The private decoder refused it, the shared one skips whitespace, so
    /// this is the case whose behaviour changed when the mesh copy went.
    #[test]
    fn a_data_uri_wrapped_in_line_breaks_reads_the_same_as_the_unwrapped_one() {
        let m = cube(Units::Unspecified, UpAxis::Unspecified);
        let dir = scratch("data-uri");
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
            .map(|c| std::str::from_utf8(c).expect("a part name is text"))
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
